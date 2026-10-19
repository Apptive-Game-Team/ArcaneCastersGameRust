//! Port of `J/game/util/CollisionChecker.java`.

use crate::game::domain::object::game_object::GameObject;

/// Whether any collider of `obj1` overlaps any collider of `obj2`.
///
/// Indexed loops with an early return instead of nested anyMatch pipelines: the wall is a single
/// object carrying four EdgeColliders, so every pair involving it would otherwise build five.
pub fn is_colliding(obj1: &GameObject, obj2: &GameObject) -> bool {
    let colliders1 = obj1.colliders_ref();
    let colliders2 = obj2.colliders_ref();

    for collider1 in colliders1.iter() {
        for collider2 in colliders2.iter() {
            if collider1.is_colliding_wish(collider2.as_colliderable()) {
                return true;
            }
        }
    }

    false
}
