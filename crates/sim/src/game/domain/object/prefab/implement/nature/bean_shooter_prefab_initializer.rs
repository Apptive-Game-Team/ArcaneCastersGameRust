//! Port of `J/game/domain/object/prefab/implement/nature/BeanShooterPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::statemachine::attacker::bean_shooter_mob::BeanShooterMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct BeanShooterPrefabInitializer;

impl PrefabInitializer for BeanShooterPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::BeanShooter
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let shooter_parameters = context.get_parameters().object(GameObjectKey::BeanShooter);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            shooter_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component_immediately(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            shooter_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component_immediately(BeanShooterMob::new(
            game_object,
            shooter_parameters.int_value(ParameterKey::Hp),
            shooter_parameters.float_value(ParameterKey::Speed),
            shooter_parameters.int_value(ParameterKey::Damage),
            shooter_parameters.float_value(ParameterKey::AttackInterval),
            shooter_parameters.float_value(ParameterKey::AttackRange),
        ));
        game_object.set_element(ElementType::Nature);
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
