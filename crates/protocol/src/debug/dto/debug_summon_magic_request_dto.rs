use serde::{Deserialize, Serialize};

use crate::common::{Master, Vector3};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugSummonMagicRequestDto {
    pub session_id: Option<String>,
    pub master: Option<Master>,
    pub magic_id: Option<i64>,
    pub position: Option<Vector3>,
}
