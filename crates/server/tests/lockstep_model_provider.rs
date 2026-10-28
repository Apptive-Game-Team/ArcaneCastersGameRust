//! 확정 모델 요청이 실제 HTTP provider와 오가는 경로를 로컬 mock 서버로 검사한다.
//!
//! 실제 `ReqwestLlmHttpClient`, 실제 `LlmThreadPool`, 실제 `LlmProviderHealth`와 key supplier를 쓴다.
//! 상수만 돌려주는 stub으로 IO 통합을 대신하지 않는다. 유료 API나 운영 provider로는 요청하지 않는다.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_game_server::bot::llm::jev_provider_client::JevProviderClient;
use ac_game_server::bot::llm::llm_bot_properties::{DEFAULT_JEV_MODEL, LlmBotProperties};
use ac_game_server::bot::llm::llm_call_failure::LlmCallFailure;
use ac_game_server::bot::llm::llm_decision_source::KeySupplier;
use ac_game_server::bot::llm::llm_executor::{
    LlmExecutor, LlmTask, LlmThreadPool, RejectedExecution,
};
use ac_game_server::bot::llm::llm_http_client::ReqwestLlmHttpClient;
use ac_game_server::bot::llm::llm_provider_client::LlmProviderClient;
use ac_game_server::bot::llm::llm_provider_health::LlmProviderHealth;
use ac_game_server::lockstep_model::{
    ACCEPTED, BACKED_OFF, CAST_POLICY, COMPLETED, FAILED, ModelAimGroup, ModelEvent, ModelGateway,
    ModelOption, ModelRequest, ModelRequestPayload, ModelSlot, ModelStateEntry, REJECTED,
    STANCE_POLICY, payload_hash,
};
use ac_sim::game::domain::bot::bot_persona::BotBrainType;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;

/// mock provider가 돌려줄 응답이다. 테스트가 바꿔 끼운다.
#[derive(Clone)]
enum Reply {
    Ok(String),
    Status(u16, String, Option<String>),
    Slow(Duration, String),
}

#[derive(Clone)]
struct Mock {
    reply: Arc<Mutex<Reply>>,
    calls: Arc<AtomicUsize>,
    bodies: Arc<Mutex<Vec<String>>>,
    keys: Arc<Mutex<Vec<String>>>,
}

async fn handle(State(mock): State<Mock>, headers: HeaderMap, body: String) -> Response {
    mock.calls.fetch_add(1, Ordering::SeqCst);
    mock.bodies.lock().unwrap().push(body);
    if let Some(value) = headers.get("Authorization").and_then(|v| v.to_str().ok()) {
        mock.keys.lock().unwrap().push(value.to_string());
    }
    let reply = mock.reply.lock().unwrap().clone();
    match reply {
        Reply::Ok(text) => (StatusCode::OK, text).into_response(),
        Reply::Status(status, text, retry_after) => {
            let mut response = (
                StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                text,
            )
                .into_response();
            if let Some(retry_after) = retry_after {
                response
                    .headers_mut()
                    .insert("Retry-After", retry_after.parse().unwrap());
            }
            response
        }
        Reply::Slow(delay, text) => {
            tokio::time::sleep(delay).await;
            (StatusCode::OK, text).into_response()
        }
    }
}

struct Server {
    mock: Mock,
    url: String,
}

async fn start_mock() -> Server {
    let mock = Mock {
        reply: Arc::new(Mutex::new(Reply::Ok(jev_answer("p0")))),
        calls: Arc::new(AtomicUsize::new(0)),
        bodies: Arc::new(Mutex::new(Vec::new())),
        keys: Arc::new(Mutex::new(Vec::new())),
    };
    let router = axum::Router::new()
        .route("/v1/systemone", post(handle))
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/systemone", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    Server { mock, url }
}

