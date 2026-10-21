mod support;

use std::time::Duration;

use ac_game_server::auth::domain::principal_details::PrincipalDetails;
use ac_game_server::game::controller::input_controller::{InputController, handle_input};
use ac_protocol::common::SessionType;
use ac_sim::game::dto::Master;
use ac_sim::game::service::game_context::GameContext;
use support::sessions::{Fixture, fixture, pvp, session, wait_until};

fn surrender(fixture: &Fixture, session_id: &str, user_id: i64, principal: Option<i64>) {
    let principal = principal.map(|uid| PrincipalDetails::new(Some(uid), vec![]));
    assert!(handle_input(
        &format!("/game/input/{session_id}/{user_id}"),
        principal.as_ref(),
        br#"{"type":"surrender"}"#,
        &InputController::new(fixture.service.clone()),
    ));
}

fn result(fixture: &Fixture) -> serde_json::Value {
    assert!(wait_until(Duration::from_secs(5), || {
        !fixture.frames.of_type("result").is_empty()
    }));
    fixture.frames.of_type("result")[0].1.clone()
}

#[test]
fn either_participant_can_surrender() {
    for (uid, left, right) in [(1, "Lose", "Win"), (2, "Win", "Lose")] {
        let fixture = fixture();
        fixture.service.create_session(&pvp("surrender")).unwrap();
        surrender(&fixture, "surrender", uid, Some(uid));
        let result = result(&fixture);
        assert_eq!(result["leftPlayer"], left);
        assert_eq!(result["rightPlayer"], right);
    }
}

#[test]
fn unauthenticated_spoofed_and_nonparticipant_requests_do_not_end_the_match() {
    let fixture = fixture();
    let object = fixture.service.create_session(&pvp("protected")).unwrap();
    surrender(&fixture, "protected", 1, None);
    surrender(&fixture, "protected", 2, Some(1));
    surrender(&fixture, "protected", 99, Some(99));
    let (tx, rx) = std::sync::mpsc::channel();
    object.submit_action("inspect", move |context: &GameContext| {
        tx.send(context.get_result_checker().check_result())
            .unwrap();
    });
    assert!(!rx.recv_timeout(Duration::from_secs(2)).unwrap());
    surrender(&fixture, "protected", 1, Some(1));
    assert_eq!(result(&fixture)["leftPlayer"], "Lose");
}

#[test]
fn surrender_preserves_an_already_decided_result() {
    let fixture = fixture();
    let object = fixture.service.create_session(&pvp("decided")).unwrap();
    object.submit_action("decide", |context: &GameContext| {
        context.set_loser(Master::RightPlayer);
    });
    surrender(&fixture, "decided", 1, Some(1));
    surrender(&fixture, "decided", 1, Some(1));
    assert_eq!(result(&fixture)["leftPlayer"], "Win");
}

#[test]
fn pve_surrender_is_a_loss_without_unlocking_the_scenario() {
    let fixture = fixture();
    fixture
        .service
        .create_session(&session(
            "pve-surrender",
            7,
            -1,
            Some(SessionType::Pve),
            Some(1),
        ))
        .unwrap();
    surrender(&fixture, "pve-surrender", 7, Some(7));
    assert_eq!(result(&fixture)["leftPlayer"], "Lose");
    assert!(wait_until(Duration::from_secs(5), || {
        fixture
            .lobby
            .notified()
            .contains(&"pve-surrender".to_string())
    }));
    assert!(fixture.store.scenarios_finished.lock().unwrap().is_empty());
}

#[test]
fn surrender_to_a_missing_session_is_ignored() {
    let fixture = fixture();
    surrender(&fixture, "missing", 1, Some(1));
    assert!(fixture.service.get_session_entries().is_empty());
}
