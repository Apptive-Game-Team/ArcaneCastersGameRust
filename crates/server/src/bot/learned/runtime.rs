use crate::bot::llm::llm_executor::{LlmExecutor, LlmThreadPool};
use ac_sim::game::{
    domain::{
        bot::{
            bot_brain::InputDecision, bot_decision_source::BotDecisionSource, bot_eye::BotEye,
            bot_persona::BotPersona,
        },
        object::vector3::Vector3,
        parameters::Parameters,
    },
    dto::Master,
    service::game_context::GameContext,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub const PROTOCOL: &str = "learned-bot-v1";

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Model {
    pub version: String,
    pub checkpoint_sha256: String,
    pub magic_names: Vec<String>,
    pub grid_shape: [usize; 2],
    pub protocol: String,
}

#[derive(Deserialize)]
pub struct Configuration {
    pub models: Vec<Model>,
    pub assignments: HashMap<i64, String>,
}

impl Configuration {
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            !self.models.is_empty() && self.models.len() <= 8,
            "one to eight learned models required"
        );
        let mut versions = HashSet::new();
        for model in &self.models {
            anyhow::ensure!(
                !model.version.is_empty()
                    && model.version.len() <= 80
                    && model
                        .version
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "invalid learned model version"
            );
            anyhow::ensure!(
                versions.insert(&model.version),
                "duplicate learned model version"
            );
            anyhow::ensure!(
                model.protocol == PROTOCOL && model.grid_shape == [18, 10],
                "unsupported learned model contract"
            );
            anyhow::ensure!(
                model.checkpoint_sha256.len() == 64
                    && model
                        .checkpoint_sha256
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit()),
                "invalid learned model digest"
            );
            let names: HashSet<_> = model.magic_names.iter().collect();
            anyhow::ensure!(
                !names.is_empty()
                    && names.len() <= 128
                    && names.len() == model.magic_names.len()
                    && names.iter().all(|name| !name.is_empty()
                        && name.len() <= 100
                        && name
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')),
                "invalid learned magic names"
            );
        }
        anyhow::ensure!(
            self.assignments.len() <= 256
                && self
                    .assignments
                    .iter()
                    .all(|(id, version)| *id < 0 && versions.contains(version)),
            "invalid learned bot assignment"
        );
        Ok(())
    }
}

pub struct Runtime {
    config: Configuration,
    client: reqwest::Client,
    handle: tokio::runtime::Handle,
    pool: Arc<dyn LlmExecutor>,
    endpoint: String,
    token: String,
    max_age: Duration,
    interval: Duration,
}

