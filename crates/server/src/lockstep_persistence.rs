//! DB에 기록한 상태만 공개하고 재시작은 최초 상태와 확정 로그로 복구한다.
use super::*;
use crate::lobby::client::lobby_session_client::LobbySessionClient;
use ac_data::error::{DataError, DataResult};
use ac_data::game::lockstep_session_repository as repository;

pub(super) struct Persistence {
    pub(super) lease_lost: std::sync::atomic::AtomicBool,
    pool: ac_data::PgPool,
    owner: String,
    token: String,
    instance: String,
    lobby: Arc<LobbySessionClient>,
}

#[derive(Clone)]
pub(super) struct PendingPersistence {
    ended: Option<&'static str>,
    revision: i64,
    state: String,
    frame: Option<ConfirmedFrame>,
}

#[derive(Serialize, Deserialize)]
struct DurableState {
    pending: [Option<InputBatch>; 2],
    pending_model_events: Vec<ModelEvent>,
    checkpoints: CheckpointLedger,
    frozen_models: Vec<(usize, String)>,
    ended: Option<String>,
}

impl Session {
    fn durable_state(&self) -> DataResult<String> {
        serde_json::to_string(&DurableState {
            pending: self.pending.clone(),
            pending_model_events: self.pending_model_events.clone(),
            checkpoints: self.checkpoints.clone(),
            frozen_models: self.frozen_models.clone(),
            ended: self.ended.map(str::to_owned),
        })
        .map_err(|_| DataError::InvalidArgument("invalid durable session state".into()))
    }
}

fn terminal(value: Option<&str>) -> DataResult<Option<&'static str>> {
    Ok(match value {
        None => None,
        Some("completed") => Some("completed"),
        Some("inputTimeout") => Some("inputTimeout"),
        Some("sessionLimit") => Some("sessionLimit"),
        Some("encodingFailure") => Some("encodingFailure"),
        Some("desync") => Some("desync"),
        Some("modelUnavailable") => Some("modelUnavailable"),
        Some("runtimeFailure") => Some("runtimeFailure"),
        _ => {
            return Err(DataError::InvalidArgument(
                "unknown durable terminal state".into(),
            ));
        }
    })
}

impl LockstepRegistry {
    /// DB 장애와 미적용 migration은 lockstep 생성/복구를 막고 다른 서버 경로는 유지한다.
    pub fn start_persistence(self: &Arc<Self>, state: AppState) {
        let registry = self.clone();
        tokio::spawn(async move {
            let mut shutdown = state.shutdown.clone();
            loop {
                if registry.ensure_persistence(&state).await.is_ok() {
                    break;
                }
                tokio::select! { _=tokio::time::sleep(Duration::from_secs(2))=>{}, _=shutdown.changed()=>return }
            }
        });
    }

