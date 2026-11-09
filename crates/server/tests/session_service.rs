//! Port of `SessionServiceTest`, against real loops over in-memory data sources.

mod support;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_data::statistic::game_result::{GameOutcome, GameSessionStatus};
use ac_game_server::session::service::session_error::SessionError;
use ac_protocol::common::{GameMap, SessionType};
use ac_sim::game::domain::map::game_map::GameMap as SimGameMap;
use ac_sim::game::dto::Master;
use ac_sim::game::service::game_context::GameContext;
use support::fakes::{FakeGameStore, match_parameters};
use support::sessions::{
    Fixture, NeverStartingFactory, fixture, fixture_with, loop_factory, pvp, queued_fixture,
    session, wait_until,
};

const ENDED: Duration = Duration::from_secs(5);

#[test]
fn surrender_input_is_recorded_with_the_losing_player() {
    use ac_game_server::auth::domain::principal_details::PrincipalDetails;
    use ac_game_server::game::controller::input_controller::{InputController, InputHooks};
    let fixture = fixture();
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    // 입력 인증은 라우터에서 검사하며 이 테스트는 참가자 검사부터 실제 종료 기록까지 실행한다.
    let controller = InputController::new(fixture.service.clone());
    controller
        .handle_input(
            "session-1",
            1,
            &PrincipalDetails::new(Some(1), vec![]),
            br#"{"type":"surrender"}"#,
        )
        .unwrap();
    assert!(recorded(&fixture, "record_end session-1"));
    assert_eq!(
        fixture.store.record_ends()[0].end_reason.as_deref(),
        Some("SURRENDER")
    );
    assert_eq!(
        fixture.store.saved_results.lock().unwrap()[0].win_user_id,
        Some(2)
    );
}

fn end_with_loser(fixture: &Fixture, session_id: &str, loser: Master) {
    let session_object = fixture.service.get_session_object(session_id).unwrap();
    assert!(
        session_object.submit_action("end", move |game_context: &GameContext| {
            game_context.set_loser(loser)
        })
    );
}

/// The session leaves the map before the teardown writes statistics, the record, the lobby
/// notification and the win, so tests that check those wait for the last call they expect.
fn recorded(fixture: &Fixture, call: &str) -> bool {
    let store = fixture.store.clone();
    let call = call.to_string();
    wait_until(ENDED, move || store.calls().contains(&call))
}

fn ended(fixture: &Fixture, session_id: &str) -> bool {
    let service = fixture.service.clone();
    let session_id = session_id.to_string();
    wait_until(ENDED, move || {
        service.get_session_object(&session_id).is_none()
    })
}

#[test]
fn repeated_attempt_returns_ready_session_without_creating_duplicate() {
    let fixture = fixture();
    let first = fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    let repeated = fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();

    assert!(first.ready);
    assert!(repeated.ready);
    assert_eq!(fixture.store.record_starts.lock().unwrap().len(), 1);
    assert_eq!(fixture.service.get_session_entries().len(), 1);
}

#[test]
fn repeated_attempt_rejects_different_session() {
    let fixture = fixture();
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();

    let conflicting = fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-2"))
        .unwrap_err();
    assert!(matches!(conflicting, SessionError::IllegalArgument(message)
        if message == "attemptId is already associated with another session"));
}

#[test]
fn a_blank_attempt_id_and_a_taken_session_id_are_rejected() {
    let fixture = fixture();
    let blank = fixture
        .service
        .create_session_for_attempt(Some(" "), &pvp("session-1"))
        .unwrap_err();
    assert!(matches!(blank, SessionError::IllegalArgument(message)
        if message == "attemptId must not be blank"));

    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    let taken = fixture
        .service
        .create_session_for_attempt(Some("attempt-2"), &pvp("session-1"))
        .unwrap_err();
    assert!(matches!(taken, SessionError::IllegalArgument(message)
        if message == "sessionId already exists"));
}

