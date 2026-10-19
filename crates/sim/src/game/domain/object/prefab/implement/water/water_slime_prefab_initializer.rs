//! Port of `J/game/domain/object/prefab/implement/water/WaterSlimePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::water_slime_range_attack_mob::WaterSlimeRangeAttackMob;
use crate::game::domain::object::component::path_spawner::PathSpawner;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct WaterSlimePrefabInitializer;

impl PrefabInitializer for WaterSlimePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::WaterSlime
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters();
        let slime_parameters = parameters.object(GameObjectKey::WaterSlime);
        let aqua_archer_parameters = parameters.object(GameObjectKey::AquaArcher);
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
        game_object.add_component_immediately(WaterSlimeRangeAttackMob::new(
            game_object,
            slime_parameters.int_value(ParameterKey::Hp),
            slime_parameters.float_value(ParameterKey::Speed),
            TargetMask::Ground.bit(),
            slime_parameters.int_value(ParameterKey::Damage),
            slime_parameters.float_value(ParameterKey::AttackInterval),
            aqua_archer_parameters.float_value(ParameterKey::AttackRange),
        ));
        game_object.add_component_immediately(PathSpawner::new(
            game_object,
            PrefabType::WaterField,
            1.0,
        ));
        game_object.set_element(ElementType::Water);
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}
