//! Port of `J/game/domain/object/prefab/implement/subprefab/MagmaFistPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::on_start_attacker::OnStartAttacker;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::dto::effect::Effect;

#[derive(Debug, Default)]
pub struct MagmaFistPrefabInitializer;

impl PrefabInitializer for MagmaFistPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::MagmaFist
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters().object(GameObjectKey::MagmaFist);
        game_object.add_collider(CircleCollider::new(
            game_object,
            parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_elements([ElementType::Fire, ElementType::Rock]);
        game_object.add_component(EffectProvider::new(game_object, Effect::Burn));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            parameters.float_value(ParameterKey::Duration),
        ));
        game_object.add_component(OnStartAttacker::new(
            game_object,
            parameters.float_value(ParameterKey::Radius),
            context
                .get_parameters()
                .object(GameObjectKey::MagmaSpirit)
                .int_value(ParameterKey::Damage),
        ));
    }
}
