//! Port of `J/game/domain/object/prefab/implement/pve/PveBrickGolemPrefabInitializer.java`.
//!
//! The fortress wall golem as a PVE boss: it stands where the scenario installed it and fights
//! with a ground slam and an arm sweep. It carries no Spawner of its own; the scenario's
//! SetSpawner action adds one later if the scenario wants the golem to summon.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::statemachine::attacker::pve_brick_golem_mob::PveBrickGolemMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct PveBrickGolemPrefabInitializer;

impl PrefabInitializer for PveBrickGolemPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::PveBrickGolem
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let golem_parameters = context
            .get_parameters()
            .object(GameObjectKey::PveBrickGolem);
        game_object.add_component(RigidBody::new(
            game_object,
            golem_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component(ZPhysics::new(game_object));
        // A trigger collider, like the other PVE bosses: nothing can push the boss off its spot.
        game_object.add_collider(CircleCollider::new(
            game_object,
            golem_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_elements([ElementType::Rock]);
        // Only objects with a Collidable take part in collisions; without the receiver
        // projectiles fly through the boss.
        game_object.add_component(CommonEffectReceiver::new(game_object));
        game_object.add_component(PveBrickGolemMob::new(
            game_object,
            golem_parameters.int_value(ParameterKey::Hp),
            golem_parameters.int_value(ParameterKey::Damage),
            golem_parameters.float_value(ParameterKey::AttackInterval),
            golem_parameters.float_value(ParameterKey::AttackRange),
            golem_parameters.float_value(ParameterKey::EffectRadius),
            golem_parameters.int_value(ParameterKey::SubDamage),
            golem_parameters.float_value(ParameterKey::SubAttackInterval),
            golem_parameters.float_value(ParameterKey::SubAttackRange),
        ));
    }
}
