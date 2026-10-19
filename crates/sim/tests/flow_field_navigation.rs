//! Port of `FlowFieldNavigationTest.java` and `FlowFieldNavigationRiverTest.java`.
//!
//! Java mocks the obstacle objects; here they are real detached objects with a
//! `StaticObstacle` and a circle collider.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ac_sim::game::config::game_config::{HEIGHT, WIDTH};
use ac_sim::game::domain::map::terrain::Terrain;
use ac_sim::game::domain::object::component::mob::pathfinder::flow_field::{FlowField, NO_CELL};
use ac_sim::game::domain::object::component::mob::pathfinder::flow_field_navigation::{
    FlowFieldNavigation, OBSTACLE_CLEARANCE,
};
use ac_sim::game::domain::object::component::mob::pathfinder::navigation_grid::{
    NavigationGrid, Obstacle,
};
use ac_sim::game::domain::object::component::mob::pathfinder::path_finder::PathFinder;
use ac_sim::game::domain::object::component::mob::pathfinder::simple_path_finder::SimplePathFinder;
use ac_sim::game::domain::object::component::physic::circle_collider::CircleCollider;
use ac_sim::game::domain::object::component::physic::static_obstacle::StaticObstacle;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
use ac_sim::game::dto::{Master, Status};
use ac_sim::game::service::game_context::GameContext;

const START: Vector3 = Vector3::new(2.0, 0.0, 5.0);
const END: Vector3 = Vector3::new(16.0, 0.0, 5.0);

struct World {
    context: Rc<GameContext>,
    game_objects: Rc<RefCell<Vec<GameObjectRef>>>,
    frame: Rc<Cell<i32>>,
    navigation: FlowFieldNavigation,
}

impl World {
    fn new() -> Self {
        let game_objects = Rc::new(RefCell::new(Vec::new()));
        let frame = Rc::new(Cell::new(0));
        let navigation = FlowFieldNavigation::new(
            Box::new({
                let frame = frame.clone();
                move || frame.get()
            }),
            Box::new({
                let game_objects = game_objects.clone();
                move || game_objects.borrow().clone()
            }),
        );
        Self {
            context: GameContext::for_test(),
            game_objects,
            frame,
            navigation,
        }
    }

    fn obstacle_at(&self, x: f32, z: f32, radius: f32) -> GameObjectRef {
        let obstacle = GameObject::new_detached(
            Master::None,
            PrefabType::Wall,
            Vector3::new(x, 0.0, z),
            &self.context,
        );
        obstacle.add_component(StaticObstacle::new(&obstacle));
        obstacle.add_collider(CircleCollider::new(&obstacle, radius, false));
        obstacle.flush_components();
        obstacle.set_status(Status::Idle);
        obstacle
    }

    fn add(&self, game_object: &GameObjectRef) {
        self.game_objects.borrow_mut().push(game_object.clone());
    }

    fn next_frame(&self) {
        self.frame.set(self.frame.get() + 1);
    }

    fn find_path(&self, start: Vector3, end: Vector3) -> Vec<Vector3> {
        self.navigation.find_path(start, end)
    }
}

fn every_segment_avoids(path: &[Vector3], obstacle: Obstacle) -> bool {
    let grid = NavigationGrid::new(WIDTH, HEIGHT, &[obstacle], OBSTACLE_CLEARANCE);
    path.windows(2)
        .all(|pair| grid.is_segment_clear(pair[0], pair[1]))
}

#[test]
fn an_open_arena_gives_the_straight_segment_from_start_to_end() {
    let world = World::new();
    assert_eq!(world.find_path(START, END), vec![START, END]);
}

#[test]
fn an_obstacle_on_the_straight_line_is_walked_around() {
    let world = World::new();
    world.add(&world.obstacle_at(9.0, 5.0, 1.0));

    let path = world.find_path(START, END);

    assert!(path.len() > 2);
    assert_eq!(path[0], START);
    assert_eq!(*path.last().unwrap(), END);
    assert!(every_segment_avoids(
        &path,
        Obstacle::new(Vector3::new(9.0, 0.0, 5.0), 1.0)
    ));
}