#[test]
fn session_whose_loop_never_starts_is_not_reported_ready() {
    let store = FakeGameStore::new();
    let fixture = fixture_with(
        store.clone(),
        Arc::new(NeverStartingFactory(loop_factory(
            store,
            match_parameters(180_000.0),
        ))),
    );

    let result = fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();

    assert!(!result.ready);
    assert!(!fixture.service.is_session_active("session-1"));
    assert_eq!(fixture.service.get_active_sessions(), 0);
    assert!(
        fixture
            .service
            .get_all_active_sessions_info("http://game")
            .is_empty()
    );
}

#[test]
fn room_list_is_ordered_oldest_first_and_carries_the_map() {
    let fixture = fixture();
    for session_id in ["c-session", "a-session", "b-session"] {
        fixture
            .service
            .create_session_for_attempt(Some(session_id), &pvp(session_id))
            .unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }

    let rooms = fixture.service.get_all_active_sessions_info("http://game");
    let ids: Vec<&str> = rooms
        .iter()
        .map(|room| room.session_id.as_deref().unwrap())
        .collect();
    assert_eq!(ids, ["c-session", "a-session", "b-session"]);
    assert!(
        rooms
            .iter()
            .all(|room| room.map_type == Some(GameMap::River)
                && room.server_url.as_deref() == Some("http://game"))
    );
    assert!(rooms[0].created_at.as_deref().unwrap().ends_with('Z'));
}

#[test]
fn attempt_result_carries_the_map_and_a_repeated_attempt_keeps_it() {
    let fixture = fixture();
    let first = fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    let repeated = fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    assert_eq!(first.map_type, Some(SimGameMap::River));
    assert_eq!(repeated.map_type, Some(SimGameMap::River));

    let pve = fixture
        .service
        .create_session(&session("pve-1", 7, -1, Some(SessionType::Pve), Some(1)))
        .unwrap();
    assert_eq!(pve.get_map(), SimGameMap::Fortress);
}

#[test]
fn missing_session_is_inactive() {
    let fixture = fixture();
    assert!(!fixture.service.is_session_active("no-such-session"));
}

#[test]
fn an_unknown_scenario_creates_nothing() {
    let fixture = fixture();
    let error = fixture
        .service
        .create_session(&session("pve-9", 7, -1, Some(SessionType::Pve), Some(9)))
        .unwrap_err();
    assert!(matches!(error, SessionError::IllegalArgument(message)
        if message == "Unknown scenarioId: 9"));
    assert!(fixture.service.get_session_entries().is_empty());
    assert!(fixture.store.record_starts.lock().unwrap().is_empty());
}

#[test]
fn teardown_publishes_decreased_session_count_records_a_draw_and_notifies_the_lobby() {
    let fixture = fixture();
    let published = Arc::new(Mutex::new(Vec::new()));
    let recorder = published.clone();
    fixture
        .service
        .subscribe_session_num_change(Arc::new(move |count| recorder.lock().unwrap().push(count)));

    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    let session_object = fixture.service.get_session_object("session-1").unwrap();
    fixture
        .service
        .on_loop_terminated(&session_object, None, 1, None);

    assert_eq!(*published.lock().unwrap(), [1, 0]);
    assert!(!fixture.service.is_session_active("session-1"));
    assert!(recorded(&fixture, "notify_lobby session-1"));
    assert_eq!(fixture.lobby.notified(), ["session-1"]);
    let record_ends = fixture.store.record_ends();
    assert_eq!(record_ends.len(), 1);
    assert_eq!(record_ends[0].status, GameSessionStatus::Draw);
    assert_eq!(record_ends[0].statistic_game_id, Some(101));
    assert_eq!(
        fixture.store.saved_results.lock().unwrap()[0].outcome,
        GameOutcome::Draw
    );
}

