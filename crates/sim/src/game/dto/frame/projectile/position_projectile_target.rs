use serde::{Deserialize, Serialize};

use crate::game::dto::wire::WireVector3;

/// The `targetType` field is written by the enclosing `ProjectileTarget` enum.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PositionProjectileTarget {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl PositionProjectileTarget {
    pub fn from_position(position: WireVector3) -> Self {
        Self {
            x: position.x,
            y: position.y,
            z: position.z,
        }
    }
}
