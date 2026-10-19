//! Port of `J/game/domain/bot/EnemyThreat.java`.

use crate::game::domain::object::vector3::Vector3;

/// A snapshot of one hostile object as the bot sees it during a single think pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemyThreat {
    /// Id of the observed game object, for logging only.
    pub object_id: i32,
    /// Position at observation time.
    pub position: Vector3,
    /// Remaining hit points, used to avoid overkill.
    pub hp: i32,
    /// Distance from the position the bot is defending.
    pub distance_to_defended_position: f64,
    /// True when this is the enemy player itself, the win condition.
    pub player_core: bool,
}