fn jev_answer(choice: &str) -> String {
    format!(r#"{{"answers":{{"play":{{"type":"choice","choice":"{choice}","confidence":0.9}}}}}}"#)
}

fn jev_stance_answer(choice: &str) -> String {
    format!(
        r#"{{"answers":{{"stance":{{"type":"choice","choice":"{choice}","confidence":0.8}}}}}}"#
    )
}

fn option(key: &str, text: &str) -> ModelOption {
    ModelOption {
        key: key.to_string(),
        text: text.to_string(),
    }
}

fn payload(policy: &str) -> ModelRequestPayload {
    let criteria = if policy == STANCE_POLICY {
        vec![
            option("attack", "Attack: cast fire_shot at the base"),
            option("defend", "Defend: the cautious rule bot's play"),
            option("save", "Save: hold mana for rock_golem_summon"),
        ]
    } else {
        vec![
            option("p0", "fire_shot (damage spell, cost 3) hits 1 enemy unit"),
            option("wait", "Cast nothing now and keep the mana"),
        ]
    };
    ModelRequestPayload {
        policy: policy.to_string(),
        criteria,
        state: vec![
            ModelStateEntry {
                key: "mana".to_string(),
                json: "5".to_string(),
            },
            ModelStateEntry {
                key: "enemyNearOurBase".to_string(),
                json: "true".to_string(),
            },
        ],
        aims: vec![],
    }
}

fn request(policy: &str, sequence: i64, tick: u32) -> ModelRequest {
    let payload = payload(policy);
    ModelRequest {
        slot: 0,
        generation: 0,
        sequence,
        observation_tick: tick,
        digest: "a".repeat(64),
        payload_hash: payload_hash(&payload),
        payload,
    }
}

/// 언제나 가득 찬 pool이다.
struct RejectingExecutor;

/// 실제 pool의 job이 결과 큐 기록까지 마쳤는지 확인한다.
struct ObservedExecutor {
    pool: Arc<dyn LlmExecutor>,
    finished: Arc<AtomicUsize>,
}

impl LlmExecutor for ObservedExecutor {
    fn execute(&self, task: LlmTask) -> Result<(), RejectedExecution> {
        let finished = self.finished.clone();
        self.pool.execute(Box::new(move || {
            task();
            finished.fetch_add(1, Ordering::SeqCst);
        }))
    }
}

async fn wait_for_job(finished: &AtomicUsize) {
    for _ in 0..200 {
        if finished.load(Ordering::SeqCst) > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("provider job did not finish");
}

impl LlmExecutor for RejectingExecutor {
    fn execute(&self, _task: LlmTask) -> Result<(), RejectedExecution> {
        Err(RejectedExecution)
    }
}

fn gateway(
    url: &str,
    stance: bool,
    timeout: Duration,
    key: KeySupplier,
    executor: Arc<dyn LlmExecutor>,
    health: Arc<LlmProviderHealth>,
) -> ModelGateway {
    paced_gateway(url, stance, timeout, key, executor, health, 0)
}

fn paced_gateway(
    url: &str,
    stance: bool,
    timeout: Duration,
    key: KeySupplier,
    executor: Arc<dyn LlmExecutor>,
    health: Arc<LlmProviderHealth>,
    min_interval_ticks: u32,
) -> ModelGateway {
    let jev = Arc::new(JevProviderClient::new(url, DEFAULT_JEV_MODEL));
    let client: Arc<dyn LlmProviderClient> = jev.clone();
    let http = Arc::new(
        ReqwestLlmHttpClient::new(timeout, tokio::runtime::Handle::current()).expect("http client"),
    );
    let mut slots = HashMap::new();
    slots.insert(
        0,
        Arc::new(ModelSlot {
            brain_type: BotBrainType::Jev,
            client,
            jev: Some(jev),
            stance,
            model: DEFAULT_JEV_MODEL.to_string(),
            health,
            terminal_ticks: ModelGateway::terminal_ticks(
                timeout.as_millis().max(1).min(i32::MAX as u128) as i32,
            ),
            min_interval_ticks,
        }),
    );
    ModelGateway::new(slots, http, key, executor)
}

fn mock_key() -> KeySupplier {
    Arc::new(|| Ok("sk-mock-local".to_string()))
}

/// 실제 요청 thread pool이다.
fn pool_of(size: usize) -> Option<Arc<dyn LlmExecutor>> {
    LlmThreadPool::new(size).map(|pool| pool as Arc<dyn LlmExecutor>)
}

fn health() -> Arc<LlmProviderHealth> {
    Arc::new(LlmProviderHealth::new(
        BotBrainType::Jev,
        Arc::new(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_millis() as i64)
                .unwrap_or_default()
        }),
    ))
}

