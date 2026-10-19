//! Port of `J/game/domain/object/prefab/implement/misc/AquaArcherPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::projectile_range_attack_mob::ProjectileRangeAttackMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct AquaArcherPrefabInitializer;

impl PrefabInitializer for AquaArcherPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::AquaArcher
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::AquaArcher);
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
        game_object.add_component_immediately(ProjectileRangeAttackMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Any.bit(),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
            "WaterShot",
            0.5,
        ));
        game_object.set_element(ElementType::Water);
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
