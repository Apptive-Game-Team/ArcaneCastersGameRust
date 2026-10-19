use serde::{Deserialize, Serialize};

use crate::bot::domain::bot_brain_type::BotBrainType;
use crate::bot::domain::bot_temperament::BotTemperament;
use crate::bot::domain::bot_tier::BotTier;

// TODO(sim-core): add the `BotPersonaResponseDto(BotPersona)` conversion with the BotPersona port.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotPersonaResponseDto {
    pub user_id: i64,
    pub name: Option<String>,
    pub tier: Option<BotTier>,
    pub thinking_time_ms: i32,
    pub reaction_interval_frames: i32,
    pub counter_aggression: f64,
    pub enabled: bool,
    pub hospitality: bool,
    pub temperament: Option<BotTemperament>,
    pub brain_type: BotBrainType,
    pub llm_model: Option<String>,
}
