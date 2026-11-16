use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::model::{Cast, Patch, Snapshot, Suite, validate_value};
use super::runner::Battle;

type Reply = Result<Json<Value>, (StatusCode, Json<Value>)>;
type Job = Box<dyn FnOnce(&mut Worker) + Send>;

fn error(status: StatusCode, message: impl ToString) -> (StatusCode, Json<Value>) {
    (status, Json(json!({"message": message.to_string()})))
}

struct Worker {
    snapshot: Snapshot,
    suite: Suite,
    battle: Option<Battle>,
    id: String,
    paused: bool,
    speed: u32,
    failure: Option<String>,
    touched: Instant,
}

impl Worker {
    fn state(&self, after: usize) -> Reply {
        let battle = self
            .battle
            .as_ref()
            .ok_or_else(|| error(StatusCode::GONE, "battle expired"))?;
        let resynced = battle.frames.len().saturating_sub(after) > 200;
        let frames = if resynced {
            &[]
        } else {
            &battle.frames[after.min(battle.frames.len())..]
        };
        Ok(Json(
            json!({"battleId": self.id, "tick": battle.tick, "paused": self.paused,
            "speed": self.speed, "finished": battle.finished(), "failure": self.failure,
            "frameCursor": battle.frames.len(), "resynced": resynced,
            "frames": frames, "objects": battle.objects(), "metrics": battle.metrics(),
            "report": if battle.finished() { Some(battle.report(false)) } else { None }}),
        ))
    }
    fn require_id(&self, id: &str) -> Result<(), (StatusCode, Json<Value>)> {
        if self.id == id && self.battle.is_some() {
            Ok(())
        } else {
            Err(error(StatusCode::GONE, "battle replaced or expired"))
        }
    }
}

#[derive(Clone)]
pub struct Service {
    sender: mpsc::SyncSender<Job>,
    snapshot: Arc<Snapshot>,
    suite: Arc<Suite>,
}

impl Service {
    pub fn new(snapshot: Snapshot, suite: Suite) -> anyhow::Result<Self> {
        suite.validate(&snapshot)?;
        let (sender, receiver) = mpsc::sync_channel::<Job>(32);
        let service = Self {
            sender,
            snapshot: Arc::new(snapshot.clone()),
            suite: Arc::new(suite.clone()),
        };
        std::thread::Builder::new()
            .name("balance-live".into())
            .spawn(move || {
                let mut worker = Worker {
                    snapshot,
                    suite,
                    battle: None,
                    id: String::new(),
                    paused: false,
                    speed: 1,
                    failure: None,
                    touched: Instant::now(),
                };
                let mut next_tick = Instant::now() + Duration::from_millis(50);
                loop {
                    match receiver.recv_timeout(next_tick.saturating_duration_since(Instant::now()))
                    {
                        Ok(job) => job(&mut worker),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                    if worker.touched.elapsed() > Duration::from_secs(1200) {
                        worker.battle = None;
                    }
                    if Instant::now() >= next_tick {
                        if !worker.paused
                            && worker.failure.is_none()
                            && let Some(battle) = worker.battle.as_mut()
                        {
                            let result = catch_unwind(AssertUnwindSafe(|| battle.step()));
                            match result {
                                Ok(Ok(())) => {}
                                Ok(Err(e)) => worker.failure = Some(e.to_string()),
                                Err(p) => {
                                    worker.failure =
                                        Some(ac_sim::game::util::panics::panic_message(p.as_ref()))
                                }
                            }
                        }
                        next_tick = Instant::now()
                            + Duration::from_secs_f64(0.05 / f64::from(worker.speed));
                    }
                }
            })?;
        Ok(service)
    }

    async fn dispatch(&self, f: impl FnOnce(&mut Worker) -> Reply + Send + 'static) -> Reply {
        let (send, receive) = oneshot::channel();
        self.sender
            .try_send(Box::new(move |worker| {
                worker.touched = Instant::now();
                let result = catch_unwind(AssertUnwindSafe(|| f(worker))).unwrap_or_else(|p| {
                    Err(error(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        ac_sim::game::util::panics::panic_message(p.as_ref()),
                    ))
                });
                let _ = send.send(result);
            }))
            .map_err(|_| error(StatusCode::TOO_MANY_REQUESTS, "balance worker busy"))?;
        tokio::time::timeout(Duration::from_secs(5), receive)
            .await
            .map_err(|_| error(StatusCode::GATEWAY_TIMEOUT, "balance worker timed out"))?
            .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE, "balance worker stopped"))?
    }

    pub fn router(self) -> Router {
        Router::new()
            .route("/catalog", get(catalog))
            .route("/battles", post(create))
            .route("/battles/{id}", get(state).delete(close))
            .route("/battles/{id}/report", get(report))
            .route("/battles/{id}/command", post(command))
            .layer(DefaultBodyLimit::max(16 * 1024))
            .with_state(self)
    }
}

