use serde::{Deserialize, Serialize};

/// Body of `POST /api/internal/game-sessions/{sessionId}/ended`. The instance id lets the lobby
/// tell "this session really finished here" from a stale report sent by a process that has since
/// restarted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEndedNotificationDto {
    pub instance_id: Option<String>,
}
