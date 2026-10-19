//! Port of `J/game/domain/debug/Gizmo.java`. Serialized as Jackson writes the record: camelCase
//! fields, `boxSize` null for a circle.

use serde::{Deserialize, Serialize};

use super::{GizmoCategory, GizmoType};
use crate::game::domain::object::vector3::Vector3;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Gizmo {
    pub relative_position: Vector3,
    pub radius: f32,
    pub box_size: Option<Vector3>,
    #[serde(rename = "type")]
    pub gizmo_type: GizmoType,
    pub category: GizmoCategory,
}

impl Gizmo {
    pub fn circle(relative_position: Vector3, radius: f32, category: GizmoCategory) -> Self {
        Self {
            relative_position,
            radius,
            box_size: None,
            gizmo_type: GizmoType::Circle,
            category,
        }
    }

    pub fn box_(relative_position: Vector3, box_size: Vector3, category: GizmoCategory) -> Self {
        Self {
            relative_position,
            radius: 0.0,
            box_size: Some(box_size),
            gizmo_type: GizmoType::Box,
            category,
        }
    }
}
