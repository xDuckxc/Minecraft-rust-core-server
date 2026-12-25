//! Lock-free runtime counters shared by network tasks, the tick loop and the
//! performance analysis task.
//!
//! All updates are single atomic operations so network and tick paths stay
//! allocation-free and never await. Aggregation, percentile calculation and
//! report I/O happen in the separate analysis task.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};

/// Bound of the tick-loop → analysis-task sample channel (~102 s at 20 TPS).
pub const TICK_SAMPLE_CHANNEL_CAPACITY: usize = 2048;

/// Shared counters updated from the accept loop, reader/writer tasks, sessions
/// and the 20 TPS tick loop.
#[derive(Debug, Default)]
pub struct ServerMetrics {
    pub connections_active: AtomicUsize,
    pub connections_accepted_total: AtomicU64,
    pub connections_rejected_total: AtomicU64,
    pub connections_closed_total: AtomicU64,
    pub online_players: AtomicUsize,
    pub max_online_players: AtomicUsize,
    pub slow_consumer_drops_total: AtomicU64,
    pub protocol_errors_total: AtomicU64,
    pub packets_in_total: AtomicU64,
    pub packets_out_total: AtomicU64,
    pub bytes_in_total: AtomicU64,
    pub bytes_out_total: AtomicU64,
    pub ticks_total: AtomicU64,
    pub tick_overruns_total: AtomicU64,
    pub tick_samples_dropped_total: AtomicU64,
    /// Latest process RSS sample in bytes (`0` = not sampled yet).
    pub current_rss_bytes: AtomicU64,
    /// Peak RSS observed across samples (`0` = not sampled yet).
    pub peak_rss_bytes: AtomicU64,
    /// Container cgroup memory limit in bytes (`0` = unknown/unlimited).
    pub cgroup_limit_bytes: AtomicU64,
    /// Active view distance after soft throttling.
    pub view_distance: AtomicUsize,
    /// Current throttling pressure level (`0` normal, `1` soft, `2` emergency).
    pub throttle_level: AtomicU8,
    /// `true` while the tick loop is in 1 TPS standby hibernation.
    pub hibernating: AtomicBool,
    /// Number of transitions into standby hibernation.
    pub standby_entries_total: AtomicU64,
    /// Chunks evicted by emergency LRU eviction.
    pub emergency_evicted_chunks_total: AtomicU64,
}

impl ServerMetrics {
    /// Create zeroed counters.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An admitted connection acquired its slot.
    pub fn connection_opened(&self) {
        self.connections_active.fetch_add(1, Ordering::Relaxed);
        self.connections_accepted_total
            .fetch_add(1, Ordering::Relaxed);
    }

