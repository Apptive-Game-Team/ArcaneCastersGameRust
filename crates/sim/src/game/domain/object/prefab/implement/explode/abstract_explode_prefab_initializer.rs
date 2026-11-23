//! Port of `J/game/domain/object/prefab/implement/explode/AbstractExplodePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::explode::Explode;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::dto::effect::Effect;

/// One explosion prefab of one element. Each concrete explode initializer wraps one of these.
#[derive(Debug, Clone, Copy)]
pub struct AbstractExplodePrefabInitializer {
    element_type: ElementType,
}

impl AbstractExplodePrefabInitializer {
    pub fn new(element_type: ElementType) -> Self {
        Self { element_type }
    }

    pub fn get_game_object_key(element_type: ElementType) -> GameObjectKey {
        match element_type {
            ElementType::Fire => GameObjectKey::FireExplode,
            ElementType::Rock => GameObjectKey::RockExplode,
            ElementType::Wind => GameObjectKey::WindExplode,
            ElementType::Water => GameObjectKey::WaterExplode,
            ElementType::Nature => GameObjectKey::LeafExplode,
            ElementType::Lightning => GameObjectKey::ElectricExplode,
            _ => GameObjectKey::Explode,
        }
    }

    /// Java returns `null` for an element without an explode prefab, which no subclass uses.
    pub fn get_prefab_type(element_type: ElementType) -> PrefabType {
        match element_type {
            ElementType::Fire => PrefabType::FireExplode,
            ElementType::Rock => PrefabType::RockExplode,
            ElementType::Wind => PrefabType::WindExplode,
            ElementType::Water => PrefabType::WaterExplode,
            ElementType::Nature => PrefabType::LeafExplode,
            ElementType::Lightning => PrefabType::ElectricExplode,
            other => panic!("no explode prefab for element {other:?}"),
        }
    }

    pub fn get_effect(element_type: ElementType) -> Option<Effect> {
        match element_type {
            ElementType::Fire => Some(Effect::Burn),
            ElementType::Water => Some(Effect::Wet),
            ElementType::Nature => Some(Effect::Snared),
            ElementType::Lightning => Some(Effect::Shock),
            _ => None,
        }
    }
    pub(super) fn initialize_with_radius(&self, game_object: &GameObjectRef, radius: f32) {
        let damage = game_object
            .get_game_context()
            .get_parameters()
            .object(Self::get_game_object_key(self.element_type))
            .int_value(ParameterKey::Damage);
        self.initialize_with_radius_and_damage(game_object, radius, damage);
    }

    pub(super) fn initialize_with_radius_and_damage(
        &self,
        game_object: &GameObjectRef,
        radius: f32,
        damage: i32,
    ) {
        game_object.add_collider(CircleCollider::new(game_object, radius, true));
        game_object.set_element(self.element_type);
        if let Some(effect) = Self::get_effect(self.element_type) {
            game_object.add_component_immediately(EffectProvider::new(game_object, effect));
        }
        game_object.add_component_immediately(Explode::with_radius(game_object, damage, radius));
    }
}

impl PrefabInitializer for AbstractExplodePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        Self::get_prefab_type(self.element_type)
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let radius = game_object
            .get_game_context()
            .get_parameters()
            .object(Self::get_game_object_key(self.element_type))
            .float_value(ParameterKey::Radius);
        self.initialize_with_radius(game_object, radius);
    }
}
