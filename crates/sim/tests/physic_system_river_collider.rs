//! Port of `PhysicSystemRiverColliderTest.java` and its `RiverWorld.java` fixture.
//!
//! The river is held by the colliders of its water cells, through the real physics system and the
//! real prefab initializers. The frame length is 0.05 s, the loop's 20 frames per second. Walking
//! speed 3 is a fast ground mob; 6 is a coward's panic flee (twice the walking speed); 8 is the
//! boulder strike push at mass 1 and 4 is the status knockback at full proximity.
//!
//! Java's bodies carry a `DummyMob` for their hp; the mob track has not ported it yet, so a
//! test-local component stands in as the `Damageable` that makes a body a ground body.

use std::cell::Cell;
use std::rc::Rc;

use ac_sim::component_interfaces;
use ac_sim::game::domain::attack_info::AttackInfo;
use ac_sim::game::domain::map::terrain::Terrain;
use ac_sim::game::domain::object::component::damageable::Damageable;
use ac_sim::game::domain::object::component::physic::circle_collider::CircleCollider;
use ac_sim::game::domain::object::component::physic::collidable::Collidable;
use ac_sim::game::domain::object::component::physic::rigid_body::RigidBody;
use ac_sim::game::domain::object::component::{Component, ComponentBase};
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
use ac_sim::game::dto::{Master, Status};
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::system::GameSystem;
use ac_sim::game::service::system::physic_system::PhysicSystem;
use ac_sim::game::util::collision_checker;

const DELTA_TIME: f32 = 0.05;

/// Counts the collision callbacks, so a test can see whether a pair was reported at all.
struct Touchable {
    base: ComponentBase,
    touches: Cell<i32>,
}

impl Collidable for Touchable {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {
        self.touches.set(self.touches.get() + 1);
    }

    fn on_collision(&self, _other_object: &GameObjectRef) {
        self.touches.set(self.touches.get() + 1);
    }
}

impl Component for Touchable {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Collidable);
}

/// Stands in for Java's `DummyMob`: it has hp, so the body is a ground body.
struct Hp {
    base: ComponentBase,
}

impl Damageable for Hp {
    fn on_damaged(&self, _attack_info: AttackInfo) {}
    fn on_damaged_with_delay(&self, _attack_info: AttackInfo, _delay: f32) {}
}

impl Component for Hp {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Damageable);
}

/// A real context, real session data and the real physics system, with no client-facing
/// observer. The terrain is set before the water cells exist, the way the loop does it.
struct RiverWorld {
    context: Rc<GameContext>,
    physic_system: PhysicSystem,
    water: Vec<GameObjectRef>,
}

impl RiverWorld {
    fn new(terrain: &'static Terrain) -> Self {
        let context = GameContext::for_test();
        context.set_delta_time(DELTA_TIME);
        let mut world = Self {
            context,
            physic_system: PhysicSystem::new(),
            water: Vec::new(),
        };

        // GameObject::new runs the real WallPrefabInitializer and RiverWaterPrefabInitializer
        let wall = GameObject::new(
            Master::None,
            PrefabType::Wall,
            Vector3::ZERO,
            &world.context,
        );
        wall.flush_components();
        world.add(&wall);

        world.context.set_terrain(terrain);
        for cell in terrain.water_cells() {
            let water = GameObject::new(
                Master::None,
                PrefabType::RiverWater,
                cell.center(),
                &world.context,
            );
            water.flush_components();
            world.add(&water);
            world.water.push(water);
        }
        world
    }

    fn add(&self, game_object: &GameObjectRef) {
        game_object.set_status(Status::Idle);
        self.context
            .get_game_session_data()
            .push_game_object(game_object.clone());
    }

    fn remove(&self, game_object: &GameObjectRef) {
        self.context
            .get_game_session_data()
            .remove_game_object(game_object);
    }

    /// A body that never moves by itself: a target for walkers, or a body for the tests to push.
    fn body(&self, master: Master, position: Vector3) -> GameObjectRef {
        self.body_with_mass(master, position, 2)
    }

