//! Port of `J/game/domain/object/prefab/implement/misc/ChainLightningPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::chain_shot::ChainShot;
use crate::game::domain::object::component::magic::shot::ShotConfig;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;
use crate::game::dto::effect::Effect;

#[derive(Debug, Default)]
pub struct ChainLightningPrefabInitializer;

impl PrefabInitializer for ChainLightningPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ChainLightning
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::ChainLightning);
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Lightning);
        game_object.add_component_immediately(EffectProvider::new(game_object, Effect::Shock));
        game_object.add_component_immediately(ChainShot::new(
            game_object,
            ShotConfig {
                damage: p.int_value(ParameterKey::Damage),
                speed: p.int_value(ParameterKey::Speed) as f32,
                range: p.shot_range(),
            },
            p.float_value(ParameterKey::AttackRange),
            p.int_value(ParameterKey::MinDamage),
        ));
    }
}
