//! Port of `J/game/service/system/EarlyUpdateSystem.java`.

use crate::game::service::game_context::GameContext;

/// runs before the update systems
pub trait EarlyUpdateSystem {
    fn early_update(&mut self, game_context: &GameContext);
}
