//! Port of `J/local/LocalMatchResult.java`.

use serde::Serialize;

/// The `matchResult` line. Everything but `type` and `sessionId` is the body the client forwards
/// unchanged to the lobby's local session result endpoint, so the field names here are a
/// contract with the lobby (root plan, local hosting contracts, section 2).
///
/// `winUserId` and `lossUserId` are null unless `outcome` is WIN, as in `GameResultDto`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalMatchResult {
    #[serde(rename = "type")]
    pub message_type: &'static str,
    pub session_id: String,
    pub outcome: &'static str,
    pub win_user_id: Option<i64>,
    pub loss_user_id: Option<i64>,
    pub duration_millis: i64,
    pub frame_count: i32,
    pub tick_rate: i32,
    pub local_server_version: String,
    pub decks: Vec<Entry>,
    pub magics: Vec<Entry>,
}

/// One deck row (copies of a magic in the deck) or one cast row (times a magic was cast).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub user_id: i64,
    pub magic_id: i64,
    pub count: i32,
}

impl LocalMatchResult {
    pub const TYPE: &'static str = "matchResult";
}
