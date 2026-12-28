//! `ProductionPreviewRecorderTest` and the offline determinism check of the preview capture.
//!
//! The inputs are the Java test's fixture values (`RemainingMagicPreviewTest.fixtureValue` over
//! every object and parameter key), exported once from the Java test into
//! `tools/parity/fixtures/preview-inputs.json`.

use std::collections::BTreeMap;
use std::sync::Arc;

use ac_game_server::preview::preview_capture::PreviewClip;
use ac_game_server::preview::preview_properties::PreviewProperties;
use ac_game_server::preview::preview_recorder::PreviewRecorder;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::magic::magic::BoundMagic;
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;

use ac_sim::game::dto::Effect;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/parity/fixtures");

fn inputs() -> BTreeMap<String, f64> {
    let text = std::fs::read_to_string(format!("{FIXTURES}/preview-inputs.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn magics() -> BTreeMap<String, Arc<BoundMagic>> {
    let registry = MagicRegistry::standard();
    let names = std::fs::read_to_string(format!("{FIXTURES}/preview-magics.txt")).unwrap();
    names
        .lines()
        .filter(|name| !name.is_empty())
        .enumerate()
        .map(|(index, name)| {
            let implementation = registry
                .get_bean(name)
                .unwrap_or_else(|| panic!("magic bean {name} is not registered"));
            (
                name.to_string(),
                Arc::new(BoundMagic::new(
                    index as i64 + 1,
                    name,
                    ElementType::None,
                    implementation,
                )),
            )
        })
        .collect()
}

fn recorder() -> PreviewRecorder {
    PreviewRecorder::new(
        Arc::new(PrefabProvider::standard()),
        Arc::new(MagicRegistry::standard()),
        PreviewProperties {
            max_objects: 512,
            max_ticks: 600,
            max_clip_bytes: 4 * 1024 * 1024,
        },
    )
    .with_rng_seed(0)
}

fn created_of_type(clip: &PreviewClip, scenario: usize, prefab: &str) -> usize {
    clip.scenarios[scenario]
        .frames
        .iter()
        .flat_map(|frame| frame.objects.create.iter())
        .filter(|object| format!("{:?}", object.r#type) == prefab)
        .count()
}

#[test]
fn storm_stag_survives_retreat_in_the_wall_free_preview() {
    use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
    use ac_sim::game::dto::Status;
    let mut inputs = inputs();
    for line in include_str!("fixtures/database/parameters.tsv").lines() {
        if let Some(row) = line.strip_prefix("storm_stag\t") {
            let (key, value) = row.split_once('\t').unwrap();
            inputs.insert(format!("storm_stag.{key}"), value.parse().unwrap());
        }
    }
    let clip = recorder().record("storm_stag", &inputs, &magics()).unwrap();
    let frames = &clip.scenarios[0].frames;
    let stag = frames
        .iter()
        .flat_map(|frame| &frame.objects.create)
        .find(|unit| unit.r#type == PrefabType::StormStag)
        .unwrap();
    let updates: Vec<_> = frames
        .iter()
        .flat_map(|frame| &frame.objects.update)
        .filter(|unit| unit.id == stag.id)
        .collect();
    assert!(
        updates
            .iter()
            .any(|unit| unit.effects.contains(&Effect::Panic))
    );
    assert!(updates.iter().all(|unit| unit.status != Status::Destroyed
        && (0.0..=18.0).contains(&unit.position.x)
        && (0.0..=10.0).contains(&unit.position.z)));
}

#[test]
fn current_snapshot_changes_damage_and_swarm_quantity() {
    let recorder = recorder();
    let mut inputs = inputs();
    let magics = magics();
    let before = recorder.record("fire_shot", &inputs, &magics).unwrap();
    inputs.insert("fire_shot.damage".to_string(), 250.0);
    let after = recorder.record("fire_shot", &inputs, &magics).unwrap();
    assert_ne!(after, before);
    assert_eq!(after.scenarios[0].parameters["fire_shot.damage"], 250.0);
    inputs.insert("mini_rock.quantity".to_string(), 4.0);
    let swarm = recorder
        .record("mini_rock_swarm", &inputs, &magics)
        .unwrap();
    assert_eq!(created_of_type(&swarm, 0, "MiniRock"), 4);
}

#[test]
fn preview_reads_combat_values_from_the_owning_object() {
    let recorder = recorder();
    let magics = magics();
    let mut inputs = inputs();
    for (name, key, value, obsolete) in [
        (
            "ember_spirit_swarm",
            "ember_spirit.hp",
            27.0,
            "fire_slime.hp",
        ),
        (
            "magma_spirit",
            "magma_spirit.damage",
            123.0,
            "magma_fist.damage",
        ),
        (
            "firework_tower",
            "firework_tower.attack_range",
            1.8,
            "firework_shell.radius",
        ),
        (
            "rock_blast",
            "rock_blast.damage",
            160.0,
            "rock_explode.damage",
        ),
        (
            "rock_blast",
            "rock_blast.medium_blast_damage",
            375.0,
            "rock_explode.medium_blast_damage",
        ),
    ] {
        inputs.insert(key.into(), value);
        let clip = recorder.record(name, &inputs, &magics).unwrap();
        assert!(
            clip.scenarios
                .iter()
                .any(|s| s.parameters.get(key) == Some(&value)),
            "{key}"
        );
        assert!(
            clip.scenarios
                .iter()
                .all(|s| !s.parameters.contains_key(obsolete)),
            "{obsolete}"
        );
    }
}

#[test]
fn all_production_magic_scenarios_run() {
    let recorder = recorder();
    let inputs = inputs();
    let magics = magics();
    let mut failures = Vec::new();
    let mut scenarios = 0;
    for name in magics.keys() {
        match recorder.record(name, &inputs, &magics) {
            Ok(recording) => {
                scenarios += recording.scenarios.len();
                assert_eq!(recording.version, 2);
                assert_eq!(&recording.magic, name);
                if name == "meteor_shower" {
                    assert_eq!(created_of_type(&recording, 0, "MeteorDrop"), 48);
                }
                for scenario in &recording.scenarios {
                    assert!(!scenario.frames.is_empty());
                }
            }
            Err(failure) => failures.push(format!("{name}: {failure}")),
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(magics.len(), 87);
    assert_eq!(scenarios, 123);
}

#[test]
fn movement_and_lightning_death_previews_do_not_create_fields() {
    let recorder = recorder();
    let inputs = inputs();
    let magics = magics();
    for (name, field) in [
        ("ember_spirit_swarm", "FireField"),
        ("water_slime_swarm", "WaterField"),
        ("sea_serpent", "WaterField"),
        ("tree_golem", "LeafField"),
        ("tide_call", "WaterField"),
        ("thunder_bird_swarm", "ElectricField"),
    ] {
        let recording = recorder.record(name, &inputs, &magics).unwrap();
        for index in 0..recording.scenarios.len() {
            assert_eq!(created_of_type(&recording, index, field), 0, "{name}");
        }
    }
}

#[test]
fn thunder_bird_death_does_not_overcharge_allied_birds() {
    let recording = recorder()
        .record("thunder_bird_swarm", &inputs(), &magics())
        .unwrap();
    let death_fall = recording
        .scenarios
        .iter()
        .find(|clip| clip.id == "death_fall")
        .unwrap();
    for frame in &death_fall.frames {
        assert!(
            frame
                .objects
                .update
                .iter()
                .all(|unit| !unit.effects.contains(&Effect::Overcharge))
        );
        assert!(
            frame
                .objects
                .projectile
                .iter()
                .all(|projectile| projectile.r#type != "ElectricAbsorb")
        );
    }
}

#[test]
fn invalid_intervals_fail_instead_of_entering_unbounded_component_loop() {
    let recorder = recorder();
    let mut inputs = inputs();
    inputs.insert("vine_colony.attack_interval".to_string(), 0.0);
    assert!(recorder.record("vine_colony", &inputs, &magics()).is_err());
}

#[test]
fn an_unknown_magic_has_no_scenario() {
    assert!(
        recorder()
            .record("new_magic", &inputs(), &magics())
            .is_err()
    );
}

#[test]
fn capturing_twice_yields_identical_json() {
    let recorder = recorder();
    let inputs = inputs();
    let magics = magics();
    for name in [
        "fire_shot",
        "mini_rock_swarm",
        "meteor_shower",
        "crater",
        "ember_spirit_swarm",
    ] {
        let first =
            serde_json::to_string(&recorder.record(name, &inputs, &magics).unwrap()).unwrap();
        let second =
            serde_json::to_string(&recorder.record(name, &inputs, &magics).unwrap()).unwrap();
        assert_eq!(
            first, second,
            "{name} is not deterministic with a seeded RNG"
        );
    }
}

#[test]
fn healing_previews_show_the_ally_regaining_hp() {
    use ac_sim::game::dto::frame::gauge_category::GaugeCategory;
    for (name, effect) in [
        ("life_tree", "LifeTreeHeal"),
        ("healing_totem", "HealingTotemHeal"),
    ] {
        let clip = recorder().record(name, &inputs(), &magics()).unwrap();
        let scene = &clip.scenarios[0];
        let ally = scene.fixture_target_ids[0];
        assert!(
            scene
                .frames
                .iter()
                .flat_map(|f| &f.objects.projectile)
                .any(|p| p.r#type == effect),
            "{name} has no heal effect"
        );
        assert!(
            scene
                .frames
                .iter()
                .flat_map(|f| &f.objects.update)
                .any(|u| u.id == ally
                    && u.gauges
                        .iter()
                        .any(|g| g.category == GaugeCategory::Hp && g.value > 100.0)),
            "{name} did not heal"
        );
        if name == "healing_totem" {
            assert!(
                scene
                    .frames
                    .iter()
                    .flat_map(|f| &f.objects.update)
                    .any(|u| u.carrier_id == Some(ally))
            );
        }
    }
}

#[test]
fn ground_attack_previews_show_spearman_and_diving_gargoyle_landing_hits() {
    use ac_sim::game::dto::frame::gauge_category::GaugeCategory;
    let mut inputs = inputs();
    let mut magics = magics();
    for (name, prefab, speed, range, interval, radius) in [
        (
            "electric_spearman",
            "ElectricSpearman",
            1.82,
            0.5,
            0.91,
            0.35,
        ),
        ("stone_gargoyle", "StoneGargoyle", 2.0, 0.6, 1.5, 0.5),
    ] {
        for (key, value) in [
            ("quantity", 1.0),
            ("mass", 1.0),
            ("hp", 240.0),
            ("damage", 50.0),
            ("attack_interval", interval),
            ("attack_range", range),
            ("speed", speed),
            ("radius", radius),
        ] {
            inputs.insert(format!("{name}.{key}"), value);
        }
        let implementation = MagicRegistry::standard().get_bean(name).unwrap();
        magics.insert(
            name.to_string(),
            Arc::new(BoundMagic::new(
                magics.len() as i64 + 1,
                name,
                ElementType::None,
                implementation,
            )),
        );
        let clip = recorder().record(name, &inputs, &magics).unwrap();
        assert_eq!(created_of_type(&clip, 0, prefab), 1);
        if name == "electric_spearman" {
            assert!(
                clip.scenarios
                    .iter()
                    .flat_map(|scene| &scene.frames)
                    .flat_map(|frame| &frame.objects.projectile)
                    .any(|projectile| projectile.r#type == "ElectricSpearmanChain")
            );
        }
        let scene = &clip.scenarios[0];
        let target = scene.fixture_target_ids[0];
        assert!(
            scene
                .frames
                .iter()
                .flat_map(|f| &f.objects.update)
                .any(|u| u.id == target
                    && u.gauges
                        .iter()
                        .any(|g| g.category == GaugeCategory::Hp && g.value < 10000.0)),
            "{name} missed"
        );
    }
}

#[test]
fn special_attacks_activate_during_their_own_clips() {
    let mut inputs = inputs();
    for (name, value) in [
        ("evil_ent.pull_mass_limit", 4.0),
        ("evil_ent.sub_attack_interval", 8.0),
        ("evil_ent.sub_attack_range", 6.0),
        ("evil_ent.projectile_speed", 14.0),
        ("cloud_dragon.chain_lightning_cooldown", 15.0),
        ("cloud_dragon.attack_range", 5.0),
        ("shock_trap.trigger_delay", 1.0),
        ("shock_trap.effect_radius", 3.0),
    ] {
        inputs.insert(name.into(), value);
    }
    let magics = magics();
    let recorder = recorder();
    let ent = recorder.record("evil_ent", &inputs, &magics).unwrap();
    for scene in ent
        .scenarios
        .iter()
        .filter(|s| s.id == "pull" || s.id == "heavy_punch")
    {
        let grabbed = scene
            .frames
            .iter()
            .flat_map(|f| &f.objects.projectile)
            .any(|p| p.r#type == "EvilEntGrabArm");
        assert_eq!(grabbed, scene.id == "pull");
    }
    let dragon = recorder.record("cloud_dragon", &inputs, &magics).unwrap();
    let multi = dragon
        .scenarios
        .iter()
        .position(|scene| scene.id == "multiple")
        .unwrap();
    assert!(created_of_type(&dragon, multi, "ChainLightning") > 0);

    let trap = recorder.record("shock_trap", &inputs, &magics).unwrap();
    assert!(
        trap.scenarios[0]
            .frames
            .iter()
            .flat_map(|f| &f.objects.update)
            .any(|unit| unit.effects.contains(&Effect::Shock))
    );
}
