use serde::{Deserialize, Serialize};

// TODO(sim-core): use domain::pve::PveWinCondition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PveWinCondition {
    DestroyObjectives,
    Survive,
}

/// Tells the client how a PVE match is won; sent to both users whenever a value changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PveObjectiveDto {
    pub r#type: String,
    pub win_condition: PveWinCondition,
    pub survive_seconds: i32,
    pub remaining_seconds: i32,
    pub objectives_total: i32,
    pub objectives_remaining: i32,
}

impl PveObjectiveDto {
    pub const TYPE: &'static str = "pveObjective";

    pub fn new(
        win_condition: PveWinCondition,
        survive_seconds: i32,
        remaining_seconds: i32,
        objectives_total: i32,
        objectives_remaining: i32,
    ) -> Self {
        Self {
            r#type: Self::TYPE.to_string(),
            win_condition,
            survive_seconds,
            remaining_seconds,
            objectives_total,
            objectives_remaining,
        }
    }
}
