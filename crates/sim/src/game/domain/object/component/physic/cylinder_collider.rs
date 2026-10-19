//! Port of `J/game/domain/object/component/physic/CylinderCollider.java`.
//!
//! Java leaves every branch empty: a cylinder never collides and has no displacement.

use std::any::Any;
use std::rc::Rc;

use super::collider::{Collider, ColliderBase};
use super::colliderable::Colliderable;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;

#[derive(Debug)]
pub struct CylinderCollider {
    base: ColliderBase,
    radius: f32,
    height: f32,
}

impl CylinderCollider {
    pub fn new(game_object: &GameObject, radius: f32, height: f32, is_trigger: bool) -> Rc<Self> {
        Rc::new(Self {
            base: ColliderBase::new(game_object, is_trigger),
            radius,
            height,
        })
    }

    pub fn get_radius(&self) -> f32 {
        self.radius
    }

    pub fn get_height(&self) -> f32 {
        self.height
    }
}

impl Colliderable for CylinderCollider {
    fn get_position(&self) -> Vector3 {
        self.base.game_object().get_position()
    }

    fn is_colliding_wish(&self, _collider: &dyn Colliderable) -> bool {
        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Collider for CylinderCollider {
    fn collider_base(&self) -> &ColliderBase {
        &self.base
    }

    fn as_colliderable(&self) -> &dyn Colliderable {
        self
    }

    fn get_displacement(&self, _collider: &dyn Collider) -> Option<Vector3> {
        None
    }
}
