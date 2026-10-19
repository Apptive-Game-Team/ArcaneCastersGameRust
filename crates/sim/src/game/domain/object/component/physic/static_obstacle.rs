//! Port of `J/game/domain/object/component/physic/StaticObstacle.java`.

use std::rc::Rc;

use super::collidable::Collidable;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};

/// Makes an immovable object take part in collision resolution.
///
/// `PhysicSystem` only pairs objects that own at least one [`Collidable`] component, so a bare
/// collider alone never blocks anything. This component adds no collision reaction of its own:
/// without a `RigidBody` the object has zero inverse mass, so every impulse is absorbed by the
/// other object.
#[derive(Debug)]
pub struct StaticObstacle {
    base: ComponentBase,
}

impl StaticObstacle {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
        })
    }
}

impl Collidable for StaticObstacle {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
}

impl Component for StaticObstacle {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Collidable);
}
