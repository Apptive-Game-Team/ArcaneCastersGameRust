//! Port of `J/game/domain/object/component/mob/pathfinder/FlowFieldNavigation.java`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use super::flow_field::{FlowField, NO_CELL};
use super::navigation_grid::{NavigationGrid, Obstacle};
use super::path_finder::PathFinder;
use super::simple_path_finder::SimplePathFinder;
use crate::game::config::game_config::{HEIGHT, WIDTH};
use crate::game::domain::map::terrain::Terrain;
use crate::game::domain::object::component::physic::static_obstacle::StaticObstacle;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::vector3::Vector3;
use crate::game::service::game_context::GameContext;

/// Roughly the body radius of a ground mob; keeps its path off the very edge of an obstacle.
pub const OBSTACLE_CLEARANCE: f32 = 0.5;

/// Finds ground paths around [`StaticObstacle`] objects, one per game session.
///
/// The live objects are scanned for obstacles at most once per frame and the grid is rebuilt only
/// when that list differs from the last one, and a field is computed per goal cell the first time
/// a walker asks for it. Mobs chase different targets but the arena has only `columns * rows`
/// cells, so the cache is bounded by that and cleared whenever the set of blocked cells changes.
///
/// The path it returns is the walk down the field, pulled taut: waypoints that a straight segment
/// can skip are dropped, so with nothing in the way the path is just the start and the end.
pub struct FlowFieldNavigation {
    frame_number: Box<dyn Fn() -> i32>,
    game_objects: Box<dyn Fn() -> Vec<GameObjectRef>>,
    terrain_source: Box<dyn Fn() -> &'static Terrain>,
    straight_line: SimplePathFinder,
    fields_by_goal_cell: RefCell<HashMap<i32, Rc<FlowField>>>,
    terrain: Cell<&'static Terrain>,
    grid: RefCell<Rc<NavigationGrid>>,
    obstacles: RefCell<Vec<Obstacle>>,
    last_refreshed_frame: Cell<i32>,
    grid_builds: Cell<i32>,
}

impl FlowFieldNavigation {
    /// `gameContext.getNavigation()`: the session's navigation, created on first use and kept as
    /// a context service, one per session as Java keeps it as a context field.
    pub fn of(game_context: &GameContext) -> Rc<FlowFieldNavigation> {
        if let Some(navigation) = game_context.service::<FlowFieldNavigation>() {
            return navigation;
        }
        let frame_context = game_context.downgrade();
        let objects_context = game_context.downgrade();
        let terrain_context = game_context.downgrade();
        let navigation = Rc::new(FlowFieldNavigation::with_terrain_source(
            Box::new(move || frame_context.upgrade().map_or(0, |c| c.get_frame_num())),
            Box::new(move || {
                objects_context
                    .upgrade()
                    .map_or_else(Vec::new, |c| c.get_game_objects())
            }),
            Box::new(move || {
                terrain_context
                    .upgrade()
                    .map_or_else(Terrain::none, |c| c.get_terrain())
            }),
        ));
        game_context.insert_service(navigation.clone());
        navigation
    }

    /// The variant without terrain: the terrain stays [`Terrain::none`].
    pub fn new(
        frame_number: Box<dyn Fn() -> i32>,
        game_objects: Box<dyn Fn() -> Vec<GameObjectRef>>,
    ) -> Self {
        Self::with_terrain_source(frame_number, game_objects, Box::new(Terrain::none))
    }

    /// The terrain is read every frame, so it may be set after construction; its water cells are
    /// blocked, with the obstacle clearance, like obstacles.
    pub fn with_terrain_source(
        frame_number: Box<dyn Fn() -> i32>,
        game_objects: Box<dyn Fn() -> Vec<GameObjectRef>>,
        terrain_source: Box<dyn Fn() -> &'static Terrain>,
    ) -> Self {
        Self {
            frame_number,
            game_objects,
            terrain_source,
            straight_line: SimplePathFinder,
            fields_by_goal_cell: RefCell::new(HashMap::new()),
            terrain: Cell::new(Terrain::none()),
            grid: RefCell::new(Rc::new(NavigationGrid::new(
                WIDTH,
                HEIGHT,
                &[],
                OBSTACLE_CLEARANCE,
            ))),
            obstacles: RefCell::new(Vec::new()),
            last_refreshed_frame: Cell::new(-1),
            grid_builds: Cell::new(0),
        }
    }

    /// A walker already standing in a blocked cell (inside an obstacle's clearance) has no cost
    /// of its own, so it enters the field through its cheapest neighbor.
    fn entry_cell(grid: &NavigationGrid, field: &FlowField, start_cell: i32) -> i32 {
        if !grid.is_blocked(start_cell) {
            return if field.reaches(start_cell) {
                start_cell
            } else {
                NO_CELL
            };
        }

        let mut best = NO_CELL;
        for column_step in -1..=1 {
            for row_step in -1..=1 {
                let column = grid.column(start_cell) + column_step;
                let row = grid.row(start_cell) + row_step;
                if !grid.is_walkable(column, row) {
                    continue;
                }
                let neighbor = row * grid.columns() + column;
                if field.reaches(neighbor)
                    && (best == NO_CELL || field.cost_from(neighbor) < field.cost_from(best))
                {
                    best = neighbor;
                }
            }
        }
        best
    }

    fn walk_down_field(
        grid: &NavigationGrid,
        field: &FlowField,
        start_position: Vector3,
        entry_cell: i32,
        end_position: Vector3,
    ) -> Vec<Vector3> {
        let mut waypoints = vec![start_position];
        let mut cell = entry_cell;
        while field.next_cell(cell) != NO_CELL {
            waypoints.push(grid.center_of(cell));
            cell = field.next_cell(cell);
        }
        // The walk stops on the goal cell, whose center is replaced by the exact end position.
        waypoints.push(end_position.grounded());
        waypoints
    }