impl Runtime {
    pub fn from_env(handle: tokio::runtime::Handle) -> anyhow::Result<Option<Arc<Self>>> {
        let Ok(path) = std::env::var("LEARNED_BOT_CONFIG") else {
            return Ok(None);
        };
        let bytes = std::fs::read(path)?;
        anyhow::ensure!(bytes.len() <= 128 * 1024, "learned bot config too large");
        let config: Configuration = serde_json::from_slice(&bytes)?;
        config.validate()?;
        let endpoint = std::env::var("LEARNED_BOT_URL")?;
        let url = reqwest::Url::parse(&endpoint)?;
        anyhow::ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
                && url.path() == "/infer",
            "invalid learned bot endpoint"
        );
        let token = if let Ok(path) = std::env::var("LEARNED_BOT_TOKEN_FILE") {
            std::fs::read_to_string(path)?.trim().to_string()
        } else {
            std::env::var("LEARNED_BOT_TOKEN")?
        };
        anyhow::ensure!(
            token.len() >= 32 && !token.contains(['\r', '\n']),
            "invalid learned bot token"
        );
        let timeout = number("LEARNED_BOT_TIMEOUT_MS", 300, 10, 5000)?;
        let max_age = number("LEARNED_BOT_MAX_AGE_MS", 1000, timeout, 10000)?;
        let interval = number("LEARNED_BOT_INTERVAL_MS", 500, 100, 10000)?;
        let workers = number("LEARNED_BOT_WORKERS", 2, 1, 8)?;
        let pool = LlmThreadPool::new(workers as usize)
            .ok_or_else(|| anyhow::anyhow!("cannot start learned request workers"))?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_millis(timeout))
            .connect_timeout(Duration::from_millis(timeout))
            .build()?;
        Ok(Some(Arc::new(Self {
            config,
            client,
            handle,
            pool,
            endpoint,
            token,
            max_age: Duration::from_millis(max_age),
            interval: Duration::from_millis(interval),
        })))
    }

    pub fn assigned(&self, persona: &BotPersona) -> bool {
        persona.enabled
            && !persona.hospitality
            && self.config.assignments.contains_key(&persona.user_id)
    }

    pub fn wrap(
        self: &Arc<Self>,
        persona: &BotPersona,
        fallback: Box<dyn BotDecisionSource>,
    ) -> Box<dyn BotDecisionSource> {
        let Some(version) = self.config.assignments.get(&persona.user_id) else {
            return fallback;
        };
        let Some(model) = self.config.models.iter().find(|m| m.version == *version) else {
            return fallback;
        };
        Box::new(Source {
            runtime: self.clone(),
            model: model.clone(),
            fallback,
            state: Arc::new(Mutex::new(State::default())),
            id: uuid::Uuid::new_v4().to_string(),
        })
    }

    pub fn shutdown(&self) {
        self.pool.shutdown();
    }

    /// 로드된 모델의 전체 계약을 대조하며 조회 실패 시 신규 매칭에서 제외합니다.
    pub fn available_assignments(&self) -> HashMap<i64, String> {
        let result: Result<Value, ()> = self.handle.block_on(async {
            let url = reqwest::Url::parse(&self.endpoint)
                .map_err(|_| ())?
                .join("/models")
                .map_err(|_| ())?;
            let mut response = self
                .client
                .get(url)
                .bearer_auth(&self.token)
                .send()
                .await
                .map_err(|_| ())?;
            if !response.status().is_success() {
                return Err(());
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
                if bytes.len() + chunk.len() > 128 * 1024 {
                    return Err(());
                }
                bytes.extend_from_slice(&chunk);
            }
            serde_json::from_slice(&bytes).map_err(|_| ())
        });
        let Ok(response) = result else {
            return HashMap::new();
        };
        if response["protocol"] != PROTOCOL {
            return HashMap::new();
        }
        let Ok(models) = serde_json::from_value::<Vec<Model>>(response["models"].clone()) else {
            return HashMap::new();
        };
        self.config
            .assignments
            .iter()
            .filter(|(_, version)| {
                self.config
                    .models
                    .iter()
                    .any(|model| &model.version == *version && models.contains(model))
            })
            .map(|(id, version)| (*id, version.clone()))
            .collect()
    }

    pub fn permits_match(&self, ids: &[i64]) -> bool {
        let required: Vec<_> = ids
            .iter()
            .filter(|id| self.config.assignments.contains_key(id))
            .collect();
        if required.is_empty() {
            return true;
        }
        let available = self.available_assignments();
        required.iter().all(|id| available.contains_key(id))
    }

    pub fn unavailable_bot_ids(&self) -> HashSet<i64> {
        let available = self.available_assignments();
        self.config
            .assignments
            .keys()
            .filter(|id| !available.contains_key(id))
            .copied()
            .collect()
    }

    fn post(&self, payload: &Value) -> Result<Value, ()> {
        self.handle.block_on(async {
            let mut response = self
                .client
                .post(&self.endpoint)
                .bearer_auth(&self.token)
                .json(payload)
                .send()
                .await
                .map_err(|_| ())?;
            if !response.status().is_success() {
                return Err(());
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
                if bytes.len() + chunk.len() > 4096 {
                    return Err(());
                }
                bytes.extend_from_slice(&chunk);
            }
            serde_json::from_slice(&bytes).map_err(|_| ())
        })
    }
}

fn number(key: &str, default: u64, min: u64, max: u64) -> anyhow::Result<u64> {
    let value = std::env::var(key)
        .ok()
        .map(|s| s.parse::<u64>())
        .transpose()?
        .unwrap_or(default);
    anyhow::ensure!((min..=max).contains(&value), "invalid {key}");
    Ok(value)
}

#[derive(Default)]
struct State {
    fallback: bool,
    in_flight: bool,
    outcome: Option<(Instant, Result<Option<InputDecision>, ()>)>,
    previous: Option<Value>,
    last_submit: Option<Instant>,
    accepted: Option<(String, Instant)>,
}

struct Source {
    runtime: Arc<Runtime>,
    model: Model,
    fallback: Box<dyn BotDecisionSource>,
    state: Arc<Mutex<State>>,
    id: String,
}

