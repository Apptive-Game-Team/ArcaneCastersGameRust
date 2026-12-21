//! Port of `J/game/domain/object/component/physic/CircleCollider.java`.

use std::any::Any;
use std::rc::Rc;

use super::collider::{Collider, ColliderBase};
use super::colliderable::Colliderable;
use super::cylinder_collider::CylinderCollider;
use super::edge_collider::EdgeCollider;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;

#[derive(Debug)]
pub struct CircleCollider {
    base: ColliderBase,
    radius: f32,
    offset: Vector3,
}

impl CircleCollider {
    pub fn new(game_object: &GameObject, radius: f32, is_trigger: bool) -> Rc<Self> {
        Self::with_offset(game_object, radius, is_trigger, Vector3::ZERO)
    }

    pub fn with_offset(
        game_object: &GameObject,
        radius: f32,
        is_trigger: bool,
        offset: Vector3,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ColliderBase::new(game_object, is_trigger),
            radius,
            offset,
        })
    }

    pub fn get_radius(&self) -> f32 {
        self.radius
    }
}

impl Colliderable for CircleCollider {
    fn get_position(&self) -> Vector3 {
        self.base.game_object().get_position().plus(self.offset)
    }

    fn is_colliding_wish(&self, collider: &dyn Colliderable) -> bool {
        if let Some(circle_collider) = collider.as_any().downcast_ref::<CircleCollider>() {
            let distance = circle_collider.get_position().distance(self.get_position()) as f32;
            return distance < circle_collider.radius + self.radius;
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

impl Collider for CircleCollider {
    fn collider_base(&self) -> &ColliderBase {
        &self.base
    }

    fn as_colliderable(&self) -> &dyn Colliderable {
        self
    }

    fn get_displacement(&self, collider: &dyn Collider) -> Option<Vector3> {
        if let Some(circle_collider) = collider.as_circle() {
            return Some(self.get_position().subtract(circle_collider.get_position()));
        }

        if let Some(cylinder) = collider.as_cylinder() {
            return cylinder
                .get_displacement(self)
                .map(|offset| offset.multiply(-1.0));
        }

        if let Some(edge_collider) = collider.as_edge() {
            return edge_collider
                .get_displacement(self)
                .map(|displacement| displacement.multiply(-1.0));
        }

        None
    }
}
