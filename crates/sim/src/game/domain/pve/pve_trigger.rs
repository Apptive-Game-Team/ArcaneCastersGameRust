//! Port of `J/game/domain/pve/PveTrigger.java`.

use super::pve_dialogue::PveDialogue;
use super::pve_trigger_type::PveTriggerType;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PveTrigger {
    pub id: String,
    pub trigger_type: PveTriggerType,
    pub value: i32,
    pub dialogue: PveDialogue,
}
