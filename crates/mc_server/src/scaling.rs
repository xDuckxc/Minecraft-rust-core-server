//! Auto-scaling controllers copied from the 2 GB standby ↔ 6 GB peak envelope.
//!
//! * [`StandbyController`] switches the 20 TPS tick loop to 1 TPS when the
//!   server has been player-less for `STANDBY_IDLE_SECS`, then wakes on demand.
//! * [`ThrottleController`] lowers the active view distance and requests
//!   emergency chunk-cache eviction as RSS crosses the 4.5 GB / 5.2 GB
//!   thresholds (`TODO.md` §3.3).
//!
//! Both controllers are pure state machines with no I/O, so they can run from
//! the tick loop without blocking.

use std::time::Duration;

use tokio::time::Instant;

use crate::analysis::HARD_RSS_LIMIT_MB;

/// MiB in bytes.
pub const BYTES_PER_MIB: u64 = 1024 * 1024;
/// Soft throttling threshold: 4.5 GiB RSS.
pub const SOFT_RSS_THRESHOLD_MB: u64 = 4608;
/// Emergency threshold: 5.2 GiB RSS.
pub const EMERGENCY_RSS_THRESHOLD_MB: u64 = 5325;
/// Soft-throttled view distance ceiling.
pub const SOFT_VIEW_DISTANCE: u8 = 6;
/// Emergency view distance ceiling.
pub const EMERGENCY_VIEW_DISTANCE: u8 = 4;
/// Headroom kept below `HARD_RSS_LIMIT_MB` when deriving the emergency limit.
pub const HARD_LIMIT_HEADROOM_MB: u64 = 200;

/// Result of one standby state update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandbyTransition {
    /// No change.
    None,
    /// Zero players have persisted for the idle window: enter 1 TPS standby.
    Enter,
    /// Activity arrived while hibernating: return to the active tick rate.
    Wake,
}

/// Tracks zero-player time and drives the standby hibernation state.
#[derive(Debug, Clone)]
pub struct StandbyController {
    idle_timeout: Duration,
    zero_players_since: Option<Instant>,
    hibernating: bool,
}

impl StandbyController {
    /// Create a controller that hibernates after `idle_timeout` without players.
    #[must_use]
    pub fn new(idle_timeout: Duration) -> Self {
        Self {
            idle_timeout,
            zero_players_since: None,
            hibernating: false,
        }
    }

    /// `true` while the tick loop is in 1 TPS standby.
    #[must_use]
    pub const fn is_hibernating(&self) -> bool {
        self.hibernating
    }

    /// Configured zero-player idle window.
    #[must_use]
    pub const fn idle_timeout(&self) -> Duration {
        self.idle_timeout
    }

    /// Force a wake-up (new connection or packet) while hibernating.
    pub fn wake(&mut self) -> StandbyTransition {
        self.zero_players_since = None;
        if self.hibernating {
            self.hibernating = false;
            StandbyTransition::Wake
        } else {
            StandbyTransition::None
        }
    }

    /// Update with the current number of players in the Play state.
    pub fn update(&mut self, now: Instant, playing_players: usize) -> StandbyTransition {
        if playing_players > 0 {
            self.zero_players_since = None;
            if self.hibernating {
                self.hibernating = false;
                return StandbyTransition::Wake;
            }
            return StandbyTransition::None;
        }

        let since = *self.zero_players_since.get_or_insert(now);
        if !self.hibernating && now.saturating_duration_since(since) >= self.idle_timeout {
            self.hibernating = true;
            return StandbyTransition::Enter;
        }
        StandbyTransition::None
    }
}

/// Memory pressure band derived from sampled RSS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ThrottleLevel {
    Normal = 0,
    Soft = 1,
    Emergency = 2,
}

impl ThrottleLevel {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Soft => "soft",
            Self::Emergency => "emergency",
        }
    }
}

