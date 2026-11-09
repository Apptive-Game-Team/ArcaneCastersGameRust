//! Port of `J/local/LocalSessionService.java`.

use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ac_protocol::session::dto::session_dto::SessionDto;
use serde::Serialize;
use tracing::{info, warn};

use super::local_database::LocalDatabase;
use super::local_session_request::{LocalSessionRequest, ValidatedLocalSession};
use super::local_statistic_service::LocalStatisticService;
use super::local_token_jwt_decoder::LocalTokenJwtDecoder;
use crate::exception::global_exception_handler::AppError;
use crate::session::service::session_service::SessionService;

pub const MAXIMUM_TICK_RATE: i32 = 1000;
const STOP_TIMEOUT: Duration = Duration::from_secs(3);
const STOP_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Response of `POST /api/local/sessions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSessionResponse {
    pub session_id: String,
    pub web_socket_url: String,
    pub supports_card_hover_pause: bool,
}

/// Creates the one session a locally hosted server runs, from the session the lobby issued to
/// the client (root plan, local hosting contracts, section 4).
///
/// The lobby has already decided everything a shared server's lobby call would carry: the
/// session id, the bot, the scenario, the player's deck and owned magics. This writes the player
/// into the in-memory database so the ordinary Practice and PVE paths find them exactly as they
/// would find a player in the shared database, then creates the session through
/// [`SessionService`].
pub struct LocalSessionService {
    session_service: Arc<SessionService>,
    local_statistic_service: Arc<LocalStatisticService>,
    local_token_jwt_decoder: Arc<LocalTokenJwtDecoder>,
    local_database: Arc<LocalDatabase>,
    port: AtomicU16,
    // Java's `synchronized` on create and abandonRunningSessions.
    lock: Mutex<()>,
}

impl LocalSessionService {
    pub fn new(
        session_service: Arc<SessionService>,
        local_statistic_service: Arc<LocalStatisticService>,
        local_token_jwt_decoder: Arc<LocalTokenJwtDecoder>,
        local_database: Arc<LocalDatabase>,
    ) -> Self {
        Self {
            session_service,
            local_statistic_service,
            local_token_jwt_decoder,
            local_database,
            port: AtomicU16::new(0),
            lock: Mutex::new(()),
        }
    }

    /// `onApplicationEvent(WebServerInitializedEvent)`.
    pub fn set_port(&self, port: u16) {
        self.port.store(port, Ordering::Release);
    }

    /// Blocks on the session's first tick; call it off the async runtime.
    pub fn create(&self, request: &LocalSessionRequest) -> Result<LocalSessionResponse, AppError> {
        let _synchronized = self
            .lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let session = request
            .validate(MAXIMUM_TICK_RATE)
            .map_err(AppError::IllegalArgument)?;
        if session.static_version.as_deref() != Some(self.local_database.static_version()) {
            warn!(
                "[Local] Session asks for staticVersion {} but {} is loaded; sessionId: {}",
                session.static_version.as_deref().unwrap_or("null"),
                self.local_database.static_version(),
                session.session_id
            );
        }

        // A retried request for the session that is already running must not end it.
        if let Some(existing) = self.session_service.get_session_object(&session.session_id) {
            if existing.get_left_user_id() == session.left_user_id {
                self.local_token_jwt_decoder
                    .set_member_id(session.left_user_id);
                return Ok(self.response(&session.session_id));
            }
            return Err(AppError::IllegalArgument(
                "sessionId already belongs to another player".to_string(),
            ));
        }

        self.abandon_running_sessions_locked();
        if self
            .local_database
            .count_known_magics(&session.left_deck_card_ids)
            != distinct_count(&session.left_deck_card_ids)
        {
            return Err(AppError::IllegalArgument(
                "leftDeckCardIds contains a magic the static data does not have".to_string(),
            ));
        }
        self.local_database
            .write_player(
                session.left_user_id,
                session.novice_progress,
                &session.owned_magic_ids,
                &session.left_deck_card_ids,
            )
            .map_err(|error| AppError::internal(error.0))?;
        // The token speaks for this player from now on, including the WebSocket connection the
        // client opens right after this response.
        self.local_token_jwt_decoder
            .set_member_id(session.left_user_id);

        let session_dto = to_session_dto(&session)?;
        self.local_statistic_service
            .expect_result(&session.session_id);
        let created = self
            .session_service
            .create_session_for_attempt(Some(&session.session_id), &session_dto);
        let result = match created {
            Ok(result) => result,
            Err(error) => {
                self.local_statistic_service.forget(&session.session_id);
                return Err(error.into());
            }
        };
        if !result.ready {
            warn!(
                "[Local] Session loop has not started yet; sessionId: {}",
                session.session_id
            );
        }
        info!(
            "[Local] Session created; sessionId: {}, type: {}, tickRate: {}",
            session.session_id,
            session_type_name(&session),
            session.tick_rate
        );
        Ok(self.response(&session.session_id))
    }

    /// Ends every running session as ABANDONED and waits up to a few seconds for their loops to
    /// finish, so their `matchResult` lines are written before this returns.
    pub fn abandon_running_sessions(&self) {
        let _synchronized = self
            .lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.abandon_running_sessions_locked();
    }

    fn abandon_running_sessions_locked(&self) {
        let running = self.session_service.get_session_entries();
        for entry in &running {
            let session_id = entry.session_object.get_session_id();
            self.local_statistic_service.mark_abandoned(session_id);
            entry.handle.close();
            entry.handle.interrupt_loop_thread();
            info!("[Local] Ending running session; sessionId: {}", session_id);
        }
        let deadline = Instant::now() + STOP_TIMEOUT;
        for entry in &running {
            let session_id = entry.session_object.get_session_id();
            while self
                .local_statistic_service
                .has_unreported_result(session_id)
                && Instant::now() < deadline
            {
                std::thread::sleep(STOP_POLL_INTERVAL);
            }
        }
    }

    fn response(&self, session_id: &str) -> LocalSessionResponse {
        LocalSessionResponse {
            session_id: session_id.to_string(),
            supports_card_hover_pause: true,
            web_socket_url: format!("ws://127.0.0.1:{}/ws", self.port.load(Ordering::Acquire)),
        }
    }
}

fn distinct_count(magic_ids: &[i64]) -> usize {
    magic_ids
        .iter()
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

fn session_type_name(session: &ValidatedLocalSession) -> &'static str {
    match session.session_type {
        ac_protocol::common::SessionType::Pve => "PVE",
        _ => "Practice",
    }
}

fn to_session_dto(session: &ValidatedLocalSession) -> Result<SessionDto, AppError> {
    SessionDto::new(
        Some(session.session_id.clone()),
        Some(session.left_user_id),
        Some(session.right_user_id),
        Some(session.session_type),
        session.scenario_id,
        Some(session.left_deck_card_ids.clone()),
        None,
        Some(session.tick_rate),
    )
    .map_err(|error| AppError::IllegalArgument(error.to_string()))
}
