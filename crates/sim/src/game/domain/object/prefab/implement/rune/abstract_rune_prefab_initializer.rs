//! Port of `J/game/domain/object/prefab/implement/rune/AbstractRunePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::rune::Rune;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

/// One rune prefab of one element. Each concrete rune initializer wraps one of these.
#[derive(Debug, Clone, Copy)]
pub struct AbstractRunePrefabInitializer {
    element_type: ElementType,
}

impl AbstractRunePrefabInitializer {
    pub fn new(element_type: ElementType) -> Self {
        Self { element_type }
    }

    /// Java returns `null` for an element without a rune prefab, which no subclass uses.
    fn get_prefab_type(element_type: ElementType) -> PrefabType {
        match element_type {
            ElementType::Fire => PrefabType::FireRune,
            ElementType::Water => PrefabType::WaterRune,
            ElementType::Nature => PrefabType::NatureRune,
            ElementType::Rock => PrefabType::RockRune,
            ElementType::Lightning => PrefabType::LightningRune,
            ElementType::Wind => PrefabType::WindRune,
            other => panic!("no rune prefab for element {other:?}"),
        }
    }
}

impl PrefabInitializer for AbstractRunePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        Self::get_prefab_type(self.element_type)
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let rune_parameters = context.get_parameters().object(GameObjectKey::Rune);
        game_object.set_element(self.element_type);
        game_object.add_collider(CircleCollider::new(
            game_object,
            rune_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.add_component(Rune::new(game_object));
    }
}
