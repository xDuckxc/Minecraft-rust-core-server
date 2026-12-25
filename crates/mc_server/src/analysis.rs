//! Non-UI performance analysis: lock-free counters are aggregated in a separate
//! task into a structured log summary and an atomically written JSON report.
//!
//! The tick loop only pushes elapsed-time samples into a bounded channel with
//! `try_send`, so analysis can never block a tick. RSS/cgroup sampling and file
//! I/O happen off the tick path.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};
use tokio::time::{interval_at, Instant, MissedTickBehavior};
use tracing::{debug, info, warn};

use crate::config::{ServerConfig, DEFAULT_ANALYSIS_INTERVAL_SECS};
use crate::metrics::{MetricsSnapshot, ServerMetrics};
use crate::server::TICK_RATE_HZ;

/// Version of the JSON report schema written to `latest.json`.
pub const ANALYSIS_SCHEMA_VERSION: u32 = 1;
/// Subdirectory of `SERVER_DATA_DIR` that holds analysis reports.
pub const ANALYSIS_DIR_NAME: &str = "analysis";
/// File name of the most recent report (replaced atomically each interval).
pub const REPORT_FILE_NAME: &str = "latest.json";
/// Maximum number of tick samples kept for percentile calculations.
pub const TICK_WINDOW_CAPACITY: usize = 4096;
/// How often process memory is sampled.
pub const RSS_SAMPLE_INTERVAL: Duration = Duration::from_secs(10);
/// Tick budget in milliseconds (20 TPS).
pub const TICK_BUDGET_MS: f64 = 50.0;
/// Tick budget in nanoseconds.
pub const TICK_BUDGET_NS: u64 = 50_000_000;
/// Mean MSPT above this value raises a warning.
pub const TARGET_MEAN_MSPT_MS: f64 = 20.0;
/// P99 MSPT above this value raises a warning (and above the budget is critical).
pub const TARGET_P99_MSPT_MS: f64 = 45.0;
/// Hard memory ceiling of the deployment envelope.
pub const HARD_RSS_LIMIT_MB: f64 = 5800.0;
/// Warning distance below the effective memory ceiling.
pub const RSS_HEADROOM_MB: f64 = 200.0;

const CGROUP_UNLIMITED_THRESHOLD_BYTES: u64 = 1 << 60;
const BYTES_PER_MIB: f64 = 1024.0 * 1024.0;

/// Overall health derived from tick timing, memory and queue drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Healthy,
    Warning,
    Critical,
}

impl HealthStatus {
    /// Lowercase label used in logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }
}

/// Top-level JSON report written to `${SERVER_DATA_DIR}/analysis/latest.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisReport {
    pub schema_version: u32,
    pub generated_at_unix_secs: u64,
    pub uptime_secs: f64,
    pub report_interval_secs: f64,
    pub health: HealthStatus,
    pub warnings: Vec<String>,
    pub ticks: TickAnalysis,
    pub traffic: TrafficAnalysis,
    pub memory: MemoryAnalysis,
}

/// Tick-loop timing statistics for the rolling window and server lifetime.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TickAnalysis {
    pub target_tps: u64,
    pub budget_ms: f64,
    pub total_ticks: u64,
    pub observed_rate_hz: f64,
    pub window_samples: usize,
    pub window_capacity: usize,
    pub mspt_mean: f64,
    pub mspt_min: f64,
    pub mspt_p50: f64,
    pub mspt_p95: f64,
    pub mspt_p99: f64,
    pub mspt_max: f64,
    pub overruns_total: u64,
    pub overruns_in_window: u64,
    pub overrun_ratio: f64,
    pub samples_dropped_total: u64,
}

/// Connection, player and packet counters with per-second rates since the
/// previous report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrafficAnalysis {
    pub connections_active: usize,
    pub connections_accepted_total: u64,
    pub connections_rejected_total: u64,
    pub connections_closed_total: u64,
    pub online_players: usize,
    pub max_online_players: usize,
    pub slow_consumer_drops_total: u64,
    pub protocol_errors_total: u64,
    pub packets_in_total: u64,
    pub packets_out_total: u64,
    pub packets_in_per_sec: f64,
    pub packets_out_per_sec: f64,
    pub bytes_in_total: u64,
    pub bytes_out_total: u64,
    pub bytes_in_per_sec: f64,
    pub bytes_out_per_sec: f64,
}

