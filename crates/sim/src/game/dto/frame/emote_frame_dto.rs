use serde::{Deserialize, Serialize};

use crate::game::dto::{Emote, Master};

/// Sent to both players and spectators over the existing frame-info destinations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteFrameDto {
    pub r#type: String,
    pub side: Master,
    pub emote: Emote,
}

impl EmoteFrameDto {
    pub fn new(side: Master, emote: Emote) -> Self {
        Self {
            r#type: "emote".to_string(),
            side,
            emote,
        }
    }
}
