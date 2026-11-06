//! Port of `J/game/service/system/SyncFrameDataSystem.java`.

use std::rc::Rc;

use super::early_update_system::EarlyUpdateSystem;
use super::frame_data_system::FrameDataSystem;
use super::late_update_system::LateUpdateSystem;
use crate::game::dto::frame::snapshot_response_dto::SnapshotResponseDto;
use crate::game::dto::frame_message::FrameMessage;
use crate::game::service::game_context::GameContext;
use crate::game::service::game_loop::{self, LastSnapshot};

/// The frame system of a match: on a sync frame it sends a full snapshot instead of the frame
/// message. Java reads the snapshot through `gameContext.getGameLoop().getLastSnapshot(userId)`;
/// the port hands the system the loop's [`LastSnapshot`] when the loop builds it.
#[derive(Debug)]
pub struct SyncFrameDataSystem {
    base: FrameDataSystem,
    last_snapshot: Rc<LastSnapshot>,
}

impl SyncFrameDataSystem {
    pub fn new(last_snapshot: Rc<LastSnapshot>) -> Self {
        Self {
            base: FrameDataSystem::new(),
            last_snapshot,
        }
    }

    pub fn frame_data_system(&self) -> &FrameDataSystem {
        &self.base
    }
}

impl EarlyUpdateSystem for SyncFrameDataSystem {
    fn early_update(&mut self, game_context: &GameContext) {
        self.base.early_update(game_context);
    }
}

impl LateUpdateSystem for SyncFrameDataSystem {
    fn late_update(&mut self, game_context: &GameContext) {
        if !game_context.get_game_timer().is_paused()
            && !game_loop::is_sync_frame(game_context.get_frame_num(), game_context.get_tick_rate())
        {
            self.base.late_update(game_context);
            return;
        }
        let Some(session_object) = game_context.get_session_object() else {
            return;
        };
        let tick_rate = game_context.get_tick_rate();

        let left_snapshot_response_dto = self
            .last_snapshot
            .get_last_snapshot(game_context, session_object.get_left_user_id());
        let right_snapshot_response_dto = self
            .last_snapshot
            .get_last_snapshot(game_context, session_object.get_right_user_id());

        if let Some(left) = self.base.get_left_frame_info_dto() {
            let sync = left.to_sync_dto(left_snapshot_response_dto.clone(), tick_rate);
            session_object
                .send_frame_info(session_object.get_left_user_id(), FrameMessage::Sync(&sync));
        }
        if let Some(right) = self.base.get_right_frame_info_dto() {
            let sync = right.to_sync_dto(right_snapshot_response_dto, tick_rate);
            session_object.send_frame_info(
                session_object.get_right_user_id(),
                FrameMessage::Sync(&sync),
            );
        }

        // Broadcast sync info to spectators (userId = 0). Use the left player's snapshot as the
        // canonical state for spectators, minus the hand: SnapshotResponseDto carries myCards, so
        // sending the left player's snapshot as it stands hands every spectator that player's
        // cards. create_broadcast_dto zeroes updatedMana for the same reason.
        if let Some(broadcast) = self.base.get_broadcast_frame_info_dto() {
            let sync = broadcast.to_sync_dto(without_hand(left_snapshot_response_dto), tick_rate);
            session_object.broadcast_frame_info(FrameMessage::Sync(&sync));
        }
    }
}

fn without_hand(snapshot_response_dto: SnapshotResponseDto) -> SnapshotResponseDto {
    SnapshotResponseDto {
        my_cards: Vec::new(),
        ..snapshot_response_dto
    }
}

#[cfg(test)]
mod tests {
    //! `SyncFrameDataSystemBroadcastTest`.

    use std::sync::Arc;

    use super::*;
    use crate::game::domain::session_object::test_support::{RecordingSink, SwitchableRegistry};
    use crate::game::domain::session_object::{SessionConfig, SessionObject};

    const BROADCAST_DESTINATION: &str = "/game/session-1/frameInfos/0";
    const TICK_RATE: i32 = 20;
    // Half a second in: a sync frame that is not the first one.
    const SYNC_FRAME: i32 = TICK_RATE / 2;

    fn run(subscribed: bool) -> Arc<RecordingSink> {
        let sink = Arc::new(RecordingSink::default());
        let registry = Arc::new(SwitchableRegistry::default());
        registry.set(subscribed);
        let session = SessionObject::new(SessionConfig::new("session-1", 11, 22), sink.clone());
        session.set_spectator_subscription_registry(Some(registry));
        let context = GameContext::for_test();
        context.set_tick_rate(TICK_RATE).unwrap();
        context.init(session);
        context.set_frame_num(SYNC_FRAME);
        {
            let session_data = context.get_game_session_data();
            session_data.left_player_data.borrow_mut().cards = vec![2, 1];
            session_data.right_player_data.borrow_mut().cards = vec![4];
        }
        let last_snapshot = Rc::new(LastSnapshot::default());
        last_snapshot.build(&context);

        let mut system = SyncFrameDataSystem::new(last_snapshot);
        system.early_update(&context);
        system.late_update(&context);
        sink
    }

    #[test]
    fn sends_spectators_a_sync_frame_without_any_player_hand() {
        let sink = run(true);
        let broadcast = sink.sent_to(BROADCAST_DESTINATION);
        assert_eq!(broadcast.len(), 1);
        let broadcast = &broadcast[0];
        assert_eq!(broadcast["type"], "sync");
        assert_eq!(
            broadcast["snapshotResponseDto"]["myCards"],
            serde_json::json!([])
        );
        assert_eq!(broadcast["updatedMana"], 0);
        assert_eq!(broadcast["snapshotResponseDto"]["frame"], SYNC_FRAME);
        assert_eq!(broadcast["tickRate"], TICK_RATE);
    }

    #[test]
    fn keeps_sending_each_player_their_own_hand() {
        let sink = run(true);
        assert_eq!(
            sink.sent_to("/game/session-1/frameInfos/11")[0]["snapshotResponseDto"]["myCards"],
            serde_json::json!([2, 1])
        );
        assert_eq!(
            sink.sent_to("/game/session-1/frameInfos/22")[0]["snapshotResponseDto"]["myCards"],
            serde_json::json!([4])
        );
    }

    #[test]
    fn sends_no_spectator_sync_frame_when_nobody_is_subscribed() {
        let sink = run(false);
        assert!(sink.sent_to(BROADCAST_DESTINATION).is_empty());
        assert_eq!(sink.count_of_type("sync"), 2);
    }
}
