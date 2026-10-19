use serde::{Deserialize, Serialize};

/// The emote name the player sent, still a raw string so an unknown name can be logged and
/// dropped instead of failing the conversion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteRequestDto {
    pub r#type: String,
    pub emote: Option<String>,
}
