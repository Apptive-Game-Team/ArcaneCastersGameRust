use serde::{Deserialize, Serialize};

use crate::common::GameMap;

/// Answer to `POST /api/server/game-sessions`.
///
/// `instance_id` is the boot generation of the process that owns the created session. The lobby
/// stores it on the ticket and later compares it with the id published on the `servers` row; a
/// mismatch means this process restarted and the session no longer exists.
///
/// `map_type` is the map of the session, decided before the session was created. `None` (JSON
/// `null`) only when no session was created because the server was not active.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionReadyResponse {
    pub attempt_id: Option<String>,
    pub session_id: Option<String>,
    pub ready: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_protocol_version: Option<i32>,
    pub server_url: Option<String>,
    pub web_socket_url: Option<String>,
    pub instance_id: Option<String>,
    pub map_type: Option<GameMap>,
}
