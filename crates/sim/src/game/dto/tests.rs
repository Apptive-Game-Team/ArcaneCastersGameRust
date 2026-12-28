//! Wire-format tests. Expected strings are what Jackson emits for the Java classes.

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::bot::bot_thought_info_dto::BotThoughtInfoDto;
use super::card_info_dto::CardInfoDto;
use super::frame::created_object_dto::CreatedObjectDto;
use super::frame::emote_frame_dto::EmoteFrameDto;
use super::frame::frame_info_dto::FrameInfoDto;
use super::frame::game_event_dto::GameEventDto;
use super::frame::gauge_category::GaugeCategory;
use super::frame::gauge_dto::GaugeDto;
use super::frame::objects_info_dto::ObjectsInfoDto;
use super::frame::projectile::position_projectile_target::PositionProjectileTarget;
use super::frame::projectile::projectile_dto::ProjectileDto;
use super::frame::projectile::projectile_target::ProjectileTarget;
use super::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;
use super::frame::snapshot_object_dto::SnapshotObjectDto;
use super::frame::snapshot_response_dto::SnapshotResponseDto;
use super::input::input_request_dto::InputRequestDto;
use super::input::input_response_dto::InputResponseDto;
use super::input::input_result_code::InputResultCode;
use super::magic_info_dto::MagicInfoDto;
use super::pve::pve_objective_dto::{PveObjectiveDto, PveWinCondition};
use super::pve::pve_script_event_dto::PveScriptEventDto;
use super::result::result_dto::ResultDto;
use super::result::result_mmr_dto::ResultMmrDto;
use super::result::result_type::ResultType;
use super::updated_object_dto::UpdatedObjectDto;
use super::{Effect, Emote, Master, Status};
use crate::game::domain::debug::{Gizmo, GizmoCategory};
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;

fn assert_wire<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(
    value: &T,
    json: &str,
) {
    assert_eq!(serde_json::to_string(value).unwrap(), json);
    assert_eq!(&serde_json::from_str::<T>(json).unwrap(), value);
}

fn updated() -> UpdatedObjectDto {
    UpdatedObjectDto {
        id: 4,
        carrier_id: None,
        facing_x: None,
        status: Status::Move,
        effects: vec![Effect::Burn],
        master: Master::LeftPlayer,
        position: Vector3::new(1.5, 0.0, -2.25),
        gauges: vec![GaugeDto {
            value: 7.5,
            max_value: 10.0,
            category: GaugeCategory::Hp,
        }],
    }
}

fn objects() -> ObjectsInfoDto {
    ObjectsInfoDto {
        create: vec![CreatedObjectDto {
            r#type: PrefabType::FireShot,
            id: 3,
            position: Vector3::new(5.0, 0.0, 6.0),
            master: Master::RightPlayer,
            gizmos: vec![Gizmo::circle(
                Vector3::default(),
                0.5,
                GizmoCategory::Collider,
            )],
        }],
        update: vec![updated()],
        projectile: vec![ProjectileDto {
            r#type: "Beam".into(),
            start: ProjectileTarget::Reference(ReferenceProjectileTarget { id: 2 }),
            end: ProjectileTarget::Position(PositionProjectileTarget {
                x: 1.0,
                y: 0.0,
                z: 2.0,
            }),
            duration: 0.25,
            width: 0.0,
        }],
    }
}

const OBJECTS_JSON: &str = concat!(
    r#"{"create":[{"id":3,"type":"FireShot","position":{"x":5.0,"y":0.0,"z":6.0},"master":"RightPlayer","#,
    r#""gizmos":[{"relativePosition":{"x":0.0,"y":0.0,"z":0.0},"radius":0.5,"boxSize":null,"type":"Circle","category":"Collider"}]}],"#,
    r#""update":[{"id":4,"status":"Move","effects":["Burn"],"master":"LeftPlayer","position":{"x":1.5,"y":0.0,"z":-2.25},"#,
    r#""gauges":[{"value":7.5,"maxValue":10.0,"category":"HP"}]}],"#,
    r#""projectile":[{"type":"Beam","start":{"targetType":"reference","id":2},"end":{"targetType":"position","x":1.0,"y":0.0,"z":2.0},"duration":0.25,"width":0.0}]}"#
);

#[test]
fn objects_info() {
    assert_wire(&objects(), OBJECTS_JSON);
}

#[test]
fn empty_objects_info() {
    assert_wire(
        &ObjectsInfoDto::default(),
        r#"{"create":[],"update":[],"projectile":[]}"#,
    );
}

#[test]
fn frame() {
    let mut frame = FrameInfoDto::new(
        30,
        CardInfoDto::new(vec![34]),
        objects(),
        100,
        80,
        vec![GameEventDto::hit(7, 12)],
    );
    frame.updated_mana = 5;
    let json = format!(
        r#"{{"type":"frame","remainingTime":30,"updatedMana":5,"leftPlayerHp":100,"rightPlayerHp":80,"cards":{{"added":[34]}},"objects":{OBJECTS_JSON},"events":[{{"type":"hit","actorId":7,"targetId":12}}]}}"#
    );
    assert_wire(&frame, &json);
}