/// Output of a throttling evaluation when the level changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThrottleChange {
    pub level: ThrottleLevel,
    pub view_distance: u8,
    /// `true` only on the transition into [`ThrottleLevel::Emergency`].
    pub evict_emergency: bool,
}

/// RSS-driven view-distance controller and emergency eviction trigger.
#[derive(Debug, Clone)]
pub struct ThrottleController {
    base_view_distance: u8,
    soft_bytes: u64,
    emergency_bytes: u64,
    level: ThrottleLevel,
}

impl ThrottleController {
    /// Build a controller with the default 4.5 GB / 5.2 GB thresholds, capped
    /// by the configured hard RSS limit minus the 200 MB guardrail.
    #[must_use]
    pub fn new(base_view_distance: u8, hard_limit_mb: u64) -> Self {
        let hard_cap_mb = hard_limit_mb
            .min(HARD_RSS_LIMIT_MB as u64)
            .saturating_sub(HARD_LIMIT_HEADROOM_MB)
            .max(1);
        let emergency_mb = EMERGENCY_RSS_THRESHOLD_MB.min(hard_cap_mb);
        let soft_mb = SOFT_RSS_THRESHOLD_MB
            .min(emergency_mb.saturating_sub(1))
            .max(1);
        Self::with_thresholds(
            base_view_distance,
            soft_mb.saturating_mul(BYTES_PER_MIB),
            emergency_mb.saturating_mul(BYTES_PER_MIB),
        )
    }

    /// Build a controller with explicit byte thresholds (testable).
    #[must_use]
    pub fn with_thresholds(base_view_distance: u8, soft_bytes: u64, emergency_bytes: u64) -> Self {
        Self {
            base_view_distance,
            soft_bytes,
            emergency_bytes,
            level: ThrottleLevel::Normal,
        }
    }

    /// Current pressure level.
    #[must_use]
    pub const fn level(&self) -> ThrottleLevel {
        self.level
    }

    /// View distance for a given pressure level, never exceeding the base.
    #[must_use]
    pub const fn view_distance_for(&self, level: ThrottleLevel) -> u8 {
        match level {
            ThrottleLevel::Normal => self.base_view_distance,
            ThrottleLevel::Soft => {
                if self.base_view_distance < SOFT_VIEW_DISTANCE {
                    self.base_view_distance
                } else {
                    SOFT_VIEW_DISTANCE
                }
            }
            ThrottleLevel::Emergency => {
                if self.base_view_distance < EMERGENCY_VIEW_DISTANCE {
                    self.base_view_distance
                } else {
                    EMERGENCY_VIEW_DISTANCE
                }
            }
        }
    }

    /// Current view distance.
    #[must_use]
    pub const fn view_distance(&self) -> u8 {
        self.view_distance_for(self.level)
    }

