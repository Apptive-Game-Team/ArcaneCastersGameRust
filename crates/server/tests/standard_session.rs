//! A PVP session over the production loop factory (`PrefabProvider::standard`, the full magic
//! registry) and the parameter rows a replay of every database migration leaves
//! (`fixtures/database/parameters.tsv`, from `tools/smoke/refresh-registry-fixtures.sh`).

mod support;

use std::time::Duration;

use ac_sim::game::domain::parameters::MapParameterSource;
use serde_json::Value;
use support::fakes::FakeGameStore;
use support::sessions::{fixture_with, loop_factory, pvp, wait_until};

fn database_parameters() -> MapParameterSource {
    let mut source = MapParameterSource::new();
    for line in include_str!("fixtures/database/parameters.tsv").lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 3, "bad fixture line: {line}");
        let value: f64 = fields[2].parse().expect("a number");
        source.insert(fields[0], fields[1], value);
    }
    source
}

fn players_in(snapshot: &Value) -> Vec<(String, f64)> {
    snapshot["snapshotResponseDto"]["objects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|object| object["prefab"] == "Player")
        .map(|object| {
            (
                object["master"].as_str().unwrap_or_default().to_string(),
                object["gauges"][0]["value"].as_f64().unwrap_or_default(),
            )
        })
        .collect()
}

// The players used to be dropped at start: PlayerStatusSetter looked for an input publisher no
// session registered, panicked, and the object was discarded.
#[test]
fn a_standard_pvp_session_spawns_both_players() {
    let mut parameters = database_parameters();
    // the match ends on its own soon after the check
    parameters.insert("game", "duration", 3000.0);
    let player_hp = 1000.0;
    let store = FakeGameStore::new();
    let fixture = fixture_with(
        store.clone(),
        std::sync::Arc::new(loop_factory(store, parameters)),
    );
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("standard-1"))
        .unwrap();

    let mut players = Vec::new();
    assert!(
        wait_until(Duration::from_secs(5), || {
            players = fixture
                .frames
                .of_type("sync")
                .iter()
                .filter(|(destination, _)| destination.ends_with("/frameInfos/1"))
                .map(|(_, payload)| players_in(payload))
                .find(|players| players.len() == 2)
                .unwrap_or_default();
            !players.is_empty()
        }),
        "no snapshot with both players"
    );
    players.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        players,
        [
            ("LeftPlayer".to_string(), player_hp),
            ("RightPlayer".to_string(), player_hp)
        ]
    );
}
