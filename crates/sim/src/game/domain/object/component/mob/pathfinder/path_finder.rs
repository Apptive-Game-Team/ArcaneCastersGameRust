//! Port of `J/game/domain/object/component/mob/pathfinder/PathFinder.java`.

use crate::game::domain::object::vector3::Vector3;

/// `PathFinder.REACH_THRESHOLD`.
pub const REACH_THRESHOLD: f32 = 0.5;

pub trait PathFinder {
    fn find_path(&self, start_position: Vector3, end_position: Vector3) -> Vec<Vector3>;
}
