//! Port of `J/game/service/system/PveObjectiveSystem.java`.
//!
//! Sends the PVE win condition to both users on the first update, then again only when the
//! remaining seconds or the remaining objectives change.
//!
//! The match loop starts before the client has subscribed to its frame topic, and a topic message
//! is not replayed, so the first message can be lost. The client asks for the current value with
//! a `pveSync` input, answered by [`PveObjectiveSystem::send_current_to`].

use std::rc::Rc;

use super::game_system::GameSystem;
use crate::game::domain::pve::pve_win_condition::PveWinCondition;
use crate::game::dto::pve::pve_objective_dto::PveObjectiveDto;
use crate::game::service::game_context::GameContext;
use crate::game::service::pve::pve_session_sink::PveSessionSink;
use crate::game::service::pve_result_checker::PveResultChecker;

pub struct PveObjectiveSystem {
    result_checker: Rc<PveResultChecker>,
    sink: Rc<dyn PveSessionSink>,
    last_sent: Option<PveObjectiveDto>,
}

impl PveObjectiveSystem {
    pub fn new(result_checker: Rc<PveResultChecker>, sink: Rc<dyn PveSessionSink>) -> Self {
        Self {
            result_checker,
            sink,
            last_sent: None,
        }
    }

    /// Sends the current value to one user. The change detection of `update` is untouched.
    pub fn send_current_to(&self, game_context: &GameContext, user_id: i64) {
        let dto = self.build(game_context.get_frame_num(), game_context.get_tick_rate());
        self.sink.send_objective(user_id, &dto);
    }

    fn build(&self, frame_num: i32, tick_rate: i32) -> PveObjectiveDto {
        let win_condition = self.result_checker.get_win_condition();
        if win_condition == PveWinCondition::Survive {
            let remaining_frames =
                (self.result_checker.get_survive_frame_threshold(tick_rate) - frame_num).max(0);
            let remaining_seconds = (remaining_frames + tick_rate - 1) / tick_rate;
            return PveObjectiveDto::new(
                win_condition.into(),
                self.result_checker.get_survive_seconds(),
                remaining_seconds,
                0,
                0,
            );
        }
        PveObjectiveDto::new(
            win_condition.into(),
            0,
            0,
            self.result_checker.get_objectives_total(),
            self.result_checker.count_objectives_remaining(),
        )
    }
}

impl GameSystem for PveObjectiveSystem {
    fn update(&mut self, game_context: &GameContext) {
        let dto = self.build(game_context.get_frame_num(), game_context.get_tick_rate());
        let unchanged = self.last_sent.as_ref().is_some_and(|last_sent| {
            last_sent.remaining_seconds == dto.remaining_seconds
                && last_sent.objectives_remaining == dto.objectives_remaining
        });
        if unchanged {
            return;
        }

        self.sink.send_objective(self.sink.get_left_user_id(), &dto);
        self.sink
            .send_objective(self.sink.get_right_user_id(), &dto);
        self.last_sent = Some(dto);
    }
}
