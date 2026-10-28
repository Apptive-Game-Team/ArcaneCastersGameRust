//! Wire-format tests. The fixtures are the Java contract files shared with the lobby.

use ac_protocol::bot::domain::bot_brain_type::BotBrainType;
use ac_protocol::bot::domain::bot_temperament::BotTemperament;
use ac_protocol::bot::domain::bot_tier::BotTier;
use ac_protocol::bot::dto::bot_persona_request_dto::BotPersonaRequestDto;
use ac_protocol::bot::dto::bot_persona_response_dto::BotPersonaResponseDto;
use ac_protocol::common::{GameMap, Master, SessionType, Vector3};
use ac_protocol::debug::dto::debug_action_response_dto::DebugActionResponseDto;
use ac_protocol::debug::dto::debug_game_response_dto::DebugGameResponseDto;
use ac_protocol::debug::dto::debug_spawn_prefab_request_dto::DebugSpawnPrefabRequestDto;
use ac_protocol::lobby::dto::session_ended_notification_dto::SessionEndedNotificationDto;
use ac_protocol::playground::playground_controller::Cast;
use ac_protocol::playground::playground_info::PlaygroundInfo;
use ac_protocol::playground::playground_reply::PlaygroundReply;
use ac_protocol::preview::preview_catalog::{Entry, PreviewCatalog};
use ac_protocol::server::server_state::ServerState;
use ac_protocol::server::server_type::ServerType;
use ac_protocol::session::dto::create_session_request::CreateSessionRequest;
use ac_protocol::session::dto::room_info_dto::RoomInfoDto;
use ac_protocol::session::dto::room_list_dto::RoomListDto;
use ac_protocol::session::dto::session_length_dto::SessionLengthDto;
use ac_protocol::session::dto::session_ready_response::SessionReadyResponse;
use ac_protocol::session::dto::simple_boolean_dto::SimpleBooleanDto;
use serde_json::Value;

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn create_session_request_fixture() {
    let text = include_str!("fixtures/create-session-request.json");
    let request: CreateSessionRequest = serde_json::from_str(text).unwrap();
    assert_eq!(request.attempt_id.as_deref(), Some("attempt-1"));
    assert_eq!(request.session_id.as_deref(), Some("session-1"));
    assert_eq!((request.uid1, request.uid2), (Some(1), Some(2)));
    assert_eq!(request.session_type, Some(SessionType::Pvp));
    assert_eq!(request.scenario_id, None);
    assert_eq!(request.tick_rate, None);
    assert!(request.to_session_dto().is_ok());
}

