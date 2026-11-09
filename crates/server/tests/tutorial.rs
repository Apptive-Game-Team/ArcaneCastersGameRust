mod support;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use ac_data::server::server_repository::ServerState;
use ac_game_server::app_state::AppHooks;
use ac_game_server::tutorial::tutorial_battle::{HELL, NATURE};
use ac_game_server::tutorial::tutorial_controller::TutorialController;
use ac_game_server::tutorial::tutorial_properties::TutorialProperties;
use ac_game_server::tutorial::tutorial_service::TutorialService;
use ac_protocol::tutorial::Create;
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::magic::parser::database_magic_parser::{
    DatabaseMagicParser, MagicCatalog, MagicCatalogError,
};
use ac_sim::game::domain::parameters::{MapParameterSource, Parameters};
use ac_sim::game::dto::magic_info_dto::MagicInfoDto;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use support::fakes::FakeGameStore;
use support::{player_token, server_token, start_app};
use tower::ServiceExt;

struct Catalog;
impl MagicCatalog for Catalog {
    fn get_all_magic(&self) -> Vec<MagicInfoDto> {
        HELL.into_iter()
            .chain(NATURE)
            .chain(["meteor_shower", "tornado_strike"])
            .enumerate()
            .map(|(id, name)| MagicInfoDto {
                id: Some(id as i64 + 1),
                name: Some(name.into()),
                element: None,
            })
            .collect()
    }
    fn find_user_magic_ids(&self, _: i64) -> Result<HashSet<i64>, MagicCatalogError> {
        panic!("tutorial must not read ownership");
    }
}

fn service(lifetime: Duration) -> (Arc<TutorialService>, Arc<FakeGameStore>) {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/tutorial-parameters.json")).unwrap();
    let mut parameters = MapParameterSource::new();
    for (key, value) in fixture["parameters"].as_object().unwrap() {
        let (object, parameter) = key.split_once('.').unwrap();
        parameters.insert(object, parameter, value.as_f64().unwrap());
    }
    let store = FakeGameStore::new();
    let parser = Arc::new(DatabaseMagicParser::new(
        Arc::new(Catalog),
        Arc::new(MagicRegistry::standard()),
    ));
    (
        Arc::new(TutorialService::new(
            Parameters::new(Arc::new(parameters)),
            parser,
            TutorialProperties {
                max_battles: 1,
                max_objects: 256,
                lifetime,
            },
            "http://localhost:7777".into(),
            store.clone(),
        )),
        store,
    )
}
fn create(owner_id: i64, faction: &str) -> Create {
    Create {
        owner_id,
        faction: Some(faction.into()),
        request_id: Some(uuid::Uuid::new_v4().to_string()),
    }
}

