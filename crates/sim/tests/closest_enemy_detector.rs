//! Port of `ClosestEnemyDetectorTest.java`.
//!
//! Java mocks the `GameContext` and some of the objects; here they are real detached objects in a
//! test context. A `DummyMob` stands in for Java's `TestMob` (a `Mob` with hp, so a `Damageable`).

use std::cell::Cell;
use std::rc::Rc;

use ac_sim::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use ac_sim::game::domain::object::component::Component;
use ac_sim::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use ac_sim::game::domain::object::component::effect::statuseffect::frenzy_status_effect::FrenzyStatusEffect;
use ac_sim::game::domain::object::component::mob::detector::closest_enemy_detector::ClosestEnemyDetector;
use ac_sim::game::domain::object::component::mob::detector::detector::Detector;
use ac_sim::game::domain::object::component::mob::detector::multi_enemy_detector::MultiEnemyDetector;
use ac_sim::game::domain::object::component::mob::detector::priority_enemy_detector::PriorityEnemyDetector;
use ac_sim::game::domain::object::component::mob::detector::target_category::TargetCategory;
use ac_sim::game::domain::object::component::mob::detector::target_mask::TargetMask;
use ac_sim::game::domain::object::component::mob::pve_shield_component::PveShieldComponent;
use ac_sim::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
use ac_sim::game::dto::{Master, Status};
use ac_sim::game::service::game_context::GameContext;

const GROUND_HEIGHT: f32 = 0.0;
const AIR_HEIGHT: f32 = AERIAL_MOB_INIT_HEIGHT;

fn register(context: &GameContext, game_objects: &[&GameObjectRef]) {
    for game_object in game_objects {
        context
            .get_game_session_data()
            .push_game_object((*game_object).clone());
    }
}

fn enemy(context: &GameContext, master: Master, x: f32, y: f32) -> GameObjectRef {
    let game_object = GameObject::new_detached(
        master,
        PrefabType::WaterSlime,
        Vector3::new(x, y, 0.0),
        context,
    );
    game_object.add_component_immediately(DummyMob::new(&game_object, 10));
    game_object.set_status(Status::Idle);
    game_object
}

fn enemy_at(context: &GameContext, master: Master, x: f32) -> GameObjectRef {
    enemy(context, master, x, 0.0)
}

fn same(detected: Option<GameObjectRef>, expected: &GameObjectRef) -> bool {
    detected.is_some_and(|object| Rc::ptr_eq(&object, expected))
}

fn bare_self(context: &GameContext, master: Master) -> GameObjectRef {
    GameObject::new_detached(master, PrefabType::WaterSlime, Vector3::ZERO, context)
}

#[test]
fn filtered_detection_skips_a_closer_enemy_outside_the_allowed_area() {
    let context = GameContext::for_test();
    let self_object = bare_self(&context, Master::LeftPlayer);
    let closer_filtered_out = enemy_at(&context, Master::RightPlayer, 1.0);
    let farther_allowed = enemy_at(&context, Master::RightPlayer, 2.0);
    register(&context, &[&closer_filtered_out, &farther_allowed]);

    let detector = ClosestEnemyDetector::new(&context, TargetMask::Ground.bit());
    let allowed = farther_allowed.clone();
    let detected = detector.detect_with(&self_object, &move |target| {
        std::ptr::eq(target, Rc::as_ptr(&allowed))
    });

    assert!(same(detected, &farther_allowed));
}

#[test]
fn frenzied_mob_can_target_another_frenzied_mob_with_the_same_neutral_master() {
    let context = GameContext::for_test();
    let self_object = bare_self(&context, Master::LeftPlayer);
    self_object.add_component_immediately(DummyMob::new(&self_object, 10));
    let frenzy = FrenzyStatusEffect::new(&self_object, 10.0, StatusEffectKey::FrenzyReceive);
    self_object.add_component_immediately(frenzy.clone());
    frenzy.start();
    assert_eq!(self_object.get_master(), Master::None);
    let other_frenzied_mob = enemy_at(&context, Master::None, 1.0);
    register(&context, &[&other_frenzied_mob]);

    let detector = ClosestEnemyDetector::new(&context, TargetMask::Ground.bit());

    assert!(same(detector.detect(&self_object), &other_frenzied_mob));
}

#[test]
fn non_frenzied_mob_still_ignores_targets_with_the_same_master() {
    let context = GameContext::for_test();
    let self_object = bare_self(&context, Master::LeftPlayer);
    let ally = enemy_at(&context, Master::LeftPlayer, 1.0);
    register(&context, &[&ally]);

    let detector = ClosestEnemyDetector::new(&context, TargetMask::Ground.bit());

    assert!(detector.detect(&self_object).is_none());
}

