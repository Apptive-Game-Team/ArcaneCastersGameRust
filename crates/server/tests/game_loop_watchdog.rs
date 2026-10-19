//! Port of `GameLoopWatchdogTest`.

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_game_server::alert::frame_rate_alerter::SessionFrameRate;
use ac_game_server::session::service::game_loop_watchdog::{FrameRateReporter, GameLoopWatchdog};
use ac_sim::game::service::game_context::GameContext;
use support::fakes::{FakeGameStore, match_parameters};
use support::sessions::{
    Fixture, NeverStartingFactory, fixture, fixture_with, loop_factory, pvp, wait_until,
};

#[derive(Default)]
struct RecordingReporter(Mutex<Vec<Vec<SessionFrameRate>>>);

impl FrameRateReporter for RecordingReporter {
    fn report(&self, frame_rates: &[SessionFrameRate]) {
        self.0.lock().unwrap().push(frame_rates.to_vec());
    }
}

fn watchdog(fixture: &Fixture) -> (GameLoopWatchdog, Arc<RecordingReporter>) {
    let reporter = Arc::new(RecordingReporter::default());
    (
        GameLoopWatchdog::new(
            fixture.service.clone(),
            Duration::from_millis(300),
            reporter.clone(),
        ),
        reporter,
    )
}

fn stall(fixture: &Fixture, session_id: &str) {
    let session_object = fixture.service.get_session_object(session_id).unwrap();
    session_object.submit_action("stall", |_: &GameContext| {
        std::thread::sleep(Duration::from_millis(1500))
    });
    let handle = fixture
        .service
        .get_session_entry(session_id)
        .unwrap()
        .handle;
    let frame = handle.get_frame_num();
    // wait until the loop is inside the stalled frame and its last frame has aged
    std::thread::sleep(Duration::from_millis(600));
    assert!(handle.get_frame_num() <= frame + 1);
}

#[test]
fn reaps_session_whose_last_frame_is_older_than_threshold() {
    let fixture = fixture();
    fixture
        .service
        .create_session_for_attempt(Some("a"), &pvp("session-1"))
        .unwrap();
    stall(&fixture, "session-1");
    let (watchdog, reporter) = watchdog(&fixture);

    watchdog.reap_stuck_sessions();

    assert!(fixture.service.get_session_object("session-1").is_none());
    let record_ends = fixture.store.record_ends();
    assert_eq!(record_ends[0].end_reason.as_deref(), Some("LOOP_STUCK"));
    let detail = record_ends[0].end_detail.clone().unwrap();
    assert!(detail.starts_with("stalled for "), "{detail}");
    assert!(
        detail.contains("loop thread: game-loop-session-1"),
        "{detail}"
    );
    // reaped sessions are left out of the frame rate report
    assert_eq!(
        *reporter.0.lock().unwrap(),
        [Vec::<SessionFrameRate>::new()]
    );
}

#[test]
fn leaves_ticking_session_alone_and_reports_its_frame_rate() {
    let fixture = fixture();
    fixture
        .service
        .create_session_for_attempt(Some("a"), &pvp("session-1"))
        .unwrap();
    let handle = fixture
        .service
        .get_session_entry("session-1")
        .unwrap()
        .handle;
    assert!(wait_until(Duration::from_secs(2), || handle
        .get_frame_num()
        > 2));
    let (watchdog, reporter) = watchdog(&fixture);

    watchdog.reap_stuck_sessions();

    assert!(fixture.service.is_session_active("session-1"));
    let reports = reporter.0.lock().unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].len(), 1);
    assert_eq!(reports[0][0].session_id, "session-1");
    assert_eq!(reports[0][0].target_fps, 20);
    assert!(reports[0][0].fps > 5.0, "{}", reports[0][0].fps);
}

#[test]
fn ignores_loop_that_is_no_longer_running() {
    let store = FakeGameStore::new();
    let fixture = fixture_with(
        store.clone(),
        Arc::new(NeverStartingFactory(loop_factory(
            store,
            match_parameters(180_000.0),
        ))),
    );
    fixture
        .service
        .create_session_for_attempt(Some("a"), &pvp("session-1"))
        .unwrap();
    let (watchdog, reporter) = watchdog(&fixture);
    std::thread::sleep(Duration::from_millis(400));

    watchdog.reap_stuck_sessions();

    assert!(
        fixture
            .store
            .record_ends()
            .iter()
            .all(|end| end.end_reason.is_none())
    );
    assert!(reporter.0.lock().unwrap()[0].is_empty());
}
