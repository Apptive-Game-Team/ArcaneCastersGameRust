//! Port of `J/game/domain/object/prefab/implement/explode/RockExplodePrefabInitializer.java`.

use super::abstract_explode_prefab_initializer::AbstractExplodePrefabInitializer;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug)]
pub struct RockExplodePrefabInitializer(AbstractExplodePrefabInitializer);

impl RockExplodePrefabInitializer {
    pub fn new() -> Self {
        Self(AbstractExplodePrefabInitializer::new(ElementType::Rock))
    }

    pub(crate) fn initialize_small_blast(game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters();
        let radius = parameters
            .object(GameObjectKey::RockExplode)
            .float_value(ParameterKey::Radius);
        let damage = parameters
            .object(GameObjectKey::RockBlast)
            .int_value(ParameterKey::Damage);
        Self::new()
            .0
            .initialize_with_radius_and_damage(game_object, radius, damage);
    }

    pub(crate) fn initialize_medium_blast(game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters();
        let base_radius = parameters.get_value(GameObjectKey::RockExplode, ParameterKey::Radius);
        // 새 DB 값이 적용되기 전에는 두 크기가 기존 폭발 반경을 공유한다.
        let radius = parameters.get_value_or_default(
            GameObjectKey::RockExplode,
            "medium_blast_radius",
            base_radius,
        );
        let damage = parameters.get_value_or_default(
            GameObjectKey::RockBlast,
            "medium_blast_damage",
            parameters.get_value(GameObjectKey::RockBlast, ParameterKey::Damage),
        );
        Self::new()
            .0
            .initialize_with_radius_and_damage(game_object, radius as f32, damage as i32);
    }
}

impl Default for RockExplodePrefabInitializer {
    fn default() -> Self {
        Self::new()
    }
}

impl PrefabInitializer for RockExplodePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        self.0.prefab_type()
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        self.0.initialize(game_object);
    }
}
