//! Port of `J/session/service/SessionService.java`: the session registry, session creation and
//! the end-of-session teardown.
//!
//! One OS thread runs each session's loop. The context is `!Send`, so the loop is built on that
//! thread; creation waits for the build to succeed before it registers the session, which keeps
//! Java's order (init, statistics builder, start record, registry, thread start) and its failure
//! behavior (an init that throws creates nothing).

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration;

use ac_data::statistic::game_result::GameSessionStatus;
use ac_protocol::session::dto::room_info_dto::RoomInfoDto;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::domain::map::game_map::GameMap;
use ac_sim::game::domain::session_object::SessionObject;
use ac_sim::game::domain::session_type::SessionType;
use ac_sim::game::dto::Master;
use ac_sim::game::service::game_loop::{GameLoopBody, GameLoopHandle, spawn_loop_thread};
use ac_sim::game::util::panics::panic_message;
use tracing::{error, info, warn};

use super::session_creation_result::SessionCreationResult;
use super::session_error::SessionError;
use crate::game::config::session_teardown_executor::SessionTeardownExecutor;
use crate::game::service::bot::bot_control::BotPresence;
use crate::game::service::end_persistence::EndPersistence;
use crate::session::util::game_loop_factory::{GameLoopFactory, LoopSpec};
use crate::session::util::instant_format::format_instant;
use crate::session::util::session_object_factory::SessionObjectFactory;
use crate::statistic::service::statistic_service::{
    GameResultSink, StatisticRecorder, StatisticService, recorded_session_type,
};
use crate::store::{GameStore, LobbyNotifier};

pub const SESSION_START_TIMEOUT: Duration = Duration::from_secs(2);
// How long creation waits for the loop thread to build the context and install the scenario.
// Java does this on the request thread, so it has no timeout of its own.
const LOOP_SETUP_TIMEOUT: Duration = Duration::from_secs(30);
const LOOP_STUCK_REASON: &str = "LOOP_STUCK";
const START_FAILED_REASON: &str = "START_FAILED";

/// One registered session and what other threads need to reach of it.
#[derive(Clone)]
pub struct SessionEntry {
    pub session_object: Arc<SessionObject>,
    pub handle: Arc<GameLoopHandle>,
    pub statistics: Arc<StatisticRecorder>,
    pub bot_presence: Arc<BotPresence>,
    /// The writes `handle_game_end` started; the session end waits for them.
    pub end_persistence: Arc<EndPersistence>,
    pub tick_rate: i32,
    pub start_gate: Option<Arc<crate::session::start_gate::StartGate>>,
}

impl SessionEntry {
    pub fn is_running(&self) -> bool {
        self.handle.is_running()
    }
}

/// `onSessionNumChange` subscribers; called with the registry size after every change.
pub type SessionNumChangeListener = Arc<dyn Fn(usize) + Send + Sync>;

