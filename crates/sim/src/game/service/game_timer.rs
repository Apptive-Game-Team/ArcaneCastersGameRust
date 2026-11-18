//! Port of `J/game/service/GameTimer.java`.

use std::cell::Cell;
use std::rc::Rc;

use thiserror::Error;

use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::domain::parameters::Parameters;

/// `System.currentTimeMillis()`, injectable so tests control the match clock.
pub trait Clock {
    fn current_time_millis(&self) -> i64;
}

/// The wall clock.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn current_time_millis(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("Duration must be positive.")]
pub struct NonPositiveDuration;

/// The match clock: wall time, not game time, as in Java.
pub struct GameTimer {
    clock: Rc<dyn Clock>,
    start_time: i64,
    end_time: Cell<i64>,
    paused_at: Cell<Option<i64>>,
    duration: i64,
    fever_time_duration: i64,
}

impl GameTimer {
    /// 준비에 소비한 실제 시간을 제외하고 경기 시작 시 전체 시간을 부여한다.
    pub fn restart_countdown(&self) {
        self.end_time
            .set(self.clock.current_time_millis() + self.duration);
        self.paused_at.set(None);
    }

    /// Reads `game.duration` and `game.fever_duration` (milliseconds). Panics when a row is
    /// missing, as Java's constructor throws.
    pub fn new(parameters: &Parameters, clock: Rc<dyn Clock>) -> Self {
        let game_parameters = parameters.object(GameObjectKey::Game);
        let duration = game_parameters.long_value(ParameterKey::Duration);
        let fever_time_duration = game_parameters.long_value(ParameterKey::FeverDuration);
        Self::with_durations(duration, fever_time_duration, clock)
    }

    pub fn with_durations(duration: i64, fever_time_duration: i64, clock: Rc<dyn Clock>) -> Self {
        let start_time = clock.current_time_millis();
        Self {
            clock,
            start_time,
            end_time: Cell::new(start_time + duration),
            paused_at: Cell::new(None),
            duration,
            fever_time_duration,
        }
    }

    pub fn get_remaining_time_millis(&self) -> i64 {
        self.end_time.get()
            - self
                .paused_at
                .get()
                .unwrap_or_else(|| self.clock.current_time_millis())
    }

    pub fn is_paused(&self) -> bool {
        self.paused_at.get().is_some()
    }

    pub fn set_paused(&self, paused: bool) {
        match (self.paused_at.get(), paused) {
            (None, true) => self.paused_at.set(Some(self.clock.current_time_millis())),
            (Some(start), false) => {
                let elapsed = (self.clock.current_time_millis() - start).max(0);
                self.end_time.set(self.end_time.get() + elapsed);
                self.paused_at.set(None);
            }
            _ => {}
        }
    }

    /// Session initialization only; ordinary matches keep their database duration.
    pub fn override_duration(&mut self, duration_millis: i64) -> Result<(), NonPositiveDuration> {
        if duration_millis <= 0 {
            return Err(NonPositiveDuration);
        }
        self.duration = duration_millis;
        self.start_time = self.clock.current_time_millis();
        self.end_time.set(self.start_time + self.duration);
        self.paused_at.set(None);
        Ok(())
    }

    pub fn get_remaining_time_seconds(&self) -> i64 {
        self.get_remaining_time_millis() / 1000
    }

    pub fn is_end(&self) -> bool {
        self.get_remaining_time_millis() <= 0
    }

    pub fn is_fever_time(&self) -> bool {
        self.get_remaining_time_millis() < self.fever_time_duration
    }

    pub fn get_start_time(&self) -> i64 {
        self.start_time
    }

    pub fn get_duration(&self) -> i64 {
        self.duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ManualClock(Cell<i64>);

    impl Clock for ManualClock {
        fn current_time_millis(&self) -> i64 {
            self.0.get()
        }
    }

    #[test]
    fn countdown_excludes_paused_wall_time() {
        let clock = Rc::new(ManualClock(Cell::new(1_000)));
        let timer = GameTimer::with_durations(5_000, 1_000, clock.clone());
        clock.0.set(2_000);
        timer.set_paused(true);
        clock.0.set(12_000);
        timer.set_paused(true);
        assert_eq!(timer.get_remaining_time_millis(), 4_000);
        timer.set_paused(false);
        clock.0.set(13_000);
        assert_eq!(timer.get_remaining_time_millis(), 3_000);
    }

    #[test]
    fn counts_down_and_enters_fever() {
        let clock = Rc::new(ManualClock(Cell::new(1_000)));
        let mut timer = GameTimer::with_durations(180_000, 60_000, clock.clone());
        assert_eq!(timer.get_remaining_time_seconds(), 180);
        assert!(!timer.is_fever_time());

        clock.0.set(1_000 + 120_001);
        assert!(timer.is_fever_time());
        assert!(!timer.is_end());

        clock.0.set(1_000 + 180_000);
        assert!(timer.is_end());

        assert_eq!(timer.override_duration(0), Err(NonPositiveDuration));
        timer.override_duration(5_000).unwrap();
        assert_eq!(timer.get_remaining_time_millis(), 5_000);
    }
}
