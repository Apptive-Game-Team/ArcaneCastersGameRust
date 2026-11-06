//! Port of `J/game/domain/bot/BotAction.java`.

use std::rc::Rc;

use tracing::{debug, warn};

use crate::game::dto::Master;
use crate::game::dto::input::input_request_dto::InputRequestDto;
use crate::game::service::game_action_queue::GameActionSender;
use crate::game::service::game_context::GameContext;

/// `MagicInputHandler.handleBotPlayerInput`: the one method of the magic input handler a bot
/// cast goes through. The loop track's `MagicInputHandler` implements it, and the session setup
/// registers it with [`BotInputHandlerService`].
pub trait BotInputHandler {
    fn handle_bot_player_input(
        &self,
        game_context: &GameContext,
        bot_side: Master,
        input_request: &InputRequestDto,
    );
}

/// The session service that holds the handler. `GameContext::service` looks services up by their
/// concrete type, so the trait object is wrapped:
/// `ctx.insert_service(Rc::new(BotInputHandlerService(handler)))`. It is `Rc`, not `Arc`, because
/// the handler is touched only by the loop thread, inside the queued action.
pub struct BotInputHandlerService(pub Rc<dyn BotInputHandler>);

#[derive(Debug, Default, Clone, Copy)]
pub struct BotAction;

impl BotAction {
    pub fn new() -> Self {
        Self
    }

    // Called on the bot executor thread, so the cast is queued instead of run here. The loop
    // thread executes it at the top of the next frame.
    pub fn use_card(
        &self,
        action_sender: &GameActionSender<GameContext>,
        input_request: InputRequestDto,
        bot_side: Master,
    ) {
        debug!(
            "[Bot {:?}] Executing action: {:?} magicId={} target={:?}",
            bot_side, input_request.r#type, input_request.magic_id, input_request.position
        );

        action_sender.submit("botUseMagic", move |game_context: &GameContext| {
            if game_context.update_practice_pause(std::time::Instant::now()) {
                return;
            }
            match game_context.service::<BotInputHandlerService>() {
                Some(handler) => {
                    handler
                        .0
                        .handle_bot_player_input(game_context, bot_side, &input_request)
                }
                None => warn!("[Bot {:?}] No magic input handler is registered", bot_side),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Recorder {
        seen: RefCell<Vec<(Master, i64)>>,
    }

    impl BotInputHandler for Recorder {
        fn handle_bot_player_input(
            &self,
            _: &GameContext,
            bot_side: Master,
            request: &InputRequestDto,
        ) {
            self.seen.borrow_mut().push((bot_side, request.magic_id));
        }
    }

    // The cast is queued for the loop thread, not run on the thread that decided it.
    #[test]
    fn queues_the_cast_for_the_next_frame() {
        let context = GameContext::for_test();
        let recorder = Rc::new(Recorder {
            seen: RefCell::new(Vec::new()),
        });
        context.insert_service(Rc::new(BotInputHandlerService(recorder.clone())));
        let request = InputRequestDto {
            r#type: Some("useMagic".to_string()),
            magic_id: 34,
            ..InputRequestDto::default()
        };

        BotAction::new().use_card(&context.action_sender(), request, Master::RightPlayer);
        assert!(recorder.seen.borrow().is_empty());

        context.drain_actions();
        assert_eq!(*recorder.seen.borrow(), [(Master::RightPlayer, 34)]);
    }
}
