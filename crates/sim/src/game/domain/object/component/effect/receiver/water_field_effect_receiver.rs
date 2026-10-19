//! Port of `J/game/domain/object/component/effect/receiver/WaterFieldEffectReceiver.java`.

use std::rc::Rc;

use super::effect_receiver::EffectReceiver;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::{Effect, Master};

pub struct WaterFieldEffectReceiver {
    base: ComponentBase,
}

impl WaterFieldEffectReceiver {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
        })
    }
}

impl Collidable for WaterFieldEffectReceiver {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
}

impl EffectReceiver for WaterFieldEffectReceiver {
    fn on_receive(&self, effect: Effect) {
        if effect == Effect::Shock {
            let game_object = self.game_object();
            GameObject::new_with_parent_and_master(
                &game_object,
                Master::None,
                PrefabType::ElectricField,
            );
            game_object.destroy();
        }
    }

    fn on_receive_directional(&self, _effect: Effect, _direction: Vector3, _prox: f32) {}
}

impl Component for WaterFieldEffectReceiver {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(EffectReceiver, Collidable);
}
