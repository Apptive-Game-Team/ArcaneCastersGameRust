//! Port of `J/game/domain/object/component/mob/pathfinder/SimplePathFinder.java`.

use super::path_finder::PathFinder;
use crate::game::domain::object::vector3::Vector3;

#[derive(Debug, Default, Clone, Copy)]
pub struct SimplePathFinder;

impl PathFinder for SimplePathFinder {
    fn find_path(&self, start_position: Vector3, end_position: Vector3) -> Vec<Vector3> {
        let mut path = Vec::new();
        let delta_x = end_position.x - start_position.x;
        let delta_z = end_position.z - start_position.z;
        let steps = (delta_x as i32).abs().max((delta_z as i32).abs());

        if steps == 0 {
            path.push(end_position.grounded());
            return path;
        }

        for i in 0..=steps {
            let x = start_position.x + (delta_x * i as f32) / steps as f32;
            let z = start_position.z + (delta_z * i as f32) / steps as f32;
            path.push(Vector3::new(x, 0.0, z));
        }

        path
    }
}
