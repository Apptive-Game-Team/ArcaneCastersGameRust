//! Port of `J/game/domain/map/Terrain.java`.

use std::sync::LazyLock;

use crate::game::config::game_config::{HEIGHT, WIDTH};
use crate::game::domain::object::vector3::Vector3;

/// A cell of the arena: column is floor(x), row is floor(z).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Cell {
    pub column: i32,
    pub row: i32,
}

impl Cell {
    pub const fn new(column: i32, row: i32) -> Self {
        Self { column, row }
    }

    pub fn column(&self) -> i32 {
        self.column
    }

    pub fn row(&self) -> i32 {
        self.row
    }

    pub fn center(&self) -> Vector3 {
        Vector3::new(self.column as f32 + 0.5, 0.0, self.row as f32 + 0.5)
    }
}

/// A segment from `start` to `end`, relative to the center of the cell it belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Side {
    pub start: Vector3,
    pub end: Vector3,
}

/// Which cells of the arena are water. A cell is a square of side 1: column is floor(x), row is
/// floor(z). Pathfinding, the summon placement check and the water colliders all ask this one
/// object, so the three can never disagree about where the water is.
///
/// Water blocks ground bodies only. [`exposed_sides`](Self::exposed_sides) gives the cell sides
/// that become colliders. Bridge cells are ordinary land that exist to be drawn: they are kept
/// here so the loop can spawn them and the tests can pin the layout.
#[derive(Debug)]
pub struct Terrain {
    water_cells: Vec<Cell>,
    bridge_cells: Vec<Cell>,
    water: Vec<bool>,
}

/// The open arena: no water, nothing to draw.
pub static NONE: LazyLock<Terrain> = LazyLock::new(|| Terrain::build(Vec::new(), Vec::new()));

/// The river layout. It fills columns 8 and 9 (x from 8 to 10). Bridges cross it on rows 1 to 3
/// and rows 6 to 8, each 3 wide, and the other rows (0, 4, 5, 9) are water: 8 water cells and
/// 12 bridge cells, mirrored about x = 9.
pub static RIVER: LazyLock<Terrain> = LazyLock::new(Terrain::river);