async fn settle(gate: &mut ModelGateway, tick: u32) -> Vec<ModelEvent> {
    for _ in 0..200 {
        let events = gate.drain(tick);
        if !events.is_empty() {
            return events;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    Vec::new()
}

#[tokio::test]
async fn a_confirmed_request_reaches_the_provider_and_its_answer_comes_back_as_an_event() {
    let server = start_mock().await;
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    let events = gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, ACCEPTED);
    assert_eq!(
        events[0].payload_hash.as_deref(),
        Some(request(CAST_POLICY, 0, 1).payload_hash.as_str())
    );
    assert!(events[0].terminal_tick > 1);
    // 결과가 오기 전에는 아무 것도 확정하지 않는다.
    assert!(gate.drain(1).is_empty());
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome.len(), 1, "{outcome:?}");
    assert_eq!(outcome[0].kind, COMPLETED);
    assert_eq!(outcome[0].play_key.as_deref(), Some("p0"));
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 1);
    // 키는 헤더로만 간다.
    let keys = server.mock.keys.lock().unwrap().clone();
    assert_eq!(keys, vec!["Bearer sk-mock-local".to_string()]);
    let bodies = server.mock.bodies.lock().unwrap().clone();
    assert!(!bodies[0].contains("sk-mock-local"), "{}", bodies[0]);
    // 관측이 고정한 선택지 본문과 state가 그대로 실린다.
    assert!(bodies[0].contains("fire_shot (damage spell, cost 3) hits 1 enemy unit"));
    assert!(bodies[0].contains("\"enemyNearOurBase\":true"));
}

#[tokio::test]
async fn the_stance_mode_asks_for_a_plan_and_reads_the_stance_answer() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Ok(jev_stance_answer("attack"));
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        true,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    gate.admit(&[request(STANCE_POLICY, 0, 1)], 1)
        .expect("admit");
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome[0].kind, COMPLETED);
    assert_eq!(outcome[0].play_key.as_deref(), Some("attack"));
    assert!(outcome[0].aim_key.is_none());
    let bodies = server.mock.bodies.lock().unwrap().clone();
    assert!(bodies[0].contains("\"stance\""), "{}", bodies[0]);
}

#[tokio::test]
async fn a_cast_payload_is_refused_by_a_stance_session() {
    let server = start_mock().await;
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        true,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    let events = gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    assert_eq!(events[0].kind, REJECTED);
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_full_request_pool_is_refused_on_the_same_confirmed_tick() {
    let server = start_mock().await;
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        Arc::new(RejectingExecutor),
        health(),
    );
    let events = gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, REJECTED);
    assert_eq!(events[0].reason.as_deref(), Some("request pool full"));
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 0);
}

/// 원본처럼 키는 요청 job 안에서 읽는다. 세션 잠금이 DB·cache miss IO를 기다리지 않는다.
#[tokio::test]
async fn the_key_is_read_inside_the_request_job_and_its_failure_counts_against_the_provider() {
    let server = start_mock().await;
    let pool = pool_of(2).expect("pool");
    let reads = Arc::new(AtomicUsize::new(0));
    let counted = reads.clone();
    let key: KeySupplier = Arc::new(move || {
        counted.fetch_add(1, Ordering::SeqCst);
        Err(LlmCallFailure::new("No API key is stored for JEV."))
    });
    let health = health();
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        key,
        pool,
        health.clone(),
    );
    let events = gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    // 수락은 즉시 끝난다. 키 읽기는 아직 일어나지 않았다.
    assert_eq!(events[0].kind, ACCEPTED);
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome[0].kind, FAILED);
    assert_eq!(
        outcome[0].reason.as_deref(),
        Some("No API key is stored for JEV.")
    );
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    // 원본처럼 키 실패도 provider health에 센다.
    assert_eq!(health.consecutive_failures(), 1);
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_provider_failure_ends_the_request_with_a_failed_event() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Status(
        500,
        r#"{"error":{"code":500,"message":"upstream"}}"#.to_string(),
        None,
    );
    let pool = pool_of(2).expect("pool");
    let health = health();
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health.clone(),
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome[0].kind, FAILED);
    assert!(
        outcome[0]
            .reason
            .as_deref()
            .is_some_and(|reason| reason.contains("500")),
        "{outcome:?}"
    );
    assert_eq!(health.consecutive_failures(), 1);
}

