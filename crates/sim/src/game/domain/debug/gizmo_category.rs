//! Port of `J/game/domain/debug/GizmoCategory.java`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GizmoCategory {
    Collider,
    AttackRange,
    AreaOfEffect,
    DetectionRange,
    SpawnArea,
}
