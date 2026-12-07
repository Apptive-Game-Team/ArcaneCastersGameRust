use super::*;
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::magic::parser::database_magic_parser::{MagicCatalog, MagicCatalogError};
use ac_sim::game::domain::parameters::MapParameterSource;
use ac_sim::game::dto::magic_info_dto::MagicInfoDto;
use std::cell::Cell;

struct Catalog;
impl MagicCatalog for Catalog {
    fn get_all_magic(&self) -> Vec<MagicInfoDto> {
        HELL.into_iter()
            .chain(NATURE)
            .chain(["meteor_shower", "tornado_strike"])
            .enumerate()
            .map(|(id, name)| MagicInfoDto {
                id: Some(id as i64 + 1),
                name: Some(name.to_string()),
                element: None,
            })
            .collect()
    }
    fn find_user_magic_ids(&self, _: i64) -> Result<HashSet<i64>, MagicCatalogError> {
        panic!("tutorial must not load ownership");
    }
}

fn setup() -> BattleSetup {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/tutorial-parameters.json"
    ))
    .unwrap();
    let mut source = MapParameterSource::new();
    for (key, value) in fixture["parameters"].as_object().unwrap() {
        let (object, parameter) = key.split_once('.').unwrap();
        source.insert(object, parameter, value.as_f64().unwrap());
    }
    let parser = Arc::new(DatabaseMagicParser::new(
        Arc::new(Catalog),
        Arc::new(MagicRegistry::standard()),
    ));
    let magics = parser
        .get_all_magics()
        .into_iter()
        .map(|m| (m.name.clone(), m))
        .collect();
    BattleSetup {
        parameters: Parameters::new(Arc::new(source)),
        prefabs: Arc::new(PrefabProvider::standard()),
        magics,
        parser,
        limits: TutorialProperties {
            max_battles: 8,
            max_objects: 256,
            lifetime: Duration::from_secs(1200),
        },
    }
}

fn create(faction: &str) -> (TutorialBattle, Rc<Cell<Duration>>) {
    let clock = Rc::new(Cell::new(Duration::ZERO));
    let time = clock.clone();
    (
        TutorialBattle::new(
            "tutorial-test".into(),
            7,
            faction.into(),
            setup(),
            Box::new(move || time.get()),
        ),
        clock,
    )
}
fn cast(battle: &mut TutorialBattle, name: &str, x: f32, z: f32) -> Result<(), TutorialError> {
    battle.command(Command {
        command_id: Some(uuid::Uuid::new_v4().to_string()),
        revision: battle.revision,
        action: Some("CAST".into()),
        magic: Some(name.into()),
        position: Some(ac_protocol::common::Vector3 { x, y: 0.0, z }),
    })
}
fn tick(battle: &mut TutorialBattle, clock: &Cell<Duration>) -> State {
    clock.set(clock.get() + TICK);
    battle.state(i32::MAX).unwrap()
}

