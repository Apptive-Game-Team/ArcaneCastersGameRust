use serde::{Deserialize, Serialize};

use crate::game::dto::Master;
use crate::game::dto::wire::{WireGizmo, WireVector3};

/// Created object information sent to the client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatedObjectDto {
    pub id: i32,
    // TODO(sim-core): use PrefabType (serialized as the enum constant name, e.g. "FireShot").
    pub r#type: String,
    pub position: WireVector3,
    pub master: Master,
    pub gizmos: Vec<WireGizmo>,
}
