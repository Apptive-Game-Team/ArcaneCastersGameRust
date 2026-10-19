//! Port of `J/game/util/SimplePhysics.java`.

use std::cell::RefCell;
use std::rc::Rc;

use super::collision_checker;
use super::physics::Physics;
use crate::game::domain::object::component::physic::circle_colliding_helper::CircleCollidingHelper;
use crate::game::domain::object::component::physic::colliderable::Colliderable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;

/// Brute force queries over the live object list, which it shares with `GameSessionData`.
///
/// The queries hold a borrow of the list while they test colliders. That is safe because a
/// collider test only reads positions and components; nothing in a query can add or remove an
/// object.
pub struct SimplePhysics {
    game_objects: Rc<RefCell<Vec<GameObjectRef>>>,
}

impl SimplePhysics {
    pub fn new(game_objects: Rc<RefCell<Vec<GameObjectRef>>>) -> Self {
        Self { game_objects }
    }
}

impl Physics for SimplePhysics {
    fn overlap_sphere_all(&self, origin_position: Vector3, radius: f32) -> Vec<GameObjectRef> {
        let circle = CircleCollidingHelper::new(radius, origin_position);
        let game_objects = self.game_objects.borrow();
        let mut result = Vec::new();

        for other in game_objects.iter() {
            let colliders = other.colliders_ref();
            let Some(first) = colliders.first() else {
                continue;
            };

            if circle.is_colliding_wish(first.as_colliderable()) {
                result.push(other.clone());
            }
        }
        result
    }

    fn overlap_box_all(&self, center: Vector3, size: Vector3) -> Vec<GameObjectRef> {
        let half_x = size.x / 2.0;
        let half_y = size.y / 2.0;
        let half_z = size.z / 2.0;

        let min_x = center.x - half_x;
        let max_x = center.x + half_x;
        let min_y = center.y - half_y;
        let max_y = center.y + half_y;
        let min_z = center.z - half_z;
        let max_z = center.z + half_z;

        self.game_objects
            .borrow()
            .iter()
            .filter(|other| {
                let pos = other.get_position();
                pos.x >= min_x
                    && pos.x <= max_x
                    && pos.y >= min_y
                    && pos.y <= max_y
                    && pos.z >= min_z
                    && pos.z <= max_z
            })
            .cloned()
            .collect()
    }

    fn raycast(
        &self,
        object: &GameObject,
        direction: Vector3,
        distance: f32,
    ) -> Option<GameObjectRef> {
        let origin = object.get_position();
        let dir_norm = direction.grounded().normalize();

        let mut closest = None;
        let mut closest_dist = distance as f64 + 1.0;

        for other in self.game_objects.borrow().iter() {
            if std::ptr::eq(other.as_ref(), object) {
                continue;
            }

            let to_other = other.get_position().subtract(origin).grounded();
            let projection = to_other.dot(dir_norm) as f64;

            if projection < 0.0 || projection > distance as f64 {
                continue;
            }

            if collision_checker::is_colliding(object, other) && projection < closest_dist {
                closest = Some(other.clone());
                closest_dist = projection;
            }
        }

        closest
    }
}
