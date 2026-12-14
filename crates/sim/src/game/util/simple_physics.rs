//! Port of `J/game/util/SimplePhysics.java`.

use std::cell::RefCell;
use std::rc::Rc;

use super::collision_checker;
use super::physics::Physics;
use super::raycast_hit::RaycastHit;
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

    fn raycast_all(
        &self,
        origin: Vector3,
        direction: Vector3,
        max_distance: f32,
    ) -> Vec<RaycastHit> {
        let dir_norm = direction.normalize();
        if dir_norm == Vector3::ZERO {
            return Vec::new();
        }

        let mut result = Vec::new();
        for other in self.game_objects.borrow().iter() {
            let colliders = other.colliders_ref();
            let Some(first) = colliders.first() else {
                continue;
            };

            let distance = if let Some(cylinder) = first.as_cylinder() {
                let Some(entry) = cylinder.ray_entry(origin, dir_norm) else {
                    continue;
                };
                entry
            } else if let Some(circle) = first.as_circle() {
                let offset = circle.get_position().subtract(origin);
                let radius = circle.get_radius();
                let along = offset.dot(dir_norm);
                let perpendicular_squared = offset.dot(offset) - along * along;
                let radius_squared = radius * radius;
                if perpendicular_squared > radius_squared {
                    continue;
                }

                // ray 가 구의 표면에 처음 닿는 거리. 음수면 ray 가 구 안이나 구 뒤에서 시작한다.
                along - ((radius_squared - perpendicular_squared) as f64).sqrt() as f32
            } else {
                continue;
            };
            if distance < 0.0 || distance > max_distance {
                continue;
            }

            result.push(RaycastHit {
                game_object: other.clone(),
                distance,
                point: origin.plus(dir_norm.multiply(distance)),
            });
        }

        // List.sort is stable, as is sort_by.
        result.sort_by(|a, b| (a.distance as f64).total_cmp(&(b.distance as f64)));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/game/util/SimplePhysicsTest.java
    const RIGHT: Vector3 = Vector3::new(1.0, 0.0, 0.0);

    fn circle(context: &GameContext, position: Vector3, radius: f32) -> GameObjectRef {
        let object =
            GameObject::new_detached(Master::RightPlayer, PrefabType::MiniRock, position, context);
        object.add_collider(CircleCollider::new(&object, radius, false));
        object
    }

    fn physics(objects: &[&GameObjectRef]) -> SimplePhysics {
        SimplePhysics::new(Rc::new(RefCell::new(
            objects.iter().map(|object| (*object).clone()).collect(),
        )))
    }

    fn hit_objects(hits: &[RaycastHit]) -> Vec<GameObjectRef> {
        hits.iter().map(|hit| hit.game_object.clone()).collect()
    }

    fn same(actual: &[GameObjectRef], expected: &[&GameObjectRef]) -> bool {
        actual.len() == expected.len() && actual.iter().zip(expected).all(|(a, b)| Rc::ptr_eq(a, b))
    }

    #[test]
    fn raycast_all_returns_hits_ordered_by_the_distance_to_the_body_surface() {
        let context = GameContext::for_test();
        let far = circle(&context, Vector3::new(8.0, 0.0, 0.0), 0.5);
        // 중심까지의 직선 거리는 off_center(약 5.02) 가 on_line(5.2) 보다 가깝다.
        // ray 가 몸에 닿는 거리는 on_line(4.7) 이 off_center(약 4.78) 보다 가깝다.
        let off_center = circle(&context, Vector3::new(5.0, 0.0, 0.45), 0.5);
        let on_line = circle(&context, Vector3::new(5.2, 0.0, 0.0), 0.5);
        let physics = physics(&[&far, &off_center, &on_line]);

        let hits = physics.raycast_all(Vector3::ZERO, RIGHT, 18.0);

        assert!(same(&hit_objects(&hits), &[&on_line, &off_center, &far]));
        assert!((hits[0].distance - 4.7).abs() < 1e-4);
        assert!((hits[0].point.get_x() - 4.7).abs() < 1e-4);
    }

    #[test]
    fn raycast_all_skips_objects_behind_beside_or_beyond_the_ray() {
        let context = GameContext::for_test();
        let behind = circle(&context, Vector3::new(-0.5, 0.0, 0.0), 0.5);
        let beside = circle(&context, Vector3::new(5.0, 0.0, 0.6), 0.5);
        let beyond = circle(&context, Vector3::new(18.6, 0.0, 0.0), 0.5);
        let edge_of_range = circle(&context, Vector3::new(18.4, 0.0, 0.0), 0.5);
        let physics = physics(&[&behind, &beside, &beyond, &edge_of_range]);

        let hits = physics.raycast_all(Vector3::ZERO, RIGHT, 18.0);

        assert!(same(&hit_objects(&hits), &[&edge_of_range]));
    }

    #[test]
    fn raycast_all_takes_height_into_account() {
        let context = GameContext::for_test();
        let flying = circle(&context, Vector3::new(4.0, 2.0, 0.0), 0.5);
        let grounded = circle(&context, Vector3::new(6.0, 0.0, 0.0), 0.5);
        let physics = physics(&[&flying, &grounded]);

        assert!(same(
            &hit_objects(&physics.raycast_all(Vector3::ZERO, RIGHT, 18.0)),
            &[&grounded]
        ));
        assert!(same(
            &hit_objects(&physics.raycast_all(Vector3::new(0.0, 2.0, 0.0), RIGHT, 18.0)),
            &[&flying]
        ));
    }

    #[test]
    fn raycast_all_skips_objects_without_a_collider() {
        let context = GameContext::for_test();
        let no_collider = GameObject::new_detached(
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(2.0, 0.0, 0.0),
            &context,
        );
        let physics = physics(&[&no_collider]);

        assert!(physics.raycast_all(Vector3::ZERO, RIGHT, 18.0).is_empty());
    }
}
