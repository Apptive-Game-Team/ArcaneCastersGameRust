use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::common::{Vector3, null_default};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Create {
    #[serde(deserialize_with = "null_default")]
    pub owner_id: i64,
    pub faction: Option<String>,
    pub request_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ready {
    pub battle_id: String,
    pub owner_id: i64,
    pub faction: String,
    pub server: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Command {
    pub command_id: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub revision: i32,
    pub action: Option<String>,
    pub magic: Option<String>,
    pub position: Option<Vector3>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub battle_id: String,
    pub owner_id: i64,
    pub faction: String,
    pub revision: i32,
    pub stage: String,
    pub status: String,
    pub wave: i32,
    pub mana: i32,
    pub cards: Vec<i64>,
    pub recommended: Option<String>,
    pub target_x: f32,
    pub target_z: f32,
    pub remaining_seconds: i32,
    pub frames: Vec<Value>,
    pub snapshot: Vec<Value>,
    pub last_frame: i32,
    pub tick: i32,
    pub tick_rate: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reply {
    pub accepted: bool,
}