/// Process memory sample and cgroup ceiling (all optional because sampling can
/// be unavailable on some platforms).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryAnalysis {
    pub rss_bytes: Option<u64>,
    pub rss_mb: Option<f64>,
    pub peak_rss_bytes: Option<u64>,
    pub peak_rss_mb: Option<f64>,
    pub cgroup_limit_bytes: Option<u64>,
    pub cgroup_limit_mb: Option<f64>,
    pub headroom_to_limit_mb: Option<f64>,
}

/// Statistics computed from the current tick window.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TickWindowStats {
    pub samples: usize,
    pub mean_ms: f64,
    pub min_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    pub overruns: usize,
}

/// Bounded rolling window of tick elapsed times (nanoseconds).
#[derive(Debug, Clone)]
pub struct TickWindow {
    samples_ns: VecDeque<u64>,
    capacity: usize,
    overruns: usize,
}

impl TickWindow {
    /// Create a window holding at most `capacity` samples (minimum 1).
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            samples_ns: VecDeque::with_capacity(capacity),
            capacity,
            overruns: 0,
        }
    }

    /// Append one tick sample, evicting the oldest when full.
    pub fn push(&mut self, elapsed_ns: u64) {
        if self.samples_ns.len() >= self.capacity {
            if let Some(removed) = self.samples_ns.pop_front() {
                if removed > TICK_BUDGET_NS {
                    self.overruns = self.overruns.saturating_sub(1);
                }
            }
        }
        if elapsed_ns > TICK_BUDGET_NS {
            self.overruns = self.overruns.saturating_add(1);
        }
        self.samples_ns.push_back(elapsed_ns);
    }

    /// Number of samples currently in the window.
    #[must_use]
    pub fn len(&self) -> usize {
        self.samples_ns.len()
    }

    /// `true` when no samples have been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples_ns.is_empty()
    }

    /// Maximum number of samples the window can hold.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Number of samples in the window that exceeded the 50 ms budget.
    #[must_use]
    pub fn overruns(&self) -> usize {
        self.overruns
    }

    /// Compute mean/percentiles in milliseconds over the window.
    #[must_use]
    pub fn stats(&self) -> TickWindowStats {
        let count = self.samples_ns.len();
        if count == 0 {
            return TickWindowStats::default();
        }
        let mut sorted: Vec<f64> = self
            .samples_ns
            .iter()
            .map(|&ns| ns as f64 / 1_000_000.0)
            .collect();
        sorted.sort_by(f64::total_cmp);
        let sum: f64 = sorted.iter().sum();
        TickWindowStats {
            samples: count,
            mean_ms: sum / count as f64,
            min_ms: sorted.first().copied().unwrap_or(0.0),
            p50_ms: percentile(&sorted, 50.0),
            p95_ms: percentile(&sorted, 95.0),
            p99_ms: percentile(&sorted, 99.0),
            max_ms: sorted.last().copied().unwrap_or(0.0),
            overruns: self.overruns,
        }
    }
}

/// Nearest-rank percentile over an ascending slice (0.0 for an empty slice).
#[must_use]
pub fn percentile(sorted: &[f64], percentile: f64) -> f64 {
    let len = sorted.len();
    if len == 0 {
        return 0.0;
    }
    let clamped = percentile.clamp(0.0, 100.0);
    let rank = ((clamped / 100.0) * len as f64).ceil();
    let index = (rank as usize).saturating_sub(1).min(len.saturating_sub(1));
    sorted.get(index).copied().unwrap_or(0.0)
}

/// Tracks sampled RSS and the last observed cgroup memory ceiling.
#[derive(Debug, Clone, Copy, Default)]
pub struct MemoryTracker {
    latest_rss_bytes: Option<u64>,
    peak_rss_bytes: Option<u64>,
    cgroup_limit_bytes: Option<u64>,
}

impl MemoryTracker {
    /// Record a fresh RSS sample (a failed sample leaves the peak unchanged).
    pub fn record_rss(&mut self, rss_bytes: Option<u64>) {
        if let Some(bytes) = rss_bytes {
            self.latest_rss_bytes = Some(bytes);
            self.peak_rss_bytes = Some(self.peak_rss_bytes.map_or(bytes, |peak| peak.max(bytes)));
        }
    }

    /// Build tracker state directly from shared memory atomics.
    #[must_use]
    pub fn from_snapshot(
        rss_bytes: Option<u64>,
        peak_rss_bytes: Option<u64>,
        cgroup_limit_bytes: Option<u64>,
    ) -> Self {
        Self {
            latest_rss_bytes: rss_bytes,
            peak_rss_bytes,
            cgroup_limit_bytes,
        }
    }

