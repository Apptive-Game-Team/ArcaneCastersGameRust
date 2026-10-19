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
    /// How many average units this one counts as in pressure; 1 when the bot does not weigh
    /// threats by strength.
    pub strength: f64,
}

impl EnemyThreat {
    /// A threat that counts as one unit, which is how every threat counted before strength
    /// existed.
    pub fn new(
        object_id: i32,
        position: Vector3,
        hp: i32,
        distance_to_defended_position: f64,
        player_core: bool,
    ) -> Self {
        Self {
            object_id,
            position,
            hp,
            distance_to_defended_position,
            player_core,
            strength: 1.0,
        }
    }

    /// The same threat standing somewhere else, measured against the same defended position.
    pub fn moved_to(&self, new_position: Vector3, defended_position: Vector3) -> Self {
        Self {
            position: new_position,
            distance_to_defended_position: new_position.distance(defended_position),
            ..*self
        }
    }
}
