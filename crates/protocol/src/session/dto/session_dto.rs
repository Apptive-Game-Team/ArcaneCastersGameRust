use serde::{Deserialize, Serialize};

use crate::common::SessionType;

/// `IllegalArgumentException("tickRate must be positive: ...")` from `GameTickProperties.validate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidTickRate(pub i32);

impl std::fmt::Display for InvalidTickRate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "tickRate must be positive: {}", self.0)
    }
}

impl std::error::Error for InvalidTickRate {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDto {
    pub session_id: Option<String>,
    pub uid1: Option<i64>,
    pub uid2: Option<i64>,
    pub session_type: Option<SessionType>,
    pub scenario_id: Option<i64>,
    pub left_deck_card_ids: Option<Vec<i64>>,
    pub right_deck_card_ids: Option<Vec<i64>>,
    /// Frames per second for this session's loop; `None` runs at `game.tick-rate`.
    pub tick_rate: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_protocol_version: Option<i32>,
}

impl SessionDto {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        session_id: Option<String>,
        uid1: Option<i64>,
        uid2: Option<i64>,
        session_type: Option<SessionType>,
        scenario_id: Option<i64>,
        left_deck_card_ids: Option<Vec<i64>>,
        right_deck_card_ids: Option<Vec<i64>>,
        tick_rate: Option<i32>,
    ) -> Result<Self, InvalidTickRate> {
        if let Some(rate) = tick_rate {
            if rate <= 0 {
                return Err(InvalidTickRate(rate));
            }
        }
        Ok(Self {
            session_id,
            uid1,
            uid2,
            session_type,
            scenario_id,
            left_deck_card_ids,
            right_deck_card_ids,
            tick_rate,
            start_protocol_version: None,
        })
    }
}
