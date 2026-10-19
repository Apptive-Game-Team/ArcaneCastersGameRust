//! Port of `DebugServiceTest`, against real sessions over the in-memory fakes, plus the summon and
//! spawn validation and the hooks' responses.

mod support;

use std::sync::Arc;
use std::time::Duration;

use ac_game_server::app_state::AppHooks;
use ac_game_server::auth::config::web_security_config::RequestContext;
use ac_game_server::auth::domain::principal_details::PrincipalDetails;
use ac_game_server::debug::install;
use ac_game_server::debug::service::debug_service::DebugService;
use ac_game_server::deck::service::deck_service::DeckService;
use ac_game_server::service::localization_service::Locale;
use ac_protocol::common::{GameMap, Master, Vector3};
use ac_protocol::debug::dto::debug_game_request_dto::DebugGameRequestDto;
use ac_protocol::debug::dto::debug_spawn_prefab_request_dto::DebugSpawnPrefabRequestDto;
use ac_protocol::debug::dto::debug_summon_magic_request_dto::DebugSummonMagicRequestDto;
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::magic::parser::database_magic_parser::DatabaseMagicParser;
use ac_sim::game::domain::object::prefab::PrefabType;
use ac_sim::game::domain::session_type::SessionType as SimSessionType;
use ac_sim::game::service::game_context::GameContext;
use axum::body::Bytes;
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{Value, json};
use support::fakes::NoMagics;
use support::sessions::{Fixture, fixture, wait_until};

fn debug_service(fixture: &Fixture) -> DebugService {
    DebugService::new(
        fixture.service.clone(),
        DeckService::new(fixture.store.clone()),
        Arc::new(DatabaseMagicParser::new_unloaded(
            Arc::new(NoMagics),
            Arc::new(MagicRegistry::standard()),
        )),
        Arc::new(NoMagics),
        fixture.store.clone(),
    )
}

fn request(side: Option<Master>, user_id: i64, scenario_id: Option<i64>) -> DebugGameRequestDto {
    DebugGameRequestDto {
        side,
        user_id,
        scenario_id,
    }
}

fn running(fixture: &Fixture, session_id: &str) -> bool {
    let service = fixture.service.clone();
    let session_id = session_id.to_string();
    wait_until(Duration::from_secs(5), move || {
        service.is_session_active(&session_id)
    })
}

#[test]
fn pve_response_carries_the_map_of_the_created_session() {
    let fixture = fixture();
    let response = debug_service(&fixture)
        .enter_pve_session(&request(Some(Master::LeftPlayer), 31, Some(1)))
        .unwrap();

    // OneScenario puts every scenario on the fortress map
    assert_eq!(response.map_type, Some(GameMap::Fortress));
    let session_id = response.session_id.unwrap();
    assert!(session_id.starts_with("debug-pve-"));
    let session = fixture.service.get_session_object(&session_id).unwrap();
    assert_eq!(session.get_left_user_id(), 31);
    assert_eq!(session.get_right_user_id(), -1);
    assert_eq!(session.get_session_type(), SimSessionType::PVE);
    assert_eq!(session.get_scenario_id(), Some(1));
}

#[test]
fn practice_uses_a_random_matchable_bot_and_the_practice_session_type() {
    let fixture = fixture();
    fixture.store.add_persona(-12, "Random Bot", false);
    let response = debug_service(&fixture)
        .enter_practice_session(&request(Some(Master::LeftPlayer), 31, None))
        .unwrap();

    // the fixture's map selection is RIVER
    assert_eq!(response.map_type, Some(GameMap::River));
    let session_id = response.session_id.unwrap();
    assert!(session_id.starts_with("debug-practice-"));
    let session = fixture.service.get_session_object(&session_id).unwrap();
    assert_eq!(session.get_left_user_id(), 31);
    assert_eq!(session.get_right_user_id(), -12);
    assert_eq!(session.get_session_type(), SimSessionType::Practice);
    assert_eq!(session.get_scenario_id(), None);
}

#[test]
fn practice_fails_when_no_matchable_bot_exists() {
    let fixture = fixture();
    // A hospitality bot is enabled but not matchable.
    fixture.store.add_persona(-13, "Host", true);
    let error = debug_service(&fixture)
        .enter_practice_session(&request(Some(Master::LeftPlayer), 31, None))
        .unwrap_err();
    assert!(error.to_string().contains("No matchable bot persona"));
}

#[test]
fn test_session_response_carries_the_map_of_the_shared_debug_session() {
    let fixture = fixture();
    fixture.store.set_deck(31, vec![5, 6]);
    let service = debug_service(&fixture);

    let first = service
        .enter_test_session(&request(None, 31, None))
        .unwrap();
    assert_eq!(first.map_type, Some(GameMap::River));
    let session_id = first.session_id.unwrap();
    assert!(session_id.starts_with("debug-") && !session_id.starts_with("debug-p"));
    assert!(running(&fixture, &session_id));

    // a running debug session is reused, and the side is handed to the caller with their deck
    let second = service
        .enter_test_session(&request(Some(Master::LeftPlayer), 31, None))
        .unwrap();
    assert_eq!(second.session_id.as_deref(), Some(session_id.as_str()));
    let session = fixture.service.get_session_object(&session_id).unwrap();
    assert_eq!(session.get_left_user_id(), 31);
    assert_eq!(session.get_left_deck_card_ids(), vec![5, 6]);
    assert_eq!(session.get_right_user_id(), 0);
}

