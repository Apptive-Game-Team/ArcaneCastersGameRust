//! The simulation's [`SessionHooks`] over the database: Java's `MmrService` and `UserService`
//! (injected into `GameLoop`) and `StatisticAspect` (woven around `MagicInputHandler`).
//!
//! One per session, used on its loop thread. A failed query panics with the error, which the loop
//! catches at the same boundary where Java's exception would end the frame.

use std::sync::Arc;

use ac_data::game::mmr_service::RatingRef as StoredRatingRef;
use ac_sim::game::domain::bot::bot_persona::BotPersona;
use ac_sim::game::dto::Master;
use ac_sim::game::service::session_hooks::{GameEndPersistence, RatingRef, SessionHooks};
use tracing::warn;

use super::end_persistence::{EndPersistence, EndStep};
use crate::game::service::bot::bot_control::to_sim_persona;
use crate::statistic::service::statistic_service::StatisticRecorder;
use crate::store::GameStore;

pub struct DatabaseSessionHooks {
    store: Arc<dyn GameStore>,
    statistics: Arc<StatisticRecorder>,
    end_persistence: Arc<EndPersistence>,
}

impl DatabaseSessionHooks {
    pub fn new(
        store: Arc<dyn GameStore>,
        statistics: Arc<StatisticRecorder>,
        end_persistence: Arc<EndPersistence>,
    ) -> Self {
        Self {
            store,
            statistics,
            end_persistence,
        }
    }
}

pub fn to_sim_rating_ref(resolved: StoredRatingRef) -> RatingRef {
    RatingRef {
        participant_id: resolved.participant_id,
        storage_id: resolved.storage_id,
        bot: resolved.bot,
        rating: resolved.rating,
    }
}

fn stored(rating_ref: RatingRef) -> StoredRatingRef {
    StoredRatingRef {
        participant_id: rating_ref.participant_id,
        storage_id: rating_ref.storage_id,
        bot: rating_ref.bot,
        rating: rating_ref.rating,
    }
}

impl SessionHooks for DatabaseSessionHooks {
    fn resolve_rating_ref(&self, participant_id: i64) -> RatingRef {
        to_sim_rating_ref(
            self.store
                .resolve_rating_ref(participant_id)
                .unwrap_or_else(|error| panic!("{error}")),
        )
    }

    fn persist_after_game_end(&self, persistence: GameEndPersistence) {
        let mut steps: Vec<EndStep> = Vec::new();
        if let Some(rated_match) = persistence.rated_match {
            let store = self.store.clone();
            steps.push(Box::new(move || {
                if let Err(error) = store.save_match_result(
                    stored(rated_match.left),
                    stored(rated_match.right),
                    rated_match.result.new_left_mmr,
                    rated_match.result.new_right_mmr,
                ) {
                    warn!("[GameEnd] Failed to save the match result: {error}");
                }
            }));
        }
        for user_id in persistence.mark_online {
            let store = self.store.clone();
            steps.push(Box::new(move || {
                if let Err(error) = store.mark_online(user_id) {
                    warn!("[GameEnd] Failed to mark a user online; userId: {user_id}: {error}");
                }
            }));
        }
        self.end_persistence.persist_after_game_end(steps);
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
