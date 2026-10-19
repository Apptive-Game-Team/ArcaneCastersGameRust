//! Wire representations of sim-domain types that are not ported yet.
//!
//! TODO(sim-core): replace `WireVector3` with `Vector3`, `WireGizmo` with `Gizmo`, and the
//! `String` prefab names in the frame DTOs with `PrefabType` once those exist in `ac-sim`.

use serde::{Deserialize, Serialize};

/// Jackson output of `domain.object.Vector3`: `{"x":..,"y":..,"z":..}`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct WireVector3 {
    #[serde(default, deserialize_with = "super::lenient::null_default")]
    pub x: f32,
    #[serde(default, deserialize_with = "super::lenient::null_default")]
    pub y: f32,
    #[serde(default, deserialize_with = "super::lenient::null_default")]
    pub z: f32,
}

impl WireVector3 {
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GizmoType {
    Circle,
    Box,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GizmoCategory {
    Collider,
    AttackRange,
    AreaOfEffect,
    DetectionRange,
    SpawnArea,
}

/// Jackson output of the record `domain.debug.Gizmo`. `boxSize` is `null` for a circle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireGizmo {
    pub relative_position: WireVector3,
    pub radius: f32,
    pub box_size: Option<WireVector3>,
    #[serde(rename = "type")]
    pub gizmo_type: GizmoType,
    pub category: GizmoCategory,
}

impl WireGizmo {
    pub fn circle(relative_position: WireVector3, radius: f32, category: GizmoCategory) -> Self {
        Self {
            relative_position,
            radius,
            box_size: None,
            gizmo_type: GizmoType::Circle,
            category,
        }
    }

    pub fn r#box(
        relative_position: WireVector3,
        box_size: WireVector3,
        category: GizmoCategory,
    ) -> Self {
        Self {
            relative_position,
            radius: 0.0,
            box_size: Some(box_size),
            gizmo_type: GizmoType::Box,
            category,
        }
    }
}
