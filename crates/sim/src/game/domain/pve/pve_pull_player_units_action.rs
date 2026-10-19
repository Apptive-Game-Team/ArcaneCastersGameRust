//! Port of `J/game/domain/pve/PvePullPlayerUnitsAction.java`.

/// Pulls every live LeftPlayer summon toward the object installed under `installer_id` over about
/// 1.5 seconds, then destroys it. If that installer is missing, the summons are destroyed in
/// place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PvePullPlayerUnitsAction {
    pub installer_id: Option<String>,
}