    fn body_with_mass(&self, master: Master, position: Vector3, mass: i32) -> GameObjectRef {
        let body = GameObject::new_detached(master, PrefabType::FireSlime, position, &self.context);
        body.add_component(RigidBody::new(&body, mass));
        body.add_collider(CircleCollider::new(&body, 0.5, false));
        body.add_component(touchable(&body));
        body.add_component(Rc::new(Hp {
            base: ComponentBase::new(&body),
        }));
        body.flush_components();
        self.add(&body);
        body
    }

    fn flyer(&self, position: Vector3) -> GameObjectRef {
        self.body(Master::LeftPlayer, position.with_y(3.0))
    }

    /// A projectile: a trigger-free body with a collider and a collision handler but no hp.
    fn projectile(&self, position: Vector3) -> GameObjectRef {
        let projectile = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::FireShot,
            position,
            &self.context,
        );
        projectile.add_component(RigidBody::new(&projectile, 1));
        projectile.add_collider(CircleCollider::new(&projectile, 0.25, false));
        projectile.add_component(touchable(&projectile));
        projectile.flush_components();
        self.add(&projectile);
        projectile
    }

    /// Whether the body's collider touches any side of any river cell.
    fn touches_water(&self, body: &GameObject) -> bool {
        self.water
            .iter()
            .any(|cell| collision_checker::is_colliding(cell, body))
    }

    fn tick(&mut self) {
        self.context.increment_frame_num();
        self.physic_system.update(&self.context);
    }
}

fn touchable(game_object: &GameObject) -> Rc<Touchable> {
    Rc::new(Touchable {
        base: ComponentBase::new(game_object),
        touches: Cell::new(0),
    })
}

fn push(body: &GameObject, x: f32, z: f32) {
    body.get_component::<RigidBody>()
        .expect("a body has a rigid body")
        .add_velocity(Vector3::new(x, 0.0, z));
}

/// Pushes the body with a constant velocity every frame and returns the furthest x it reached on
/// the way.
fn walk(
    world: &mut RiverWorld,
    body: &GameObject,
    velocity_x: f32,
    velocity_z: f32,
    frames: i32,
) -> f32 {
    let mut furthest = body.get_position().x;
    for _ in 0..frames {
        push(body, velocity_x, velocity_z);
        world.tick();
        furthest = if velocity_x >= 0.0 {
            furthest.max(body.get_position().x)
        } else {
            furthest.min(body.get_position().x)
        };
    }
    furthest
}

fn river() -> &'static Terrain {
    Terrain::river_layout()
}

fn close(actual: f32, expected: f32, tolerance: f32) -> bool {
    (actual - expected).abs() <= tolerance
}

#[test]
fn a_body_walking_straight_at_the_water_from_the_left_bank_stops_at_the_bank() {
    let mut world = RiverWorld::new(river());
    for z in [0.5, 4.5, 5.5, 9.5] {
        let body = world.body(Master::LeftPlayer, Vector3::new(5.0, 0.0, z));

        let furthest = walk(&mut world, &body, 3.0, 0.0, 120);

        assert!(furthest < 8.0 - 0.5 + 0.15, "z={z} furthest={furthest}");
        assert!(!river().is_water_at(body.get_position()));
    }
}

#[test]
fn a_body_walking_straight_at_the_water_from_the_right_bank_stops_at_the_bank() {
    let mut world = RiverWorld::new(river());
    for z in [0.5, 4.5, 5.5, 9.5] {
        let body = world.body(Master::LeftPlayer, Vector3::new(13.0, 0.0, z));

        let furthest = walk(&mut world, &body, -3.0, 0.0, 120);

        assert!(furthest > 10.0 + 0.5 - 0.15, "z={z} furthest={furthest}");
        assert!(!river().is_water_at(body.get_position()));
    }
}

#[test]
fn a_body_walking_along_the_bridge_edge_into_the_side_of_the_water_stops_on_the_bridge() {
    // from (8.5, 2.5) on the bridge going +z, it stops at the lower side z = 4 of water cell (8, 4)
    let mut world = RiverWorld::new(river());
    let body = world.body(Master::LeftPlayer, Vector3::new(8.5, 0.0, 2.5));

    for _ in 0..80 {
        push(&body, 0.0, 3.0);
        world.tick();
    }

    assert!(body.get_position().z < 4.0 - 0.5 + 0.15);
    assert!(close(body.get_position().x, 8.5, 1e-4));
}