#[test]
fn teardown_publishes_decreased_session_count_even_when_statistics_save_fails() {
    let fixture = fixture();
    fixture.store.fail_statistics.store(true, Ordering::SeqCst);
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    let session_object = fixture.service.get_session_object("session-1").unwrap();

    fixture
        .service
        .on_loop_terminated(&session_object, Some(Master::RightPlayer), 1, None);

    assert!(fixture.service.get_session_entries().is_empty());
    assert!(recorded(&fixture, "increment_total_wins 1"));
    assert_eq!(fixture.store.record_ends()[0].statistic_game_id, None);
    assert_eq!(fixture.lobby.notified(), ["session-1"]);
    assert_eq!(*fixture.store.total_wins.lock().unwrap(), [1]);
}

#[test]
fn a_match_that_ends_in_the_loop_saves_statistics_then_the_record_then_the_lobby_then_the_win() {
    let fixture = fixture();
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    end_with_loser(&fixture, "session-1", Master::RightPlayer);
    assert!(ended(&fixture, "session-1"));
    assert!(recorded(&fixture, "increment_total_wins 1"));

    let calls = fixture.store.calls();
    let position = |name: &str| {
        calls
            .iter()
            .position(|call| call == name)
            .unwrap_or_else(|| panic!("{name} missing from {calls:?}"))
    };
    assert!(position("save_match_result") < position("mark_online 1"));
    assert!(position("mark_online 2") < position("save_game_result"));
    assert!(position("save_game_result") < position("record_end session-1"));
    assert!(position("record_end session-1") < position("notify_lobby session-1"));
    assert!(position("notify_lobby session-1") < position("increment_total_wins 1"));
    let result = fixture.store.saved_results.lock().unwrap()[0].clone();
    assert_eq!(result.outcome, GameOutcome::Win);
    assert_eq!(result.win_user_id, Some(1));
    // the loop's systems were timed into the result
    assert!(
        result
            .update_times
            .iter()
            .any(|(name, _)| name == "PhysicSystem")
    );
    assert!(
        fixture
            .frames
            .of_type("result")
            .iter()
            .any(
                |(destination, payload)| destination == "/game/session-1/frameInfos/1"
                    && payload["leftPlayer"] == "Win"
            )
    );
}

#[test]
fn a_pve_win_marks_the_scenario_finished_before_statistics_and_the_lobby() {
    let fixture = fixture();
    fixture
        .service
        .create_session(&session("pve-1", 7, -1, Some(SessionType::Pve), Some(1)))
        .unwrap();
    // the scenario is cleared by surviving one second
    assert!(ended(&fixture, "pve-1"));
    assert!(recorded(&fixture, "notify_lobby pve-1"));

    let calls = fixture.store.calls();
    let position = |name: &str| {
        calls
            .iter()
            .position(|call| call == name)
            .unwrap_or_else(|| panic!("{name} missing from {calls:?}"))
    };
    assert!(position("mark_scenario_finished 7") < position("save_game_result"));
    assert!(position("mark_scenario_finished 7") < position("notify_lobby pve-1"));
    assert_eq!(
        *fixture.store.scenarios_finished.lock().unwrap(),
        [(7, Some(1))]
    );
    // PVE is never rated
    assert!(fixture.store.match_results.lock().unwrap().is_empty());
}

#[test]
fn a_pve_loss_leaves_the_scenario_alone() {
    let fixture = fixture();
    fixture
        .service
        .create_session(&session("pve-1", 7, -1, Some(SessionType::Pve), Some(1)))
        .unwrap();
    end_with_loser(&fixture, "pve-1", Master::LeftPlayer);
    assert!(ended(&fixture, "pve-1"));
    assert!(fixture.store.scenarios_finished.lock().unwrap().is_empty());
}

