use serde::{Deserialize, Serialize};

use super::projectile_target::ProjectileTarget;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectileDto {
    pub r#type: String,
    pub start: ProjectileTarget,
    pub end: ProjectileTarget,
    pub duration: f32,
    /// Thickness the client draws, in world units. 0 means the server did not decide and the
    /// client uses its own default. Most projections have a fixed thickness and send 0.
    pub width: f32,
    #[serde(rename = "sourceId", default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<i32>,
}
