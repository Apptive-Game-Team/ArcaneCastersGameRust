//! Port of `ServerStatusTrackerTest`.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ac_data::server::server_repository::ServerState;
use ac_game_server::server::service::server_status_tracker::ServerStatusTracker;
use support::sessions::{Fixture, fixture, pvp};

fn tracker(fixture: &Fixture) -> (Arc<ServerStatusTracker>, Arc<AtomicUsize>) {
    let exits = Arc::new(AtomicUsize::new(0));
    let counter = exits.clone();
    (
        ServerStatusTracker::new(
            fixture.store.clone(),
            fixture.service.clone(),
            Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
        ),
        exits,
    )
}

#[test]
fn start_publishes_active_state_and_initial_heartbeat() {
    let fixture = fixture();
    let (tracker, _) = tracker(&fixture);
    tracker.on_start();
    assert_eq!(
        fixture.store.calls(),
        ["set_server_status ACTIVE", "publish_heartbeat 0"]
    );
}

#[test]
fn scheduled_heartbeat_publishes_current_session_count() {
    let fixture = fixture();
    let (tracker, _) = tracker(&fixture);
    fixture
        .service
        .create_session_for_attempt(Some("a"), &pvp("session-1"))
        .unwrap();
    tracker.heartbeat();
    assert_eq!(*fixture.store.heartbeats.lock().unwrap(), [1]);
}

#[test]
fn heartbeat_failure_is_isolated() {
    let fixture = fixture();
    fixture.store.fail_heartbeat.store(true, Ordering::SeqCst);
    let (tracker, _) = tracker(&fixture);
    tracker.heartbeat();
    tracker.heartbeat();
    assert_eq!(
        fixture
            .store
            .calls()
            .iter()
            .filter(|call| call.starts_with("publish_heartbeat"))
            .count(),
        2
    );
}

#[test]
fn session_count_changes_do_not_write_the_server_row() {
    let fixture = fixture();
    let (tracker, _) = tracker(&fixture);
    tracker.on_start();
    let before = fixture.store.calls().len();
    fixture
        .service
        .create_session_for_attempt(Some("a"), &pvp("session-1"))
        .unwrap();
    let writes: Vec<String> = fixture.store.calls()[before..]
        .iter()
        .filter(|call| call.starts_with("set_server_status") || call.starts_with("publish_"))
        .cloned()
        .collect();
    assert!(writes.is_empty(), "{writes:?}");
}

#[test]
fn reaching_zero_sessions_exits_only_a_draining_server() {
    let fixture = fixture();
    let (tracker, exits) = tracker(&fixture);
    tracker.on_start();

    fixture.service.submit_session_num_change();
    assert_eq!(exits.load(Ordering::SeqCst), 0);

    fixture.store.set_state(ServerState::Draining);
    fixture.service.submit_session_num_change();
    assert_eq!(exits.load(Ordering::SeqCst), 1);
}

#[test]
fn destroy_publishes_inactive_state() {
    let fixture = fixture();
    let (tracker, _) = tracker(&fixture);
    tracker.on_destroy();
    assert_eq!(
        *fixture.store.status_writes.lock().unwrap(),
        [ServerState::Inactive]
    );
}
