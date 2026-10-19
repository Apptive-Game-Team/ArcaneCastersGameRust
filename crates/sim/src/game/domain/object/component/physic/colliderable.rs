//! Port of `J/game/domain/object/component/physic/Colliderable.java`.

use std::any::Any;

use crate::game::domain::object::vector3::Vector3;

/// Anything an overlap test can be run against: a collider, or a query shape
/// (`CircleCollidingHelper`). Java dispatches on `instanceof`; the port downcasts through
/// [`as_any`](Self::as_any).
pub trait Colliderable: Any {
    fn get_position(&self) -> Vector3;
    fn is_colliding_wish(&self, collider: &dyn Colliderable) -> bool;
    fn as_any(&self) -> &dyn Any;
}