#[test]
fn create_session_request_with_tick_rate_and_unknown_field() {
    let request: CreateSessionRequest = serde_json::from_str(
        r#"{"sessionId":"s","sessionType":"PVE","scenarioId":5,"leftDeckCardIds":[1,2],"tickRate":60,"future":true}"#,
    )
    .unwrap();
    assert_eq!(request.session_type, Some(SessionType::Pve));
    assert_eq!(request.left_deck_card_ids, Some(vec![1, 2]));
    assert_eq!(request.to_session_dto().unwrap().tick_rate, Some(60));
    let bad: CreateSessionRequest = serde_json::from_str(r#"{"tickRate":0}"#).unwrap();
    assert_eq!(
        bad.to_session_dto().unwrap_err().to_string(),
        "tickRate must be positive: 0"
    );
}

#[test]
fn session_type_spellings() {
    for (value, name) in [
        (SessionType::Pvp, "PVP"),
        (SessionType::Practice, "Practice"),
        (SessionType::Pve, "PVE"),
        (SessionType::Playground, "Playground"),
    ] {
        assert_eq!(
            serde_json::to_string(&value).unwrap(),
            format!("\"{name}\"")
        );
    }
}

#[test]
fn session_ready_response_fixture() {
    let text = include_str!("fixtures/session-ready-response.json");
    let response = SessionReadyResponse {
        attempt_id: Some("attempt-1".into()),
        session_id: Some("session-1".into()),
        ready: true,
        server_url: Some("http://localhost:7777".into()),
        web_socket_url: Some("http://localhost:7777/ws".into()),
        instance_id: Some("00000000-0000-0000-0000-000000000001".into()),
        map_type: Some(GameMap::Grassland),
    };
    assert_eq!(
        parse(&serde_json::to_string(&response).unwrap()),
        parse(text)
    );
    assert_eq!(
        serde_json::from_str::<SessionReadyResponse>(text).unwrap(),
        response
    );
    // Field order as Jackson emits a record.
    assert_eq!(
        serde_json::to_string(&response).unwrap(),
        r#"{"attemptId":"attempt-1","sessionId":"session-1","ready":true,"serverUrl":"http://localhost:7777","webSocketUrl":"http://localhost:7777/ws","instanceId":"00000000-0000-0000-0000-000000000001","mapType":"GRASSLAND"}"#
    );
}

#[test]
fn session_ready_response_without_session_has_null_map() {
    let response = SessionReadyResponse {
        attempt_id: Some("a".into()),
        session_id: Some("s".into()),
        ready: false,
        server_url: None,
        web_socket_url: None,
        instance_id: Some("i".into()),
        map_type: None,
    };
    assert_eq!(
        serde_json::to_string(&response).unwrap(),
        r#"{"attemptId":"a","sessionId":"s","ready":false,"serverUrl":null,"webSocketUrl":null,"instanceId":"i","mapType":null}"#
    );
}

#[test]
fn session_ended_notification_fixture() {
    let text = include_str!("fixtures/session-ended-notification.json");
    let dto = SessionEndedNotificationDto {
        instance_id: Some("00000000-0000-0000-0000-000000000001".into()),
    };
    assert_eq!(parse(&serde_json::to_string(&dto).unwrap()), parse(text));
    assert_eq!(
        serde_json::from_str::<SessionEndedNotificationDto>(text).unwrap(),
        dto
    );
}

#[test]
fn room_info_and_list() {
    let room = RoomInfoDto {
        session_id: Some("s1".into()),
        left_user_id: Some(1),
        right_user_id: Some(2),
        server_url: Some("http://h:7777".into()),
        created_at: Some("2026-10-19T01:02:03.123456Z".into()),
        map_type: Some(GameMap::River),
        lockstep_simulation_version: None,
    };
    let json = r#"{"sessionId":"s1","leftUserId":1,"rightUserId":2,"serverUrl":"http://h:7777","createdAt":"2026-10-19T01:02:03.123456Z","mapType":"RIVER"}"#;
    assert_eq!(serde_json::to_string(&room).unwrap(), json);
    let mut lockstep = room.clone();
    lockstep.lockstep_simulation_version = Some("lockstep-v1".into());
    let value = serde_json::to_value(&lockstep).unwrap();
    assert_eq!(value["lockstepSimulationVersion"], "lockstep-v1");
    assert_eq!(
        serde_json::from_value::<RoomInfoDto>(value).unwrap(),
        lockstep
    );
    let list = RoomListDto { rooms: vec![room] };
    assert_eq!(
        serde_json::to_string(&list).unwrap(),
        format!(r#"{{"rooms":[{json}]}}"#)
    );
    assert_eq!(
        serde_json::from_str::<RoomListDto>(&format!(r#"{{"rooms":[{json}]}}"#)).unwrap(),
        list
    );
}

#[test]
fn small_response_bodies() {
    assert_eq!(
        serde_json::to_string(&SimpleBooleanDto { value: true }).unwrap(),
        r#"{"value":true}"#
    );
    assert_eq!(
        serde_json::to_string(&SessionLengthDto { length: 3 }).unwrap(),
        r#"{"length":3}"#
    );
}

#[test]
fn server_enums() {
    assert_eq!(
        serde_json::to_string(&ServerState::Draining).unwrap(),
        r#""DRAINING""#
    );
    assert_eq!(
        serde_json::to_string(&ServerType::Game).unwrap(),
        r#""GAME""#
    );
    assert_eq!(
        serde_json::from_str::<ServerType>(r#""ADMIN""#).unwrap(),
        ServerType::Admin
    );
}

#[test]
fn debug_dtos() {
    let spawn: DebugSpawnPrefabRequestDto = serde_json::from_str(
        r#"{"sessionId":"s","master":"RightPlayer","prefabId":"FireShot","position":{"x":1.0,"y":0.0,"z":2.0}}"#,
    )
    .unwrap();
    assert_eq!(spawn.master, Some(Master::RightPlayer));
    assert_eq!(
        spawn.position,
        Some(Vector3 {
            x: 1.0,
            y: 0.0,
            z: 2.0
        })
    );
    assert_eq!(
        serde_json::to_string(&DebugActionResponseDto {
            success: true,
            message: Some("ok".into())
        })
        .unwrap(),
        r#"{"success":true,"message":"ok"}"#
    );
    assert_eq!(
        serde_json::to_string(&DebugGameResponseDto {
            session_id: Some("s".into()),
            map_type: Some(GameMap::Gate)
        })
        .unwrap(),
        r#"{"sessionId":"s","mapType":"GATE"}"#
    );
}

#[test]
fn playground_dtos() {
    assert_eq!(
        serde_json::to_string(&PlaygroundReply {
            success: true,
            message: Some("done".into()),
            left_immune: false,
            right_immune: true
        })
        .unwrap(),
        r#"{"success":true,"message":"done","leftImmune":false,"rightImmune":true}"#
    );
    assert_eq!(
        serde_json::to_string(&PlaygroundInfo {
            session_id: Some("p1".into()),
            server: Some("http://h".into()),
            web_socket_url: Some("http://h/ws".into()),
            owner_id: 9,
            expires_at: Some("2026-10-19T02:00:00Z".into()),
        })
        .unwrap(),
        r#"{"sessionId":"p1","server":"http://h","webSocketUrl":"http://h/ws","ownerId":9,"expiresAt":"2026-10-19T02:00:00Z"}"#
    );
    let cast: Cast = serde_json::from_str(r#"{"magicId":34,"master":"LeftPlayer"}"#).unwrap();
    assert_eq!(
        (cast.magic_id, cast.master, cast.position),
        (34, Some(Master::LeftPlayer), None)
    );
}

#[test]
fn bot_persona_dtos() {
    let request: BotPersonaRequestDto = serde_json::from_str(
        r#"{"userId":7,"name":"Rook","tier":"ELITE","thinkingTimeMs":800,"reactionIntervalFrames":6,"counterAggression":0.5,"temperament":"SMUG"}"#,
    )
    .unwrap();
    assert_eq!(request.tier, Some(BotTier::Elite));
    assert_eq!(request.enabled, None);
    assert_eq!(request.temperament, Some(BotTemperament::Smug));
    let response = BotPersonaResponseDto {
        user_id: 7,
        name: Some("Rook".into()),
        tier: Some(BotTier::Hospitality),
        thinking_time_ms: 800,
        reaction_interval_frames: 6,
        counter_aggression: 0.5,
        enabled: true,
        hospitality: false,
        temperament: Some(BotTemperament::Warm),
        brain_type: BotBrainType::Rule,
        llm_model: None,
    };
    assert_eq!(
        serde_json::to_string(&response).unwrap(),
        r#"{"userId":7,"name":"Rook","tier":"HOSPITALITY","thinkingTimeMs":800,"reactionIntervalFrames":6,"counterAggression":0.5,"enabled":true,"hospitality":false,"temperament":"WARM","brainType":"RULE","llmModel":null}"#
    );
    assert_eq!(request.brain_type, None);
    assert_eq!(request.llm_model, None);

    let with_brain: BotPersonaRequestDto = serde_json::from_str(
        r#"{"userId":7,"name":"Rook","tier":"ELITE","brainType":"OPENROUTER","llmModel":"jev-pro"}"#,
    )
    .unwrap();
    assert_eq!(with_brain.brain_type, Some(BotBrainType::Openrouter));
    assert_eq!(with_brain.llm_model.as_deref(), Some("jev-pro"));
    let json = serde_json::to_string(&BotPersonaResponseDto {
        brain_type: BotBrainType::Jev,
        llm_model: Some("m".into()),
        ..response
    })
    .unwrap();
    assert!(json.ends_with(r#""brainType":"JEV","llmModel":"m"}"#));
}

#[test]
fn preview_catalog() {
    let catalog = PreviewCatalog {
        status: Some("ready".into()),
        revision: Some("abc".into()),
        magics: Some(vec![Entry {
            name: Some("FireShot".into()),
            hash: Some("h".into()),
            bytes: 12,
            available: true,
        }]),
    };
    let json = r#"{"status":"ready","revision":"abc","magics":[{"name":"FireShot","hash":"h","bytes":12,"available":true}]}"#;
    assert_eq!(serde_json::to_string(&catalog).unwrap(), json);
    assert_eq!(
        serde_json::from_str::<PreviewCatalog>(json).unwrap(),
        catalog
    );
}