    /// Record the container's cgroup memory ceiling, if any.
    pub fn set_cgroup_limit(&mut self, limit_bytes: Option<u64>) {
        self.cgroup_limit_bytes = limit_bytes;
    }

    /// Build the memory portion of the report.
    #[must_use]
    pub fn report(&self) -> MemoryAnalysis {
        let rss_mb = self.latest_rss_bytes.map(bytes_to_mb);
        let peak_rss_mb = self.peak_rss_bytes.map(bytes_to_mb);
        let cgroup_limit_mb = self.cgroup_limit_bytes.map(bytes_to_mb);
        let headroom_to_limit_mb = match (cgroup_limit_mb, peak_rss_mb) {
            (Some(limit), Some(peak)) => Some(limit - peak),
            _ => None,
        };
        MemoryAnalysis {
            rss_bytes: self.latest_rss_bytes,
            rss_mb,
            peak_rss_bytes: self.peak_rss_bytes,
            peak_rss_mb,
            cgroup_limit_bytes: self.cgroup_limit_bytes,
            cgroup_limit_mb,
            headroom_to_limit_mb,
        }
    }
}

/// Inputs required to build one report from the current state.
pub struct ReportInput<'a> {
    pub generated_at_unix_secs: u64,
    pub uptime_secs: f64,
    pub report_interval_secs: f64,
    pub rate_window_secs: f64,
    pub current: &'a MetricsSnapshot,
    pub previous: &'a MetricsSnapshot,
    pub window: &'a TickWindow,
    pub memory: &'a MemoryAnalysis,
}

/// Build a report and evaluate health thresholds.
#[must_use]
pub fn build_report(input: &ReportInput<'_>) -> AnalysisReport {
    let stats = input.window.stats();
    let total_ticks = input.current.ticks_total;
    let observed_rate_hz = if input.uptime_secs > 0.0 {
        total_ticks as f64 / input.uptime_secs
    } else {
        0.0
    };
    let overruns_in_window = stats.overruns as u64;
    let overrun_ratio = if stats.samples > 0 {
        stats.overruns as f64 / stats.samples as f64
    } else {
        0.0
    };
    let ticks = TickAnalysis {
        target_tps: TICK_RATE_HZ,
        budget_ms: TICK_BUDGET_MS,
        total_ticks,
        observed_rate_hz,
        window_samples: stats.samples,
        window_capacity: input.window.capacity(),
        mspt_mean: stats.mean_ms,
        mspt_min: stats.min_ms,
        mspt_p50: stats.p50_ms,
        mspt_p95: stats.p95_ms,
        mspt_p99: stats.p99_ms,
        mspt_max: stats.max_ms,
        overruns_total: input.current.tick_overruns_total,
        overruns_in_window,
        overrun_ratio,
        samples_dropped_total: input.current.tick_samples_dropped_total,
    };

    let rate_window = input.rate_window_secs;
    let traffic = TrafficAnalysis {
        connections_active: input.current.connections_active,
        connections_accepted_total: input.current.connections_accepted_total,
        connections_rejected_total: input.current.connections_rejected_total,
        connections_closed_total: input.current.connections_closed_total,
        online_players: input.current.online_players,
        max_online_players: input.current.max_online_players,
        slow_consumer_drops_total: input.current.slow_consumer_drops_total,
        protocol_errors_total: input.current.protocol_errors_total,
        packets_in_total: input.current.packets_in_total,
        packets_out_total: input.current.packets_out_total,
        packets_in_per_sec: per_second(
            input.current.packets_in_total,
            input.previous.packets_in_total,
            rate_window,
        ),
        packets_out_per_sec: per_second(
            input.current.packets_out_total,
            input.previous.packets_out_total,
            rate_window,
        ),
        bytes_in_total: input.current.bytes_in_total,
        bytes_out_total: input.current.bytes_out_total,
        bytes_in_per_sec: per_second(
            input.current.bytes_in_total,
            input.previous.bytes_in_total,
            rate_window,
        ),
        bytes_out_per_sec: per_second(
            input.current.bytes_out_total,
            input.previous.bytes_out_total,
            rate_window,
        ),
    };

    let (health, warnings) = evaluate_health(&ticks, &traffic, input.memory);

    AnalysisReport {
        schema_version: ANALYSIS_SCHEMA_VERSION,
        generated_at_unix_secs: input.generated_at_unix_secs,
        uptime_secs: input.uptime_secs,
        report_interval_secs: input.report_interval_secs,
        health,
        warnings,
        ticks,
        traffic,
        memory: input.memory.clone(),
    }
}

