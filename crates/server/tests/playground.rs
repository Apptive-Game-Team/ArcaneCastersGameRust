//! Ports of `PlaygroundServiceTest` and `PlaygroundSimulationTest`, plus the HTTP hooks end to
//! end: real sessions over the in-memory fakes, with a loop factory that gives `Playground`
//! sessions the playground loop (the change `WordOnlineLoopFactory` still needs).

mod support;

use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use ac_data::server::server_repository::ServerState;
use ac_game_server::app_state::AppHooks;
use ac_game_server::auth::config::web_security_config::RequestContext;
use ac_game_server::auth::domain::principal_details::PrincipalDetails;
use ac_game_server::playground::playground_configuration::PlaygroundClock;
use ac_game_server::playground::playground_loop::{PLAYER_HP, PlaygroundLoop, PlaygroundLoops};
use ac_game_server::playground::playground_properties::PlaygroundProperties;
use ac_game_server::playground::playground_registry::PlaygroundRegistry;
use ac_game_server::playground::playground_service::PlaygroundService;
use ac_game_server::playground::{PlaygroundDependencies, install, playground_loops};
use ac_game_server::service::localization_service::Locale;
use ac_game_server::session::util::game_loop_factory::{
    GameLoopFactory, LoopSpec, SessionLoop, WordOnlineLoopFactory,
};
use ac_sim::game::config::game_config::{LEFT_PLAYER_POSITION, RIGHT_PLAYER_POSITION};
use ac_sim::game::domain::game_session_data::GameSessionData;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::magic::magic::BoundMagic;
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::magic::parser::database_magic_parser::{
    DatabaseMagicParser, MagicCatalog,
};
use ac_sim::game::domain::object::component::mob::mob::Mob;
use ac_sim::game::domain::object::component::player_status_setter::InputEventPublisher;
use ac_sim::game::domain::object::prefab::{PrefabProvider, PrefabType};
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::domain::parameters::{MapParameterSource, Parameters};
use ac_sim::game::domain::player_data::PlayerData;
use ac_sim::game::domain::session_object::{SessionConfig, SessionObject};
use ac_sim::game::domain::session_type::SessionType as SimSessionType;
use ac_sim::game::dto::Master;
use ac_sim::game::dto::magic_info_dto::MagicInfoDto;
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::game_loop::{GameLoop, GameLoopHandle};
use ac_sim::game::service::game_timer::{GameTimer, SystemClock};
use ac_sim::game::service::mana_charger::ManaCharger;
use ac_sim::game::service::session_hooks::NoSessionHooks;
use ac_sim::game::service::word_online_loop::{NoBotSystem, WordOnlineLoop};
use axum::body::Bytes;
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{Value, json};
use support::fakes::{FakeGameStore, match_parameters};
use support::sessions::{Fixture, RecordingFrames, fixture_with, loop_factory, pvp, wait_until};

const FIRE_SHOT_ID: i64 = 42;
const OWNER: i64 = 7;
const SERVER_URL: &str = "http://game";

struct MovableClock(Mutex<SystemTime>);

impl MovableClock {
    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }
}

impl PlaygroundClock for MovableClock {
    fn instant(&self) -> SystemTime {
        *self.0.lock().unwrap()
    }
}

/// The `magics` table holds one row, fire shot.
struct FireShotCatalog;

impl MagicCatalog for FireShotCatalog {
    fn get_all_magic(&self) -> Vec<MagicInfoDto> {
        vec![MagicInfoDto {
            id: Some(FIRE_SHOT_ID),
            name: Some("fire_shot".to_string()),
            element: Some(ElementType::Fire),
        }]
    }

    fn exist_user_magic(&self, _user_id: i64, _magic_id: i64) -> bool {
        false
    }
}

fn parameters() -> MapParameterSource {
    match_parameters(180_000.0)
        .with("player", "hp", 1000.0)
        .with("fire_shot", "speed", 8.0)
        .with("fire_shot", "radius", 0.5)
        .with("fire_shot", "damage", 100.0)
}

