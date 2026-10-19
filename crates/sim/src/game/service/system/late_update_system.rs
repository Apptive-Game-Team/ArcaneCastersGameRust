//! Port of `J/game/service/system/LateUpdateSystem.java`.

use crate::game::service::game_context::GameContext;

/// runs after the update systems
pub trait LateUpdateSystem {
    fn late_update(&mut self, game_context: &GameContext);
}