pub struct SessionService {
    sessions: RwLock<HashMap<String, SessionEntry>>,
    session_ids_by_attempt_id: Mutex<HashMap<String, String>>,
    // `synchronized createSession(attemptId, ...)`.
    create_lock: Mutex<()>,
    listeners: RwLock<Vec<SessionNumChangeListener>>,
    session_object_factory: SessionObjectFactory,
    game_loop_factory: Arc<dyn GameLoopFactory>,
    statistic_service: StatisticService,
    store: Arc<dyn GameStore>,
    lobby: Arc<dyn LobbyNotifier>,
    start_timeout: Duration,
    teardown_executor: Arc<SessionTeardownExecutor>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl SessionService {
    pub fn new(
        session_object_factory: SessionObjectFactory,
        game_loop_factory: Arc<dyn GameLoopFactory>,
        store: Arc<dyn GameStore>,
        lobby: Arc<dyn LobbyNotifier>,
    ) -> Arc<Self> {
        Arc::new(Self {
            sessions: RwLock::new(HashMap::new()),
            session_ids_by_attempt_id: Mutex::new(HashMap::new()),
            create_lock: Mutex::new(()),
            listeners: RwLock::new(Vec::new()),
            session_object_factory,
            game_loop_factory,
            statistic_service: StatisticService::new(store.clone()),
            store,
            lobby,
            start_timeout: SESSION_START_TIMEOUT,
            teardown_executor: SessionTeardownExecutor::new(),
        })
    }

    /// Tests that look at the work still waiting after a session ends hand in a queued executor.
    pub fn with_teardown_executor(
        mut self: Arc<Self>,
        teardown_executor: Arc<SessionTeardownExecutor>,
    ) -> Arc<Self> {
        if let Some(service) = Arc::get_mut(&mut self) {
            service.teardown_executor = teardown_executor;
        }
        self
    }

    /// The executor the database and lobby work of a match end runs on; stopped at shutdown.
    pub fn teardown_executor(&self) -> &Arc<SessionTeardownExecutor> {
        &self.teardown_executor
    }

    /// Tests shorten the first-tick wait.
    pub fn with_start_timeout(mut self: Arc<Self>, start_timeout: Duration) -> Arc<Self> {
        if let Some(service) = Arc::get_mut(&mut self) {
            service.start_timeout = start_timeout;
        }
        self
    }

    /// Results go to `sink` instead of `statistic_games` (a locally hosted server).
    pub fn with_game_result_sink(mut self: Arc<Self>, sink: Arc<dyn GameResultSink>) -> Arc<Self> {
        if let Some(service) = Arc::get_mut(&mut self) {
            service.statistic_service = StatisticService::with_sink(service.store.clone(), sink);
        }
        self
    }

    pub fn subscribe_session_num_change(&self, listener: SessionNumChangeListener) {
        self.listeners
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(listener);
    }

    pub fn submit_session_num_change(&self) {
        let size = self.read_sessions().len();
        let listeners = self
            .listeners
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        for listener in listeners {
            listener(size);
        }
    }

    fn read_sessions(&self) -> std::sync::RwLockReadGuard<'_, HashMap<String, SessionEntry>> {
        self.sessions
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write_sessions(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<String, SessionEntry>> {
        self.sessions
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // `sessions.remove(id, sessionObject)`: only the caller that removes this very session owns
    // its teardown.
    fn remove_session(&self, session_object: &Arc<SessionObject>) -> Option<SessionEntry> {
        let mut sessions = self.write_sessions();
        let same = sessions
            .get(session_object.get_session_id())
            .is_some_and(|entry| Arc::ptr_eq(&entry.session_object, session_object));
        if same {
            sessions.remove(session_object.get_session_id())
        } else {
            None
        }
    }

    /// `createSession(SessionDto)`: the bot scheduler's entry, without an attempt id.
    pub fn create_session(
        self: &Arc<Self>,
        session_dto: &SessionDto,
    ) -> Result<Arc<SessionObject>, SessionError> {
        self.create_session_object(session_dto)
    }

    /// `createSession(attemptId, sessionDto)`: idempotent per attempt id, and waits for the first
    /// tick before it reports the session ready.
    pub fn create_session_for_attempt(
        self: &Arc<Self>,
        attempt_id: Option<&str>,
        session_dto: &SessionDto,
    ) -> Result<SessionCreationResult, SessionError> {
        let _synchronized = lock(&self.create_lock);
        let Some(attempt_id) = attempt_id.filter(|id| !id.trim().is_empty()) else {
            return Err(SessionError::IllegalArgument(
                "attemptId must not be blank".to_string(),
            ));
        };

        let existing_session_id = lock(&self.session_ids_by_attempt_id)
            .get(attempt_id)
            .cloned();
        if let Some(existing_session_id) = existing_session_id {
            if session_dto.session_id.as_deref() != Some(existing_session_id.as_str()) {
                return Err(SessionError::IllegalArgument(
                    "attemptId is already associated with another session".to_string(),
                ));
            }
            let map_type = self
                .read_sessions()
                .get(&existing_session_id)
                .map(|entry| entry.session_object.get_map());
            return Ok(SessionCreationResult {
                attempt_id: attempt_id.to_string(),
                ready: self.is_session_active(&existing_session_id),
                session_id: existing_session_id,
                map_type,
            });
        }

        let session_id = session_dto.session_id.clone().unwrap_or_default();
        if self.read_sessions().contains_key(&session_id) {
            return Err(SessionError::IllegalArgument(
                "sessionId already exists".to_string(),
            ));
        }

        let created = self.create_session_object(session_dto)?;
        lock(&self.session_ids_by_attempt_id).insert(attempt_id.to_string(), session_id.clone());
        Ok(SessionCreationResult {
            attempt_id: attempt_id.to_string(),
            ready: self.await_session_ready(&session_id),
            session_id,
            map_type: Some(created.get_map()),
        })
    }

    // isSessionActive() is only true once the loop thread is ticking, so the lobby would
    // otherwise race the thread start and be told a brand new session is not ready. Wait for the
    // first tick instead; a timeout leaves the session in place and reports not-ready so the
    // lobby can retry with the same attemptId.
    fn await_session_ready(&self, session_id: &str) -> bool {
        let Some(handle) = self
            .read_sessions()
            .get(session_id)
            .map(|entry| entry.handle.clone())
        else {
            return false;
        };
        let started = handle.await_start(self.start_timeout);
        if !started {
            warn!(
                "[Session] Loop did not start within PT{}S; sessionId: {}",
                self.start_timeout.as_secs_f64(),
                session_id
            );
        }
        started
    }

    fn create_session_object(
        self: &Arc<Self>,
        session_dto: &SessionDto,
    ) -> Result<Arc<SessionObject>, SessionError> {
        if session_dto
            .start_protocol_version
            .is_some_and(|v| v != 0 && v != 1)
        {
            return Err(SessionError::IllegalArgument(
                "Unsupported startProtocolVersion".to_string(),
            ));
        }
        let session_object = self
            .session_object_factory
            .create_session_object(session_dto)?;
        let session_id = session_object.get_session_id().to_string();
        let session_type = session_object.get_session_type();
        let recorded = session_type != SessionType::Playground && !session_id.contains("debug");
        let tick_rate = session_dto
            .tick_rate
            .unwrap_or_else(|| self.game_loop_factory.default_tick_rate());

        let start_gate = (session_dto.start_protocol_version == Some(1)).then(|| {
            crate::session::start_gate::StartGate::new(
                [
                    session_object.get_left_user_id(),
                    session_object.get_right_user_id(),
                ],
                std::time::Instant::now(),
            )
        });
        let entry = SessionEntry {
            session_object: session_object.clone(),
            handle: GameLoopHandle::new(),
            statistics: self.statistic_service.new_recorder(),
            bot_presence: BotPresence::new(),
            end_persistence: EndPersistence::new(self.teardown_executor.clone(), &session_id),
            tick_rate,
            start_gate,
        };

        let (setup_sender, setup_receiver) = mpsc::channel::<Result<(), String>>();
        let (start_sender, start_receiver) = mpsc::channel::<bool>();
        let builder = LoopBuilder {
            service: self.clone(),
            entry: entry.clone(),
            tick_rate: session_dto.tick_rate,
        };
        let spawned = spawn_loop_thread(
            format!("game-loop-{session_id}"),
            entry.handle.clone(),
            move || {
                let built = catch_unwind(AssertUnwindSafe(|| builder.build()));
                match built {
                    Ok(body) => {
                        let _ = setup_sender.send(Ok(()));
                        // Java starts the thread only after the session is registered.
                        if start_receiver.recv() == Ok(true) {
                            body
                        } else {
                            resume_unwind(Box::new("session creation was abandoned"))
                        }
                    }
                    Err(payload) => {
                        let _ = setup_sender.send(Err(panic_message(payload.as_ref())));
                        resume_unwind(payload)
                    }
                }
            },
        );
        if let Err(spawn_error) = spawned {
            session_object.close_ping_checker();
            if recorded {
                self.store.record_start(
                    &session_id,
                    session_object.get_left_user_id(),
                    session_object.get_right_user_id(),
                    recorded_session_type(session_type),
                );
                self.store.record_end(
                    &session_id,
                    GameSessionStatus::Abandoned,
                    Some(START_FAILED_REASON),
                    None,
                    None,
                );
            }
            return Err(SessionError::internal(spawn_error));
        }

        match setup_receiver.recv_timeout(LOOP_SETUP_TIMEOUT) {
            Ok(Ok(())) => {}
            Ok(Err(message)) => {
                session_object.close_ping_checker();
                return Err(if message.starts_with("Unknown scenarioId") {
                    SessionError::IllegalArgument(message)
                } else {
                    SessionError::internal(message)
                });
            }
            Err(_) => {
                let _ = start_sender.send(false);
                session_object.close_ping_checker();
                return Err(SessionError::internal(format!(
                    "the loop of session {session_id} was not built in time"
                )));
            }
        }

        if recorded {
            match self.statistic_service.create_builder(&session_object) {
                Ok(statistic_builder) => entry.statistics.set_builder(statistic_builder),
                Err(failure) => {
                    let _ = start_sender.send(false);
                    session_object.close_ping_checker();
                    return Err(failure.into());
                }
            }
            self.store.record_start(
                &session_id,
                session_object.get_left_user_id(),
                session_object.get_right_user_id(),
                recorded_session_type(session_type),
            );
        }

        self.write_sessions().insert(session_id.clone(), entry);
        let _ = start_sender.send(true);
        self.submit_session_num_change();
        info!(
            "[Session] Session created; sessionId: {}, map: {}",
            session_id,
            session_object.get_map().name()
        );
        Ok(session_object)
    }

    pub fn is_session_active(&self, session_id: &str) -> bool {
        self.read_sessions()
            .get(session_id)
            .is_some_and(SessionEntry::is_running)
    }

    /// `onLoopTerminated`, run on the loop thread when the loop ends however it ends.
    ///
    /// Taking the session out of the registry decides who owns the teardown against the watchdog,
    /// and closing the ping checker and publishing the session count release what this server
    /// holds in memory, so they stay on the loop thread and ahead of the watchdog. What follows
    /// only writes to the database and the lobby; it runs on the teardown executor so that a
    /// session's end does not hold its loop thread for a dozen round trips. It waits for the
    /// rating and user status writes `handle_game_end` started, which ran first when all of this
    /// was inline.
    pub fn on_loop_terminated(
        self: &Arc<Self>,
        session_object: &Arc<SessionObject>,
        loser: Option<Master>,
        winner_id: i64,
        end_reason: Option<&'static str>,
    ) {
        let session_id = session_object.get_session_id();
        // The watchdog reaps stuck sessions through the same removal; whichever caller wins the
        // remove owns the teardown, so a zombie loop thread that wakes up after being reaped must
        // not record a second result or free the users again.
        let Some(entry) = self.remove_session(session_object) else {
            info!(
                "[Session] Loop terminated after the session was already reaped; sessionId: {}",
                session_id
            );
            return;
        };
        session_object.close_ping_checker();
        self.submit_session_num_change();

        let session_type = session_object.get_session_type();
        if session_type == SessionType::Playground {
            lock(&self.session_ids_by_attempt_id).retain(|_, id| id != session_id);
            return;
        }

        let service = self.clone();
        let session_object = session_object.clone();
        entry.end_persistence.clone().then_run(Box::new(move || {
            service.persist_session_end(&session_object, &entry, loser, winner_id, end_reason);
        }));
    }

    fn persist_session_end(
        &self,
        session_object: &Arc<SessionObject>,
        entry: &SessionEntry,
        loser: Option<Master>,
        winner_id: i64,
        end_reason: Option<&str>,
    ) {
        let session_id = session_object.get_session_id();
        let session_type = session_object.get_session_type();

        if let Some(gate) = &entry.start_gate {
            if !gate.is_running() {
                gate.fail();
                self.store.record_end(
                    session_id,
                    GameSessionStatus::Abandoned,
                    gate.cancellation(),
                    None,
                    None,
                );
                self.notify_lobby_session_ended(session_object);
                for user in [
                    session_object.get_left_user_id(),
                    session_object.get_right_user_id(),
                ]
                .into_iter()
                .filter(|id| *id > 0)
                {
                    if let Err(error) = self.store.mark_online(user) {
                        warn!("[SessionStart] 사용자 상태 복구 실패; userId: {user}: {error}");
                    }
                }
                return;
            }
        }
        let statistic_game_id =
            match self
                .statistic_service
                .save_game_result(entry, loser, session_type)
            {
                Ok(statistic_game_id) => statistic_game_id,
                Err(failure) => {
                    warn!(
                        "[Session] Failed to save game statistics; sessionId: {}: {}",
                        session_id, failure
                    );
                    None
                }
            };

        self.store.record_end(
            session_id,
            if loser.is_none() {
                GameSessionStatus::Draw
            } else {
                GameSessionStatus::Completed
            },
            end_reason,
            None,
            statistic_game_id,
        );

        self.notify_lobby_session_ended(session_object);

        if loser.is_none() {
            info!(
                "[Session] Session ended with no winner; sessionId: {}",
                session_id
            );
            return;
        }

        // A PVE win was already recorded when the result was decided (on_result_decided).
        if !session_id.contains("debug") && winner_id >= 0 {
            if let Err(failure) = self.store.increment_total_wins(winner_id) {
                warn!(
                    "[Session] Failed to count the win; sessionId: {}, winnerId: {}: {}",
                    session_id, winner_id, failure
                );
            }
            self.advance_novice_progress_after_hospitality_win(session_object, winner_id);
        }

        info!("[Session] Session removed; sessionId: {}", session_id);
    }

    /// The intended difference from Java (AGENTS.md section 6): when a PVE match ends with the
    /// player winning, the cleared stage is written as soon as the result is decided, before the
    /// result goes out, the statistics are saved and the lobby is told. Java wrote it last, and
    /// on a slow host the client reloaded the adventure list with the next stage still locked.
    pub fn on_result_decided(&self, session_object: &SessionObject, loser: Option<Master>) {
        if session_object.get_session_type() != SessionType::PVE
            || loser != Some(Master::RightPlayer)
            || session_object.get_session_id().contains("debug")
        {
            return;
        }
        if let Err(failure) = self.store.mark_scenario_finished(
            session_object.get_left_user_id(),
            session_object.get_scenario_id(),
        ) {
            warn!(
                "[Session] Failed to mark the scenario finished; sessionId: {}: {}",
                session_object.get_session_id(),
                failure
            );
        }
    }

    // Called by the watchdog for a session whose loop stopped ticking. Winning the remove makes
    // this the owner of the teardown (see on_loop_terminated); everything a normal end would
    // release is released here, because the loop thread may never run its own teardown. The
    // thread itself is only woken best-effort, so the record, the lobby ticket and the users must
    // not depend on it.
    pub fn reap_stuck_session(
        &self,
        session_object: &Arc<SessionObject>,
        end_detail: &str,
    ) -> bool {
        let session_id = session_object.get_session_id();
        let Some(entry) = self.remove_session(session_object) else {
            return false;
        };
        session_object.close_ping_checker();
        self.submit_session_num_change();

        if session_object.get_session_type() == SessionType::Playground {
            entry.handle.close();
            entry.handle.interrupt_loop_thread();
            return true;
        }

        let statistic_game_id = match self
            .statistic_service
            .save_abandoned_game_result(&entry, session_object.get_session_type())
        {
            Ok(statistic_game_id) => statistic_game_id,
            Err(failure) => {
                warn!(
                    "[Session] Failed to save abandoned game statistics; sessionId: {}: {}",
                    session_id, failure
                );
                None
            }
        };

        self.store.record_end(
            session_id,
            GameSessionStatus::Abandoned,
            Some(LOOP_STUCK_REASON),
            Some(end_detail),
            statistic_game_id,
        );

        self.notify_lobby_session_ended(session_object);
        for user_id in [
            session_object.get_left_user_id(),
            session_object.get_right_user_id(),
        ] {
            if let Err(failure) = self.store.mark_online(user_id) {
                warn!(
                    "[Session] Failed to mark a reaped user online; userId: {}: {}",
                    user_id, failure
                );
            }
        }

        entry.handle.close();
        entry.handle.interrupt_loop_thread();

        error!("[Session] Reaped stuck session; sessionId: {}", session_id);
        true
    }

    /// Moves the winner along the tutorial when the opponent they beat was the hospitality bot.
    ///
    /// Only on a win. The bot holds back by exactly this number, so a player who is losing is not
    /// someone to give less help to - and because it eases off the further behind they are, they
    /// get there eventually. A session that ends without a winner, including one the watchdog
    /// reaps, leaves the player where they were: they replay the match rather than skipping it.
    fn advance_novice_progress_after_hospitality_win(
        &self,
        session_object: &SessionObject,
        winner_id: i64,
    ) {
        if session_object.get_session_type() != SessionType::Practice {
            return;
        }
        let loser_id = if winner_id == session_object.get_left_user_id() {
            session_object.get_right_user_id()
        } else {
            session_object.get_left_user_id()
        };
        if !Self::is_hospitality_bot(session_object, loser_id) {
            return;
        }
        // The player stays where they were and meets the tutorial opponent again on the same
        // terms. That is a repeated match, not a broken account, and it must not take the
        // teardown with it.
        if let Err(failure) = self.store.advance_novice_progress(winner_id) {
            warn!(
                "[Session] Failed to advance novice progress; sessionId: {}: {}",
                session_object.get_session_id(),
                failure
            );
        }
    }

    // The persona was loaded when the session was created; this runs on the loop thread, which
    // must not wait on the database.
    fn is_hospitality_bot(session_object: &SessionObject, participant_id: i64) -> bool {
        participant_id < 0 && session_object.get_bot_persona(participant_id).hospitality
    }

    // The lobby's match ticket lives in Redis and stays MATCHED until it hears the session ended,
    // which would silently swallow the player's next queue attempt. The lobby reconciler is the
    // safety net, so a failed notification is tolerable here; a failed teardown is not.
    fn notify_lobby_session_ended(&self, session_object: &SessionObject) {
        let session_id = session_object.get_session_id();
        if session_id.contains("debug") {
            return;
        }
        self.lobby.notify_session_ended(session_id);
    }

    pub fn get_session_entry(&self, session_id: &str) -> Option<SessionEntry> {
        self.read_sessions().get(session_id).cloned()
    }

    pub fn get_session_object(&self, session_id: &str) -> Option<Arc<SessionObject>> {
        self.read_sessions()
            .get(session_id)
            .map(|entry| entry.session_object.clone())
    }

    /// Snapshot for monitoring sweeps.
    pub fn get_session_entries(&self) -> Vec<SessionEntry> {
        self.read_sessions().values().cloned().collect()
    }

    pub fn get_active_sessions(&self) -> usize {
        self.read_sessions()
            .values()
            .filter(|entry| entry.is_running())
            .count()
    }

    pub fn get_health_log(&self) -> String {
        let joined: Vec<String> = self
            .read_sessions()
            .values()
            .map(|entry| entry.session_object.to_string())
            .collect();
        format!(
            "Sessions: num :{} | {}",
            self.get_active_sessions(),
            joined.join("\n")
        )
    }

    /// User ids on either side of a session this server holds right now.
    pub fn get_participant_user_ids(&self) -> HashSet<i64> {
        let mut user_ids = HashSet::new();
        for entry in self.read_sessions().values() {
            user_ids.insert(entry.session_object.get_left_user_id());
            user_ids.insert(entry.session_object.get_right_user_id());
        }
        user_ids
    }

    pub fn find_by_user_id(&self, user_id: i64) -> Option<Arc<SessionObject>> {
        self.read_sessions()
            .values()
            .find(|entry| {
                entry.session_object.get_left_user_id() == user_id
                    || entry.session_object.get_right_user_id() == user_id
            })
            .map(|entry| entry.session_object.clone())
    }

    pub fn clear_sessions(&self) {
        self.write_sessions().clear();
        lock(&self.session_ids_by_attempt_id).clear();
    }

    /// Fires the ping timeouts that are due in every session. Java's `PingChecker` schedules each
    /// timeout on its own scheduler; the server sweeps them instead.
    pub fn poll_ping_timeouts(&self) {
        for entry in self.get_session_entries() {
            if entry
                .start_gate
                .as_ref()
                .is_none_or(|gate| gate.is_running())
            {
                entry.session_object.poll_ping_timeouts();
            }
        }
    }

    // Ordered oldest first. Without an explicit sort the order is hash order over random UUID
    // keys, so "the room near the top of the admin list" would mean nothing reproducible.
    pub fn get_all_active_sessions_info(&self, base_url: &str) -> Vec<RoomInfoDto> {
        let mut running: Vec<Arc<SessionObject>> = self
            .read_sessions()
            .values()
            .filter(|entry| entry.is_running())
            .map(|entry| entry.session_object.clone())
            .collect();
        running.sort_by(|a, b| {
            a.get_created_at()
                .cmp(&b.get_created_at())
                .then_with(|| a.get_session_id().cmp(b.get_session_id()))
        });
        running
            .iter()
            .map(|session_object| RoomInfoDto {
                session_id: Some(session_object.get_session_id().to_string()),
                left_user_id: Some(session_object.get_left_user_id()),
                right_user_id: Some(session_object.get_right_user_id()),
                server_url: Some(base_url.to_string()),
                created_at: Some(format_instant(session_object.get_created_at())),
                map_type: Some(to_wire_map(session_object.get_map())),
            })
            .collect()
    }
}

pub fn to_wire_map(map: GameMap) -> ac_protocol::common::GameMap {
    use ac_protocol::common::GameMap as Wire;
    match map {
        GameMap::Grassland => Wire::Grassland,
        GameMap::River => Wire::River,
        GameMap::Fortress => Wire::Fortress,
        GameMap::Gate => Wire::Gate,
        GameMap::Forest => Wire::Forest,
    }
}

/// What the loop thread needs to build and start one session.
struct LoopBuilder {
    service: Arc<SessionService>,
    entry: SessionEntry,
    tick_rate: Option<i32>,
}

impl LoopBuilder {
    fn build(self) -> Box<dyn GameLoopBody> {
        let LoopBuilder {
            service,
            entry,
            tick_rate,
        } = self;
        let session_object = entry.session_object.clone();
        let decided_service = service.clone();
        let decided_session = session_object.clone();
        let mut body = service.game_loop_factory.create(LoopSpec {
            handle: entry.handle.clone(),
            session_object: session_object.clone(),
            tick_rate,
            statistics: entry.statistics.clone(),
            bot_presence: entry.bot_presence.clone(),
            end_persistence: entry.end_persistence.clone(),
            on_result_decided: Box::new(move |loser| {
                decided_service.on_result_decided(&decided_session, loser)
            }),
        });

        let game_context = Rc::downgrade(body.game_loop().get_game_context());
        let terminated_session = session_object.clone();
        let on_terminated = Box::new(move || {
            let (loser, winner_id, end_reason) = game_context
                .upgrade()
                .and_then(|game_context| game_context.try_get_result_checker())
                .map(|result_checker| {
                    (
                        result_checker.get_loser(),
                        result_checker.get_winner_id(),
                        result_checker.get_end_reason(),
                    )
                })
                .unwrap_or((None, terminated_session.get_left_user_id(), None));
            service.on_loop_terminated(&terminated_session, loser, winner_id, end_reason);
        });
        body.init(session_object.clone(), Some(on_terminated));
        if let Some(gate) = entry.start_gate {
            return Box::new(crate::session::start_loop::StartLoop::new(
                body,
                gate,
                session_object,
                entry.statistics,
            ));
        }
        // `Box<dyn SessionLoop>` to `Box<dyn GameLoopBody>`.
        Box::new(StartedLoop(body))
    }
}

struct StartedLoop(Box<dyn crate::session::util::game_loop_factory::SessionLoop>);

impl GameLoopBody for StartedLoop {
    fn game_loop(&self) -> &ac_sim::game::service::game_loop::GameLoop {
        self.0.game_loop()
    }

    fn game_loop_mut(&mut self) -> &mut ac_sim::game::service::game_loop::GameLoop {
        self.0.game_loop_mut()
    }

    fn update(&mut self) {
        self.0.update();
    }

    fn handle_game_end(&mut self) {
        self.0.handle_game_end();
    }
}
