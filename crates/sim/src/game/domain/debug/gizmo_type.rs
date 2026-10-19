//! Port of `J/game/domain/debug/GizmoType.java`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GizmoType {
    Circle,
    Box,
}
