//! Port of `J/game/util/Physics.java`.

use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;

/// Spatial queries over the session's objects. `GameContext` holds one (`SimplePhysics` unless a
/// test or a capture context swaps it).
pub trait Physics {
    /// `overlapSphereAll(GameObject, float)`
    fn overlap_sphere_all_of(&self, object: &GameObject, radius: f32) -> Vec<GameObjectRef> {
        self.overlap_sphere_all(object.get_position(), radius)
    }

    fn overlap_sphere_all(&self, position: Vector3, radius: f32) -> Vec<GameObjectRef>;
    fn overlap_box_all(&self, center: Vector3, size: Vector3) -> Vec<GameObjectRef>;
    fn raycast(
        &self,
        object: &GameObject,
        direction: Vector3,
        distance: f32,
    ) -> Option<GameObjectRef>;
}
