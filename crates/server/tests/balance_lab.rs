use std::path::Path;

use ac_game_server::balance::{
    http::Service,
    model::{Cast, Snapshot, Suite},
    runner::Battle,
};
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::dto::Master;
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;

fn inputs() -> (Snapshot, Suite) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/balance");
    (
        serde_json::from_slice(&std::fs::read(root.join("snapshot-2026-11-04.json")).unwrap())
            .unwrap(),
        serde_json::from_slice(&std::fs::read(root.join("suite.json")).unwrap()).unwrap(),
    )
}

#[test]
fn fixed_seed_reproduces_frames_and_patch_does_not_mutate_snapshot() {
    let (snapshot, suite) = inputs();
    suite.validate(&snapshot).unwrap();
    let run = |patch| {
        let mut battle = Battle::new(
            &snapshot,
            suite.scenario("tree-rock-4").unwrap(),
            patch,
            17,
            false,
        )
        .unwrap();
        while !battle.finished() {
            battle.step().unwrap();
        }
        serde_json::to_value(battle.report(true)).unwrap()
    };
    let baseline = run(None);
    let candidate = run(suite.patches.first());
    assert_ne!(
        baseline["metrics"]["unitHp"],
        candidate["metrics"]["unitHp"]
    );
    assert_eq!(baseline, run(None));
    assert_eq!(snapshot.values["tree_golem.heal_amount"], 30.0);
    assert_eq!(candidate["parameterReads"]["tree_golem.heal_amount"], 20.0);
}

#[test]
fn casts_validate_range_mana_and_side_without_spending_on_failure() {
    let (snapshot, suite) = inputs();
    let mut battle = Battle::new(
        &snapshot,
        suite.scenario("direct-tree").unwrap(),
        None,
        0,
        true,
    )
    .unwrap();
    let mut command = Cast {
        tick: 0,
        side: Master::LeftPlayer,
        magic: "tree_golem".into(),
        position: Vector3::new(15.0, 0.0, 5.0),
    };
    assert!(battle.cast(command.clone()).is_err());
    assert_eq!(battle.metrics().mana_spent, [0, 0]);
    command.position = Vector3::new(6.0, 0.0, 5.0);
    battle.cast(command.clone()).unwrap();
    assert_eq!(battle.metrics().mana_spent, [35, 0]);
    command.position.z = 7.0;
    assert!(battle.cast(command.clone()).is_err());
    assert_eq!(battle.metrics().mana_spent, [35, 0]);
    command.side = Master::None;
    assert!(battle.cast(command.clone()).is_err());
    command.side = Master::RightPlayer;
    command.position.x = f32::NAN;
    assert!(battle.cast(command).is_err());
}

#[test]
fn live_omits_only_left_schedule_and_uses_the_same_step_path() {
    let (snapshot, suite) = inputs();
    let scenario = suite.scenario("overgrowth-interrupted").unwrap();
    let mut automated = Battle::new(&snapshot, scenario.clone(), None, 91, false).unwrap();
    let mut manual = Battle::new(&snapshot, scenario.clone(), None, 91, true).unwrap();
    for tick in 0..100 {
        for cast in scenario
            .casts
            .iter()
            .filter(|c| c.tick == tick && c.side == Master::LeftPlayer)
        {
            manual.cast(cast.clone()).unwrap();
        }
        automated.step().unwrap();
        manual.step().unwrap();
    }
    assert_eq!(
        serde_json::to_value(automated.report(true)).unwrap(),
        serde_json::to_value(manual.report(true)).unwrap()
    );
    let mut human = Battle::new(&snapshot, scenario, None, 91, true).unwrap();
    for _ in 0..30 {
        human.step().unwrap();
    }
    let report = human.report(false);
    assert_eq!(report.casts.len(), 1);
    assert_eq!(report.casts[0].command.side, Master::RightPlayer);
}

#[test]
fn suite_rejects_unknown_parameters_and_invalid_schedules() {
    let (snapshot, mut suite) = inputs();
    suite.patches[0]
        .overrides
        .insert("tree_golem.typo".into(), 1.0);
    assert!(suite.validate(&snapshot).is_err());
    suite.patches[0].overrides.remove("tree_golem.typo");
    suite.scenarios[0].duration_ticks = 2401;
    assert!(suite.validate(&snapshot).is_err());
}

async fn call(router: &Router, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 40 * 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn http_supports_pause_replacement_custom_values_and_recovery_after_invalid_cast() {
    let (snapshot, suite) = inputs();
    let router = Service::new(snapshot, suite).unwrap().router();
    let (status, catalog) = call(&router, "GET", "/catalog", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(catalog["suite"]["patches"].as_array().unwrap().len(), 5);
    let create =
        json!({"scenarioId":"direct-tree", "patchId":"baseline", "seed":0, "humanLeft":true});
    let (_, state) = call(&router, "POST", "/battles", create.clone()).await;
    let id = state["battleId"].as_str().unwrap();
    assert_eq!(state["paused"], true);
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    let (_, paused) = call(&router, "GET", &format!("/battles/{id}"), Value::Null).await;
    assert_eq!(paused["tick"], 0);
    let path = format!("/battles/{id}/command");
    assert_eq!(
        call(
            &router,
            "POST",
            &path,
            json!({"action":"pause", "paused":false})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &path,
            json!({"action":"cast","magic":"tree_golem","position":{"x":16,"y":0,"z":5}})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &path,
            json!({"action":"cast","magic":"tree_golem","position":{"x":6,"y":0,"z":5}})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &router,
            "POST",
            &path,
            json!({"action":"speed","speed":100})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (_, report) = call(
        &router,
        "GET",
        &format!("/battles/{id}/report"),
        Value::Null,
    )
    .await;
    assert_eq!(report["report"]["metrics"]["manaSpent"][0], 35);
    let mut custom = create;
    custom["overrides"] = json!({"tree_golem.heal_amount":20});
    assert_eq!(
        call(&router, "POST", "/battles", custom).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(&router, "GET", &format!("/battles/{id}"), Value::Null)
            .await
            .0,
        StatusCode::GONE
    );
}
