use serde::{Deserialize, Serialize};

use crate::common::GameMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomInfoDto {
    pub session_id: Option<String>,
    pub left_user_id: Option<i64>,
    pub right_user_id: Option<i64>,
    pub server_url: Option<String>,
    /// ISO-8601 instant as Spring Boot's Jackson writes `java.time.Instant`
    /// (`2026-10-19T01:02:03.123456Z`, fraction digits only when non-zero).
    pub created_at: Option<String>,
    pub map_type: Option<GameMap>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lockstep_simulation_version: Option<String>,
}
