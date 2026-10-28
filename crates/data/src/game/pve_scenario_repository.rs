//! Scenario loading. Enum-valued columns (prefab type, master, trigger type, win condition, map
//! type) come back as the stored strings; the caller parses them into simulation types. The
//! `action_type` column is the exception because it decides which row shape applies, so it is
//! parsed here and an unknown value is an error, as in Java.

use sqlx::{PgConnection, PgExecutor, PgPool, Row, postgres::PgRow};

use crate::error::{DataError, DataResult};

#[derive(Debug, Clone, PartialEq)]
pub struct PveInstallObject {
    pub installer_id: String,
    pub prefab_type: String,
    pub master: String,
    pub position_x: i32,
    pub position_y: i32,
    pub position_z: i32,
    pub max_hp: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PveScenarioAction {
    SpawnWave {
        prefab_type: String,
        count: Option<i32>,
        position_x: Option<i32>,
        position_z: Option<i32>,
    },
    InstallObject {
        installer_id: Option<String>,
        prefab_type: String,
        position_x: Option<i32>,
        position_z: Option<i32>,
        max_hp: Option<i32>,
    },
    SetSpawner {
        installer_id: Option<String>,
        count: Option<i32>,
        prefab_type: Option<String>,
        interval_seconds: Option<f32>,
    },
    /// `bgm_key` is `None` for the battle scene's default track.
    PlayBgm {
        bgm_key: Option<String>,
    },
    PullPlayerUnits {
        installer_id: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PveScenarioEvent {
    pub event_id: String,
    pub trigger_type: String,
    pub trigger_value: i32,
    pub target_installer_id: Option<String>,
    pub speaker_installer_id: Option<String>,
    pub message_key: Option<String>,
    pub lines: Vec<String>,
    pub actions: Vec<PveScenarioAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PveScenarioRules {
    pub win_condition: String,
    pub survive_seconds: Option<i32>,
}

impl PveScenarioRules {
    /// The default when a scenario has no rules row: DestroyObjectives.
    pub fn default_rules() -> Self {
        Self {
            win_condition: "DestroyObjectives".to_string(),
            survive_seconds: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PveShield {
    pub installer_id: String,
    pub source_installer_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PveScenario {
    pub objectives: Vec<String>,
    pub installers: Vec<PveInstallObject>,
    pub events: Vec<PveScenarioEvent>,
    pub rules: PveScenarioRules,
    pub shields: Vec<PveShield>,
}

/// The map of the stage the scenario belongs to (`stages.map_type`); `None` when it belongs to
/// none. scenarios -> stages: stage_id is nullable, so the inner join returns no row for a
/// scenario that belongs to no stage.
pub async fn find_map_type<'e>(
    pool: impl PgExecutor<'e>,
    scenario_id: i64,
) -> DataResult<Option<String>> {
    let map_type: Option<String> = sqlx::query_scalar(
        "SELECT st.map_type FROM scenarios s JOIN stages st ON st.id = s.stage_id \
         WHERE s.id = $1",
    )
    .bind(scenario_id)
    .fetch_optional(pool)
    .await?;
    Ok(map_type)
}

/// A scenario may start with no structure: a Survive scenario only has to outlast the timer, and a
/// scenario with objectives installs them later through InstallObject. With no installer, no
/// objective and no Survive rule, the id is treated as unknown and this returns `None`, like
/// Java.
pub async fn find_by_id(pool: &PgPool, scenario_id: i64) -> DataResult<Option<PveScenario>> {
    let mut connection = pool.acquire().await?;
    find_by_id_on(&mut connection, scenario_id).await
}

pub async fn find_by_id_on(
    db: &mut PgConnection,
    scenario_id: i64,
) -> DataResult<Option<PveScenario>> {
    let installers = find_installers(db, scenario_id).await?;
    let objectives = find_objectives(db, scenario_id).await?;
    let rules = find_rules(db, scenario_id).await?;
    if installers.is_empty() && objectives.is_empty() && rules.win_condition != "Survive" {
        return Ok(None);
    }
    Ok(Some(PveScenario {
        objectives,
        installers,
        events: find_events(db, scenario_id).await?,
        rules,
        shields: find_shields(db, scenario_id).await?,
    }))
}

async fn find_objectives(db: &mut PgConnection, scenario_id: i64) -> DataResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT installer_id FROM pve_scenario_objectives WHERE scenario_id = $1 \
         ORDER BY sort_order",
    )
    .bind(scenario_id)
    .fetch_all(&mut *db)
    .await?)
}

async fn find_installers(
    db: &mut PgConnection,
    scenario_id: i64,
) -> DataResult<Vec<PveInstallObject>> {
    let rows = sqlx::query(
        "SELECT installer_id, prefab_type, master, position_x, position_y, position_z, max_hp \
         FROM pve_scenario_installers WHERE scenario_id = $1 ORDER BY sort_order",
    )
    .bind(scenario_id)
    .fetch_all(&mut *db)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(PveInstallObject {
                installer_id: row.try_get("installer_id")?,
                prefab_type: row.try_get("prefab_type")?,
                master: row.try_get("master")?,
                position_x: row.try_get("position_x")?,
                position_y: row.try_get("position_y")?,
                position_z: row.try_get("position_z")?,
                max_hp: row.try_get("max_hp")?,
            })
        })
        .collect::<Result<_, sqlx::Error>>()
        .map_err(Into::into)
}

async fn find_events(db: &mut PgConnection, scenario_id: i64) -> DataResult<Vec<PveScenarioEvent>> {
    let rows = sqlx::query(
        "SELECT id, event_id, trigger_type, trigger_value, target_installer_id, \
                speaker_installer_id, message_key \
         FROM pve_scenario_events WHERE scenario_id = $1 ORDER BY sort_order",
    )
    .bind(scenario_id)
    .fetch_all(&mut *db)
    .await?;

    let mut events = Vec::with_capacity(rows.len());
    for row in &rows {
        let row_id: i64 = row.try_get("id")?;
        events.push(PveScenarioEvent {
            event_id: row.try_get("event_id")?,
            trigger_type: row.try_get("trigger_type")?,
            trigger_value: row.try_get("trigger_value")?,
            target_installer_id: row.try_get("target_installer_id")?,
            speaker_installer_id: row.try_get("speaker_installer_id")?,
            message_key: row.try_get("message_key")?,
            lines: find_event_lines(db, row_id).await?,
            actions: find_event_actions(db, row_id).await?,
        });
    }
    Ok(events)
}

async fn find_event_lines(db: &mut PgConnection, event_row_id: i64) -> DataResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT line_text FROM pve_scenario_event_lines WHERE event_row_id = $1 \
         ORDER BY line_order",
    )
    .bind(event_row_id)
    .fetch_all(&mut *db)
    .await?)
}

