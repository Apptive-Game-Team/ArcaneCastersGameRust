use serde::{Deserialize, Serialize};

use super::session_dto::{InvalidTickRate, SessionDto};
use crate::common::SessionType;

/// Body of `POST /api/server/game-sessions`. Every field is optional on the wire, like a Java
/// record read by Jackson; unknown fields are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSessionRequest {
    pub attempt_id: Option<String>,
    pub session_id: Option<String>,
    pub uid1: Option<i64>,
    pub uid2: Option<i64>,
    pub session_type: Option<SessionType>,
    pub scenario_id: Option<i64>,
    pub left_deck_card_ids: Option<Vec<i64>>,
    pub right_deck_card_ids: Option<Vec<i64>>,
    /// Optional; absent runs the session at `game.tick-rate`.
    pub tick_rate: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_protocol_version: Option<i32>,
}

impl CreateSessionRequest {
    pub fn to_session_dto(&self) -> Result<SessionDto, InvalidTickRate> {
        let mut dto = SessionDto::new(
            self.session_id.clone(),
            self.uid1,
            self.uid2,
            self.session_type,
            self.scenario_id,
            self.left_deck_card_ids.clone(),
            self.right_deck_card_ids.clone(),
            self.tick_rate,
        )?;
        dto.start_protocol_version = self.start_protocol_version;
        Ok(dto)
    }
}
