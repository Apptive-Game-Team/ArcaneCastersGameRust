//! Port of `J/game/domain/object/prefab/implement/fire/FireFieldPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::dto::effect::Effect;

/// Java extends `AbstractFieldPrefabInitializer` with no extra components. That base is not in
/// this track's folders, so its body is written out here.
#[derive(Debug, Default)]
pub struct FireFieldPrefabInitializer;

impl PrefabInitializer for FireFieldPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FireField
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        game_object.set_position(game_object.get_position().grounded());

        let context = game_object.get_game_context();
        let field_parameters = context.get_parameters().object(GameObjectKey::FireField);
        game_object.add_collider(CircleCollider::new(
            game_object,
            field_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component_immediately(EffectProvider::new(game_object, Effect::Burn));
        game_object.add_component_immediately(TimedSelfDestroyer::new(
            game_object,
            field_parameters.float_value(ParameterKey::Duration),
        ));
    }
}
