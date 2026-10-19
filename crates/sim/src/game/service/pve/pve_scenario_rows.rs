//! Port of the row mapping in `J/game/repository/PveScenarioRepository.java`.
//!
//! `ac-data` reads the seven tables the Java repository queries and hands the rows over in these
//! plain structs; enum columns stay strings. [`build_scenario`] is the pure half of
//! `findById`: it turns the rows into a [`PveScenario`] and fails where Java throws
//! (`valueOf` on an unknown name, `Unknown action_type`, an unboxed null).

use thiserror::Error;

use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_install_object::PveInstallObject;
use crate::game::domain::pve::pve_install_object_action::PveInstallObjectAction;
use crate::game::domain::pve::pve_pull_player_units_action::PvePullPlayerUnitsAction;
use crate::game::domain::pve::pve_scenario::PveScenario;
use crate::game::domain::pve::pve_scenario_action::PveScenarioAction;
use crate::game::domain::pve::pve_scenario_event::PveScenarioEvent;
use crate::game::domain::pve::pve_scenario_rules::PveScenarioRules;
use crate::game::domain::pve::pve_set_bgm_action::PveSetBgmAction;
use crate::game::domain::pve::pve_set_spawner_action::PveSetSpawnerAction;
use crate::game::domain::pve::pve_shield::PveShield;
use crate::game::domain::pve::pve_spawn_wave_action::PveSpawnWaveAction;
use crate::game::domain::pve::pve_trigger_type::PveTriggerType;
use crate::game::domain::pve::pve_win_condition::PveWinCondition;
use crate::game::dto::Master;

/// One row of `pve_scenario_installers`.
#[derive(Debug, Clone, PartialEq)]
pub struct PveInstallerRow {
    pub installer_id: String,
    pub prefab_type: String,
    pub master: String,
    pub position_x: i32,
    pub position_y: i32,
    pub position_z: i32,
    pub max_hp: Option<i32>,
}

/// One row of `pve_scenario_event_actions`.
#[derive(Debug, Clone, PartialEq)]
pub struct PveActionRow {
    pub action_type: String,
    pub installer_id: Option<String>,
    pub prefab_type: Option<String>,
    pub count: Option<i32>,
    pub interval_seconds: Option<f32>,
    pub position_x: Option<i32>,
    pub position_z: Option<i32>,
    pub max_hp: Option<i32>,
    pub bgm_key: Option<String>,
}

/// One row of `pve_scenario_events` with its `pve_scenario_event_lines` (ordered by
/// `line_order`) and `pve_scenario_event_actions` (ordered by `action_order`).
#[derive(Debug, Clone, PartialEq)]
pub struct PveEventRow {
    pub event_id: String,
    pub trigger_type: String,
    pub trigger_value: i32,
    pub target_installer_id: Option<String>,
    pub speaker_installer_id: Option<String>,
    pub message_key: Option<String>,
    pub lines: Vec<String>,
    pub actions: Vec<PveActionRow>,
}

/// One row of `pve_scenario_rules`.
#[derive(Debug, Clone, PartialEq)]
pub struct PveRulesRow {
    pub win_condition: String,
    pub survive_seconds: Option<i32>,
}

/// One row of `pve_scenario_shields`.
#[derive(Debug, Clone, PartialEq)]
pub struct PveShieldRow {
    pub installer_id: String,
    pub source_installer_id: String,
}

/// Everything the repository reads for one scenario id, each list in the SQL `ORDER BY` order of
/// the Java queries (objectives and installers by `sort_order`, events by `sort_order`, shields
/// by `installer_id, source_installer_id`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PveScenarioRows {
    pub objectives: Vec<String>,
    pub installers: Vec<PveInstallerRow>,
    pub events: Vec<PveEventRow>,
    pub rules: Option<PveRulesRow>,
    pub shields: Vec<PveShieldRow>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PveScenarioConversionError {
    #[error("No enum constant {enum_name}.{value}")]
    UnknownEnumConstant {
        enum_name: &'static str,
        value: String,
    },
    #[error("Unknown action_type: {0}")]
    UnknownActionType(String),
    #[error("{action_type} action is missing column {column}")]
    MissingColumn {
        action_type: &'static str,
        column: &'static str,
    },
}

