mod support;

use ac_game_server::app_state::AppHooks;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[tokio::test]
#[ignore = "Requires an empty disposable lockstep_snapshot_test database"]
async fn lockstep_database_creation_freezes_content_and_authorizes_recovery() {
    let url = std::env::var("AC_LOCKSTEP_TEST_DATABASE_URL").unwrap();
    assert!(url.ends_with("/lockstep_snapshot_test"));
    let pool = ac_data::PgPool::connect(&url).await.unwrap();
    sqlx::raw_sql(include_str!(
        "../../data/tests/fixtures/lockstep_snapshot.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let app = support::start_app_with_database(
        AppHooks::default(),
        &[("GAME_MAP_SELECTION", "RIVER")],
        Some(pool.clone()),
    )
    .await;
    let http = reqwest::Client::new();
    let request = json!({"attemptId":"attempt-1","sessionId":"session-1","participants":[11,22], "simulationVersion":"lockstep-v1", "sessionType":"PVP",
        "leftDeck":vec![7;15], "rightDeck":vec![8;15]});
    let create_url = format!("{}/api/server/lockstep-battles", app.base_url());
    let response = http
        .post(format!("{}/api/server/lockstep-battles", app.base_url()))
        .bearer_auth(support::server_token())
        .json(&request)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let start: Value = response.json().await.unwrap();
    assert_eq!(start["sessionId"], "session-1");
    assert_eq!(start["participants"], json!([11, 22]));
    assert_eq!(start["tickRate"], 20);
    let encoded = start["initialStateJson"].as_str().unwrap();
    assert_eq!(
        start["initialHash"],
        format!("{:x}", Sha256::digest(encoded.as_bytes()))
    );
    let initial: Value = serde_json::from_str(encoded).unwrap();
    assert_eq!(initial["schemaVersion"], 1);
    assert!(initial["randomSeed"].as_i64().is_some());
    assert_eq!(initial["sessionType"], "PVP");
    assert_eq!(initial["map"], "River");
    assert_eq!(initial["leftDeck"], json!(vec![7; 15]));
    assert_eq!(initial["rightDeck"], json!(vec![8; 15]));
    assert_eq!(initial["profiles"][0]["noviceProgressRaw"], 644_245_094_i64);
    assert_eq!(initial["content"]["magics"][0]["element"], "Fire");
    assert_eq!(initial["content"]["leftOwnedMagicIds"], json!([7, 8]));
    let speed = initial["content"]["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == "player.speed")
        .unwrap();
    assert_eq!(speed["rawValue"], 5_368_709_120_i64);
    sqlx::query("UPDATE parameter_values SET value = 9 WHERE parameter_id = 2")
        .execute(&pool)
        .await
        .unwrap();
    let recovery = format!(
        "{}/api/lockstep/{}",
        app.base_url(),
        start["sessionId"].as_str().unwrap()
    );
    for id in [11, 22] {
        let recovered: Value = http
            .get(&recovery)
            .bearer_auth(support::player_token(id))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(recovered, start);
    }
    assert!(
        http.get(&recovery)
            .bearer_auth(support::player_token(33))
            .send()
            .await
            .unwrap()
            .status()
            .is_client_error()
    );
    let (first_retry, second_retry) = tokio::join!(
        http.post(&create_url)
            .bearer_auth(support::server_token())
            .json(&request)
            .send(),
        http.post(&create_url)
            .bearer_auth(support::server_token())
            .json(&request)
            .send(),
    );
    for retry in [first_retry, second_retry] {
        let retried: Value = retry
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(retried, start);
    }
    for (field, value) in [
        ("participants", json!([11, 33])),
        ("sessionId", json!("session-2")),
        ("attemptId", json!("attempt-2")),
        ("leftDeck", json!(vec![8; 15])),
    ] {
        let mut conflict = request.clone();
        conflict[field] = value;
        assert_eq!(
            http.post(&create_url)
                .bearer_auth(support::server_token())
                .json(&conflict)
                .send()
                .await
                .unwrap()
                .status(),
            400
        );
    }
    let ready: Value = http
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
    assert_eq!(ready["sessionId"], start["sessionId"]);
    assert_eq!(ready["attemptId"], "attempt-1");
    assert_eq!(ready["ready"], true);
    assert_eq!(ready["lockstepSimulationVersion"], "lockstep-v1");
    assert_eq!(ready["mapType"], "RIVER");
    assert_eq!(
        ready["instanceId"],
        app.state.instance_id_provider.get_instance_id()
    );
    let active_url = format!(
        "{}/api/server/lockstep-battles/session-1/active",
        app.base_url()
    );
    let active: Value = http
        .get(&active_url)
        .bearer_auth(support::server_token())
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(active["value"], true);
    assert_eq!(
        http.get(&active_url)
            .bearer_auth(support::player_token(11))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let absent: Value = http
        .get(format!(
            "{}/api/server/lockstep-battles/absent/active",
            app.base_url()
        ))
        .bearer_auth(support::server_token())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(absent["value"], false);
    let pve_request = json!({"attemptId":"pve-attempt","sessionId":"pve-session","participants":[11,-1],
        "simulationVersion":"lockstep-v1","sessionType":"PVE","scenarioId":2});
    let pve_start: Value = http
        .post(&create_url)
        .bearer_auth(support::server_token())
        .json(&pve_request)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let pve: Value = serde_json::from_str(pve_start["initialStateJson"].as_str().unwrap()).unwrap();
    assert_eq!(pve["sessionType"], "PVE");
    assert_eq!(pve["scenarioId"], 2);
    assert_eq!(pve["pve"]["rules"]["surviveSeconds"], 45);
    assert_eq!(pve["rightDeck"], json!([]));
    let mut bot_request = request.clone();
    bot_request["attemptId"] = json!("bot-attempt");
    bot_request["sessionId"] = json!("bot-session");
    bot_request["sessionType"] = json!("Practice");
    bot_request["participants"] = json!([11, -3]);
    let bot_start: Value = http
        .post(&create_url)
        .bearer_auth(support::server_token())
        .json(&bot_request)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(bot_start["participants"], json!([11, -3]));
    bot_request["participants"] = json!([11, -2]);
    bot_request["attemptId"] = json!("model-attempt");
    bot_request["sessionId"] = json!("model-session");
    assert_eq!(
        http.post(&create_url)
            .bearer_auth(support::server_token())
            .json(&bot_request)
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    app.stop();
    pool.close().await;
}
