//! Port of `J/game/domain/object/component/physic/ForcedMovement.java`.

use super::rigid_body::RigidBody;
use crate::game::domain::object::game_object::GameObject;

/// `massMultiplier(GameObject)`: 1 for an object without a rigid body.
pub fn mass_multiplier_of(target: &GameObject) -> f32 {
    match target.get_component::<RigidBody>() {
        Some(rigid_body) => mass_multiplier(rigid_body.get_mass()),
        None => 1.0,
    }
}

/// `massMultiplier(int)`: 0 for an immovable mass (negative), else `1 / sqrt(max(mass, 1))`.
pub fn mass_multiplier(mass: i32) -> f32 {
    if mass < 0 {
        return 0.0;
    }
    1.0 / (mass.max(1) as f64).sqrt() as f32
}