#[test]
fn the_returned_path_can_be_consumed_from_the_front() {
    let world = World::new();
    world.add(&world.obstacle_at(9.0, 5.0, 1.0));

    let mut path = world.find_path(START, END);

    // The mob states drop waypoints with List.remove(0) as they are reached.
    path.remove(0);
    assert!(!path.is_empty());
}

#[test]
fn a_wall_across_the_whole_arena_falls_back_to_the_straight_line() {
    let world = World::new();
    for row in 0..HEIGHT {
        world.add(&world.obstacle_at(9.0, row as f32 + 0.5, 0.5));
    }

    let path = world.find_path(START, END);

    assert_eq!(path, SimplePathFinder.find_path(START, END));
}

#[test]
fn a_walker_inside_an_obstacles_clearance_still_finds_its_way_out() {
    let world = World::new();
    world.add(&world.obstacle_at(9.0, 5.0, 1.0));
    let beside_the_obstacle = Vector3::new(8.3, 0.0, 5.0);

    let path = world.find_path(beside_the_obstacle, END);

    assert_eq!(path[0], beside_the_obstacle);
    assert_eq!(*path.last().unwrap(), END);
    assert!(path.len() > 2);
}

#[test]
fn a_goal_inside_an_obstacles_clearance_can_still_be_approached() {
    let world = World::new();
    world.add(&world.obstacle_at(9.0, 5.0, 1.0));
    let next_to_the_obstacle = Vector3::new(9.7, 0.0, 5.0);

    let path = world.find_path(START, next_to_the_obstacle);

    assert_eq!(*path.last().unwrap(), next_to_the_obstacle);
    assert!(path.len() > 2);
}

#[test]
fn an_obstacle_that_disappears_stops_bending_the_path_on_the_next_frame() {
    let world = World::new();
    let rock = world.obstacle_at(9.0, 5.0, 1.0);
    world.add(&rock);
    assert!(world.find_path(START, END).len() > 2);

    world.game_objects.borrow_mut().clear();
    world.next_frame();

    assert_eq!(world.find_path(START, END), vec![START, END]);
}

#[test]
fn an_obstacle_that_appears_bends_the_path_on_the_next_frame() {
    let world = World::new();
    assert_eq!(world.find_path(START, END), vec![START, END]);

    world.add(&world.obstacle_at(9.0, 5.0, 1.0));
    world.next_frame();

    assert!(world.find_path(START, END).len() > 2);
}

#[test]
fn an_inactive_obstacle_is_ignored() {
    let world = World::new();
    let rock = world.obstacle_at(9.0, 5.0, 1.0);
    rock.set_status(Status::Destroyed);
    world.add(&rock);

    assert_eq!(world.find_path(START, END), vec![START, END]);
}

#[test]
fn the_grid_is_not_rebuilt_on_frames_where_no_obstacle_changed() {
    let world = World::new();
    world.add(&world.obstacle_at(9.0, 5.0, 1.0));

    world.find_path(START, END);
    for _ in 0..5 {
        world.next_frame();
        world.find_path(START, END);
    }

    assert_eq!(world.navigation.grid_builds(), 1);
}

#[test]
fn an_arena_without_obstacles_never_builds_a_grid() {
    let world = World::new();
    for _ in 0..5 {
        world.next_frame();
        world.find_path(START, END);
    }

    assert_eq!(world.navigation.grid_builds(), 0);
}

#[test]
fn an_obstacle_that_moves_is_noticed() {
    let world = World::new();
    let rock = world.obstacle_at(9.0, 5.0, 1.0);
    world.add(&rock);
    assert!(world.find_path(START, END).len() > 2);

    rock.set_position(Vector3::new(9.0, 0.0, 8.0));
    world.next_frame();

    assert_eq!(world.find_path(START, END), vec![START, END]);
    assert_eq!(world.navigation.grid_builds(), 2);
}

