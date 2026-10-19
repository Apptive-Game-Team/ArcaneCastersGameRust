use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugActionResponseDto {
    pub success: bool,
    pub message: Option<String>,
}