#[test]
fn bubble_pop_identifies_the_shielded_object() {
    assert_wire(
        &GameEventDto::bubble_pop(7),
        r#"{"type":"bubblePop","actorId":7,"targetId":0}"#,
    );
}

#[test]
fn broadcast_frame_has_no_cards_and_no_mana() {
    let frame = FrameInfoDto::create_broadcast_dto(
        9,
        ObjectsInfoDto::default(),
        1,
        2,
        vec![GameEventDto::shock(3)],
    );
    assert_wire(
        &frame,
        r#"{"type":"frame","remainingTime":9,"updatedMana":0,"leftPlayerHp":1,"rightPlayerHp":2,"cards":{"added":[]},"objects":{"create":[],"update":[],"projectile":[]},"events":[{"type":"shock","actorId":3,"targetId":0}]}"#,
    );
}

#[test]
fn sync() {
    let frame = FrameInfoDto::new(
        30,
        CardInfoDto::default(),
        objects(),
        100,
        80,
        vec![GameEventDto::hit(7, 12)],
    );
    let snapshot = SnapshotResponseDto {
        frame: 10,
        objects: vec![SnapshotObjectDto {
            carrier_id: None,
            facing_x: None,
            id: 1,
            prefab: "FireShot".into(),
            x: 1.0,
            y: 0.0,
            z: 2.0,
            master: "None".into(),
            status: Status::Idle,
            effects: vec![],
            gizmos: vec![],
            gauges: vec![GaugeDto {
                value: 1.0,
                max_value: 2.0,
                category: GaugeCategory::Ttl,
            }],
        }],
        my_cards: vec![34, 35],
    };
    let sync = frame.to_sync_dto(snapshot, 60);
    let json = concat!(
        r#"{"type":"sync","remainingTime":30,"updatedMana":0,"leftPlayerHp":100,"rightPlayerHp":80,"#,
        r#""snapshotResponseDto":{"frame":10,"objects":[{"id":1,"prefab":"FireShot","x":1.0,"y":0.0,"z":2.0,"master":"None","status":"Idle","effects":[],"gizmos":[],"gauges":[{"value":1.0,"maxValue":2.0,"category":"TTL"}]}],"myCards":[34,35]},"#,
        r#""projectileDtos":[{"type":"Beam","start":{"targetType":"reference","id":2},"end":{"targetType":"position","x":1.0,"y":0.0,"z":2.0},"duration":0.25,"width":0.0}],"#,
        r#""events":[{"type":"hit","actorId":7,"targetId":12}],"tickRate":60}"#
    );
    assert_wire(&sync, json);
}

#[test]
fn box_gizmo_keeps_box_size() {
    let gizmo = Gizmo::box_(
        Vector3::new(0.0, 0.0, 1.0),
        Vector3::new(2.0, 1.0, 2.0),
        GizmoCategory::SpawnArea,
    );
    assert_wire(
        &gizmo,
        r#"{"relativePosition":{"x":0.0,"y":0.0,"z":1.0},"radius":0.0,"boxSize":{"x":2.0,"y":1.0,"z":2.0},"type":"Box","category":"SpawnArea"}"#,
    );
}

#[test]
fn magic_valid() {
    let ok = InputResponseDto::new(true, InputResultCode::Success, 4, 7, 34);
    assert_wire(
        &ok,
        r#"{"type":"magicValid","message":"magic use is valid","valid":true,"resultCode":"SUCCESS","updatedMana":4,"id":7,"magicId":34}"#,
    );
    let bad = InputResponseDto::new(false, InputResultCode::FailInsufficientMana, 0, 7, 34);
    assert_wire(
        &bad,
        r#"{"type":"magicValid","message":"magic use is not valid","valid":false,"resultCode":"FAIL_INSUFFICIENT_MANA","updatedMana":0,"id":7,"magicId":34}"#,
    );
}

#[test]
fn result_codes_spellings() {
    for (code, name) in [
        (InputResultCode::FailLackOfCard, "FAIL_LACK_OF_CARD"),
        (InputResultCode::FailInvalidPlace, "FAIL_INVALID_PLACE"),
        (InputResultCode::FailInvalidMagic, "FAIL_INVALID_MAGIC"),
        (InputResultCode::FailGameEnded, "FAIL_GAME_ENDED"),
    ] {
        assert_eq!(serde_json::to_string(&code).unwrap(), format!("\"{name}\""));
    }
}

#[test]
fn result() {
    let dto = ResultDto::new(
        ResultType::Win,
        ResultType::Lose,
        ResultMmrDto {
            last_left_mmr: 1000,
            last_right_mmr: 990,
            new_left_mmr: 1010,
            new_right_mmr: 980,
        },
    );
    assert_wire(
        &dto,
        r#"{"type":"result","leftPlayer":"Win","rightPlayer":"Lose","lastLeftPlayerMmr":1000,"lastRightPlayerMmr":990,"newLeftPlayerMmr":1010,"newRightPlayerMmr":980}"#,
    );
}