#[test]
fn picks_closest_across_ground_and_air_when_targeting_any() {
    let context = GameContext::for_test();
    let self_object = enemy(&context, Master::LeftPlayer, 0.0, AIR_HEIGHT);
    let far_air = enemy(&context, Master::RightPlayer, 6.0, AIR_HEIGHT);
    let close_ground = enemy(&context, Master::RightPlayer, 2.0, GROUND_HEIGHT);
    register(&context, &[&far_air, &close_ground]);

    let detected = ClosestEnemyDetector::new(&context, TargetMask::Any.bit()).detect(&self_object);

    assert!(same(detected, &close_ground));
}

#[test]
fn repeats_the_same_choice_for_the_same_world_state() {
    let context = GameContext::for_test();
    let self_object = enemy(&context, Master::LeftPlayer, 0.0, AIR_HEIGHT);
    let air = enemy(&context, Master::RightPlayer, 3.0, AIR_HEIGHT);
    let ground = enemy(&context, Master::RightPlayer, 3.0, GROUND_HEIGHT);
    register(&context, &[&air, &ground]);
    let detector = ClosestEnemyDetector::new(&context, TargetMask::Any.bit());

    let first = detector.detect(&self_object);
    let second = detector.detect(&self_object);

    assert!(first.is_some());
    assert!(Rc::ptr_eq(
        first.as_ref().unwrap(),
        second.as_ref().unwrap()
    ));
    assert!(same(first, &air));
}

#[test]
fn ignores_allies_self_destroyed_and_uninitialized_targets() {
    let context = GameContext::for_test();
    let self_object = enemy(&context, Master::LeftPlayer, 0.0, AIR_HEIGHT);
    register(&context, &[&self_object]);
    let ally = enemy(&context, Master::LeftPlayer, 1.0, GROUND_HEIGHT);
    register(&context, &[&ally]);
    let destroyed = enemy(&context, Master::RightPlayer, 2.0, GROUND_HEIGHT);
    destroyed.set_status(Status::Destroyed);
    register(&context, &[&destroyed]);
    let uninitialized = GameObject::new_detached(
        Master::RightPlayer,
        PrefabType::WaterSlime,
        Vector3::new(3.0, GROUND_HEIGHT, 0.0),
        &context,
    );
    uninitialized.add_component_immediately(DummyMob::new(&uninitialized, 10));
    register(&context, &[&uninitialized]);
    let reachable = enemy(&context, Master::RightPlayer, 9.0, GROUND_HEIGHT);
    register(&context, &[&reachable]);

    let detected = ClosestEnemyDetector::new(&context, TargetMask::Any.bit()).detect(&self_object);

    assert!(same(detected, &reachable));
}

#[test]
fn keeps_ground_only_detectors_unchanged() {
    let context = GameContext::for_test();
    let self_object = enemy(&context, Master::LeftPlayer, 0.0, GROUND_HEIGHT);
    let air = enemy(&context, Master::RightPlayer, 1.0, AIR_HEIGHT);
    let ground = enemy(&context, Master::RightPlayer, 5.0, GROUND_HEIGHT);
    register(&context, &[&air, &ground]);

    let detected =
        ClosestEnemyDetector::new(&context, TargetMask::Ground.bit()).detect(&self_object);

    assert!(same(detected, &ground));
}

#[test]
fn enemy_detectors_skip_invincible_targets_until_immunity_ends() {
    let context = GameContext::for_test();
    let self_object = bare_self(&context, Master::LeftPlayer);
    let invincible = enemy_at(&context, Master::RightPlayer, 1.0);
    let vulnerable = enemy_at(&context, Master::RightPlayer, 2.0);
    let shield_up = Rc::new(Cell::new(true));
    let shield_state = shield_up.clone();
    invincible.add_component_immediately(PveShieldComponent::new(
        &invincible,
        Rc::new(move || shield_state.get()),
    ));
    register(&context, &[&invincible, &vulnerable]);

    let closest = ClosestEnemyDetector::new(&context, TargetMask::Ground.bit());
    let multi = MultiEnemyDetector::new(&context, TargetMask::Ground.bit());
    let priority = PriorityEnemyDetector::new(
        &context,
        TargetMask::Ground.bit(),
        10.0,
        vec![TargetCategory::Building],
    );
    for detector in [&closest as &dyn Detector, &multi, &priority] {
        assert!(same(detector.detect(&self_object), &vulnerable));
    }
    let targets = multi.detect_in_range(&self_object, 2, 10.0);
    assert_eq!(targets.len(), 1);
    assert!(Rc::ptr_eq(&targets[0], &vulnerable));

    vulnerable.destroy();
    for detector in [&closest as &dyn Detector, &multi, &priority] {
        assert!(detector.detect(&self_object).is_none());
    }

    shield_up.set(false);
    for detector in [&closest as &dyn Detector, &multi, &priority] {
        assert!(same(detector.detect(&self_object), &invincible));
    }
}
