//! Port of `J/game/domain/object/prefab/implement/nature/LeafFieldPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::effect::receiver::leaf_field_effect_receiver::LeafFieldEffectReceiver;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::implement::field::abstract_field_prefab_initializer::AbstractFieldPrefabInitializer;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::dto::effect::Effect;

/// Extends `AbstractFieldPrefabInitializer`; `addExtraComponents` adds a heal `EffectProvider` and
/// a `LeafFieldEffectReceiver`.
#[derive(Debug, Default)]
pub struct LeafFieldPrefabInitializer;

impl LeafFieldPrefabInitializer {
    fn base() -> AbstractFieldPrefabInitializer {
        AbstractFieldPrefabInitializer::with_extra_components(
            PrefabType::LeafField,
            ElementType::Nature,
            Effect::Snared,
            GameObjectKey::LeafField,
            |game_object, _parameters| {
                game_object.add_component_immediately(EffectProvider::new(
                    game_object,
                    Effect::LeafFieldHeal,
                ));
                game_object.add_component_immediately(LeafFieldEffectReceiver::new(game_object));
            },
        )
    }
}

impl PrefabInitializer for LeafFieldPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::LeafField
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        Self::base().initialize(game_object);
    }
}
