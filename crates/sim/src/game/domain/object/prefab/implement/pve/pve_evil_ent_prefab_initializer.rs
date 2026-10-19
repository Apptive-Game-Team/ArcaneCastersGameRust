//! Port of `J/game/domain/object/prefab/implement/pve/PveEvilEntPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::pve_evil_ent_mob::PveEvilEntMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct PveEvilEntPrefabInitializer;

impl PrefabInitializer for PveEvilEntPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::PveEvilEnt
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let ent_parameters = context.get_parameters().object(GameObjectKey::PveEvilEnt);
        game_object.add_component(RigidBody::new(
            game_object,
            ent_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component(ZPhysics::new(game_object));
        // A trigger collider, like the other PVE bosses: nothing can push the boss off its spot.
        game_object.add_collider(CircleCollider::new(
            game_object,
            ent_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_elements([ElementType::Nature, ElementType::Fire]);
        // Only objects with a Collidable take part in collisions; without the receiver
        // projectiles fly through the boss.
        game_object.add_component(CommonEffectReceiver::new(game_object));
        game_object.add_component(PveEvilEntMob::new(
            game_object,
            ent_parameters.int_value(ParameterKey::Hp),
            TargetMask::Any.bit(),
            ent_parameters.int_value(ParameterKey::Damage),
            ent_parameters.float_value(ParameterKey::AttackInterval),
            ent_parameters.float_value(ParameterKey::AttackRange),
            ent_parameters.float_value(ParameterKey::ProjectileSpeed),
            ent_parameters.int_value(ParameterKey::SubDamage),
            ent_parameters.float_value(ParameterKey::SubAttackRange),
            ent_parameters.float_value(ParameterKey::SubAttackInterval),
            ent_parameters.float_value(ParameterKey::PullMassLimit),
        ));
    }
}
