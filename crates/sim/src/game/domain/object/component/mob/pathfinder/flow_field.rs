//! Port of `J/game/domain/object/component/mob/pathfinder/FlowField.java`.

use super::navigation_grid::NavigationGrid;

pub const NO_CELL: i32 = -1;
const STRAIGHT_COST: f32 = 1.0;
const DIAGONAL_COST: f32 = std::f64::consts::SQRT_2 as f32;

#[derive(Clone, Copy)]
struct Frontier {
    cell: i32,
    cost: f32,
}

/// `java.util.PriorityQueue` ordered by cost. The heap is reimplemented as Java does it (same
/// sift order), because equal-cost cells pop in an order that decides which neighbor becomes
/// `next_cell`.
struct Frontiers {
    queue: Vec<Frontier>,
}

impl Frontiers {
    fn compare(a: &Frontier, b: &Frontier) -> i32 {
        // Float.compare
        match a.cost.partial_cmp(&b.cost) {
            Some(std::cmp::Ordering::Less) => -1,
            Some(std::cmp::Ordering::Greater) => 1,
            _ => 0,
        }
    }

    fn add(&mut self, element: Frontier) {
        let mut k = self.queue.len();
        self.queue.push(element);
        while k > 0 {
            let parent = (k - 1) >> 1;
            let e = self.queue[parent];
            if Self::compare(&element, &e) >= 0 {
                break;
            }
            self.queue[k] = e;
            k = parent;
        }
        self.queue[k] = element;
    }

    fn poll(&mut self) -> Option<Frontier> {
        if self.queue.is_empty() {
            return None;
        }
        let result = self.queue[0];
        let x = self.queue.pop()?;
        let n = self.queue.len();
        if n > 0 {
            let half = n >> 1;
            let mut k = 0;
            while k < half {
                let mut child = 2 * k + 1;
                let mut c = self.queue[child];
                let right = child + 1;
                if right < n && Self::compare(&c, &self.queue[right]) > 0 {
                    child = right;
                    c = self.queue[child];
                }
                if Self::compare(&x, &c) <= 0 {
                    break;
                }
                self.queue[k] = c;
                k = child;
            }
            self.queue[k] = x;
        }
        Some(result)
    }
}

/// For one goal cell, the cost of reaching it from every cell and the neighbor to step to next.
///
/// It is computed once by spreading outward from the goal (Dijkstra), so any number of walkers
/// heading for the same goal read their direction from the same field instead of each running a
/// search of their own.
#[derive(Debug)]
pub struct FlowField {
    cost_to_goal: Vec<f32>,
    next_cell: Vec<i32>,
}

impl FlowField {
    /// The goal cell is a seed even when it is blocked: a target standing next to an obstacle
    /// sits inside the obstacle's clearance, and the walkers still have to be able to approach
    /// it.
    pub fn toward(grid: &NavigationGrid, goal_cell: i32) -> FlowField {
        let count = grid.cell_count() as usize;
        let mut cost_to_goal = vec![f32::INFINITY; count];
        let mut next_cell = vec![NO_CELL; count];

        let mut frontier = Frontiers { queue: Vec::new() };
        cost_to_goal[goal_cell as usize] = 0.0;
        frontier.add(Frontier {
            cell: goal_cell,
            cost: 0.0,
        });

        while let Some(current) = frontier.poll() {
            if current.cost > cost_to_goal[current.cell as usize] {
                continue;
            }
            Self::spread(
                grid,
                current,
                &mut cost_to_goal,
                &mut next_cell,
                &mut frontier,
            );
        }
        FlowField {
            cost_to_goal,
            next_cell,
        }
    }

    fn spread(
        grid: &NavigationGrid,
        current: Frontier,
        cost_to_goal: &mut [f32],
        next_cell: &mut [i32],
        frontier: &mut Frontiers,
    ) {
        let column = grid.column(current.cell);
        let row = grid.row(current.cell);
        for column_step in -1..=1 {
            for row_step in -1..=1 {
                if column_step == 0 && row_step == 0 {
                    continue;
                }
                if !Self::can_step(grid, column, row, column_step, row_step) {
                    continue;
                }
                let neighbor = ((row + row_step) * grid.columns() + column + column_step) as usize;
                let step_cost = if column_step != 0 && row_step != 0 {
                    DIAGONAL_COST
                } else {
                    STRAIGHT_COST
                };
                let cost = current.cost + step_cost;
                if cost < cost_to_goal[neighbor] {
                    cost_to_goal[neighbor] = cost;
                    next_cell[neighbor] = current.cell;
                    frontier.add(Frontier {
                        cell: neighbor as i32,
                        cost,
                    });
                }
            }
        }
    }

    /// A diagonal step may not cut the corner of a blocked cell.
    fn can_step(
        grid: &NavigationGrid,
        column: i32,
        row: i32,
        column_step: i32,
        row_step: i32,
    ) -> bool {
        if !grid.is_walkable(column + column_step, row + row_step) {
            return false;
        }
        if column_step == 0 || row_step == 0 {
            return true;
        }
        grid.is_walkable(column + column_step, row) && grid.is_walkable(column, row + row_step)
    }

    pub fn reaches(&self, cell: i32) -> bool {
        self.cost_to_goal[cell as usize] < f32::INFINITY
    }

    pub fn cost_from(&self, cell: i32) -> f32 {
        self.cost_to_goal[cell as usize]
    }

    /// The neighbor one step closer to the goal, or [`NO_CELL`] at the goal and at cells that
    /// cannot reach it.
    pub fn next_cell(&self, cell: i32) -> i32 {
        self.next_cell[cell as usize]
    }
}
