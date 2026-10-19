//! Port of `J/game/domain/object/prefab/implement/fire/FireFieldPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::implement::field::abstract_field_prefab_initializer::AbstractFieldPrefabInitializer;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::dto::effect::Effect;

/// Extends `AbstractFieldPrefabInitializer` with no extra components.
#[derive(Debug, Default)]
pub struct FireFieldPrefabInitializer;

impl FireFieldPrefabInitializer {
    fn base() -> AbstractFieldPrefabInitializer {
        AbstractFieldPrefabInitializer::new(
            PrefabType::FireField,
            ElementType::Fire,
            Effect::Burn,
            GameObjectKey::FireField,
        )
    }
}

impl PrefabInitializer for FireFieldPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FireField
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        Self::base().initialize(game_object);
    }
}
