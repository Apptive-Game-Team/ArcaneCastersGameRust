//! 확정 입력만 중계한다. 전투 결과나 보상은 클라이언트 보고로 승인하지 않는다.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::app_state::AppState;
use crate::lockstep_checkpoint::{CheckpointLedger, StateCheckpoint};
#[path = "lockstep_persistence.rs"]
mod persistence;

use crate::auth::config::web_security_config::{RequestContext, WORDONLINE_SERVER, pre_authorize};
use crate::bot::llm::bot_decision_source_factory::BotDecisionSourceFactory;
use crate::lockstep_model::{ModelEvent, ModelGateway, ModelRequest, SIMULATION_VERSION_MODEL};
use crate::websocket::simple_broker::SimpMessagingTemplate;

const STEP: Duration = Duration::from_millis(50);
pub const SIMULATION_VERSION: &str = "lockstep-v1";
const INPUT_TIMEOUT: Duration = Duration::from_secs(30);
const RETENTION: Duration = Duration::from_secs(1800);
const MAX_TICKS: usize = 12_000;
const MAX_LOG_BYTES: usize = 2 * 1024 * 1024;
pub const INPUT_PREFIX: &str = "/app/lockstep/";
pub const TOPIC_PREFIX: &str = "/game/lockstep/";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CommandKind {
    Cast,
    SelectCard,
    UnselectCard,
    Emote,
}