// ---- FlowFieldNavigationRiverTest ----

const LEFT_BANK: Vector3 = Vector3::new(2.0, 0.0, 5.0);
const RIGHT_BANK: Vector3 = Vector3::new(16.0, 0.0, 5.0);

struct RiverWorld {
    terrain: Rc<Cell<&'static Terrain>>,
    frame: Rc<Cell<i32>>,
    navigation: FlowFieldNavigation,
}

impl RiverWorld {
    fn new() -> Self {
        let terrain = Rc::new(Cell::new(Terrain::river_layout()));
        let frame = Rc::new(Cell::new(0));
        let navigation = FlowFieldNavigation::with_terrain_source(
            Box::new({
                let frame = frame.clone();
                move || frame.get()
            }),
            Box::new(Vec::new),
            Box::new({
                let terrain = terrain.clone();
                move || terrain.get()
            }),
        );
        Self {
            terrain,
            frame,
            navigation,
        }
    }

    fn river(&self) -> &'static Terrain {
        Terrain::river_layout()
    }
}

fn points_along(path: &[Vector3]) -> Vec<Vector3> {
    let mut points = Vec::new();
    for pair in path.windows(2) {
        for step in 0..=40 {
            points.push(pair[0].plus(pair[1].subtract(pair[0]).multiply(step as f32 / 40.0)));
        }
    }
    points
}

/// The z of every point where the path crosses x = 9.
fn crossings_of_x_equals_nine(path: &[Vector3]) -> Vec<f32> {
    let mut crossings = Vec::new();
    for pair in path.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if (from.x - 9.0) * (to.x - 9.0) < 0.0 || from.x == 9.0 {
            let t = if to.x == from.x {
                0.0
            } else {
                (9.0 - from.x) / (to.x - from.x)
            };
            crossings.push(from.z + (to.z - from.z) * t);
        }
    }
    crossings
}

#[test]
fn a_ground_path_across_the_river_crosses_x_equals_nine_on_the_middle_of_a_bridge() {
    let world = RiverWorld::new();
    let path = world.navigation.find_path(LEFT_BANK, RIGHT_BANK);

    assert_eq!(path[0], LEFT_BANK);
    assert_eq!(*path.last().unwrap(), RIGHT_BANK);
    let crossings = crossings_of_x_equals_nine(&path);
    assert!(!crossings.is_empty());
    // the clearance closes the outer bridge rows, so only rows 2 and 7 (z 2.5 and 7.5) are left
    assert!(
        crossings
            .iter()
            .all(|z| (z - 2.5).abs() <= 0.3 || (z - 7.5).abs() <= 0.3),
        "{crossings:?}"
    );
}

#[test]
fn the_path_keeps_a_clearance_from_every_water_cell() {
    let world = RiverWorld::new();
    let path = world.navigation.find_path(LEFT_BANK, RIGHT_BANK);

    for point in points_along(&path) {
        assert!(world.river().distance_to_water(point) >= 0.45, "{point:?}");
    }
}

#[test]
fn the_path_never_steps_into_a_water_cell() {
    let world = RiverWorld::new();
    let path = world.navigation.find_path(LEFT_BANK, RIGHT_BANK);

    for point in points_along(&path) {
        assert!(!world.river().is_water_at(point), "{point:?}");
    }
}

#[test]
fn water_and_every_cell_within_the_clearance_of_it_are_blocked_and_only_the_middle_bridge_rows_stay_open()
 {
    let river = Terrain::river_layout();
    let grid = NavigationGrid::with_terrain(WIDTH, HEIGHT, &[], OBSTACLE_CLEARANCE, river);

    for cell in river.water_cells() {
        assert!(!grid.is_walkable(cell.column, cell.row), "{cell:?}");
    }
    for cell in river.bridge_cells() {
        let middle_row = cell.row == 2 || cell.row == 7;
        assert_eq!(
            grid.is_walkable(cell.column, cell.row),
            middle_row,
            "{cell:?}"
        );
    }
    // the land column beside the water is blocked, the one beside a bridge is not
    assert!(!grid.is_walkable(7, 5));
    assert!(!grid.is_walkable(10, 4));
    assert!(grid.is_walkable(7, 2));
    assert!(grid.is_walkable(10, 7));
    assert!(grid.is_walkable(6, 5));
}