/// Evaluate health thresholds and collect human-readable warnings.
#[must_use]
pub fn evaluate_health(
    ticks: &TickAnalysis,
    traffic: &TrafficAnalysis,
    memory: &MemoryAnalysis,
) -> (HealthStatus, Vec<String>) {
    let mut warnings = Vec::new();
    let mut critical = false;

    if ticks.mspt_p99 > TICK_BUDGET_MS {
        critical = true;
        warnings.push(format!(
            "p99 MSPT {:.2} ms exceeds the {:.1} ms tick budget",
            ticks.mspt_p99, TICK_BUDGET_MS
        ));
    } else if ticks.mspt_p99 > TARGET_P99_MSPT_MS {
        warnings.push(format!(
            "p99 MSPT {:.2} ms exceeds the {:.1} ms target",
            ticks.mspt_p99, TARGET_P99_MSPT_MS
        ));
    }

    if ticks.mspt_mean > TARGET_MEAN_MSPT_MS {
        warnings.push(format!(
            "mean MSPT {:.2} ms exceeds the {:.1} ms target",
            ticks.mspt_mean, TARGET_MEAN_MSPT_MS
        ));
    }

    let effective_limit_mb = memory
        .cgroup_limit_mb
        .map_or(HARD_RSS_LIMIT_MB, |limit| limit.min(HARD_RSS_LIMIT_MB));
    let warning_limit_mb = (effective_limit_mb - RSS_HEADROOM_MB).max(0.0);
    if let Some(peak_rss_mb) = memory.peak_rss_mb {
        if peak_rss_mb > effective_limit_mb {
            critical = true;
            warnings.push(format!(
                "peak RSS {peak_rss_mb:.1} MB exceeds the {effective_limit_mb:.1} MB limit"
            ));
        } else if peak_rss_mb > warning_limit_mb {
            warnings.push(format!(
                "peak RSS {peak_rss_mb:.1} MB exceeds the {warning_limit_mb:.1} MB warning threshold"
            ));
        }
    }

    if traffic.slow_consumer_drops_total > 0 {
        warnings.push(format!(
            "slow-consumer drops: {}",
            traffic.slow_consumer_drops_total
        ));
    }
    if ticks.samples_dropped_total > 0 {
        warnings.push(format!(
            "tick samples dropped: {}",
            ticks.samples_dropped_total
        ));
    }

    let health = if critical {
        HealthStatus::Critical
    } else if warnings.is_empty() {
        HealthStatus::Healthy
    } else {
        HealthStatus::Warning
    };
    (health, warnings)
}

/// Resolve `${SERVER_DATA_DIR}/analysis/latest.json`.
#[must_use]
pub fn report_path(config: &ServerConfig) -> PathBuf {
    config
        .data_dir
        .join(ANALYSIS_DIR_NAME)
        .join(REPORT_FILE_NAME)
}

/// Background task that samples process RSS and cgroup limits into shared
/// metrics. Runs regardless of `ANALYSIS_ENABLED` so standby/throttling always
/// have fresh memory readings; sampling and blocking `/proc`/`ps` reads happen
/// on Tokio's blocking pool.
pub async fn memory_monitor_loop(
    metrics: Arc<ServerMetrics>,
    sample_interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    let interval = if sample_interval.is_zero() {
        RSS_SAMPLE_INTERVAL
    } else {
        sample_interval
    };
    let mut ticker = interval_at(Instant::now(), interval);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            _ = ticker.tick() => {
                let (rss, cgroup_limit) = sample_memory().await;
                metrics.record_memory_sample(rss, cgroup_limit);
            }
        }
    }
}

