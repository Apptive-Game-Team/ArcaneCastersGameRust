//! Port of `J/game/service/ResultChecker.java`.
//!
//! `PveResultChecker` extends the Java class and overrides `checkResult`, so the port follows the
//! rule for a subclassed base with state: [`ResultCheckerBase`] holds the fields, the
//! [`ResultChecker`] trait holds the methods with Java's bodies as defaults, and
//! [`StandardResultChecker`] is the plain Java class. A PVE checker embeds the base, overrides
//! `check_result`, and is found again with `as_any().downcast_ref()`.

use std::any::Any;
use std::cell::Cell;
use std::sync::Arc;

use tracing::info;

use crate::game::domain::session_object::SessionObject;
use crate::game::dto::Master;
use crate::game::dto::frame_message::FrameMessage;
use crate::game::dto::result::result_dto::ResultDto;
use crate::game::dto::result::result_mmr_dto::ResultMmrDto;
use crate::game::dto::result::result_type::ResultType;

#[derive(Debug)]
pub struct ResultCheckerBase {
    session_object: Arc<SessionObject>,
    loser: Cell<Option<Master>>,
    is_end: Cell<bool>,
    end_reason: Cell<Option<&'static str>>,
}

impl ResultCheckerBase {
    pub fn new(session_object: Arc<SessionObject>) -> Self {
        Self {
            session_object,
            loser: Cell::new(None),
            is_end: Cell::new(false),
            end_reason: Cell::new(None),
        }
    }
}

pub trait ResultChecker: Any {
    fn base(&self) -> &ResultCheckerBase;
    fn as_any(&self) -> &dyn Any;

    fn get_session_object(&self) -> &Arc<SessionObject> {
        &self.base().session_object
    }

    fn get_loser(&self) -> Option<Master> {
        self.base().loser.get()
    }

    /// `setEnd(boolean)`.
    fn set_is_end(&self, is_end: bool) {
        self.base().is_end.set(is_end);
    }

    fn set_end(&self) {
        self.base().is_end.set(true);
    }

    fn end_after_failure(&self) {
        // 이미 결정된 승패와 항복 사유는 종료 처리 중 오류가 나도 보존한다.
        if !self.check_result() {
            self.base().end_reason.set(Some("LOOP_FAILURE"));
            self.set_end();
        }
    }

    /// Ends the match; the first loser named stays the loser.
    fn set_loser(&self, loser: Master) {
        let base = self.base();
        base.is_end.set(true);
        if base.loser.get().is_some() {
            return;
        }
        base.loser.set(Some(loser));
        let session = self.get_session_object();
        let loser_id = if loser == Master::LeftPlayer {
            session.get_left_user_id()
        } else {
            session.get_right_user_id()
        };
        if session.is_disconnected(loser_id) {
            base.end_reason.set(Some("DISCONNECT"));
        }
    }

    fn surrender(&self, loser: Master) {
        if self.check_result() {
            return;
        }
        self.set_loser(loser);
        self.base().end_reason.set(Some("SURRENDER"));
    }

    fn get_end_reason(&self) -> Option<&'static str> {
        self.base().end_reason.get()
    }

    fn get_winner_id(&self) -> i64 {
        let session_object = self.get_session_object();
        if self.get_loser() == Some(Master::LeftPlayer) {
            session_object.get_right_user_id()
        } else {
            session_object.get_left_user_id()
        }
    }

    fn check_result(&self) -> bool {
        self.base().is_end.get()
    }

    fn broadcast_result(&self, mmr_dto: ResultMmrDto) {
        let loser = self.get_loser();
        let result_dto = match loser {
            None => ResultDto::new(ResultType::Draw, ResultType::Draw, mmr_dto),
            Some(loser) => ResultDto::new(
                if loser == Master::LeftPlayer {
                    ResultType::Lose
                } else {
                    ResultType::Win
                },
                if loser == Master::RightPlayer {
                    ResultType::Lose
                } else {
                    ResultType::Win
                },
                mmr_dto,
            ),
        };

        let session_object = self.get_session_object();
        session_object.send_frame_info(
            session_object.get_right_user_id(),
            FrameMessage::Result(&result_dto),
        );
        session_object.send_frame_info(
            session_object.get_left_user_id(),
            FrameMessage::Result(&result_dto),
        );

        info!(
            "[Game Result] leftUser: {} {:?}, rightUser: {} {:?}",
            session_object.get_left_user_id(),
            result_dto.left_player,
            session_object.get_right_user_id(),
            result_dto.right_player
        );
    }
}

