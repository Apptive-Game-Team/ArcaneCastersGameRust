//! `PveScenarioRepository`: the scenario rows ([`PveScenarioSource`]) and the stage map
//! ([`ScenarioMapTypes`]).

use ac_data::PgPool;
use ac_data::game::pve_scenario_repository::{
    self, PveScenario as ScenarioRows, PveScenarioAction,
};
use ac_sim::game::domain::map::game_map::GameMap;
use ac_sim::game::domain::map::game_map_selector::ScenarioMapTypes;
use ac_sim::game::domain::pve::pve_scenario::PveScenario;
use ac_sim::game::service::pve::pve_scenario_registry::{
    PveScenarioSource, PveScenarioSourceError,
};
use ac_sim::game::service::pve::pve_scenario_rows::{
    PveActionRow, PveEventRow, PveInstallerRow, PveRulesRow, PveScenarioRows, PveShieldRow,
    build_scenario,
};
use tokio::runtime::Handle;
use tracing::warn;

pub struct DatabasePveScenarioSource {
    pool: PgPool,
    handle: Handle,
}

impl DatabasePveScenarioSource {
    pub fn new(pool: PgPool, handle: Handle) -> Self {
        Self { pool, handle }
    }
}

/// The `ac-data` rows in the shape `build_scenario` converts.
pub fn to_rows(scenario: ScenarioRows) -> PveScenarioRows {
    PveScenarioRows {
        objectives: scenario.objectives,
        installers: scenario
            .installers
            .into_iter()
            .map(|installer| PveInstallerRow {
                installer_id: installer.installer_id,
                prefab_type: installer.prefab_type,
                master: installer.master,
                position_x: installer.position_x,
                position_y: installer.position_y,
                position_z: installer.position_z,
                max_hp: installer.max_hp,
            })
            .collect(),
        events: scenario
            .events
            .into_iter()
            .map(|event| PveEventRow {
                event_id: event.event_id,
                trigger_type: event.trigger_type,
                trigger_value: event.trigger_value,
                target_installer_id: event.target_installer_id,
                speaker_installer_id: event.speaker_installer_id,
                message_key: event.message_key,
                lines: event.lines,
                actions: event.actions.into_iter().map(to_action_row).collect(),
            })
            .collect(),
        rules: Some(PveRulesRow {
            win_condition: scenario.rules.win_condition,
            survive_seconds: scenario.rules.survive_seconds,
        }),
        shields: scenario
            .shields
            .into_iter()
            .map(|shield| PveShieldRow {
                installer_id: shield.installer_id,
                source_installer_id: shield.source_installer_id,
            })
            .collect(),
    }
}

fn to_action_row(action: PveScenarioAction) -> PveActionRow {
    let empty = |action_type: &str| PveActionRow {
        action_type: action_type.to_string(),
        installer_id: None,
        prefab_type: None,
        count: None,
        interval_seconds: None,
        position_x: None,
        position_z: None,
        max_hp: None,
        bgm_key: None,
    };
    match action {
        PveScenarioAction::SpawnWave {
            prefab_type,
            count,
            position_x,
            position_z,
        } => PveActionRow {
            prefab_type: Some(prefab_type),
            count,
            position_x,
            position_z,
            ..empty("SpawnWave")
        },
        PveScenarioAction::InstallObject {
            installer_id,
            prefab_type,
            position_x,
            position_z,
            max_hp,
        } => PveActionRow {
            installer_id,
            prefab_type: Some(prefab_type),
            position_x,
            position_z,
            max_hp,
            ..empty("InstallObject")
        },
        PveScenarioAction::SetSpawner {
            installer_id,
            count,
            prefab_type,
            interval_seconds,
        } => PveActionRow {
            installer_id,
            count,
            prefab_type,
            interval_seconds,
            ..empty("SetSpawner")
        },
        PveScenarioAction::PlayBgm { bgm_key } => PveActionRow {
            bgm_key,
            ..empty("PlayBgm")
        },
        PveScenarioAction::PullPlayerUnits { installer_id } => PveActionRow {
            installer_id,
            ..empty("PullPlayerUnits")
        },
    }
}

impl PveScenarioSource for DatabasePveScenarioSource {
    fn find_by_id(&self, scenario_id: i64) -> Result<Option<PveScenario>, PveScenarioSourceError> {
        let rows = self
            .handle
            .block_on(pve_scenario_repository::find_by_id(&self.pool, scenario_id))
            .map_err(|error| PveScenarioSourceError(error.to_string()))?;
        let Some(rows) = rows else {
            return Ok(None);
        };
        build_scenario(&to_rows(rows)).map_err(|error| PveScenarioSourceError(error.to_string()))
    }
}

impl ScenarioMapTypes for DatabasePveScenarioSource {
    fn find_map_type(&self, scenario_id: i64) -> Option<GameMap> {
        match self.handle.block_on(pve_scenario_repository::find_map_type(
            &self.pool,
            scenario_id,
        )) {
            Ok(map_type) => map_type.as_deref().and_then(GameMap::value_of),
            Err(error) => {
                warn!("[Map] failed to read the stage map; scenarioId: {scenario_id}: {error}");
                None
            }
        }
    }
}