#[tokio::test]
async fn a_slow_provider_times_out_and_the_request_ends() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Slow(Duration::from_secs(5), jev_answer("p0"));
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_millis(200),
        mock_key(),
        pool,
        health(),
    );
    let events = gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    // terminal tick은 실제 HTTP timeout에서 나온다.
    assert_eq!(
        events[0].terminal_tick,
        1 + ModelGateway::terminal_ticks(200)
    );
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome[0].kind, FAILED, "{outcome:?}");
}

#[tokio::test]
async fn a_request_still_open_at_its_terminal_tick_ends_as_a_timeout() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Slow(Duration::from_secs(30), jev_answer("p0"));
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(30),
        mock_key(),
        pool,
        health(),
    );
    let accepted = gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    let terminal = accepted[0].terminal_tick;
    assert!(gate.drain(terminal - 3).is_empty());
    let overdue = gate.drain(terminal - 1);
    assert_eq!(overdue.len(), 1);
    assert_eq!(overdue[0].kind, FAILED);
    assert_eq!(overdue[0].reason.as_deref(), Some("provider timed out"));
    // 끝난 요청은 다시 기록하지 않는다.
    assert!(gate.drain(terminal + 10).is_empty());
}

#[tokio::test]
async fn repeated_rate_limits_back_off_and_the_event_says_when_to_resume() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() =
        Reply::Status(429, "{}".to_string(), Some("120".to_string()));
    let pool = pool_of(2).expect("pool");
    let health = health();
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health.clone(),
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome[0].kind, BACKED_OFF, "{outcome:?}");
    assert!(outcome[0].resume_tick > outcome[0].observation_tick);
    assert!(health.is_backing_off());
    // backoff 중의 새 요청은 같은 확정 tick에 거부된다.
    let refused = gate.admit(&[request(CAST_POLICY, 1, 3)], 3).expect("admit");
    assert_eq!(refused[0].kind, REJECTED);
    assert_eq!(
        refused[0].reason.as_deref(),
        Some("provider is backing off")
    );
}

#[tokio::test]
async fn an_answer_outside_the_offered_options_ends_as_an_unknown_selection() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Ok(jev_answer("p9"));
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome[0].kind, FAILED);
    assert_eq!(outcome[0].reason.as_deref(), Some("unknown selection"));
}

