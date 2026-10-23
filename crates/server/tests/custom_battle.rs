use ac_game_server::local::{
    custom_battle_request::{OBSERVATION_SCHEMA, STATIC_SHA256},
    local_init::LocalInit,
    local_launcher::LocalServer,
    local_protocol::LocalProtocol,
    policy_observation,
};
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc, time::Duration};

#[tokio::test]
#[ignore = "requires the explicitly supplied full offline static export"]
async fn real_local_custom_battle_contract() {
    let static_path = PathBuf::from(
        std::env::var("AC_CUSTOM_STATIC").expect("full offline static export required"),
    );
    let init = LocalInit {
        token: "ab".repeat(32),
        data_dir: std::env::temp_dir().join("custom-battle-contract"),
        static_data_path: static_path,
    };
    let server = LocalServer::start(
        &init,
        Arc::new(LocalProtocol::new(Box::new(std::io::sink()))),
    )
    .await
    .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let url = format!("http://127.0.0.1:{}/api/local/custom-battle", server.port);
    assert_eq!(
        client
            .get(format!("{url}/status"))
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .get(format!("{url}/status"))
            .bearer_auth(&init.token)
            .header("Origin", "https://evil.invalid")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let request = json!({"sessionId":"custom-contract","humanId":1,"botId":2,
        "humanDeck":vec![1;15],"botDeck":vec![1;15],"staticSha256":STATIC_SHA256,"observationSchema":OBSERVATION_SCHEMA});
    let created = client
        .post(&url)
        .bearer_auth(&init.token)
        .json(&request)
        .send()
        .await
        .unwrap();
    assert!(
        created.status().is_success(),
        "{}",
        created.text().await.unwrap()
    );
    assert_eq!(
        client
            .post(&url)
            .bearer_auth(&init.token)
            .json(&request)
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    let session = server
        .game_server
        .session_service
        .get_session_object("custom-contract")
        .unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel();
    session.submit_action("verifyPublicObservation", move |ctx| {
        ctx.get_game_session_data()
            .right_player_data
            .borrow_mut()
            .mana = 120;
        ctx.get_game_session_data()
            .right_player_data
            .borrow_mut()
            .cards = vec![1; 6];
        let mut before = policy_observation::observe(ctx, 2).unwrap();
        let original = ctx
            .get_game_session_data()
            .left_player_data
            .borrow()
            .clone();
        {
            let mut enemy = ctx.get_game_session_data().left_player_data.borrow_mut();
            enemy.mana = 9999;
            enemy.cards = vec![9999; 6];
        }
        let mut after = policy_observation::observe(ctx, 2).unwrap();
        *ctx.get_game_session_data().left_player_data.borrow_mut() = original;
        before["policy_state"]["public"]["elapsed_seconds"] = json!(0);
        after["policy_state"]["public"]["elapsed_seconds"] = json!(0);
        let _ = tx.send(before == after);
    });
    assert!(
        tokio::time::timeout(Duration::from_secs(2), rx)
            .await
            .unwrap()
            .unwrap()
    );
    let observation: Value = client
        .get(format!("{url}/custom-contract/observation"))
        .bearer_auth(&init.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(observation["mask"].as_array().unwrap().len(), 223);
    let action = observation["mask"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, v)| v.as_bool() == Some(true))
        .map(|(i, _)| i)
        .expect("legal action");
    let order = json!({"frame":observation["frame"],"action":action});
    let ack: Value = client
        .post(format!("{url}/custom-contract/action"))
        .bearer_auth(&init.token)
        .json(&order)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ack["valid"], true, "{ack}");
    assert_eq!(ack["resultCode"], "SUCCESS", "{ack}");
    assert_eq!(
        client
            .post(format!("{url}/custom-contract/action"))
            .bearer_auth(&init.token)
            .json(&order)
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    assert_eq!(
        client
            .get(format!("{url}/wrong-session/observation"))
            .bearer_auth(&init.token)
            .send()
            .await
            .unwrap()
            .status(),
        409
    );
    assert!(
        client
            .post(format!("{url}/custom-contract/close"))
            .bearer_auth(&init.token)
            .send()
            .await
            .unwrap()
            .status()
            .is_success()
    );
    server.stop();
    println!(
        "PASS: private state invariant, 223-action mask, real accepted order, replay/scope/auth/Origin rejection, cleanup"
    );
}