#[test]
fn a_knockback_of_boulder_strength_does_not_carry_a_body_across_the_river() {
    // boulder strike: speed 8 for 0.65 s at mass 1 travels 5.2 unblocked; the water is 2 wide
    let mut world = RiverWorld::new(river());
    for mass in [1, 2] {
        for z in [5.0, 4.2, 5.8] {
            let left = world.body_with_mass(Master::LeftPlayer, Vector3::new(6.9, 0.0, z), mass);
            let right = world.body_with_mass(Master::RightPlayer, Vector3::new(11.1, 0.0, z), mass);
            let speed = 8.0 / (mass as f64).sqrt() as f32;

            for _ in 0..13 {
                push(&left, speed, 0.0);
                push(&right, -speed, 0.0);
                world.tick();
                assert!(left.get_position().x < 8.0, "mass={mass} z={z}");
                assert!(right.get_position().x > 10.0, "mass={mass} z={z}");
            }
            left.destroy();
            right.destroy();
            world.remove(&left);
            world.remove(&right);
        }
    }
}

#[test]
fn a_body_is_stopped_at_speeds_up_to_twelve_units_per_second_from_the_start_used() {
    // the fastest value in the game is 8. Faster than 10 can skip the 0.5 in front of the side,
    // so it depends on the start position
    let mut world = RiverWorld::new(river());
    for speed in [1.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0] {
        let body = world.body(Master::LeftPlayer, Vector3::new(5.2, 0.0, 5.0));

        let furthest = walk(&mut world, &body, speed, 0.0, 60);

        assert!(furthest < 8.0, "speed={speed} furthest={furthest}");
        world.remove(&body);
    }
}

#[test]
fn a_body_headed_for_a_convex_corner_of_a_pocket_does_not_enter_the_water() {
    // corner (8, 4) of water cell (8, 4), where its lower and left sides meet. The body may slide
    // toward the bridge and cross it
    let mut world = RiverWorld::new(river());
    for velocity in [(3.0, 3.0), (4.0, 2.0), (2.0, 4.0), (3.0, 3.2)] {
        let body = world.body(Master::LeftPlayer, Vector3::new(6.8, 0.0, 2.8));

        for frame in 0..100 {
            push(&body, velocity.0, velocity.1);
            world.tick();
            assert!(
                !river().is_water_at(body.get_position()),
                "{:?} frame {frame}",
                body.get_position()
            );
        }
        world.remove(&body);
    }
}

#[test]
fn a_body_pressed_along_the_bank_slides_along_it() {
    let mut world = RiverWorld::new(river());
    let body = world.body(Master::LeftPlayer, Vector3::new(7.4, 0.0, 4.2));

    for _ in 0..15 {
        push(&body, 3.0, 2.0);
        world.tick();
    }

    // The bank only cancels the x part, so z keeps its 2 * 0.05 * 15 = 1.5. The pocket corner at
    // (8, 4) deflects the first touch; in Java by an amount that depends on the hash order of the
    // pairs (1.43 or 1.55). The port resolves pairs in a fixed order, so it is one of the two.
    let slide = body.get_position().z - 4.2;
    assert!(body.get_position().x < 8.0 - 0.5 + 0.15);
    assert!((1.3..=1.7).contains(&slide), "slide {slide}");
    assert!(!river().is_water_at(body.get_position()));
}

#[test]
fn a_crowd_leaning_on_the_bank_does_not_push_a_body_over() {
    let mut world = RiverWorld::new(river());
    let crowd: Vec<GameObjectRef> = (0..12)
        .map(|i| {
            world.body(
                Master::LeftPlayer,
                Vector3::new(
                    6.6 + (i % 3) as f32 * 0.35,
                    0.0,
                    4.1 + (i / 3) as f32 * 0.55,
                ),
            )
        })
        .collect();

    for frame in 0..300 {
        for body in crowd.iter().step_by(2) {
            // every other body leans on the bank, the rest stand idle and take the push
            push(body, 3.0, 0.0);
        }
        world.tick();
        for body in &crowd {
            // a body may slide off the bank end onto a bridge, but never into the water
            assert!(
                !river().is_water_at(body.get_position()),
                "{:?} frame {frame}",
                body.get_position()
            );
        }
    }
}

