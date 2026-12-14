//! Port of `J/game/domain/object/component/physic/Collider.java`.

use std::rc::{Rc, Weak};

use super::circle_collider::CircleCollider;
use super::colliderable::Colliderable;
use super::cylinder_collider::CylinderCollider;
use super::edge_collider::EdgeCollider;
use super::rigid_body::RigidBody;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;

/// How a game object holds its colliders.
pub type ColliderRef = Rc<dyn Collider>;

/// The fields of Java's abstract `Collider`.
#[derive(Debug, Clone)]
pub struct ColliderBase {
    game_object: Weak<GameObject>,
    is_trigger: bool,
}

impl ColliderBase {
    pub fn new(game_object: &GameObject, is_trigger: bool) -> Self {
        Self {
            game_object: game_object.downgrade(),
            is_trigger,
        }
    }

    pub fn game_object(&self) -> GameObjectRef {
        self.game_object
            .upgrade()
            .expect("collider outlived its game object")
    }
}

/// `Collider`. A collider is not a component: it lives in the object's collider list.
///
/// Every method is a pure read of positions and components, which is what lets the physics
/// queries call colliders while they hold a borrow of the object list.
pub trait Collider: Colliderable {
    fn collider_base(&self) -> &ColliderBase;

    fn as_colliderable(&self) -> &dyn Colliderable;

    fn get_displacement(&self, collider_b: &dyn Collider) -> Option<Vector3>;

    fn game_object(&self) -> GameObjectRef {
        self.collider_base().game_object()
    }

    fn is_trigger(&self) -> bool {
        self.collider_base().is_trigger
    }

    fn is_not_trigger(&self) -> bool {
        !self.is_trigger()
    }

    // RigidBody is resolved lazily: prefabs may register it through the deferred
    // addComponent queue after this collider is constructed
    fn get_inv_mass(&self) -> f32 {
        match self.game_object().get_component::<RigidBody>() {
            Some(rigid_body) => rigid_body.get_inv_mass(),
            None => 0.0,
        }
    }

    fn get_velocity(&self) -> Vector3 {
        match self.game_object().get_component::<RigidBody>() {
            Some(rigid_body) => rigid_body.get_velocity(),
            None => Vector3::ZERO,
        }
    }

    /// `collider instanceof CircleCollider`
    fn as_circle(&self) -> Option<&CircleCollider> {
        self.as_any().downcast_ref::<CircleCollider>()
    }

    fn as_cylinder(&self) -> Option<&CylinderCollider> {
        self.as_any().downcast_ref::<CylinderCollider>()
    }

    fn horizontal_radius(&self) -> Option<f32> {
        self.as_circle()
            .map(CircleCollider::get_radius)
            .or_else(|| self.as_cylinder().map(CylinderCollider::get_radius))
    }

    /// `collider instanceof EdgeCollider`
    fn as_edge(&self) -> Option<&EdgeCollider> {
        self.as_any().downcast_ref::<EdgeCollider>()
    }
}