async fn find_event_actions(
    db: &mut PgConnection,
    event_row_id: i64,
) -> DataResult<Vec<PveScenarioAction>> {
    let rows = sqlx::query(
        "SELECT action_type, installer_id, prefab_type, count, interval_seconds, \
                position_x, position_z, max_hp, bgm_key \
         FROM pve_scenario_event_actions WHERE event_row_id = $1 ORDER BY action_order",
    )
    .bind(event_row_id)
    .fetch_all(&mut *db)
    .await?;
    rows.iter().map(to_action).collect()
}

fn to_action(row: &PgRow) -> DataResult<PveScenarioAction> {
    let action_type: String = row.try_get("action_type")?;
    let prefab_type: Option<String> = row.try_get("prefab_type")?;
    // Java parses prefab_type with PrefabType.valueOf, which throws on null for the first two.
    let require_prefab = |prefab: Option<String>| {
        prefab.ok_or_else(|| {
            DataError::InvalidArgument(format!("prefab_type is null for action {action_type}"))
        })
    };
    Ok(match action_type.as_str() {
        "SpawnWave" => PveScenarioAction::SpawnWave {
            prefab_type: require_prefab(prefab_type)?,
            count: row.try_get("count")?,
            position_x: row.try_get("position_x")?,
            position_z: row.try_get("position_z")?,
        },
        "InstallObject" => PveScenarioAction::InstallObject {
            installer_id: row.try_get("installer_id")?,
            prefab_type: require_prefab(prefab_type)?,
            position_x: row.try_get("position_x")?,
            position_z: row.try_get("position_z")?,
            max_hp: row.try_get("max_hp")?,
        },
        "SetSpawner" => PveScenarioAction::SetSpawner {
            installer_id: row.try_get("installer_id")?,
            count: row.try_get("count")?,
            prefab_type,
            interval_seconds: row.try_get("interval_seconds")?,
        },
        "PullPlayerUnits" => PveScenarioAction::PullPlayerUnits {
            installer_id: row.try_get("installer_id")?,
        },
        "PlayBgm" => PveScenarioAction::PlayBgm {
            bgm_key: row.try_get("bgm_key")?,
        },
        other => {
            return Err(DataError::InvalidArgument(format!(
                "Unknown action_type: {other}"
            )));
        }
    })
}

async fn find_shields(db: &mut PgConnection, scenario_id: i64) -> DataResult<Vec<PveShield>> {
    let rows = sqlx::query(
        "SELECT installer_id, source_installer_id FROM pve_scenario_shields \
         WHERE scenario_id = $1 ORDER BY installer_id, source_installer_id",
    )
    .bind(scenario_id)
    .fetch_all(&mut *db)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(PveShield {
                installer_id: row.try_get("installer_id")?,
                source_installer_id: row.try_get("source_installer_id")?,
            })
        })
        .collect::<Result<_, sqlx::Error>>()
        .map_err(Into::into)
}

async fn find_rules(db: &mut PgConnection, scenario_id: i64) -> DataResult<PveScenarioRules> {
    let row = sqlx::query(
        "SELECT win_condition, survive_seconds FROM pve_scenario_rules WHERE scenario_id = $1",
    )
    .bind(scenario_id)
    .fetch_optional(&mut *db)
    .await?;
    Ok(match row {
        Some(row) => PveScenarioRules {
            win_condition: row.try_get("win_condition")?,
            survive_seconds: row.try_get("survive_seconds")?,
        },
        None => PveScenarioRules::default_rules(),
    })
}
