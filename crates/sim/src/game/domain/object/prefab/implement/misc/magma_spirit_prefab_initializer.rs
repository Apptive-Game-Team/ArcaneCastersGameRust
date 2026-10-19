//! Port of `J/game/domain/object/prefab/implement/misc/MagmaSpiritPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::area_effect_provider::AreaEffectProvider;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::effect::rock_death_remnant::RockDeathRemnant;
use crate::game::domain::object::component::effect::rock_remnant_size::RockRemnantSize;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::summoner_mob::SummonerMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;
use crate::game::dto::effect::Effect;

#[derive(Debug, Default)]
pub struct MagmaSpiritPrefabInitializer;

impl PrefabInitializer for MagmaSpiritPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::MagmaSpirit
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::MagmaSpirit);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            p.int_value(ParameterKey::Mass),
        ));
        game_object.add_component_immediately(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component_immediately(SummonerMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
            PrefabType::MagmaFist,
        ));
        game_object.set_elements([ElementType::Fire, ElementType::Rock]);
        game_object.add_component(RockDeathRemnant::with_size(
            game_object,
            RockRemnantSize::Medium,
        ));
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
        game_object.add_component(AreaEffectProvider::new(
            game_object,
            1.0,
            p.float_value(ParameterKey::SubAttackRange),
            Effect::Burn,
        ));
    }
}