impl Terrain {
    /// `Terrain.NONE`
    pub fn none() -> &'static Terrain {
        &NONE
    }

    /// `Terrain.RIVER`
    pub fn river_layout() -> &'static Terrain {
        &RIVER
    }

    fn build(water_cells: Vec<Cell>, bridge_cells: Vec<Cell>) -> Self {
        let mut water = vec![false; (WIDTH * HEIGHT) as usize];
        for cell in &water_cells {
            water[(cell.row * WIDTH + cell.column) as usize] = true;
        }
        Self {
            water_cells,
            bridge_cells,
            water,
        }
    }

    fn river() -> Self {
        let river_columns = [8, 9];
        let bridge_rows = [1, 2, 3, 6, 7, 8];
        let mut water_cells = Vec::new();
        let mut bridge_cells = Vec::new();
        for column in river_columns {
            for row in 0..HEIGHT {
                if bridge_rows.contains(&row) {
                    bridge_cells.push(Cell::new(column, row));
                } else {
                    water_cells.push(Cell::new(column, row));
                }
            }
        }
        Self::build(water_cells, bridge_cells)
    }

    pub fn water_cells(&self) -> &[Cell] {
        &self.water_cells
    }

    pub fn bridge_cells(&self) -> &[Cell] {
        &self.bridge_cells
    }

    pub fn is_empty(&self) -> bool {
        self.water_cells.is_empty()
    }

    /// Whether the cell exists in the arena and is water.
    pub fn is_water(&self, column: i32, row: i32) -> bool {
        (0..WIDTH).contains(&column)
            && (0..HEIGHT).contains(&row)
            && self.water[(row * WIDTH + column) as usize]
    }

    /// Whether the position, by its x and z, lies in a water cell.
    pub fn is_water_at(&self, position: Vector3) -> bool {
        self.is_water(
            (position.x as f64).floor() as i32,
            (position.z as f64).floor() as i32,
        )
    }

    /// The distance from the position (x and z) to the nearest point of any water cell's square,
    /// or infinity when there is no water. A position inside a water cell is at distance 0.
    pub fn distance_to_water(&self, position: Vector3) -> f64 {
        let mut nearest = f64::INFINITY;
        let (x, z) = (position.x, position.z);
        for cell in &self.water_cells {
            // Java mixes int and float here: the subtractions are float, the max widens to double
            let offset_x =
                ((cell.column as f32 - x).max(x - (cell.column + 1) as f32) as f64).max(0.0);
            let offset_z = ((cell.row as f32 - z).max(z - (cell.row + 1) as f32) as f64).max(0.0);
            nearest = nearest.min(offset_x.hypot(offset_z));
        }
        nearest
    }

    /// The sides of a water cell that face something that is not water: land beyond the river
    /// or a bridge cell. A side shared with another water cell is left out, and so is a side on
    /// the arena boundary, which the map wall already covers. The sides are given relative to the
    /// cell center (the position of the object that carries them), counter-clockwise from the
    /// east side, and the four sides of one cell meet at its corners, so two neighbouring cells
    /// leave no gap between their sides. A cell that is not water has no sides.
    pub fn exposed_sides(&self, cell: Cell) -> Vec<Side> {
        let mut sides = Vec::new();
        if !self.is_water(cell.column, cell.row) {
            return sides;
        }
        let half = 0.5;
        // east, north (+z), west, south (-z)
        let neighbours = [(1, 0), (0, 1), (-1, 0), (0, -1)];
        let ends = [
            (
                Vector3::new(half, 0.0, -half),
                Vector3::new(half, 0.0, half),
            ),
            (
                Vector3::new(half, 0.0, half),
                Vector3::new(-half, 0.0, half),
            ),
            (
                Vector3::new(-half, 0.0, half),
                Vector3::new(-half, 0.0, -half),
            ),
            (
                Vector3::new(-half, 0.0, -half),
                Vector3::new(half, 0.0, -half),
            ),
        ];
        for (index, (d_column, d_row)) in neighbours.into_iter().enumerate() {
            let column = cell.column + d_column;
            let row = cell.row + d_row;
            let inside_arena = (0..WIDTH).contains(&column) && (0..HEIGHT).contains(&row);
            if inside_arena && !self.is_water(column, row) {
                sides.push(Side {
                    start: ends[index].0,
                    end: ends[index].1,
                });
            }
        }
        sides
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn river() -> &'static Terrain {
        Terrain::river_layout()
    }

    #[test]
    fn the_river_has_eight_water_cells_and_twelve_bridge_cells() {
        assert_eq!(river().water_cells().len(), 8);
        assert_eq!(river().bridge_cells().len(), 12);
    }

    #[test]
    fn water_is_columns_eight_and_nine_on_rows_zero_four_five_and_nine() {
        let mut expected = HashSet::new();
        for column in [8, 9] {
            for row in [0, 4, 5, 9] {
                expected.insert(Cell::new(column, row));
            }
        }
        let actual: HashSet<Cell> = river().water_cells().iter().copied().collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn bridges_are_columns_eight_and_nine_on_rows_one_to_three_and_six_to_eight() {
        let mut expected = HashSet::new();
        for column in [8, 9] {
            for row in [1, 2, 3, 6, 7, 8] {
                expected.insert(Cell::new(column, row));
            }
        }
        let actual: HashSet<Cell> = river().bridge_cells().iter().copied().collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn water_and_bridge_cells_do_not_share_a_cell() {
        let water: HashSet<Cell> = river().water_cells().iter().copied().collect();
        assert!(
            river()
                .bridge_cells()
                .iter()
                .all(|cell| !water.contains(cell))
        );
    }

    #[test]
    fn every_cell_is_inside_the_arena_and_the_layout_is_mirrored() {
        for cell in river().water_cells().iter().chain(river().bridge_cells()) {
            assert!((0..WIDTH).contains(&cell.column));
            assert!((0..HEIGHT).contains(&cell.row));
        }
        for cell in river().water_cells() {
            assert!(
                river()
                    .water_cells()
                    .contains(&Cell::new(WIDTH - 1 - cell.column, cell.row))
            );
        }
        for cell in river().bridge_cells() {
            assert!(
                river()
                    .bridge_cells()
                    .contains(&Cell::new(WIDTH - 1 - cell.column, cell.row))
            );
        }
    }

    #[test]
    fn the_open_arena_has_no_water() {
        assert!(Terrain::none().is_empty());
        assert!(!Terrain::none().is_water(8, 0));
        assert!(
            Terrain::none()
                .distance_to_water(Vector3::new(9.0, 0.0, 0.5))
                .is_infinite()
        );
    }

    #[test]
    fn a_cell_center_tells_water_from_bridge() {
        assert!(river().is_water_at(Vector3::new(8.5, 0.0, 0.5)));
        assert!(river().is_water_at(Vector3::new(9.5, 3.0, 4.5)));
        assert!(!river().is_water_at(Vector3::new(8.5, 0.0, 2.5)));
        assert!(!river().is_water_at(Vector3::new(7.99, 0.0, 5.0)));
        assert!(!river().is_water_at(Vector3::new(10.01, 0.0, 5.0)));
    }

    #[test]
    fn distance_to_water_is_zero_inside_a_cell_and_measured_to_the_nearest_point_of_the_square() {
        assert_eq!(river().distance_to_water(Vector3::new(9.0, 0.0, 5.0)), 0.0);
        assert!((river().distance_to_water(Vector3::new(7.0, 0.0, 5.0)) - 1.0).abs() < 1e-6);
        // the middle of a bridge (8.5, 2.5) is 1.5 from the lower edge z = 4 of the row 4 water
        assert!((river().distance_to_water(Vector3::new(8.5, 0.0, 2.5)) - 1.5).abs() < 1e-6);
        // from the corner (8, 4) of water cell (8, 4) diagonally to (7, 3)
        assert!(
            (river().distance_to_water(Vector3::new(7.0, 0.0, 3.0)) - 2f64.sqrt()).abs() < 1e-6
        );
    }

    #[test]
    fn a_water_cell_has_sides_only_toward_land_and_bridges() {
        // the left cell of row 0: east is water, south the arena edge, west land, north a bridge
        let sides = river().exposed_sides(Cell::new(8, 0));
        assert_eq!(sides.len(), 2);
        assert!(sides.contains(&Side {
            start: Vector3::new(-0.5, 0.0, 0.5),
            end: Vector3::new(-0.5, 0.0, -0.5)
        }));
        assert!(sides.contains(&Side {
            start: Vector3::new(0.5, 0.0, 0.5),
            end: Vector3::new(-0.5, 0.0, 0.5)
        }));
        // rows 4 and 5 touch water on water, so no side between them
        assert_eq!(river().exposed_sides(Cell::new(8, 4)).len(), 2);
        assert_eq!(river().exposed_sides(Cell::new(9, 5)).len(), 2);
        assert!(river().exposed_sides(Cell::new(8, 2)).is_empty());
        assert!(river().exposed_sides(Cell::new(3, 3)).is_empty());
        assert!(Terrain::none().exposed_sides(Cell::new(8, 0)).is_empty());
    }

    #[test]
    fn the_sides_are_sixteen_segments_and_every_end_is_shared_or_on_the_arena_boundary() {
        let mut ends: Vec<(f32, f32)> = Vec::new();
        let mut sides = 0;
        for cell in river().water_cells() {
            for side in river().exposed_sides(*cell) {
                sides += 1;
                let center = cell.center();
                ends.push((center.x + side.start.x, center.z + side.start.z));
                ends.push((center.x + side.end.x, center.z + side.end.z));
            }
        }

        assert_eq!(sides, 16);
        for end in &ends {
            let on_boundary =
                end.0 == 0.0 || end.0 == WIDTH as f32 || end.1 == 0.0 || end.1 == HEIGHT as f32;
            let sharing = ends.iter().filter(|other| *other == end).count();
            // a free end would be a gap a ground body could walk through
            assert!(on_boundary || sharing == 2, "end {end:?}");
        }
    }
}
