//! `@MessageMapping("/game/input/{sessionId}/{userId}")`: player input over STOMP.
//!
//! The routing and the caller check live here; what an input does (queue it for the loop
//! thread, answer pings, emotes) is the session track's [`InputHooks`]. As in Spring, an error
//! in a message handler is logged and never reaches the client as an ERROR frame.

use crate::auth::domain::principal_details::PrincipalDetails;
use crate::service::localization_service::{Locale, get_message};

/// Filled in by the session track.
pub trait InputHooks: Send + Sync {
    fn start_gate(
        &self,
        _session_id: &str,
    ) -> Option<std::sync::Arc<crate::session::start_gate::StartGate>> {
        None
    }

    /// One `SEND` to `/app/game/input/{session_id}/{user_id}` whose `user_id` is the caller's
    /// own member id. Runs on the connection's WebSocket task, so it must not block: queue
    /// anything that touches game state for the loop thread. `payload` is the raw JSON body
    /// (`InputRequestDto`). An `Err` is logged.
    fn handle_input(
        &self,
        _session_id: &str,
        _user_id: i64,
        _principal: &PrincipalDetails,
        _payload: &[u8],
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

const INPUT_PREFIX: &str = "/game/input/";

/// Splits `/game/input/{sessionId}/{userId}` (the destination after `/app`).
pub fn match_input_destination(destination: &str) -> Option<(&str, &str)> {
    let rest = destination.strip_prefix(INPUT_PREFIX)?;
    let mut segments = rest.split('/').filter(|segment| !segment.is_empty());
    let (Some(session_id), Some(user_id), None) =
        (segments.next(), segments.next(), segments.next())
    else {
        return None;
    };
    Some((session_id, user_id))
}

/// Handles a SEND already matched to the input mapping. Returns `false` when the destination
/// did not match, so the caller can treat it as unmapped.
pub fn handle_input(
    destination: &str,
    user: Option<&PrincipalDetails>,
    payload: &[u8],
    hooks: &dyn InputHooks,
) -> bool {
    let Some((session_id, user_id)) = match_input_destination(destination) else {
        return false;
    };
    let result = (|| {
        let user_id: i64 = user_id.parse().map_err(|_| {
            anyhow::anyhow!("Failed to convert value of type 'java.lang.String' to required type 'long'; For input string: \"{user_id}\"")
        })?;
        let principal = user.ok_or_else(|| anyhow::anyhow!("No authenticated principal"))?;
        if principal.get_uid() != Some(user_id) {
            anyhow::bail!(
                "{}",
                get_message("error.authorization.denied", Locale::Korean)
            );
        }
        hooks.handle_input(session_id, user_id, principal, payload)
    })();
    if let Err(error) = result {
        tracing::error!("Unhandled exception from message handler method: {error:#}");
    }
    true
}

/// `InputController.handleInput` past the routing: the participant check, then each input type.
/// Runs on the connection's WebSocket task, so anything that touches game state is queued for
/// the loop thread; the payload is converted here so a malformed one is rejected on this thread
/// rather than logged out of a queued action.
pub struct InputController {
    session_service: std::sync::Arc<crate::session::service::session_service::SessionService>,
}

impl InputController {
    pub fn new(
        session_service: std::sync::Arc<crate::session::service::session_service::SessionService>,
    ) -> Self {
        Self { session_service }
    }
}

impl InputHooks for InputController {
    fn start_gate(
        &self,
        session_id: &str,
    ) -> Option<std::sync::Arc<crate::session::start_gate::StartGate>> {
        self.session_service
            .get_session_entry(session_id)
            .and_then(|entry| entry.start_gate)
    }

    fn handle_input(
        &self,
        session_id: &str,
        user_id: i64,
        _principal: &PrincipalDetails,
        payload: &[u8],
    ) -> anyhow::Result<()> {
        use ac_sim::game::dto::Emote;
        use ac_sim::game::dto::frame::emote_frame_dto::EmoteFrameDto;
        use ac_sim::game::dto::frame_message::FrameMessage;
        use ac_sim::game::dto::input::input_request_dto::InputRequestDto;
        use ac_sim::game::service::game_context::GameContext;
        use ac_sim::game::service::pve_loop::PveSync;

        let input_request: InputRequestDto = serde_json::from_slice(payload)?;

        let Some(entry) = self.session_service.get_session_entry(session_id) else {
            return Ok(());
        };
        if entry
            .start_gate
            .as_ref()
            .is_some_and(|gate| !gate.is_running())
        {
            return Ok(());
        }
        let session_object = entry.session_object.clone();
        let Some(side) = session_object.get_user_side(user_id) else {
            anyhow::bail!(
                "{}",
                get_message("error.authorization.denied", Locale::Korean)
            );
        };

        tracing::trace!("input arrived {:?}", input_request.r#type);

        match input_request.r#type.as_deref() {
            Some("surrender") => {
                session_object.submit_action("surrender", move |context: &GameContext| {
                    context.get_result_checker().surrender(side);
                });
            }
            Some("useMagic") => {
                tracing::trace!("useMagic arrived {user_id}");
                let magic_use = input_request.to_magic_use()?;
                session_object.submit_action("useMagic", move |game_context: &GameContext| {
                    let (Some(handler), Some(session_object)) = (
                        game_context.get_magic_input_handler(),
                        game_context.get_session_object(),
                    ) else {
                        return;
                    };
                    let response = handler.handle_input(game_context, user_id, &magic_use);
                    session_object.send_frame_info(user_id, FrameMessage::MagicValid(&response));
                });
            }
            Some("cardHover") => {
                let hovering = input_request.hovering;
                session_object.submit_action("cardHover", move |context: &GameContext| {
                    context.set_card_hover(user_id, hovering);
                });
            }
            Some("ping") => {
                tracing::trace!("ping arrived {user_id}");
                session_object.ping(user_id);
            }
            Some("emote") => {
                tracing::trace!("emote arrived {user_id}");
                let emote_request = input_request.to_emote()?;
                let Some(emote) = emote_request.emote.as_deref().and_then(Emote::from_name) else {
                    tracing::warn!(
                        "Unknown emote from user {}: {}",
                        user_id,
                        emote_request.emote.as_deref().unwrap_or("null")
                    );
                    return Ok(());
                };
                if session_object.try_consume_emote_cooldown(Some(side)) {
                    session_object
                        .send_emote(FrameMessage::Emote(&EmoteFrameDto::new(side, emote)));
                    notify_opposing_bot(&entry, side, emote);
                }
            }
            Some("selectCard") => {
                tracing::trace!("selectCard arrived {user_id}");
                let magic_id = input_request.to_card_aim()?.magic_id;
                session_object.submit_action("selectCard", move |game_context: &GameContext| {
                    game_context.select_card(user_id, magic_id)
                });
            }
            Some("unselectCard") => {
                tracing::trace!("unselectCard arrived {user_id}");
                let magic_id = input_request.to_card_aim()?.magic_id;
                session_object.submit_action("unselectCard", move |game_context: &GameContext| {
                    game_context.unselect_card(user_id, magic_id)
                });
            }
            Some("pveSync") => {
                tracing::trace!("pveSync arrived {user_id}");
                let last_event_seq = input_request.to_pve_sync()?.last_event_seq;
                let session_id = session_id.to_string();
                session_object.submit_action("pveSync", move |game_context: &GameContext| {
                    match game_context.service::<PveSync>() {
                        Some(pve_sync) => {
                            pve_sync.send_pve_state_to(game_context, user_id, last_event_seq)
                        }
                        None => tracing::trace!("pveSync ignored, not a PVE session {session_id}"),
                    }
                });
            }
            other => tracing::warn!("Unknown input type: {}", other.unwrap_or("null")),
        }
        Ok(())
    }
}

/// Lets a bot on the other side know it was emoted at, so it can answer.
///
/// The emote itself changes no game state and still goes out from this inbound thread. Only the
/// bot's knowledge of it crosses to the loop thread, and it crosses the way every other input
/// does - queued as an action - because the director that decides the answer runs there. A
/// session with a human on the other side queues nothing.
fn notify_opposing_bot(
    entry: &crate::session::service::session_service::SessionEntry,
    sender_side: ac_sim::game::dto::Master,
    emote: ac_sim::game::dto::Emote,
) {
    use ac_sim::game::domain::bot::bot_side_util;
    use ac_sim::game::service::game_context::GameContext;

    use crate::game::service::bot::bot_control::SessionBotControl;

    let bot_side = bot_side_util::get_enemy_side(sender_side);
    if !entry.bot_presence.has_bot(bot_side) {
        return;
    }
    entry
        .session_object
        .submit_action("botEmoteReply", move |game_context: &GameContext| {
            // Read again on the loop thread: the bot may have been swapped out for a reconnecting
            // player between the queue and the frame that drains it.
            if let Some(bot_control) = game_context.service::<SessionBotControl>() {
                bot_control.on_opponent_emote(bot_side, emote);
            }
        });
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Recorded(Mutex<Vec<(String, i64, Vec<u8>)>>);

    impl InputHooks for Recorded {
        fn handle_input(
            &self,
            session_id: &str,
            user_id: i64,
            _principal: &PrincipalDetails,
            payload: &[u8],
        ) -> anyhow::Result<()> {
            self.0
                .lock()
                .unwrap()
                .push((session_id.to_string(), user_id, payload.to_vec()));
            Ok(())
        }
    }

    #[test]
    fn matches_the_input_mapping() {
        assert_eq!(
            match_input_destination("/game/input/s1/7"),
            Some(("s1", "7"))
        );
        assert_eq!(match_input_destination("/game/input/s1"), None);
        assert_eq!(match_input_destination("/game/input/s1/7/x"), None);
        assert_eq!(match_input_destination("/game/other/s1/7"), None);
    }

    #[test]
    fn forwards_only_the_callers_own_input() {
        let hooks = Recorded::default();
        let player = PrincipalDetails::new(Some(7), vec![]);
        assert!(handle_input(
            "/game/input/s1/7",
            Some(&player),
            b"{}",
            &hooks
        ));
        assert!(handle_input(
            "/game/input/s1/8",
            Some(&player),
            b"{}",
            &hooks
        ));
        assert!(handle_input(
            "/game/input/s1/x",
            Some(&player),
            b"{}",
            &hooks
        ));
        assert!(handle_input("/game/input/s1/7", None, b"{}", &hooks));
        assert!(!handle_input("/game/nothing", Some(&player), b"{}", &hooks));
        let recorded = hooks.0.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0], ("s1".to_string(), 7, b"{}".to_vec()));
    }
}
