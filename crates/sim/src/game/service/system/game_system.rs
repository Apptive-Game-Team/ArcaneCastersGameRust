//! Port of `J/game/service/system/GameSystem.java`.

use crate::game::service::game_context::GameContext;

/// One step of the frame. A system instance belongs to one session (Java's prototype beans), so
/// it may keep state between frames.
pub trait GameSystem {
    fn update(&mut self, game_context: &GameContext);
}
