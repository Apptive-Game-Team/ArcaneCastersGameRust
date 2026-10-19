//! Port of `J/game/domain/pve/PveScenarioRules.java`.

use super::pve_win_condition::PveWinCondition;

/// One row of pve_scenario_rules, or the default when a scenario has none: DestroyObjectives,
/// today's behavior. `survive_seconds` is required when `win_condition` is Survive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PveScenarioRules {
    pub win_condition: PveWinCondition,
    pub survive_seconds: Option<i32>,
}

impl PveScenarioRules {
    pub fn default_rules() -> Self {
        Self {
            win_condition: PveWinCondition::DestroyObjectives,
            survive_seconds: None,
        }
    }
}
