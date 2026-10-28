use ac_data::DataResult;
use ac_data::game::lockstep_snapshot::fixed_raw;
use ac_data::game::pve_scenario_repository::{PveScenario, PveScenarioAction};
use serde_json::{Value, json};

pub fn snapshot(id: i64, scenario: &PveScenario) -> DataResult<Value> {
    let installers: Vec<Value> = scenario.installers.iter().map(|row| json!({
        "installerId":row.installer_id,"prefabType":row.prefab_type,"master":row.master,
        "positionX":row.position_x,"positionY":row.position_y,"positionZ":row.position_z,"maxHp":row.max_hp
    })).collect();
    let events = scenario.events.iter().map(|row| {
        let actions = row.actions.iter().map(action).collect::<DataResult<Vec<_>>>()?;
        Ok(json!({"eventId":row.event_id,"triggerType":row.trigger_type,"triggerValue":row.trigger_value,
            "targetInstallerId":row.target_installer_id,"speakerInstallerId":row.speaker_installer_id,
            "messageKey":row.message_key,"lines":row.lines,"actions":actions}))
    }).collect::<DataResult<Vec<_>>>()?;
    let shields: Vec<Value> = scenario.shields.iter().map(|row| json!({"installerId":row.installer_id,"sourceInstallerId":row.source_installer_id})).collect();
    Ok(
        json!({"scenarioId":id,"objectives":scenario.objectives,"installers":installers,"events":events,"shields":shields,
        "rules":{"winCondition":scenario.rules.win_condition,"surviveSeconds":scenario.rules.survive_seconds}}),
    )
}

fn action(row: &PveScenarioAction) -> DataResult<Value> {
    Ok(match row {
        PveScenarioAction::SpawnWave {
            prefab_type,
            count,
            position_x,
            position_z,
        } => {
            json!({"actionType":"SpawnWave","prefabType":prefab_type,"count":count,"positionX":position_x,"positionZ":position_z})
        }
        PveScenarioAction::InstallObject {
            installer_id,
            prefab_type,
            position_x,
            position_z,
            max_hp,
        } => {
            json!({"actionType":"InstallObject","installerId":installer_id,"prefabType":prefab_type,"positionX":position_x,"positionZ":position_z,"maxHp":max_hp})
        }
        PveScenarioAction::SetSpawner {
            installer_id,
            count,
            prefab_type,
            interval_seconds,
        } => {
            json!({"actionType":"SetSpawner","installerId":installer_id,"count":count,"prefabType":prefab_type,
                "intervalRaw":interval_seconds.map(|value| fixed_raw(f64::from(value))).transpose()?})
        }
        PveScenarioAction::PlayBgm { bgm_key } => json!({"actionType":"PlayBgm","bgmKey":bgm_key}),
        PveScenarioAction::PullPlayerUnits { installer_id } => {
            json!({"actionType":"PullPlayerUnits","installerId":installer_id})
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_data::game::pve_scenario_repository::*;
    #[test]
    fn lockstep_pve_preserves_order_nullable_actions_and_fixed_intervals() {
        let scenario = PveScenario {
            objectives: vec!["b".into(), "a".into()],
            installers: vec![PveInstallObject {
                installer_id: "b".into(),
                prefab_type: "Wall".into(),
                master: "None".into(),
                position_x: 1,
                position_y: 2,
                position_z: 3,
                max_hp: Some(42),
            }],
            events: vec![PveScenarioEvent {
                event_id: "intro".into(),
                trigger_type: "FrameNumGte".into(),
                trigger_value: 0,
                target_installer_id: None,
                speaker_installer_id: Some("b".into()),
                message_key: Some("intro".into()),
                lines: vec!["first".into(), "second".into()],
                actions: vec![
                    PveScenarioAction::SpawnWave {
                        prefab_type: "FireShot".into(),
                        count: Some(2),
                        position_x: None,
                        position_z: Some(3),
                    },
                    PveScenarioAction::InstallObject {
                        installer_id: Some("a".into()),
                        prefab_type: "Wall".into(),
                        position_x: Some(4),
                        position_z: Some(5),
                        max_hp: Some(50),
                    },
                    PveScenarioAction::SetSpawner {
                        installer_id: Some("b".into()),
                        count: Some(3),
                        prefab_type: None,
                        interval_seconds: Some(1.25),
                    },
                    PveScenarioAction::PlayBgm { bgm_key: None },
                    PveScenarioAction::PullPlayerUnits {
                        installer_id: Some("b".into()),
                    },
                ],
            }],
            rules: PveScenarioRules {
                win_condition: "Survive".into(),
                survive_seconds: Some(30),
            },
            shields: vec![PveShield {
                installer_id: "b".into(),
                source_installer_id: "a".into(),
            }],
        };
        let value = snapshot(5, &scenario).unwrap();
        assert_eq!(value["scenarioId"], 5);
        assert_eq!(value["objectives"], json!(["b", "a"]));
        assert_eq!(value["installers"][0]["maxHp"], 42);
        assert_eq!(value["events"][0]["lines"], json!(["first", "second"]));
        let actions = &value["events"][0]["actions"];
        assert_eq!(actions[0]["actionType"], "SpawnWave");
        assert!(actions[0]["positionX"].is_null());
        assert_eq!(actions[1]["maxHp"], 50);
        assert_eq!(actions[2]["intervalRaw"].as_i64(), Some(5_368_709_120));
        assert_eq!(actions[3]["actionType"], "PlayBgm");
        assert!(actions[3]["bgmKey"].is_null());
        assert_eq!(actions[4]["installerId"], "b");
        assert_eq!(value["rules"]["surviveSeconds"], 30);
        assert_eq!(value["shields"][0]["sourceInstallerId"], "a");
        assert!(
            action(&PveScenarioAction::SetSpawner {
                installer_id: None,
                count: None,
                prefab_type: None,
                interval_seconds: Some(f32::INFINITY)
            })
            .is_err()
        );
    }
}
