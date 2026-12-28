//! Injected time.
//!
//! Scheduling code never calls `Timestamp::now()` directly, so a test can drive a
//! clock and observe the decisions a policy makes.

use std::sync::Arc;
use std::time::Duration as StdDuration;

use jiff::{SignedDuration, Timestamp};

/// A source of both wall-clock instants and elapsed time.
pub trait Clock: Send + Sync + std::fmt::Debug {
    /// The current UTC instant, used for persisted boundaries.
    fn now(&self) -> Timestamp;

    /// Time elapsed inside this process, used for scheduling arithmetic.
    ///
    /// A wall-clock jump must not change the result.
    fn elapsed(&self) -> StdDuration;
}

/// The production clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        Timestamp::now()
    }

    fn elapsed(&self) -> StdDuration {
        PROCESS_START.elapsed()
    }
}

static PROCESS_START: std::sync::LazyLock<std::time::Instant> =
    std::sync::LazyLock::new(std::time::Instant::now);

#[derive(Debug)]
struct ClockState {
    wall: Timestamp,
    elapsed: StdDuration,
}

/// A clock a test drives by hand.
#[derive(Clone, Debug)]
pub struct TestClock {
    instant: Arc<std::sync::Mutex<ClockState>>,
}

impl TestClock {
    /// Creates a clock starting at `start`.
    #[must_use]
    pub fn new(start: Timestamp) -> Self {
        Self {
            instant: Arc::new(std::sync::Mutex::new(ClockState {
                wall: start,
                elapsed: StdDuration::ZERO,
            })),
        }
    }

    /// Moves wall time and elapsed time forward together.
    ///
    /// # Panics
    /// Panics only if the internal mutex is poisoned, which cannot happen while
    /// this type is only reached through `&self`.
    pub fn advance(&self, by: SignedDuration) {
        let mut state = self
            .instant
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.wall += by;
        state.elapsed += StdDuration::from_secs(by.as_secs().unsigned_abs());
    }

    /// Moves only wall time, simulating a clock jump or a timezone change.
    ///
    /// # Panics
    /// Panics only if the internal mutex is poisoned.
    pub fn jump_wall(&self, by: SignedDuration) {
        let mut state = self
            .instant
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.wall += by;
    }
}

impl Clock for TestClock {
    fn now(&self) -> Timestamp {
        self.instant
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .wall
    }

    fn elapsed(&self) -> StdDuration {
        self.instant
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .elapsed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_clock_only_moves_when_told() {
        let start = Timestamp::UNIX_EPOCH;
        let clock = TestClock::new(start);
        assert_eq!(clock.now(), start);
        clock.advance(SignedDuration::from_mins(5));
        assert_eq!(clock.now(), start + SignedDuration::from_mins(5));
        assert_eq!(clock.elapsed(), StdDuration::from_mins(5));
    }

    #[test]
    fn a_wall_clock_jump_does_not_move_elapsed_time() {
        let clock = TestClock::new(Timestamp::UNIX_EPOCH);
        clock.jump_wall(SignedDuration::from_hours(3));
        assert_eq!(clock.elapsed(), StdDuration::ZERO);
        assert_eq!(
            clock.now(),
            Timestamp::UNIX_EPOCH + SignedDuration::from_hours(3)
        );
    }
}
