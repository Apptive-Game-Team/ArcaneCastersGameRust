//! Port of `J/game/domain/object/prefab/implement/misc/CraterCarrierPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::effect::rock_death_remnant::RockDeathRemnant;
use crate::game::domain::object::component::mob::statemachine::attacker::crater_carrier_mob::CraterCarrierMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct CraterCarrierPrefabInitializer;

impl PrefabInitializer for CraterCarrierPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::CraterCarrier
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let stats = context
            .get_parameters()
            .object(GameObjectKey::CraterCarrier);
        game_object.add_component(RigidBody::new(
            game_object,
            stats.int_value(ParameterKey::Mass),
        ));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            stats.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(CraterCarrierMob::new(
            game_object,
            stats.int_value(ParameterKey::Hp),
            stats.float_value(ParameterKey::Speed),
            stats.int_value(ParameterKey::Damage),
            stats.float_value(ParameterKey::AttackInterval),
            stats.float_value(ParameterKey::AttackRange),
            stats.float_value(ParameterKey::SetupDuration),
            stats.float_value(ParameterKey::RecoveryDuration),
        ));
        game_object.set_elements([ElementType::Fire, ElementType::Rock]);
        game_object.add_component(CommonEffectReceiver::new(game_object));
        game_object.add_component(RockDeathRemnant::new(game_object));
    }
}
