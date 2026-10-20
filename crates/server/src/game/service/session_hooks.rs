//! The simulation's [`SessionHooks`] over the database: Java's `MmrService` and `UserService`
//! (injected into `GameLoop`) and `StatisticAspect` (woven around `MagicInputHandler`).
//!
//! One per session, used on its loop thread. A failed query panics with the error, which the loop
//! catches at the same boundary where Java's exception would end the frame.

use std::sync::Arc;

use ac_data::game::mmr_service::ResultType as RecordedResultType;
use ac_sim::game::domain::bot::bot_persona::BotPersona;
use ac_sim::game::dto::Master;
use ac_sim::game::dto::result::result_mmr_dto::ResultMmrDto;
use ac_sim::game::dto::result::result_type::ResultType;
use ac_sim::game::service::session_hooks::SessionHooks;

use crate::game::service::bot::bot_control::to_sim_persona;
use crate::statistic::service::statistic_service::StatisticRecorder;
use crate::store::GameStore;

pub struct DatabaseSessionHooks {
    store: Arc<dyn GameStore>,
    statistics: Arc<StatisticRecorder>,
}

impl DatabaseSessionHooks {
    pub fn new(store: Arc<dyn GameStore>, statistics: Arc<StatisticRecorder>) -> Self {
        Self { store, statistics }
    }
}

fn recorded(outcome: ResultType) -> RecordedResultType {
    match outcome {
        ResultType::Win => RecordedResultType::Win,
        ResultType::Lose => RecordedResultType::Lose,
        ResultType::Draw => RecordedResultType::Draw,
    }
}

impl SessionHooks for DatabaseSessionHooks {
    fn fetch_rating(&self, participant_id: i64) -> i16 {
        self.store
            .fetch_rating(participant_id)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    fn update_match_result(
        &self,
        left_user_id: i64,
        right_user_id: i64,
        outcome_left: ResultType,
    ) -> ResultMmrDto {
        let result = self
            .store
            .update_match_result(left_user_id, right_user_id, recorded(outcome_left))
            .unwrap_or_else(|error| panic!("{error}"));
        ResultMmrDto {
            last_left_mmr: result.rating_a,
            last_right_mmr: result.rating_b,
            new_left_mmr: result.new_a,
            new_right_mmr: result.new_b,
        }
    }

    fn mark_online(&self, user_id: i64) {
        self.store
            .mark_online(user_id)
            .unwrap_or_else(|error| panic!("{error}"));
    }

    fn novice_progress(&self, user_id: i64) -> f64 {
        self.store
            .novice_progress(user_id)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    fn bot_persona(&self, participant_id: i64) -> BotPersona {
        let persona = self
            .store
            .find_bot_persona_or_default(participant_id)
            .unwrap_or_else(|error| panic!("{error}"));
        to_sim_persona(persona)
    }

    fn save_magic(&self, _master: Master, user_id: i64, magic_id: i64) {
        self.statistics.record_magic(user_id, magic_id);
    }
}
