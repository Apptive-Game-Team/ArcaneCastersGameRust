//! Port of `J/game/domain/object/prefab/implement/misc/DimensionToadPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::magic::limited_sequence_spawner::LimitedSequenceSpawner;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::non_attacking_coward_mob::NonAttackingCowardMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

const INFINITE_TADPOLE_SPAWN_COUNT: i32 = 0;
const SPAWNS_TADPOLE_ON_SUMMON: bool = true;
const KEEP_DISTANCE_RANGE: f32 = 4.0;

#[derive(Debug, Default)]
pub struct DimensionToadPrefabInitializer;

impl PrefabInitializer for DimensionToadPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::DimensionToad
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::DimensionToad);
        game_object.add_component(RigidBody::new(game_object, p.int_value(ParameterKey::Mass)));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(NonAttackingCowardMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::DetectionRange),
            p.float_value(ParameterKey::PanicDuration),
            KEEP_DISTANCE_RANGE,
        ));
        game_object.add_component(LimitedSequenceSpawner::with_immediate_start(
            game_object,
            p.float_value(ParameterKey::SpawnInterval),
            INFINITE_TADPOLE_SPAWN_COUNT,
            SPAWNS_TADPOLE_ON_SUMMON,
            &[PrefabType::FireTadpole, PrefabType::LightningTadpole],
        ));
        game_object.set_elements([ElementType::Fire, ElementType::Lightning]);
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}
