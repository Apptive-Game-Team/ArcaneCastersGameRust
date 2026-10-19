use serde::{Deserialize, Serialize};

use crate::bot::domain::bot_brain_type::BotBrainType;
use crate::bot::domain::bot_temperament::BotTemperament;
use crate::bot::domain::bot_tier::BotTier;
use crate::common::null_default;

/// Body of `POST /api/admin/bots` and `PUT /api/admin/bots/{id}`. Primitive fields read `null` or
/// absence as zero; the boxed `Boolean`s and the enums stay optional.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotPersonaRequestDto {
    #[serde(default, deserialize_with = "null_default")]
    pub user_id: i64,
    pub name: Option<String>,
    pub tier: Option<BotTier>,
    #[serde(default, deserialize_with = "null_default")]
    pub thinking_time_ms: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub reaction_interval_frames: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub counter_aggression: f64,
    pub enabled: Option<bool>,
    pub hospitality: Option<bool>,
    pub temperament: Option<BotTemperament>,
    /// Absent or null keeps the rule brain.
    pub brain_type: Option<BotBrainType>,
    pub llm_model: Option<String>,
}