#[test]
fn summon_and_spawn_refuse_what_java_refuses() {
    let fixture = fixture();
    let service = debug_service(&fixture);
    let summon = |session_id: &str, magic_id: Option<i64>| {
        service
            .summon_magic(&DebugSummonMagicRequestDto {
                session_id: Some(session_id.to_string()),
                master: Some(Master::LeftPlayer),
                magic_id,
                position: Some(Vector3::default()),
            })
            .unwrap()
    };
    let spawn = |session_id: &str, prefab_id: Option<&str>| {
        service
            .spawn_prefab(&DebugSpawnPrefabRequestDto {
                session_id: Some(session_id.to_string()),
                master: Some(Master::LeftPlayer),
                prefab_id: prefab_id.map(str::to_string),
                position: Some(Vector3::default()),
            })
            .unwrap()
    };
    let message =
        |response: ac_protocol::debug::dto::debug_action_response_dto::DebugActionResponseDto| {
            assert!(!response.success);
            response.message.unwrap()
        };

    assert_eq!(
        message(summon("missing", Some(1))),
        "Session not found or not running."
    );
    assert_eq!(
        message(spawn("missing", Some("fire_slime_prefab"))),
        "Session not found or not running."
    );

    let session_id = service
        .enter_test_session(&request(None, 31, None))
        .unwrap()
        .session_id
        .unwrap();
    assert!(running(&fixture, &session_id));
    assert_eq!(message(summon(&session_id, None)), "Magic id is required.");
    assert_eq!(
        message(summon(&session_id, Some(0))),
        "Magic id must be positive."
    );
    assert_eq!(
        message(summon(&session_id, Some(7))),
        "Magic not found for id: 7"
    );
    assert_eq!(
        message(spawn(&session_id, Some(" "))),
        "Prefab id is required."
    );
    assert_eq!(
        message(spawn(&session_id, Some("nothing"))),
        "Prefab not found for id: nothing"
    );
    assert_eq!(service.get_prefab_list().len(), PrefabType::VALUES.len());
}

#[test]
fn spawn_queues_the_object_on_the_loop() {
    let fixture = fixture();
    let service = debug_service(&fixture);
    let session_id = service
        .enter_test_session(&request(None, 31, None))
        .unwrap()
        .session_id
        .unwrap();
    assert!(running(&fixture, &session_id));

    let response = service
        .spawn_prefab(&DebugSpawnPrefabRequestDto {
            session_id: Some(session_id.clone()),
            master: Some(Master::RightPlayer),
            prefab_id: Some("wall_prefab".to_string()),
            position: Some(Vector3 {
                x: 4.0,
                y: 0.0,
                z: 4.0,
            }),
        })
        .unwrap();
    assert!(response.success);
    assert_eq!(
        response.message.as_deref(),
        Some("Prefab spawned successfully.")
    );

    let session = fixture.service.get_session_object(&session_id).unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    let probe = session.submit_action("probe", move |context: &GameContext| {
        let walls = context
            .get_game_objects()
            .into_iter()
            .chain(
                context
                    .get_game_session_data()
                    .game_objects_to_add_snapshot(),
            )
            .filter(|object| {
                object.get_type() == PrefabType::Wall
                    && object.get_master() == ac_sim::game::dto::Master::RightPlayer
            })
            .count();
        sender.send(walls).unwrap();
    });
    assert!(probe);
    assert_eq!(receiver.recv_timeout(Duration::from_secs(3)).unwrap(), 1);
}

fn admin(member_id: i64) -> RequestContext {
    RequestContext {
        principal: Some(PrincipalDetails::new(
            Some(member_id),
            vec!["WORDONLINE_ADMIN".to_string()],
        )),
        locale: Locale::English,
    }
}

async fn body_of(response: Response) -> (StatusCode, String) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn hooks_answer_like_the_java_controller() {
    let fixture = fixture();
    let mut hooks = AppHooks::default();
    install(
        &mut hooks,
        debug_service(&fixture),
        "http://game".to_string(),
    );
    let debug = hooks.debug.clone();
    let admin = admin(31);

    let (status, body) = body_of(
        debug
            .create_game(&admin, "sideways".to_string(), None)
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, "");

    let (status, body) = body_of(
        debug
            .create_game(&admin, "LEFT".to_string(), None)
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let created: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(created["mapType"], "RIVER");
    let session_id = created["sessionId"].as_str().unwrap().to_string();

    let (status, body) = body_of(
        debug
            .summon_magic(
                &admin,
                Bytes::from(
                    json!({"sessionId": "missing", "magicId": 1, "master": "LeftPlayer"})
                        .to_string(),
                ),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap(),
        json!({"success": false, "message": "Session not found or not running."})
    );

    let (status, body) = body_of(debug.get_prefabs(&admin).await.unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let prefabs: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        prefabs[0],
        json!({"id": "fire_shot_prefab", "name": "FireShot"})
    );

    let (_, body) = body_of(debug.get_magics(&admin).await.unwrap()).await;
    assert_eq!(body, "[]");

    let fixture_service = fixture.service.clone();
    let id = session_id.clone();
    assert!(
        tokio::task::spawn_blocking(move || {
            wait_until(Duration::from_secs(5), move || {
                fixture_service.is_session_active(&id)
            })
        })
        .await
        .unwrap()
    );
    let (status, body) = body_of(debug.get_game_sessions(&admin).await.unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let rooms: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(rooms["rooms"][0]["sessionId"], session_id.as_str());
    assert_eq!(rooms["rooms"][0]["serverUrl"], "http://game");

    let anonymous_member = RequestContext {
        principal: Some(PrincipalDetails::new(None, vec!["SUPER_ADMIN".to_string()])),
        locale: Locale::English,
    };
    assert!(debug.create_pve_game(&anonymous_member, 1).await.is_err());
}
