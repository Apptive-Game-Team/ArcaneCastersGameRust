//! 실제 provider HTTP 요청 중 두 crash 경계에서 같은 요청을 재호출하지 않는지 확인한다.
mod support;
use ac_game_server::app_state::AppHooks;
use ac_game_server::bot::llm::{
    bot_decision_source_factory::BotDecisionSourceFactory,
    llm_api_key_provider::LlmApiKeyProvider,
    llm_api_key_repository::{LlmApiKeyRepository, StoredKey},
    llm_bot_properties::{LlmBotProperties, LlmBotPropertyValues},
    llm_candidate_builder::entropy_random,
    llm_executor::{LlmExecutor, LlmThreadPool},
    llm_http_client::ReqwestLlmHttpClient,
    llm_key_cipher::LlmKeyCipher,
    llm_key_unavailability_recorder::LlmKeyUnavailabilityRecorder,
    system_clock,
};
use ac_game_server::lockstep_model::{
    ModelOption, ModelRequest, ModelRequestPayload, ModelStateEntry, payload_hash,
};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

struct Keys(StoredKey);
impl LlmApiKeyRepository for Keys {
    fn find_stored_key(&self, _: &str) -> Result<Option<StoredKey>, String> {
        Ok(Some(self.0.clone()))
    }
    fn mark_unavailable(&self, _: &str, _: i64, _: &str) -> Result<u64, String> {
        Ok(0)
    }
}
fn factory(url: &str) -> Arc<BotDecisionSourceFactory> {
    let properties = LlmBotProperties::new(LlmBotPropertyValues {
        key_secret: Some("local-recovery-secret".into()),
        jev_url: Some(url.into()),
        jev_mode: Some("CARD".into()),
        jev_min_interval_ms: Some(0),
        timeout_ms: Some(10000),
        ..Default::default()
    });
    let cipher = LlmKeyCipher::new("local-recovery-secret");
    let repository = Arc::new(Keys(StoredKey {
        encrypted_key: cipher.encrypt("JEV", "local-recovery-fixture-key").unwrap(),
        unavailable: false,
        unavailable_reason: None,
    }));
    let recorder = Arc::new(LlmKeyUnavailabilityRecorder::new(
        repository.clone(),
        &properties,
    ));
    let provider = Arc::new(LlmApiKeyProvider::new(repository, cipher, recorder.clone()));
    let executor: Arc<dyn LlmExecutor> = LlmThreadPool::new(2).unwrap();
    Arc::new(BotDecisionSourceFactory::with_parts(
        properties,
        Some(provider),
        Some(recorder),
        Arc::new(
            ReqwestLlmHttpClient::new(Duration::from_secs(10), tokio::runtime::Handle::current())
                .unwrap(),
        ),
        Some(executor),
        system_clock(),
        entropy_random(),
    ))
}
fn model_request(sequence: i64, tick: u32) -> ModelRequest {
    let payload = ModelRequestPayload {
        policy: "cast".into(),
        criteria: vec![
            ModelOption {
                key: "p0".into(),
                text: "cast".into(),
            },
            ModelOption {
                key: "wait".into(),
                text: "wait".into(),
            },
        ],
        state: vec![ModelStateEntry {
            key: "mana".into(),
            json: "10".into(),
        }],
        aims: vec![],
    };
    ModelRequest {
        slot: 1,
        generation: 0,
        sequence,
        observation_tick: tick,
        digest: "a".repeat(64),
        payload_hash: payload_hash(&payload),
        payload,
    }
}
fn submit(app: &support::TestApp, tick: u32, request: Option<ModelRequest>) {
    let batch = match request {
        Some(request) => json!({"tick":tick,"commands":[],"modelRequests":[request]}),
        None => json!({"tick":tick,"commands":[]}),
    };
    app.state
        .lockstep
        .submit("model-crash", 11, &serde_json::to_vec(&batch).unwrap())
        .unwrap();
}
async fn frames(http: &reqwest::Client, app: &support::TestApp) -> Value {
    http.get(format!(
        "{}/api/lockstep/model-crash/frames?from=0",
        app.base_url()
    ))
    .bearer_auth(support::player_token(11))
    .send()
    .await
    .unwrap()
    .error_for_status()
    .unwrap()
    .json()
    .await
    .unwrap()
}
async fn wait(http: &reqwest::Client, app: &support::TestApp, count: u64) -> Value {
    for _ in 0..150 {
        let value = frames(http, app).await;
        if value["confirmedCount"] == count {
            return value;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("model recovery frame did not commit");
}
async fn checkpoint(http: &reqwest::Client, app: &support::TestApp, tick: u32) {
    http.post(format!(
        "{}/api/lockstep/model-crash/checkpoint",
        app.base_url()
    ))
    .bearer_auth(support::player_token(11))
    .json(&json!({"tick":tick,"hash":"a".repeat(64)}))
    .send()
    .await
    .unwrap()
    .error_for_status()
    .unwrap();
}
async fn recover(http: &reqwest::Client, app: &support::TestApp) -> Value {
    http.get(format!("{}/api/lockstep/model-crash", app.base_url()))
        .bearer_auth(support::player_token(11))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "Requires the disposable PostgreSQL on localhost:15441"]
async fn an_accepted_or_unpublished_model_request_is_not_recalled_after_a_process_crash() {
    let url = std::env::var("AC_LOCKSTEP_DURABILITY_DATABASE_URL").unwrap();
    assert!(url.contains(":15441/") && url.ends_with("/lockstep_snapshot_test"));
    let schema = format!(
        "model_crash_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let admin = ac_data::PgPool::connect(&url).await.unwrap();
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&admin)
        .await
        .unwrap();
    let search = format!("SET search_path TO {schema}");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .after_connect(move |connection, _| {
            let search = search.clone();
            Box::pin(async move {
                sqlx::query(&search).execute(connection).await?;
                Ok(())
            })
        })
        .connect(&url)
        .await
        .unwrap();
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
    for name in [
        "AC_LOCKSTEP_RESULT_MIGRATION",
        "AC_LOCKSTEP_DURABILITY_MIGRATION",
    ] {
        sqlx::raw_sql(&std::fs::read_to_string(std::env::var(name).unwrap()).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO bot_personas VALUES(-3,'Crash Fixture','ELITE',0,1,0,true,false,'STOIC','JEV',NULL)").execute(&pool).await.unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let handler_calls = calls.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let provider_url = format!("http://{}/model", listener.local_addr().unwrap());
    let router = axum::Router::new().route(
        "/model",
        axum::routing::post(move || {
            let calls = handler_calls.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_secs(8)).await;
                axum::Json(
                    json!({"answers":{"play":{"type":"choice","choice":"wait","confidence":1.0}}}),
                )
            }
        }),
    );
    let provider_task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let extra = [
        ("DOMAIN", "model-crash-fixture"),
        ("PROTOCOL", "http"),
        ("EXTERNAL_PORT", "6202"),
    ];
    let app =
        support::start_app_with_database(AppHooks::default(), &extra, Some(pool.clone())).await;
    app.state
        .lockstep
        .set_model_factory(factory(&provider_url))
        .unwrap();
    let http = reqwest::Client::new();
    let start:Value=http.post(format!("{}/api/server/lockstep-battles",app.base_url())).bearer_auth(support::server_token())
        .json(&json!({"attemptId":"model-crash","sessionId":"model-crash","participants":[11,-3],"simulationVersion":"lockstep-v2","sessionType":"Practice","rightDeck":vec![7;15]}))
        .send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    submit(&app, 0, None);
    wait(&http, &app, 1).await;
    checkpoint(&http, &app, 0).await;
    submit(&app, 1, Some(model_request(0, 1)));
    let accepted = wait(&http, &app, 2).await;
    assert_eq!(accepted["frames"][1]["modelEvents"][0]["kind"], "accepted");
    for _ in 0..100 {
        if calls.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    app.stop();
    tokio::time::sleep(Duration::from_millis(100)).await;
    sqlx::query(
        "UPDATE lockstep_server_leases SET lease_until=clock_timestamp()-interval '1 second'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let second =
        support::start_app_with_database(AppHooks::default(), &extra, Some(pool.clone())).await;
    second
        .state
        .lockstep
        .set_model_factory(factory(&provider_url))
        .unwrap();
    assert_eq!(recover(&http, &second).await, start);
    checkpoint(&http, &second, 1).await;
    submit(&second, 2, None);
    let failed = wait(&http, &second, 3).await;
    assert_eq!(failed["frames"][2]["modelEvents"][0]["kind"], "failed");
    assert_eq!(
        failed["frames"][2]["modelEvents"][0]["reason"],
        "serverRestart"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // 두 번째 crash: provider는 시작됐지만 accepted frame의 DB commit은 실패했다.
    checkpoint(&http, &second, 2).await;
    sqlx::raw_sql("CREATE FUNCTION reject_model_frame() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.tick=3 THEN RAISE EXCEPTION 'unpublished fixture frame'; END IF; RETURN NEW; END $$;
        CREATE TRIGGER reject_model_frame BEFORE INSERT ON lockstep_frames FOR EACH ROW EXECUTE FUNCTION reject_model_frame();").execute(&pool).await.unwrap();
    submit(&second, 3, Some(model_request(1, 3)));
    for _ in 0..100 {
        if calls.load(Ordering::SeqCst) == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(frames(&http, &second).await["confirmedCount"], 3);
    second.stop();
    tokio::time::sleep(Duration::from_millis(100)).await;
    sqlx::raw_sql("DROP TRIGGER reject_model_frame ON lockstep_frames;UPDATE lockstep_server_leases SET lease_until=clock_timestamp()-interval '1 second'").execute(&pool).await.unwrap();
    let third =
        support::start_app_with_database(AppHooks::default(), &extra, Some(pool.clone())).await;
    third
        .state
        .lockstep
        .set_model_factory(factory(&provider_url))
        .unwrap();
    assert_eq!(recover(&http, &third).await, start);
    let rejected = wait(&http, &third, 4).await;
    assert_eq!(rejected["frames"][3]["modelEvents"][0]["kind"], "rejected");
    assert_eq!(
        rejected["frames"][3]["modelEvents"][0]["reason"],
        "serverRestart"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    third.stop();
    tokio::time::sleep(Duration::from_millis(100)).await;
    provider_task.abort();
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
