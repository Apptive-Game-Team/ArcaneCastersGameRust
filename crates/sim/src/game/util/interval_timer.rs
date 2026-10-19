//! Port of `J/game/util/IntervalTimer.java`.

/// Counts how often a fixed interval of game time has passed, carrying what is left over into the
/// next interval. A timer that resets to zero instead drops up to one frame per period, and how
/// much that is depends on the tick rate, so the same match would run slower at 20 FPS than at 60.
#[derive(Debug, Clone, Default)]
pub struct IntervalTimer {
    elapsed_seconds: f64,
}

// k frames of 1/rate seconds summed in floating point can land a hair below k/rate. Without
// this margin that frame would wait one more frame, which again depends on the tick rate.
const EPSILON_SECONDS: f64 = 1e-6;

impl IntervalTimer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one frame and returns how many whole intervals completed, usually 0 or 1. A long frame
    /// returns more than 1 so the caller catches up rather than losing the time. The interval may
    /// change between calls; the time already accumulated is kept.
    ///
    /// Panics when `interval_seconds` is not positive, as Java throws.
    pub fn advance(&mut self, delta_time: f32, interval_seconds: f32) -> i32 {
        assert!(
            interval_seconds > 0.0,
            "intervalSeconds must be positive: {interval_seconds}"
        );
        self.elapsed_seconds += delta_time as f64;
        let mut completed = 0;
        while self.elapsed_seconds + EPSILON_SECONDS >= interval_seconds as f64 {
            self.elapsed_seconds -= interval_seconds as f64;
            completed += 1;
        }
        completed
    }

    /// What a component's own float timer keeps after it fired at `timer >= interval`. The part
    /// of this frame that ran past the interval belongs to the next period. A timer that kept
    /// counting while it waited for something else (no target in range, an attack that did not go
    /// out) is past its interval by more than a frame; it fired late on purpose and starts over.
    pub fn carry_over(timer: f32, interval_seconds: f32, delta_time: f32) -> f32 {
        let overshoot = timer - interval_seconds;
        if overshoot <= 0.0 || overshoot >= delta_time {
            return 0.0;
        }
        overshoot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_once_per_interval_at_any_tick_rate() {
        for tick_rate in [20, 60] {
            let mut timer = IntervalTimer::new();
            let delta_time = 1.0 / tick_rate as f32;
            let fired: i32 = (0..tick_rate * 10)
                .map(|_| timer.advance(delta_time, 0.25))
                .sum();
            assert_eq!(fired, 40, "tick rate {tick_rate}");
        }
    }

    #[test]
    fn a_long_frame_catches_up() {
        let mut timer = IntervalTimer::new();
        assert_eq!(timer.advance(1.0, 0.25), 4);
    }

    #[test]
    fn carry_over_keeps_only_an_overshoot_shorter_than_a_frame() {
        assert_eq!(IntervalTimer::carry_over(1.02, 1.0, 0.05), 1.02 - 1.0);
        assert_eq!(IntervalTimer::carry_over(1.2, 1.0, 0.05), 0.0);
        assert_eq!(IntervalTimer::carry_over(0.9, 1.0, 0.05), 0.0);
    }
}