#[tokio::test]
async fn a_resent_request_records_nothing_new_and_calls_the_provider_once() {
    let server = start_mock().await;
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    let first = gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    assert_eq!(first.len(), 1);
    // 재접속 재전송이다.
    let again = gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    assert!(again.is_empty());
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome.len(), 1);
    // 결과가 확정된 뒤의 재전송도 provider를 다시 부르지 않는다.
    let after = gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    assert!(after.is_empty());
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn the_same_identity_with_a_different_payload_is_refused() {
    let server = start_mock().await;
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    let mut mutated = request(CAST_POLICY, 0, 1);
    mutated.payload.criteria[0].text.push('!');
    mutated.payload_hash = payload_hash(&mutated.payload);
    assert_eq!(gate.admit(&[mutated], 1), Err("conflicting model request"));
    // 진짜 관측 digest에 다른 payload를 붙인 요청도 거부한다.
    let mut forged = request(CAST_POLICY, 0, 1);
    forged.payload.criteria[0].text.push('!');
    assert_eq!(
        gate.admit(&[forged], 1),
        Err("model request payload does not match its hash")
    );
    // 처음 수락한 요청 하나만 provider에 간다.
    settle(&mut gate, 2).await;
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_request_for_a_slot_without_a_model_bot_or_a_foreign_tick_is_refused() {
    let server = start_mock().await;
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    let mut other_slot = request(CAST_POLICY, 0, 1);
    other_slot.slot = 1;
    assert_eq!(
        gate.admit(&[other_slot], 1),
        Err("model request for a slot without a model bot")
    );
    assert_eq!(
        gate.admit(&[request(CAST_POLICY, 0, 1)], 2),
        Err("model request observation tick does not match the batch")
    );
    let one = request(CAST_POLICY, 0, 1);
    assert_eq!(
        gate.admit(&[one.clone(), one], 1),
        Err("duplicate model request in one batch")
    );
    assert_eq!(
        gate.admit(
            &[
                request(CAST_POLICY, 0, 1),
                request(CAST_POLICY, 1, 1),
                request(CAST_POLICY, 2, 1)
            ],
            1
        ),
        Err("too many model requests")
    );
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_replaced_bot_generation_keeps_its_result_out_of_the_new_bot() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Slow(Duration::from_millis(400), jev_answer("p0"));
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    gate.abandon(0, 1);
    let outcome = settle(&mut gate, 2).await;
    assert!(outcome.is_empty(), "{outcome:?}");
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn an_aim_question_is_asked_for_a_play_with_more_than_one_spot() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Ok(
        r#"{"answers":{"play":{"choice":"p0"},"aim_p0":{"choice":"near_low"}}}"#.to_string(),
    );
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    let mut aimed = request(CAST_POLICY, 0, 1);
    aimed.payload.aims.push(ModelAimGroup {
        play_key: "p0".to_string(),
        aims: vec![
            option("block", "Between our base and the incoming enemies"),
            option("near_low", "Near our base in the low lane (z=2)"),
        ],
    });
    aimed.payload_hash = payload_hash(&aimed.payload);
    gate.admit(&[aimed], 1).expect("admit");
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome[0].kind, COMPLETED);
    assert_eq!(outcome[0].play_key.as_deref(), Some("p0"));
    assert_eq!(outcome[0].aim_key.as_deref(), Some("near_low"));
    let bodies = server.mock.bodies.lock().unwrap().clone();
    assert!(bodies[0].contains("aim_p0"), "{}", bodies[0]);
    assert!(bodies[0].contains("Near our base in the low lane (z=2)"));
}

/// 새 sequence나 generation만 바꿔 HTTP를 몰아치지 못한다.
#[tokio::test]
async fn one_slot_keeps_one_request_open_and_honours_the_frozen_interval() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Slow(Duration::from_secs(10), jev_answer("p0"));
    let pool = pool_of(4).expect("pool");
    let mut gate = paced_gateway(
        &server.url,
        false,
        Duration::from_secs(30),
        mock_key(),
        pool,
        health(),
        10,
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    // 같은 슬롯의 다음 sequence는 앞 요청이 끝나기 전에는 받지 않는다.
    assert_eq!(
        gate.admit(&[request(CAST_POLICY, 1, 2)], 2),
        Err("a model request is already outstanding for this bot")
    );
    // sequence를 건너뛰어도 받지 않는다.
    assert_eq!(
        gate.admit(&[request(CAST_POLICY, 5, 2)], 2),
        Err("unexpected model request sequence")
    );
    // 오래된 generation도 받지 않는다.
    let mut old = request(CAST_POLICY, 0, 2);
    old.generation = -1;
    assert_eq!(gate.admit(&[old], 2), Err("invalid model request identity"));
    for _ in 0..100 {
        if server.mock.calls.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn the_frozen_interval_paces_the_next_request_after_one_finishes() {
    let server = start_mock().await;
    let pool = pool_of(2).expect("pool");
    let mut gate = paced_gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
        10,
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome[0].kind, COMPLETED);
    // 간격 10 tick 안의 요청은 거부한다.
    assert_eq!(
        gate.admit(&[request(CAST_POLICY, 1, 5)], 5),
        Err("model requests are paced by the frozen interval")
    );
    let allowed = gate
        .admit(&[request(CAST_POLICY, 1, 11)], 11)
        .expect("admit");
    assert_eq!(allowed[0].kind, ACCEPTED);
}

/// 신뢰된 generation 교체는 대기 결과를 버리되 슬롯의 호출 간격은 유지한다.
#[tokio::test]
async fn a_new_generation_restarts_sequence_without_bypassing_pacing() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Slow(Duration::from_secs(10), jev_answer("p0"));
    let pool = pool_of(4).expect("pool");
    let mut gate = paced_gateway(
        &server.url,
        false,
        Duration::from_secs(30),
        mock_key(),
        pool,
        health(),
        10,
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    let mut replaced = request(CAST_POLICY, 0, 2);
    replaced.generation = 1;
    assert_eq!(
        gate.admit(&[replaced.clone()], 2),
        Err("model request from an unregistered bot generation")
    );
    gate.abandon(0, 1);
    assert_eq!(
        gate.admit(&[replaced.clone()], 2),
        Err("model requests are paced by the frozen interval")
    );
    replaced.observation_tick = 11;
    let events = gate.admit(&[replaced], 11).expect("admit");
    assert_eq!(events[0].kind, ACCEPTED);
    assert_eq!(events[0].generation, 1);
    // 교체 전 generation의 늦은 결과는 확정하지 않는다.
    let outcome = settle(&mut gate, 12).await;
    assert!(
        outcome.iter().all(|event| event.generation == 1),
        "{outcome:?}"
    );
}

/// backoff 거부에도 재개 tick이 실려야 클라이언트가 그때까지 규칙 brain으로 계속 행동한다.
#[tokio::test]
async fn a_backing_off_provider_says_when_the_rule_brain_can_stop_covering() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() =
        Reply::Status(429, "{}".to_string(), Some("120".to_string()));
    let pool = pool_of(2).expect("pool");
    let health = health();
    let mut gate = paced_gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health.clone(),
        0,
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    let outcome = settle(&mut gate, 2).await;
    assert_eq!(outcome[0].kind, BACKED_OFF, "{outcome:?}");
    // 120초 Retry-After는 2400 tick이다. 결과를 확정한 tick에서 센다.
    assert!(
        outcome[0].resume_tick >= 2 + 2_390 && outcome[0].resume_tick <= 2 + 2_401,
        "{:?}",
        outcome[0]
    );
    // backoff 중의 거부도 같은 재개 시점을 알려준다.
    let refused = gate.admit(&[request(CAST_POLICY, 1, 3)], 3).expect("admit");
    assert_eq!(refused[0].kind, REJECTED);
    assert!(
        refused[0].resume_tick >= 3 + 2_390 && refused[0].resume_tick <= 3 + 2_401,
        "{:?}",
        refused[0]
    );
    assert!(health.is_backing_off());
}