fn magic_parser() -> Arc<DatabaseMagicParser> {
    Arc::new(DatabaseMagicParser::new(
        Arc::new(FireShotCatalog),
        Arc::new(MagicRegistry::standard()),
    ))
}

/// `PlayerStatusSetter` subscribes to the input handler's publisher, which nothing in the port
/// registers yet; without it the players fail to start.
fn register_input_events(context: &GameContext) {
    context.insert_service(Rc::new(InputEventPublisher::new()));
}

/// `WordOnlineLoopFactory` with the `Playground` branch it still lacks.
struct WithPlayground {
    inner: WordOnlineLoopFactory,
    loops: Arc<PlaygroundLoops>,
    parameters: Arc<MapParameterSource>,
    magic_parser: Arc<DatabaseMagicParser>,
    tick_rate: i32,
}

impl GameLoopFactory for WithPlayground {
    fn default_tick_rate(&self) -> i32 {
        self.inner.default_tick_rate()
    }

    fn create(&self, spec: LoopSpec) -> Box<dyn SessionLoop> {
        if spec.session_object.get_session_type() != SimSessionType::Playground {
            return self.inner.create(spec);
        }
        let parameters = Parameters::new(self.parameters.clone());
        let session_data = GameSessionData::new(
            PlayerData::new(ManaCharger::new(&parameters)),
            PlayerData::new(ManaCharger::new(&parameters)),
        );
        let game_timer = GameTimer::new(&parameters, Rc::new(SystemClock));
        let context = GameContext::new(
            parameters,
            session_data,
            game_timer,
            Arc::new(PrefabProvider::standard()),
        );
        context.set_tick_rate(self.tick_rate).unwrap();
        context.set_magic_parser(self.magic_parser.clone());
        register_input_events(&context);
        let base = GameLoop::new(spec.handle.clone(), context, Rc::new(NoSessionHooks));
        Box::new(WordOnlineLoop::standard(
            base,
            Box::new(NoBotSystem),
            Box::new(self.loops.new_loop()),
        ))
    }
}

struct Playgrounds {
    sessions: Fixture,
    clock: Arc<MovableClock>,
    registry: Arc<PlaygroundRegistry>,
    service: Arc<PlaygroundService>,
    hooks: AppHooks,
}

