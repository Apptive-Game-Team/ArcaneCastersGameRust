//! Port of `PhysicSystemWallCollisionTest.java`.
//!
//! The two Java tests drive a `CowardMob` and a `StormStagMob` in their panic state into the map
//! wall. The other two tests have no Java counterpart: they pin the wall-less case and the plain
//! body-to-body push with a stand-in unit that only carries a `WallCollision`.

use std::rc::Rc;

use ac_sim::game::config::game_config;
use ac_sim::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use ac_sim::game::domain::object::component::mob::detector::target_mask::TargetMask;
use ac_sim::game::domain::object::component::mob::movement_speed_tracker::MovementSpeedTracker;
use ac_sim::game::domain::object::component::mob::statemachine::attacker::coward_mob::CowardMob;
use ac_sim::game::domain::object::component::mob::statemachine::attacker::storm_stag_mob::{
    PanicState, StormStagMob,
};
use ac_sim::game::domain::object::component::physic::circle_collider::CircleCollider;
use ac_sim::game::domain::object::component::physic::edge_collider::EdgeCollider;
use ac_sim::game::domain::object::component::physic::rigid_body::RigidBody;
use ac_sim::game::domain::object::component::physic::wall_collision::WallCollision;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
use ac_sim::game::dto::{Effect, Master, Status};
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::system::GameSystem;
use ac_sim::game::service::system::physic_system::PhysicSystem;

fn unit(context: &Rc<GameContext>, position: Vector3, mass: i32, radius: f32) -> GameObjectRef {
    let unit =
        GameObject::new_detached(Master::LeftPlayer, PrefabType::ZapMouse, position, context);
    unit.add_component(RigidBody::new(&unit, mass));
    // the wall pairs only with objects that own a collision handler
    unit.add_component(WallCollision::new(&unit));
    unit.add_collider(CircleCollider::new(&unit, radius, false));
    unit.flush_components();
    unit.set_status(Status::Idle);
    context
        .get_game_session_data()
        .push_game_object(unit.clone());
    unit
}

fn wall(context: &Rc<GameContext>) -> GameObjectRef {
    // the real WallPrefabInitializer: four edges and a WallCollision
    let wall = GameObject::new(Master::None, PrefabType::Wall, Vector3::ZERO, context);
    wall.flush_components();
    context
        .get_game_session_data()
        .push_game_object(wall.clone());
    wall
}

#[test]
fn full_map_wall_keeps_coward_inside_during_actual_panic_state() {
    let context = GameContext::for_test();
    context.set_delta_time(0.1);
    let unit = GameObject::new_detached(
        Master::LeftPlayer,
        PrefabType::ZapMouse,
        Vector3::new(0.4, 0.0, 5.0),
        &context,
    );
    let rigid_body = RigidBody::new(&unit, 2);
    let coward_mob = CowardMob::new(&unit, 10, 2.0, TargetMask::Ground.bit(), 1, 1.0, 3.0, 1.0);
    unit.add_component(rigid_body);
    unit.add_component(coward_mob.clone());
    unit.add_component(CommonEffectReceiver::new(&unit));
    unit.add_collider(CircleCollider::new(&unit, 0.5, false));
    unit.flush_components();
    unit.set_status(Status::Idle);
    context
        .get_game_session_data()
        .push_game_object(unit.clone());

    let threat = GameObject::new_detached(
        Master::RightPlayer,
        PrefabType::FireSpirit,
        Vector3::new(2.0, 0.0, 5.0),
        &context,
    );
    coward_mob.set_panic(threat);

    wall(&context);

    let mut physic_system = PhysicSystem::new();
    for _ in 0..5 {
        unit.update();
        assert!(unit.get_effects().contains(&Effect::Panic));

        physic_system.update(&context);

        assert!(!unit.is_destroyed());
        assert!(unit.get_position().x >= 0.0, "{:?}", unit.get_position());
    }
}

