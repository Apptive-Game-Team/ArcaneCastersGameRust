use serde::{Deserialize, Serialize};

use crate::common::{Master, null_default};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugGameRequestDto {
    pub side: Option<Master>,
    #[serde(default, deserialize_with = "null_default")]
    pub user_id: i64,
    pub scenario_id: Option<i64>,
}
