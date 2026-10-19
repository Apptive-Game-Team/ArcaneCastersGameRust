use serde::{Deserialize, Serialize};

use crate::common::GameMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugGameResponseDto {
    pub session_id: Option<String>,
    pub map_type: Option<GameMap>,
}
