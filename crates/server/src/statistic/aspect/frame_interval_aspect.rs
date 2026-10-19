//! Port of `J/statistic/aspect/FrameIntervalAspect.java`: the interval between the start of two
//! consecutive frames.
//!
//! [`TimedSystem`](super::update_time_aspect::TimedSystem) measures how long each system takes to
//! run, which is CPU work and does not move when scheduling degrades: a frame that starts late
//! still reports the same per-system durations. The interval measured here is the axis that does
//! move, so a loop running below its target frame rate becomes visible. The frame data system's
//! `early_update` runs exactly once per frame, at its top, so that is where the start is taken.

use std::sync::Arc;
use std::time::Instant;

use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::system::early_update_system::EarlyUpdateSystem;
use ac_sim::game::service::system::late_update_system::LateUpdateSystem;

use crate::statistic::service::statistic_service::StatisticRecorder;

pub struct FrameIntervalRecorder<T> {
    inner: T,
    recorder: Arc<StatisticRecorder>,
}

impl<T> FrameIntervalRecorder<T> {
    pub fn new(inner: T, recorder: Arc<StatisticRecorder>) -> Self {
        Self { inner, recorder }
    }
}

impl<T: EarlyUpdateSystem> EarlyUpdateSystem for FrameIntervalRecorder<T> {
    fn early_update(&mut self, game_context: &GameContext) {
        self.recorder.record_frame_start(Instant::now());
        self.inner.early_update(game_context);
    }
}

impl<T: LateUpdateSystem> LateUpdateSystem for FrameIntervalRecorder<T> {
    fn late_update(&mut self, game_context: &GameContext) {
        self.inner.late_update(game_context);
    }
}

#[cfg(test)]
mod tests {
    //! `FrameIntervalAspectTest`.

    use super::*;
    use crate::statistic::domain::game_result_builder::{FRAME_STATISTIC_NAME, GameResultBuilder};

    struct Nothing;

    impl EarlyUpdateSystem for Nothing {
        fn early_update(&mut self, _: &GameContext) {}
    }

    impl LateUpdateSystem for Nothing {
        fn late_update(&mut self, _: &GameContext) {}
    }

    #[test]
    fn every_frame_after_the_first_records_one_interval() {
        let recorder = StatisticRecorder::new();
        recorder.set_builder(GameResultBuilder::new(1, 2));
        let mut system = FrameIntervalRecorder::new(Nothing, recorder.clone());
        let context = GameContext::for_test();
        for _ in 0..3 {
            system.early_update(&context);
            system.late_update(&context);
        }
        let builder = recorder.snapshot().unwrap();
        assert_eq!(
            builder
                .update_time_statistic(FRAME_STATISTIC_NAME)
                .unwrap()
                .frame_num,
            2
        );
    }
}
