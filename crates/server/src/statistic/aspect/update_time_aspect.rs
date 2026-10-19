//! Port of `J/statistic/aspect/UpdateTimeAspect.java`: how long each system's `update` takes.

use std::sync::Arc;
use std::time::Instant;

use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::system::game_system::GameSystem;

use crate::statistic::service::statistic_service::StatisticRecorder;

/// A system whose every `update` is timed into the session's statistics under `name`, the simple
/// class name of the Java system.
pub struct TimedSystem {
    name: &'static str,
    inner: Box<dyn GameSystem>,
    recorder: Arc<StatisticRecorder>,
}

impl TimedSystem {
    pub fn new(
        name: &'static str,
        inner: Box<dyn GameSystem>,
        recorder: Arc<StatisticRecorder>,
    ) -> Box<Self> {
        Box::new(Self {
            name,
            inner,
            recorder,
        })
    }
}

impl GameSystem for TimedSystem {
    fn update(&mut self, game_context: &GameContext) {
        let start = Instant::now();
        self.inner.update(game_context);
        let elapsed_nanos = start.elapsed().as_nanos() as i64;
        self.recorder.add_interval(self.name, elapsed_nanos);
    }
}

#[cfg(test)]
mod tests {
    //! `UpdateTimeAspectTest`.

    use super::*;
    use crate::statistic::domain::game_result_builder::GameResultBuilder;

    struct Sleeper;

    impl GameSystem for Sleeper {
        fn update(&mut self, _: &GameContext) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn records_each_update_under_the_system_name() {
        let recorder = StatisticRecorder::new();
        recorder.set_builder(GameResultBuilder::new(1, 2));
        let mut system = TimedSystem::new("PhysicSystem", Box::new(Sleeper), recorder.clone());
        let context = GameContext::for_test();
        system.update(&context);
        system.update(&context);

        let builder = recorder.snapshot().unwrap();
        let statistic = builder.update_time_statistic("PhysicSystem").unwrap();
        assert_eq!(statistic.frame_num, 2);
        assert!(statistic.min_interval >= 2_000_000);
    }

    #[test]
    fn a_session_without_a_builder_records_nothing() {
        let recorder = StatisticRecorder::new();
        let mut system = TimedSystem::new("PhysicSystem", Box::new(Sleeper), recorder.clone());
        system.update(&GameContext::for_test());
        assert!(recorder.snapshot().is_none());
    }
}
