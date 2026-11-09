use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use ac_data::server::server_repository::ServerState;
use ac_protocol::tutorial::{Command, Create, Ready, State};
use ac_sim::game::domain::magic::parser::database_magic_parser::DatabaseMagicParser;
use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;
use ac_sim::game::domain::parameters::Parameters;
use axum::http::StatusCode;
use tokio::sync::oneshot;

use super::tutorial_battle::{BattleSetup, HELL, NATURE, TutorialBattle};
use super::tutorial_properties::TutorialProperties;
use super::{TutorialError, error};
use crate::session::util::instant_format::format_instant;
use crate::store::GameStore;

type Job = Box<dyn FnOnce(&mut TutorialBattle) + Send>;

struct BattleHandle {
    ready: Ready,
    expires_at: SystemTime,
    sender: mpsc::SyncSender<Job>,
    stopped: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for BattleHandle {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = self.sender.try_send(Box::new(|_| {}));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct TutorialService {
    parameters: Parameters,
    prefabs: Arc<PrefabProvider>,
    parser: Arc<DatabaseMagicParser>,
    limits: TutorialProperties,
    server_url: String,
    store: Arc<dyn GameStore>,
    battles: Mutex<HashMap<String, BattleHandle>>,
}

impl TutorialService {
    pub fn new(
        parameters: Parameters,
        parser: Arc<DatabaseMagicParser>,
        limits: TutorialProperties,
        server_url: String,
        store: Arc<dyn GameStore>,
    ) -> Self {
        Self {
            parameters,
            prefabs: Arc::new(PrefabProvider::standard()),
            parser,
            limits,
            server_url,
            store,
            battles: Mutex::new(HashMap::new()),
        }
    }

    pub fn create(&self, request: Create) -> Result<Ready, TutorialError> {
        let faction = request.faction.as_deref().unwrap_or("");
        if request.owner_id <= 0 || !["HELL", "NATURE"].contains(&faction) {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "Invalid tutorial owner or faction",
            ));
        }
        if uuid::Uuid::parse_str(request.request_id.as_deref().unwrap_or("")).is_err() {
            return Err(error(StatusCode::BAD_REQUEST, "Invalid request id"));
        }
        let mut battles = self.battles.lock().unwrap_or_else(|p| p.into_inner());
        battles.retain(|_, handle| handle.expires_at > SystemTime::now());
        if let Some(handle) = battles
            .values()
            .find(|h| h.ready.owner_id == request.owner_id)
        {
            if handle.ready.faction != faction {
                return Err(error(StatusCode::CONFLICT, "Faction changed"));
            }
            return Ok(handle.ready.clone());
        }
        if self.store.current_server_state() != ServerState::Active {
            return Err(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Server is not accepting tutorials",
            ));
        }
        if battles.len() >= self.limits.max_battles {
            return Err(error(
                StatusCode::TOO_MANY_REQUESTS,
                "Tutorial capacity reached",
            ));
        }
        let mut magics = HashMap::new();
        for name in HELL
            .into_iter()
            .chain(NATURE)
            .chain(["meteor_shower", "tornado_strike"])
        {
            let magic = self
                .parser
                .parse_magic_for_bot_by_name(name)
                .filter(|m| m.id > 0)
                .ok_or_else(|| {
                    error(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "Tutorial magic unavailable",
                    )
                })?;
            magics.insert(name.to_string(), magic);
        }
        let id = format!("tutorial-{}", uuid::Uuid::new_v4());
        let expires_at = SystemTime::now()
            .checked_add(self.limits.lifetime)
            .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Invalid tutorial limits"))?;
        let ready = Ready {
            battle_id: id.clone(),
            owner_id: request.owner_id,
            faction: faction.to_string(),
            server: self.server_url.clone(),
            expires_at: format_instant(expires_at),
        };
        let setup = BattleSetup {
            parameters: self.parameters.clone(),
            prefabs: self.prefabs.clone(),
            magics,
            parser: self.parser.clone(),
            limits: self.limits.clone(),
        };
        let stopped = Arc::new(AtomicBool::new(false));
        let worker_stopped = stopped.clone();
        let (sender, receiver) = mpsc::sync_channel::<Job>(32);
        let (started, startup) = mpsc::sync_channel(1);
        let worker_id = id.clone();
        let worker_faction = faction.to_string();
        // Rc<GameContext>를 HTTP 스레드로 넘기지 않고 전투 스레드 안에서만 생성하고 사용한다.
        let thread = std::thread::Builder::new()
            .name(id.clone())
            .spawn(move || {
                let origin = Instant::now();
                let battle = catch_unwind(AssertUnwindSafe(|| {
                    TutorialBattle::new(
                        worker_id,
                        request.owner_id,
                        worker_faction,
                        setup,
                        Box::new(move || origin.elapsed()),
                    )
                }));
                let Ok(mut battle) = battle else {
                    let _ = started.send(false);
                    return;
                };
                if started.send(true).is_err() {
                    return;
                }
                while !worker_stopped.load(Ordering::Acquire) && SystemTime::now() < expires_at {
                    let timeout = expires_at
                        .duration_since(SystemTime::now())
                        .unwrap_or_default()
                        .min(Duration::from_secs(60));
                    match receiver.recv_timeout(timeout) {
                        Ok(job) => {
                            if worker_stopped.load(Ordering::Acquire) {
                                break;
                            }
                            if catch_unwind(AssertUnwindSafe(|| job(&mut battle))).is_err() {
                                battle.fail();
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE, "Tutorial did not start"))?;
        let handle = BattleHandle {
            ready: ready.clone(),
            expires_at,
            sender,
            stopped,
            thread: Some(thread),
        };
        if startup.recv() != Ok(true) {
            return Err(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Tutorial did not start",
            ));
        }
        battles.insert(id, handle);
        Ok(ready)
    }

    fn owned(&self, id: &str, owner_id: i64) -> Result<mpsc::SyncSender<Job>, TutorialError> {
        let mut battles = self.battles.lock().unwrap_or_else(|p| p.into_inner());
        let handle = battles
            .get(id)
            .ok_or_else(|| error(StatusCode::NOT_FOUND, "Tutorial not found"))?;
        if handle.ready.owner_id != owner_id {
            return Err(error(StatusCode::FORBIDDEN, "Tutorial owner mismatch"));
        }
        if handle.expires_at <= SystemTime::now() {
            battles.remove(id);
            return Err(error(StatusCode::GONE, "Tutorial expired"));
        }
        Ok(handle.sender.clone())
    }

    async fn submit<T: Send + 'static>(
        &self,
        id: &str,
        owner_id: i64,
        action: impl FnOnce(&mut TutorialBattle) -> Result<T, TutorialError> + Send + 'static,
    ) -> Result<T, TutorialError> {
        let sender = self.owned(id, owner_id)?;
        let (reply, response) = oneshot::channel();
        sender
            .try_send(Box::new(move |battle| {
                if reply.is_closed() {
                    return;
                }
                let result =
                    catch_unwind(AssertUnwindSafe(|| action(battle))).unwrap_or_else(|_| {
                        battle.fail();
                        Err(error(
                            StatusCode::SERVICE_UNAVAILABLE,
                            "Tutorial update failed",
                        ))
                    });
                let _ = reply.send(result);
            }))
            .map_err(|failure| match failure {
                mpsc::TrySendError::Full(_) => {
                    error(StatusCode::TOO_MANY_REQUESTS, "Tutorial command queue full")
                }
                mpsc::TrySendError::Disconnected(_) => error(StatusCode::GONE, "Tutorial closed"),
            })?;
        response
            .await
            .map_err(|_| error(StatusCode::GONE, "Tutorial closed"))?
    }

    pub async fn state(
        &self,
        id: &str,
        owner_id: i64,
        after_frame: i32,
    ) -> Result<State, TutorialError> {
        self.submit(id, owner_id, move |battle| battle.state(after_frame))
            .await
    }
    pub async fn command(
        &self,
        id: &str,
        owner_id: i64,
        command: Command,
    ) -> Result<(), TutorialError> {
        self.submit(id, owner_id, move |battle| battle.command(command))
            .await
    }
    pub fn close(&self, id: &str, owner_id: i64) -> Result<(), TutorialError> {
        let mut battles = self.battles.lock().unwrap_or_else(|p| p.into_inner());
        let handle = battles
            .get(id)
            .ok_or_else(|| error(StatusCode::NOT_FOUND, "Tutorial not found"))?;
        if handle.ready.owner_id != owner_id {
            return Err(error(StatusCode::FORBIDDEN, "Tutorial owner mismatch"));
        }
        let expired = handle.expires_at <= SystemTime::now();
        battles.remove(id);
        if expired {
            return Err(error(StatusCode::GONE, "Tutorial expired"));
        }
        Ok(())
    }
    pub fn cleanup(&self) {
        self.battles
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|_, h| h.expires_at > SystemTime::now());
    }
    pub fn close_all(&self) {
        self.battles
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clear();
    }
}
