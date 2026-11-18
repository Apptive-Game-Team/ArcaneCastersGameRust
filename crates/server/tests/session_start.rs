mod support;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ac_data::statistic::game_result::GameSessionStatus;
use ac_game_server::auth::domain::principal_details::PrincipalDetails;
use ac_game_server::game::controller::input_controller::{InputController, InputHooks};
use ac_game_server::session::start_gate::{PREPARATION_TIMEOUT, StartGate};
use serde_json::{Value, json};
use support::sessions::{fixture, pvp, wait_until};

fn register(gate: &StartGate, user: i64) -> Arc<Mutex<Vec<Value>>> {
    let messages = Arc::new(Mutex::new(Vec::new()));
    let target = messages.clone();
    gate.register(
        user,
        &user.to_string(),
        Arc::new(move |message| target.lock().unwrap().push(message.clone())),
    );
    messages
}

fn ready(gate: &StartGate, user: i64, kind: &str, messages: &Mutex<Vec<Value>>) {
    let epoch = messages.lock().unwrap().last().unwrap()["epoch"].clone();
    let token = messages.lock().unwrap().last().unwrap()["snapshotToken"].clone();
    gate.receive(
        user,
        &user.to_string(),
        &json!({"type":kind,"epoch":epoch,"snapshotToken":token}),
        Instant::now(),
    );
}

#[test]
fn real_loop_preserves_world_and_clock_until_both_snapshot_acks() {
    let fixture = fixture();
    let mut request = pvp("preparing");
    request.start_protocol_version = Some(1);
    assert!(
        fixture
            .service
            .create_session_for_attempt(Some("prepare-1"), &request)
            .unwrap()
            .ready
    );
    let entry = fixture.service.get_session_entry("preparing").unwrap();
    let gate = entry.start_gate.clone().unwrap();
    let left = register(&gate, 1);
    let right = register(&gate, 2);
    let input = InputController::new(fixture.service.clone());
    input
        .handle_input(
            "preparing",
            1,
            &PrincipalDetails::new(Some(1), vec![]),
            br#"{"type":"surrender"}"#,
        )
        .unwrap();
    for (user, messages) in [(1, &left), (2, &right)] {
        ready(&gate, user, "connectionReady", messages);
        gate.frame_subscription(user, &user.to_string(), true);
    }
    for (user, messages) in [(1, &left), (2, &right)] {
        ready(&gate, user, "sceneReady", messages);
    }
    assert!(wait_until(Duration::from_secs(3), || left
        .lock()
        .unwrap()
        .iter()
        .any(|m| m["phase"] == "snapshot")));
    let first = left
        .lock()
        .unwrap()
        .iter()
        .find(|m| m["phase"] == "snapshot")
        .unwrap()["snapshot"]
        .clone();
    assert!(
        first["snapshotResponseDto"]["objects"]
            .as_array()
            .unwrap()
            .len()
            >= 3
    );
    std::thread::sleep(Duration::from_millis(650));
    let last = left.lock().unwrap().last().unwrap()["snapshot"].clone();
    assert_eq!(
        first, last,
        "준비 중에는 시간, 마나, 오브젝트와 frame이 변하면 안 된다"
    );
    assert_eq!(entry.handle.get_frame_num(), 0);
    assert!(fixture.frames.of_type("frame").is_empty());
    fixture.service.poll_ping_timeouts();
    assert!(!entry.session_object.is_disconnected(1));
    ready(&gate, 1, "startReady", &left);
    assert!(!gate.is_running());
    ready(&gate, 2, "startReady", &right);
    assert!(wait_until(Duration::from_secs(6), || gate.is_running()
        && entry.handle.get_frame_num() > 0));
    assert!(
        fixture.store.record_ends().is_empty(),
        "준비 중 surrender는 적용되면 안 된다"
    );
    entry.handle.close();
}

#[test]
fn preparation_timeout_records_abandonment_once_without_match_results() {
    let fixture = fixture();
    let mut request = pvp("timeout");
    request.start_protocol_version = Some(1);
    fixture
        .service
        .create_session_for_attempt(Some("prepare-timeout"), &request)
        .unwrap();
    let entry = fixture.service.get_session_entry("timeout").unwrap();
    let gate = entry.start_gate.unwrap();
    let left = register(&gate, 1);
    ready(&gate, 1, "connectionReady", &left);
    gate.receive(1, "1", &json!({}), Instant::now() + PREPARATION_TIMEOUT);
    assert!(wait_until(Duration::from_secs(3), || !fixture
        .store
        .record_ends()
        .is_empty()));
    let results = fixture.store.record_ends();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].status, GameSessionStatus::Abandoned);
    assert_eq!(
        results[0].end_reason.as_deref(),
        Some("CLIENT_PREPARATION_TIMEOUT")
    );
    assert!(fixture.store.saved_results.lock().unwrap().is_empty());
    assert!(!fixture.service.is_session_active("timeout"));
    assert_eq!(fixture.store.record_ends().len(), 1);
}
