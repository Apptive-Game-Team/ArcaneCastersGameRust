//! 실제 provider HTTP와 C# 네트워크 클라이언트가 끝낸 모델 경기를 DB에 한 번 저장한다.

mod support;

use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use ac_game_server::app_state::AppHooks;
use ac_game_server::bot::llm::bot_decision_source_factory::BotDecisionSourceFactory;
use ac_game_server::bot::llm::llm_api_key_provider::LlmApiKeyProvider;
use ac_game_server::bot::llm::llm_api_key_repository::{LlmApiKeyRepository, StoredKey};
use ac_game_server::bot::llm::llm_bot_properties::{LlmBotProperties, LlmBotPropertyValues};
use ac_game_server::bot::llm::llm_candidate_builder::entropy_random;
use ac_game_server::bot::llm::llm_executor::{LlmExecutor, LlmThreadPool};
use ac_game_server::bot::llm::llm_http_client::ReqwestLlmHttpClient;
use ac_game_server::bot::llm::llm_key_cipher::LlmKeyCipher;
use ac_game_server::bot::llm::llm_key_unavailability_recorder::LlmKeyUnavailabilityRecorder;
use ac_game_server::bot::llm::system_clock;
use axum::extract::State;
use axum::http::HeaderMap;
use serde_json::{Value, json};

const FAKE_KEY: &str = "sk-network-model-fixture";
const FAKE_SECRET: &str = "network-model-fixture-secret";

struct FixtureKeyRepository {
    row: StoredKey,
    reads: AtomicUsize,
}

impl LlmApiKeyRepository for FixtureKeyRepository {
    fn find_stored_key(&self, provider: &str) -> Result<Option<StoredKey>, String> {
        assert_eq!(provider, "JEV");
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(Some(self.row.clone()))
    }

    fn mark_unavailable(&self, _: &str, _: i64, _: &str) -> Result<u64, String> {
        panic!("fixture credentials must not be rejected");
    }
}

#[derive(Clone)]
struct ProviderMock {
    calls: Arc<AtomicUsize>,
    authenticated: Arc<AtomicUsize>,
}