/// `PveScenarioRepository.findById` without the SQL: `None` when the scenario has no installer
/// row, no objective row and no Survive rule (Java returns `Optional.empty()`), so the registry
/// reports it as unknown. A Survive scenario only has to outlast the timer, and a scenario with
/// objectives installs them later through InstallObject, so either may start with no installer.
pub fn build_scenario(
    rows: &PveScenarioRows,
) -> Result<Option<PveScenario>, PveScenarioConversionError> {
    let rules = match &rows.rules {
        Some(row) => PveScenarioRules {
            win_condition: parse_win_condition(&row.win_condition)?,
            survive_seconds: row.survive_seconds,
        },
        None => PveScenarioRules::default_rules(),
    };
    if rows.installers.is_empty()
        && rows.objectives.is_empty()
        && rules.win_condition != PveWinCondition::Survive
    {
        return Ok(None);
    }
    let installers = rows
        .installers
        .iter()
        .map(to_installer)
        .collect::<Result<Vec<_>, _>>()?;
    let events = rows
        .events
        .iter()
        .map(to_event)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(PveScenario {
        objective_installer_ids: rows.objectives.clone(),
        installers,
        events,
        rules,
        shields: rows
            .shields
            .iter()
            .map(|row| PveShield {
                installer_id: row.installer_id.clone(),
                source_installer_id: row.source_installer_id.clone(),
            })
            .collect(),
    }))
}

fn to_installer(row: &PveInstallerRow) -> Result<PveInstallObject, PveScenarioConversionError> {
    Ok(PveInstallObject {
        installer_id: row.installer_id.clone(),
        prefab_type: parse_prefab_type(&row.prefab_type)?,
        master: parse_master(&row.master)?,
        position: Vector3::new(
            row.position_x as f32,
            row.position_y as f32,
            row.position_z as f32,
        ),
        max_hp: row.max_hp,
    })
}

fn to_event(row: &PveEventRow) -> Result<PveScenarioEvent, PveScenarioConversionError> {
    Ok(PveScenarioEvent {
        id: row.event_id.clone(),
        trigger_type: PveTriggerType::value_of(&row.trigger_type).ok_or_else(|| {
            PveScenarioConversionError::UnknownEnumConstant {
                enum_name: "PveTriggerType",
                value: row.trigger_type.clone(),
            }
        })?,
        value: row.trigger_value,
        target_installer_id: row.target_installer_id.clone(),
        speaker_installer_id: row.speaker_installer_id.clone(),
        key: row.message_key.clone(),
        lines: row.lines.clone(),
        actions: row
            .actions
            .iter()
            .map(to_action)
            .collect::<Result<Vec<_>, _>>()?,
    })
}

fn to_action(row: &PveActionRow) -> Result<PveScenarioAction, PveScenarioConversionError> {
    // Java unboxes count, position_x and position_z into record ints, so a null column throws.
    fn required<T: Copy>(
        value: Option<T>,
        action_type: &'static str,
        column: &'static str,
    ) -> Result<T, PveScenarioConversionError> {
        value.ok_or(PveScenarioConversionError::MissingColumn {
            action_type,
            column,
        })
    }
    fn required_prefab(
        row: &PveActionRow,
        action_type: &'static str,
    ) -> Result<PrefabType, PveScenarioConversionError> {
        match &row.prefab_type {
            Some(name) => parse_prefab_type(name),
            None => Err(PveScenarioConversionError::MissingColumn {
                action_type,
                column: "prefab_type",
            }),
        }
    }
    fn required_installer(
        row: &PveActionRow,
        action_type: &'static str,
    ) -> Result<String, PveScenarioConversionError> {
        required(row.installer_id.as_ref(), action_type, "installer_id").cloned()
    }

    match row.action_type.as_str() {
        "SpawnWave" => Ok(PveScenarioAction::SpawnWave(PveSpawnWaveAction {
            prefab_type: required_prefab(row, "SpawnWave")?,
            count: required(row.count, "SpawnWave", "count")?,
            position_x: required(row.position_x, "SpawnWave", "position_x")?,
            position_z: required(row.position_z, "SpawnWave", "position_z")?,
        })),
        "InstallObject" => Ok(PveScenarioAction::InstallObject(PveInstallObjectAction {
            installer_id: required_installer(row, "InstallObject")?,
            prefab_type: required_prefab(row, "InstallObject")?,
            position_x: required(row.position_x, "InstallObject", "position_x")?,
            position_z: required(row.position_z, "InstallObject", "position_z")?,
            max_hp: row.max_hp,
        })),
        "SetSpawner" => Ok(PveScenarioAction::SetSpawner(PveSetSpawnerAction {
            installer_id: required_installer(row, "SetSpawner")?,
            count: required(row.count, "SetSpawner", "count")?,
            prefab_type: row
                .prefab_type
                .as_deref()
                .map(parse_prefab_type)
                .transpose()?,
            interval_seconds: row.interval_seconds,
        })),
        "PullPlayerUnits" => Ok(PveScenarioAction::PullPlayerUnits(
            PvePullPlayerUnitsAction {
                installer_id: row.installer_id.clone(),
            },
        )),
        "PlayBgm" => Ok(PveScenarioAction::SetBgm(PveSetBgmAction {
            bgm_key: row.bgm_key.clone(),
        })),
        other => Err(PveScenarioConversionError::UnknownActionType(
            other.to_owned(),
        )),
    }
}