    /// Re-evaluate pressure from the latest RSS sample. Returns `Some` only
    /// when the pressure level changed.
    pub fn update(&mut self, rss_bytes: Option<u64>) -> Option<ThrottleChange> {
        let next = match rss_bytes {
            Some(bytes) if bytes >= self.emergency_bytes => ThrottleLevel::Emergency,
            Some(bytes) if bytes >= self.soft_bytes => ThrottleLevel::Soft,
            _ => ThrottleLevel::Normal,
        };
        if next == self.level {
            return None;
        }
        let previous = self.level;
        self.level = next;
        Some(ThrottleChange {
            level: next,
            view_distance: self.view_distance_for(next),
            evict_emergency: next == ThrottleLevel::Emergency
                && previous != ThrottleLevel::Emergency,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn standby_enters_after_idle_and_wakes_on_activity() {
        let start = Instant::now();
        let mut standby = StandbyController::new(Duration::from_secs(10));
        assert_eq!(standby.update(start, 0), StandbyTransition::None);
        assert!(!standby.is_hibernating());

        assert_eq!(
            standby.update(start + Duration::from_secs(9), 0),
            StandbyTransition::None
        );
        assert_eq!(
            standby.update(start + Duration::from_secs(10), 0),
            StandbyTransition::Enter
        );
        assert!(standby.is_hibernating());
        assert_eq!(
            standby.update(start + Duration::from_secs(30), 0),
            StandbyTransition::None
        );

        assert_eq!(standby.wake(), StandbyTransition::Wake);
        assert!(!standby.is_hibernating());
        assert_eq!(standby.wake(), StandbyTransition::None);
    }

    #[test]
    fn player_activity_resets_idle_timer_and_wakes() {
        let start = Instant::now();
        let mut standby = StandbyController::new(Duration::from_secs(5));
        standby.update(start, 0);
        standby.update(start + Duration::from_secs(8), 1);
        assert_eq!(
            standby.update(start + Duration::from_secs(12), 0),
            StandbyTransition::None
        );
        assert_eq!(
            standby.update(start + Duration::from_secs(17), 0),
            StandbyTransition::Enter
        );
        assert_eq!(
            standby.update(start + Duration::from_secs(18), 2),
            StandbyTransition::Wake
        );
        assert!(!standby.is_hibernating());
    }

    #[test]
    fn throttle_levels_follow_4_5_and_5_2_gb_thresholds() {
        let mut throttle = ThrottleController::new(8, 5800);
        let soft = SOFT_RSS_THRESHOLD_MB * BYTES_PER_MIB;
        let emergency = EMERGENCY_RSS_THRESHOLD_MB * BYTES_PER_MIB;
        assert_eq!(throttle.view_distance(), 8);
        assert_eq!(throttle.update(None), None);
        assert_eq!(throttle.update(Some(soft - 1)), None);

        let change = throttle.update(Some(soft)).unwrap();
        assert_eq!(change.level, ThrottleLevel::Soft);
        assert_eq!(change.view_distance, 6);
        assert!(!change.evict_emergency);
        assert_eq!(throttle.update(Some(soft + 100)), None);

        let change = throttle.update(Some(emergency)).unwrap();
        assert_eq!(change.level, ThrottleLevel::Emergency);
        assert_eq!(change.view_distance, 4);
        assert!(change.evict_emergency);
        // Staying in emergency does not re-trigger eviction.
        assert_eq!(throttle.update(Some(emergency + 1024)), None);

        let change = throttle.update(Some(soft)).unwrap();
        assert_eq!(change.level, ThrottleLevel::Soft);
        assert_eq!(change.view_distance, 6);
        assert!(!change.evict_emergency);
        let change = throttle.update(Some(0)).unwrap();
        assert_eq!(change.level, ThrottleLevel::Normal);
        assert_eq!(change.view_distance, 8);
    }

    #[test]
    fn throttle_never_increases_view_distance_above_base() {
        for base in 2..=8 {
            let throttle = ThrottleController::with_thresholds(base, 100, 200);
            assert!(throttle.view_distance_for(ThrottleLevel::Normal) == base);
            assert!(throttle.view_distance_for(ThrottleLevel::Soft) <= base);
            assert!(throttle.view_distance_for(ThrottleLevel::Emergency) <= base);
        }
        let low = ThrottleController::with_thresholds(3, 100, 200);
        assert_eq!(low.view_distance_for(ThrottleLevel::Normal), 3);
        assert_eq!(low.view_distance_for(ThrottleLevel::Soft), 3);
        assert_eq!(low.view_distance_for(ThrottleLevel::Emergency), 3);
    }

    #[test]
    fn hard_rss_limit_can_lower_emergency_threshold() {
        let throttle = ThrottleController::new(8, 5000);
        // 5000 - 200 headroom = 4800 MiB emergency, 4608 MiB soft.
        assert!(throttle.emergency_bytes < EMERGENCY_RSS_THRESHOLD_MB * BYTES_PER_MIB);
        assert!(throttle.soft_bytes <= throttle.emergency_bytes);
        assert!(throttle.soft_bytes <= SOFT_RSS_THRESHOLD_MB * BYTES_PER_MIB);
    }
}
