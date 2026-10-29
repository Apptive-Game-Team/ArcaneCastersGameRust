//! 실제 PostgreSQL commit 이후의 frame 공개, 새 프로세스 복구와 종료 outbox 재시도를 확인한다.
#[path = "support/pg_commit_proxy.rs"]
mod pg_commit_proxy;
mod support;
use ac_game_server::app_state::AppHooks;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde_json::{Value, json};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

#[derive(Clone)]
struct Endings {
    calls: Arc<AtomicUsize>,
    generations: Arc<Mutex<Vec<String>>>,
    effects: Arc<Mutex<std::collections::BTreeSet<String>>>,
}
async fn ended(
    State(state): State<Endings>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> StatusCode {
    state
        .generations
        .lock()
        .unwrap()
        .push(body["instanceId"].as_str().unwrap().into());
    if state.calls.fetch_add(1, Ordering::SeqCst) == 0 {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        state.effects.lock().unwrap().insert(id);
        StatusCode::NO_CONTENT
    }
}
async fn history(http: &reqwest::Client, app: &support::TestApp) -> Value {
    http.get(format!(
        "{}/api/lockstep/recover-1/frames?from=0",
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
async fn wait_frames(http: &reqwest::Client, app: &support::TestApp, count: u64) -> Value {
    for _ in 0..100 {
        let value = history(http, app).await;
        if value["confirmedCount"] == count {
            return value;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("confirmed frame did not become durable");
}
async fn checkpoint(
    http: &reqwest::Client,
    app: &support::TestApp,
    uid: i64,
    tick: u32,
    hash: &str,
) -> StatusCode {
    http.post(format!(
        "{}/api/lockstep/recover-1/checkpoint",
        app.base_url()
    ))
    .bearer_auth(support::player_token(uid))
    .json(&json!({"tick":tick,"hash":hash}))
    .send()
    .await
    .unwrap()
    .status()
}
fn submit(app: &support::TestApp, tick: u32) {
    let batch = serde_json::to_vec(&json!({"tick":tick,"commands":[]})).unwrap();
    app.state.lockstep.submit("recover-1", 11, &batch).unwrap();
    app.state.lockstep.submit("recover-1", 22, &batch).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "Requires the disposable PostgreSQL on localhost:15441"]
async fn committed_frames_survive_process_replacement_and_desync_ends_once_with_retried_outbox() {
    let url = std::env::var("AC_LOCKSTEP_DURABILITY_DATABASE_URL").unwrap();
    assert!(url.contains(":15441/") && url.ends_with("/lockstep_snapshot_test"));
    let schema = format!(
        "recovery_{}",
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
    let proxy =
        pg_commit_proxy::CommitAckProxy::start("127.0.0.1:15441".parse().unwrap(), vec![b'a'; 64])
            .await;
    let proxied_url =
        url.replace(":15441/", &format!(":{}/", proxy.address.port())) + "?sslmode=disable";
    let search = format!("SET search_path TO {schema}");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .after_connect(move |connection, _| {
            let search = search.clone();
            Box::pin(async move {
                sqlx::query(&search).execute(connection).await?;
                Ok(())
            })
        })
        .connect(&proxied_url)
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
    for variable in [
        "AC_LOCKSTEP_RESULT_MIGRATION",
        "AC_LOCKSTEP_DURABILITY_MIGRATION",
    ] {
        sqlx::raw_sql(&std::fs::read_to_string(std::env::var(variable).unwrap()).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }
    let endings = Endings {
        calls: Arc::new(AtomicUsize::new(0)),
        generations: Arc::new(Mutex::new(Vec::new())),
        effects: Arc::new(Mutex::new(std::collections::BTreeSet::new())),
    };
    let router = axum::Router::new()
        .route(
            "/api/internal/game-sessions/{id}/ended",
            axum::routing::post(ended),
        )
        .with_state(endings.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lobby_url = format!("http://{}", listener.local_addr().unwrap());
    let lobby = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let extra = [
        ("DOMAIN", "recovery-fixture"),
        ("EXTERNAL_PORT", "6201"),
        ("PROTOCOL", "http"),
        ("LOBBY_BASE_URL", lobby_url.as_str()),
        ("LOCKSTEP_VERIFIER_DLL", "unused-while-checkpoint-pending"),
    ];
    let app =
        support::start_app_with_database(AppHooks::default(), &extra, Some(pool.clone())).await;
    let http = reqwest::Client::new();
    let request = json!({"attemptId":"recover-attempt","sessionId":"recover-1","participants":[11,22],"simulationVersion":"lockstep-v1","sessionType":"PVP",
        "leftDeck":vec![7;15],"rightDeck":vec![8;15]});
    let response = http
        .post(format!("{}/api/server/lockstep-battles", app.base_url()))
        .bearer_auth(support::server_token())
        .json(&request)
        .send()
        .await
        .unwrap();
    let status = response.status();
    let body = response.text().await.unwrap();
    assert!(status.is_success(), "creation status {status}: {body}");
    let start: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(start["stateHashVersion"], 1);
    let placement = app.state.instance_id_provider.get_instance_id().to_string();
    // 같은 생성 attempt의 readiness generation은 응답 유실·프로세스 교체 뒤에도 바뀌면 안 된다.
    let ready_before: Value = http
        .post(format!("{}/api/server/lockstep-matches", app.base_url()))
        .bearer_auth(support::server_token())
        .json(&request)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ready_before["instanceId"], placement);
    assert_eq!(ready_before["sessionId"], "recover-1");
    // 다음 frame INSERT를 실패시켜 메모리 history가 DB commit을 앞서지 않는지 검사한다.
    sqlx::raw_sql("CREATE FUNCTION reject_frame() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'fixture frame rejected'; END $$;
        CREATE TRIGGER reject_frame BEFORE INSERT ON lockstep_frames FOR EACH ROW EXECUTE FUNCTION reject_frame();")
        .execute(&pool).await.unwrap();
    submit(&app, 0);
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(history(&http, &app).await["confirmedCount"], 0);
    let pending:bool=sqlx::query_scalar("SELECT state_json->'pending'->0 IS NOT NULL FROM lockstep_sessions WHERE session_id='recover-1'")
        .fetch_one(&pool).await.unwrap();
    assert!(pending);
    sqlx::query("DROP TRIGGER reject_frame ON lockstep_frames")
        .execute(&pool)
        .await
        .unwrap();
    wait_frames(&http, &app, 1).await;
    let hash = "a".repeat(64);
    let revision_before_ack_loss: i64 =
        sqlx::query_scalar("SELECT revision FROM lockstep_sessions WHERE session_id='recover-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    proxy.drop_next_matching_commit();
    assert_eq!(checkpoint(&http, &app, 11, 0, &hash).await, 503);
    assert_eq!(proxy.dropped_commits(), 1);
    // commit 성공을 모르는 메모리 revision에 다음 tick 입력이 더해진 경우를 재현한다.
    let cast = serde_json::to_vec(
        &json!({"tick":1,"commands":[{"magicId":7,"xRaw":2_i64<<32,"zRaw":5_i64<<32}]}),
    )
    .unwrap();
    app.state.lockstep.submit("recover-1", 11, &cast).unwrap();
    app.state.lockstep.submit("recover-1", 11, &cast).unwrap();
    app.state
        .lockstep
        .submit(
            "recover-1",
            22,
            &serde_json::to_vec(&json!({"tick":1,"commands":[]})).unwrap(),
        )
        .unwrap();
    assert_eq!(checkpoint(&http, &app, 11, 0, &hash).await, 204);
    let durable_pending: Value =
        sqlx::query_scalar("SELECT state_json FROM lockstep_sessions WHERE session_id='recover-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(durable_pending["pending"][0]["tick"], 1);
    assert_eq!(durable_pending["pending"][1]["tick"], 1);
    assert_eq!(
        durable_pending["pending"][0]["commands"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let revision_after_ack_retry: i64 =
        sqlx::query_scalar("SELECT revision FROM lockstep_sessions WHERE session_id='recover-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(revision_after_ack_retry > revision_before_ack_loss);
    assert_eq!(history(&http, &app).await["confirmedCount"], 1);
    let before_pending_complete: Vec<(i64, i16, i32, String)> =
        sqlx::query_as("SELECT id,mmr,total_wins,status FROM users WHERE id IN(11,22) ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    let before_pending_counts: (i64,i64,i64) = sqlx::query_as("SELECT (SELECT count(*) FROM lockstep_completed_results),(SELECT count(*) FROM statistic_games),(SELECT count(*) FROM lockstep_end_outbox)")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(before_pending_counts, (0, 0, 0));
    // 한쪽은 이미 끝을 보았어도 상대 checkpoint가 도착하기 전에는 verifier/저장 없이 재시도한다.
    // verifier 경로가 없으므로 실수로 spawn하면 202 대신 503으로 실패한다.
    for uid in [11, 22, 11] {
        let pending_complete = http
            .post(format!(
                "{}/api/lockstep/recover-1/complete",
                app.base_url()
            ))
            .bearer_auth(support::player_token(uid))
            .send()
            .await
            .unwrap();
        assert_eq!(pending_complete.status(), StatusCode::ACCEPTED);
    }
    let after_pending_complete: Vec<(i64, i16, i32, String)> =
        sqlx::query_as("SELECT id,mmr,total_wins,status FROM users WHERE id IN(11,22) ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    let after_pending_counts: (i64,i64,i64) = sqlx::query_as("SELECT (SELECT count(*) FROM lockstep_completed_results),(SELECT count(*) FROM statistic_games),(SELECT count(*) FROM lockstep_end_outbox)")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(after_pending_complete, before_pending_complete);
    assert_eq!(after_pending_counts, before_pending_counts);
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(history(&http, &app).await["confirmedCount"], 1);
    assert_eq!(checkpoint(&http, &app, 22, 0, &hash).await, 204);
    let before = wait_frames(&http, &app, 2).await;
    assert_eq!(
        before["frames"][1]["inputs"][0].as_array().unwrap().len(),
        1
    );
    let persisted_casts: i64 = sqlx::query_scalar("SELECT COALESCE(sum(jsonb_array_length(frame_json->'inputs'->0)),0)::bigint FROM lockstep_frames WHERE session_id='recover-1'")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(persisted_casts, 1);
    app.stop();
    tokio::time::sleep(Duration::from_millis(100)).await;
    // crash를 모사한다. 새 프로세스는 만료된 lease만 인수할 수 있다.
    sqlx::query(
        "UPDATE lockstep_server_leases SET lease_until=clock_timestamp()-interval '1 second'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let replacement =
        support::start_app_with_database(AppHooks::default(), &extra, Some(pool.clone())).await;
    let recovered: Value = http
        .get(format!("{}/api/lockstep/recover-1", replacement.base_url()))
        .bearer_auth(support::player_token(11))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(recovered, start);
    assert_eq!(
        history(&http, &replacement).await["frames"],
        before["frames"]
    );
    let retry: Value = http
        .post(format!(
            "{}/api/server/lockstep-battles",
            replacement.base_url()
        ))
        .bearer_auth(support::server_token())
        .json(&request)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(retry, start);
    assert_ne!(
        replacement.state.instance_id_provider.get_instance_id(),
        placement
    );
    let ready_after: Value = http
        .post(format!(
            "{}/api/server/lockstep-matches",
            replacement.base_url()
        ))
        .bearer_auth(support::server_token())
        .json(&request)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ready_after["instanceId"], ready_before["instanceId"]);
    assert_eq!(ready_after["attemptId"], ready_before["attemptId"]);
    assert_eq!(ready_after["sessionId"], ready_before["sessionId"]);
    assert_eq!(checkpoint(&http, &replacement, 11, 1, &hash).await, 204);
    assert_eq!(checkpoint(&http, &replacement, 22, 1, &hash).await, 204);
    submit(&replacement, 2);
    wait_frames(&http, &replacement, 3).await;
    assert_eq!(checkpoint(&http, &replacement, 11, 2, &hash).await, 204);
    sqlx::raw_sql("CREATE FUNCTION reject_outbox_ack() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.delivered_at IS NOT NULL THEN RAISE EXCEPTION 'fixture ack lost'; END IF; RETURN NEW; END $$;
        CREATE TRIGGER reject_outbox_ack BEFORE UPDATE ON lockstep_end_outbox FOR EACH ROW EXECUTE FUNCTION reject_outbox_ack();").execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION reject_terminal_state() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.state_json->>'ended'='desync' THEN RAISE EXCEPTION 'fixture terminal write rejected'; END IF; RETURN NEW; END $$;
        CREATE TRIGGER reject_terminal_state BEFORE UPDATE ON lockstep_sessions FOR EACH ROW EXECUTE FUNCTION reject_terminal_state();")
        .execute(&pool).await.unwrap();
    assert_eq!(
        checkpoint(&http, &replacement, 22, 2, &"b".repeat(64)).await,
        503
    );
    // 메모리의 중단 후보는 계산/저장을 막지만 durable commit 전에는 ended로 공개하지 않는다.
    assert!(history(&http, &replacement).await["ended"].is_null());
    let stored_end: Option<String> = sqlx::query_scalar(
        "SELECT state_json->>'ended' FROM lockstep_sessions WHERE session_id='recover-1'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(stored_end.is_none());
    sqlx::query("DROP TRIGGER reject_terminal_state ON lockstep_sessions")
        .execute(&pool)
        .await
        .unwrap();
    let mut ended_is_public = false;
    for _ in 0..100 {
        if history(&http, &replacement).await["ended"] == "desync" {
            ended_is_public = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert!(ended_is_public);
    let stored_end: Option<String> = sqlx::query_scalar(
        "SELECT state_json->>'ended' FROM lockstep_sessions WHERE session_id='recover-1'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored_end.as_deref(), Some("desync"));
    assert_eq!(
        checkpoint(&http, &replacement, 22, 2, &"b".repeat(64)).await,
        409
    );
    assert_eq!(history(&http, &replacement).await["ended"], "desync");
    let complete = http
        .post(format!(
            "{}/api/lockstep/recover-1/complete",
            replacement.base_url()
        ))
        .bearer_auth(support::player_token(11))
        .send()
        .await
        .unwrap();
    assert_eq!(complete.status(), 409);
    for _ in 0..150 {
        if endings.calls.load(Ordering::SeqCst) >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(endings.calls.load(Ordering::SeqCst), 2);
    let acknowledged: bool = sqlx::query_scalar(
        "SELECT delivered_at IS NOT NULL FROM lockstep_end_outbox WHERE session_id='recover-1'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!acknowledged);
    // 실제 HTTP 성공 뒤 DB ack 실패를 복구하면 같은 callback이 다시 와도 수신 효과는 한 번이다.
    sqlx::raw_sql("DROP TRIGGER reject_outbox_ack ON lockstep_end_outbox;UPDATE lockstep_end_outbox SET lease_until=clock_timestamp()-interval '1 second'").execute(&pool).await.unwrap();
    for _ in 0..100 {
        let sent: bool = sqlx::query_scalar(
            "SELECT delivered_at IS NOT NULL FROM lockstep_end_outbox WHERE session_id='recover-1'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if sent {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(endings.calls.load(Ordering::SeqCst), 3);
    assert_eq!(endings.effects.lock().unwrap().len(), 1);
    assert!(
        endings
            .generations
            .lock()
            .unwrap()
            .iter()
            .all(|generation| generation == &placement)
    );
    assert!(
        endings
            .generations
            .lock()
            .unwrap()
            .iter()
            .all(|generation| Some(generation.as_str()) == ready_after["instanceId"].as_str())
    );
    let counts:(i64,i64,i64)=sqlx::query_as("SELECT (SELECT count(*) FROM lockstep_frames),(SELECT count(*) FROM lockstep_completed_results),(SELECT count(*) FROM lockstep_end_outbox)")
        .fetch_one(&pool).await.unwrap();
    assert_eq!(counts, (3, 0, 1));
    let statuses: Vec<String> =
        sqlx::query_scalar("SELECT status FROM users WHERE id IN(11,22) ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(statuses, ["Online", "Online"]);
    // 실제 시뮬레이션 예외 보고는 승패를 저장하지 않고 참가자를 온라인으로 복귀시킨다.
    let mut runtime_request = request.clone();
    runtime_request["sessionId"] = json!("runtime-failure");
    runtime_request["attemptId"] = json!("runtime-failure");
    http.post(format!(
        "{}/api/server/lockstep-battles",
        replacement.base_url()
    ))
    .bearer_auth(support::server_token())
    .json(&runtime_request)
    .send()
    .await
    .unwrap()
    .error_for_status()
    .unwrap();
    let batch = serde_json::to_vec(&json!({"tick":0,"commands":[]})).unwrap();
    for user in [11, 22] {
        replacement
            .state
            .lockstep
            .submit("runtime-failure", user, &batch)
            .unwrap();
    }
    for _ in 0..100 {
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM lockstep_frames WHERE session_id='runtime-failure'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if n == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let abort_url = format!(
        "{}/api/lockstep/runtime-failure/abort",
        replacement.base_url()
    );
    for token in [
        support::player_token(33),
        support::admin_token(33),
        support::server_token(),
    ] {
        assert_eq!(
            http.post(&abort_url)
                .bearer_auth(token)
                .json(&json!({"reason":"simulationFailure"}))
                .send()
                .await
                .unwrap()
                .status(),
            403
        );
    }
    assert!(
        http.post(&abort_url)
            .bearer_auth(support::player_token(11))
            .json(&json!({"reason":"unknown"}))
            .send()
            .await
            .unwrap()
            .status()
            .is_client_error()
    );
    for _ in 0..3 {
        assert_eq!(
            http.post(&abort_url)
                .bearer_auth(support::player_token(11))
                .json(&json!({"reason":"simulationFailure"}))
                .send()
                .await
                .unwrap()
                .status(),
            204
        );
    }
    assert!(
        replacement
            .state
            .lockstep
            .submit(
                "runtime-failure",
                11,
                &serde_json::to_vec(&json!({"tick":1,"commands":[]})).unwrap()
            )
            .is_err()
    );
    let terminal: Value = http
        .get(format!(
            "{}/api/lockstep/runtime-failure/frames?from=0",
            replacement.base_url()
        ))
        .bearer_auth(support::player_token(11))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(terminal["ended"], "runtimeFailure");
    assert_eq!(terminal["confirmedCount"], 1);
    let result_count: i64 = sqlx::query_scalar("SELECT count(*) FROM lockstep_completed_results")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(result_count, 0);
    for _ in 0..100 {
        let n:i64=sqlx::query_scalar("SELECT count(*) FROM lockstep_end_outbox WHERE session_id='runtime-failure' AND delivered_at IS NOT NULL").fetch_one(&pool).await.unwrap();
        if n == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(endings.calls.load(Ordering::SeqCst), 4);
    assert_eq!(endings.effects.lock().unwrap().len(), 2);
    let abort_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM lockstep_end_outbox WHERE session_id='runtime-failure'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(abort_rows, 1);
    replacement.stop();
    tokio::time::sleep(Duration::from_millis(150)).await;
    lobby.abort();
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