fn cast_kind() -> CommandKind {
    CommandKind::Cast
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CastCommand {
    #[serde(default = "cast_kind")]
    pub kind: CommandKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emote: Option<String>,
    pub magic_id: i64,
    pub x_raw: i64,
    pub z_raw: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InputBatch {
    pub tick: u32,
    pub commands: Vec<CastCommand>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_requests: Option<Vec<ModelRequest>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmedFrame {
    pub session_id: String,
    pub tick: u32,
    pub inputs: [Vec<CastCommand>; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_events: Option<Vec<ModelEvent>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateRequest {
    pub participants: [i64; 2],
    pub simulation_version: String,
    pub initial_state: Value,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateBattleRequest {
    pub attempt_id: String,
    pub session_id: String,
    pub participants: [i64; 2],
    pub simulation_version: String,
    pub session_type: ac_sim::game::domain::session_type::SessionType,
    pub scenario_id: Option<i64>,
    pub left_deck: Option<Vec<i64>>,
    pub right_deck: Option<Vec<i64>>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStart {
    pub session_id: String,
    pub participants: [i64; 2],
    pub simulation_version: String,
    pub initial_state_json: String,
    pub initial_hash: String,
    pub tick_rate: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_hash_version: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct History {
    session_id: String,
    from_tick: u32,
    next_tick: u32,
    confirmed_count: u32,
    frames: Vec<ConfirmedFrame>,
    ended: Option<&'static str>,
}

struct Session {
    published_ended: Option<&'static str>,
    pending_persistence: Option<persistence::PendingPersistence>,
    placement_instance_id: Option<String>,
    checkpoints: CheckpointLedger,
    durable: bool,
    published: bool,
    revision: i64,
    staged_frame: Option<ConfirmedFrame>,
    model_admitted: bool,
    cleanup_done: bool,
    frozen_models: Vec<(usize, String)>,
    completion_gate: Arc<tokio::sync::Mutex<()>>,
    verified: Option<Arc<crate::lockstep_verifier::VerifiedBattle>>,
    creation_request: Option<CreateBattleRequest>,
    start: SessionStart,
    created: Instant,
    created_at: SystemTime,
    last_progress: Instant,
    pending: [Option<InputBatch>; 2],
    model: Option<ModelGateway>,
    pending_model_events: Vec<ModelEvent>,
    history: Vec<ConfirmedFrame>,
    log_bytes: usize,
    ended: Option<&'static str>,
}

impl Session {
    fn visible_ended(&self) -> Option<&'static str> {
        if self.durable {
            self.published_ended
        } else {
            self.ended
        }
    }

    fn authorize_view(
        &self,
        principal: &crate::auth::domain::principal_details::PrincipalDetails,
    ) -> Result<(), &'static str> {
        let uid = principal
            .member_id
            .filter(|id| *id > 0)
            .ok_or("not a human participant")?;
        if principal.has_any_authority(&crate::auth::config::web_security_config::ADMINS) {
            return Ok(());
        }
        self.slot(uid).map(|_| ())
    }

    fn slot(&self, uid: i64) -> Result<usize, &'static str> {
        if uid <= 0 {
            return Err("not a human participant");
        }
        self.start
            .participants
            .iter()
            .position(|id| *id == uid)
            .ok_or("not a participant")
    }

    fn submit(&mut self, uid: i64, batch: InputBatch) -> Result<(), &'static str> {
        let slot = self.slot(uid)?;
        let model_protocol = self.start.simulation_version == SIMULATION_VERSION_MODEL;
        if !model_protocol && batch.model_requests.is_some() {
            return Err("model requests require lockstep-v2");
        }
        let requests = batch.model_requests.as_deref().unwrap_or_default();
        if requests.len() > crate::lockstep_model::MAX_REQUESTS_PER_BATCH {
            return Err("too many model requests");
        }
        for request in requests {
            request.validate()?;
            if self.start.participants[request.slot] >= 0 {
                return Err("model request must target a bot");
            }
        }
        if self.ended.is_some() || self.verified.is_some() {
            return Err("session ended");
        }
        if batch.commands.len() > 16
            || batch.commands.iter().any(|command| {
                if command.kind == CommandKind::Emote {
                    return command.magic_id != 0
                        || command.x_raw != 0
                        || command.z_raw != 0
                        || !matches!(
                            command.emote.as_deref(),
                            Some("Laugh" | "Greet" | "Taunt" | "Cry" | "Surprised")
                        );
                }
                command.magic_id <= 0
                    || command.emote.is_some()
                    || !(0..=(18_i64 << 32)).contains(&command.x_raw)
                    || !(0..=(10_i64 << 32)).contains(&command.z_raw)
                    || (command.kind != CommandKind::Cast
                        && (command.x_raw != 0 || command.z_raw != 0))
            })
        {
            return Err("invalid commands");
        }
        let tick = batch.tick as usize;
        if let Some(confirmed) = self.history.get(tick).or_else(|| {
            self.staged_frame
                .as_ref()
                .filter(|frame| frame.tick as usize == tick)
        }) {
            let events = confirmed.model_events.as_deref().unwrap_or_default();
            let admissions: Vec<_> = events
                .iter()
                .filter(|event| matches!(event.kind.as_str(), "accepted" | "rejected"))
                .collect();
            let same_requests = requests.len() == admissions.len()
                && requests.iter().zip(admissions).all(|(request, event)| {
                    request.slot == event.slot
                        && request.generation == event.generation
                        && request.sequence == event.sequence
                        && request.observation_tick == event.observation_tick
                        && event.digest.as_deref() == Some(request.digest.as_str())
                        && event.payload_hash.as_deref() == Some(request.payload_hash.as_str())
                });
            return if confirmed.inputs[slot] == batch.commands && same_requests {
                Ok(())
            } else {
                Err("conflicting confirmed input")
            };
        }
        if tick != self.history.len() {
            return Err("unexpected tick");
        }
        if let Some(frame) = &self.staged_frame {
            return if frame.inputs[slot] == batch.commands {
                Ok(())
            } else {
                Err("conflicting staged input")
            };
        }
        if let Some(previous) = &self.pending[slot] {
            if previous != &batch {
                return Err("conflicting pending input");
            }
        } else {
            if !requests.is_empty() {
                let gateway = self.model.as_mut().ok_or("model provider unavailable")?;
                gateway.validate_requests(requests, batch.tick)?;
                if !self.durable {
                    let events = gateway.admit(requests, batch.tick)?;
                    self.pending_model_events.extend(events);
                }
            }
            self.pending[slot] = Some(batch);
        }
        Ok(())
    }

    fn advance(&mut self, now: Instant) -> Option<ConfirmedFrame> {
        if self.ended.is_some() || self.verified.is_some() {
            return None;
        }
        if now.duration_since(self.last_progress) >= INPUT_TIMEOUT {
            self.ended = Some("inputTimeout");
            return None;
        }
        if self.history.len() >= MAX_TICKS || self.log_bytes >= MAX_LOG_BYTES {
            self.ended = Some("sessionLimit");
            return None;
        }
        if self.start.state_hash_version.is_some() && !self.checkpoints.ready(self.history.len()) {
            return None;
        }
        // 봇과 PVE는 클라이언트에서 계산하므로 네트워크 입력을 기다리지 않는다.
        for slot in 0..2 {
            if self.start.participants[slot] < 0 {
                self.pending[slot] = Some(InputBatch {
                    tick: self.history.len() as u32,
                    commands: vec![],
                    model_requests: None,
                });
            }
        }
        // 지연 후 여러 tick을 한 번에 확정하지 않는다. 조회/재전송은 시간을 연장하지 않는다.
        if now.duration_since(self.last_progress) < STEP || self.pending.iter().any(Option::is_none)
        {
            return None;
        }
        let [Some(left), Some(right)] = self.pending.clone() else {
            return None;
        };
        let model_events = if self.start.simulation_version == SIMULATION_VERSION_MODEL {
            let mut events = std::mem::take(&mut self.pending_model_events);
            if let Some(gateway) = &mut self.model {
                events.extend(gateway.drain(self.history.len() as u32));
            }
            Some(events)
        } else {
            None
        };
        let frame = ConfirmedFrame {
            session_id: self.start.session_id.clone(),
            tick: self.history.len() as u32,
            inputs: [left.commands, right.commands],
            model_events,
        };
        let Ok(encoded) = serde_json::to_vec(&frame) else {
            self.ended = Some("encodingFailure");
            return None;
        };
        if self.log_bytes + encoded.len() > MAX_LOG_BYTES {
            self.ended = Some("sessionLimit");
            return None;
        }
        self.log_bytes += encoded.len();
        self.history.push(frame.clone());
        self.pending = [None, None];
        self.last_progress = now;
        Some(frame)
    }
}

#[derive(Default)]
pub struct LockstepRegistry {
    sessions: Mutex<HashMap<String, Arc<Mutex<Session>>>>,
    creation_gate: tokio::sync::Mutex<()>,
    model_factory: Mutex<Option<Arc<BotDecisionSourceFactory>>>,
    persistence: Mutex<Option<Arc<persistence::Persistence>>>,
    persistence_gate: tokio::sync::Mutex<()>,
}

impl LockstepRegistry {
    pub fn set_model_factory(
        &self,
        factory: Arc<BotDecisionSourceFactory>,
    ) -> Result<(), &'static str> {
        *self
            .model_factory
            .lock()
            .map_err(|_| "model factory unavailable")? = Some(factory);
        Ok(())
    }
    pub fn append_active_rooms(
        &self,
        rooms: &mut Vec<ac_protocol::session::dto::room_info_dto::RoomInfoDto>,
        server_url: &str,
    ) -> Result<(), &'static str> {
        use crate::session::util::instant_format::format_instant;
        use ac_protocol::session::dto::room_info_dto::RoomInfoDto;

        let sessions = self.sessions.lock().map_err(|_| "registry unavailable")?;
        for session in sessions.values() {
            let session = session.lock().map_err(|_| "session unavailable")?;
            if session.visible_ended().is_some() {
                continue;
            }
            let initial: Value = serde_json::from_str(&session.start.initial_state_json)
                .map_err(|_| "invalid initial state")?;
            let map_type = initial
                .get("map")
                .and_then(Value::as_str)
                .map(|map| serde_json::from_value(Value::String(map.to_ascii_uppercase())))
                .transpose()
                .map_err(|_| "invalid map")?;
            rooms.push(RoomInfoDto {
                session_id: Some(session.start.session_id.clone()),
                left_user_id: Some(session.start.participants[0]),
                right_user_id: Some(session.start.participants[1]),
                server_url: Some(server_url.to_owned()),
                created_at: Some(format_instant(session.created_at)),
                map_type,
                lockstep_simulation_version: Some(session.start.simulation_version.clone()),
            });
        }
        rooms.sort_by(|a, b| {
            a.created_at
                .as_deref()
                .map(|value| value.trim_end_matches('Z'))
                .cmp(
                    &b.created_at
                        .as_deref()
                        .map(|value| value.trim_end_matches('Z')),
                )
                .then(a.session_id.cmp(&b.session_id))
        });
        Ok(())
    }

    fn find(&self, id: &str) -> Result<Arc<Mutex<Session>>, &'static str> {
        if self
            .persistence
            .lock()
            .map_err(|_| "persistence unavailable")?
            .as_ref()
            .is_some_and(|persistence| {
                persistence
                    .lease_lost
                    .load(std::sync::atomic::Ordering::Acquire)
            })
        {
            return Err("server lease lost");
        }
        self.sessions
            .lock()
            .map_err(|_| "registry unavailable")?
            .get(id)
            .cloned()
            .ok_or("unknown session")
    }

    pub fn authorize(&self, id: &str, uid: i64) -> Result<(), &'static str> {
        self.find(id)?
            .lock()
            .map_err(|_| "session unavailable")?
            .slot(uid)
            .map(|_| ())
    }

    pub fn authorize_view(
        &self,
        id: &str,
        principal: &crate::auth::domain::principal_details::PrincipalDetails,
    ) -> Result<(), &'static str> {
        self.find(id)?
            .lock()
            .map_err(|_| "session unavailable")?
            .authorize_view(principal)
    }

    pub fn submit(&self, id: &str, uid: i64, body: &[u8]) -> Result<(), &'static str> {
        let room = self.find(id)?;
        let mut session = room.lock().map_err(|_| "session unavailable")?;
        let limit = if session.start.simulation_version == SIMULATION_VERSION_MODEL {
            256 * 1024
        } else {
            4096
        };
        if body.len() > limit {
            return Err("input too large");
        }
        let batch = serde_json::from_slice(body).map_err(|_| "invalid input")?;
        session.submit(uid, batch)
    }

    fn create(&self, request: CreateRequest, now: Instant) -> Result<SessionStart, &'static str> {
        self.create_named(request, now, None)
    }

    fn retry(&self, request: &CreateBattleRequest) -> Result<Option<SessionStart>, &'static str> {
        let sessions = self.sessions.lock().map_err(|_| "registry unavailable")?;
        for room in sessions.values() {
            let room = room.lock().map_err(|_| "session unavailable")?;
            let same_session = room.start.session_id == request.session_id;
            let same_attempt = room
                .creation_request
                .as_ref()
                .is_some_and(|old| old.attempt_id == request.attempt_id);
            if same_session || same_attempt {
                if room.creation_request.as_ref() != Some(request) {
                    return Err("conflicting creation request");
                }
                return Ok(Some(room.start.clone()));
            }
        }
        Ok(None)
    }

    fn create_named(
        &self,
        request: CreateRequest,
        now: Instant,
        identity: Option<CreateBattleRequest>,
    ) -> Result<SessionStart, &'static str> {
        self.create_named_with_model(request, now, identity, None)
    }

    fn create_named_with_model(
        &self,
        request: CreateRequest,
        now: Instant,
        identity: Option<CreateBattleRequest>,
        model: Option<ModelGateway>,
    ) -> Result<SessionStart, &'static str> {
        if !valid_participants(request.participants)
            || !(request.simulation_version == SIMULATION_VERSION
                || (request.simulation_version == SIMULATION_VERSION_MODEL && identity.is_some()))
        {
            return Err("invalid session");
        }
        let initial =
            serde_json::to_vec(&request.initial_state).map_err(|_| "invalid initial state")?;
        if initial.len() > 128 * 1024 {
            return Err("initial state too large");
        }
        let mut sessions = self.sessions.lock().map_err(|_| "registry unavailable")?;
        let session_id = identity
            .as_ref()
            .map(|value| value.session_id.clone())
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        if sessions.contains_key(&session_id) {
            return Err("session already exists");
        }
        if sessions.len() >= 64 {
            return Err("session capacity reached");
        }
        let start = SessionStart {
            session_id,
            participants: request.participants,
            simulation_version: request.simulation_version,
            initial_hash: format!("{:x}", Sha256::digest(&initial)),
            initial_state_json: String::from_utf8(initial).map_err(|_| "invalid initial state")?,
            tick_rate: 20,
            state_hash_version: identity.as_ref().map(|_| 1),
        };
        let frozen_models = model
            .as_ref()
            .map(ModelGateway::frozen_models)
            .unwrap_or_default();
        sessions.insert(
            start.session_id.clone(),
            Arc::new(Mutex::new(Session {
                placement_instance_id: None,
                published_ended: None,
                pending_persistence: None,
                checkpoints: CheckpointLedger::new(start.participants),
                durable: identity.is_some(),
                published: identity.is_none(),
                revision: 0,
                staged_frame: None,
                model_admitted: false,
                cleanup_done: false,
                frozen_models,
                completion_gate: Arc::new(tokio::sync::Mutex::new(())),
                verified: None,
                creation_request: identity,
                start: start.clone(),
                created: now,
                created_at: SystemTime::now(),
                last_progress: now,
                pending: [None, None],
                model,
                pending_model_events: Vec::new(),
                history: Vec::new(),
                log_bytes: 0,
                ended: None,
            })),
        );
        Ok(start)
    }

    pub fn start(
        self: &Arc<Self>,
        messaging: SimpMessagingTemplate,
        mut shutdown: tokio::sync::watch::Receiver<bool>,
    ) {
        let registry = self.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(STEP);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    changed = shutdown.changed() => { if changed.is_err() || *shutdown.borrow() { break; } }
                    _ = interval.tick() => {
                        let now = Instant::now();
                        let rooms = if let Ok(mut sessions) = registry.sessions.lock() {
                            sessions.retain(|_, session| session.lock().is_ok_and(|s| now.duration_since(s.created) < RETENTION));
                            sessions.values().cloned().collect::<Vec<_>>()
                        } else { break; };
                        for room in rooms {
                            if let Ok(mut session) = room.lock() {
                                if session.durable { continue; }
                                if let Some(frame) = session.advance(now) {
                                    // 기록을 먼저 보존한다. 전송 실패는 history 재조회로 복구한다.
                                    let _ = messaging.convert_and_send(&format!("{TOPIC_PREFIX}{}", frame.session_id), &frame);
                                }
                            }
                        }
                    }
                }
            }
        });
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/server/lockstep-sessions", post(create))
        .route("/api/server/lockstep-battles", post(create_battle))
        .route("/api/server/lockstep-matches", post(create_match))
        .route("/api/server/lockstep-battles/{id}/active", get(active))
        .route("/api/lockstep/{id}", get(initial))
        .route("/api/lockstep/{id}/frames", get(history))
        .route("/api/lockstep/{id}/complete", post(complete))
        .route("/api/lockstep/{id}/checkpoint", post(checkpoint))
        .route("/api/lockstep/{id}/abort", post(abort))
        .route("/api/lockstep/{id}/result", get(spectator_result))
}

