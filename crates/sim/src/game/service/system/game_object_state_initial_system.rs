//! Port of `J/game/service/system/GameObjectStateInitialSystem.java`.

use super::game_system::GameSystem;
use crate::game::dto::Status;
use crate::game::service::game_context::GameContext;

/// Resets every object that is not `Idle` back to `Idle` at the start of the frame (the status
/// rules keep `Dying` and `Destroyed`).
#[derive(Debug, Default)]
pub struct GameObjectStateInitialSystem;

impl GameSystem for GameObjectStateInitialSystem {
    fn update(&mut self, game_context: &GameContext) {
        for game_object in game_context.get_game_objects() {
            if game_object.get_status() != Status::Idle {
                game_object.set_status(Status::Idle);
            }
        }
    }
}
