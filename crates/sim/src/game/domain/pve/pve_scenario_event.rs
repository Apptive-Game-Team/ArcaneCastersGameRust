//! Port of `J/game/domain/pve/PveScenarioEvent.java`.

use super::pve_scenario_action::PveScenarioAction;
use super::pve_trigger_type::PveTriggerType;

/// `key`/`lines` are `None`/empty when the event carries no dialogue (message_key is nullable);
/// `target_installer_id` is required for InstallerHpPercentLte and InstallerDestroyed, unused
/// otherwise.
#[derive(Debug, Clone, PartialEq)]
pub struct PveScenarioEvent {
    pub id: String,
    pub trigger_type: PveTriggerType,
    pub value: i32,
    pub target_installer_id: Option<String>,
    pub speaker_installer_id: Option<String>,
    pub key: Option<String>,
    pub lines: Vec<String>,
    pub actions: Vec<PveScenarioAction>,
}
