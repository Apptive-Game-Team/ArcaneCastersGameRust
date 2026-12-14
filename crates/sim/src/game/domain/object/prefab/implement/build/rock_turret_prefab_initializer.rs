//! Port of `J/game/domain/object/prefab/implement/build/RockTurretPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::simple::turret::Turret;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct RockTurretPrefabInitializer;

impl PrefabInitializer for RockTurretPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::RockTurret
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::RockTurret);
        let hp = p.int_value(ParameterKey::Hp);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            p.int_value(ParameterKey::Mass),
        ));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component_immediately(Turret::new_with_duration(
            game_object,
            hp,
            p.int_value(ParameterKey::Damage),
            TargetMask::Ground.bit(),
            0.2,
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
        ));
        game_object.add_component(TimedSelfDestroyer::starting_on_ground(
            game_object,
            p.float_value(ParameterKey::Duration),
        ));
        game_object.set_element(ElementType::Rock);
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