/// 느린 HTTP 뒤에도 재개 tick이 이미 지난 tick이 되지 않는다.
#[tokio::test]
async fn a_slow_backoff_answer_still_resumes_in_the_future() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() =
        Reply::Status(429, "{}".to_string(), Some("1".to_string()));
    let finished = Arc::new(AtomicUsize::new(0));
    let pool = Arc::new(ObservedExecutor {
        pool: pool_of(2).expect("pool"),
        finished: finished.clone(),
    });
    let health = health();
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health.clone(),
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    // HTTP 결과를 받기 전에 tick 500으로 진행하면 deadline timeout이 먼저 확정된다.
    // 이 검사는 응답이 도착한 뒤 확정 처리가 늦어진 경우를 다룬다.
    wait_for_job(&finished).await;
    assert_eq!(health.consecutive_failures(), 1);
    let outcome = settle(&mut gate, 500).await;
    assert_eq!(outcome[0].kind, BACKED_OFF);
    assert!(outcome[0].resume_tick > 500, "{:?}", outcome[0]);
}

/// deadline이 세션 tick 한계를 넘으면 묻지 않는다. C# 검증기의 유효 범위와 같다.
#[tokio::test]
async fn a_request_too_close_to_the_tick_limit_is_refused() {
    let server = start_mock().await;
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    let late = 11_999 - ModelGateway::terminal_ticks(5_000) + 1;
    let events = gate
        .admit(&[request(CAST_POLICY, 0, late)], late)
        .expect("admit");
    assert_eq!(events[0].kind, REJECTED);
    assert_eq!(
        events[0].reason.as_deref(),
        Some("session is too close to its tick limit")
    );
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 0);
}