/// `new ResultChecker(sessionObject)`.
#[derive(Debug)]
pub struct StandardResultChecker {
    base: ResultCheckerBase,
}

impl StandardResultChecker {
    pub fn new(session_object: Arc<SessionObject>) -> Self {
        Self {
            base: ResultCheckerBase::new(session_object),
        }
    }
}

impl ResultChecker for StandardResultChecker {
    fn base(&self) -> &ResultCheckerBase {
        &self.base
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::session_object::SessionConfig;
    use crate::game::domain::session_object::test_support::RecordingSink;

    #[test]
    fn keeps_the_first_loser_and_tells_both_players() {
        let sink = Arc::new(RecordingSink::default());
        let session = SessionObject::new(SessionConfig::new("s", 1, 2), sink.clone());
        let checker = StandardResultChecker::new(session);

        assert!(!checker.check_result());
        checker.set_loser(Master::LeftPlayer);
        checker.set_loser(Master::RightPlayer);
        assert!(checker.check_result());
        assert_eq!(checker.get_loser(), Some(Master::LeftPlayer));
        assert_eq!(checker.get_winner_id(), 2);

        checker.broadcast_result(ResultMmrDto {
            last_left_mmr: 1,
            last_right_mmr: 2,
            new_left_mmr: 3,
            new_right_mmr: 4,
        });
        let sent = sink.sent.lock().unwrap();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0].0, "/game/s/frameInfos/2");
        assert_eq!(sent[0].1["leftPlayer"], "Lose");
        assert_eq!(sent[0].1["rightPlayer"], "Win");
    }

    #[test]
    fn surrender_preserves_the_first_result_and_reason() {
        let session = SessionObject::new(
            SessionConfig::new("s", 1, 2),
            Arc::new(RecordingSink::default()),
        );
        let checker = StandardResultChecker::new(session.clone());
        checker.surrender(Master::LeftPlayer);
        checker.surrender(Master::RightPlayer);
        assert_eq!(checker.get_loser(), Some(Master::LeftPlayer));
        assert_eq!(checker.get_end_reason(), Some("SURRENDER"));
        let normal = StandardResultChecker::new(session.clone());
        normal.set_loser(Master::RightPlayer);
        normal.surrender(Master::LeftPlayer);
        assert_eq!(normal.get_loser(), Some(Master::RightPlayer));
        assert_eq!(normal.get_end_reason(), None);
        let draw = StandardResultChecker::new(session);
        draw.set_end();
        draw.surrender(Master::LeftPlayer);
        assert_eq!(draw.get_loser(), None);
        assert_eq!(draw.get_end_reason(), None);
    }

    #[test]
    fn no_loser_is_a_draw() {
        let sink = Arc::new(RecordingSink::default());
        let session = SessionObject::new(SessionConfig::new("s", 1, 2), sink.clone());
        let checker = StandardResultChecker::new(session);
        checker.set_end();
        checker.broadcast_result(ResultMmrDto {
            last_left_mmr: 0,
            last_right_mmr: 0,
            new_left_mmr: 0,
            new_right_mmr: 0,
        });
        assert_eq!(sink.sent.lock().unwrap()[0].1["leftPlayer"], "Draw");
    }
}
