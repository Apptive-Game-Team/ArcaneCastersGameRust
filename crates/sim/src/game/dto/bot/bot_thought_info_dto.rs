use serde::{Deserialize, Serialize};

use crate::game::dto::Master;
use crate::game::dto::wire::WireVector3;

/// A bot decision explanation sent over the existing frame-info destination.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotThoughtInfoDto {
    pub r#type: String,
    pub bot_side: Master,
    pub rule_id: String,
    pub reason: String,
    pub cards: Vec<i64>,
    pub target: WireVector3,
}

impl BotThoughtInfoDto {
    pub fn new(
        bot_side: Master,
        rule_id: String,
        reason: String,
        cards: Vec<i64>,
        target: WireVector3,
    ) -> Self {
        Self {
            r#type: "botThought".to_string(),
            bot_side,
            rule_id,
            reason,
            cards,
            target,
        }
    }
}
