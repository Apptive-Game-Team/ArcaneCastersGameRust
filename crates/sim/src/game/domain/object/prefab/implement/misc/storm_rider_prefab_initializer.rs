//! Port of `J/game/domain/object/prefab/implement/misc/StormRiderPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::electric_death_energy::ElectricDeathEnergy;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::player_prio_mob::PlayerPrioMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct StormRiderPrefabInitializer;

impl PrefabInitializer for StormRiderPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::StormRider
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::StormRider);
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
        game_object.add_component_immediately(PlayerPrioMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::AttackInterval),
        ));
        game_object.set_elements([ElementType::Lightning, ElementType::Water]);
        game_object.add_component(ElectricDeathEnergy::new(game_object));
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
