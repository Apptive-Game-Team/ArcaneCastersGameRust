//! What the loop asks of the database at the end of a match and while it runs: Java's
//! `MmrService` and `UserService` (injected into `GameLoop`) and `StatisticAspect` (woven around
//! `MagicInputHandler`). `ac-sim` does no I/O, so the server crate implements this over `ac-data`.
//!
//! Every method is called on the session's loop thread, synchronously, as Java calls the
//! services. A panic raised here is caught like any other frame failure.

use crate::game::domain::bot::bot_persona::BotPersona;
use crate::game::dto::Master;
use crate::game::dto::result::result_mmr_dto::ResultMmrDto;

pub use super::mmr_service::{DEFAULT_MMR, RatingRef};

/// A rated match whose result has been decided and broadcast but not stored yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RatedMatch {
    pub left: RatingRef,
    pub right: RatingRef,
    pub result: ResultMmrDto,
}

/// The database writes that follow the result broadcast (Java's `persistAfterGameEnd` steps), in
/// the order they must run: the rating save, then `markOnline` for each id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameEndPersistence {
    pub rated_match: Option<RatedMatch>,
    pub mark_online: Vec<i64>,
}

pub trait SessionHooks {
    /// `MmrService.resolveRatingRef(participantId)`: the stored rating, or 1000 when there is
    /// none. `GameLoop.init` calls it once per side; the loop thread never calls it at match end.
    fn resolve_rating_ref(&self, participant_id: i64) -> RatingRef;

    /// `GameLoop.persistAfterGameEnd`: hands the writes that follow the result broadcast to the
    /// teardown executor, so the loop thread does not wait on them. Each write catches its own
    /// failure so the ones after it still run. `UserService.markOnline` skips bots (negative
    /// ids), as Java's service does.
    fn persist_after_game_end(&self, persistence: GameEndPersistence);

    /// `UserService.noviceProgress(userId)`: 0.5 to 1.0; bots and unknown users answer 1.0.
    fn novice_progress(&self, user_id: i64) -> f64;

    /// `BotPersonaService.findByParticipantIdOrDefault(participantId)`: the persona of a bot
    /// (negative id), or `BotPersona.DEFAULT` when there is none.
    fn bot_persona(&self, participant_id: i64) -> BotPersona;

    /// `StatisticAspect` after a successful cast: `StatisticService.saveMagic(context, userId,
    /// magicId)`. `master` is the casting side, for implementations that key the statistics by
    /// session rather than by user.
    fn save_magic(&self, master: Master, user_id: i64, magic_id: i64);
}

/// A session with no database: ratings stay at 1000, nothing is written. Tests and offline
/// contexts use it.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoSessionHooks;

impl SessionHooks for NoSessionHooks {
    fn resolve_rating_ref(&self, participant_id: i64) -> RatingRef {
        RatingRef {
            participant_id,
            storage_id: participant_id,
            bot: participant_id < 0,
            rating: DEFAULT_MMR,
        }
    }

    fn persist_after_game_end(&self, _persistence: GameEndPersistence) {}

    fn novice_progress(&self, _user_id: i64) -> f64 {
        1.0
    }

    fn bot_persona(&self, _participant_id: i64) -> BotPersona {
        BotPersona::default_persona()
    }

    fn save_magic(&self, _master: Master, _user_id: i64, _magic_id: i64) {}
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::cell::RefCell;
    use std::sync::Arc;

    use super::*;
    use crate::game::domain::session_object::test_support::RecordingSink;

    /// Records what the loop asked of the database (the Java tests verify the mocked services).
    #[derive(Default)]
    pub struct RecordingHooks {
        pub resolved: RefCell<Vec<i64>>,
        pub persisted: RefCell<Vec<GameEndPersistence>>,
        /// The number of `result` messages already sent each time `persist_after_game_end` ran,
        /// so a test can tell that the broadcast came first.
        pub results_sent_before_persist: RefCell<Vec<usize>>,
        pub sink: RefCell<Option<Arc<RecordingSink>>>,
        pub saved_magics: RefCell<Vec<(i64, i64)>>,
        pub persona_lookups: RefCell<Vec<i64>>,
        pub progress_lookups: RefCell<Vec<i64>>,
    }

    impl RecordingHooks {
        pub fn marked_online(&self) -> Vec<i64> {
            self.persisted
                .borrow()
                .iter()
                .flat_map(|persistence| persistence.mark_online.clone())
                .collect()
        }

        pub fn rated_matches(&self) -> Vec<RatedMatch> {
            self.persisted
                .borrow()
                .iter()
                .filter_map(|persistence| persistence.rated_match)
                .collect()
        }
    }

    impl SessionHooks for RecordingHooks {
        fn resolve_rating_ref(&self, participant_id: i64) -> RatingRef {
            self.resolved.borrow_mut().push(participant_id);
            NoSessionHooks.resolve_rating_ref(participant_id)
        }

        fn persist_after_game_end(&self, persistence: GameEndPersistence) {
            if let Some(sink) = self.sink.borrow().as_ref() {
                self.results_sent_before_persist
                    .borrow_mut()
                    .push(sink.count_of_type("result"));
            }
            self.persisted.borrow_mut().push(persistence);
        }

        fn novice_progress(&self, user_id: i64) -> f64 {
            self.progress_lookups.borrow_mut().push(user_id);
            0.5
        }

        fn bot_persona(&self, participant_id: i64) -> BotPersona {
            self.persona_lookups.borrow_mut().push(participant_id);
            BotPersona {
                hospitality: true,
                ..BotPersona::default_persona()
            }
        }

        fn save_magic(&self, _master: Master, user_id: i64, magic_id: i64) {
            self.saved_magics.borrow_mut().push((user_id, magic_id));
        }
    }
}