async fn provider(
    State(mock): State<ProviderMock>,
    headers: HeaderMap,
    axum::Json(body): axum::Json<Value>,
) -> axum::Json<Value> {
    mock.calls.fetch_add(1, Ordering::SeqCst);
    if headers
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        == Some("Bearer sk-network-model-fixture")
    {
        mock.authenticated.fetch_add(1, Ordering::SeqCst);
    }
    let questions = body["questions"].as_object().expect("JEV questions");
    let mut answers = serde_json::Map::new();
    for (name, question) in questions {
        let options = question["criteria"].as_object().expect("JEV criteria");
        let choice = options
            .keys()
            .find(|key| key.as_str() != "wait")
            .expect("non-wait choice");
        answers.insert(
            name.clone(),
            json!({"type":"choice","choice":choice,"confidence":1.0}),
        );
    }
    axum::Json(json!({"answers":answers}))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Requires an empty disposable database on port 15439 and built C# probe/verifier DLLs"]
async fn a_provider_driven_network_battle_finishes_and_persists_once() {
    let url = std::env::var("AC_LOCKSTEP_TEST_DATABASE_URL").unwrap();
    assert!(
        (url.contains("127.0.0.1:15439/") || url.contains("127.0.0.1:15449/"))
            && url.ends_with("/lockstep_snapshot_test")
    );
    let probe = std::env::var("AC_LOCKSTEP_PROBE_DLL").unwrap();
    let verifier = std::env::var("AC_LOCKSTEP_VERIFIER_DLL").unwrap();
    assert!(std::path::Path::new(&probe).is_file());
    assert!(std::path::Path::new(&verifier).is_file());
    let pool = ac_data::PgPool::connect(&url).await.unwrap();
    let tables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.tables WHERE table_schema='public'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        tables, 0,
        "The disposable database must be empty; do not run beside v1 tests"
    );
    sqlx::raw_sql(include_str!(
        "../../data/tests/fixtures/lockstep_snapshot.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../data/tests/fixtures/lockstep_result.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let migration =
        std::fs::read_to_string(std::env::var("AC_LOCKSTEP_RESULT_MIGRATION").unwrap()).unwrap();
    sqlx::raw_sql(&migration).execute(&pool).await.unwrap();
    let durability =
        std::fs::read_to_string(std::env::var("AC_LOCKSTEP_DURABILITY_MIGRATION").unwrap())
            .unwrap();
    sqlx::raw_sql(&durability).execute(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO game_objects VALUES(2,'game'),(3,'lightning_explosion'),(4,'electric_explode');
         INSERT INTO parameters VALUES(4,'max_mana'),(5,'duration'),(6,'fever_duration'),
             (7,'range'),(8,'mana_cost'),(9,'radius'),(10,'damage'),(11,'shock_stun_duration'),(12,'shock_refresh_duration');
         INSERT INTO parameter_values VALUES(1,4,10),(2,5,10000),(2,6,0),(3,7,20),(3,8,0),
             (4,9,2),(4,10,100),(2,11,1),(2,12,2),(3,9,2),(3,10,100);
         UPDATE magics SET name='lightning_explosion',element='LIGHTNING' WHERE id=7;
         DELETE FROM deck_cards;
         INSERT INTO bot_personas VALUES(-3,'Network Model Bot','ELITE',0,1,0,true,false,'STOIC','JEV',NULL);",
    ).execute(&pool).await.unwrap();

    let mock = ProviderMock {
        calls: Arc::new(AtomicUsize::new(0)),
        authenticated: Arc::new(AtomicUsize::new(0)),
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let provider_url = format!("http://{}/v1/systemone", listener.local_addr().unwrap());
    let router = axum::Router::new()
        .route("/v1/systemone", axum::routing::post(provider))
        .with_state(mock.clone());
    let provider_task = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let notices = Arc::new(AtomicUsize::new(0));
    let received = notices.clone();
    let lobby = axum::Router::new().route(
        "/api/internal/game-sessions/{sessionId}/ended",
        axum::routing::post(move || {
            let received = received.clone();
            async move {
                received.fetch_add(1, Ordering::SeqCst);
                axum::http::StatusCode::OK
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lobby_url = format!("http://{}", listener.local_addr().unwrap());
    let lobby_task = tokio::spawn(async move {
        axum::serve(listener, lobby).await.unwrap();
    });
    let app = support::start_app_with_database(
        AppHooks::default(),
        &[
            ("GAME_MAP_SELECTION", "GRASSLAND"),
            ("LOCKSTEP_VERIFIER_DLL", &verifier),
            ("LOBBY_BASE_URL", &lobby_url),
        ],
        Some(pool.clone()),
    )
    .await;
    let properties = LlmBotProperties::new(LlmBotPropertyValues {
        key_secret: Some(FAKE_SECRET.into()),
        jev_url: Some(provider_url),
        // CARD는 한 장만 낼 수 있어도 wait와 함께 모델에 묻는다. PLAY의 단일 선택 최적화를 피한다.
        jev_mode: Some("CARD".into()),
        jev_min_interval_ms: Some(500),
        timeout_ms: Some(4_000),
        ..Default::default()
    });
    let cipher = LlmKeyCipher::new(FAKE_SECRET);
    let repository = Arc::new(FixtureKeyRepository {
        row: StoredKey {
            encrypted_key: cipher.encrypt("JEV", FAKE_KEY).unwrap(),
            unavailable: false,
            unavailable_reason: None,
        },
        reads: AtomicUsize::new(0),
    });
    let recorder = Arc::new(LlmKeyUnavailabilityRecorder::new(
        repository.clone(),
        &properties,
    ));
    let key_provider = Arc::new(LlmApiKeyProvider::new(
        repository.clone(),
        cipher,
        recorder.clone(),
    ));
    let executor: Arc<dyn LlmExecutor> = LlmThreadPool::new(2).unwrap();
    let factory = Arc::new(BotDecisionSourceFactory::with_parts(
        properties,
        Some(key_provider),
        Some(recorder),
        Arc::new(
            ReqwestLlmHttpClient::new(Duration::from_secs(4), tokio::runtime::Handle::current())
                .unwrap(),
        ),
        Some(executor),
        system_clock(),
        entropy_random(),
    ));
    app.state
        .lockstep
        .set_model_factory(factory.clone())
        .unwrap();

    let session_id = "network-model-provider";
    let http = reqwest::Client::new();
    let start: Value = http
        .post(format!("{}/api/server/lockstep-battles", app.base_url()))
        .bearer_auth(support::server_token())
        .json(&json!({
            "attemptId":session_id,"sessionId":session_id,"participants":[11,-3],
            "simulationVersion":"lockstep-v2","sessionType":"Practice","rightDeck":vec![7;15]
        }))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(start["simulationVersion"], "lockstep-v2");
    let initial: Value = serde_json::from_str(start["initialStateJson"].as_str().unwrap()).unwrap();
    assert!(!serde_json::to_string(&initial).unwrap().contains(FAKE_KEY));
    let policy = initial["modelPolicies"]
        .as_array()
        .expect("frozen model policies");
    assert_eq!(policy.len(), 1);
    assert_eq!(policy[0]["slot"], 1);
    assert_eq!(policy[0]["fallbackToRule"], false);
    assert_eq!(
        repository.reads.load(Ordering::SeqCst),
        0,
        "session creation must not read the key"
    );
    let child = tokio::process::Command::new("dotnet")
        .arg(&probe)
        .arg("--network-model-battle")
        .env("AC_LOCKSTEP_URL", app.base_url())
        .env("AC_LOCKSTEP_SESSION", session_id)
        .env("AC_LOCKSTEP_CAST", "0")
        .env("AC_LOCKSTEP_RECONNECT", "0")
        .env("AC_LOCKSTEP_USER", "11")
        .env("AC_LOCKSTEP_TOKEN", support::player_token(11))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let output = tokio::time::timeout(Duration::from_secs(90), child.wait_with_output())
        .await
        .expect("model network client did not finish")
        .unwrap();
    assert!(
        output.status.success(),
        "client failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["completed"], true, "{report}");
    assert_eq!(report["verifiedComplete"], true, "{report}");
    assert!(
        report["botCasts"].as_u64().is_some_and(|count| count > 0),
        "{report}"
    );
    assert!(
        report["modelAccepted"]
            .as_u64()
            .is_some_and(|count| count > 0),
        "{report}"
    );
    assert!(
        report["modelCompleted"]
            .as_u64()
            .is_some_and(|count| count > 0),
        "{report}"
    );
    assert_eq!(report["initialHash"], start["initialHash"]);
    assert_eq!(report["loser"], "LeftPlayer");
    println!("MODEL NETWORK BATTLE {report}");

    let history_url = format!("{}/api/lockstep/{session_id}/frames?from=0", app.base_url());
    let history: Value = http
        .get(&history_url)
        .bearer_auth(support::player_token(11))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let completed = history["frames"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|frame| frame["modelEvents"].as_array())
        .flatten()
        .filter(|event| event["kind"] == "completed")
        .count();
    assert!(
        completed > 0,
        "a real provider result must be confirmed before the battle ends"
    );
    assert!(mock.calls.load(Ordering::SeqCst) > 0);
    assert_eq!(
        mock.calls.load(Ordering::SeqCst),
        mock.authenticated.load(Ordering::SeqCst)
    );
    assert!(repository.reads.load(Ordering::SeqCst) > 0);
    let server_start = serde_json::from_value(start).unwrap();
    let frames: Vec<ac_game_server::lockstep::ConfirmedFrame> =
        serde_json::from_value(history["frames"].clone()).unwrap();
    let ledger_json: Value = sqlx::query_scalar(
        "SELECT state_json->'checkpoints' FROM lockstep_sessions WHERE session_id=$1",
    )
    .bind(session_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let ledger: ac_game_server::lockstep_checkpoint::CheckpointLedger =
        serde_json::from_value(ledger_json).unwrap();
    ledger.require_complete(frames.len()).unwrap();
    let checkpoints = ledger.agreed();
    let verified = ac_game_server::lockstep_verifier::verify_with_checkpoints(
        std::path::Path::new(&verifier),
        &server_start,
        &frames,
        &checkpoints,
    )
    .await
    .unwrap();
    assert!(
        verified
            .magics
            .iter()
            .any(|row| row.user_id == -3 && row.count > 0),
        "the provider-driven bot must cast"
    );
    let mut tampered = checkpoints.clone();
    tampered.last_mut().unwrap().hash = "f".repeat(64);
    assert!(
        matches!(
            ac_game_server::lockstep_verifier::verify_with_checkpoints(
                std::path::Path::new(&verifier),
                &server_start,
                &frames,
                &tampered
            )
            .await,
            Err(ac_game_server::lockstep_verifier::VerifyError::Rejected)
        ),
        "A forged final state checkpoint must not verify"
    );
    let complete_url = format!("{}/api/lockstep/{session_id}/complete", app.base_url());
    let finish = || {
        http.post(&complete_url)
            .bearer_auth(support::player_token(11))
            .send()
    };
    let saved: Value = finish()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let retry: Value = finish()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(saved, retry);
    let abort_status = http
        .post(format!(
            "{}/api/lockstep/{session_id}/abort",
            app.base_url()
        ))
        .bearer_auth(support::player_token(11))
        .json(&serde_json::json!({"reason":"simulationFailure"}))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(abort_status, reqwest::StatusCode::NO_CONTENT);
    let after_abort: Value = finish()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(saved, after_abort);
    assert_eq!(saved["leftPlayer"], "Lose");
    let counts: (i64, i64) = sqlx::query_as("SELECT (SELECT count(*) FROM lockstep_completed_results), (SELECT count(*) FROM statistic_games)")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(counts, (1, 1));
    let persisted_casts: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(count),0)::bigint FROM statistic_game_magics WHERE user_id=-3",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(persisted_casts > 0);
    let ended: Value = http
        .get(&history_url)
        .bearer_auth(support::player_token(11))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ended["ended"], "completed");
    tokio::time::timeout(Duration::from_secs(10), async {
        while notices.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(notices.load(Ordering::SeqCst), 1);
    println!("MODEL NETWORK RESULT PERSISTED {saved}");
    factory.shutdown();
    app.stop();
    provider_task.abort();
    lobby_task.abort();
    pool.close().await;
}
