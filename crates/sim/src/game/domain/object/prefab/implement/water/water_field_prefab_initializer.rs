//! Port of `J/game/domain/object/prefab/implement/water/WaterFieldPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::effect::receiver::water_field_effect_receiver::WaterFieldEffectReceiver;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::dto::Effect;

/// `AbstractFieldPrefabInitializer.initialize` for the water field: the field track owns the
/// abstract class, this port inlines its fixed sequence with the water values and the
/// `addExtraComponents` hook (a `WaterFieldEffectReceiver`) in the same place.
#[derive(Debug, Default)]
pub struct WaterFieldPrefabInitializer;

impl PrefabInitializer for WaterFieldPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::WaterField
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        game_object.set_position(game_object.get_position().grounded());

        let context = game_object.get_game_context();
        let field_parameters = context.get_parameters().object(GameObjectKey::WaterField);
        game_object.add_collider(CircleCollider::new(
            game_object,
            field_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Water);
        game_object.add_component_immediately(EffectProvider::new(game_object, Effect::Wet));
        game_object.add_component_immediately(WaterFieldEffectReceiver::new(game_object));
        game_object.add_component_immediately(TimedSelfDestroyer::new(
            game_object,
            field_parameters.float_value(ParameterKey::Duration),
        ));
    }
}
