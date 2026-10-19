//! Port of `J/game/domain/object/component/physic/WaterBarrier.java`.

use std::rc::Rc;

use super::collidable::Collidable;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};

/// Marks a river cell whose `EdgeCollider`s keep ground bodies out of the water.
///
/// It implements [`Collidable`] only because the physics broad phase ignores objects without a
/// collision handler; every method is empty. `PhysicSystem` treats an object carrying it
/// differently from a map wall: it tests the cell only against ground bodies (alive, not dying,
/// with hp, below `GameConfig.AERIAL_STANDARD_HEIGHT`), so flyers, projectiles, drops,
/// explosions and magic bodies pass over the water untouched, and it never calls the collision
/// handlers of either side, so the cell neither damages nor triggers anything.
#[derive(Debug)]
pub struct WaterBarrier {
    base: ComponentBase,
}

impl WaterBarrier {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
        })
    }
}

impl Collidable for WaterBarrier {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
}

impl Component for WaterBarrier {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Collidable);
}