/// Background task that drains tick samples and writes reports.
pub async fn analysis_loop(
    config: Arc<ServerConfig>,
    metrics: Arc<ServerMetrics>,
    mut tick_rx: mpsc::Receiver<u64>,
    mut shutdown: watch::Receiver<bool>,
) {
    let interval = if config.analysis_interval.is_zero() {
        Duration::from_secs(DEFAULT_ANALYSIS_INTERVAL_SECS)
    } else {
        config.analysis_interval
    };
    let path = report_path(&config);
    info!(
        path = %path.display(),
        interval_secs = interval.as_secs_f64(),
        "performance analysis enabled"
    );

    let started = Instant::now();
    let mut tick_window = TickWindow::new(TICK_WINDOW_CAPACITY);
    let mut previous = metrics.snapshot();
    let mut previous_report_at = started;
    let mut report_ticker = interval_at(Instant::now() + interval, interval);
    report_ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut write_warned = false;

    loop {
        tokio::select! {
            _ = shutdown.changed() => break,
            _ = report_ticker.tick() => {
                while let Ok(elapsed_ns) = tick_rx.try_recv() {
                    tick_window.push(elapsed_ns);
                }
                let now = Instant::now();
                let current = metrics.snapshot();
                let memory_report = MemoryTracker::from_snapshot(
                    metrics.rss_bytes(),
                    metrics.peak_rss_bytes(),
                    metrics.cgroup_limit_bytes(),
                )
                .report();
                let report = build_report(&ReportInput {
                    generated_at_unix_secs: unix_timestamp_secs(),
                    uptime_secs: now.saturating_duration_since(started).as_secs_f64(),
                    report_interval_secs: interval.as_secs_f64(),
                    rate_window_secs: now
                        .saturating_duration_since(previous_report_at)
                        .as_secs_f64(),
                    current: &current,
                    previous: &previous,
                    window: &tick_window,
                    memory: &memory_report,
                });
                log_report(&report);
                match write_report_atomic(&path, &report).await {
                    Ok(()) => write_warned = false,
                    Err(err) => {
                        if !write_warned {
                            warn!(
                                path = %path.display(),
                                error = %err,
                                "failed to write analysis report"
                            );
                            write_warned = true;
                        }
                    }
                }
                previous = current;
                previous_report_at = now;
            }
        }
    }
}

fn log_report(report: &AnalysisReport) {
    info!(
        health = report.health.as_str(),
        ticks = report.ticks.total_ticks,
        observed_rate_hz = report.ticks.observed_rate_hz,
        mspt_mean = report.ticks.mspt_mean,
        mspt_p99 = report.ticks.mspt_p99,
        mspt_max = report.ticks.mspt_max,
        overruns_total = report.ticks.overruns_total,
        samples_dropped = report.ticks.samples_dropped_total,
        connections_active = report.traffic.connections_active,
        online_players = report.traffic.online_players,
        max_online_players = report.traffic.max_online_players,
        slow_consumer_drops = report.traffic.slow_consumer_drops_total,
        protocol_errors = report.traffic.protocol_errors_total,
        packets_in_per_sec = report.traffic.packets_in_per_sec,
        packets_out_per_sec = report.traffic.packets_out_per_sec,
        rss_mb = report.memory.rss_mb,
        peak_rss_mb = report.memory.peak_rss_mb,
        cgroup_limit_mb = report.memory.cgroup_limit_mb,
        warnings = report.warnings.len(),
        "analysis report"
    );
    for warning in &report.warnings {
        warn!(warning = %warning, "analysis warning");
    }
}

fn per_second(current: u64, previous: u64, window_secs: f64) -> f64 {
    if window_secs <= 0.0 {
        return 0.0;
    }
    current.saturating_sub(previous) as f64 / window_secs
}

fn bytes_to_mb(bytes: u64) -> f64 {
    bytes as f64 / BYTES_PER_MIB
}

fn unix_timestamp_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

async fn write_report_atomic(path: &Path, report: &AnalysisReport) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut bytes = serde_json::to_vec_pretty(report).map_err(std::io::Error::other)?;
    bytes.push(b'\n');
    let tmp_path = path.with_extension("json.tmp");
    tokio::fs::write(&tmp_path, &bytes).await?;
    tokio::fs::rename(&tmp_path, path).await
}

async fn sample_memory() -> (Option<u64>, Option<u64>) {
    match tokio::task::spawn_blocking(|| (read_rss_bytes(), read_cgroup_limit_bytes())).await {
        Ok(sample) => sample,
        Err(err) => {
            debug!(error = %err, "memory sampler task failed");
            (None, None)
        }
    }
}

#[cfg(target_os = "linux")]
fn read_rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    parse_proc_status_rss_kb(&status).map(|kb| kb.saturating_mul(1024))
}

