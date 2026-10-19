//! Port of `J/game/domain/object/Vector3.java`.
//!
//! The Java class is mutable and shared by reference; this one is `Copy`. The two in-place
//! mutators (`add`, `clear`) take `&mut self`. Where Java relies on two holders seeing one mutated
//! instance (a rigid body's velocity, an object's position), the owner keeps the value in a
//! `Cell<Vector3>` and every reader goes through the owner.

use serde::{Deserialize, Serialize};

use crate::game::util::random::RandomGenerator;

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vector3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vector3 {
    pub const ZERO: Vector3 = Vector3::new(0.0, 0.0, 0.0);
    pub const RIGHT: Vector3 = Vector3::new(1.0, 0.0, 0.0);
    pub const LEFT: Vector3 = Vector3::new(-1.0, 0.0, 0.0);
    pub const FORWARD: Vector3 = Vector3::new(0.0, 0.0, 1.0);
    pub const BACK: Vector3 = Vector3::new(0.0, 0.0, -1.0);
    pub const UP: Vector3 = Vector3::new(0.0, 1.0, 0.0);
    pub const DOWN: Vector3 = Vector3::new(0.0, -1.0, 0.0);

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn get_x(&self) -> f32 {
        self.x
    }

    pub fn get_y(&self) -> f32 {
        self.y
    }

    pub fn get_z(&self) -> f32 {
        self.z
    }

    pub fn set_x(&mut self, x: f32) {
        self.x = x;
    }

    pub fn set_y(&mut self, y: f32) {
        self.y = y;
    }

    pub fn set_z(&mut self, z: f32) {
        self.z = z;
    }

    pub fn has_nan(&self) -> bool {
        self.x.is_nan() || self.y.is_nan() || self.z.is_nan()
    }

    pub fn clear(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
        self.z = 0.0;
    }

    pub fn add(&mut self, vector3: Vector3) {
        self.x += vector3.x;
        self.y += vector3.y;
        self.z += vector3.z;
    }

    pub fn plus_xyz(&self, x: f32, y: f32, z: f32) -> Vector3 {
        Vector3::new(self.x + x, self.y + y, self.z + z)
    }

    pub fn plus(&self, vector: Vector3) -> Vector3 {
        self.plus_xyz(vector.x, vector.y, vector.z)
    }

    pub fn subtract_xyz(&self, x: f32, y: f32, z: f32) -> Vector3 {
        Vector3::new(self.x - x, self.y - y, self.z - z)
    }

    pub fn subtract(&self, vector: Vector3) -> Vector3 {
        self.subtract_xyz(vector.x, vector.y, vector.z)
    }

    pub fn multiply(&self, scalar: f32) -> Vector3 {
        Vector3::new(self.x * scalar, self.y * scalar, self.z * scalar)
    }

    pub fn dot(&self, other: Vector3) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn with_y(&self, y: f32) -> Vector3 {
        Vector3::new(self.x, y, self.z)
    }

    pub fn grounded(&self) -> Vector3 {
        self.with_y(0.0)
    }

    pub fn normalize(&self) -> Vector3 {
        // the float sum is widened once, as Java's Math.sqrt(float expression) does
        let length = ((self.x * self.x + self.y * self.y + self.z * self.z) as f64).sqrt();
        if length == 0.0 {
            return Vector3::new(0.0, 0.0, 0.0);
        }
        Vector3::new(
            (self.x as f64 / length) as f32,
            (self.y as f64 / length) as f32,
            (self.z as f64 / length) as f32,
        )
    }

    pub fn distance(&self, other: Vector3) -> f64 {
        // Math.pow(float difference, 2) squares the widened difference exactly
        let dx = (self.x - other.x) as f64;
        let dy = (self.y - other.y) as f64;
        let dz = (self.z - other.z) as f64;
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    /// `Vector3.randomUnitVector()`. Java draws from `Math.random()`; the port takes the
    /// context RNG (`&mut *ctx.rng()`).
    pub fn random_unit_vector(random: &mut dyn RandomGenerator) -> Vector3 {
        let angle = random.next_double() * std::f64::consts::PI * 2.0;
        Vector3::new(angle.cos() as f32, 0.0, angle.sin() as f32)
    }

    pub fn lerp(start: Vector3, end: Vector3, t: f32) -> Vector3 {
        let t = t.clamp(0.0, 1.0);

        let x = start.x + (end.x - start.x) * t;
        let y = start.y + (end.y - start.y) * t;
        let z = start.z + (end.z - start.z) * t;

        Vector3::new(x, y, z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_of_zero_is_zero() {
        assert_eq!(Vector3::ZERO.normalize(), Vector3::ZERO);
        assert_eq!(
            Vector3::new(3.0, 0.0, 4.0).normalize(),
            Vector3::new(0.6, 0.0, 0.8)
        );
    }

    #[test]
    fn distance_and_lerp() {
        assert_eq!(
            Vector3::new(0.0, 0.0, 0.0).distance(Vector3::new(3.0, 4.0, 0.0)),
            5.0
        );
        let middle = Vector3::lerp(Vector3::ZERO, Vector3::new(2.0, 2.0, 2.0), 0.5);
        assert_eq!(middle, Vector3::new(1.0, 1.0, 1.0));
        assert_eq!(
            Vector3::lerp(Vector3::ZERO, Vector3::RIGHT, 7.0),
            Vector3::RIGHT
        );
    }
}
