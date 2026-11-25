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
fn sprayed_flame_records_its_source_when_no_hit_is_emitted() {
    use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
    use ac_sim::game::dto::frame::projectile::projectile_target::ProjectileTarget;

    let mut inputs = inputs();
    inputs.insert("fire_spirit.damage".into(), 0.0);
    let clip = recorder()
        .record("fire_spirit", &inputs, &magics())
        .unwrap();
    let ground = clip
        .scenarios
        .iter()
        .find(|scenario| scenario.id == "ground")
        .unwrap();
    let actor = ground
        .frames
        .iter()
        .flat_map(|frame| &frame.objects.create)
        .find(|object| object.r#type == PrefabType::FireSpirit)
        .unwrap();
    let sprays: Vec<_> = ground
        .frames
        .iter()
        .flat_map(|frame| {
            frame
                .objects
                .projectile
                .iter()
                .filter(|shot| shot.r#type == "SprayedFlame")
        })
        .collect();
    assert!(!sprays.is_empty());
    for spray in sprays {
        assert_eq!(spray.source_id, Some(actor.id));
        assert!(matches!(spray.start, ProjectileTarget::Position(_)));
        assert!(matches!(spray.end, ProjectileTarget::Position(_)));
        assert_eq!(serde_json::to_value(spray).unwrap()["sourceId"], actor.id);
    }
    assert!(
        !ground
            .frames
            .iter()
            .flat_map(|frame| &frame.events)
            .any(|event| event.r#type == "hit" && event.actor_id == actor.id)
    );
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
                for scenario in &recording.scenarios {
                    assert!(!scenario.frames.is_empty());
                }
            }
            Err(failure) => failures.push(format!("{name}: {failure}")),
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(magics.len(), 87);
    assert_eq!(scenarios, 125);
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