#[cfg(target_os = "macos")]
fn read_rss_bytes() -> Option<u64> {
    let pid = std::process::id().to_string();
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    parse_ps_rss_kb(&text).map(|kb| kb.saturating_mul(1024))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn read_rss_bytes() -> Option<u64> {
    None
}

fn read_cgroup_limit_bytes() -> Option<u64> {
    const CANDIDATES: [&str; 2] = [
        "/sys/fs/cgroup/memory.max",
        "/sys/fs/cgroup/memory/memory.limit_in_bytes",
    ];
    for path in CANDIDATES {
        let Ok(raw) = std::fs::read_to_string(path) else {
            continue;
        };
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("max") {
            return None;
        }
        return parse_cgroup_limit(trimmed);
    }
    None
}

#[cfg(any(target_os = "linux", test))]
fn parse_proc_status_rss_kb(status: &str) -> Option<u64> {
    status.lines().find_map(|line| {
        let rest = line.strip_prefix("VmRSS:")?;
        rest.split_whitespace().next()?.parse::<u64>().ok()
    })
}

#[cfg(any(target_os = "macos", test))]
fn parse_ps_rss_kb(text: &str) -> Option<u64> {
    text.split_whitespace().next()?.parse::<u64>().ok()
}

fn parse_cgroup_limit(raw: &str) -> Option<u64> {
    let value = raw.trim().parse::<u64>().ok()?;
    if value == 0 || value >= CGROUP_UNLIMITED_THRESHOLD_BYTES {
        None
    } else {
        Some(value)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::config::ServerConfig;

    fn base_input<'a>(
        current: &'a MetricsSnapshot,
        previous: &'a MetricsSnapshot,
        window: &'a TickWindow,
        memory: &'a MemoryAnalysis,
    ) -> ReportInput<'a> {
        ReportInput {
            generated_at_unix_secs: 1_700_000_000,
            uptime_secs: 10.0,
            report_interval_secs: 30.0,
            rate_window_secs: 30.0,
            current,
            previous,
            window,
            memory,
        }
    }

    fn memory_with(peak_mb: Option<f64>, cgroup_mb: Option<f64>) -> MemoryAnalysis {
        MemoryAnalysis {
            rss_bytes: peak_mb.map(|mb| (mb * BYTES_PER_MIB) as u64),
            rss_mb: peak_mb,
            peak_rss_bytes: peak_mb.map(|mb| (mb * BYTES_PER_MIB) as u64),
            peak_rss_mb: peak_mb,
            cgroup_limit_bytes: cgroup_mb.map(|mb| (mb * BYTES_PER_MIB) as u64),
            cgroup_limit_mb: cgroup_mb,
            headroom_to_limit_mb: None,
        }
    }

    fn window_with_ms(samples: &[f64]) -> TickWindow {
        let mut window = TickWindow::new(samples.len().max(1));
        for ms in samples {
            window.push((ms * 1_000_000.0) as u64);
        }
        window
    }

    #[test]
    fn percentile_uses_nearest_rank() {
        let values = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
        assert_eq!(percentile(&values, 0.0), 1.0);
        assert_eq!(percentile(&values, 50.0), 5.0);
        assert_eq!(percentile(&values, 95.0), 10.0);
        assert_eq!(percentile(&values, 99.0), 10.0);
        assert_eq!(percentile(&values, 100.0), 10.0);
        assert_eq!(percentile(&[], 50.0), 0.0);
    }

    #[test]
    fn tick_window_is_bounded_and_tracks_overruns() {
        let mut window = TickWindow::new(2);
        window.push(60_000_000);
        assert_eq!(window.len(), 1);
        assert_eq!(window.overruns(), 1);
        window.push(10_000_000);
        assert_eq!(window.overruns(), 1);
        window.push(10_000_000);
        assert_eq!(window.len(), 2);
        assert_eq!(window.overruns(), 0);
        let stats = window.stats();
        assert_eq!(stats.samples, 2);
        assert_eq!(stats.min_ms, 10.0);
        assert_eq!(stats.max_ms, 10.0);
        assert_eq!(stats.mean_ms, 10.0);
        assert_eq!(window.len(), 2);
        assert!((0..100).all(|_| {
            window.push(1_000_000);
            window.len() <= 2
        }));
    }

    #[test]
    fn tick_window_stats_match_samples() {
        let window = window_with_ms(&[10.0, 20.0, 30.0, 40.0, 50.0]);
        let stats = window.stats();
        assert_eq!(stats.samples, 5);
        assert_eq!(stats.mean_ms, 30.0);
        assert_eq!(stats.min_ms, 10.0);
        assert_eq!(stats.p50_ms, 30.0);
        assert_eq!(stats.p95_ms, 50.0);
        assert_eq!(stats.p99_ms, 50.0);
        assert_eq!(stats.max_ms, 50.0);
        assert_eq!(stats.overruns, 0);

        let over = window_with_ms(&[51.0, 10.0]);
        assert_eq!(over.overruns(), 1);
        assert_eq!(over.stats().overruns, 1);
    }

    #[test]
    fn empty_window_and_tracker_report_defaults() {
        let window = TickWindow::new(4);
        assert!(window.is_empty());
        let stats = window.stats();
        assert_eq!(stats.samples, 0);
        assert_eq!(stats.mean_ms, 0.0);
        assert_eq!(window.capacity(), 4);

        let tracker = MemoryTracker::default();
        let report = tracker.report();
        assert_eq!(report.rss_bytes, None);
        assert_eq!(report.peak_rss_mb, None);
        assert_eq!(report.cgroup_limit_mb, None);
    }

    #[test]
    fn memory_tracker_keeps_peak_and_headroom() {
        let mut tracker = MemoryTracker::default();
        tracker.set_cgroup_limit(Some(2 * 1024 * 1024 * 1024));
        tracker.record_rss(Some(300 * 1024 * 1024));
        tracker.record_rss(None);
        tracker.record_rss(Some(500 * 1024 * 1024));
        tracker.record_rss(Some(400 * 1024 * 1024));
        let report = tracker.report();
        assert_eq!(report.rss_mb, Some(400.0));
        assert_eq!(report.peak_rss_mb, Some(500.0));
        assert_eq!(report.cgroup_limit_mb, Some(2048.0));
        assert_eq!(report.headroom_to_limit_mb, Some(1548.0));
    }

    #[test]
    fn healthy_report_has_no_warnings_and_computes_rates() {
        let previous = MetricsSnapshot::default();
        let current = MetricsSnapshot {
            connections_active: 2,
            connections_accepted_total: 5,
            online_players: 2,
            max_online_players: 3,
            packets_in_total: 120,
            packets_out_total: 90,
            bytes_in_total: 6000,
            bytes_out_total: 3000,
            ticks_total: 200,
            ..Default::default()
        };
        let window = window_with_ms(&[5.0, 10.0, 15.0]);
        let memory = memory_with(Some(400.0), Some(2048.0));
        let report = build_report(&base_input(&current, &previous, &window, &memory));

        assert_eq!(report.schema_version, 1);
        assert_eq!(report.health, HealthStatus::Healthy);
        assert!(report.warnings.is_empty());
        assert_eq!(report.ticks.target_tps, 20);
        assert_eq!(report.ticks.total_ticks, 200);
        assert_eq!(report.ticks.observed_rate_hz, 20.0);
        assert_eq!(report.ticks.window_samples, 3);
        assert_eq!(report.ticks.window_capacity, 3);
        assert_eq!(report.ticks.mspt_mean, 10.0);
        assert_eq!(report.ticks.overrun_ratio, 0.0);
        assert_eq!(report.traffic.packets_in_per_sec, 4.0);
        assert_eq!(report.traffic.packets_out_per_sec, 3.0);
        assert_eq!(report.traffic.bytes_in_per_sec, 200.0);
        assert_eq!(report.traffic.bytes_out_per_sec, 100.0);
        assert_eq!(report.memory.peak_rss_mb, Some(400.0));
    }

    #[test]
    fn traffic_rates_use_previous_snapshot() {
        let previous = MetricsSnapshot {
            packets_in_total: 100,
            packets_out_total: 50,
            bytes_in_total: 1000,
            bytes_out_total: 500,
            ..Default::default()
        };
        let current = MetricsSnapshot {
            packets_in_total: 160,
            packets_out_total: 80,
            bytes_in_total: 2200,
            bytes_out_total: 800,
            ..Default::default()
        };
        let window = window_with_ms(&[5.0]);
        let memory = memory_with(Some(100.0), None);
        let mut input = base_input(&current, &previous, &window, &memory);
        input.rate_window_secs = 10.0;
        let report = build_report(&input);
        assert_eq!(report.traffic.packets_in_per_sec, 6.0);
        assert_eq!(report.traffic.packets_out_per_sec, 3.0);
        assert_eq!(report.traffic.bytes_in_per_sec, 120.0);
        assert_eq!(report.traffic.bytes_out_per_sec, 30.0);
    }

    #[test]
    fn tick_thresholds_warn_and_escalate_to_critical() {
        let metrics = MetricsSnapshot::default();
        let memory = memory_with(Some(100.0), Some(2048.0));

        let mean_warn = window_with_ms(&[25.0, 25.0, 25.0]);
        let report = build_report(&base_input(&metrics, &metrics, &mean_warn, &memory));
        assert_eq!(report.health, HealthStatus::Warning);
        assert!(report.warnings.iter().any(|w| w.contains("mean MSPT")));

        let p99_warn = window_with_ms(&[10.0, 46.0, 10.0]);
        let report = build_report(&base_input(&metrics, &metrics, &p99_warn, &memory));
        assert_eq!(report.health, HealthStatus::Warning);
        assert!(report.warnings.iter().any(|w| w.contains("p99 MSPT")));
        assert!(!report.warnings.iter().any(|w| w.contains("budget")));

        let p99_critical = window_with_ms(&[10.0, 51.0, 10.0]);
        let report = build_report(&base_input(&metrics, &metrics, &p99_critical, &memory));
        assert_eq!(report.health, HealthStatus::Critical);
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("tick budget") && w.contains("exceeds")));
    }

    #[test]
    fn memory_and_queue_thresholds_warn_and_escalate() {
        let metrics = MetricsSnapshot::default();
        let window = window_with_ms(&[5.0]);

        let mem_warn = memory_with(Some(5700.0), None);
        let report = build_report(&base_input(&metrics, &metrics, &window, &mem_warn));
        assert_eq!(report.health, HealthStatus::Warning);
        assert!(report.warnings.iter().any(|w| w.contains("peak RSS")));

        let mem_critical = memory_with(Some(5900.0), None);
        let report = build_report(&base_input(&metrics, &metrics, &window, &mem_critical));
        assert_eq!(report.health, HealthStatus::Critical);

        let cgroup_warn = memory_with(Some(900.0), Some(1024.0));
        let report = build_report(&base_input(&metrics, &metrics, &window, &cgroup_warn));
        assert_eq!(report.health, HealthStatus::Warning);

        let cgroup_critical = memory_with(Some(1100.0), Some(1024.0));
        let report = build_report(&base_input(&metrics, &metrics, &window, &cgroup_critical));
        assert_eq!(report.health, HealthStatus::Critical);

        let drop_metrics = MetricsSnapshot {
            slow_consumer_drops_total: 2,
            tick_samples_dropped_total: 1,
            ..Default::default()
        };
        let healthy_mem = memory_with(Some(100.0), None);
        let report = build_report(&base_input(&drop_metrics, &metrics, &window, &healthy_mem));
        assert_eq!(report.health, HealthStatus::Warning);
        assert!(report.warnings.iter().any(|w| w.contains("slow-consumer")));
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("samples dropped")));
    }

    #[test]
    fn report_path_is_under_data_dir_analysis() {
        let config = ServerConfig {
            data_dir: PathBuf::from("/data"),
            ..Default::default()
        };
        assert_eq!(
            report_path(&config),
            PathBuf::from("/data/analysis/latest.json")
        );
    }

    #[test]
    fn platform_parsers_extract_kb_and_limits() {
        let status = "Name:\tjava\nVmRSS:\t  123456 kB\nThreads:\t8\n";
        assert_eq!(parse_proc_status_rss_kb(status), Some(123_456));
        assert_eq!(parse_proc_status_rss_kb("Name:\tjava\n"), None);
        assert_eq!(parse_proc_status_rss_kb("VmRSS: not-a-number kB\n"), None);

        assert_eq!(parse_ps_rss_kb(" 204800\n"), Some(204_800));
        assert_eq!(parse_ps_rss_kb(""), None);

        assert_eq!(parse_cgroup_limit("max"), None);
        assert_eq!(parse_cgroup_limit("0"), None);
        assert_eq!(parse_cgroup_limit("9223372036854771712"), None);
        assert_eq!(parse_cgroup_limit("2147483648"), Some(2_147_483_648));
        assert_eq!(parse_cgroup_limit("not-a-number"), None);
    }

    #[test]
    fn report_round_trips_through_json() {
        let metrics = MetricsSnapshot::default();
        let window = window_with_ms(&[5.0]);
        let memory = memory_with(Some(100.0), Some(2048.0));
        let report = build_report(&base_input(&metrics, &metrics, &window, &memory));
        let json = serde_json::to_string(&report).unwrap();
        let decoded: AnalysisReport = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, report);
        assert!(json.contains("\"health\":\"healthy\""));
    }
}
