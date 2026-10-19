//! Port of `J/game/domain/object/prefab/implement/pve/PveDimensionToadPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::magic::limited_sequence_spawner::LimitedSequenceSpawner;
use crate::game::domain::object::component::mob::statemachine::attacker::pve_gate_keeper_mob::PveGateKeeperMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

const INFINITE_TADPOLE_SPAWN_COUNT: i32 = 0;
const SPAWNS_TADPOLE_ON_SUMMON: bool = true;

#[derive(Debug, Default)]
pub struct PveDimensionToadPrefabInitializer;

impl PrefabInitializer for PveDimensionToadPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::PveDimensionToad
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let toad_parameters = context
            .get_parameters()
            .object(GameObjectKey::PveDimensionToad);
        game_object.add_component(RigidBody::new(
            game_object,
            toad_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component(ZPhysics::new(game_object));
        // A trigger collider, like the other PVE bosses: nothing can push the keeper off its spot.
        game_object.add_collider(CircleCollider::new(
            game_object,
            toad_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_elements([ElementType::Fire, ElementType::Lightning]);
        // Only objects with a Collidable take part in collisions; without the receiver
        // projectiles fly through the keeper.
        game_object.add_component(CommonEffectReceiver::new(game_object));
        // The mob goes on before the spawner so damage and max_hp overrides find it first.
        game_object.add_component(PveGateKeeperMob::new(
            game_object,
            toad_parameters.int_value(ParameterKey::Hp),
        ));
        game_object.add_component(LimitedSequenceSpawner::with_immediate_start(
            game_object,
            toad_parameters.float_value(ParameterKey::SpawnInterval),
            INFINITE_TADPOLE_SPAWN_COUNT,
            SPAWNS_TADPOLE_ON_SUMMON,
            &[PrefabType::PveFireTadpole, PrefabType::PveLightningTadpole],
        ));
    }
}