async fn spectator_result(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    if pre_authorize(&context, &crate::auth::config::web_security_config::ADMINS).is_err()
        || !context
            .principal
            .as_ref()
            .and_then(|p| p.member_id)
            .is_some_and(|uid| uid > 0)
        || !valid_identifier(&id)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(pool) = &state.lockstep_database else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    match ac_data::game::lockstep_result_repository::find_result_for_spectator(pool, &id).await {
        Ok(Some(json)) => match serde_json::from_str::<Value>(&json) {
            Ok(result) => Json(result).into_response(),
            Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        },
        // 참가자의 완료 처리가 저장될 때까지 관전자는 읽기만 재시도한다.
        Ok(None) => StatusCode::ACCEPTED.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn complete(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    let Some(uid) = context.principal.and_then(|p| p.member_id) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    if uid <= 0 || !valid_identifier(&id) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // 완료 결과의 참가자 재조회에는 쓰기 lease가 필요하지 않다.
    if let Some(pool) = &state.lockstep_database {
        match ac_data::game::lockstep_result_repository::find_result_for_member(pool, &id, uid)
            .await
        {
            Ok(Some(saved)) => {
                return match serde_json::from_str::<Value>(&saved) {
                    Ok(result) => Json(result).into_response(),
                    Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
                };
            }
            Ok(None) => {}
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        }
    }
    if state.lockstep.find(&id).is_err() {
        if let Some(pool) = &state.lockstep_database {
            match ac_data::game::lockstep_session_repository::exists_for_member(pool, &id, uid)
                .await
            {
                Ok(false) => return StatusCode::NOT_FOUND.into_response(),
                Ok(true) => {}
                Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
            }
        }
    }
    if state.lockstep_database.is_some() && state.lockstep.ensure_persistence(&state).await.is_err()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let room = match state.lockstep.find(&id) {
        Ok(room) => room,
        Err("unknown session") => return completed_result_after_restart(&state, &id, uid).await,
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    let gate = {
        let session = match room.lock() {
            Ok(session) => session,
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };
        if session.slot(uid).is_err() {
            return StatusCode::FORBIDDEN.into_response();
        }
        if session.creation_request.is_none() {
            return failure("database battle required");
        }
        if session.ended.is_some_and(|ended| ended != "completed") {
            return StatusCode::CONFLICT.into_response();
        }
        session.completion_gate.clone()
    };
    let _completion = gate.lock().await;
    let (Some(pool), Some(verifier)) = (
        &state.lockstep_database,
        &state.config.lockstep_verifier_dll,
    ) else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let (start, frames, elapsed, cached, checkpoints) = {
        let session = match room.lock() {
            Ok(session) => session,
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };
        if session.ended.is_some_and(|ended| ended != "completed") || session.staged_frame.is_some()
        {
            return StatusCode::CONFLICT.into_response();
        }
        if session.start.state_hash_version.is_some() {
            match session.checkpoints.require_complete(session.history.len()) {
                Ok(()) => {}
                Err("checkpoint pending") if !session.history.is_empty() => {
                    return StatusCode::ACCEPTED.into_response();
                }
                Err(_) => return StatusCode::CONFLICT.into_response(),
            }
        }
        (
            session.start.clone(),
            session.history.clone(),
            session.created.elapsed(),
            session.verified.clone(),
            session.checkpoints.agreed(),
        )
    };
    let verified = match cached {
        Some(verified) => verified,
        None => {
            let verified = match crate::lockstep_verifier::verify_with_checkpoints(
                std::path::Path::new(verifier),
                &start,
                &frames,
                &checkpoints,
            )
            .await
            {
                Ok(verified) => Arc::new(verified),
                Err(
                    crate::lockstep_verifier::VerifyError::InvalidReplay
                    | crate::lockstep_verifier::VerifyError::Rejected,
                ) => return StatusCode::CONFLICT.into_response(),
                Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
            };
            let mut session = match room.lock() {
                Ok(session) => session,
                Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
            };
            if session.history.len() != frames.len() {
                return StatusCode::CONFLICT.into_response();
            }
            // 검증이 끝난 입력 이력은 저장 재시도 중에도 바뀌지 않는다.
            session.verified = Some(verified.clone());
            verified
        }
    };
    let result = match state
        .lockstep
        .persist_result(pool, &start, &verified, elapsed)
        .await
    {
        Ok(result) => result,
        Err(ac_data::error::DataError::InvalidArgument(_)) => {
            return StatusCode::CONFLICT.into_response();
        }
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    {
        let mut session = match room.lock() {
            Ok(session) => session,
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };
        session.ended = Some("completed");
    }
    if state.lockstep.persist_current(&room, None).await.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    Json(result).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum AbortReason {
    SimulationFailure,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AbortRequest {
    reason: AbortReason,
}

async fn abort(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
    Json(request): Json<AbortRequest>,
) -> Response {
    let AbortRequest {
        reason: AbortReason::SimulationFailure,
    } = request;
    let Some(principal) = context.principal else {
        return StatusCode::FORBIDDEN.into_response();
    };
    if principal.has_any_authority(&[WORDONLINE_SERVER]) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(uid) = principal.member_id.filter(|uid| *uid > 0) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    if !valid_identifier(&id) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if state.lockstep.ensure_persistence(&state).await.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let room = match state.lockstep.find(&id) {
        Ok(room) => room,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let gate = {
        let session = match room.lock() {
            Ok(session) => session,
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };
        if session.slot(uid).is_err() {
            return StatusCode::FORBIDDEN.into_response();
        }
        session.completion_gate.clone()
    };
    let _guard = gate.lock().await;
    let Some(pool) = &state.lockstep_database else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    // 완료 transaction commit 직후 프로세스가 중단됐어도 저장된 경기의 결과는 바꾸지 않는다.
    match ac_data::game::lockstep_result_repository::find_result_for_member(pool, &id, uid).await {
        Ok(Some(_)) => return StatusCode::NO_CONTENT.into_response(),
        Ok(None) => {}
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
    {
        let mut session = match room.lock() {
            Ok(session) => session,
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };
        if session.ended == Some("completed") {
            return StatusCode::NO_CONTENT.into_response();
        }
        if session.ended.is_none() {
            session.ended = Some("runtimeFailure");
            session.staged_frame = None;
        }
    }
    if state.lockstep.persist_current(&room, None).await.is_err()
        || state
            .lockstep
            .finalize_aborted(&room, &state.messaging_template)
            .await
            .is_err()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn checkpoint(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
    Json(proof): Json<StateCheckpoint>,
) -> Response {
    let Some(uid) = context
        .principal
        .and_then(|p| p.member_id)
        .filter(|uid| *uid > 0)
    else {
        return StatusCode::FORBIDDEN.into_response();
    };
    if !valid_identifier(&id) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if state.lockstep_database.is_some() && state.lockstep.ensure_persistence(&state).await.is_err()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let room = match state.lockstep.find(&id) {
        Ok(room) => room,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let gate = match room.lock() {
        Ok(session) => session.completion_gate.clone(),
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    let _guard = gate.lock().await;
    let outcome = {
        let mut session = match room.lock() {
            Ok(session) => session,
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        };
        if session.slot(uid).is_err() {
            return StatusCode::FORBIDDEN.into_response();
        }
        if session.verified.is_some() || session.ended.is_some() {
            return StatusCode::CONFLICT.into_response();
        }
        let count = session.history.len();
        let outcome = session.checkpoints.submit(uid, proof, count);
        if outcome == Err("desync") {
            session.ended = Some("desync");
        }
        outcome
    };
    if state.lockstep.persist_current(&room, None).await.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    match outcome {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => StatusCode::CONFLICT.into_response(),
    }
}

async fn completed_result_after_restart(state: &AppState, id: &str, uid: i64) -> Response {
    let Some(pool) = &state.lockstep_database else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    match ac_data::game::lockstep_result_repository::find_result_for_member(pool, id, uid).await {
        Ok(Some(json)) => match serde_json::from_str::<serde_json::Value>(&json) {
            Ok(result) => Json(result).into_response(),
            Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        },
        // 다른 참가자의 세션 존재 여부도 노출하지 않는다.
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

fn failure(message: &'static str) -> Response {
    (StatusCode::BAD_REQUEST, message).into_response()
}

async fn create_battle(
    State(state): State<AppState>,
    context: RequestContext,
    Json(request): Json<CreateBattleRequest>,
) -> Response {
    create_battle_inner(state, context, request, false).await
}

async fn create_match(
    State(state): State<AppState>,
    context: RequestContext,
    Json(request): Json<CreateBattleRequest>,
) -> Response {
    create_battle_inner(state, context, request, true).await
}

async fn create_battle_inner(
    state: AppState,
    context: RequestContext,
    request: CreateBattleRequest,
    readiness: bool,
) -> Response {
    use ac_sim::game::domain::session_type::SessionType;
    use ac_sim::game::util::random::{JavaRandom, RandomGenerator};
    if pre_authorize(&context, &[WORDONLINE_SERVER]).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !valid_participants(request.participants)
        || !matches!(
            request.session_type,
            SessionType::PVP | SessionType::Practice | SessionType::PVE
        )
        || (request.session_type != SessionType::PVE && request.scenario_id.is_some())
        || (request.session_type == SessionType::PVE
            && (request.participants[0] <= 0
                || request.participants[1] != -1
                || request.right_deck.is_some()))
        || !matches!(
            request.simulation_version.as_str(),
            SIMULATION_VERSION | SIMULATION_VERSION_MODEL
        )
        || !valid_identifier(&request.session_id)
        || !valid_identifier(&request.attempt_id)
    {
        return failure("invalid battle request");
    }
    if state.lockstep.ensure_persistence(&state).await.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    // 재시도는 DB 재조회나 seed 재생성 없이 최초 결과를 반환한다.
    let _creation = state.lockstep.creation_gate.lock().await;
    match state.lockstep.retry(&request) {
        Ok(Some(start)) => {
            if state
                .lockstep
                .persist_created(&start.session_id)
                .await
                .is_err()
            {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            return creation_response(&state, &request.attempt_id, start, readiness);
        }
        Ok(None) => {}
        Err(error) => return failure(error),
    }
    let Some(pool) = &state.lockstep_database else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let mut snapshot = match ac_data::game::lockstep_snapshot::load_with_scenario(
        pool,
        request.participants[0],
        request.participants[1],
        request.left_deck.as_deref(),
        request.right_deck.as_deref(),
        if request.session_type == SessionType::PVE {
            Some(request.scenario_id.unwrap_or(1))
        } else {
            None
        },
    )
    .await
    {
        Ok(snapshot) => snapshot,
        Err(ac_data::error::DataError::InvalidArgument(_)) => {
            return failure("invalid battle content");
        }
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    if request.session_type == SessionType::PVE {
        snapshot.profiles[1].selected_deck.clear();
    } else if request.simulation_version == SIMULATION_VERSION
        && snapshot.profiles.iter().any(|profile| {
            profile.persona.as_ref().is_some_and(|p| {
                p.persona.brain_type != ac_data::bot::bot_persona::BotBrainType::Rule
            })
        })
    {
        return failure("model bot decisions require a confirmed decision stream");
    }
    let mut random = JavaRandom::from_entropy();
    let seed = random.next_long();
    let mut initial_state = match crate::lockstep_content::initial_state(
        &snapshot,
        request.session_type,
        crate::session::util::session_object_factory::to_sim_map_properties(&state.config.game_map),
        &mut random,
        seed,
    ) {
        Ok(initial) => initial,
        Err(_) => return failure("invalid battle content"),
    };
    let model = if request.simulation_version == SIMULATION_VERSION_MODEL {
        let factory = match state.lockstep.model_factory.lock() {
            Ok(factory) => factory.clone(),
            Err(_) => return failure("model factory unavailable"),
        };
        let fallback = BotDecisionSourceFactory::rule_only();
        let (policies, gateway) = factory
            .as_deref()
            .unwrap_or(&fallback)
            .lockstep_models(&snapshot.profiles);
        initial_state["modelPolicies"] = match serde_json::to_value(policies) {
            Ok(policies) => policies,
            Err(_) => return failure("invalid model policies"),
        };
        gateway
    } else {
        None
    };
    let attempt_id = request.attempt_id.clone();
    match state.lockstep.create_named_with_model(
        CreateRequest {
            participants: request.participants,
            simulation_version: request.simulation_version.clone(),
            initial_state,
        },
        Instant::now(),
        Some(request),
        model,
    ) {
        Ok(start) => {
            if state
                .lockstep
                .persist_created(&start.session_id)
                .await
                .is_err()
            {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            creation_response(&state, &attempt_id, start, readiness)
        }
        Err(error) => failure(error),
    }
}

fn creation_response(
    state: &AppState,
    attempt_id: &str,
    start: SessionStart,
    readiness: bool,
) -> Response {
    if !readiness {
        return Json(start).into_response();
    }
    let map_type = serde_json::from_str::<Value>(&start.initial_state_json)
        .ok()
        .and_then(|initial| {
            initial
                .get("map")
                .and_then(Value::as_str)
                .map(str::to_ascii_uppercase)
        });
    let Some(map_type) = map_type else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let server_url = state.config.server.server_url();
    let placement = state
        .lockstep
        .find(&start.session_id)
        .ok()
        .and_then(|room| {
            room.lock()
                .ok()
                .and_then(|session| session.placement_instance_id.clone())
        });
    let Some(placement) = placement else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    Json(serde_json::json!({
        "attemptId":attempt_id,"sessionId":start.session_id,"ready":true,
        "serverUrl":server_url,"webSocketUrl":format!("{server_url}/ws"),
        "instanceId":placement,
        "lockstepSimulationVersion":start.simulation_version,"mapType":map_type
    }))
    .into_response()
}

async fn active(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    if state.lockstep_database.is_some() && state.lockstep.ensure_persistence(&state).await.is_err()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }

    if pre_authorize(&context, &[WORDONLINE_SERVER]).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let rooms = match state.lockstep.sessions.lock() {
        Ok(rooms) => rooms,
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    let value = match rooms.get(&id) {
        None => false,
        Some(room) => match room.lock() {
            Ok(room) => {
                room.published
                    && room.visible_ended().is_none()
                    && room.created.elapsed() < RETENTION
                    && (room.durable || room.last_progress.elapsed() < INPUT_TIMEOUT)
            }
            Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
        },
    };
    Json(serde_json::json!({"value":value})).into_response()
}

fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

fn valid_participants(ids: [i64; 2]) -> bool {
    !ids.contains(&0) && ids[0] != ids[1] && ids.iter().any(|id| *id > 0)
}

async fn create(
    State(state): State<AppState>,
    context: RequestContext,
    Json(request): Json<CreateRequest>,
) -> Response {
    if pre_authorize(&context, &[WORDONLINE_SERVER]).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    match state.lockstep.create(request, Instant::now()) {
        Ok(start) => Json(start).into_response(),
        Err(error) => failure(error),
    }
}

async fn initial(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    if state.lockstep_database.is_some() && state.lockstep.ensure_persistence(&state).await.is_err()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }

    let Some(principal) = context.principal.as_ref() else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let result = (|| {
        let room = state.lockstep.find(&id)?;
        let session = room.lock().map_err(|_| "session unavailable")?;
        session.authorize_view(principal)?;
        if !session.published {
            return Err("session is not durable yet");
        }
        Ok::<_, &'static str>(session.start.clone())
    })();
    match result {
        Ok(start) => Json(start).into_response(),
        Err(error) => failure(error),
    }
}

#[derive(Deserialize)]
struct HistoryQuery {
    from: u32,
}

async fn history(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
    Query(query): Query<HistoryQuery>,
) -> Response {
    if state.lockstep_database.is_some() && state.lockstep.ensure_persistence(&state).await.is_err()
    {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }

    let Some(principal) = context.principal.as_ref() else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let result = (|| {
        let room = state.lockstep.find(&id)?;
        let session = room.lock().map_err(|_| "session unavailable")?;
        session.authorize_view(principal)?;
        if !session.published {
            return Err("session is not durable yet");
        }
        let from = query.from as usize;
        if from > session.history.len() {
            return Err("history gap");
        }
        let end = (from + 128).min(session.history.len());
        Ok(History {
            session_id: id,
            from_tick: query.from,
            next_tick: end as u32,
            confirmed_count: session.history.len() as u32,
            frames: session.history[from..end].to_vec(),
            ended: session.visible_ended(),
        })
    })();
    match result {
        Ok(page) => Json(page).into_response(),
        Err(error) => failure(error),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bot_slots_advance_only_with_human_input_and_reject_bot_senders() {
        let now = std::time::Instant::now();
        for bot_slot in 0..2 {
            let mut session = room(now);
            session.start.participants = if bot_slot == 0 { [-2, 22] } else { [11, -1] };
            let human = session.start.participants[1 - bot_slot];
            let bot = session.start.participants[bot_slot];
            assert!(
                session
                    .submit(
                        bot,
                        super::InputBatch {
                            tick: 0,
                            commands: vec![],
                            model_requests: None,
                        }
                    )
                    .is_err()
            );
            assert!(session.advance(now + super::STEP).is_none());
            for tick in 0..3 {
                session
                    .submit(
                        human,
                        super::InputBatch {
                            tick,
                            commands: vec![],
                            model_requests: None,
                        },
                    )
                    .unwrap();
                let frame = session.advance(now + super::STEP * (tick + 1)).unwrap();
                assert_eq!(frame.tick, tick);
                assert!(frame.inputs[bot_slot].is_empty());
            }
        }
    }
    use super::*;
    fn room(now: Instant) -> Session {
        Session {
            placement_instance_id: None,
            published_ended: None,
            pending_persistence: None,
            checkpoints: CheckpointLedger::new([11, 22]),
            durable: false,
            published: true,
            revision: 0,
            staged_frame: None,
            model_admitted: false,
            cleanup_done: false,
            frozen_models: Vec::new(),
            completion_gate: Arc::new(tokio::sync::Mutex::new(())),
            verified: None,
            creation_request: None,
            start: SessionStart {
                session_id: "test".into(),
                participants: [11, 22],
                simulation_version: "v1".into(),
                initial_state_json: "null".into(),
                initial_hash: String::new(),
                tick_rate: 20,
                state_hash_version: None,
            },
            created: now,
            created_at: SystemTime::UNIX_EPOCH,
            last_progress: now,
            pending: [None, None],
            model: None,
            pending_model_events: Vec::new(),
            history: vec![],
            log_bytes: 0,
            ended: None,
        }
    }
    fn empty(tick: u32) -> InputBatch {
        InputBatch {
            tick,
            commands: vec![],
            model_requests: None,
        }
    }

    #[test]
    fn room_list_preserves_metadata_and_excludes_ended_sessions() {
        let registry = LockstepRegistry::default();
        let now = Instant::now();
        let first = registry
            .create(
                CreateRequest {
                    participants: [11, -2],
                    simulation_version: SIMULATION_VERSION.into(),
                    initial_state: serde_json::json!({"map":"River"}),
                },
                now,
            )
            .unwrap();
        let second = registry
            .create(
                CreateRequest {
                    participants: [33, 44],
                    simulation_version: SIMULATION_VERSION.into(),
                    initial_state: serde_json::json!({"map":"Fortress"}),
                },
                now,
            )
            .unwrap();
        registry
            .find(&first.session_id)
            .unwrap()
            .lock()
            .unwrap()
            .created_at = SystemTime::UNIX_EPOCH;
        registry
            .find(&second.session_id)
            .unwrap()
            .lock()
            .unwrap()
            .created_at = SystemTime::UNIX_EPOCH + Duration::from_millis(1);
        let mut rooms = vec![];
        registry
            .append_active_rooms(&mut rooms, "http://localhost:8080")
            .unwrap();
        assert_eq!(rooms.len(), 2);
        assert_eq!(
            rooms[0].session_id.as_deref(),
            Some(first.session_id.as_str())
        );
        assert_eq!(rooms[0].created_at.as_deref(), Some("1970-01-01T00:00:00Z"));
        assert_eq!(rooms[0].left_user_id, Some(11));
        assert_eq!(rooms[0].right_user_id, Some(-2));
        assert_eq!(
            rooms[0].server_url.as_deref(),
            Some("http://localhost:8080")
        );
        assert_eq!(rooms[0].map_type, Some(ac_protocol::common::GameMap::River));
        assert_eq!(
            rooms[0].lockstep_simulation_version.as_deref(),
            Some(SIMULATION_VERSION)
        );
        assert_eq!(
            rooms[1].map_type,
            Some(ac_protocol::common::GameMap::Fortress)
        );
        registry
            .find(&first.session_id)
            .unwrap()
            .lock()
            .unwrap()
            .ended = Some("input timeout");
        rooms.clear();
        registry
            .append_active_rooms(&mut rooms, "http://localhost:8080")
            .unwrap();
        assert_eq!(rooms.len(), 1);
        assert_eq!(
            rooms[0].session_id.as_deref(),
            Some(second.session_id.as_str())
        );
    }

    #[test]
    fn waits_for_both_inputs_and_clock_without_catchup() {
        let now = Instant::now();
        let mut s = room(now);
        s.submit(22, empty(0)).unwrap();
        assert!(s.advance(now + STEP).is_none());
        s.submit(11, empty(0)).unwrap();
        assert!(s.advance(now).is_none());
        assert_eq!(s.advance(now + STEP).unwrap().tick, 0);
        s.submit(11, empty(1)).unwrap();
        s.submit(22, empty(1)).unwrap();
        assert!(s.advance(now + STEP).is_none());
    }

    #[test]
    fn authenticates_and_rejects_future_or_conflicting_replays() {
        let now = Instant::now();
        let mut s = room(now);
        assert!(s.submit(33, empty(0)).is_err());
        assert!(s.submit(11, empty(1)).is_err());
        s.submit(11, empty(0)).unwrap();
        s.submit(11, empty(0)).unwrap();
        let different = InputBatch {
            tick: 0,
            model_requests: None,
            commands: vec![CastCommand {
                kind: CommandKind::Cast,
                emote: None,
                magic_id: 1,
                x_raw: 0,
                z_raw: 0,
            }],
        };
        assert!(s.submit(11, different.clone()).is_err());
        s.submit(22, empty(0)).unwrap();
        s.advance(now + STEP);
        s.submit(11, empty(0)).unwrap();
        assert!(s.submit(11, different).is_err());
    }

    #[test]
    fn repeated_input_does_not_extend_timeout_or_discard_history() {
        let now = Instant::now();
        let mut s = room(now);
        s.submit(11, empty(0)).unwrap();
        s.submit(11, empty(0)).unwrap();
        assert!(s.advance(now + INPUT_TIMEOUT).is_none());
        assert_eq!(s.ended, Some("inputTimeout"));
        assert!(s.submit(22, empty(0)).is_err());
    }

    #[test]
    fn selection_commands_preserve_order_and_reject_conflicting_kind() {
        let now = Instant::now();
        let mut s = room(now);
        let batch: InputBatch = serde_json::from_value(serde_json::json!({"tick":0,"commands":[
            {"kind":"selectCard","magicId":7,"xRaw":0,"zRaw":0},
            {"kind":"unselectCard","magicId":7,"xRaw":0,"zRaw":0},
            {"magicId":7,"xRaw":1,"zRaw":2}
        ]}))
        .unwrap();
        assert_eq!(batch.commands[2].kind, CommandKind::Cast);
        s.submit(11, batch.clone()).unwrap();
        s.submit(22, empty(0)).unwrap();
        let confirmed = s.advance(now + STEP).unwrap();
        assert_eq!(confirmed.inputs[0], batch.commands);
        s.submit(11, batch.clone()).unwrap();
        let mut changed = batch;
        changed.commands[0].kind = CommandKind::UnselectCard;
        assert!(s.submit(11, changed).is_err());
    }

    #[test]
    fn rejects_unknown_command_kind_and_noncanonical_selection_coordinates() {
        assert!(
            serde_json::from_value::<CastCommand>(
                serde_json::json!({"kind":"unknown","magicId":7,"xRaw":0,"zRaw":0})
            )
            .is_err()
        );
        let now = Instant::now();
        let mut s = room(now);
        let batch: InputBatch = serde_json::from_value(serde_json::json!({"tick":0,"commands":[
            {"kind":"selectCard","magicId":7,"xRaw":1,"zRaw":0}
        ]}))
        .unwrap();
        assert!(s.submit(11, batch).is_err());
    }

    #[test]
    fn emotes_are_confirmed_and_conflicting_or_noncanonical_inputs_are_rejected() {
        let now = Instant::now();
        let mut session = room(now);
        let batch: InputBatch = serde_json::from_value(serde_json::json!({"tick":0,"commands":[
            {"kind":"emote","emote":"Greet","magicId":0,"xRaw":0,"zRaw":0}
        ]}))
        .unwrap();
        session.submit(11, batch.clone()).unwrap();
        session.submit(22, empty(0)).unwrap();
        assert_eq!(
            session.advance(now + STEP).unwrap().inputs[0],
            batch.commands
        );
        session.submit(11, batch.clone()).unwrap();
        let mut changed = batch.clone();
        changed.commands[0].emote = Some("Cry".into());
        assert!(session.submit(11, changed).is_err());
        for (name, magic, x) in [
            ("greet", 0, 0),
            ("unknown", 0, 0),
            ("Greet", 1, 0),
            ("Greet", 0, 1),
        ] {
            let mut invalid = batch.clone();
            invalid.tick = 1;
            invalid.commands[0].emote = Some(name.into());
            invalid.commands[0].magic_id = magic;
            invalid.commands[0].x_raw = x;
            assert!(session.submit(11, invalid).is_err());
        }
        let mut mixed = batch;
        mixed.tick = 1;
        mixed.commands[0].kind = CommandKind::Cast;
        mixed.commands[0].magic_id = 1;
        assert!(session.submit(11, mixed).is_err());
    }
}