async fn call(
    router: &axum::Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn http_routes_enforce_server_creation_and_owner_access_and_preserve_errors() {
    let (service, store) = service(Duration::from_secs(1200));
    let hooks = AppHooks {
        tutorial: Arc::new(TutorialController(service.clone())),
        ..Default::default()
    };
    let app = start_app(hooks, &[]).await;
    let player = player_token(7);
    let server = server_token();
    let body =
        json!({"ownerId": 7, "faction": "HELL", "requestId": uuid::Uuid::new_v4().to_string()});
    for token in [None, Some(player.as_str())] {
        assert_eq!(
            call(
                &app.router,
                Method::POST,
                "/api/server/tutorial/battles",
                token,
                body.clone()
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
    }
    let (status, ready) = call(
        &app.router,
        Method::POST,
        "/api/server/tutorial/battles",
        Some(&server),
        body.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ready["ownerId"], 7);
    assert_eq!(ready["faction"], "HELL");
    assert!(ready["expiresAt"].as_str().unwrap().ends_with('Z'));
    assert_eq!(
        call(
            &app.router,
            Method::POST,
            "/api/server/tutorial/battles",
            Some(&server),
            body
        )
        .await
        .1,
        ready
    );
    let id = ready["battleId"].as_str().unwrap();
    let path = format!("/api/tutorial/battles/{id}");
    assert_eq!(
        call(
            &app.router,
            Method::GET,
            &format!("{path}/state"),
            None,
            Value::Null
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app.router,
            Method::GET,
            &format!("{path}/state"),
            Some(&player_token(8)),
            Value::Null
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app.router,
            Method::GET,
            &format!("{path}/state"),
            Some(&server),
            Value::Null
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, state) = call(
        &app.router,
        Method::GET,
        &format!("{path}/state?afterFrame=0"),
        Some(&player),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(state["tickRate"], 20);
    assert_eq!(state["tick"], 0);
    assert_eq!(state["frames"][0]["tick"], 0);
    assert!(!state["snapshot"].as_array().unwrap().is_empty());
    let cast = json!({"commandId": "cast", "revision": 0, "action": "CAST", "magic": "fire_shot", "position": {"x": 8, "y": 0, "z": 1}});
    assert_eq!(
        call(
            &app.router,
            Method::POST,
            &format!("{path}/command"),
            Some(&player),
            cast.clone()
        )
        .await
        .1,
        json!({"accepted": true})
    );
    assert_eq!(
        call(
            &app.router,
            Method::POST,
            &format!("{path}/command"),
            Some(&player),
            cast
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, rejected) = call(
        &app.router,
        Method::POST,
        &format!("{path}/command"),
        Some(&player),
        json!({"commandId": "next", "revision": 0, "action": "NEXT"}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(rejected["message"], "Step is not cleared");
    let (status, rejected) = call(&app.router, Method::POST, &format!("{path}/command"), Some(&player), json!({"commandId": "bad", "revision": 0, "action": "CAST", "magic": "meteor_shower", "position": {"x": 8, "z": 5}})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(rejected["message"], "Magic is not available in this step");
    assert_eq!(
        call(
            &app.router,
            Method::DELETE,
            &path,
            Some(&player_token(8)),
            Value::Null
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app.router,
            Method::DELETE,
            &path,
            Some(&player),
            Value::Null
        )
        .await
        .1,
        json!({"accepted": true})
    );
    assert_eq!(
        call(
            &app.router,
            Method::GET,
            &format!("{path}/state"),
            Some(&player),
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert!(
        store.calls().is_empty(),
        "tutorial wrote normal session state: {:?}",
        store.calls()
    );
    assert!(store.record_starts.lock().unwrap().is_empty());
    assert!(store.record_ends.lock().unwrap().is_empty());
    assert!(store.saved_results.lock().unwrap().is_empty());
    assert!(store.match_results.lock().unwrap().is_empty());
}

#[tokio::test]
async fn creation_reuses_owner_battle_and_checks_capacity_state_and_cleanup() {
    let (service, store) = service(Duration::from_secs(1200));
    let first = service.create(create(7, "HELL")).unwrap();
    assert_eq!(service.create(create(7, "HELL")).unwrap(), first);
    assert_eq!(
        service.create(create(7, "NATURE")).unwrap_err().status,
        StatusCode::CONFLICT
    );
    assert_eq!(
        service.create(create(8, "NATURE")).unwrap_err().status,
        StatusCode::TOO_MANY_REQUESTS
    );
    service.close(&first.battle_id, 7).unwrap();
    store.set_state(ServerState::Inactive);
    assert_eq!(
        service.create(create(8, "NATURE")).unwrap_err().status,
        StatusCode::SERVICE_UNAVAILABLE
    );
    store.set_state(ServerState::Active);
    let next = service.create(create(8, "NATURE")).unwrap();
    store.set_state(ServerState::Inactive);
    assert_eq!(service.create(create(8, "NATURE")).unwrap(), next);
    service.close_all();
    assert_eq!(
        service
            .state(&next.battle_id, 8, 0)
            .await
            .unwrap_err()
            .status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn expired_battles_return_gone_and_release_capacity() {
    let (service, _) = service(Duration::from_millis(100));
    let first = service.create(create(7, "HELL")).unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(
        service
            .state(&first.battle_id, 7, 0)
            .await
            .unwrap_err()
            .status,
        StatusCode::GONE
    );
    let next = service.create(create(8, "NATURE")).unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    service.cleanup();
    assert_eq!(
        service
            .state(&next.battle_id, 8, 0)
            .await
            .unwrap_err()
            .status,
        StatusCode::NOT_FOUND
    );
}
