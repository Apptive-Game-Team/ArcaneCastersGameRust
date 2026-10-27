//! Port of `BotGameSchedulerTest`, including the matchable persona, MMR pairing and busy bot
//! cases.

mod support;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_data::bot::bot_persona::BotPersona;
use ac_data::server::server_repository::ServerState;
use ac_game_server::bot::config::bot_auto_match_properties::BotAutoMatchProperties;
use ac_game_server::bot::service::bot_game_scheduler::{
    BotGameScheduler, BotSessionCreator, pick_pair,
};
use ac_protocol::common::SessionType;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::util::random::{JavaRandom, RandomGenerator};
use support::fakes::FakeGameStore;

#[derive(Default)]
struct Sessions {
    active: AtomicUsize,
    created: Mutex<Vec<SessionDto>>,
    participants: Mutex<HashSet<i64>>,
    unavailable: Mutex<HashSet<i64>>,
}

impl BotSessionCreator for Sessions {
    fn unavailable_bot_ids(&self) -> HashSet<i64> {
        self.unavailable.lock().unwrap().clone()
    }
    fn active_sessions(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }

    fn participant_user_ids(&self) -> HashSet<i64> {
        self.participants.lock().unwrap().clone()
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
        nearest_opponent_count: 3,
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

fn add_bots(store: &FakeGameStore, count: i64) {
    store.personas.lock().unwrap().clear();
    for id in 1..=count {
        store.add_persona(-id, &format!("Bot {id}"), false);
    }
}

fn bot(user_id: i64, name: &str) -> BotPersona {
    support::fakes::persona(user_id, name, false)
}

/// Always returns the same bounded value, so the first pick is deterministic.
fn fixed(value: usize) -> impl FnMut(usize) -> usize {
    move |_| value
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
fn unavailable_model_is_excluded_before_pairing_and_returns_after_recovery() {
    let (scheduler, sessions, store) = scheduler(1, Some(100));
    sessions.unavailable.lock().unwrap().insert(-1);
    scheduler.ensure_bot_game_when_idle();
    assert!(created(&sessions).is_empty());
    store.add_persona(-3, "Rule", false);
    scheduler.ensure_bot_game_when_idle();
    let games = created(&sessions);
    assert_eq!(games.len(), 1);
    assert_ne!(games[0].uid1, Some(-1));
    assert_ne!(games[0].uid2, Some(-1));
    sessions.unavailable.lock().unwrap().clear();
    store
        .personas
        .lock()
        .unwrap()
        .retain(|bot| bot.user_id != -3);
    scheduler.ensure_bot_game_when_idle();
    let games = created(&sessions);
    assert_eq!(games.len(), 2);
    assert!([games[1].uid1, games[1].uid2].contains(&Some(-1)));
}

#[test]
fn skips_when_only_one_matchable_bot_persona_exists() {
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
    let (scheduler, sessions, store) = scheduler(3, Some(100));
    add_bots(&store, 6);
    sessions.active.store(1, Ordering::SeqCst);
    scheduler.ensure_bot_game_when_idle();
    let created = created(&sessions);
    assert_eq!(created.len(), 2);
    assert_ne!(created[0].session_id, created[1].session_id);
}

#[test]
fn admin_override_on_server_row_wins_over_configured_target_games() {
    let (scheduler, sessions, store) = scheduler(1, Some(100));
    add_bots(&store, 6);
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
    add_bots(&store, 4);
    store.fail_target_read.store(true, Ordering::SeqCst);
    scheduler.ensure_bot_game_when_idle();
    assert_eq!(created(&sessions).len(), 2);
}

#[test]
fn the_target_is_clamped_to_the_servers_max_sessions() {
    let (scheduler, sessions, store) = scheduler(1, Some(2));
    add_bots(&store, 4);
    *store.target_bot_sessions.lock().unwrap() = Some(200);
    scheduler.ensure_bot_game_when_idle();
    assert_eq!(created(&sessions).len(), 2);
}

#[test]
fn at_most_one_sweeps_worth_of_sessions_is_created_per_sweep() {
    let (scheduler, sessions, store) = scheduler(50, Some(100));
    add_bots(&store, 8);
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
    let (scheduler, sessions, store) = scheduler(4, None);
    add_bots(&store, 8);
    scheduler.ensure_bot_game_when_idle();
    assert_eq!(created(&sessions).len(), 4);
}

#[test]
fn skips_when_no_matchable_bots_exist() {
    let (scheduler, sessions, store) = scheduler(1, Some(100));
    store.personas.lock().unwrap().clear();
    scheduler.ensure_bot_game_when_idle();
    assert!(created(&sessions).is_empty());
}

#[test]
fn hospitality_and_disabled_bots_are_not_matchable() {
    let (scheduler, sessions, store) = scheduler(1, Some(100));
    store.add_persona(-3, "Host", true);
    store.personas.lock().unwrap()[1].enabled = false;
    scheduler.ensure_bot_game_when_idle();
    assert!(created(&sessions).is_empty());
}

#[test]
fn picks_the_opponent_among_the_nearest_mmr_bots() {
    let candidates: Vec<BotPersona> = (1..=5).map(|id| bot(-id, "B")).collect();
    let mmr = HashMap::from([(-1, 1000), (-2, 1010), (-3, 1020), (-4, 1030), (-5, 2000)]);
    let mut random = JavaRandom::new(7);
    for _ in 0..200 {
        let (first, opponent) = pick_pair(&candidates, &mmr, 2, &mut |bound| {
            random.next_int_bound(bound as i32) as usize
        });
        assert_ne!(opponent.user_id, first.user_id);
        let mut nearest: Vec<i64> = candidates
            .iter()
            .map(|bot| bot.user_id)
            .filter(|id| *id != first.user_id)
            .collect();
        nearest.sort_by_key(|id| ((mmr[id] - mmr[&first.user_id]).abs(), *id));
        nearest.truncate(2);
        assert!(nearest.contains(&opponent.user_id));
    }
}

#[test]
fn the_opponent_is_random_among_the_nearest_not_always_the_same() {
    let candidates: Vec<BotPersona> = (1..=4).map(|id| bot(-id, "B")).collect();
    let mmr = HashMap::from([(-1, 1000), (-2, 1001), (-3, 1002), (-4, 1003)]);
    let mut random = JavaRandom::new(3);
    let mut opponents_of_first = HashSet::new();
    for _ in 0..300 {
        let (first, opponent) = pick_pair(&candidates, &mmr, 3, &mut |bound| {
            random.next_int_bound(bound as i32) as usize
        });
        if first.user_id == -1 {
            opponents_of_first.insert(opponent.user_id);
        }
    }
    assert_eq!(opponents_of_first, HashSet::from([-2, -3, -4]));
}

#[test]
fn a_bot_without_mmr_counts_as_one_thousand() {
    let candidates = vec![bot(-1, "NoRow"), bot(-2, "Low"), bot(-3, "High")];
    let mmr = HashMap::from([(-2, 400), (-3, 1100)]);
    // Only -1 has no row, so for it the nearest is -3 (100 away) rather than -2 (600 away).
    let (first, opponent) = pick_pair(&candidates, &mmr, 1, &mut fixed(0));
    assert_eq!((first.user_id, opponent.user_id), (-1, -3));
}

#[test]
fn bots_already_playing_on_this_server_are_not_paired() {
    let (scheduler, sessions, store) = scheduler(1, Some(100));
    add_bots(&store, 4);
    sessions.participants.lock().unwrap().extend([-1, -2]);
    scheduler.ensure_bot_game_when_idle();

    let created = created(&sessions);
    assert_eq!(created.len(), 1);
    let users = HashSet::from([created[0].uid1.unwrap(), created[0].uid2.unwrap()]);
    assert_eq!(users, HashSet::from([-3, -4]));
}

#[test]
fn still_creates_a_game_when_fewer_than_two_bots_are_free() {
    let (scheduler, sessions, store) = scheduler(1, Some(100));
    add_bots(&store, 3);
    sessions.participants.lock().unwrap().extend([-1, -2]);
    scheduler.ensure_bot_game_when_idle();
    assert_eq!(created(&sessions).len(), 1);
}

#[test]
fn reuses_bots_when_more_games_are_wanted_than_bot_pairs() {
    let (scheduler, sessions, _) = scheduler(3, Some(100));
    scheduler.ensure_bot_game_when_idle();
    assert_eq!(created(&sessions).len(), 3);
}

#[test]
fn prefers_bots_not_picked_earlier_in_the_sweep_while_two_are_left() {
    let (scheduler, sessions, store) = scheduler(2, Some(100));
    add_bots(&store, 4);
    scheduler.ensure_bot_game_when_idle();

    let created = created(&sessions);
    assert_eq!(created.len(), 2);
    let used: Vec<i64> = created
        .iter()
        .flat_map(|dto| [dto.uid1.unwrap(), dto.uid2.unwrap()])
        .collect();
    assert_eq!(used.iter().collect::<HashSet<_>>().len(), 4);
}

#[test]
fn reads_mmr_once_for_all_candidates_in_one_sweep() {
    let (scheduler, _, store) = scheduler(3, Some(100));
    add_bots(&store, 6);
    scheduler.ensure_bot_game_when_idle();
    let reads = store
        .calls()
        .iter()
        .filter(|call| call.as_str() == "find_mmr_by_user_ids")
        .count();
    assert_eq!(reads, 1);
}

#[test]
fn nearest_opponent_count_falls_back_to_three() {
    use ac_game_server::config::property_source::PropertySource;

    for (value, expected) in [(None, 3), (Some("0"), 3), (Some("5"), 5)] {
        let pairs: Vec<(&str, &str)> = value
            .map(|value| ("BOT_AUTO_MATCH_NEAREST_OPPONENT_COUNT", value))
            .into_iter()
            .collect();
        let source = PropertySource::from_pairs(&pairs);
        assert_eq!(
            BotAutoMatchProperties::from_source(&source)
                .unwrap()
                .nearest_opponent_count,
            expected
        );
    }
}
