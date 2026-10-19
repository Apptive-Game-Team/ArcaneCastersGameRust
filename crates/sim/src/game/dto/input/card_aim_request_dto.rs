use serde::{Deserialize, Serialize};

/// The card the player is currently aiming with, or has stopped aiming with. `type` is
/// `selectCard` or `unselectCard`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardAimRequestDto {
    pub r#type: String,
    pub magic_id: i64,
    pub id: i32,
}
