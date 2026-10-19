//! Port of `J/game/domain/object/prefab/implement/drop/AbstractDropPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::drop::Drop;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

/// One drop prefab of one element. Each concrete drop initializer wraps one of these.
#[derive(Debug, Clone, Copy)]
pub struct AbstractDropPrefabInitializer {
    element_type: ElementType,
}

impl AbstractDropPrefabInitializer {
    pub fn new(element_type: ElementType) -> Self {
        Self { element_type }
    }

    fn get_game_object_key(element_type: ElementType) -> GameObjectKey {
        match element_type {
            ElementType::Fire => GameObjectKey::FireDrop,
            ElementType::Nature => GameObjectKey::NatureDrop,
            ElementType::Rock => GameObjectKey::RockDrop,
            ElementType::Wind => GameObjectKey::WindDrop,
            _ => GameObjectKey::Drop,
        }
    }

    /// Java returns `null` for an element without a drop prefab, which no subclass uses.
    fn get_prefab_type(element_type: ElementType) -> PrefabType {
        match element_type {
            ElementType::Fire => PrefabType::FireDrop,
            ElementType::Nature => PrefabType::NatureDrop,
            ElementType::Rock => PrefabType::RockDrop,
            ElementType::Wind => PrefabType::WindDrop,
            other => panic!("no drop prefab for element {other:?}"),
        }
    }
}

impl PrefabInitializer for AbstractDropPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        Self::get_prefab_type(self.element_type)
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let drop_parameters = context
            .get_parameters()
            .object(Self::get_game_object_key(self.element_type));
        game_object.add_collider(CircleCollider::new(
            game_object,
            drop_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(self.element_type);
        game_object.add_component_immediately(Drop::new(
            game_object,
            drop_parameters.int_value(ParameterKey::Damage),
        ));
    }
}
