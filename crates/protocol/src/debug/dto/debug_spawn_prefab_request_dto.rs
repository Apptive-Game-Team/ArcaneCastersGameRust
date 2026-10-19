use serde::{Deserialize, Serialize};

use crate::common::{Master, Vector3};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugSpawnPrefabRequestDto {
    pub session_id: Option<String>,
    pub master: Option<Master>,
    pub prefab_id: Option<String>,
    pub position: Option<Vector3>,
}
