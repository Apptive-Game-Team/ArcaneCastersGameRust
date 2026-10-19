//! Port of `PhysicSystemWallCollisionTest.java`, without the mobs.
//!
//! The Java tests drive a `CowardMob` and a `StormStagMob` in their panic state into the map
//! wall. Those mobs belong to the mob track; until it lands, the same push (a panic flee at twice
//! the walking speed) is applied to the rigid body directly. The mob-driven versions are to be
//! added with the mobs.

use std::rc::Rc;

use ac_sim::game::domain::object::component::physic::circle_collider::CircleCollider;
use ac_sim::game::domain::object::component::physic::rigid_body::RigidBody;
use ac_sim::game::domain::object::component::physic::wall_collision::WallCollision;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
use ac_sim::game::dto::{Master, Status};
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
fn full_map_wall_keeps_a_fleeing_unit_inside() {
    let context = GameContext::for_test();
    context.set_delta_time(0.1);
    let unit = unit(&context, Vector3::new(0.4, 0.0, 5.0), 2, 0.5);
    wall(&context);

    let mut physic_system = PhysicSystem::new();
    for _ in 0..5 {
        unit.get_component::<RigidBody>()
            .unwrap()
            .add_velocity(Vector3::new(-6.0, 0.0, 0.0));

        physic_system.update(&context);

        assert!(!unit.is_destroyed());
        assert!(unit.get_position().x >= 0.0, "{:?}", unit.get_position());
    }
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
