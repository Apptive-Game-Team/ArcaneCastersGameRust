//! Port of `J/game/domain/pve/PveInstallObjectAction.java`.

use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// Installs a new object like a scenario installer row, registered under `installer_id` so later
/// events, speakers and objectives can reference it. `max_hp` overrides hp; `None` keeps the
/// prefab's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PveInstallObjectAction {
    pub installer_id: String,
    pub prefab_type: PrefabType,
    pub position_x: i32,
    pub position_z: i32,
    pub max_hp: Option<i32>,
}