/// deadline tick에서 결과와 timeout이 겹치면 결과가 이기고 timeout은 남지 않는다.
#[tokio::test]
async fn an_answer_that_lands_on_the_deadline_tick_wins_over_the_timeout() {
    let server = start_mock().await;
    let pool = pool_of(2).expect("pool");
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool,
        health(),
    );
    let accepted = gate.admit(&[request(CAST_POLICY, 0, 1)], 1).expect("admit");
    let terminal = accepted[0].terminal_tick;
    // 결과가 큐에 들어올 때까지 기다린 뒤 deadline tick에서 한 번에 꺼낸다.
    tokio::time::sleep(Duration::from_millis(400)).await;
    let events = gate.drain(terminal - 1);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].kind, COMPLETED);
    // 중복 terminal은 남지 않는다.
    assert!(gate.drain(terminal + 100).is_empty());
}

#[tokio::test]
async fn the_frozen_policy_follows_the_server_settings() {
    let properties = LlmBotProperties::defaults();
    let jev =
        ac_game_server::lockstep_model::policy_snapshot(1, BotBrainType::Jev, &properties, true);
    // JEV 기본 500ms, OpenRouter 기본 1500ms.
    assert_eq!(jev.min_interval_ticks, 10);
    assert_eq!(
        ac_game_server::lockstep_model::policy_snapshot(
            0,
            BotBrainType::Openrouter,
            &properties,
            true
        )
        .min_interval_ticks,
        30
    );
    assert_eq!(jev.mode, "STANCE");
    assert_eq!(
        ac_game_server::lockstep_model::http_timeout(&properties),
        Duration::from_millis(4_000)
    );
}

#[tokio::test]
async fn invalid_second_request_leaves_the_entire_batch_unsubmitted() {
    let server = start_mock().await;
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool_of(2).unwrap(),
        health(),
    );
    let first = request(CAST_POLICY, 0, 1);
    let invalid = request(CAST_POLICY, 2, 1);
    assert_eq!(
        gate.admit(&[first.clone(), invalid], 1),
        Err("unexpected model request sequence")
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 0);
    assert!(gate.drain(2).is_empty());
    assert_eq!(gate.admit(&[first], 1).unwrap()[0].kind, ACCEPTED);
    assert_eq!(settle(&mut gate, 2).await[0].kind, COMPLETED);
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn zero_interval_and_new_generation_cannot_reuse_a_tick_to_flood_the_pool() {
    let server = start_mock().await;
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        Arc::new(RejectingExecutor),
        health(),
    );
    assert_eq!(
        gate.admit(&[request(CAST_POLICY, 0, 1)], 1).unwrap()[0].kind,
        REJECTED
    );
    assert_eq!(
        gate.admit(&[request(CAST_POLICY, 1, 1)], 1),
        Err("model requests are paced by the frozen interval")
    );
    for generation in 1..100 {
        let mut forged = request(CAST_POLICY, 0, 2);
        forged.generation = generation;
        assert_eq!(
            gate.admit(&[forged], 2),
            Err("model request from an unregistered bot generation")
        );
    }
    assert_eq!(
        gate.admit(&[request(CAST_POLICY, 1, 2)], 2).unwrap()[0].kind,
        REJECTED
    );
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_settled_identity_requires_the_same_digest_and_observation() {
    let server = start_mock().await;
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool_of(2).unwrap(),
        health(),
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).unwrap();
    assert_eq!(settle(&mut gate, 2).await[0].kind, COMPLETED);
    let mut changed = request(CAST_POLICY, 0, 1);
    changed.digest = "b".repeat(64);
    assert_eq!(gate.admit(&[changed], 1), Err("conflicting model request"));
    assert_eq!(
        gate.admit(&[request(CAST_POLICY, 0, 3)], 3),
        Err("conflicting model request")
    );
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn delayed_drain_uses_health_clock_remaining_time_instead_of_the_original_window() {
    use std::sync::atomic::AtomicI64;
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() =
        Reply::Status(429, "{}".to_string(), Some("30".to_string()));
    let now = Arc::new(AtomicI64::new(1_000));
    let clock = now.clone();
    let health = Arc::new(LlmProviderHealth::new(
        BotBrainType::Jev,
        Arc::new(move || clock.load(Ordering::SeqCst)),
    ));
    let finished = Arc::new(AtomicUsize::new(0));
    let executor = Arc::new(ObservedExecutor {
        pool: pool_of(2).unwrap(),
        finished: finished.clone(),
    });
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        executor,
        health.clone(),
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).unwrap();
    wait_for_job(&finished).await;
    assert_eq!(health.consecutive_failures(), 1);
    // 응답이 큐에 놓인 뒤 clock이 20초 흐른 상태에서 확정한다.
    now.store(21_000, Ordering::SeqCst);
    let events = settle(&mut gate, 50).await;
    assert_eq!(events[0].kind, BACKED_OFF);
    assert_eq!(events[0].resume_tick, 251);
    let rejected = gate.admit(&[request(CAST_POLICY, 1, 51)], 51).unwrap();
    assert_eq!(rejected[0].kind, REJECTED);
    assert_eq!(rejected[0].resume_tick, 252);
    now.store(31_000, Ordering::SeqCst);
    *server.mock.reply.lock().unwrap() = Reply::Ok(jev_answer("p0"));
    assert_eq!(
        gate.admit(&[request(CAST_POLICY, 2, 52)], 52).unwrap()[0].kind,
        ACCEPTED
    );
    assert_eq!(settle(&mut gate, 53).await[0].kind, COMPLETED);
}

