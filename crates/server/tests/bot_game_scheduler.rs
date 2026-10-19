//! Port of `BotGameSchedulerTest`.

mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_data::server::server_repository::ServerState;
use ac_game_server::bot::config::bot_auto_match_properties::BotAutoMatchProperties;
use ac_game_server::bot::service::bot_game_scheduler::{BotGameScheduler, BotSessionCreator};
use ac_protocol::common::SessionType;
use ac_protocol::session::dto::session_dto::SessionDto;
use support::fakes::FakeGameStore;

#[derive(Default)]
struct Sessions {
    active: AtomicUsize,
    created: Mutex<Vec<SessionDto>>,
}

impl BotSessionCreator for Sessions {
    fn active_sessions(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }

    fn create_session(&self, session_dto: &SessionDto) -> Result<(), String> {
        self.created.lock().unwrap().push(session_dto.clone());
        Ok(())
    }
}

fn properties(target_games: i32) -> BotAutoMatchProperties {
    BotAutoMatchProperties {
        enabled: true,
        target_games,
        check_interval: Duration::from_secs(60),
        max_sessions_per_sweep: 5,
    }
}

fn scheduler(
    target_games: i32,
    max_sessions: Option<i32>,
) -> (BotGameScheduler, Arc<Sessions>, Arc<FakeGameStore>) {
    scheduler_with(properties(target_games), max_sessions)
}

fn scheduler_with(
    properties: BotAutoMatchProperties,
    max_sessions: Option<i32>,
) -> (BotGameScheduler, Arc<Sessions>, Arc<FakeGameStore>) {
    let sessions = Arc::new(Sessions::default());
    let store = FakeGameStore::new();
    store.add_persona(-1, "Ember", false);
    store.add_persona(-2, "Frost", false);
    (
        BotGameScheduler::new(sessions.clone(), store.clone(), properties, max_sessions),
        sessions,
        store,
    )
}

fn created(sessions: &Sessions) -> Vec<SessionDto> {
    sessions.created.lock().unwrap().clone()
}

#[test]
fn creates_practice_session_with_enabled_bots_when_idle() {
    let (scheduler, sessions, _) = scheduler(1, Some(100));
    scheduler.ensure_bot_game_when_idle();

    let created = created(&sessions);
    assert_eq!(created.len(), 1);
    let session = &created[0];
    assert!(
        session
            .session_id
            .as_deref()
            .unwrap()
            .starts_with("bot-auto-")
    );
    assert_eq!(session.session_type, Some(SessionType::Practice));
    let mut users = [session.uid1.unwrap(), session.uid2.unwrap()];
    users.sort_unstable();
    assert_eq!(users, [-2, -1]);
}

#[test]
fn skips_when_only_one_enabled_bot_persona_exists() {
    let (scheduler, sessions, store) = scheduler(1, Some(100));
    store.personas.lock().unwrap().pop();
    scheduler.ensure_bot_game_when_idle();
    assert!(created(&sessions).is_empty());
}

#[test]
fn skips_when_any_session_is_active() {
    let (scheduler, sessions, _) = scheduler(1, Some(100));
    sessions.active.store(1, Ordering::SeqCst);
    scheduler.ensure_bot_game_when_idle();
    assert!(created(&sessions).is_empty());
}

#[test]
fn skips_when_server_is_not_active() {
    let (scheduler, sessions, store) = scheduler(1, Some(100));
    store.set_state(ServerState::Draining);
    scheduler.ensure_bot_game_when_idle();
    assert!(created(&sessions).is_empty());
}

#[test]
fn skips_when_auto_match_is_disabled() {
    let mut disabled = properties(1);
    disabled.enabled = false;
    let (scheduler, sessions, _) = scheduler_with(disabled, Some(100));
    scheduler.ensure_bot_game_when_idle();
    assert!(created(&sessions).is_empty());
}

#[test]
fn fills_up_to_target_games_with_distinct_session_ids() {
    let (scheduler, sessions, _) = scheduler(3, Some(100));
    sessions.active.store(1, Ordering::SeqCst);
    scheduler.ensure_bot_game_when_idle();
    let created = created(&sessions);
    assert_eq!(created.len(), 2);
    assert_ne!(created[0].session_id, created[1].session_id);
}

#[test]
fn admin_override_on_server_row_wins_over_configured_target_games() {
    let (scheduler, sessions, store) = scheduler(1, Some(100));
    *store.target_bot_sessions.lock().unwrap() = Some(3);
    scheduler.ensure_bot_game_when_idle();
    assert_eq!(created(&sessions).len(), 3);
}

#[test]
fn an_override_of_zero_stops_bot_games_without_disabling_the_scheduler() {
    let (scheduler, sessions, store) = scheduler(1, Some(100));
    *store.target_bot_sessions.lock().unwrap() = Some(0);
    scheduler.ensure_bot_game_when_idle();
    assert!(created(&sessions).is_empty());
}

#[test]
fn falls_back_to_configured_target_games_when_the_override_read_fails() {
    let (scheduler, sessions, store) = scheduler(2, Some(100));
    store.fail_target_read.store(true, Ordering::SeqCst);
    scheduler.ensure_bot_game_when_idle();
    assert_eq!(created(&sessions).len(), 2);
}

#[test]
fn the_target_is_clamped_to_the_servers_max_sessions() {
    let (scheduler, sessions, store) = scheduler(1, Some(2));
    *store.target_bot_sessions.lock().unwrap() = Some(200);
    scheduler.ensure_bot_game_when_idle();
    assert_eq!(created(&sessions).len(), 2);
}

#[test]
fn at_most_one_sweeps_worth_of_sessions_is_created_per_sweep() {
    let (scheduler, sessions, _) = scheduler(50, Some(100));
    scheduler.ensure_bot_game_when_idle();
    assert_eq!(created(&sessions).len(), 5);
}

#[test]
fn a_server_at_capacity_creates_nothing_and_does_not_read_the_override() {
    let (scheduler, sessions, store) = scheduler(5, Some(2));
    sessions.active.store(2, Ordering::SeqCst);
    scheduler.ensure_bot_game_when_idle();
    assert!(created(&sessions).is_empty());
    assert!(
        !store
            .calls()
            .contains(&"find_target_bot_sessions".to_string())
    );
}

#[test]
fn an_absent_max_sessions_does_not_clamp() {
    let (scheduler, sessions, _) = scheduler(4, None);
    scheduler.ensure_bot_game_when_idle();
    assert_eq!(created(&sessions).len(), 4);
}