    fn pull_taut(grid: &NavigationGrid, waypoints: &[Vector3]) -> Vec<Vector3> {
        let mut path = Vec::new();
        let mut anchor = 0;
        path.push(waypoints[anchor]);
        while anchor < waypoints.len() - 1 {
            let mut furthest_visible = anchor + 1;
            let mut candidate = waypoints.len() - 1;
            while candidate > anchor + 1 {
                if grid.is_segment_clear(waypoints[anchor], waypoints[candidate]) {
                    furthest_visible = candidate;
                    break;
                }
                candidate -= 1;
            }
            path.push(waypoints[furthest_visible]);
            anchor = furthest_visible;
        }
        path
    }

    fn refresh_obstacles(&self) {
        let frame = (self.frame_number)();
        if frame == self.last_refreshed_frame.get() {
            return;
        }
        self.last_refreshed_frame.set(frame);

        let latest_terrain = (self.terrain_source)();
        let latest_obstacles = self.collect_obstacles();
        // The scan above is all a frame costs while nothing changed; the grid is the expensive
        // part.
        if std::ptr::eq(latest_terrain, self.terrain.get())
            && latest_obstacles == *self.obstacles.borrow()
        {
            return;
        }
        self.terrain.set(latest_terrain);

        let latest = NavigationGrid::with_terrain(
            WIDTH,
            HEIGHT,
            &latest_obstacles,
            OBSTACLE_CLEARANCE,
            latest_terrain,
        );
        *self.obstacles.borrow_mut() = latest_obstacles;
        self.grid_builds.set(self.grid_builds.get() + 1);
        if !latest.has_same_blocking_as(&self.grid.borrow()) {
            *self.grid.borrow_mut() = Rc::new(latest);
            self.fields_by_goal_cell.borrow_mut().clear();
        }
    }

    fn collect_obstacles(&self) -> Vec<Obstacle> {
        let mut found = Vec::new();
        for game_object in (self.game_objects)() {
            if !game_object.is_active() || !game_object.has_component::<StaticObstacle>() {
                continue;
            }
            if let Some(collider) = game_object.get_first_circle_collider_trigger(false) {
                if let Some(circle) = collider.as_circle() {
                    found.push(Obstacle::new(
                        game_object.get_position(),
                        circle.get_radius(),
                    ));
                }
            }
        }
        found
    }

    /// 도주 시간 안에 도달할 수 있는 칸 중 위협과 가장 먼 칸까지의 경로를 찾는다.
    pub fn escape_path(
        &self,
        start: Vector3,
        threat: Vector3,
        travel: f32,
        radius: f32,
    ) -> Vec<Vector3> {
        self.refresh_obstacles();
        let grid = self.grid.borrow().clone();
        let origin = grid.cell_of(start);
        if radius * 2.0 > HEIGHT.min(WIDTH) as f32 {
            return Vec::new();
        }
        // 출발 칸을 목표로 한 필드를 거꾸로 따라가면 후보마다 길을 다시 찾을 필요가 없다.
        let field = self.field_for(&grid, origin);
        let mut best = None;
        let mut distance = start.distance(threat);
        for cell in 0..grid.cell_count() {
            if cell == origin || grid.is_blocked(cell) || field.cost_from(cell) > travel.max(1.0) {
                continue;
            }
            // 벽 옆에서 적을 뚫고 맞은편으로 달리지 않도록 위협 쪽으로 향하는 칸을 제외한다.
            let center = grid.center_of(cell);
            if center
                .subtract(grid.center_of(origin))
                .dot(threat.subtract(start))
                > 0.0
            {
                continue;
            }
            let point = Vector3::new(
                center.x.clamp(radius, WIDTH as f32 - radius),
                0.0,
                center.z.clamp(radius, HEIGHT as f32 - radius),
            );
            if grid.cell_of(point) != cell {
                continue;
            }
            let separation = point.distance(threat);
            if separation > distance {
                distance = separation;
                best = Some((cell, point));
            }
        }
        let Some((goal, point)) = best else {
            return Vec::new();
        };
        let mut route = Self::walk_down_field(&grid, &field, point, goal, start);
        route.reverse();
        Self::pull_taut(&grid, &route)
    }

    fn field_for(&self, grid: &NavigationGrid, goal_cell: i32) -> Rc<FlowField> {
        self.fields_by_goal_cell
            .borrow_mut()
            .entry(goal_cell)
            .or_insert_with(|| Rc::new(FlowField::toward(grid, goal_cell)))
            .clone()
    }

    /// How many times the grid was built from the live objects; the tests use it to see a
    /// skipped rebuild.
    pub fn grid_builds(&self) -> i32 {
        self.grid_builds.get()
    }
}

impl PathFinder for FlowFieldNavigation {
    fn find_path(&self, start_position: Vector3, end_position: Vector3) -> Vec<Vector3> {
        self.refresh_obstacles();

        let grid = self.grid.borrow().clone();
        let goal_cell = grid.cell_of(end_position);
        let field = self.field_for(&grid, goal_cell);
        let entry_cell = Self::entry_cell(&grid, &field, grid.cell_of(start_position));
        if entry_cell == NO_CELL {
            // Walled off from the goal: nothing better than pushing toward it, as before.
            return self.straight_line.find_path(start_position, end_position);
        }

        Self::pull_taut(
            &grid,
            &Self::walk_down_field(&grid, &field, start_position, entry_cell, end_position),
        )
    }
}