    /// An admitted connection ended (reader task dropped its guard).
    pub fn connection_closed(&self) {
        self.connections_active.fetch_sub(1, Ordering::Relaxed);
        self.connections_closed_total
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A connection was refused because `MAX_CONNECTIONS` (or session capacity)
    /// was reached.
    pub fn connection_rejected(&self) {
        self.connections_rejected_total
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A slow consumer was disconnected because its outbound queue was full.
    pub fn slow_consumer_drop(&self) {
        self.slow_consumer_drops_total
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A frame or packet failed protocol decoding.
    pub fn protocol_error(&self) {
        self.protocol_errors_total.fetch_add(1, Ordering::Relaxed);
    }

    /// A valid inbound packet was decoded (counted with its wire frame size).
    pub fn record_inbound(&self, wire_bytes: u64) {
        self.packets_in_total.fetch_add(1, Ordering::Relaxed);
        self.bytes_in_total.fetch_add(wire_bytes, Ordering::Relaxed);
    }

    /// A framed outbound packet was written to the socket.
    pub fn record_outbound(&self, wire_bytes: u64) {
        self.packets_out_total.fetch_add(1, Ordering::Relaxed);
        self.bytes_out_total
            .fetch_add(wire_bytes, Ordering::Relaxed);
    }

    /// Publish the current number of players in the Play state.
    pub fn set_online_players(&self, online: usize) {
        self.online_players.store(online, Ordering::Relaxed);
        self.max_online_players.fetch_max(online, Ordering::Relaxed);
    }

    /// Record one RSS/cgroup sample (`None` leaves that value unchanged).
    pub fn record_memory_sample(&self, rss_bytes: Option<u64>, cgroup_limit_bytes: Option<u64>) {
        if let Some(bytes) = rss_bytes {
            self.current_rss_bytes.store(bytes, Ordering::Relaxed);
            self.peak_rss_bytes.fetch_max(bytes, Ordering::Relaxed);
        }
        if let Some(limit) = cgroup_limit_bytes {
            self.cgroup_limit_bytes.store(limit, Ordering::Relaxed);
        }
    }

    /// Latest sampled RSS, or `None` when no sample has been taken.
    #[must_use]
    pub fn rss_bytes(&self) -> Option<u64> {
        nonzero(self.current_rss_bytes.load(Ordering::Relaxed))
    }

    /// Peak sampled RSS, or `None` when no sample has been taken.
    #[must_use]
    pub fn peak_rss_bytes(&self) -> Option<u64> {
        nonzero(self.peak_rss_bytes.load(Ordering::Relaxed))
    }

    /// Discovered cgroup memory limit, if any.
    #[must_use]
    pub fn cgroup_limit_bytes(&self) -> Option<u64> {
        nonzero(self.cgroup_limit_bytes.load(Ordering::Relaxed))
    }

    /// Publish the active view distance.
    pub fn set_view_distance(&self, view_distance: u8) {
        self.view_distance
            .store(usize::from(view_distance), Ordering::Relaxed);
    }

    /// Active view distance (0 before the first publish).
    #[must_use]
    pub fn view_distance(&self) -> u8 {
        u8::try_from(self.view_distance.load(Ordering::Relaxed)).unwrap_or(u8::MAX)
    }

    /// Publish the throttle pressure level.
    pub fn set_throttle_level(&self, level: u8) {
        self.throttle_level.store(level, Ordering::Relaxed);
    }

    /// Current pressure level (`0` normal, `1` soft, `2` emergency).
    #[must_use]
    pub fn throttle_level(&self) -> u8 {
        self.throttle_level.load(Ordering::Relaxed)
    }

    /// Publish standby hibernation state.
    pub fn set_hibernating(&self, hibernating: bool) {
        self.hibernating.store(hibernating, Ordering::Relaxed);
    }

    /// `true` while in 1 TPS standby.
    #[must_use]
    pub fn hibernating(&self) -> bool {
        self.hibernating.load(Ordering::Relaxed)
    }

    /// Count a transition into standby hibernation.
    pub fn record_standby_entry(&self) {
        self.standby_entries_total.fetch_add(1, Ordering::Relaxed);
    }

    /// Count chunks evicted by emergency throttling.
    pub fn record_emergency_eviction(&self, evicted_chunks: usize) {
        if evicted_chunks > 0 {
            self.emergency_evicted_chunks_total
                .fetch_add(evicted_chunks as u64, Ordering::Relaxed);
        }
    }

    /// Take a consistent-enough relaxed snapshot for reporting.
    #[must_use]
    pub fn snapshot(&self) -> MetricsSnapshot {
        MetricsSnapshot {
            connections_active: self.connections_active.load(Ordering::Relaxed),
            connections_accepted_total: self.connections_accepted_total.load(Ordering::Relaxed),
            connections_rejected_total: self.connections_rejected_total.load(Ordering::Relaxed),
            connections_closed_total: self.connections_closed_total.load(Ordering::Relaxed),
            online_players: self.online_players.load(Ordering::Relaxed),
            max_online_players: self.max_online_players.load(Ordering::Relaxed),
            slow_consumer_drops_total: self.slow_consumer_drops_total.load(Ordering::Relaxed),
            protocol_errors_total: self.protocol_errors_total.load(Ordering::Relaxed),
            packets_in_total: self.packets_in_total.load(Ordering::Relaxed),
            packets_out_total: self.packets_out_total.load(Ordering::Relaxed),
            bytes_in_total: self.bytes_in_total.load(Ordering::Relaxed),
            bytes_out_total: self.bytes_out_total.load(Ordering::Relaxed),
            ticks_total: self.ticks_total.load(Ordering::Relaxed),
            tick_overruns_total: self.tick_overruns_total.load(Ordering::Relaxed),
            tick_samples_dropped_total: self.tick_samples_dropped_total.load(Ordering::Relaxed),
        }
    }
}

/// Convert the `0 = unset` atomic encoding to `Option`.
fn nonzero(value: u64) -> Option<u64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

/// Plain copy of [`ServerMetrics`] used for report generation and rate deltas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MetricsSnapshot {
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
    pub bytes_in_total: u64,
    pub bytes_out_total: u64,
    pub ticks_total: u64,
    pub tick_overruns_total: u64,
    pub tick_samples_dropped_total: u64,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_reflects_counter_updates() {
        let metrics = ServerMetrics::new();
        metrics.connection_opened();
        metrics.connection_opened();
        metrics.connection_rejected();
        metrics.connection_closed();
        metrics.record_inbound(120);
        metrics.record_inbound(30);
        metrics.record_outbound(64);
        metrics.slow_consumer_drop();
        metrics.protocol_error();
        metrics.set_online_players(3);
        metrics.set_online_players(1);
        metrics.ticks_total.fetch_add(5, Ordering::Relaxed);
        metrics.tick_overruns_total.fetch_add(2, Ordering::Relaxed);
        metrics
            .tick_samples_dropped_total
            .fetch_add(1, Ordering::Relaxed);

        let snap = metrics.snapshot();
        assert_eq!(snap.connections_active, 1);
        assert_eq!(snap.connections_accepted_total, 2);
        assert_eq!(snap.connections_closed_total, 1);
        assert_eq!(snap.connections_rejected_total, 1);
        assert_eq!(snap.online_players, 1);
        assert_eq!(snap.max_online_players, 3);
        assert_eq!(snap.packets_in_total, 2);
        assert_eq!(snap.bytes_in_total, 150);
        assert_eq!(snap.packets_out_total, 1);
        assert_eq!(snap.bytes_out_total, 64);
        assert_eq!(snap.slow_consumer_drops_total, 1);
        assert_eq!(snap.protocol_errors_total, 1);
        assert_eq!(snap.ticks_total, 5);
        assert_eq!(snap.tick_overruns_total, 2);
        assert_eq!(snap.tick_samples_dropped_total, 1);
    }

    #[test]
    fn scaling_metrics_store_memory_and_controller_state() {
        let metrics = ServerMetrics::new();
        assert_eq!(metrics.rss_bytes(), None);
        assert_eq!(metrics.peak_rss_bytes(), None);
        assert_eq!(metrics.cgroup_limit_bytes(), None);

        metrics.record_memory_sample(Some(500), Some(4096));
        metrics.record_memory_sample(Some(300), None);
        metrics.record_memory_sample(None, Some(8192));
        assert_eq!(metrics.rss_bytes(), Some(300));
        assert_eq!(metrics.peak_rss_bytes(), Some(500));
        assert_eq!(metrics.cgroup_limit_bytes(), Some(8192));

        metrics.set_view_distance(6);
        metrics.set_throttle_level(1);
        metrics.set_hibernating(true);
        metrics.record_standby_entry();
        metrics.record_emergency_eviction(3);
        assert_eq!(metrics.view_distance(), 6);
        assert_eq!(metrics.throttle_level(), 1);
        assert!(metrics.hibernating());
        assert_eq!(metrics.standby_entries_total.load(Ordering::Relaxed), 1);
        assert_eq!(
            metrics
                .emergency_evicted_chunks_total
                .load(Ordering::Relaxed),
            3
        );
    }
}
