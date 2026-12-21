//! Port of `J/game/domain/object/component/physic/CylinderCollider.java`.

use std::any::Any;
use std::rc::Rc;

use super::circle_collider::CircleCollider;
use super::collider::{Collider, ColliderBase};
use super::colliderable::Colliderable;
use super::edge_collider::EdgeCollider;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;

#[derive(Debug)]
pub struct CylinderCollider {
    base: ColliderBase,
    radius: f32,
    height: f32,
}

impl CylinderCollider {
    pub fn new(game_object: &GameObject, radius: f32, height: f32, is_trigger: bool) -> Rc<Self> {
        Rc::new(Self {
            base: ColliderBase::new(game_object, is_trigger),
            radius,
            height,
        })
    }

    pub fn get_radius(&self) -> f32 {
        self.radius
    }

    pub fn get_height(&self) -> f32 {
        self.height
    }

    pub fn intersects_sphere(&self, center: Vector3, radius: f32) -> bool {
        let offset = center.subtract(self.get_position());
        let horizontal = offset.grounded();
        let radial_gap = (horizontal.dot(horizontal).sqrt() - self.radius).max(0.0);
        let height_gap = (offset.y - offset.y.clamp(0.0, self.height)).abs();
        radial_gap * radial_gap + height_gap * height_gap < radius * radius
    }

    pub fn ray_entry(&self, origin: Vector3, direction: Vector3) -> Option<f32> {
        let offset = origin.subtract(self.get_position());
        let horizontal = offset.grounded();
        let dir = direction.grounded();
        let a = dir.dot(dir);
        let c = horizontal.dot(horizontal) - self.radius * self.radius;
        let (mut entry, mut exit) = (f32::NEG_INFINITY, f32::INFINITY);
        if a > 0.0 {
            let b = horizontal.dot(dir);
            let discriminant = b * b - a * c;
            if discriminant < 0.0 {
                return None;
            }
            let root = discriminant.sqrt();
            entry = (-b - root) / a;
            exit = (-b + root) / a;
        } else if c > 0.0 {
            return None;
        }

        if direction.y != 0.0 {
            let bottom = -offset.y / direction.y;
            let top = (self.height - offset.y) / direction.y;
            entry = entry.max(bottom.min(top));
            exit = exit.min(bottom.max(top));
        } else if !(0.0..=self.height).contains(&offset.y) {
            return None;
        }

        (entry >= 0.0 && entry <= exit).then_some(entry)
    }
}

impl Colliderable for CylinderCollider {
    fn get_position(&self) -> Vector3 {
        self.base.game_object().get_position()
    }

    fn is_colliding_wish(&self, collider: &dyn Colliderable) -> bool {
        if let Some(circle) = collider.as_any().downcast_ref::<CircleCollider>() {
            return self.intersects_sphere(circle.get_position(), circle.get_radius());
        }
        if let Some(other) = collider.as_any().downcast_ref::<Self>() {
            let offset = other.get_position().subtract(self.get_position());
            return offset.y < self.height
                && offset.y + other.height > 0.0
                && offset.grounded().distance(Vector3::ZERO)
                    < f64::from(self.radius + other.radius);
        }
        if let Some(edge) = collider.as_any().downcast_ref::<EdgeCollider>() {
            return edge.intersects_cylinder(self);
        }
        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Collider for CylinderCollider {
    fn collider_base(&self) -> &ColliderBase {
        &self.base
    }

    fn as_colliderable(&self) -> &dyn Colliderable {
        self
    }

    fn get_displacement(&self, collider: &dyn Collider) -> Option<Vector3> {
        if let Some(edge) = collider.as_edge() {
            return edge
                .get_displacement(self)
                .map(|offset| offset.multiply(-1.0));
        }
        if collider.as_circle().is_some() || collider.as_cylinder().is_some() {
            return Some(
                self.get_position()
                    .subtract(collider.get_position())
                    .grounded(),
            );
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    #[test]
    fn the_tower_can_be_hit_from_the_side_and_top() {
        let context = GameContext::for_test();
        let owner = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::DragonTower,
            Vector3::ZERO,
            &context,
        );
        let collider = CylinderCollider::new(&owner, 1.0, 3.0, false);

        assert!(collider.intersects_sphere(Vector3::new(0.0, 0.0, 1.1), 0.25));
        assert!(collider.intersects_sphere(Vector3::new(0.0, 3.1, 0.0), 0.25));
        assert!(!collider.intersects_sphere(Vector3::new(0.0, 3.5, 0.0), 0.25));
        assert_eq!(
            collider.ray_entry(Vector3::new(0.0, 4.0, 0.0), Vector3::new(0.0, -1.0, 0.0)),
            Some(1.0)
        );
        assert_eq!(
            collider.ray_entry(Vector3::new(-4.0, 2.5, 0.0), Vector3::RIGHT),
            Some(3.0)
        );
        assert_eq!(
            collider.ray_entry(Vector3::new(-4.0, 3.5, 0.0), Vector3::RIGHT),
            None
        );
    }
}