async fn catalog(State(service): State<Service>) -> Reply {
    Ok(Json(
        json!({"snapshotHash": service.snapshot.hash().map_err(|e| error(StatusCode::INTERNAL_SERVER_ERROR, e))?,
        "source": service.snapshot.source, "codeRevision": env!("AC_BASE_REVISION"), "engineSourceHash": super::model::engine_source_hash(), "suite": service.suite,
        "values": service.snapshot.values}),
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Create {
    scenario_id: String,
    patch_id: String,
    seed: i64,
    human_left: bool,
    #[serde(default)]
    overrides: BTreeMap<String, f64>,
}

async fn create(State(service): State<Service>, Json(request): Json<Create>) -> Reply {
    service
        .dispatch(move |worker| {
            let scenario = worker
                .suite
                .scenario(&request.scenario_id)
                .map_err(|e| error(StatusCode::BAD_REQUEST, e))?;
            let mut patch = worker
                .suite
                .patch(&request.patch_id)
                .map_err(|e| error(StatusCode::BAD_REQUEST, e))?;
            if request.overrides.len() > 32 {
                return Err(error(StatusCode::BAD_REQUEST, "too many overrides"));
            }
            if !request.overrides.is_empty() {
                for (key, value) in &request.overrides {
                    validate_value(key, *value).map_err(|e| error(StatusCode::BAD_REQUEST, e))?;
                    if !worker.snapshot.values.contains_key(key) {
                        return Err(error(StatusCode::BAD_REQUEST, "unknown override"));
                    }
                }
                let custom = patch.get_or_insert_with(|| Patch {
                    id: "custom".into(),
                    label: "사용자 수정안".into(),
                    question: "사용자 직접 실험".into(),
                    metric: "사용자 지정".into(),
                    overrides: BTreeMap::new(),
                    scenarios: Vec::new(),
                });
                custom.overrides.extend(request.overrides);
            }
            let battle = Battle::new(
                &worker.snapshot,
                scenario,
                patch.as_ref(),
                request.seed,
                request.human_left,
            )
            .map_err(|e| error(StatusCode::BAD_REQUEST, e))?;
            worker.battle = Some(battle);
            worker.id = uuid::Uuid::new_v4().to_string();
            worker.paused = true;
            worker.speed = 1;
            worker.failure = None;
            worker.state(0)
        })
        .await
}

#[derive(Deserialize)]
struct Cursor {
    #[serde(default)]
    after: usize,
}
async fn state(
    State(service): State<Service>,
    Path(id): Path<String>,
    Query(cursor): Query<Cursor>,
) -> Reply {
    service
        .dispatch(move |w| {
            w.require_id(&id)?;
            w.state(cursor.after)
        })
        .await
}

async fn report(State(service): State<Service>, Path(id): Path<String>) -> Reply {
    service.dispatch(move |w| {
        w.require_id(&id)?;
        let battle = w.battle.as_ref().ok_or_else(|| error(StatusCode::GONE, "battle expired"))?;
        Ok(Json(json!({"battleId": w.id, "snapshotHash": w.snapshot.hash().map_err(|e| error(StatusCode::INTERNAL_SERVER_ERROR, e))?,
            "source": w.snapshot.source, "codeRevision": env!("AC_BASE_REVISION"), "engineSourceHash": super::model::engine_source_hash(), "humanLeft": battle.human_left,
            "report": battle.report(true)})))
    }).await
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
enum Command {
    Cast {
        magic: String,
        position: ac_sim::game::domain::object::vector3::Vector3,
    },
    Pause {
        paused: bool,
    },
    Speed {
        speed: u32,
    },
}

async fn command(
    State(service): State<Service>,
    Path(id): Path<String>,
    Json(command): Json<Command>,
) -> Reply {
    service
        .dispatch(move |w| {
            w.require_id(&id)?;
            match command {
                Command::Cast { magic, position } => {
                    if w.paused || w.failure.is_some() {
                        return Err(error(StatusCode::CONFLICT, "battle paused or failed"));
                    }
                    let battle = w
                        .battle
                        .as_mut()
                        .ok_or_else(|| error(StatusCode::GONE, "battle expired"))?;
                    if !battle.human_left {
                        return Err(error(StatusCode::CONFLICT, "automatic battle"));
                    }
                    battle
                        .cast(Cast {
                            tick: battle.tick,
                            side: ac_sim::game::dto::Master::LeftPlayer,
                            magic,
                            position,
                        })
                        .map_err(|e| error(StatusCode::BAD_REQUEST, e))?;
                }
                Command::Pause { paused } => w.paused = paused,
                Command::Speed { speed } => {
                    if ![1, 2, 4].contains(&speed) {
                        return Err(error(StatusCode::BAD_REQUEST, "speed must be 1, 2 or 4"));
                    }
                    w.speed = speed;
                }
            }
            Ok(Json(json!({"battleId": w.id, "accepted": true})))
        })
        .await
}

async fn close(State(service): State<Service>, Path(id): Path<String>) -> Reply {
    service
        .dispatch(move |w| {
            w.require_id(&id)?;
            w.battle = None;
            Ok(Json(json!({"closed": true})))
        })
        .await
}
