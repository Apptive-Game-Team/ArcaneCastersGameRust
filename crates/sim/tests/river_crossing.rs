//! Port of `RiverCrossingTest.java` and the walker parts of its `RiverWorld.java` fixture.
//!
//! Ground units over the river with everything real: the terrain set on the context after the
//! navigation object was built (as the loop does), `BehaviorMob` walking the flow field, the
//! physics system and the water colliders. Ground units are meant to cross, and only on a bridge.

use std::cell::Cell;
use std::rc::Rc;

use ac_sim::component_interfaces;
use ac_sim::game::domain::map::terrain::Terrain;
use ac_sim::game::domain::object::component::mob::detector::target_mask::TargetMask;
use ac_sim::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
use ac_sim::game::domain::object::component::mob::statemachine::attacker::behavior_mob::BehaviorMob;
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

/// Counts the collision callbacks, as the fixture's `Touchable` does.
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

fn touchable(game_object: &GameObject) -> Rc<Touchable> {
    Rc::new(Touchable {
        base: ComponentBase::new(game_object),
        touches: Cell::new(0),
    })
}

/// A real context, real session data, real physics system and real prefab initializers for the
/// wall and the river cells. A frame is: every mob updates, then the physics system runs.
struct RiverWorld {
    context: Rc<GameContext>,
    physic_system: PhysicSystem,
    water: Vec<GameObjectRef>,
    mobs: Vec<GameObjectRef>,
}

impl RiverWorld {
    fn new(terrain: &'static Terrain) -> Self {
        let context = GameContext::for_test();
        context.set_delta_time(DELTA_TIME);
        let mut world = Self {
            context,
            physic_system: PhysicSystem::new(),
            water: Vec::new(),
            mobs: Vec::new(),
        };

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

    /// A ground walker of the left side that heads for the nearest right side object.
    fn walker(&mut self, position: Vector3, speed: f32) -> GameObjectRef {
        let walker = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::FireSlime,
            position,
            &self.context,
        );
        walker.add_component(RigidBody::new(&walker, 2));
        walker.add_collider(CircleCollider::new(&walker, 0.5, false));
        walker.add_component(touchable(&walker));
        walker.add_component(BehaviorMob::new(
            &walker,
            100,
            speed,
            TargetMask::Ground.bit(),
            1.0,
            1.0,
            Some(Rc::new(|_| true)),
        ));
        walker.flush_components();
        self.mobs.push(walker.clone());
        self.add(&walker);
        walker
    }

    /// A body that never moves by itself: a target for walkers.
    fn body(&self, master: Master, position: Vector3) -> GameObjectRef {
        let body = GameObject::new_detached(master, PrefabType::FireSlime, position, &self.context);
        body.add_component(RigidBody::new(&body, 2));
        body.add_collider(CircleCollider::new(&body, 0.5, false));
        body.add_component(touchable(&body));
        body.add_component(DummyMob::new(&body, 100));
        body.flush_components();
        self.add(&body);
        body
    }

    /// Whether the body's collider touches any side of any river cell.
    fn touches_water(&self, body: &GameObject) -> bool {
        self.water
            .iter()
            .any(|cell| collision_checker::is_colliding(cell, body))
    }

    fn tick(&mut self) {
        self.context.increment_frame_num();
        for mob in self.mobs.clone() {
            for component in mob.get_components::<BehaviorMob>() {
                component.update();
            }
        }
        self.physic_system.update(&self.context);
    }
}

#[test]
fn a_walker_crosses_on_the_middle_of_a_bridge_and_never_touches_the_water() {
    let mut world = RiverWorld::new(Terrain::river_layout());
    world.body(Master::RightPlayer, Vector3::new(16.0, 0.0, 5.0));
    let walker = world.walker(Vector3::new(2.0, 0.0, 5.0), 2.0);

    let mut last = walker.get_position();
    let mut crossings = Vec::new();
    for frame in 0..400 {
        world.tick();
        let position = walker.get_position();
        assert!(
            !world.touches_water(&walker),
            "frame {frame} at {position:?}"
        );
        if (last.x - 9.0) * (position.x - 9.0) < 0.0 {
            crossings.push(position.z);
        }
        last = position;
    }

    assert!(walker.get_position().x > 13.0);
    assert_eq!(crossings.len(), 1, "{crossings:?}");
    let z = crossings[0];
    assert!(
        (2.0..=3.0).contains(&z) || (7.0..=8.0).contains(&z),
        "crossed at z={z}"
    );
}

#[test]
fn a_crowd_of_walkers_all_reach_the_other_bank_over_the_bridges_and_never_stand_in_the_water() {
    let mut world = RiverWorld::new(Terrain::river_layout());
    world.body(Master::RightPlayer, Vector3::new(16.0, 0.0, 5.0));
    let mut crowd = Vec::new();
    for i in 0..12 {
        crowd.push(world.walker(
            Vector3::new(6.0 + (i % 3) as f32 * 0.4, 0.0, 3.5 + (i / 3) as f32 * 0.6),
            2.0,
        ));
    }

    for frame in 0..500 {
        world.tick();
        for walker in &crowd {
            assert!(
                !Terrain::river_layout().is_water_at(walker.get_position()),
                "frame {frame} at {:?}",
                walker.get_position()
            );
        }
    }

    assert!(crowd.iter().all(|walker| walker.get_position().x > 10.0));
}