#[test]
fn reaped_session_skips_second_teardown_when_zombie_loop_later_terminates() {
    let fixture = fixture();
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    let session_object = fixture.service.get_session_object("session-1").unwrap();
    let handle = fixture
        .service
        .get_session_entry("session-1")
        .unwrap()
        .handle;

    assert!(
        fixture
            .service
            .reap_stuck_session(&session_object, "stalled for 10000 ms")
    );

    let record_ends = fixture.store.record_ends();
    assert_eq!(record_ends[0].status, GameSessionStatus::Abandoned);
    assert_eq!(record_ends[0].end_reason.as_deref(), Some("LOOP_STUCK"));
    assert_eq!(
        record_ends[0].end_detail.as_deref(),
        Some("stalled for 10000 ms")
    );
    assert_eq!(
        fixture.store.saved_results.lock().unwrap()[0].outcome,
        GameOutcome::Abandoned
    );
    assert_eq!(fixture.lobby.notified(), ["session-1"]);
    assert_eq!(*fixture.store.marked_online.lock().unwrap(), [1, 2]);
    assert!(handle.is_stop_requested());
    assert!(!fixture.service.is_session_active("session-1"));

    // The loop thread wakes, ends and runs its own teardown: nothing is recorded twice.
    assert!(wait_until(ENDED, || handle.is_terminated()));
    fixture
        .service
        .on_loop_terminated(&session_object, None, 1, None);
    assert_eq!(fixture.store.saved_results.lock().unwrap().len(), 1);
    assert_eq!(fixture.lobby.notified().len(), 1);
}

#[test]
fn reap_returns_false_when_session_already_ended_normally() {
    let fixture = fixture();
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    let session_object = fixture.service.get_session_object("session-1").unwrap();
    fixture
        .service
        .on_loop_terminated(&session_object, None, 1, None);

    assert!(
        !fixture
            .service
            .reap_stuck_session(&session_object, "stalled")
    );
    assert!(
        fixture
            .store
            .saved_results
            .lock()
            .unwrap()
            .iter()
            .all(|result| result.outcome != GameOutcome::Abandoned)
    );
}

#[test]
fn leaves_novice_progress_alone_when_a_session_is_reaped() {
    let fixture = fixture();
    fixture.store.add_persona(-9, "Host", true);
    let practice = fixture
        .service
        .create_session(&session("bot-1", 5, -9, Some(SessionType::Practice), None))
        .unwrap();

    fixture.service.reap_stuck_session(&practice, "stuck");

    assert!(fixture.store.novice_advanced.lock().unwrap().is_empty());
}

#[test]
fn beating_the_hospitality_bot_advances_novice_progress() {
    let fixture = fixture();
    fixture.store.add_persona(-9, "Host", true);
    let practice = fixture
        .service
        .create_session(&session("bot-1", 5, -9, Some(SessionType::Practice), None))
        .unwrap();

    fixture
        .service
        .on_loop_terminated(&practice, Some(Master::RightPlayer), 5, None);

    assert!(recorded(&fixture, "advance_novice_progress 5"));
    assert_eq!(*fixture.store.novice_advanced.lock().unwrap(), [5]);
    assert_eq!(*fixture.store.total_wins.lock().unwrap(), [5]);
}

#[test]
fn debug_sessions_are_not_recorded_and_do_not_notify_the_lobby() {
    let fixture = fixture();
    let debug = fixture.service.create_session(&pvp("debug-1")).unwrap();
    fixture
        .service
        .on_loop_terminated(&debug, Some(Master::RightPlayer), 1, None);

    assert!(fixture.store.record_starts.lock().unwrap().is_empty());
    assert!(fixture.store.saved_results.lock().unwrap().is_empty());
    assert!(fixture.lobby.notified().is_empty());
    assert!(fixture.store.total_wins.lock().unwrap().is_empty());
}

fn position_of(calls: &[String], name: &str) -> usize {
    calls
        .iter()
        .position(|call| call == name)
        .unwrap_or_else(|| panic!("{name} missing from {calls:?}"))
}

