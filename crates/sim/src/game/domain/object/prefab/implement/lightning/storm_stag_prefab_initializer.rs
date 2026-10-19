//! Port of `J/game/domain/object/prefab/implement/lightning/StormStagPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::effect::statuseffect::overcharge_status_effect::OverchargeStatusEffect;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::movement_speed_tracker::MovementSpeedTracker;
use crate::game::domain::object::component::mob::statemachine::attacker::storm_stag_mob::StormStagMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct StormStagPrefabInitializer;

impl PrefabInitializer for StormStagPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::StormStag
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let values = context.get_parameters().object(GameObjectKey::StormStag);
        let max_speed = values.float_value(ParameterKey::Speed);
        game_object.add_component(RigidBody::new(
            game_object,
            values.int_value(ParameterKey::Mass),
        ));
        game_object.add_component(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            values.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(MovementSpeedTracker::new(game_object, max_speed));
        game_object.add_component(StormStagMob::new(
            game_object,
            values.int_value(ParameterKey::Hp),
            max_speed,
            TargetMask::Ground.bit(),
            values.int_value(ParameterKey::Damage),
            values.float_value(ParameterKey::Acceleration),
            values.float_value(ParameterKey::DetectionRange),
            values.float_value(ParameterKey::PanicDuration),
        ));
        game_object.set_element(ElementType::Lightning);
        game_object.add_component(CommonEffectReceiver::new(game_object));
        game_object.add_component(OverchargeStatusEffect::new(game_object, f32::INFINITY));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::statuseffect::base_status_effect::BaseStatusEffect;
    use crate::game::domain::object::prefab::implement::fire::test_support::{
        context_with, detached,
    };
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::parameters::MapParameterSource;
    use crate::game::dto::effect::Effect;

    #[test]
    fn starts_permanently_overcharged() {
        // Java's mocked parameters answer 0 for every row the test does not set
        let mut source = MapParameterSource::new();
        for parameter in [
            "hp",
            "speed",
            "mass",
            "radius",
            "damage",
            "acceleration",
            "detection_range",
            "panic_duration",
        ] {
            source = source.with("storm_stag", parameter, 0.0);
        }
        let context = context_with(source);
        let storm_stag = detached(&context, PrefabType::StormStag, Vector3::ZERO);

        StormStagPrefabInitializer.initialize(&storm_stag);

        let overcharge = storm_stag
            .get_components_to_add_of::<OverchargeStatusEffect>()
            .into_iter()
            .next()
            .expect("overcharge");
        assert!(overcharge.get_remaining() > 0.0 && overcharge.get_remaining().is_infinite());
        assert!(storm_stag.get_effects().contains(&Effect::Overcharge));
    }
}