fn playgrounds(tick_rate: i32) -> Playgrounds {
    let store = FakeGameStore::new();
    store.set_state(ServerState::Active);
    let clock = Arc::new(MovableClock(Mutex::new(SystemTime::now())));
    let loops = playground_loops(&PlaygroundProperties { enabled: true }, clock.clone()).unwrap();
    let parameters = parameters();
    let magic_parser = magic_parser();
    let factory = WithPlayground {
        inner: loop_factory(store.clone(), parameters.clone()),
        loops: loops.clone(),
        parameters: Arc::new(parameters),
        magic_parser: magic_parser.clone(),
        tick_rate,
    };
    let sessions = fixture_with(store.clone(), Arc::new(factory));
    let service = Arc::new(PlaygroundService::new(
        sessions.service.clone(),
        magic_parser.clone(),
        SERVER_URL.to_string(),
        store.clone(),
        Arc::new(FireShotCatalog),
        loops.registry().clone(),
    ));
    let mut hooks = AppHooks::default();
    install(
        &mut hooks,
        Some(&loops),
        PlaygroundDependencies {
            session_service: sessions.service.clone(),
            magic_parser,
            magic_catalog: Arc::new(FireShotCatalog),
            store,
            server_url: SERVER_URL.to_string(),
        },
    );
    Playgrounds {
        sessions,
        clock,
        registry: loops.registry().clone(),
        service,
        hooks,
    }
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

async fn body_of(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn error_text<T: std::fmt::Debug>(result: Result<T, impl std::fmt::Display>) -> String {
    match result {
        Ok(value) => panic!("expected an error, got {value:?}"),
        Err(error) => error.to_string(),
    }
}

#[test]
#[ignore = "needs the Playground branch of SessionObjectFactory (session track); run with --ignored"]
fn missing_wrong_owner_ordinary_and_expired_sessions_cannot_be_controlled() {
    // one frame a second, so the expiry is seen here before the loop sees it and ends
    let p = playgrounds(1);
    assert!(error_text(p.service.owned_loop("missing", OWNER)).contains("404"));

    let info = p.service.create(OWNER).unwrap();
    let id = info.session_id.clone().unwrap();
    assert!(id.starts_with("playground-"));
    assert_eq!(info.server.as_deref(), Some(SERVER_URL));
    assert_eq!(info.web_socket_url.as_deref(), Some("http://game/ws"));
    assert_eq!(info.owner_id, OWNER);
    assert!(info.expires_at.unwrap().ends_with('Z'));

    assert!(p.service.owned_loop(&id, OWNER).is_ok());
    assert!(error_text(p.service.owned_loop(&id, 8)).contains("403"));

    p.sessions
        .service
        .create_session_for_attempt(Some("attempt-1"), &pvp("session-1"))
        .unwrap();
    assert!(error_text(p.service.owned_loop("session-1", 1)).contains("404"));

    p.clock.advance(Duration::from_secs(300));
    assert!(error_text(p.service.owned_loop(&id, OWNER)).contains("410"));
}

#[test]
fn create_refuses_an_invalid_owner_and_an_inactive_server() {
    let p = playgrounds(20);
    assert!(error_text(p.service.create(0)).contains("Invalid owner."));
    p.sessions.store.set_state(ServerState::Draining);
    assert!(error_text(p.service.create(OWNER)).contains("503"));
    assert!(p.registry.is_empty());
}

#[test]
#[ignore = "needs the Playground branch of SessionObjectFactory (session track); run with --ignored"]
fn an_expired_playground_tells_its_owner_and_ends() {
    let p = playgrounds(20);
    let id = p.service.create(OWNER).unwrap().session_id.unwrap();
    p.clock.advance(Duration::from_secs(300));
    let service = p.sessions.service.clone();
    let session_id = id.clone();
    assert!(wait_until(Duration::from_secs(5), move || {
        service.get_session_object(&session_id).is_none()
    }));
    assert!(wait_until(Duration::from_secs(5), || p.registry.is_empty()));
    let ended = p.sessions.frames.of_type("playgroundEnded");
    assert_eq!(
        ended,
        vec![(
            format!("/game/{id}/frameInfos/{OWNER}"),
            json!({"type": "playgroundEnded", "reason": "EXPIRED"})
        )]
    );
    // a playground is neither recorded nor reported to the lobby
    assert!(p.sessions.store.record_ends().is_empty());
    assert!(p.sessions.lobby.notified().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the Playground branch of SessionObjectFactory (session track); run with --ignored"]
async fn the_owner_drives_a_playground_through_the_hooks() {
    let p = playgrounds(20);
    let playground = p.hooks.playground.clone();
    let owner = admin(OWNER);

    let (status, info) = body_of(
        playground
            .create(&owner, Bytes::from_static(br#"{"ownerId":7}"#))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let id = info["sessionId"].as_str().unwrap().to_string();
    assert_eq!(info["webSocketUrl"], "http://game/ws");
    assert_eq!(playground.accepting_playground_owner(&id), Some(OWNER));
    assert_eq!(playground.accepting_playground_owner("playground-x"), None);

    let (_, magics) = body_of(playground.magics(&owner, id.clone()).await.unwrap()).await;
    assert_eq!(magics, json!([{"id": FIRE_SHOT_ID, "name": "fire_shot"}]));
    assert!(
        error_text(playground.magics(&admin(8), id.clone()).await).contains("403"),
        "another developer's playground"
    );

    let cast = |body: Value| Bytes::from(body.to_string());
    let (_, reply) = body_of(
        playground
            .cast(
                &owner,
                id.clone(),
                cast(json!({"magicId": FIRE_SHOT_ID, "master": "RightPlayer",
                    "position": {"x": 9, "y": 0, "z": 5}})),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(
        reply,
        json!({"success": true, "message": "Magic cast.", "leftImmune": false, "rightImmune": false})
    );
    let (_, reply) = body_of(
        playground
            .cast(
                &owner,
                id.clone(),
                cast(json!({"magicId": FIRE_SHOT_ID, "master": "LeftPlayer",
                    "position": {"x": 19, "y": 0, "z": 5}})),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(reply["message"], "Invalid magic or field position.");
    let (_, reply) = body_of(
        playground
            .cast(
                &owner,
                id.clone(),
                cast(json!({"magicId": 99, "master": "LeftPlayer",
                    "position": {"x": 9, "y": 0, "z": 5}})),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(reply["message"], "Magic is not registered.");
    assert!(
        error_text(
            playground
                .cast(
                    &owner,
                    id.clone(),
                    cast(json!({"magicId": 1, "master": "None"}))
                )
                .await
        )
        .contains("400")
    );

    let (_, reply) = body_of(
        playground
            .immunity(
                &owner,
                id.clone(),
                cast(json!({"master": "LeftPlayer", "enabled": true})),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(reply["leftImmune"], true);
    assert_eq!(reply["message"], "Damage immunity enabled.");

    let (status, snapshot) = body_of(playground.snapshot(&owner, id.clone()).await.unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    assert!(snapshot["frame"].as_i64().unwrap() >= 1);
    assert!(snapshot["myCards"].is_array());

    let (_, reply) = body_of(
        playground
            .clear(&owner, id.clone(), cast(json!({"master": "None"})))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(reply["success"], true);
    assert!(
        error_text(
            playground
                .clear(&owner, id.clone(), cast(json!({"master": null})))
                .await
        )
        .contains("400")
    );

    let (_, reply) = body_of(playground.close(&owner, id.clone()).await.unwrap()).await;
    assert_eq!(reply["message"], "Playground closed.");
    assert_eq!(playground.accepting_playground_owner(&id), None);
    let ended = p.sessions.frames.of_type("playgroundEnded");
    assert_eq!(
        ended,
        vec![(
            format!("/game/{id}/frameInfos/{OWNER}"),
            json!({"type": "playgroundEnded", "reason": "CLOSED"})
        )]
    );

    let service = p.sessions.service.clone();
    let session_id = id.clone();
    assert!(
        tokio::task::spawn_blocking(move || {
            wait_until(Duration::from_secs(5), move || {
                service.get_session_object(&session_id).is_none()
            })
        })
        .await
        .unwrap()
    );
    assert!(error_text(playground.snapshot(&owner, id.clone()).await).contains("404"));
}

#[tokio::test]
async fn a_disabled_playground_installs_nothing() {
    let clock: Arc<dyn PlaygroundClock> = Arc::new(MovableClock(Mutex::new(SystemTime::now())));
    let loops = playground_loops(&PlaygroundProperties { enabled: false }, clock);
    assert!(loops.is_none());
    let store = FakeGameStore::new();
    let sessions = fixture_with(
        store.clone(),
        Arc::new(loop_factory(store.clone(), parameters())),
    );
    let mut hooks = AppHooks::default();
    install(
        &mut hooks,
        loops.as_deref(),
        PlaygroundDependencies {
            session_service: sessions.service.clone(),
            magic_parser: magic_parser(),
            magic_catalog: Arc::new(FireShotCatalog),
            store,
            server_url: SERVER_URL.to_string(),
        },
    );
    assert!(
        hooks
            .playground
            .create(&admin(OWNER), Bytes::from_static(br#"{"ownerId":7}"#))
            .await
            .is_err()
    );
    assert_eq!(hooks.playground.accepting_playground_owner("x"), None);
}

#[test]
#[ignore = "needs the Playground branch of SessionObjectFactory (session track); run with --ignored"]
fn casts_real_magic_for_either_side_without_hand_ownership_or_mana_checks() {
    let p = playgrounds(20);
    let id = p.service.create(OWNER).unwrap().session_id.unwrap();
    let state = p.service.owned_loop(&id, OWNER).unwrap();
    let service = p.service.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    let command_state = state.clone();
    let probe = state
        .session_object()
        .submit_action("probe", move |context| {
            let cast = |magic_id: i64, master: Master, x: f32| {
                service
                    .cast(
                        &command_state,
                        context,
                        magic_id,
                        Some(master),
                        Some(Vector3::new(x, 0.0, 5.0)),
                    )
                    .unwrap()
                    .success
            };
            let results = vec![
                cast(FIRE_SHOT_ID, Master::RightPlayer, 9.0),
                cast(FIRE_SHOT_ID, Master::LeftPlayer, f32::NAN),
                cast(FIRE_SHOT_ID, Master::LeftPlayer, 19.0),
                cast(99, Master::LeftPlayer, 9.0),
            ];
            let shots = context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
                .iter()
                .filter(|object| object.get_type() == PrefabType::FireShot)
                .map(|object| object.get_master())
                .collect::<Vec<_>>();
            sender.send((results, shots)).unwrap();
        });
    assert!(probe);
    let (results, shots) = receiver.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(results, vec![true, false, false, false]);
    assert_eq!(shots, vec![Master::RightPlayer]);
}

// ---- PlaygroundSimulationTest ----

#[test]
fn real_pipeline_creates_both_players_and_casts_and_clears_both_sides() {
    let context = GameContext::for_test_with(
        Parameters::new(Arc::new(parameters())),
        Arc::new(PrefabProvider::standard()),
    );
    context.set_magic_parser(magic_parser());
    register_input_events(&context);
    let frames = Arc::new(RecordingFrames::default());
    let mut config = SessionConfig::new("playground-fixture", 123, -1);
    config.session_type = SimSessionType::Playground;
    let session = SessionObject::new(config, frames);
    let registry = PlaygroundRegistry::new();
    let clock: Arc<dyn PlaygroundClock> = Arc::new(MovableClock(Mutex::new(SystemTime::now())));
    let handle = GameLoopHandle::new();
    let mut word_online_loop = WordOnlineLoop::standard(
        GameLoop::new(handle.clone(), context.clone(), Rc::new(NoSessionHooks)),
        Box::new(NoBotSystem),
        Box::new(PlaygroundLoop::new(registry.clone(), clock)),
    );
    word_online_loop.init(session, None);
    handle.mark_running();
    let state = registry.get("playground-fixture").unwrap();
    let mut tick = || {
        context.increment_frame_num();
        word_online_loop.update();
    };
    tick();

    let data = context.get_game_session_data();
    for side in [Master::LeftPlayer, Master::RightPlayer] {
        let player = context.find_player_game_object(side).unwrap();
        let mob = player.get_component::<dyn Mob>().unwrap();
        assert_eq!(mob.get_hp(), PLAYER_HP);
        assert_eq!(mob.get_max_hp(), PLAYER_HP);
        assert_eq!(
            player.get_position(),
            if side == Master::LeftPlayer {
                LEFT_PLAYER_POSITION
            } else {
                RIGHT_PLAYER_POSITION
            }
        );
        let command_state = state.clone();
        let mut result = state.submit_command("cast", move |context| {
            let fire_shot = MagicRegistry::standard().get_bean("fire_shot").unwrap();
            BoundMagic::new(FIRE_SHOT_ID, "fire_shot", ElementType::Fire, fire_shot).run(
                context,
                side,
                Vector3::new(9.0, 0.0, 5.0),
            );
            Ok(command_state.reply(true, "cast"))
        });
        tick();
        assert!(result.try_recv().unwrap().success);
        assert!(data.game_objects_snapshot().iter().any(|object| {
            object.get_type() == PrefabType::FireShot && object.get_master() == side
        }));
    }
    for _ in 0..10 {
        tick();
    }
    let snapshot_objects = word_online_loop
        .base()
        .last_snapshot()
        .get_last_snapshot_objects();
    assert!(
        snapshot_objects
            .iter()
            .any(|object| object.prefab == "FireShot")
    );

    let clear_state = state.clone();
    let mut clear = state.submit_command("clear", move |context| {
        Ok(clear_state.clear(context, Master::None))
    });
    context.increment_frame_num();
    word_online_loop.update();
    assert!(clear.try_recv().unwrap().success);
    assert_eq!(data.game_objects_snapshot().len(), 3);
    assert_eq!(data.game_objects_to_add_len(), 0);
    assert!(!context.get_result_checker().check_result());
}