    pub async fn ensure_persistence(self: &Arc<Self>, state: &AppState) -> DataResult<()> {
        let _initializing = self.persistence_gate.lock().await;
        let configured = self.persistence.lock().map_err(|_| unavailable())?.clone();
        if let Some(persistence) = configured {
            if persistence
                .lease_lost
                .load(std::sync::atomic::Ordering::Acquire)
            {
                return Err(unavailable());
            }
            return if repository::renew(&persistence.pool, &persistence.owner, &persistence.token)
                .await?
            {
                Ok(())
            } else {
                persistence
                    .lease_lost
                    .store(true, std::sync::atomic::Ordering::Release);
                Err(unavailable())
            };
        }
        let pool = state.lockstep_database.clone().ok_or_else(unavailable)?;
        let persistence = Arc::new(Persistence {
            lease_lost: std::sync::atomic::AtomicBool::new(false),
            pool,
            owner: state.config.server.server_url(),
            token: uuid::Uuid::new_v4().to_string(),
            instance: state.instance_id_provider.get_instance_id().to_string(),
            lobby: state.lobby_session_client.clone(),
        });
        if !repository::acquire(&persistence.pool, &persistence.owner, &persistence.token).await? {
            return Err(unavailable());
        }
        let records =
            repository::load(&persistence.pool, &persistence.owner, &persistence.token).await?;
        let factory = self
            .model_factory
            .lock()
            .map_err(|_| unavailable())?
            .clone();
        let mut restored = Vec::new();
        for record in records {
            let start: SessionStart =
                serde_json::from_str(&record.start_json).map_err(|_| unavailable())?;
            let saved: DurableState =
                serde_json::from_str(&record.state_json).map_err(|_| unavailable())?;
            let creation = record
                .creation_json
                .as_deref()
                .map(serde_json::from_str::<CreateBattleRequest>)
                .transpose()
                .map_err(|_| unavailable())?;
            let history: Vec<ConfirmedFrame> = record
                .frames
                .iter()
                .map(|value| serde_json::from_str(value))
                .collect::<Result<_, _>>()
                .map_err(|_| unavailable())?;
            if start.session_id != record.session_id
                || history.iter().enumerate().any(|(tick, frame)| {
                    frame.tick as usize != tick || frame.session_id != start.session_id
                })
            {
                return Err(unavailable());
            }
            let initial: Value =
                serde_json::from_str(&start.initial_state_json).map_err(|_| unavailable())?;
            let policies: Vec<crate::lockstep_model::ModelPolicySnapshot> = serde_json::from_value(
                initial
                    .get("modelPolicies")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!([])),
            )
            .map_err(|_| unavailable())?;
            let mut ended = if record.completed {
                Some("completed")
            } else {
                terminal(saved.ended.as_deref())?
            };
            let mut model = if policies.iter().any(|policy| !policy.fallback_to_rule) {
                match factory
                    .as_ref()
                    .map(|factory| factory.restore_lockstep_models(&policies, &saved.frozen_models))
                {
                    Some(Ok(model)) => model,
                    _ => {
                        ended = Some("modelUnavailable");
                        None
                    }
                }
            } else {
                None
            };
            let mut pending_events = saved.pending_model_events;
            if let Some(gateway) = &mut model {
                let mut events: Vec<ModelEvent> = history
                    .iter()
                    .flat_map(|frame| frame.model_events.as_deref().unwrap_or_default())
                    .cloned()
                    .collect();
                events.extend(pending_events.iter().cloned());
                // 외부 호출 시작 여부를 확인할 수 없는 admission 기록도 다시 호출하지 않는다.
                for request in saved
                    .pending
                    .iter()
                    .flatten()
                    .flat_map(|batch| batch.model_requests.as_deref().unwrap_or_default())
                {
                    if !events.iter().any(|event| {
                        event.slot == request.slot
                            && event.generation == request.generation
                            && event.sequence == request.sequence
                    }) {
                        let accepted = ModelEvent {
                            kind: crate::lockstep_model::REJECTED.into(),
                            slot: request.slot,
                            generation: request.generation,
                            sequence: request.sequence,
                            observation_tick: request.observation_tick,
                            digest: Some(request.digest.clone()),
                            payload_hash: Some(request.payload_hash.clone()),
                            terminal_tick: 0,
                            resume_tick: 0,
                            play_key: None,
                            aim_key: None,
                            reason: Some("serverRestart".into()),
                        };
                        pending_events.push(accepted.clone());
                        events.push(accepted);
                    }
                }
                pending_events.extend(gateway.restore_events(&events, history.len() as u32));
            }
            let age = Duration::from_millis(record.age_millis.max(0) as u64).min(RETENTION);
            let now = Instant::now();
            let log_bytes = history
                .iter()
                .map(|frame| {
                    serde_json::to_vec(frame)
                        .map(|v| v.len())
                        .unwrap_or(MAX_LOG_BYTES)
                })
                .sum();
            let model_admitted = saved.pending.iter().flatten().any(|batch| {
                batch
                    .model_requests
                    .as_ref()
                    .is_some_and(|requests| !requests.is_empty())
            });
            restored.push((
                start.session_id.clone(),
                Arc::new(Mutex::new(Session {
                    start,
                    placement_instance_id: Some(record.placement_instance_id.clone()),
                    published_ended: ended,
                    creation_request: creation,
                    completion_gate: Arc::new(tokio::sync::Mutex::new(())),
                    verified: None,
                    checkpoints: saved.checkpoints,
                    durable: true,
                    published: true,
                    revision: record.revision,
                    staged_frame: None,
                    pending_persistence: None,
                    model_admitted,
                    cleanup_done: false,
                    frozen_models: saved.frozen_models,
                    created: now.checked_sub(age).unwrap_or(now),
                    created_at: SystemTime::now()
                        .checked_sub(age)
                        .unwrap_or(SystemTime::now()),
                    last_progress: now,
                    pending: saved.pending,
                    pending_model_events: pending_events,
                    history,
                    log_bytes,
                    model,
                    ended,
                })),
            ));
        }
        {
            let mut rooms = self.sessions.lock().map_err(|_| unavailable())?;
            for (id, room) in restored {
                rooms.entry(id).or_insert(room);
            }
        }
        *self.persistence.lock().map_err(|_| unavailable())? = Some(persistence.clone());
        let registry = self.clone();
        let messaging = state.messaging_template.clone();
        let mut shutdown = state.shutdown.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(STEP);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! { _=interval.tick()=>{}, changed=shutdown.changed()=>{if changed.is_err() || *shutdown.borrow(){break;}} }
                // 모든 쓰기는 DB의 살아 있는 lease token을 다시 확인한다. lease를 잃으면 frame을 공개하지 않는다.
                if persistence
                    .lease_lost
                    .load(std::sync::atomic::Ordering::Acquire)
                {
                    break;
                }
                match repository::renew(&persistence.pool, &persistence.owner, &persistence.token)
                    .await
                {
                    Ok(true) => {}
                    Ok(false) => {
                        persistence
                            .lease_lost
                            .store(true, std::sync::atomic::Ordering::Release);
                        break;
                    }
                    Err(_) => continue,
                }
                let rooms = match registry.sessions.lock() {
                    Ok(mut sessions) => {
                        sessions.retain(|_, room| {
                            room.lock()
                                .is_ok_and(|session| session.created.elapsed() < RETENTION)
                        });
                        sessions.values().cloned().collect::<Vec<_>>()
                    }
                    Err(_) => break,
                };
                for room in rooms {
                    let gate = match room.lock() {
                        Ok(session) if session.durable && session.published => {
                            session.completion_gate.clone()
                        }
                        _ => continue,
                    };
                    let Ok(_guard) = gate.try_lock() else {
                        continue;
                    };
                    if registry.tick_durable(&room, &messaging).await.is_err() {
                        continue;
                    }
                }
            }
        });
        let persistence = self
            .persistence
            .lock()
            .map_err(|_| unavailable())?
            .clone()
            .ok_or_else(unavailable)?;
        let mut shutdown = state.shutdown.clone();
        tokio::spawn(async move {
            loop {
                if persistence
                    .lease_lost
                    .load(std::sync::atomic::Ordering::Acquire)
                {
                    break;
                }
                let claim = repository::claim_end(
                    &persistence.pool,
                    &persistence.owner,
                    &persistence.token,
                )
                .await;
                if let Ok(Some((id, instance))) = claim {
                    let delivered = persistence
                        .lobby
                        .deliver_session_ended(&id, &instance)
                        .await;
                    let _ = repository::finish_end(
                        &persistence.pool,
                        &id,
                        &persistence.token,
                        delivered,
                    )
                    .await;
                }
                tokio::select! {_=tokio::time::sleep(Duration::from_millis(100))=>{},_=shutdown.changed()=>break}
            }
        });
        Ok(())
    }

    pub(super) async fn persist_created(&self, id: &str) -> DataResult<()> {
        let room = self.find(id).map_err(|_| unavailable())?;
        let gate = room
            .lock()
            .map_err(|_| unavailable())?
            .completion_gate
            .clone();
        let _guard = gate.lock().await;
        let persistence = self
            .persistence
            .lock()
            .map_err(|_| unavailable())?
            .clone()
            .ok_or_else(unavailable)?;
        let (start, creation, state, attempt, placement) = {
            let mut room = room.lock().map_err(|_| unavailable())?;
            let placement = room
                .placement_instance_id
                .get_or_insert_with(|| persistence.instance.clone())
                .clone();
            (
                serde_json::to_string(&room.start).map_err(|_| unavailable())?,
                room.creation_request
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(|_| unavailable())?,
                room.durable_state()?,
                room.creation_request
                    .as_ref()
                    .map(|request| request.attempt_id.clone()),
                placement,
            )
        };
        repository::create(
            &persistence.pool,
            &persistence.owner,
            &persistence.token,
            repository::NewSession {
                instance: &placement,
                session_id: id,
                attempt: attempt.as_deref(),
                start: &start,
                creation: creation.as_deref(),
                state: &state,
            },
        )
        .await?;
        room.lock().map_err(|_| unavailable())?.published = true;
        Ok(())
    }

    pub(super) async fn persist_current(
        &self,
        room: &Arc<Mutex<Session>>,
        frame: Option<&ConfirmedFrame>,
    ) -> DataResult<()> {
        let persistence = self.persistence.lock().map_err(|_| unavailable())?.clone();
        if !room.lock().map_err(|_| unavailable())?.durable {
            return Ok(());
        }
        let persistence = persistence.ok_or_else(unavailable)?;
        if persistence
            .lease_lost
            .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(unavailable());
        }
        loop {
            let (id, operation, retrying) = {
                let mut session = room.lock().map_err(|_| unavailable())?;
                let retrying = session.pending_persistence.is_some();
                if !retrying {
                    session.pending_persistence = Some(PendingPersistence {
                        ended: session.ended,
                        revision: session.revision,
                        state: session.durable_state()?,
                        frame: frame.cloned(),
                    });
                }
                (
                    session.start.session_id.clone(),
                    session
                        .pending_persistence
                        .clone()
                        .ok_or_else(unavailable)?,
                    retrying,
                )
            };
            let encoded = operation
                .frame
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|_| unavailable())?;
            let revision = repository::save(
                &persistence.pool,
                &persistence.owner,
                &persistence.token,
                &id,
                operation.revision,
                &operation.state,
                operation
                    .frame
                    .as_ref()
                    .zip(encoded.as_deref())
                    .map(|(frame, value)| (frame.tick, value)),
            )
            .await?;
            {
                let mut session = room.lock().map_err(|_| unavailable())?;
                session.revision = revision;
                session.published_ended = operation.ended;
                session.pending_persistence = None;
            }
            // commit 응답 유실 뒤 도착한 입력은 이전 write를 정확히 재시도한 다음 별도 저장한다.
            if !retrying {
                return Ok(());
            }
        }
    }

    pub(super) async fn persist_result(
        &self,
        pool: &ac_data::PgPool,
        start: &SessionStart,
        verified: &crate::lockstep_verifier::VerifiedBattle,
        elapsed: Duration,
    ) -> DataResult<Value> {
        let persistence = self
            .persistence
            .lock()
            .map_err(|_| unavailable())?
            .clone()
            .ok_or_else(unavailable)?;
        crate::lockstep_result::persist_owned(
            pool,
            start,
            verified,
            elapsed,
            env!("CARGO_PKG_VERSION"),
            &persistence.owner,
            &persistence.token,
        )
        .await
    }

    async fn tick_durable(
        &self,
        room: &Arc<Mutex<Session>>,
        messaging: &SimpMessagingTemplate,
    ) -> DataResult<()> {
        if room.lock().map_err(|_| unavailable())?.cleanup_done {
            return Ok(());
        }
        let (pending, ended) = {
            let session = room.lock().map_err(|_| unavailable())?;
            (session.pending.clone(), session.ended)
        };
        if ended == Some("completed") {
            return Ok(());
        }
        let already_staged = room.lock().map_err(|_| unavailable())?.staged_frame.clone();
        if let Some(frame) = already_staged {
            self.persist_current(room, Some(&frame)).await?;
            {
                let mut session = room.lock().map_err(|_| unavailable())?;
                session.history.push(frame.clone());
                session.staged_frame = None;
                session.model_admitted = false;
            }
            let _ =
                messaging.convert_and_send(&format!("{TOPIC_PREFIX}{}", frame.session_id), &frame);
            return Ok(());
        }
        // 입력 journal commit 전 provider를 호출하지 않는다. 실패하면 메모리 pending은 그대로 재시도한다.
        self.persist_current(room, None).await?;
        let staged = {
            let mut session = room.lock().map_err(|_| unavailable())?;
            if session.ended.is_none() && session.staged_frame.is_none() {
                if session.pending != pending {
                    return Ok(());
                }
                if session.start.state_hash_version.is_some()
                    && !session.checkpoints.ready(session.history.len())
                {
                    if session.last_progress.elapsed() >= INPUT_TIMEOUT {
                        session.ended = Some("inputTimeout");
                    }
                } else {
                    let all_ready = session
                        .start
                        .participants
                        .iter()
                        .enumerate()
                        .all(|(slot, user)| *user < 0 || session.pending[slot].is_some());
                    if all_ready && !session.model_admitted {
                        let batches = session.pending.clone();
                        for batch in batches.iter().flatten() {
                            if let Some(requests) = &batch.model_requests {
                                if !requests.is_empty() {
                                    let events = session
                                        .model
                                        .as_mut()
                                        .ok_or_else(unavailable)?
                                        .admit(requests, batch.tick)
                                        .map_err(|_| unavailable())?;
                                    session.pending_model_events.extend(events);
                                }
                            }
                        }
                        session.model_admitted = true;
                    }
                    if let Some(frame) = session.advance(Instant::now()) {
                        session.history.pop();
                        session.staged_frame = Some(frame);
                    }
                }
            }
            session.staged_frame.clone()
        };
        if let Some(frame) = staged {
            self.persist_current(room, Some(&frame)).await?;
            {
                let mut session = room.lock().map_err(|_| unavailable())?;
                session.history.push(frame.clone());
                session.staged_frame = None;
                session.model_admitted = false;
            }
            let _ =
                messaging.convert_and_send(&format!("{TOPIC_PREFIX}{}", frame.session_id), &frame);
        } else {
            self.persist_current(room, None).await?;
        }
        let _ = ended;
        self.finalize_aborted(room, messaging).await
    }

    pub(super) async fn finalize_aborted(
        &self,
        room: &Arc<Mutex<Session>>,
        messaging: &SimpMessagingTemplate,
    ) -> DataResult<()> {
        let (id, participants, reason) = {
            let session = room.lock().map_err(|_| unavailable())?;
            if session.cleanup_done || session.ended.is_none() || session.ended == Some("completed")
            {
                return Ok(());
            }
            (
                session.start.session_id.clone(),
                session.start.participants,
                session.ended,
            )
        };
        let persistence = self
            .persistence
            .lock()
            .map_err(|_| unavailable())?
            .clone()
            .ok_or_else(unavailable)?;
        let mut tx = persistence.pool.begin().await?;
        repository::fence(&mut tx, &persistence.owner, &persistence.token).await?;
        if repository::enqueue_end(&mut tx, &id).await? {
            for user in participants {
                ac_data::auth::user_repository::mark_online(&mut *tx, user).await?;
            }
        }
        tx.commit().await?;
        room.lock().map_err(|_| unavailable())?.cleanup_done = true;
        let _ = messaging.convert_and_send(
            &format!("{TOPIC_PREFIX}{id}"),
            &serde_json::json!({"sessionId":id,"ended":reason}),
        );
        Ok(())
    }
}

fn unavailable() -> DataError {
    DataError::InvalidArgument("lockstep persistence unavailable".into())
}
