//! Port of `J/game/domain/object/component/mob/pathfinder/NavigationGrid.java`.

use crate::game::domain::map::terrain::Terrain;
use crate::game::domain::object::vector3::Vector3;

pub const CELL_SIZE: f32 = 1.0;
const SEGMENT_SAMPLE_STEP: f32 = 0.25;

/// `NavigationGrid.Obstacle`. Equality compares the float bits, as Java's record equality
/// compares with `Float.compare`.
#[derive(Debug, Clone, Copy)]
pub struct Obstacle {
    pub center: Vector3,
    pub radius: f32,
}

impl Obstacle {
    pub fn new(center: Vector3, radius: f32) -> Self {
        Self { center, radius }
    }
}

impl PartialEq for Obstacle {
    fn eq(&self, other: &Self) -> bool {
        self.center.x.to_bits() == other.center.x.to_bits()
            && self.center.y.to_bits() == other.center.y.to_bits()
            && self.center.z.to_bits() == other.center.z.to_bits()
            && self.radius.to_bits() == other.radius.to_bits()
    }
}

/// The arena cut into square cells of side [`CELL_SIZE`], each either walkable or blocked.
///
/// A grid never changes after construction: when an obstacle appears or disappears the caller
/// builds a new grid and compares it with [`has_same_blocking_as`](Self::has_same_blocking_as),
/// which is how cached flow fields learn they are stale.
#[derive(Debug)]
pub struct NavigationGrid {
    columns: i32,
    rows: i32,
    blocked: Vec<bool>,
}

impl NavigationGrid {
    /// `clearance` is the extra radius added to every obstacle so that a walker with a body of
    /// that radius, steering along cell centers, does not scrape the obstacle.
    pub fn new(columns: i32, rows: i32, obstacles: &[Obstacle], clearance: f32) -> Self {
        Self::with_terrain(columns, rows, obstacles, clearance, Terrain::none())
    }

    /// Water gets the same clearance as an obstacle: a cell is blocked when its center lies
    /// within `clearance` of a water cell's square (the square itself included), so ground
    /// walkers steer along cell centers that keep a body of that radius off the bank instead of
    /// against it. On the river map that blocks the land column next to the water, and of the
    /// three bridge rows between two water rows it leaves only the middle one open.
    pub fn with_terrain(
        columns: i32,
        rows: i32,
        obstacles: &[Obstacle],
        clearance: f32,
        terrain: &Terrain,
    ) -> Self {
        let mut grid = Self {
            columns,
            rows,
            blocked: vec![false; (columns * rows) as usize],
        };
        for obstacle in obstacles {
            grid.block(obstacle, clearance);
        }
        if terrain.is_empty() {
            return grid;
        }
        for cell in 0..grid.blocked.len() {
            if terrain.distance_to_water(grid.center_of(cell as i32)) <= clearance as f64 {
                grid.blocked[cell] = true;
            }
        }
        grid
    }

    fn block(&mut self, obstacle: &Obstacle, clearance: f32) {
        let reach = obstacle.radius + clearance;
        let reach_squared = reach * reach;
        for cell in 0..self.blocked.len() {
            // Plain arithmetic: a grid is rebuilt whenever the obstacle set changes, and building
            // a Vector3 per cell per obstacle dominated that cost.
            let offset_x = (self.column(cell as i32) as f32 + 0.5) * CELL_SIZE - obstacle.center.x;
            let offset_z = (self.row(cell as i32) as f32 + 0.5) * CELL_SIZE - obstacle.center.z;
            if offset_x * offset_x + offset_z * offset_z <= reach_squared {
                self.blocked[cell] = true;
            }
        }
    }

    pub fn cell_count(&self) -> i32 {
        self.blocked.len() as i32
    }

    pub fn columns(&self) -> i32 {
        self.columns
    }

    pub fn rows(&self) -> i32 {
        self.rows
    }

    pub fn is_blocked(&self, cell: i32) -> bool {
        self.blocked[cell as usize]
    }

    pub fn column(&self, cell: i32) -> i32 {
        cell % self.columns
    }

    pub fn row(&self, cell: i32) -> i32 {
        cell / self.columns
    }

    /// Whether the cell at the column and row exists and is walkable.
    pub fn is_walkable(&self, column: i32, row: i32) -> bool {
        column >= 0
            && column < self.columns
            && row >= 0
            && row < self.rows
            && !self.blocked[(row * self.columns + column) as usize]
    }

    /// The cell holding the position; positions outside the arena belong to the nearest edge
    /// cell.
    pub fn cell_of(&self, position: Vector3) -> i32 {
        let column = (((position.x / CELL_SIZE) as f64).floor() as i32).clamp(0, self.columns - 1);
        let row = (((position.z / CELL_SIZE) as f64).floor() as i32).clamp(0, self.rows - 1);
        row * self.columns + column
    }

    pub fn center_of(&self, cell: i32) -> Vector3 {
        Vector3::new(
            (self.column(cell) as f32 + 0.5) * CELL_SIZE,
            0.0,
            (self.row(cell) as f32 + 0.5) * CELL_SIZE,
        )
    }

    /// Whether walking straight from one position to the other never enters a blocked cell.
    pub fn is_segment_clear(&self, from: Vector3, to: Vector3) -> bool {
        let length = from.grounded().distance(to.grounded());
        let samples = ((length / SEGMENT_SAMPLE_STEP as f64).ceil() as i32).max(1);
        for i in 0..=samples {
            let t = i as f32 / samples as f32;
            let point = from.plus(to.subtract(from).multiply(t));
            if self.blocked[self.cell_of(point) as usize] {
                return false;
            }
        }
        true
    }

    pub fn has_same_blocking_as(&self, other: &NavigationGrid) -> bool {
        self.columns == other.columns && self.rows == other.rows && self.blocked == other.blocked
    }
}
