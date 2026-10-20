//! What the loop asks of the database at the end of a match and while it runs: Java's
//! `MmrService` and `UserService` (injected into `GameLoop`) and `StatisticAspect` (woven around
//! `MagicInputHandler`). `ac-sim` does no I/O, so the server crate implements this over `ac-data`.
//!
//! Every method is called on the session's loop thread, synchronously, as Java calls the
//! services. A panic raised here is caught like any other frame failure.

use crate::game::domain::bot::bot_persona::BotPersona;
use crate::game::dto::Master;
use crate::game::dto::result::result_mmr_dto::ResultMmrDto;
use crate::game::dto::result::result_type::ResultType;

pub const DEFAULT_MMR: i16 = 1000;

pub trait SessionHooks {
    /// `MmrService.fetchRating(participantId)`: the stored rating, or 1000 when there is none.
    fn fetch_rating(&self, participant_id: i64) -> i16;

    /// `MmrService.updateMatchResult(leftId, rightId, outcomeLeft)`: computes and stores both
    /// new ratings and returns the old and new values.
    fn update_match_result(
        &self,
        left_user_id: i64,
        right_user_id: i64,
        outcome_left: ResultType,
    ) -> ResultMmrDto;

    /// `UserService.markOnline(userId)`. Bots (negative ids) are skipped by the implementation,
    /// as Java's service skips them.
    fn mark_online(&self, user_id: i64);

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
    fn fetch_rating(&self, _participant_id: i64) -> i16 {
        DEFAULT_MMR
    }

    fn update_match_result(
        &self,
        left_user_id: i64,
        right_user_id: i64,
        _outcome_left: ResultType,
    ) -> ResultMmrDto {
        let left = self.fetch_rating(left_user_id);
        let right = self.fetch_rating(right_user_id);
        ResultMmrDto {
            last_left_mmr: left,
            last_right_mmr: right,
            new_left_mmr: left,
            new_right_mmr: right,
        }
    }

    fn mark_online(&self, _user_id: i64) {}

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
    use std::cell::{Cell, RefCell};

    use super::*;

    /// Records what the loop asked of the database (the Java tests verify the mocked services).
    #[derive(Debug, Default)]
    pub struct RecordingHooks {
        pub marked_online: RefCell<Vec<i64>>,
        pub match_results: Cell<usize>,
        pub last_outcome: Cell<Option<ResultType>>,
        pub saved_magics: RefCell<Vec<(i64, i64)>>,
        pub persona_lookups: RefCell<Vec<i64>>,
        pub progress_lookups: RefCell<Vec<i64>>,
    }

    impl SessionHooks for RecordingHooks {
        fn fetch_rating(&self, _participant_id: i64) -> i16 {
            DEFAULT_MMR
        }

        fn update_match_result(
            &self,
            _left_user_id: i64,
            _right_user_id: i64,
            outcome_left: ResultType,
        ) -> ResultMmrDto {
            self.match_results.set(self.match_results.get() + 1);
            self.last_outcome.set(Some(outcome_left));
            ResultMmrDto {
                last_left_mmr: 0,
                last_right_mmr: 0,
                new_left_mmr: 0,
                new_right_mmr: 0,
            }
        }

        fn mark_online(&self, user_id: i64) {
            self.marked_online.borrow_mut().push(user_id);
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
