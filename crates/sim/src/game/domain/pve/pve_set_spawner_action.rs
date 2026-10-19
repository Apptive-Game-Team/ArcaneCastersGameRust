//! Port of `J/game/domain/pve/PveSetSpawnerAction.java`.

use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// Replaces the periodic Spawner on installer `installer_id`. `count` = 0 removes it (the boss
/// stops summoning); `prefab_type` and `interval_seconds` only matter when `count` > 0.
#[derive(Debug, Clone, PartialEq)]
pub struct PveSetSpawnerAction {
    pub installer_id: String,
    pub count: i32,
    pub prefab_type: Option<PrefabType>,
    pub interval_seconds: Option<f32>,
}