impl BotDecisionSource for Source {
    fn observe(&self, context: &GameContext, side: Master) {
        let now = Instant::now();
        let previous = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.in_flight
                || state.outcome.is_some()
                || state
                    .last_submit
                    .is_some_and(|last| last.elapsed() < self.runtime.interval)
            {
                return;
            }
            state.last_submit = Some(now);
            state.previous.clone()
        };
        let (observation, catalog) =
            match super::observation::observe(context, side, &self.model.magic_names) {
                Ok(value) => value,
                Err(reason) => {
                    self.state
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .fallback = true;
                    metrics::counter!("bot_learned_fallback_total", "reason" => "observation")
                        .increment(1);
                    metrics::counter!("bot_learned_observation_rejected_total", "reason" => reason)
                        .increment(1);
                    return;
                }
            };
        let request_id = format!("{}:{}", self.id, context.get_frame_num());
        let payload = json!({"protocol":PROTOCOL,"request_id":request_id,"model_version":self.model.version,
            "checkpoint_sha256":self.model.checkpoint_sha256,"magic_catalog":catalog,"observation":observation,"previous":previous});
        let state = self.state.clone();
        {
            let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
            state.in_flight = true;
            state.fallback = false;
            state.previous = Some(observation.clone());
        }
        let runtime = self.runtime.clone();
        let model = self.model.clone();
        let submitted = self.runtime.pool.execute(Box::new(move || {
            metrics::histogram!("bot_learned_queue_seconds").record(now.elapsed().as_secs_f64());
            let request_started = Instant::now();
            let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if now.elapsed() > runtime.max_age { return Err(()); }
                let response = runtime.post(&payload)?;
                if now.elapsed() > runtime.max_age { return Err(()); }
                decode(&response, &request_id, &model, &observation)
            })).unwrap_or(Err(()));
            metrics::counter!("bot_learned_requests_total", "result" => if answer.is_ok() {"ok"} else {"failed"}).increment(1);
            metrics::histogram!("bot_learned_request_seconds").record(request_started.elapsed().as_secs_f64());
            if let Ok(ref decision) = answer {
                metrics::counter!("bot_learned_choices_total", "action" => if decision.is_some() {"cast"} else {"wait"}).increment(1);
            }
            let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
            state.in_flight = false;
            state.outcome = Some((now, answer));
        }));
        if submitted.is_err() {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            state.in_flight = false;
            state.fallback = true;
            metrics::counter!("bot_learned_fallback_total", "reason" => "queue").increment(1);
        }
    }

    fn think(
        &self,
        eye: &BotEye,
        params: &Parameters,
        side: Master,
        overdue: bool,
    ) -> Option<InputDecision> {
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((started, result)) = state.outcome.take() {
                if started.elapsed() <= self.runtime.max_age {
                    if let Ok(decision) = result {
                        state.accepted = decision.as_ref().map(|d| (d.rule_id.clone(), started));
                        return decision;
                    }
                }
                metrics::counter!("bot_learned_fallback_total", "reason" => "response")
                    .increment(1);
                state.fallback = true;
            } else if (state.in_flight
                && state
                    .last_submit
                    .is_some_and(|start| start.elapsed() <= self.runtime.max_age))
                || (!state.fallback
                    && state
                        .last_submit
                        .is_some_and(|start| start.elapsed() < self.runtime.interval))
            {
                return None;
            }
        }
        self.fallback.think(eye, params, side, overdue)
    }

    fn decision_is_current(&self, decision: &InputDecision) -> bool {
        if !decision.rule_id.starts_with("learned:") {
            return true;
        }
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .accepted
            .as_ref()
            .is_some_and(|(id, started)| {
                *id == decision.rule_id && started.elapsed() <= self.runtime.max_age
            })
    }
}

