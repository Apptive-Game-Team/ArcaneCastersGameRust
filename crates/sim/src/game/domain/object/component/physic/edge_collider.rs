//! Port of `J/game/domain/object/component/physic/EdgeCollider.java`.

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use super::circle_collider::CircleCollider;
use super::collider::{Collider, ColliderBase};
use super::colliderable::Colliderable;
use super::cylinder_collider::CylinderCollider;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::util::java_math;

#[derive(Debug, Clone, Copy)]
struct CachedPoints {
    position: Vector3,
    point1: Vector3,
    point2: Vector3,
}

#[derive(Debug)]
pub struct EdgeCollider {
    base: ColliderBase,
    // related position
    related_point1: Vector3,
    related_point2: Vector3,

    // Absolute endpoints, rebuilt only when the owner moves. Java compares the owner's position
    // instance by identity; the port compares the value bit for bit, which rebuilds in exactly
    // the same cases since Java replaces the position instance on every move. Map walls never
    // move, so this rebuilds once.
    cached: Cell<Option<CachedPoints>>,
}

impl EdgeCollider {
    pub fn new(
        game_object: &GameObject,
        point1: Vector3,
        point2: Vector3,
        is_trigger: bool,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ColliderBase::new(game_object, is_trigger),
            related_point1: point1,
            related_point2: point2,
            cached: Cell::new(None),
        })
    }

    pub fn get_point1(&self) -> Vector3 {
        self.refresh_absolute_points().point1
    }

    pub fn get_point2(&self) -> Vector3 {
        self.refresh_absolute_points().point2
    }

    fn refresh_absolute_points(&self) -> CachedPoints {
        let position = self.get_position();
        if let Some(cached) = self.cached.get() {
            if same_bits(cached.position, position) {
                return cached;
            }
        }
        // equivalent to relatedPoint.plus(position.grounded()), without the throwaway vector
        let cached = CachedPoints {
            position,
            point1: self.related_point1.plus_xyz(position.x, 0.0, position.z),
            point2: self.related_point2.plus_xyz(position.x, 0.0, position.z),
        };
        self.cached.set(Some(cached));
        cached
    }

    fn segments_intersect(p1: Vector3, p2: Vector3, q1: Vector3, q2: Vector3) -> bool {
        (Self::ccw(p1, q1, q2) != Self::ccw(p2, q1, q2))
            && (Self::ccw(p1, p2, q1) != Self::ccw(p1, p2, q2))
    }

    fn ccw(a: Vector3, b: Vector3, c: Vector3) -> bool {
        (c.z - a.z) * (b.x - a.x) > (b.z - a.z) * (c.x - a.x)
    }

    fn is_circle_colliding(&self, circle: &CircleCollider) -> bool {
        let radius = circle.get_radius();

        // the square of the shortest distance between the segment and the circle center
        let distance_squared = self.squared_distance_to_point(circle.get_position());

        distance_squared <= radius * radius
    }

    pub fn intersects_cylinder(&self, cylinder: &CylinderCollider) -> bool {
        let base = cylinder.get_position();
        let edge_y = self.get_point1().y;
        (base.y..=base.y + cylinder.get_height()).contains(&edge_y)
            && self.squared_distance_to_point(base.grounded()) <= cylinder.get_radius().powi(2)
    }

    fn get_projection(center: Vector3, point1: Vector3, point2: Vector3) -> Vector3 {
        let ab = point2.subtract(point1);
        let ap = center.subtract(point1);

        let ab_length_squared = ab.dot(ab) as f64;
        if ab_length_squared == 0.0 {
            return point1;
        }

        let mut t = ap.dot(ab) as f64 / ab_length_squared;
        t = java_math::max_f64(0.0, java_math::min_f64(1.0, t)); // t is limited to 0..1

        point1.plus(ab.multiply(t as f32))
    }

    // The square of the shortest distance between a point and the segment.
    //
    // Scalar float arithmetic: the vector form allocated eight Vector3 per test, and the
    // wall runs one test per non-wall object per edge every frame.
    //
    // The y term is kept on purpose. The endpoints are grounded, so an airborne circle
    // measures as further from the wall than its ground projection is, and airborne objects
    // pass through walls today. Dropping the y term would start colliding them.
    fn squared_distance_to_point(&self, center: Vector3) -> f32 {
        let points = self.refresh_absolute_points();
        let (point1, point2) = (points.point1, points.point2);

        let ab_x = point2.x - point1.x;
        let ab_y = point2.y - point1.y;
        let ab_z = point2.z - point1.z;

        let ap_x = center.x - point1.x;
        let ap_y = center.y - point1.y;
        let ap_z = center.z - point1.z;

        let ab_length_squared = ab_x * ab_x + ab_y * ab_y + ab_z * ab_z;

        // a degenerate edge collapses to its first endpoint, as getProjection does
        let mut t = 0.0_f32;
        if ab_length_squared != 0.0 {
            t = (ap_x * ab_x + ap_y * ab_y + ap_z * ab_z) / ab_length_squared;
            t = t.clamp(0.0, 1.0);
        }

        let dx = ap_x - ab_x * t;
        let dy = ap_y - ab_y * t;
        let dz = ap_z - ab_z * t;

        dx * dx + dy * dy + dz * dz
    }
}

fn same_bits(a: Vector3, b: Vector3) -> bool {
    a.x.to_bits() == b.x.to_bits()
        && a.y.to_bits() == b.y.to_bits()
        && a.z.to_bits() == b.z.to_bits()
}

impl Colliderable for EdgeCollider {
    fn get_position(&self) -> Vector3 {
        self.base.game_object().get_position()
    }