#[test]
fn storm_stag_flees_along_the_wall_for_the_full_duration() {
    let context = GameContext::for_test();
    context.set_delta_time(0.05);

    let stag = GameObject::new_detached(
        Master::LeftPlayer,
        PrefabType::StormStag,
        Vector3::new(0.4, 0.0, 5.0),
        &context,
    );
    stag.add_component(RigidBody::new(&stag, 3));
    stag.add_component(MovementSpeedTracker::new(&stag, 3.0));
    let mob = StormStagMob::new(&stag, 150, 3.0, TargetMask::Ground.bit(), 20, 5.0, 2.0, 2.0);
    stag.add_component(mob.clone());
    stag.add_collider(CircleCollider::new(&stag, 0.8, false));
    stag.flush_components();
    stag.set_status(Status::Idle);
    context
        .get_game_session_data()
        .push_game_object(stag.clone());

    // Java mocks the target and the threat; detached objects without components stand in.
    let target = GameObject::new_detached(
        Master::RightPlayer,
        PrefabType::RockSlime,
        Vector3::new(9.0, 0.0, 5.0),
        &context,
    );
    target.set_status(Status::Idle);
    mob.set_target(Some(target.clone()));

    let threat = GameObject::new_detached(
        Master::RightPlayer,
        PrefabType::RockSlime,
        Vector3::new(2.0, 0.0, 5.0),
        &context,
    );
    mob.set_state(mob.panic_state(threat));

    // only the left edge, as in the Java test
    let wall = GameObject::new_detached(Master::None, PrefabType::Wall, Vector3::ZERO, &context);
    wall.add_component(WallCollision::new(&wall));
    wall.add_collider(EdgeCollider::new(
        &wall,
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(0.0, 0.0, game_config::HEIGHT as f32),
        false,
    ));
    wall.flush_components();
    wall.set_status(Status::Idle);
    context
        .get_game_session_data()
        .push_game_object(wall.clone());

    let mut physics = PhysicSystem::new();
    stag.update();
    physics.update(&context);
    assert!(mob.state_machine().is_in_state::<PanicState>());

    for _ in 1..20 {
        stag.update();
        physics.update(&context);
    }

    assert!(mob.state_machine().is_in_state::<PanicState>());
    // 시작할 때 벽과 겹친 몸체는 물리 단계마다 조금씩 벽에서 밀려난다.
    assert!(stag.get_position().x > 0.4, "{:?}", stag.get_position());
    assert!((stag.get_position().z - 5.0).abs() > 2.0);
    for _ in 20..42 {
        stag.update();
        physics.update(&context);
    }
    assert!(!mob.state_machine().is_in_state::<PanicState>());
    assert!(!stag.is_destroyed());
}

#[test]
fn an_object_pushed_out_of_the_arena_without_a_wall_is_destroyed() {
    let context = GameContext::for_test();
    context.set_delta_time(0.1);
    let unit = unit(&context, Vector3::new(0.4, 0.0, 5.0), 2, 0.5);

    let mut physic_system = PhysicSystem::new();
    for _ in 0..5 {
        unit.get_component::<RigidBody>()
            .unwrap()
            .add_velocity(Vector3::new(-6.0, 0.0, 0.0));
        physic_system.update(&context);
    }

    assert!(unit.is_destroyed());
}

#[test]
fn two_overlapping_bodies_are_pushed_apart_with_the_capped_impulse() {
    let context = GameContext::for_test();
    context.set_delta_time(0.05);
    let left = unit(&context, Vector3::new(5.0, 0.0, 5.0), 1, 0.5);
    let right = unit(&context, Vector3::new(5.5, 0.0, 5.0), 1, 0.5);

    PhysicSystem::new().update(&context);

    // impulse 0 clamped to [-1, 1]: separating velocity is 0 so the impulse is 0 and nothing moves
    // until a body moves toward the other
    assert_eq!(left.get_position(), Vector3::new(5.0, 0.0, 5.0));
    assert_eq!(right.get_position(), Vector3::new(5.5, 0.0, 5.0));

    left.get_component::<RigidBody>()
        .unwrap()
        .add_velocity(Vector3::new(1.0, 0.0, 0.0));
    PhysicSystem::new().update(&context);

    // relative velocity 1 along the normal: impulse -(1 + 1) * -1 / 2 = 1, so the left body stops
    // and the right one takes its velocity
    assert_eq!(left.get_position(), Vector3::new(5.0, 0.0, 5.0));
    assert_eq!(right.get_position(), Vector3::new(5.55, 0.0, 5.0));
}