#[test]
fn both_factions_clear_every_stage_with_production_combat() {
    for faction in ["HELL", "NATURE"] {
        let (mut battle, clock) = create(faction);
        let mut visited = Vec::new();
        for (step, stage) in STAGES
            .iter()
            .enumerate()
            .filter(|(step, _)| *step != if faction == "HELL" { 2 } else { 1 })
        {
            assert_eq!(&battle.state(0).unwrap().stage, stage);
            visited.push(*stage);
            let mut last_wave = -1;
            for elapsed in 0..2200 {
                let state = battle.state(i32::MAX).unwrap();
                if state.status != "RUNNING" {
                    break;
                }
                let name = state.recommended.as_deref().unwrap_or("");
                if step == 4 {
                    if elapsed == 0 {
                        cast(&mut battle, name, 6.0, 5.0).unwrap();
                    } else if name == battle.starters()[1]
                        && elapsed % 60 == 0
                        && state.mana >= battle.parameters.get_value(name, "mana_cost") as i32
                    {
                        cast(&mut battle, name, 5.0, 5.0).unwrap();
                    }
                } else if step == 6 {
                    if state.wave != last_wave {
                        let name = battle.starters()[if state.wave == 1 {
                            2
                        } else if state.wave == 2 {
                            4
                        } else {
                            3
                        }];
                        if state.mana >= battle.parameters.get_value(name, "mana_cost") as i32 {
                            last_wave = state.wave;
                            cast(&mut battle, name, 6.0, 5.0).unwrap();
                        }
                    }
                    if state.wave == 0
                        && elapsed % 80 == 0
                        && state.mana
                            >= battle
                                .parameters
                                .get_value(battle.starters()[1], "mana_cost")
                                as i32
                    {
                        let name = battle.starters()[1];
                        cast(&mut battle, name, 5.0, 5.0).unwrap();
                    }
                    if state.wave == 2
                        && elapsed % 80 == 0
                        && state.mana
                            >= battle
                                .parameters
                                .get_value(battle.starters()[4], "mana_cost")
                                as i32
                    {
                        let name = battle.starters()[4];
                        cast(&mut battle, name, 6.0, 5.0).unwrap();
                    }
                } else if elapsed % (if step == 1 { 10 } else { 80 }) == 0
                    && state.mana >= battle.parameters.get_value(name, "mana_cost") as i32
                {
                    let mut x = match step {
                        1 => 5.8,
                        2 => 7.0,
                        3 | 5 => 6.0,
                        _ => 8.0,
                    };
                    let mut z = 5.0;
                    if step == 1 && name != "meteor_shower" {
                        if let Some(enemy) = state.snapshot.iter().find(|o| {
                            o["master"] == "RightPlayer"
                                && o["prefab"] != "Player"
                                && o["gauges"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .any(|g| g["maxValue"].as_f64().unwrap_or(0.0) > 1.0)
                        }) {
                            x = enemy["x"].as_f64().unwrap() as f32;
                            z = enemy["z"].as_f64().unwrap() as f32;
                        }
                    }
                    cast(&mut battle, name, x, z).unwrap();
                }
                tick(&mut battle, &clock);
            }
            let end = battle.state(0).unwrap();
            assert_eq!(
                end.status,
                if step == 6 { "COMPLETED" } else { "CLEARED" },
                "{faction} {stage} snapshot={:?}",
                end.snapshot
            );
            if step < 6 {
                battle
                    .command(Command {
                        command_id: Some(uuid::Uuid::new_v4().to_string()),
                        revision: end.revision,
                        action: Some("NEXT".into()),
                        ..Default::default()
                    })
                    .unwrap();
            }
        }
        assert_eq!(visited.len(), 6);
        assert!(!visited.contains(&if faction == "HELL" {
            "tornado"
        } else {
            "meteor"
        }));
    }
}

#[test]
fn faction_trial_progression_permissions_and_retry_keep_stage_identifiers() {
    for (faction, trial, spell, forbidden) in [
        ("HELL", 1, "meteor_shower", "tornado_strike"),
        ("NATURE", 2, "tornado_strike", "meteor_shower"),
    ] {
        let (mut battle, _) = create(faction);
        battle.status = "CLEARED";
        let next = |battle: &mut TutorialBattle, action: &str| {
            battle
                .command(Command {
                    command_id: Some(uuid::Uuid::new_v4().to_string()),
                    revision: battle.revision,
                    action: Some(action.into()),
                    ..Default::default()
                })
                .unwrap();
        };
        next(&mut battle, "NEXT");
        assert_eq!(battle.stage, trial);
        assert_eq!(battle.allowed(), vec![spell]);
        assert_eq!(
            cast(&mut battle, forbidden, 7.0, 5.0).unwrap_err().status,
            StatusCode::BAD_REQUEST
        );
        battle.fail();
        next(&mut battle, "RETRY");
        assert_eq!(battle.state(0).unwrap().stage, STAGES[trial]);
        assert_eq!(battle.allowed(), vec![spell]);
        battle.status = "CLEARED";
        next(&mut battle, "NEXT");
        assert_eq!(battle.state(0).unwrap().stage, "anti_air");
    }
}

#[test]
fn meteor_lesson_clears_with_one_cast_for_each_faction() {
    for faction in ["HELL", "NATURE"] {
        let (mut battle, clock) = create(faction);
        battle.stage = 1;
        battle.reset();
        cast(&mut battle, "meteor_shower", 8.0, 5.0).unwrap();

        for _ in 0..30 {
            if tick(&mut battle, &clock).status == "CLEARED" {
                break;
            }
        }
        assert_eq!(battle.state(0).unwrap().status, "CLEARED", "{faction}");
        assert_eq!(battle.cast_count, 1);
    }
}

#[test]
fn empty_shots_illegal_spells_positions_and_mana() {
    let (mut battle, clock) = create("HELL");
    cast(&mut battle, "fire_shot", 8.0, 1.0).unwrap();
    for _ in 0..30 {
        tick(&mut battle, &clock);
    }
    assert_eq!(battle.state(0).unwrap().status, "RUNNING");
    for (name, x, z) in [
        ("meteor_shower", 8.0, 5.0),
        ("fire_shot", f32::NAN, 5.0),
        ("fire_shot", 19.0, 5.0),
    ] {
        assert_eq!(
            cast(&mut battle, name, x, z).unwrap_err().status,
            StatusCode::BAD_REQUEST
        );
    }
    battle.stage = 3;
    battle.reset();
    assert_eq!(
        cast(&mut battle, "rock_mage", 18.0, 5.0)
            .unwrap_err()
            .message,
        "Target is out of range"
    );
    let (mut battle, _) = create("HELL");
    for _ in 0..12 {
        cast(&mut battle, "fire_shot", 8.0, 1.0).unwrap();
    }
    assert_eq!(battle.state(0).unwrap().mana, 0);
    assert_eq!(
        cast(&mut battle, "fire_shot", 8.0, 1.0)
            .unwrap_err()
            .message,
        "Insufficient mana"
    );
}

#[test]
fn duplicate_commands_do_not_spend_twice_or_skip_steps() {
    let (mut battle, _) = create("HELL");
    let command = Command {
        command_id: Some("cast".into()),
        revision: 0,
        action: Some("CAST".into()),
        magic: Some("fire_shot".into()),
        position: Some(ac_protocol::common::Vector3 {
            x: 8.0,
            y: 0.0,
            z: 1.0,
        }),
    };
    battle.command(command.clone()).unwrap();
    let mana = battle.state(0).unwrap().mana;
    battle.command(command.clone()).unwrap();
    assert_eq!(battle.state(0).unwrap().mana, mana);
    let mut changed = command;
    changed.position.as_mut().unwrap().z = 2.0;
    assert_eq!(
        battle.command(changed).unwrap_err().status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        battle
            .command(Command {
                command_id: Some("next".into()),
                action: Some("NEXT".into()),
                ..Default::default()
            })
            .unwrap_err()
            .status,
        StatusCode::CONFLICT
    );
}

#[test]
fn polling_does_not_advance_time_and_capture_has_independent_frame_and_tick() {
    let (mut battle, clock) = create("HELL");
    assert_eq!(battle.state(0).unwrap().tick_rate, 20);
    clock.set(Duration::from_secs(60));
    assert_eq!(battle.state(0).unwrap().tick, 0);
    cast(&mut battle, "fire_shot", 8.0, 1.0).unwrap();
    for _ in 0..100 {
        assert_eq!(battle.state(0).unwrap().tick, 0);
    }
    tick(&mut battle, &clock);
    cast(&mut battle, "fire_shot", 8.0, 1.0).unwrap();
    let captured = battle.state(0).unwrap();
    assert_eq!(captured.tick, 1);
    assert_eq!(captured.last_frame, 4);
    assert_eq!(
        captured
            .frames
            .iter()
            .map(|f| f["tick"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        [0, 0, 1, 1]
    );
    let mana = captured.mana;
    for _ in 0..20 {
        tick(&mut battle, &clock);
    }
    assert_eq!(battle.state(0).unwrap().mana, mana + 4);
    clock.set(clock.get() + Duration::from_secs(60));
    assert_eq!(battle.state(0).unwrap().tick, 31);
}

#[test]
fn a_late_cast_after_clear_returns_conflict_without_spending() {
    let (mut battle, clock) = create("HELL");
    cast(&mut battle, "fire_shot", 8.0, 5.0).unwrap();
    for _ in 0..100 {
        if tick(&mut battle, &clock).status != "RUNNING" {
            break;
        }
    }
    let state = battle.state(0).unwrap();
    assert_eq!(state.status, "CLEARED");
    assert_eq!(
        cast(&mut battle, "fire_shot", 8.0, 5.0).unwrap_err().status,
        StatusCode::CONFLICT
    );
    assert_eq!(battle.state(0).unwrap().mana, state.mana);
}

#[test]
fn retry_resets_the_current_stage_and_pauses_until_the_first_cast() {
    let (mut battle, clock) = create("HELL");
    cast(&mut battle, "fire_shot", 8.0, 1.0).unwrap();
    for _ in 0..2401 {
        if tick(&mut battle, &clock).status != "RUNNING" {
            break;
        }
    }
    assert_eq!(battle.state(0).unwrap().status, "FAILED");
    battle
        .command(Command {
            command_id: Some("retry".into()),
            action: Some("RETRY".into()),
            ..Default::default()
        })
        .unwrap();
    let fresh = battle.state(0).unwrap();
    assert_eq!(
        (fresh.stage.as_str(), fresh.revision, fresh.mana, fresh.tick),
        ("shot", 1, 120, 0)
    );
    for _ in 0..100 {
        tick(&mut battle, &clock);
    }
    assert_eq!(battle.state(0).unwrap().remaining_seconds, 120);
    battle.close();
    assert_eq!(battle.state(0).unwrap_err().status, StatusCode::GONE);
}
