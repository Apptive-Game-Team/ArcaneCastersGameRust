use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaygroundReply {
    pub success: bool,
    pub message: Option<String>,
    pub left_immune: bool,
    pub right_immune: bool,
}