#[test]
fn emote() {
    assert_wire(
        &EmoteFrameDto::new(Master::LeftPlayer, Emote::Surprised),
        r#"{"type":"emote","side":"LeftPlayer","emote":"Surprised"}"#,
    );
    assert_eq!(Emote::from_name("Taunt"), Some(Emote::Taunt));
    assert_eq!(Emote::from_name("taunt"), None);
}

#[test]
fn bot_thought() {
    let dto = BotThoughtInfoDto::new(
        Master::RightPlayer,
        "combo.mob-cluster".into(),
        "Explosion targets three mobs.".into(),
        vec![34],
        Vector3::new(5.0, 0.0, 6.0),
    );
    assert_wire(
        &dto,
        r#"{"type":"botThought","botSide":"RightPlayer","ruleId":"combo.mob-cluster","reason":"Explosion targets three mobs.","cards":[34],"target":{"x":5.0,"y":0.0,"z":6.0}}"#,
    );
}

#[test]
fn pve_objective() {
    let dto = PveObjectiveDto::new(PveWinCondition::Survive, 120, 90, 0, 0);
    assert_wire(
        &dto,
        r#"{"type":"pveObjective","winCondition":"Survive","surviveSeconds":120,"remainingSeconds":90,"objectivesTotal":0,"objectivesRemaining":0}"#,
    );
}

#[test]
fn pve_script_event_has_no_type() {
    let dto = PveScriptEventDto {
        key: "intro".into(),
        speaker_object_id: 2,
        lines: vec!["Hello".into()],
        seq: 1,
    };
    assert_wire(
        &dto,
        r#"{"key":"intro","speakerObjectId":2,"lines":["Hello"],"seq":1}"#,
    );
}

#[test]
fn magic_info() {
    let dto = MagicInfoDto {
        id: Some(34),
        name: Some("Fire Shot".into()),
        element: Some(ElementType::Fire),
    };
    assert_wire(&dto, r#"{"id":34,"name":"Fire Shot","element":"FIRE"}"#);
}

#[test]
fn float_formatting_matches_jackson_for_ordinary_values() {
    // Both print the shortest decimal that round-trips, with ".0" for whole numbers. They differ
    // only below 1e-3 and from 1e7 up: Java writes 1.0E-5, serde_json writes 0.00001. Both parse
    // to the same number, and the client reads either.
    let v = Vector3::new(0.1, 100.0, 1.0e-5);
    assert_eq!(
        serde_json::to_string(&v).unwrap(),
        r#"{"x":0.1,"y":100.0,"z":0.00001}"#
    );
    let java: Vector3 = serde_json::from_str(r#"{"x":0.1,"y":100.0,"z":1.0E-5}"#).unwrap();
    assert_eq!(java, v);
}

#[test]
fn input_use_magic() {
    let request: InputRequestDto = serde_json::from_str(
        r#"{ "type": "useMagic", "magicId": 34, "id": 7, "position": { "x": 9.0, "y": 0.0, "z": 5.0 } }"#,
    )
    .unwrap();
    let magic_use = request.to_magic_use().unwrap();
    assert_eq!(magic_use.magic_id, 34);
    assert_eq!(magic_use.id, 7);
    assert_eq!(magic_use.position, Some(Vector3::new(9.0, 0.0, 5.0)));
    assert!(request.to_emote().is_err());
}

#[test]
fn input_card_aim_and_retired_types() {
    let select: InputRequestDto =
        serde_json::from_str(r#"{ "type": "selectCard", "magicId": 34, "id": 7 }"#).unwrap();
    let aim = select.to_card_aim().unwrap();
    assert_eq!(
        (aim.r#type.as_str(), aim.magic_id, aim.id),
        ("selectCard", 34, 7)
    );
    let unselect: InputRequestDto =
        serde_json::from_str(r#"{ "type": "unselectCard", "magicId": 34, "id": 7 }"#).unwrap();
    assert_eq!(unselect.to_card_aim().unwrap().r#type, "unselectCard");
    for retired in ["toggleCard", "cancelCard"] {
        let request: InputRequestDto =
            serde_json::from_str(&format!(r#"{{"type":"{retired}","magicId":34,"id":7}}"#))
                .unwrap();
        assert!(request.to_card_aim().is_err());
    }
}

#[test]
fn input_tolerates_unknown_missing_and_null_fields() {
    let request: InputRequestDto = serde_json::from_str(
        r#"{"type":"pveSync","lastEventSeq":null,"extra":{"a":1},"magicId":null}"#,
    )
    .unwrap();
    assert_eq!(request.to_pve_sync().unwrap().last_event_seq, 0);
    let emote: InputRequestDto = serde_json::from_str(r#"{"type":"emote","emote":"Cry"}"#).unwrap();
    assert_eq!(emote.to_emote().unwrap().emote.as_deref(), Some("Cry"));
    let empty: InputRequestDto = serde_json::from_str("{}").unwrap();
    assert!(empty.to_pve_sync().is_err());
}
