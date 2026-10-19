//! Port of `J/game/domain/object/prefab/implement/lightning/ElectricSlimePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::electric_death_energy::ElectricDeathEnergy;
use crate::game::domain::object::component::effect::receiver::lightning_summon_effect_receiver::LightningSummonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::slime::Slime;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct ElectricSlimePrefabInitializer;

impl PrefabInitializer for ElectricSlimePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ElectricSlime
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let slime_parameters = context
            .get_parameters()
            .object(GameObjectKey::ElectricSlime);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            slime_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component_immediately(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            slime_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component_immediately(Slime::new(
            game_object,
            slime_parameters.int_value(ParameterKey::Hp),
            slime_parameters.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            slime_parameters.int_value(ParameterKey::Damage),
            slime_parameters.float_value(ParameterKey::AttackInterval),
        ));
        game_object.set_element(ElementType::Lightning);
        game_object.add_component(ElectricDeathEnergy::new(game_object));
        game_object.add_component_immediately(LightningSummonEffectReceiver::new(game_object));
    }
}