/// The rows of the columns 8 and 9 cells a walk from the left bank to the right bank steps on.
fn rows_crossed_when_blocking(obstacle_center: Vector3) -> Vec<i32> {
    let grid = NavigationGrid::with_terrain(
        WIDTH,
        HEIGHT,
        &[Obstacle::new(obstacle_center, 1.6)],
        OBSTACLE_CLEARANCE,
        Terrain::river_layout(),
    );
    let field = FlowField::toward(&grid, grid.cell_of(RIGHT_BANK));
    let mut cell = grid.cell_of(LEFT_BANK);
    assert!(field.reaches(cell));

    let mut rows = Vec::new();
    while field.next_cell(cell) != NO_CELL {
        if grid.column(cell) == 8 || grid.column(cell) == 9 {
            rows.push(grid.row(cell));
        }
        cell = field.next_cell(cell);
    }
    rows
}

#[test]
fn both_banks_are_connected_through_the_middle_row_of_each_bridge_on_its_own() {
    // block one bridge with an obstacle and see that the other one alone joins the banks
    let rows = rows_crossed_when_blocking(Vector3::new(9.0, 0.0, 7.5));
    assert!(
        !rows.is_empty() && rows.iter().all(|row| *row == 2),
        "{rows:?}"
    );
    let rows = rows_crossed_when_blocking(Vector3::new(9.0, 0.0, 2.5));
    assert!(
        !rows.is_empty() && rows.iter().all(|row| *row == 7),
        "{rows:?}"
    );
}

#[test]
fn every_open_cell_of_the_left_bank_reaches_the_right_bank_through_the_middle_bridge_rows() {
    let grid = NavigationGrid::with_terrain(
        WIDTH,
        HEIGHT,
        &[],
        OBSTACLE_CLEARANCE,
        Terrain::river_layout(),
    );
    let field = FlowField::toward(&grid, grid.cell_of(RIGHT_BANK));

    for row in 0..HEIGHT {
        for column in 0..8 {
            if grid.is_walkable(column, row) {
                assert!(field.reaches(row * WIDTH + column), "({column}, {row})");
            }
        }
    }
}

#[test]
fn a_terrain_set_after_the_navigation_was_built_is_picked_up() {
    let world = RiverWorld::new();
    world.terrain.set(Terrain::none());
    assert_eq!(
        world.navigation.find_path(LEFT_BANK, RIGHT_BANK),
        vec![LEFT_BANK, RIGHT_BANK]
    );

    world.terrain.set(Terrain::river_layout());
    world.frame.set(world.frame.get() + 1);

    assert!(world.navigation.find_path(LEFT_BANK, RIGHT_BANK).len() > 2);
}

#[test]
fn an_aerial_mobs_path_stays_straight_over_the_water() {
    // an aerial mob uses this path finder in BehaviorMob instead of the flow field
    let path = SimplePathFinder.find_path(LEFT_BANK, RIGHT_BANK);

    assert_eq!(path[0], LEFT_BANK);
    assert_eq!(*path.last().unwrap(), RIGHT_BANK);
    assert!(path.iter().all(|point| point.z == 5.0));
    assert!(path.windows(2).all(|pair| pair[0].x <= pair[1].x));
}

#[test]
fn a_walker_standing_in_the_water_still_finds_its_way_out() {
    let world = RiverWorld::new();
    let path = world
        .navigation
        .find_path(Vector3::new(8.5, 0.0, 5.5), RIGHT_BANK);

    assert_eq!(*path.last().unwrap(), RIGHT_BANK);
    assert!(path.len() >= 2);
}
