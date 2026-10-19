use serde::{Deserialize, Serialize};

/// Asks the server to resend the PVE objective and the script events the client has not received.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PveSyncRequestDto {
    pub r#type: String,
    pub last_event_seq: i32,
}
