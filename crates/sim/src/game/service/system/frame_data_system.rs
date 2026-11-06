//! Port of `J/game/service/system/FrameDataSystem.java`.

use super::early_update_system::EarlyUpdateSystem;
use super::late_update_system::LateUpdateSystem;
use crate::game::dto::card_info_dto::CardInfoDto;
use crate::game::dto::frame::frame_info_dto::FrameInfoDto;
use crate::game::dto::frame::game_event_dto::GameEventDto;
use crate::game::dto::frame_message::FrameMessage;
use crate::game::service::game_context::GameContext;

/// Builds each player's frame message at the top of the frame (charging mana and drawing cards
/// on the way) and sends it at the bottom.
#[derive(Debug, Default)]
pub struct FrameDataSystem {
    left_frame_info_dto: Option<FrameInfoDto>,
    right_frame_info_dto: Option<FrameInfoDto>,
    // None whenever the session has no spectator subscribed: the broadcast payload is not worth
    // assembling for a message the broker would drop. Checked again every frame, so a spectator
    // that subscribes mid match is served from the next frame on.
    broadcast_frame_info_dto: Option<FrameInfoDto>,
}

impl FrameDataSystem {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_left_frame_info_dto(&self) -> Option<&FrameInfoDto> {
        self.left_frame_info_dto.as_ref()
    }

    pub fn get_right_frame_info_dto(&self) -> Option<&FrameInfoDto> {
        self.right_frame_info_dto.as_ref()
    }

    pub fn get_broadcast_frame_info_dto(&self) -> Option<&FrameInfoDto> {
        self.broadcast_frame_info_dto.as_ref()
    }

    pub(crate) fn has_spectators(game_context: &GameContext) -> bool {
        game_context
            .get_session_object()
            .is_some_and(|session_object| session_object.has_spectators())
    }
}

impl EarlyUpdateSystem for FrameDataSystem {
    fn early_update(&mut self, game_context: &GameContext) {
        let objects_info_dto = game_context.get_objects_info_dto();
        let timer = game_context.get_game_timer();
        let remaining_time = timer.get_remaining_time_seconds();
        let paused = timer.is_paused();
        drop(timer);
        let events = game_context.drain_events::<GameEventDto>();

        let session_data = game_context.get_game_session_data();
        let left_player_hp = session_data.left_player_data.borrow().hp;
        let right_player_hp = session_data.right_player_data.borrow().hp;

        let mut left_frame_info_dto = FrameInfoDto::new(
            remaining_time,
            CardInfoDto::default(),
            objects_info_dto.clone(),
            left_player_hp,
            right_player_hp,
            events.clone(),
        );
        let mut right_frame_info_dto = FrameInfoDto::new(
            remaining_time,
            CardInfoDto::default(),
            objects_info_dto.clone(),
            left_player_hp,
            right_player_hp,
            events.clone(),
        );
        self.broadcast_frame_info_dto = if Self::has_spectators(game_context) {
            Some(FrameInfoDto::create_broadcast_dto(
                remaining_time,
                objects_info_dto,
                left_player_hp,
                right_player_hp,
                events,
            ))
        } else {
            None
        };

        left_frame_info_dto.practice_paused = paused;
        right_frame_info_dto.practice_paused = paused;
        if let Some(broadcast) = &mut self.broadcast_frame_info_dto {
            broadcast.practice_paused = paused;
        }

        let delta_time = game_context.get_delta_time();
        for (player_data, frame_info_dto) in [
            (&session_data.left_player_data, &mut left_frame_info_dto),
            (&session_data.right_player_data, &mut right_frame_info_dto),
        ] {
            let mut player_data = player_data.borrow_mut();
            // Charge Mana
            if !paused {
                let mut mana_charger = player_data.mana_charger.clone();
                mana_charger.charge_mana(&mut player_data, delta_time);
                player_data.mana_charger = mana_charger;
            }
            // Mana
            frame_info_dto.updated_mana = player_data.mana;
        }

        // Draw Cards
        if !paused {
            for (deck, player_data, frame_info_dto) in [
                (
                    &session_data.left_card_deck,
                    &session_data.left_player_data,
                    &mut left_frame_info_dto,
                ),
                (
                    &session_data.right_card_deck,
                    &session_data.right_player_data,
                    &mut right_frame_info_dto,
                ),
            ] {
                if let Some(deck) = deck.borrow_mut().as_mut() {
                    deck.draw_card(
                        &mut player_data.borrow_mut(),
                        &mut frame_info_dto.cards,
                        delta_time,
                    );
                }
            }
        }
        self.left_frame_info_dto = Some(left_frame_info_dto);
        self.right_frame_info_dto = Some(right_frame_info_dto);
    }
}