fn parse_prefab_type(name: &str) -> Result<PrefabType, PveScenarioConversionError> {
    PrefabType::value_of(name).ok_or_else(|| PveScenarioConversionError::UnknownEnumConstant {
        enum_name: "PrefabType",
        value: name.to_owned(),
    })
}

fn parse_master(name: &str) -> Result<Master, PveScenarioConversionError> {
    match name {
        "LeftPlayer" => Ok(Master::LeftPlayer),
        "RightPlayer" => Ok(Master::RightPlayer),
        "None" => Ok(Master::None),
        _ => Err(PveScenarioConversionError::UnknownEnumConstant {
            enum_name: "Master",
            value: name.to_owned(),
        }),
    }
}

fn parse_win_condition(name: &str) -> Result<PveWinCondition, PveScenarioConversionError> {
    PveWinCondition::value_of(name).ok_or_else(|| PveScenarioConversionError::UnknownEnumConstant {
        enum_name: "PveWinCondition",
        value: name.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installer(id: &str) -> PveInstallerRow {
        PveInstallerRow {
            installer_id: id.to_owned(),
            prefab_type: "ZapMouse".to_owned(),
            master: "RightPlayer".to_owned(),
            position_x: 3,
            position_y: 0,
            position_z: -4,
            max_hp: Some(500),
        }
    }

    fn action(action_type: &str) -> PveActionRow {
        PveActionRow {
            action_type: action_type.to_owned(),
            installer_id: Some("boss".to_owned()),
            prefab_type: Some("ZapMouse".to_owned()),
            count: Some(2),
            interval_seconds: Some(1.5),
            position_x: Some(1),
            position_z: Some(2),
            max_hp: None,
            bgm_key: None,
        }
    }

    #[test]
    fn no_installer_row_means_no_scenario() {
        assert_eq!(build_scenario(&PveScenarioRows::default()), Ok(None));
    }

    #[test]
    fn survive_scenario_with_no_installers_loads() {
        let rows = PveScenarioRows {
            rules: Some(PveRulesRow {
                win_condition: "Survive".to_owned(),
                survive_seconds: Some(90),
            }),
            ..Default::default()
        };

        let scenario = build_scenario(&rows).unwrap().unwrap();

        assert!(scenario.installers.is_empty());
        assert!(scenario.objective_installer_ids.is_empty());
        assert_eq!(scenario.rules.win_condition, PveWinCondition::Survive);
    }

    #[test]
    fn scenario_with_no_installers_loads_when_an_objective_is_installed_later() {
        let rows = PveScenarioRows {
            objectives: vec!["gate_a".to_owned()],
            ..Default::default()
        };

        let scenario = build_scenario(&rows).unwrap().unwrap();

        assert!(scenario.installers.is_empty());
        assert_eq!(scenario.objective_installer_ids, vec!["gate_a".to_owned()]);
    }

    #[test]
    fn destroy_objectives_scenario_with_no_installer_and_no_objective_still_fails_to_load() {
        let rows = PveScenarioRows {
            rules: Some(PveRulesRow {
                win_condition: "DestroyObjectives".to_owned(),
                survive_seconds: None,
            }),
            ..Default::default()
        };

        assert_eq!(build_scenario(&rows), Ok(None));
    }

    #[test]
    fn maps_play_bgm_rows_with_and_without_bgm_key() {
        let mut with_key = action("PlayBgm");
        with_key.bgm_key = Some("boss_battle".to_owned());
        let without_key = action("PlayBgm");

        assert_eq!(
            to_action(&with_key),
            Ok(PveScenarioAction::SetBgm(PveSetBgmAction {
                bgm_key: Some("boss_battle".to_owned()),
            }))
        );
        assert_eq!(
            to_action(&without_key),
            Ok(PveScenarioAction::SetBgm(PveSetBgmAction { bgm_key: None }))
        );
    }

    #[test]
    fn maps_a_pull_player_units_row_to_its_destination_installer() {
        let mut row = action("PullPlayerUnits");
        row.installer_id = Some("corrupted".to_owned());

        assert_eq!(
            to_action(&row),
            Ok(PveScenarioAction::PullPlayerUnits(
                PvePullPlayerUnitsAction {
                    installer_id: Some("corrupted".to_owned()),
                }
            ))
        );
    }

    #[test]
    fn rows_become_a_scenario_with_default_rules() {
        let rows = PveScenarioRows {
            objectives: vec!["boss".to_owned()],
            installers: vec![installer("boss")],
            events: vec![PveEventRow {
                event_id: "e1".to_owned(),
                trigger_type: "SecondsGte".to_owned(),
                trigger_value: 5,
                target_installer_id: None,
                speaker_installer_id: Some("boss".to_owned()),
                message_key: Some("k".to_owned()),
                lines: vec!["hi".to_owned()],
                actions: vec![action("SpawnWave"), action("InstallObject"), {
                    let mut set_spawner = action("SetSpawner");
                    set_spawner.prefab_type = None;
                    set_spawner
                }],
            }],
            rules: None,
            shields: vec![PveShieldRow {
                installer_id: "boss".to_owned(),
                source_installer_id: "pylon".to_owned(),
            }],
        };

        let scenario = build_scenario(&rows).unwrap().unwrap();

        assert_eq!(scenario.rules, PveScenarioRules::default_rules());
        assert_eq!(scenario.objective_installer_ids, vec!["boss".to_owned()]);
        let installer = &scenario.installers[0];
        assert_eq!(installer.master, Master::RightPlayer);
        assert_eq!(installer.position, Vector3::new(3.0, 0.0, -4.0));
        assert_eq!(installer.max_hp, Some(500));
        let event = &scenario.events[0];
        assert_eq!(event.trigger_type, PveTriggerType::SecondsGte);
        assert_eq!(event.actions.len(), 3);
        assert_eq!(
            event.actions[0],
            PveScenarioAction::SpawnWave(PveSpawnWaveAction {
                prefab_type: PrefabType::ZapMouse,
                count: 2,
                position_x: 1,
                position_z: 2,
            })
        );
        match &event.actions[2] {
            PveScenarioAction::SetSpawner(set_spawner) => {
                assert_eq!(set_spawner.prefab_type, None);
                assert_eq!(set_spawner.interval_seconds, Some(1.5));
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(scenario.shields.len(), 1);
    }

    #[test]
    fn survive_rule_row_is_read() {
        let rows = PveScenarioRows {
            installers: vec![installer("a")],
            rules: Some(PveRulesRow {
                win_condition: "Survive".to_owned(),
                survive_seconds: Some(90),
            }),
            ..Default::default()
        };
        let scenario = build_scenario(&rows).unwrap().unwrap();
        assert_eq!(scenario.rules.win_condition, PveWinCondition::Survive);
        assert_eq!(scenario.rules.survive_seconds, Some(90));
    }

    #[test]
    fn unknown_names_fail_like_java_value_of() {
        let mut bad_prefab = installer("a");
        bad_prefab.prefab_type = "Nope".to_owned();
        let rows = PveScenarioRows {
            installers: vec![bad_prefab],
            ..Default::default()
        };
        assert!(matches!(
            build_scenario(&rows),
            Err(PveScenarioConversionError::UnknownEnumConstant {
                enum_name: "PrefabType",
                ..
            })
        ));

        let rows = PveScenarioRows {
            installers: vec![installer("a")],
            events: vec![PveEventRow {
                event_id: "e".to_owned(),
                trigger_type: "SecondsGte".to_owned(),
                trigger_value: 0,
                target_installer_id: None,
                speaker_installer_id: None,
                message_key: None,
                lines: vec![],
                actions: vec![action("Explode")],
            }],
            ..Default::default()
        };
        assert_eq!(
            build_scenario(&rows),
            Err(PveScenarioConversionError::UnknownActionType(
                "Explode".to_owned()
            ))
        );
    }

    #[test]
    fn null_unboxed_column_fails() {
        let mut spawn_wave = action("SpawnWave");
        spawn_wave.count = None;
        let rows = PveScenarioRows {
            installers: vec![installer("a")],
            events: vec![PveEventRow {
                event_id: "e".to_owned(),
                trigger_type: "FrameNumGte".to_owned(),
                trigger_value: 0,
                target_installer_id: None,
                speaker_installer_id: None,
                message_key: None,
                lines: vec![],
                actions: vec![spawn_wave],
            }],
            ..Default::default()
        };
        assert!(matches!(
            build_scenario(&rows),
            Err(PveScenarioConversionError::MissingColumn {
                column: "count",
                ..
            })
        ));
    }
}
