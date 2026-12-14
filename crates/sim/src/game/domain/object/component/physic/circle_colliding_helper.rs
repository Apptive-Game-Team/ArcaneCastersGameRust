//! Port of `J/game/domain/object/component/physic/CircleCollidingHelper.java`.

use std::any::Any;

use super::circle_collider::CircleCollider;
use super::colliderable::Colliderable;
use super::cylinder_collider::CylinderCollider;
use super::edge_collider::EdgeCollider;
use crate::game::domain::object::vector3::Vector3;

/// A circle that is not attached to any object: the query shape of `overlapSphereAll`.
#[derive(Debug, Clone, Copy)]
pub struct CircleCollidingHelper {
    radius: f32,
    position: Vector3,
}

impl CircleCollidingHelper {
    pub fn new(radius: f32, position: Vector3) -> Self {
        Self { radius, position }
    }
}

impl Colliderable for CircleCollidingHelper {
    fn get_position(&self) -> Vector3 {
        self.position
    }

    fn is_colliding_wish(&self, collider: &dyn Colliderable) -> bool {
        if let Some(circle_collider) = collider.as_any().downcast_ref::<CircleCollider>() {
            let distance = circle_collider.get_position().distance(self.get_position()) as f32;
            return distance < circle_collider.get_radius() + self.radius;
        }

        if let Some(cylinder) = collider.as_any().downcast_ref::<CylinderCollider>() {
            return cylinder.intersects_sphere(self.get_position(), self.radius);
        }

        if collider.as_any().is::<EdgeCollider>() {
            return collider.is_colliding_wish(self);
        }

        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
