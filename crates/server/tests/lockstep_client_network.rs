mod support;

use ac_game_server::app_state::AppHooks;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

async fn verify_replay(verifier: &str, request: &Value, succeeds: bool) -> Option<Value> {
    let mut child = tokio::process::Command::new("dotnet")
        .arg(verifier)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin
        .write_all(&serde_json::to_vec(request).unwrap())
        .await
        .unwrap();
    drop(stdin);
    let output = tokio::time::timeout(Duration::from_secs(30), child.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        output.status.success(),
        succeeds,
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    if succeeds {
        Some(serde_json::from_slice(&output.stdout).unwrap())
    } else {
        assert!(output.stdout.is_empty());
        None
    }
}

#[tokio::test]
#[ignore = "Requires an empty disposable database and a built AC_LOCKSTEP_PROBE_DLL"]
async fn two_client_processes_finish_a_database_created_network_battle() {
    let url = std::env::var("AC_LOCKSTEP_TEST_DATABASE_URL").unwrap();
    assert!(url.ends_with("/lockstep_snapshot_test"));
    let probe = std::env::var("AC_LOCKSTEP_PROBE_DLL").unwrap();
    let verifier = std::env::var("AC_LOCKSTEP_VERIFIER_DLL").unwrap();
    assert!(std::path::Path::new(&probe).is_file());
    let pool = ac_data::PgPool::connect(&url).await.unwrap();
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
        "INSERT INTO game_objects VALUES(2,'game');
        INSERT INTO parameters VALUES(4,'max_mana'),(5,'duration'),(6,'fever_duration');
        INSERT INTO parameter_values VALUES(1,4,10),(2,5,1000),(2,6,0);
        DELETE FROM deck_cards;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let notifications = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
    let received = notifications.clone();
    let lobby_router = axum::Router::new().route(
        "/api/internal/game-sessions/{sessionId}/ended",
        axum::routing::post(
            move |axum::extract::Path(id): axum::extract::Path<String>,
                  axum::Json(body): axum::Json<Value>| {
                let received = received.clone();
                async move {
                    received.lock().unwrap().push((id, body));
                    axum::http::StatusCode::OK
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let lobby_url = format!("http://{}", listener.local_addr().unwrap());
    let lobby_task = tokio::spawn(async move {
        axum::serve(listener, lobby_router).await.unwrap();
    });
    let map = std::env::var("AC_LOCKSTEP_UNITY_MAP").unwrap_or_else(|_| "GRASSLAND".into());
    let app = support::start_app_with_database(
        AppHooks::default(),
        &[
            ("GAME_MAP_SELECTION", &map),
            ("LOCKSTEP_VERIFIER_DLL", &verifier),
            ("LOBBY_BASE_URL", &lobby_url),
        ],
        Some(pool.clone()),
    )
    .await;
    if let Ok(config_path) = std::env::var("AC_LOCKSTEP_UNITY_CONFIG") {
        let mode = std::env::var("AC_LOCKSTEP_UNITY_MODE").unwrap_or_else(|_| "pve".into());
        assert!(matches!(mode.as_str(), "pve" | "bot" | "cast"));
        let bot = mode == "bot";
        let cast = mode == "cast";
        let session_id = if cast {
            "unity-cast"
        } else if bot {
            "unity-bot"
        } else {
            "unity-pve"
        };
        let expected = if bot { "Lose" } else { "Win" };
        if bot || cast {
            sqlx::raw_sql(
                "UPDATE parameter_values SET value=10000 WHERE game_object_id=2 AND parameter_id=5;
                UPDATE magics SET name='lightning_explosion',element='LIGHTNING' WHERE id=7;
                INSERT INTO game_objects VALUES(3,'lightning_explosion'),(4,'electric_explode');
                INSERT INTO parameters VALUES(7,'range'),(8,'mana_cost'),(9,'radius'),(10,'damage'),(11,'shock_stun_duration'),(12,'shock_refresh_duration');
                INSERT INTO parameter_values VALUES(3,7,20),(3,8,0),(4,9,2),(4,10,100),(2,11,1),(2,12,2),(3,9,2),(3,10,100);
                INSERT INTO bot_personas VALUES(-3,'Network Bot','ELITE',0,1,0,true,false,'STOIC','RULE',NULL);",
            ).execute(&pool).await.unwrap();
        }
        if cast {
            sqlx::query("INSERT INTO deck_cards VALUES(1,7,15)")
                .execute(&pool)
                .await
                .unwrap();
        }
        // Unity가 PlayMode에 들어간 뒤 경기를 생성해야 입력 대기 시간이 로딩에 소모되지 않는다.
        sqlx::query("UPDATE pve_scenario_rules SET survive_seconds=8 WHERE scenario_id=2")
            .execute(&pool)
            .await
            .unwrap();
        let report_path = format!("{config_path}.result.json");
        assert!(
            !std::path::Path::new(&report_path).exists(),
            "Use a fresh report path"
        );
        let config = json!({
            "jwks": include_str!("fixtures/jwks.json"),
            "baseUrl": app.base_url(), "playerToken": support::player_token(11),
            "serverToken": support::server_token(), "reportPath": report_path,
            "screenshotPath": format!("{config_path}.png"),
            "expectedResult": expected,
            "cast": cast, "readyPath": format!("{config_path}.ready"),
            "magics": {"magics":[{"id":7,"name":"lightning_explosion","element":"Lightning","manaCost":0,"castKind":"Explosion"}]},
            "request": {"attemptId":session_id,"sessionId":session_id,
                "participants":[11,if cast { 22 } else if bot { -3 } else { -1 }],"simulationVersion":"lockstep-v1",
                "sessionType":if cast { "PVP" } else if bot { "Practice" } else { "PVE" },
                "scenarioId":if bot || cast { None } else { Some(2) },
                "rightDeck":if bot { Some(vec![7; 15]) } else { None }}
        });
        std::fs::write(&config_path, serde_json::to_vec(&config).unwrap()).unwrap();
        println!("UNITY SCENE SERVER READY");
        let mut peer = None;
        tokio::time::timeout(Duration::from_secs(600), async {
            while !std::path::Path::new(&report_path).exists() {
                if cast
                    && peer.is_none()
                    && std::path::Path::new(&format!("{config_path}.ready")).exists()
                {
                    peer = Some(
                        tokio::process::Command::new("dotnet")
                            .arg(&probe)
                            .arg("--network-battle")
                            .env("AC_LOCKSTEP_URL", app.base_url())
                            .env("AC_LOCKSTEP_SESSION", session_id)
                            .env("AC_LOCKSTEP_CAST", "0")
                            .env("AC_LOCKSTEP_RECONNECT", "0")
                            .env("AC_LOCKSTEP_USER", "22")
                            .env("AC_LOCKSTEP_TOKEN", support::player_token(22))
                            .stdout(Stdio::piped())
                            .stderr(Stdio::piped())
                            .kill_on_drop(true)
                            .spawn()
                            .unwrap(),
                    );
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        })
        .await
        .expect("Unity did not finish the scene test");
        let report: Value = serde_json::from_slice(&std::fs::read(&report_path).unwrap()).unwrap();
        assert_eq!(report["success"], true, "{report}");
        if cast {
            let output = tokio::time::timeout(
                Duration::from_secs(30),
                peer.expect("Missing peer").wait_with_output(),
            )
            .await
            .unwrap()
            .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let peer_report: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(peer_report["completed"], true);
            assert_eq!(peer_report["loser"], "RightPlayer");
            assert_eq!(peer_report["acceptedCasts"], 1);
            assert_eq!(report["acceptedCasts"], 1);
        }
        let saved =
            ac_data::game::lockstep_result_repository::find_result_for_spectator(&pool, session_id)
                .await
                .unwrap()
                .expect("Unity must persist the result");
        let saved: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(saved["leftPlayer"], expected);
        if !bot && !cast {
            let state: String = sqlx::query_scalar(
                "SELECT state FROM user_scenarios WHERE user_id=11 AND scenario_id=2",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(state, "FINISHED");
        }
        assert_eq!(
            notifications
                .lock()
                .unwrap()
                .iter()
                .filter(|(id, _)| id == session_id)
                .count(),
            1
        );
        println!("UNITY SCENE RESULT PERSISTED");
        lobby_task.abort();
        return;
    }
    // 같은 DB를 사용하되 세션과 verifier 설정이 없는 재시작 인스턴스다.
    let restarted = support::start_app_with_database(
        AppHooks::default(),
        &[("LOBBY_BASE_URL", &lobby_url)],
        Some(pool.clone()),
    )
    .await;
    for mode in ["draw", "cast", "pve", "bot"] {
        let before_mmr: i16 = sqlx::query_scalar("SELECT mmr FROM users WHERE id=11")
            .fetch_one(&pool)
            .await
            .unwrap();
        let attack = mode == "cast";
        let pve = mode == "pve";
        let bot = mode == "bot";
        if bot {
            sqlx::raw_sql(
                "INSERT INTO bot_personas VALUES(-3,'Network Bot','ELITE',0,1,0,true,false,'STOIC','RULE',NULL);
                INSERT INTO parameter_values VALUES(3,9,2),(3,10,100);",
            )
            .execute(&pool).await.unwrap();
        }
        if pve {
            sqlx::query("UPDATE pve_scenario_rules SET survive_seconds=1 WHERE scenario_id=2")
                .execute(&pool)
                .await
                .unwrap();
        }
        if attack {
            sqlx::raw_sql(
                "UPDATE parameter_values SET value=10000 WHERE game_object_id=2 AND parameter_id=5;
            UPDATE magics SET name='lightning_explosion',element='LIGHTNING' WHERE id=7;
            INSERT INTO game_objects VALUES(3,'lightning_explosion'),(4,'electric_explode');
            INSERT INTO parameters VALUES(7,'range'),(8,'mana_cost'),(9,'radius'),(10,'damage'),(11,'shock_stun_duration'),(12,'shock_refresh_duration');
            INSERT INTO parameter_values VALUES(3,7,20),(3,8,0),(4,9,2),(4,10,100),(2,11,1),(2,12,2);
            INSERT INTO deck_cards VALUES(1,7,15),(2,8,15);",
            )
            .execute(&pool)
            .await
            .unwrap();
        }
        let session_id = if bot {
            "network-bot"
        } else if pve {
            "network-pve"
        } else if attack {
            "network-cast"
        } else {
            "network-session"
        };
        let start: Value = reqwest::Client::new()
            .post(format!("{}/api/server/lockstep-battles", app.base_url()))
            .bearer_auth(support::server_token())
            .json(&json!({
                "attemptId":session_id,"sessionId":session_id,"participants":[11,if pve { -1 } else if bot { -3 } else { 22 }],
                "simulationVersion":"lockstep-v1","sessionType":if pve { "PVE" } else if bot { "Practice" } else { "PVP" },
                "scenarioId":if pve { Some(2) } else { None },
                "rightDeck":if bot { Some(vec![7; 15]) } else { None }
            }))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let complete_url = format!("{}/api/lockstep/{session_id}/complete", app.base_url());
        let http = reqwest::Client::new();
        let spectator_url = format!("{}/api/lockstep/{session_id}/result", app.base_url());
        assert_eq!(
            http.get(&spectator_url)
                .bearer_auth(support::admin_token(99))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::ACCEPTED
        );
        for token in [
            support::player_token(11),
            support::player_token(33),
            support::admin_token(0),
            support::server_token(),
        ] {
            assert_eq!(
                http.get(&spectator_url)
                    .bearer_auth(token)
                    .send()
                    .await
                    .unwrap()
                    .status(),
                reqwest::StatusCode::FORBIDDEN
            );
        }
        assert_eq!(
            http.post(&complete_url)
                .bearer_auth(support::player_token(33))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::FORBIDDEN
        );
        assert_eq!(
            http.post(&complete_url)
                .bearer_auth(support::player_token(11))
                .json(&json!({"winner":11}))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::CONFLICT
        );
        let spawn = |id: i64| {
            tokio::process::Command::new("dotnet")
                .arg(&probe)
                .arg("--network-battle")
                .env("AC_LOCKSTEP_URL", app.base_url())
                .env("AC_LOCKSTEP_SESSION", session_id)
                .env("AC_LOCKSTEP_CAST", if attack { "1" } else { "0" })
                .env(
                    "AC_LOCKSTEP_RECONNECT",
                    if id == 22 || pve || bot { "1" } else { "0" },
                )
                .env("AC_LOCKSTEP_USER", id.to_string())
                .env("AC_LOCKSTEP_TOKEN", support::player_token(id))
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
                .unwrap()
        };
        let left = spawn(11);
        let right = if pve || bot { None } else { Some(spawn(22)) };
        let results = tokio::time::timeout(Duration::from_secs(75), async {
            tokio::join!(left.wait_with_output(), async {
                match right {
                    Some(right) => Some(right.wait_with_output().await),
                    None => None,
                }
            })
        })
        .await
        .expect("network clients did not finish");
        let mut reports = Vec::new();
        for (index, result) in std::iter::once(results.0).chain(results.1).enumerate() {
            let output = result.unwrap();
            assert!(
                output.status.success(),
                "client failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let mut report: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(
                report["reconnects"],
                if index == 1 || pve || bot { 1 } else { 0 }
            );
            assert_eq!(report["completed"], true);
            assert_eq!(report["initialHash"], start["initialHash"]);
            assert_eq!(report["leftHp"], if bot { 0 } else { 100 });
            if !pve {
                assert_eq!(report["rightHp"], if attack { 0 } else { 100 });
            }
            assert_eq!(report["acceptedCasts"], if attack { 1 } else { 0 });
            assert_eq!(report["humanEmotes"], 1);
            if bot {
                assert_eq!(report["loser"], "LeftPlayer");
                assert!(report["frames"].as_u64().unwrap() < 200);
            } else if pve {
                assert_eq!(report["loser"], "RightPlayer");
                assert_eq!(report["frames"], 40);
                assert!(report["pveObjectives"].as_u64().unwrap() > 0);
            } else if attack {
                assert_eq!(report["loser"], "RightPlayer");
                assert!(report["frames"].as_u64().unwrap() < 200);
            } else {
                assert!(report["loser"].is_null());
                assert!(report["frames"].as_u64().unwrap() >= 40);
            }
            println!("NETWORK CLIENT {report}");
            report.as_object_mut().unwrap().remove("reconnects");
            reports.push(report);
        }
        if !pve && !bot {
            assert_eq!(reports[0], reports[1]);
        }
        println!("NETWORK BATTLE {}", reports[0]);
        let history: Value = reqwest::Client::new()
            .get(format!(
                "{}/api/lockstep/{session_id}/frames?from=0",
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
            .unwrap();
        assert_eq!(
            history["frames"].as_array().unwrap().len() as u64,
            reports[0]["frames"].as_u64().unwrap()
        );
        let ledger_json: Value = sqlx::query_scalar(
            "SELECT state_json->'checkpoints' FROM lockstep_sessions WHERE session_id=$1",
        )
        .bind(session_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        let ledger: ac_game_server::lockstep_checkpoint::CheckpointLedger =
            serde_json::from_value(ledger_json).unwrap();
        ledger
            .require_complete(history["frames"].as_array().unwrap().len())
            .unwrap();
        let checkpoints = ledger.agreed();
        let request = json!({"start":start,"frames":history["frames"],"checkpoints":checkpoints});
        let verified = verify_replay(&verifier, &request, true).await.unwrap();
        for key in ["frames", "loser", "leftHp", "rightHp", "initialHash"] {
            assert_eq!(verified[key], reports[0][key], "verified {key}");
        }
        println!("VERIFIED BATTLE {verified}");
        let magics = verified["magics"].as_array().unwrap();
        let human_casts: u64 = magics
            .iter()
            .filter(|row| row["userId"].as_i64().unwrap() > 0)
            .map(|row| row["count"].as_u64().unwrap())
            .sum();
        assert_eq!(human_casts, if attack { 1 } else { 0 });
        if bot {
            assert!(
                magics
                    .iter()
                    .any(|row| row["userId"] == -3 && row["count"].as_u64().unwrap() > 0)
            );
        }
        let server_start = serde_json::from_value(request["start"].clone()).unwrap();
        let server_frames: Vec<_> = serde_json::from_value(request["frames"].clone()).unwrap();
        let mut server_verified = ac_game_server::lockstep_verifier::verify_with_checkpoints(
            std::path::Path::new(&verifier),
            &server_start,
            &server_frames,
            &checkpoints,
        )
        .await
        .unwrap();
        let statistics = server_verified
            .statistics(&server_start, Duration::from_secs(123))
            .unwrap();
        assert_eq!(statistics.duration_seconds, 123);
        assert_eq!(
            statistics
                .magics
                .iter()
                .filter(|row| row.user_id > 0)
                .map(|row| row.count)
                .sum::<i32>(),
            if attack { 1 } else { 0 }
        );
        assert_eq!(
            statistics.win_user_id,
            if bot {
                Some(-3)
            } else if attack || pve {
                Some(11)
            } else {
                None
            }
        );
        assert!(statistics.update_times.is_empty());
        if attack || pve || bot {
            assert!(
                statistics
                    .decks
                    .iter()
                    .any(|row| row.user_id == 11 && row.magic_id == 7 && row.count == 15)
            );
        }
        assert_eq!(serde_json::to_value(&server_verified).unwrap(), verified);
        let before: (i16, i32) = sqlx::query_as("SELECT mmr,total_wins FROM users WHERE id=11")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(
            ac_game_server::lockstep_result::persist(
                &pool,
                &server_start,
                &server_verified,
                Duration::from_secs(123),
                "reject"
            )
            .await
            .is_err()
        );
        let after: (i16, i32) = sqlx::query_as("SELECT mmr,total_wins FROM users WHERE id=11")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(before, after);
        let complete_request = |uid| {
            http.post(&complete_url)
                .bearer_auth(support::player_token(uid))
                .send()
        };
        let (saved, retry) = tokio::join!(
            complete_request(11),
            complete_request(if pve || bot { 11 } else { 22 })
        );
        let saved: Value = saved
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let retry: Value = retry
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let _: ac_sim::game::dto::result::result_dto::ResultDto =
            serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(saved, retry);
        let durable_url = format!(
            "{}/api/lockstep/{session_id}/complete",
            restarted.base_url()
        );
        let rewards_before: Vec<(i64, i16, i32)> =
            sqlx::query_as("SELECT id,mmr,total_wins FROM users ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        for uid in [11, if pve || bot { 11 } else { 22 }] {
            let recovered: Value = http
                .post(&durable_url)
                .bearer_auth(support::player_token(uid))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(recovered, saved);
        }
        for base in [app.base_url(), restarted.base_url()] {
            let observed: Value = http
                .get(format!("{base}/api/lockstep/{session_id}/result"))
                .bearer_auth(support::admin_token(99))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(observed, saved);
        }
        assert_eq!(
            http.post(&durable_url)
                .bearer_auth(support::player_token(33))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::NOT_FOUND
        );
        assert_eq!(
            http.post(format!(
                "{}/api/lockstep/missing-result/complete",
                restarted.base_url()
            ))
            .bearer_auth(support::player_token(11))
            .send()
            .await
            .unwrap()
            .status(),
            reqwest::StatusCode::NOT_FOUND
        );
        assert!(
            !http
                .post(&durable_url)
                .send()
                .await
                .unwrap()
                .status()
                .is_success()
        );
        let rewards_after: Vec<(i64, i16, i32)> =
            sqlx::query_as("SELECT id,mmr,total_wins FROM users ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(rewards_before, rewards_after);
        assert_eq!(
            saved,
            ac_game_server::lockstep_result::persist(
                &pool,
                &server_start,
                &server_verified,
                Duration::from_secs(999),
                "test"
            )
            .await
            .unwrap()
        );
        let active: Value = http
            .get(format!(
                "{}/api/server/lockstep-battles/{session_id}/active",
                app.base_url()
            ))
            .bearer_auth(support::server_token())
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(active["value"], false);
        let completed_history: Value = http
            .get(format!(
                "{}/api/lockstep/{session_id}/frames?from=0",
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
            .unwrap();
        assert_eq!(completed_history["ended"], "completed");
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if notifications
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|(id, _)| id == session_id)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("durable result outbox was not delivered");
        {
            let notifications = notifications.lock().unwrap();
            let notices: Vec<_> = notifications
                .iter()
                .filter(|(id, _)| id == session_id)
                .collect();
            assert_eq!(notices.len(), 1);
            assert_eq!(
                notices[0].1["instanceId"],
                app.state.instance_id_provider.get_instance_id()
            );
        }
        assert_eq!(
            saved["leftPlayer"],
            if bot {
                "Lose"
            } else if attack || pve {
                "Win"
            } else {
                "Draw"
            }
        );
        let completed_count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM lockstep_completed_results WHERE session_id=$1",
        )
        .bind(session_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(completed_count, 1);
        let wins: i32 = sqlx::query_scalar("SELECT total_wins FROM users WHERE id=11")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            wins,
            if mode == "draw" {
                0
            } else if attack {
                1
            } else {
                2
            }
        );
        let status: String = sqlx::query_scalar("SELECT status FROM users WHERE id=11")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(status, "Online");
        if pve {
            let state: String = sqlx::query_scalar(
                "SELECT state FROM user_scenarios WHERE user_id=11 AND scenario_id=2",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(state, "FINISHED");
            for key in [
                "lastLeftPlayerMmr",
                "lastRightPlayerMmr",
                "newLeftPlayerMmr",
                "newRightPlayerMmr",
            ] {
                assert_eq!(saved[key], 0);
            }
            let after_mmr: i16 = sqlx::query_scalar("SELECT mmr FROM users WHERE id=11")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(
                before_mmr, after_mmr,
                "PVE must not change the stored rating"
            );
        }
        println!("PERSISTED BATTLE {saved}");
        let original_hash =
            std::mem::replace(&mut server_verified.confirmed_input_hash, "0".repeat(64));
        assert!(
            ac_game_server::lockstep_result::persist(
                &pool,
                &server_start,
                &server_verified,
                Duration::from_secs(123),
                "test"
            )
            .await
            .is_err()
        );
        server_verified.confirmed_input_hash = original_hash;
        let mut truncated = request.clone();
        truncated["frames"].as_array_mut().unwrap().pop();
        verify_replay(&verifier, &truncated, false).await;
        let mut extra = request.clone();
        let mut last = extra["frames"].as_array().unwrap().last().unwrap().clone();
        last["tick"] = json!(extra["frames"].as_array().unwrap().len());
        extra["frames"].as_array_mut().unwrap().push(last);
        verify_replay(&verifier, &extra, false).await;
        let mut gap = request.clone();
        gap["frames"][1]["tick"] = json!(2);
        verify_replay(&verifier, &gap, false).await;
        let mut version = request.clone();
        version["start"]["simulationVersion"] = json!("unknown");
        verify_replay(&verifier, &version, false).await;
        let mut hash = request.clone();
        hash["start"]["initialHash"] = json!("invalid");
        verify_replay(&verifier, &hash, false).await;
        if attack {
            // 해시가 맞더라도 전투 도중 필요한 콘텐츠가 빠져 예외가 발생하면 승인하지 않는다.
            let mut missing = request.clone();
            let mut content: Value =
                serde_json::from_str(missing["start"]["initialStateJson"].as_str().unwrap())
                    .unwrap();
            content["content"]["parameters"]
                .as_array_mut()
                .unwrap()
                .retain(|row| row["key"] != "game.shock_stun_duration");
            let initial_json = serde_json::to_string(&content).unwrap();
            missing["start"]["initialHash"] =
                json!(format!("{:x}", Sha256::digest(initial_json.as_bytes())));
            missing["start"]["initialStateJson"] = json!(initial_json);
            verify_replay(&verifier, &missing, false).await;
        }
    }
    restarted.stop();
    app.stop();
    lobby_task.abort();
    pool.close().await;
}
