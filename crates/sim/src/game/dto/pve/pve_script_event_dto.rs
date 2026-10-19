use serde::{Deserialize, Serialize};

/// One announcement of a PVE script event. `seq` counts the events that had lines in this match,
/// starting at 1, so a client can tell which ones it already has.
///
/// It has no `type` field; Java sends it exactly like this.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PveScriptEventDto {
    pub key: String,
    pub speaker_object_id: i32,
    pub lines: Vec<String>,
    pub seq: i32,
}