fn decode(
    response: &Value,
    request_id: &str,
    model: &Model,
    observation: &Value,
) -> Result<Option<InputDecision>, ()> {
    if response["protocol"] != PROTOCOL
        || response["request_id"] != request_id
        || response["frame"] != observation["frame"]
        || response["model_version"] != model.version
        || response["checkpoint_sha256"] != model.checkpoint_sha256
    {
        return Err(());
    }
    let action = response["action"]
        .as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .ok_or(())?;
    if observation["mask"].get(action).and_then(Value::as_bool) != Some(true) {
        return Err(());
    }
    if action == 0 {
        return Ok(None);
    }
    let candidate = observation["candidates"].get(action - 1).ok_or(())?;
    let x = candidate["x"].as_f64().ok_or(())?;
    let z = candidate["z"].as_f64().ok_or(())?;
    if !x.is_finite() || !z.is_finite() {
        return Err(());
    }
    Ok(Some(InputDecision {
        magic_id: candidate["magic_id"].as_i64().ok_or(())?,
        target: Vector3::new(x as f32, 0., z as f32),
        rule_id: format!("learned:{request_id}"),
        reason: format!("model {}", model.version),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::{
        learned::tests::{context, model},
        llm::test_support::{ManualExecutor, RejectingExecutor},
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fallback(Arc<AtomicUsize>);
    impl BotDecisionSource for Fallback {
        fn think(&self, _: &BotEye, _: &Parameters, _: Master, _: bool) -> Option<InputDecision> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Some(InputDecision {
                magic_id: 995,
                target: Vector3::ZERO,
                rule_id: "rule".into(),
                reason: "test".into(),
            })
        }
    }
    fn source(
        pool: Arc<dyn LlmExecutor>,
        handle: tokio::runtime::Handle,
    ) -> (Source, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let runtime = Arc::new(Runtime {
            config: Configuration {
                models: vec![model()],
                assignments: HashMap::from([(-1, "test-v9".into())]),
            },
            client: reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_millis(50))
                .build()
                .unwrap(),
            handle,
            pool,
            endpoint: "http://127.0.0.1:1/infer".into(),
            token: "test".repeat(8),
            max_age: Duration::from_secs(1),
            interval: Duration::from_millis(500),
        });
        (
            Source {
                runtime,
                model: model(),
                fallback: Box::new(Fallback(calls.clone())),
                state: Arc::new(Mutex::new(State::default())),
                id: uuid::Uuid::new_v4().to_string(),
            },
            calls,
        )
    }
    fn think(source: &Source) -> Option<InputDecision> {
        source.think(
            &BotEye::new(vec![], vec![995], 10, 100),
            context().get_parameters(),
            Master::LeftPlayer,
            false,
        )
    }

    #[test]
    fn admission_requires_live_exact_model_and_recovers_without_restart() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (mut source, _) = source(Arc::new(ManualExecutor::default()), rt.handle().clone());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        Arc::get_mut(&mut source.runtime).unwrap().endpoint = format!("http://{address}/infer");
        let expected = model();
        let good = json!({"protocol":PROTOCOL,"models":[expected]});
        let mut wrong_hash = good.clone();
        wrong_hash["models"][0]["checkpoint_sha256"] = json!("b".repeat(64));
        let mut wrong_names = good.clone();
        wrong_names["models"][0]["magic_names"] = json!(["other"]);
        let replies = vec![
            json!({"protocol":PROTOCOL,"models":[]}),
            wrong_hash,
            wrong_names,
            good.clone(),
            good,
        ];
        let server = std::thread::spawn(move || {
            for reply in replies {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                assert!(first.starts_with("GET /models "));
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    assert!(!line.is_empty());
                }
                let body = reply.to_string();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                )
                .unwrap();
            }
        });
        assert!(source.runtime.permits_match(&[1, -2]));
        for _ in 0..3 {
            assert!(!source.runtime.permits_match(&[-1]));
        }
        assert!(source.runtime.permits_match(&[-1]));
        assert_eq!(
            source
                .runtime
                .available_assignments()
                .get(&-1)
                .map(String::as_str),
            Some("test-v9")
        );
        server.join().unwrap();
        // 모델 프로세스가 사라지면 다음 매칭부터 제외하고 기존 RULE 경로는 유지합니다.
        assert!(!source.runtime.permits_match(&[-1]));
        assert!(source.runtime.unavailable_bot_ids().contains(&-1));
    }
    #[test]
    fn reply_must_match_request_frame_model_and_legal_candidate() {
        let model = model();
        let (obs, _) =
            super::super::observation::observe(&context(), Master::LeftPlayer, &model.magic_names)
                .unwrap();
        let good = json!({"protocol":PROTOCOL,"request_id":"game-a:0","frame":obs["frame"],
            "model_version":model.version,"checkpoint_sha256":model.checkpoint_sha256,"action":6});
        assert_eq!(
            decode(&good, "game-a:0", &model, &obs)
                .unwrap()
                .unwrap()
                .magic_id,
            995
        );
        for (key, value) in [
            ("protocol", json!("v2")),
            ("request_id", json!("game-b:0")),
            ("frame", json!(99)),
            ("model_version", json!("other")),
            ("checkpoint_sha256", json!("bad")),
            ("action", json!(176)),
            ("action", json!(9999)),
        ] {
            let mut bad = good.clone();
            bad[key] = value;
            assert!(decode(&bad, "game-a:0", &model, &obs).is_err(), "{key}");
        }
        let mut wait = good;
        wait["action"] = json!(0);
        assert!(decode(&wait, "game-a:0", &model, &obs).unwrap().is_none());
    }
    #[test]
    fn one_request_per_bot_queue_overflow_and_expiry_fall_back() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let pool = Arc::new(ManualExecutor::default());
        let (source, calls) = source(pool.clone(), rt.handle().clone());
        let ctx = context();
        source.observe(&ctx, Master::LeftPlayer);
        source.observe(&ctx, Master::LeftPlayer);
        assert_eq!(pool.pending(), 1);
        assert!(think(&source).is_none());
        source.state.lock().unwrap().last_submit = Some(Instant::now() - Duration::from_secs(2));
        assert_eq!(think(&source).unwrap().rule_id, "rule");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let weak = Arc::downgrade(&source.state);
        drop(source);
        pool.run_all();
        assert!(weak.upgrade().is_none());
        let (rejected, _) = self::source(Arc::new(RejectingExecutor), rt.handle().clone());
        rejected.observe(&ctx, Master::LeftPlayer);
        assert_eq!(think(&rejected).unwrap().rule_id, "rule");
    }
    #[test]
    fn accepted_wait_does_not_cast_rule_and_delayed_decision_expires() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (source, calls) = source(Arc::new(ManualExecutor::default()), rt.handle().clone());
        let now = Instant::now();
        {
            let mut state = source.state.lock().unwrap();
            state.last_submit = Some(now);
            state.outcome = Some((now, Ok(None)));
        }
        assert!(think(&source).is_none());
        assert!(think(&source).is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let decision = InputDecision {
            magic_id: 995,
            target: Vector3::ZERO,
            rule_id: "learned:test".into(),
            reason: String::new(),
        };
        source.state.lock().unwrap().outcome = Some((now, Ok(Some(decision.clone()))));
        assert!(think(&source).is_some());
        assert!(source.decision_is_current(&decision));
        source.state.lock().unwrap().accepted =
            Some((decision.rule_id.clone(), now - Duration::from_secs(2)));
        assert!(!source.decision_is_current(&decision));
        source.state.lock().unwrap().outcome =
            Some((now - Duration::from_secs(2), Ok(Some(decision))));
        assert_eq!(think(&source).unwrap().rule_id, "rule");
    }

    #[test]
    fn loopback_response_reaches_bot_and_timeout_uses_rule() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        for slow in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse::<usize>().unwrap();
                    }
                }
                let mut bytes = vec![0; length];
                reader.read_exact(&mut bytes).unwrap();
                let request: Value = serde_json::from_slice(&bytes).unwrap();
                assert!(
                    request["observation"]["policy_state"]
                        .get("opponent")
                        .is_none()
                );
                assert_eq!(request["magic_catalog"][0]["id"], 995);
                if slow {
                    std::thread::sleep(Duration::from_millis(100));
                }
                let body = json!({"protocol":request["protocol"],"request_id":request["request_id"],
                    "frame":request["observation"]["frame"],"model_version":request["model_version"],
                    "checkpoint_sha256":request["checkpoint_sha256"],"action":6}).to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
            });
            let rt = tokio::runtime::Runtime::new().unwrap();
            let pool = Arc::new(ManualExecutor::default());
            let (mut source, _) = source(pool.clone(), rt.handle().clone());
            let runtime = Arc::get_mut(&mut source.runtime).unwrap();
            runtime.endpoint = format!("http://{address}/infer");
            if !slow {
                runtime.client = reqwest::Client::builder()
                    .no_proxy()
                    .timeout(Duration::from_secs(2))
                    .build()
                    .unwrap();
                runtime.max_age = Duration::from_secs(3);
            }
            source.observe(&context(), Master::LeftPlayer);
            assert_eq!(pool.pending(), 1);
            pool.run_all();
            let decision = think(&source).unwrap();
            assert_eq!(decision.rule_id.starts_with("learned:"), !slow);
            server.join().unwrap();
        }
    }
}
