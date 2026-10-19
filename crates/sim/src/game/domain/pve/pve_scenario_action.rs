//! Port of `J/game/domain/pve/PveScenarioAction.java`.

use super::pve_install_object_action::PveInstallObjectAction;
use super::pve_pull_player_units_action::PvePullPlayerUnitsAction;
use super::pve_set_bgm_action::PveSetBgmAction;
use super::pve_set_spawner_action::PveSetSpawnerAction;
use super::pve_spawn_wave_action::PveSpawnWaveAction;

/// One row of pve_scenario_event_actions. Every object an action creates belongs to RightPlayer.
#[derive(Debug, Clone, PartialEq)]
pub enum PveScenarioAction {
    SpawnWave(PveSpawnWaveAction),
    InstallObject(PveInstallObjectAction),
    SetSpawner(PveSetSpawnerAction),
    SetBgm(PveSetBgmAction),
    PullPlayerUnits(PvePullPlayerUnitsAction),
}