#[test]
fn a_flyer_crosses_the_river_untouched() {
    let mut world = RiverWorld::new(river());
    let flyer = world.flyer(Vector3::new(5.0, 3.0, 5.0));

    for _ in 0..80 {
        push(&flyer, 3.0, 0.0);
        world.tick();
    }

    // 80 frames take x from 5 to 17, over the water
    assert!(close(
        flyer.get_position().x,
        5.0 + 3.0 * DELTA_TIME * 80.0,
        1e-3
    ));
    assert_eq!(flyer.get_position().z, 5.0);
}

#[test]
fn a_projectile_crosses_the_river_untouched_at_ground_height_too() {
    // 14 is evil_ent's projectile_speed. Without Damageable it is not a ground body
    let mut world = RiverWorld::new(river());
    for height in [0.0, 0.5] {
        let projectile = world.projectile(Vector3::new(5.0, height, 5.0));

        for _ in 0..15 {
            push(&projectile, 14.0, 0.0);
            world.tick();
        }

        assert!(
            close(
                projectile.get_position().x,
                5.0 + 14.0 * DELTA_TIME * 15.0,
                1e-3
            ),
            "height={height}"
        );
        world.remove(&projectile);
    }
}

#[test]
fn a_dying_body_falling_over_the_water_is_not_held_by_it() {
    let mut world = RiverWorld::new(river());
    let body = world.body(Master::LeftPlayer, Vector3::new(7.7, 0.0, 5.0));
    body.set_status(Status::Dying);

    for _ in 0..20 {
        push(&body, 3.0, 0.0);
        world.tick();
    }

    assert!(close(
        body.get_position().x,
        7.7 + 3.0 * DELTA_TIME * 20.0,
        1e-3
    ));
}

#[test]
fn a_ground_body_crosses_a_bridge_from_end_to_end_without_touching_any_edge() {
    // the middle lines of the bridges (z = 2.5, 7.5) are 1.5 from the water sides
    let mut world = RiverWorld::new(river());
    for z in [2.5, 7.5] {
        let body = world.body(Master::LeftPlayer, Vector3::new(5.0, 0.0, z));

        for frame in 0..80 {
            push(&body, 3.0, 0.0);
            world.tick();
            assert!(!world.touches_water(&body), "z={z} frame {frame}");
        }

        // x = 5 to 17: from the left bank to the right bank, over the whole 2-wide bridge
        assert!(close(
            body.get_position().x,
            5.0 + 3.0 * DELTA_TIME * 80.0,
            1e-3
        ));
        assert_eq!(body.get_position().z, z);
        world.remove(&body);
    }
}

#[test]
fn water_only_pushes_and_never_reports_a_collision_to_either_side() {
    let mut world = RiverWorld::new(river());
    let body = world.body(Master::LeftPlayer, Vector3::new(7.3, 0.0, 5.0));

    walk(&mut world, &body, 3.0, 0.0, 40);

    let touchable = body
        .get_component::<Touchable>()
        .expect("the body has its recorder");
    assert_eq!(touchable.touches.get(), 0);
}

#[test]
fn a_body_that_ends_up_inside_a_pocket_cannot_leave_it_but_is_not_thrown_across() {
    // a body moved into the water by set_position: the sides push it back inward, so it stays in
    // the water cells (8..10, 4..6)
    let mut world = RiverWorld::new(river());
    let directions = [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (1.0, 1.0),
        (-1.0, 1.0),
        (1.0, -1.0),
        (-1.0, -1.0),
    ];
    for direction in directions {
        let body = world.body(Master::LeftPlayer, Vector3::new(5.0, 0.0, 5.0));
        body.set_position(Vector3::new(8.3, 0.0, 5.1));

        for _ in 0..100 {
            push(&body, direction.0 * 3.0, direction.1 * 3.0);
            world.tick();
        }

        let end = body.get_position();
        assert!(
            (8.0..=10.0).contains(&end.x),
            "direction {direction:?} end {end:?}"
        );
        assert!(
            (4.0..=6.0).contains(&end.z),
            "direction {direction:?} end {end:?}"
        );
        world.remove(&body);
    }
}
