//! Port of `J/game/domain/object/prefab/implement/pve/PveCorruptedWindSpiritPrefabInitializer.java`.
//!
//! An aerial self-destruct variant of WindSpirit that only PVE scenarios spawn. Unlike the
//! player's WindSpirit, which only dives at air targets, it targets ground and air alike: the
//! player's summons and master stand on the ground, so an air-only mask would leave it harmless.

use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::self_destruct_mob::SelfDestructMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct PveCorruptedWindSpiritPrefabInitializer;

impl PrefabInitializer for PveCorruptedWindSpiritPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::PveCorruptedWindSpirit
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let corrupted_parameters = context
            .get_parameters()
            .object(GameObjectKey::PveCorruptedWindSpirit);
        game_object.add_component(RigidBody::new(
            game_object,
            corrupted_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component(ZPhysics::with_hover(
            game_object,
            corrupted_parameters.spawn_height_or(AERIAL_MOB_INIT_HEIGHT),
        ));
        game_object.add_collider(CircleCollider::new(
            game_object,
            corrupted_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(SelfDestructMob::new_with_altitude_threshold(
            game_object,
            corrupted_parameters.int_value(ParameterKey::Hp),
            corrupted_parameters.float_value(ParameterKey::Speed),
            TargetMask::Any.bit(),
            corrupted_parameters.int_value(ParameterKey::Damage),
            corrupted_parameters.float_value(ParameterKey::AttackInterval),
            corrupted_parameters.float_value(ParameterKey::AttackRange),
            true,
            1.0,
        ));
        game_object.set_element(ElementType::Wind);
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}
