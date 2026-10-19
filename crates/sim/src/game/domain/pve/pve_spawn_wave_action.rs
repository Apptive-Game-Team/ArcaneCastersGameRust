//! Port of `J/game/domain/pve/PveSpawnWaveAction.java`.

use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// Spawns `count` objects of `prefab_type` at (`position_x`, 0, `position_z`), 0.5 units apart on
/// x, the same burst spacing Spawner uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PveSpawnWaveAction {
    pub prefab_type: PrefabType,
    pub count: i32,
    pub position_x: i32,
    pub position_z: i32,
}
