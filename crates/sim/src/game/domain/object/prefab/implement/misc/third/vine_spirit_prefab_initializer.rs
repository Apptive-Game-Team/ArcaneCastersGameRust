//! Port of `J/game/domain/object/prefab/implement/misc/third/VineSpiritPrefabInitializer.java`.

use std::rc::Rc;

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::detector::air_priority_enemy_detector::AirPriorityEnemyDetector;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob;
use crate::game::domain::object::component::mob::statemachine::attacker::effect_provide_projectile_range_attack_mob::EffectProvideProjectileRangeAttackMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;
use crate::game::dto::effect::Effect;

#[derive(Debug, Default)]
pub struct VineSpiritPrefabInitializer;

impl PrefabInitializer for VineSpiritPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::VineSpirit
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::VineSpirit);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            p.int_value(ParameterKey::Mass),
        ));
        game_object.add_component_immediately(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        let mob = EffectProvideProjectileRangeAttackMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            p.float_value(ParameterKey::Speed),
            TargetMask::Any.bit(),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::AttackInterval),
            p.float_value(ParameterKey::AttackRange),
            Effect::Snared,
            "NatureShot",
            0.5,
        );
        mob.as_behavior_mob()
            .set_detector(Rc::new(AirPriorityEnemyDetector::new(
                &context,
                p.float_value(ParameterKey::AttackRange) as f64,
            )));
        game_object.add_component_immediately(mob);
        game_object.set_element(ElementType::Nature);
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
    use crate::game::domain::object::component::mob::detector::detector::Detector;
    use crate::game::domain::object::component::test_support::{
        TestMob, context_with_parameters, detached,
    };
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

    fn fixture() -> (Rc<GameContext>, GameObjectRef, Rc<dyn Detector>) {
        let context = context_with_parameters(&[
            ("vine_spirit", "mass", 1.0),
            ("vine_spirit", "radius", 0.3),
            ("vine_spirit", "hp", 100.0),
            ("vine_spirit", "speed", 1.0),
            ("vine_spirit", "damage", 10.0),
            ("vine_spirit", "attack_interval", 1.0),
            ("vine_spirit", "attack_range", 4.0),
        ]);
        let spirit = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::VineSpirit,
            Vector3::ZERO,
        );
        VineSpiritPrefabInitializer.initialize(&spirit);
        let detector = spirit
            .get_component::<EffectProvideProjectileRangeAttackMob>()
            .unwrap()
            .as_behavior_mob()
            .get_detector();
        (context, spirit, detector)
    }

    fn enemy(context: &GameContext, x: f32, air: bool) -> GameObjectRef {
        let target = detached(
            context,
            Master::RightPlayer,
            PrefabType::WindSpirit,
            Vector3::new(x, if air { AERIAL_MOB_INIT_HEIGHT } else { 0.0 }, 0.0),
        );
        target.set_status(Status::Idle);
        target.add_component_immediately(TestMob::new(&target, 100, 1.0));
        context
            .get_game_session_data()
            .push_game_object(target.clone());
        target
    }

    #[test]
    fn selects_nearest_air_enemy_in_attack_range_before_closer_ground_enemy() {
        let (context, spirit, detector) = fixture();
        enemy(&context, 1.0, false);
        enemy(&context, 4.0, true);
        let nearest_air = enemy(&context, 3.0, true);

        assert!(Rc::ptr_eq(&detector.detect(&spirit).unwrap(), &nearest_air));
    }

    #[test]
    fn selects_closer_ground_enemy_when_air_enemy_is_outside_attack_range() {
        let (context, spirit, detector) = fixture();
        enemy(&context, 8.0, true);
        let ground = enemy(&context, 1.0, false);

        assert!(Rc::ptr_eq(&detector.detect(&spirit).unwrap(), &ground));
    }

    #[test]
    fn selects_closest_enemy_when_all_enemies_are_outside_attack_range() {
        let (context, spirit, detector) = fixture();
        enemy(&context, 8.0, true);
        let ground = enemy(&context, 6.0, false);

        assert!(Rc::ptr_eq(&detector.detect(&spirit).unwrap(), &ground));
        ground.set_status(Status::Destroyed);
        let air = enemy(&context, 5.0, true);

        assert!(Rc::ptr_eq(&detector.detect(&spirit).unwrap(), &air));
    }

    #[test]
    fn includes_source_collider_radius_in_air_priority_range() {
        let (context, spirit, detector) = fixture();
        enemy(&context, 1.0, false);
        let air = enemy(&context, 4.2, true);

        assert!(Rc::ptr_eq(&detector.detect(&spirit).unwrap(), &air));
        air.set_position(Vector3::new(4.4, AERIAL_MOB_INIT_HEIGHT, 0.0));
        assert_eq!(
            TargetMask::of(&detector.detect(&spirit).unwrap()),
            TargetMask::Ground.bit()
        );
    }

    #[test]
    fn selects_nearest_ground_enemy_when_no_air_enemy_exists() {
        let (context, spirit, detector) = fixture();
        enemy(&context, 5.0, false);
        let nearest_ground = enemy(&context, 1.0, false);

        assert!(Rc::ptr_eq(
            &detector.detect(&spirit).unwrap(),
            &nearest_ground
        ));
    }

    #[test]
    fn ignores_destroyed_and_friendly_air_units() {
        let (context, spirit, detector) = fixture();
        let destroyed = enemy(&context, 2.0, true);
        destroyed.set_status(Status::Destroyed);
        let friendly = enemy(&context, 3.0, true);
        friendly.set_master(Master::LeftPlayer);
        let ground = enemy(&context, 1.0, false);

        assert!(Rc::ptr_eq(&detector.detect(&spirit).unwrap(), &ground));
    }

    #[test]
    fn falls_back_to_ground_when_filter_excludes_air() {
        let (context, spirit, detector) = fixture();
        enemy(&context, 3.0, true);
        let ground = enemy(&context, 1.0, false);

        let selected = detector.detect_with(&spirit, &|candidate| {
            TargetMask::of(candidate) == TargetMask::Ground.bit()
        });
        assert!(Rc::ptr_eq(&selected.unwrap(), &ground));
    }
}
