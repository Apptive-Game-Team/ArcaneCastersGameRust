//! Port of `J/game/domain/object/prefab/implement/water/SeaSerpentPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::sea_serpent_mob::SeaSerpentMob;
use crate::game::domain::object::component::path_spawner::PathSpawner;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

const WATER_FIELD_SPACING: f32 = 1.0;

#[derive(Debug, Default)]
pub struct SeaSerpentPrefabInitializer;

impl PrefabInitializer for SeaSerpentPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::SeaSerpent
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let sea_serpent = context.get_parameters().object(GameObjectKey::SeaSerpent);

        game_object.add_component(RigidBody::new(
            game_object,
            sea_serpent.int_value(ParameterKey::Mass),
        ));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            sea_serpent.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(SeaSerpentMob::new(
            game_object,
            sea_serpent.int_value(ParameterKey::Hp),
            sea_serpent.float_value(ParameterKey::Speed),
            TargetMask::Any.bit(),
            sea_serpent.int_value(ParameterKey::Damage),
            sea_serpent.float_value(ParameterKey::AttackInterval),
            sea_serpent.float_value(ParameterKey::AttackRange),
            sea_serpent.float_value(ParameterKey::BeamWidth),
        ));
        game_object.add_component(PathSpawner::new(
            game_object,
            PrefabType::WaterField,
            WATER_FIELD_SPACING,
        ));
        game_object.set_element(ElementType::Water);
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}