#[tokio::test]
async fn blocking_key_lookup_runs_in_the_worker_and_a_key_panic_is_a_failed_outcome() {
    let server = start_mock().await;
    let reads = Arc::new(AtomicUsize::new(0));
    let entered = reads.clone();
    let (release, wait) = std::sync::mpsc::channel();
    let wait = Mutex::new(wait);
    let key: KeySupplier = Arc::new(move || {
        entered.fetch_add(1, Ordering::SeqCst);
        wait.lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(2))
            .unwrap();
        panic!("fixture key panic");
    });
    let health = health();
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        key,
        pool_of(2).unwrap(),
        health.clone(),
    );
    assert_eq!(
        gate.admit(&[request(CAST_POLICY, 0, 1)], 1).unwrap()[0].kind,
        ACCEPTED
    );
    release.send(()).unwrap();
    let events = settle(&mut gate, 2).await;
    assert_eq!(events[0].kind, FAILED);
    assert_eq!(
        events[0].reason.as_deref(),
        Some("JEV request failed: RuntimeException")
    );
    assert_eq!(health.consecutive_failures(), 1);
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert_eq!(server.mock.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn rejected_credentials_notify_the_original_invalidation_listener() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Status(401, "{}".to_string(), None);
    let invalidations = Arc::new(AtomicUsize::new(0));
    let heard = invalidations.clone();
    let health = Arc::new(LlmProviderHealth::with_listener(
        BotBrainType::Jev,
        Arc::new(|| 0),
        Box::new(move |failure| {
            assert_eq!(failure.status(), 401);
            heard.fetch_add(1, Ordering::SeqCst);
        }),
    ));
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool_of(2).unwrap(),
        health.clone(),
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).unwrap();
    assert_eq!(settle(&mut gate, 2).await[0].kind, FAILED);
    assert_eq!(health.consecutive_failures(), 1);
    assert_eq!(invalidations.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_provider_echoing_the_key_cannot_put_it_in_events_or_key_invalidation() {
    let server = start_mock().await;
    *server.mock.reply.lock().unwrap() = Reply::Status(
        401,
        r#"{"error":{"message":"invalid sk-mock-local"}}"#.to_string(),
        None,
    );
    let heard = Arc::new(AtomicUsize::new(0));
    let counted = heard.clone();
    let health = Arc::new(LlmProviderHealth::with_listener(
        BotBrainType::Jev,
        Arc::new(|| 0),
        Box::new(move |failure| {
            assert!(!failure.message().contains("sk-mock-local"));
            assert!(
                !failure
                    .provider_message()
                    .unwrap_or("")
                    .contains("sk-mock-local")
            );
            counted.fetch_add(1, Ordering::SeqCst);
        }),
    ));
    let mut gate = gateway(
        &server.url,
        false,
        Duration::from_secs(5),
        mock_key(),
        pool_of(2).unwrap(),
        health,
    );
    gate.admit(&[request(CAST_POLICY, 0, 1)], 1).unwrap();
    let events = settle(&mut gate, 2).await;
    assert_eq!(events[0].kind, FAILED);
    assert!(
        !serde_json::to_string(&events)
            .unwrap()
            .contains("sk-mock-local")
    );
    assert_eq!(heard.load(Ordering::SeqCst), 1);
}