    fn is_colliding_wish(&self, collider: &dyn Colliderable) -> bool {
        if let Some(edge_collider) = collider.as_any().downcast_ref::<EdgeCollider>() {
            return Self::segments_intersect(
                self.get_point1(),
                self.get_point2(),
                edge_collider.get_point1(),
                edge_collider.get_point2(),
            );
        }

        if let Some(circle_collider) = collider.as_any().downcast_ref::<CircleCollider>() {
            return self.is_circle_colliding(circle_collider);
        }

        if let Some(cylinder) = collider.as_any().downcast_ref::<CylinderCollider>() {
            return self.intersects_cylinder(cylinder);
        }

        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Collider for EdgeCollider {
    fn collider_base(&self) -> &ColliderBase {
        &self.base
    }

    fn as_colliderable(&self) -> &dyn Colliderable {
        self
    }

    fn get_displacement(&self, collider: &dyn Collider) -> Option<Vector3> {
        if let Some(circle_collider) = collider.as_circle() {
            let projection = Self::get_projection(
                circle_collider.get_position(),
                self.get_point1(),
                self.get_point2(),
            );

            return Some(projection.subtract(collider.get_position()));
        }

        if let Some(cylinder) = collider.as_cylinder() {
            let center = cylinder.get_position().grounded();
            let projected = Self::get_projection(center, self.get_point1(), self.get_point2());
            return Some(projected.subtract(center).grounded());
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::config::game_config;
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;
    use crate::game::util::collision_checker;

    const UNIT_RADIUS: f32 = 0.5;

    fn wall_at_origin(context: &GameContext) -> GameObjectRef {
        GameObject::new_detached(Master::None, PrefabType::Wall, Vector3::ZERO, context)
    }

    // the left map edge, running along x = 0
    fn left_edge(wall: &GameObject) -> Rc<EdgeCollider> {
        let edge_collider = EdgeCollider::new(
            wall,
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(0.0, 0.0, game_config::HEIGHT as f32),
            false,
        );
        wall.add_collider(edge_collider.clone());
        edge_collider
    }

    #[test]
    fn cached_endpoints_are_reused_while_the_owner_stays_put() {
        let context = GameContext::for_test();
        let wall = wall_at_origin(&context);
        let edge_collider = left_edge(&wall);

        let first_point1 = edge_collider.get_point1();
        let first_point2 = edge_collider.get_point2();
        let cached = edge_collider
            .cached
            .get()
            .expect("cached after the first read");

        assert_eq!(edge_collider.get_point1(), first_point1);
        assert_eq!(edge_collider.get_point2(), first_point2);
        assert!(same_bits(
            edge_collider.cached.get().unwrap().position,
            cached.position
        ));
    }

    #[test]
    fn cached_endpoints_are_rebuilt_when_the_owner_moves() {
        let context = GameContext::for_test();
        let wall = wall_at_origin(&context);
        let edge_collider = left_edge(&wall);

        assert_eq!(edge_collider.get_point1(), Vector3::new(0.0, 0.0, 0.0));
        assert_eq!(
            edge_collider.get_point2(),
            Vector3::new(0.0, 0.0, game_config::HEIGHT as f32)
        );

        wall.set_position(Vector3::new(3.0, 0.0, 2.0));

        assert!(!wall.is_destroyed());
        assert_eq!(edge_collider.get_point1(), Vector3::new(3.0, 0.0, 2.0));
        assert_eq!(
            edge_collider.get_point2(),
            Vector3::new(3.0, 0.0, game_config::HEIGHT as f32 + 2.0)
        );
    }

    // the owner's height must not leak into the endpoints: they stay grounded, which is what
    // makes an airborne object measure as further away than its ground projection
    #[test]
    fn cached_endpoints_ignore_the_owner_height() {
        let context = GameContext::for_test();
        let wall = wall_at_origin(&context);
        let edge_collider = left_edge(&wall);

        wall.set_position(Vector3::new(1.0, 4.0, 0.0));

        assert_eq!(edge_collider.get_point1().y, 0.0);
        assert_eq!(edge_collider.get_point2().y, 0.0);
    }

    // the distance test keeps its y term, so an object flying over the map edge still passes
    // through it exactly as it did before the rewrite
    #[test]
    fn airborne_object_does_not_collide_with_the_wall_it_would_hit_on_the_ground() {
        let context = GameContext::for_test();
        let wall = wall_at_origin(&context);
        let edge_collider = left_edge(&wall);

        let grounded = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::ZapMouse,
            Vector3::new(0.0, 0.0, 5.0),
            &context,
        );
        let grounded_collider = CircleCollider::new(&grounded, UNIT_RADIUS, false);

        let airborne = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::ZapMouse,
            Vector3::new(0.0, 2.0, 5.0),
            &context,
        );
        let airborne_collider = CircleCollider::new(&airborne, UNIT_RADIUS, false);

        // same ground projection: straight on the edge
        assert!(edge_collider.is_colliding_wish(grounded_collider.as_ref()));
        assert!(!edge_collider.is_colliding_wish(airborne_collider.as_ref()));

        // and the same verdict through the circle's own dispatch
        assert!(grounded_collider.is_colliding_wish(edge_collider.as_ref()));
        assert!(!airborne_collider.is_colliding_wish(edge_collider.as_ref()));
    }

    #[test]
    fn airborne_object_within_radius_of_the_edge_plane_still_collides() {
        let context = GameContext::for_test();
        let wall = wall_at_origin(&context);
        left_edge(&wall);

        let low_flyer = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::ZapMouse,
            Vector3::new(0.0, 0.25, 5.0),
            &context,
        );
        low_flyer.add_collider(CircleCollider::new(&low_flyer, UNIT_RADIUS, false));

        assert!(collision_checker::is_colliding(&low_flyer, &wall));
    }
}
