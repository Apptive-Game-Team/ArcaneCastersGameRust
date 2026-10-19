//! Port of `J/game/domain/object/component/physic/WallCollision.java`.

use std::rc::Rc;

use super::collidable::Collidable;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};

#[derive(Debug)]
pub struct WallCollision {
    base: ComponentBase,
}

impl WallCollision {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
        })
    }
}

impl Collidable for WallCollision {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
}

impl Component for WallCollision {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Collidable);
}
