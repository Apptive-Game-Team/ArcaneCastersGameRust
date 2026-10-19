//! Port of `J/game/domain/object/prefab/implement/water/WaterFieldPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::water_field_effect_receiver::WaterFieldEffectReceiver;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::implement::field::abstract_field_prefab_initializer::AbstractFieldPrefabInitializer;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::dto::effect::Effect;

/// Extends `AbstractFieldPrefabInitializer`; `addExtraComponents` adds a `WaterFieldEffectReceiver`.
#[derive(Debug, Default)]
pub struct WaterFieldPrefabInitializer;

impl WaterFieldPrefabInitializer {
    fn base() -> AbstractFieldPrefabInitializer {
        AbstractFieldPrefabInitializer::with_extra_components(
            PrefabType::WaterField,
            ElementType::Water,
            Effect::Wet,
            GameObjectKey::WaterField,
            |game_object, _parameters| {
                game_object.add_component_immediately(WaterFieldEffectReceiver::new(game_object));
            },
        )
    }
}

impl PrefabInitializer for WaterFieldPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::WaterField
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        Self::base().initialize(game_object);
    }
}