#[test]
fn on_loop_terminated_returns_with_the_session_removed_and_the_writes_still_queued() {
    let fixture = queued_fixture();
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    let session_object = fixture.service.get_session_object("session-1").unwrap();

    fixture
        .service
        .on_loop_terminated(&session_object, Some(Master::RightPlayer), 1, None);

    assert!(fixture.service.get_session_object("session-1").is_none());
    for call in [
        "save_game_result",
        "record_end session-1",
        "notify_lobby session-1",
    ] {
        assert!(!fixture.store.calls().contains(&call.to_string()), "{call}");
    }
    assert_eq!(fixture.executor.queued_task_count(), 1);
    // the watchdog finds nothing to reap and writes nothing
    assert!(
        !fixture
            .service
            .reap_stuck_session(&session_object, "stalled")
    );
    assert!(fixture.store.record_ends().is_empty());

    fixture.executor.run_queued();

    let calls = fixture.store.calls();
    assert!(position_of(&calls, "save_game_result") < position_of(&calls, "record_end session-1"));
    assert!(
        position_of(&calls, "record_end session-1") < position_of(&calls, "notify_lobby session-1")
    );
    assert!(
        position_of(&calls, "notify_lobby session-1")
            < position_of(&calls, "increment_total_wins 1")
    );
    assert_eq!(fixture.store.record_ends().len(), 1);
    assert_eq!(fixture.lobby.notified(), ["session-1"]);
}

#[test]
fn the_ratings_are_read_when_the_session_is_created_and_never_at_match_end() {
    let fixture = queued_fixture();
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    // The two sides are read at the same time, so either may come first.
    let sorted_reads = || {
        let mut reads = fixture.store.rating_reads.lock().unwrap().clone();
        reads.sort();
        reads
    };
    assert_eq!(sorted_reads(), [1, 2]);

    end_with_loser(&fixture, "session-1", Master::RightPlayer);
    assert!(ended(&fixture, "session-1"));
    fixture.executor.run_queued();

    assert_eq!(sorted_reads(), [1, 2]);
}

#[test]
fn the_result_goes_out_before_the_writes_and_the_session_end_runs_after_them() {
    let fixture = queued_fixture();
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();

    end_with_loser(&fixture, "session-1", Master::RightPlayer);
    assert!(ended(&fixture, "session-1"));

    // the players have their result while nothing is stored yet
    assert!(!fixture.frames.of_type("result").is_empty());
    assert!(fixture.store.match_results.lock().unwrap().is_empty());
    assert!(fixture.store.marked_online.lock().unwrap().is_empty());
    assert!(fixture.store.saved_results.lock().unwrap().is_empty());

    fixture.executor.run_queued();

    // equal ratings of 1000: the left player won, so 1010 and 990 are stored
    assert_eq!(
        *fixture.store.match_results.lock().unwrap(),
        [(1, 2, 1010, 990)]
    );
    let calls = fixture.store.calls();
    assert!(position_of(&calls, "save_match_result") < position_of(&calls, "mark_online 1"));
    assert!(position_of(&calls, "mark_online 1") < position_of(&calls, "mark_online 2"));
    assert!(position_of(&calls, "mark_online 2") < position_of(&calls, "save_game_result"));
    assert!(
        position_of(&calls, "save_game_result") < position_of(&calls, "increment_total_wins 1")
    );
}

#[test]
fn a_failed_rating_save_still_marks_both_users_online_and_ends_the_session() {
    let fixture = queued_fixture();
    fixture.store.fail_rating_save.store(true, Ordering::SeqCst);
    fixture
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();

    end_with_loser(&fixture, "session-1", Master::RightPlayer);
    assert!(ended(&fixture, "session-1"));
    fixture.executor.run_queued();

    assert_eq!(*fixture.store.marked_online.lock().unwrap(), [1, 2]);
    assert!(fixture.store.match_results.lock().unwrap().is_empty());
    assert_eq!(fixture.store.record_ends().len(), 1);
    assert_eq!(fixture.lobby.notified(), ["session-1"]);
}
