//! Port of `J/game/domain/object/prefab/implement/misc/FireLordSpiritPrefabInitializer.java`.

use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::magic::limited_sequence_spawner::LimitedSequenceSpawner;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::keep_distance_mob::KeepDistanceMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

const CHILD_SPAWN_INTERVAL_SEC: f32 = 5.0;
const MAX_CHILD_SPAWN_COUNT: i32 = 5;
const KEEP_DISTANCE_RANGE: f32 = 4.0;

#[derive(Debug, Default)]
pub struct FireLordSpiritPrefabInitializer;

impl PrefabInitializer for FireLordSpiritPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FireLordSpirit
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::FireLordSpirit);
        game_object.add_component(RigidBody::new(game_object, p.int_value(ParameterKey::Mass)));
        game_object.add_component(ZPhysics::with_hover(
            game_object,
            p.spawn_height_or(AERIAL_MOB_INIT_HEIGHT),
        ));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(KeepDistanceMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Any.bit(),
            KEEP_DISTANCE_RANGE,
        ));
        game_object.add_component(LimitedSequenceSpawner::new(
            game_object,
            CHILD_SPAWN_INTERVAL_SEC,
            MAX_CHILD_SPAWN_COUNT,
            &[PrefabType::FireChildSpirit],
        ));
        game_object.set_elements([ElementType::Fire, ElementType::Wind]);
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}
