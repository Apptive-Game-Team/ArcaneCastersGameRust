//! Port of `J/game/domain/pve/PveScenario.java`.

use super::pve_install_object::PveInstallObject;
use super::pve_scenario_event::PveScenarioEvent;
use super::pve_scenario_rules::PveScenarioRules;
use super::pve_shield::PveShield;

#[derive(Debug, Clone, PartialEq)]
pub struct PveScenario {
    pub objective_installer_ids: Vec<String>,
    pub installers: Vec<PveInstallObject>,
    pub events: Vec<PveScenarioEvent>,
    pub rules: PveScenarioRules,
    pub shields: Vec<PveShield>,
}

impl PveScenario {
    /// A scenario without shield rows (Java's four-argument constructor).
    pub fn without_shields(
        objective_installer_ids: Vec<String>,
        installers: Vec<PveInstallObject>,
        events: Vec<PveScenarioEvent>,
        rules: PveScenarioRules,
    ) -> Self {
        Self {
            objective_installer_ids,
            installers,
            events,
            rules,
            shields: Vec::new(),
        }
    }
}
