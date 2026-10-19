use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaygroundInfo {
    pub session_id: Option<String>,
    pub server: Option<String>,
    pub web_socket_url: Option<String>,
    pub owner_id: i64,
    /// ISO-8601 instant, as in `RoomInfoDto::created_at`.
    pub expires_at: Option<String>,
}
