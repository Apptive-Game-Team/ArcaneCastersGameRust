//! Port of `J/game/domain/object/prefab/implement/pve/PveCorruptedVineSpiritPrefabInitializer.java`.
//!
//! A ground melee variant of VineSpirit that only PVE scenarios spawn. It has its own parameter
//! object, so tuning it never touches the PVP vine_spirit row.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob;
use crate::game::domain::object::component::mob::statemachine::attacker::melee_attack_mob::MeleeAttackMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct PveCorruptedVineSpiritPrefabInitializer;

impl PrefabInitializer for PveCorruptedVineSpiritPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::PveCorruptedVineSpirit
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let corrupted_parameters = context
            .get_parameters()
            .object(GameObjectKey::PveCorruptedVineSpirit);
        game_object.add_component(RigidBody::new(
            game_object,
            corrupted_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            corrupted_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        let mob = MeleeAttackMob::new(
            game_object,
            corrupted_parameters.int_value(ParameterKey::Hp),
            corrupted_parameters.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            corrupted_parameters.int_value(ParameterKey::Damage),
            corrupted_parameters.float_value(ParameterKey::AttackInterval),
        );
        mob.as_behavior_mob()
            .set_attack_range(corrupted_parameters.float_value(ParameterKey::AttackRange));
        game_object.add_component(mob);
        game_object.set_element(ElementType::Nature);
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}