impl LateUpdateSystem for FrameDataSystem {
    fn late_update(&mut self, game_context: &GameContext) {
        let Some(session_object) = game_context.get_session_object() else {
            return;
        };

        // Send Frame Info To Client
        if let Some(dto) = &self.left_frame_info_dto {
            session_object
                .send_frame_info(session_object.get_left_user_id(), FrameMessage::Frame(dto));
        }
        if let Some(dto) = &self.right_frame_info_dto {
            session_object
                .send_frame_info(session_object.get_right_user_id(), FrameMessage::Frame(dto));
        }

        if let Some(dto) = &self.broadcast_frame_info_dto {
            session_object.broadcast_frame_info(FrameMessage::Frame(dto));
        }
    }
}

#[cfg(test)]
mod tests {
    //! `FrameDataSystemBroadcastTest`.

    use std::rc::Rc;
    use std::sync::Arc;

    use super::*;
    use crate::game::domain::session_object::test_support::{RecordingSink, SwitchableRegistry};
    use crate::game::domain::session_object::{SessionConfig, SessionObject};

    const BROADCAST_DESTINATION: &str = "/game/session-1/frameInfos/0";

    struct Fixture {
        context: Rc<GameContext>,
        session: Arc<SessionObject>,
        sink: Arc<RecordingSink>,
        registry: Arc<SwitchableRegistry>,
        system: FrameDataSystem,
    }

    fn fixture() -> Fixture {
        let sink = Arc::new(RecordingSink::default());
        let registry = Arc::new(SwitchableRegistry::default());
        let session = SessionObject::new(SessionConfig::new("session-1", 11, 22), sink.clone());
        session.set_spectator_subscription_registry(Some(registry.clone()));
        let context = GameContext::for_test();
        context.init(session.clone());
        context.set_frame_num(3);
        Fixture {
            context,
            session,
            sink,
            registry,
            system: FrameDataSystem::new(),
        }
    }

    impl Fixture {
        fn frame(&mut self) {
            self.system.early_update(&self.context);
            self.system.late_update(&self.context);
        }
    }

    #[test]
    fn builds_no_spectator_payload_when_nobody_is_subscribed() {
        let mut f = fixture();
        f.registry.set(false);
        f.frame();
        assert!(f.system.get_broadcast_frame_info_dto().is_none());
        assert!(f.sink.sent_to(BROADCAST_DESTINATION).is_empty());
    }

    #[test]
    fn still_sends_both_players_their_frames_without_spectators() {
        let mut f = fixture();
        f.frame();
        let left = f.sink.sent_to("/game/session-1/frameInfos/11");
        let right = f.sink.sent_to("/game/session-1/frameInfos/22");
        assert_eq!(left.len(), 1);
        assert_eq!(right.len(), 1);
        assert_eq!(
            left[0],
            serde_json::to_value(f.system.get_left_frame_info_dto().unwrap()).unwrap()
        );
        assert_eq!(
            right[0],
            serde_json::to_value(f.system.get_right_frame_info_dto().unwrap()).unwrap()
        );
    }

    #[test]
    fn builds_and_sends_the_spectator_payload_while_someone_is_subscribed() {
        let mut f = fixture();
        f.registry.set(true);
        f.frame();
        let broadcast = f.system.get_broadcast_frame_info_dto().unwrap();
        assert_eq!(broadcast.updated_mana, 0);
        assert_eq!(
            f.sink.sent_to(BROADCAST_DESTINATION),
            [serde_json::to_value(broadcast).unwrap()]
        );
    }

    #[test]
    fn picks_up_a_spectator_on_the_next_frame_and_drops_it_when_they_leave() {
        let mut f = fixture();
        f.system.early_update(&f.context);
        assert!(f.system.get_broadcast_frame_info_dto().is_none());

        f.registry.set(true);
        f.system.early_update(&f.context);
        assert!(f.system.get_broadcast_frame_info_dto().is_some());

        f.registry.set(false);
        f.system.early_update(&f.context);
        assert!(f.system.get_broadcast_frame_info_dto().is_none());
    }

    #[test]
    fn sends_nothing_to_the_broadcast_destination_when_the_session_has_no_registry_wired() {
        let mut f = fixture();
        f.session.set_spectator_subscription_registry(None);
        f.frame();
        assert!(f.system.get_broadcast_frame_info_dto().is_none());
        assert!(f.sink.sent_to(BROADCAST_DESTINATION).is_empty());
    }

    #[test]
    fn charges_mana_and_draws_into_the_frame() {
        let mut f = fixture();
        let session_data = f.context.get_game_session_data();
        *session_data.left_card_deck.borrow_mut() = Some(
            crate::game::service::card_deck::CardDeck::with_seed(&[34], 1),
        );
        f.context.set_delta_time(1.0);
        f.system.early_update(&f.context);
        let left = f.system.get_left_frame_info_dto().unwrap();
        assert_eq!(left.updated_mana, 4);
        assert_eq!(left.cards.added, [34]);
        assert_eq!(session_data.left_player_data.borrow().mana, 4);
    }
}
