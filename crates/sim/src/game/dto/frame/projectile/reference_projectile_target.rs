use serde::{Deserialize, Serialize};

/// The `targetType` field is written by the enclosing `ProjectileTarget` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceProjectileTarget {
    pub id: i32,
}
