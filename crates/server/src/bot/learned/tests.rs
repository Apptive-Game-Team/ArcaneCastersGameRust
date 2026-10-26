use super::{observation, runtime::*};
use ac_sim::game::{
    domain::{
        magic::{
            element_type::ElementType,
            magic::{BoundMagic, Magic},
        },
        object::{prefab::prefab_type::PrefabType, vector3::Vector3},
        parameters::{MapParameterSource, Parameters},
        session_object::{FrameSink, SessionConfig, SessionObject},
    },
    dto::{Master, frame_message::FrameMessage},
    service::{game_context::GameContext, magic_input_handler::MagicLookup},
};
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

struct Sink;
impl FrameSink for Sink {
    fn convert_and_send(&self, _: &str, _: FrameMessage<'_>) {}
}
struct Spell;
impl Magic for Spell {
    fn run(&self, _: &GameContext, _: Master, _: Vector3) {}
}
struct Catalog(Vec<Arc<BoundMagic>>);
impl MagicLookup for Catalog {
    fn parse_magic(&self, _: i64, id: i64, _: &HashSet<i64>) -> Option<Arc<BoundMagic>> {
        self.get_magic(id)
    }
    fn get_magic(&self, id: i64) -> Option<Arc<BoundMagic>> {
        self.0.iter().find(|m| m.id == id).cloned()
    }
    fn get_all_magics(&self) -> Vec<Arc<BoundMagic>> {
        self.0.clone()
    }
}

pub(super) fn context() -> std::rc::Rc<GameContext> {
    let params = Parameters::new(Arc::new(
        MapParameterSource::new()
            .with("spell", "mana_cost", 3.)
            .with("spell", "range", 6.)
            .with("player", "max_mana", 100.)
            .with("player", "hp", 100.),
    ));
    let context = GameContext::for_test();
    let context = GameContext::for_test_with(params, context.prefab_provider().clone());
    context.set_magic_parser(Arc::new(Catalog(vec![Arc::new(BoundMagic::new(
        995,
        "spell",
        ElementType::None,
        Arc::new(Spell),
    ))])));
    context.init(SessionObject::new(
        SessionConfig::new("learned-test", -1, 2),
        Arc::new(Sink),
    ));
    for (side, x) in [(Master::LeftPlayer, 1.), (Master::RightPlayer, 17.)] {
        let player = context.spawn(side, PrefabType::Player, Vector3::new(x, 0., 5.));
        context.get_game_session_data().push_game_object(player);
        let mut data = context
            .get_game_session_data()
            .get_player_data(side)
            .unwrap()
            .borrow_mut();
        data.hp = 100;
        data.mana = 10;
        data.cards = vec![995];
    }
    context
}

pub(super) fn model() -> Model {
    Model {
        version: "test-v9".into(),
        checkpoint_sha256: "a".repeat(64),
        magic_names: vec!["spell".into()],
        grid_shape: [18, 10],
        protocol: PROTOCOL.into(),
    }
}

#[test]
fn observation_uses_current_ids_hides_enemy_hand_and_checks_mana_range() {
    let ctx = context();
    let (left, catalog) =
        observation::observe(&ctx, Master::LeftPlayer, &model().magic_names).unwrap();
    assert_eq!(catalog, json!([{"id":995,"name":"spell"}]));
    assert_eq!(left["magic_ids"], json!([995]));
    assert_eq!(left["mask"].as_array().unwrap().len(), 181);
    assert_eq!(left["mask"][6], true);
    assert_eq!(left["mask"][176], false);
    {
        let mut enemy = ctx.get_game_session_data().right_player_data.borrow_mut();
        enemy.mana = 999;
        enemy.cards = vec![123456];
    }
    let (mut changed, _) =
        observation::observe(&ctx, Master::LeftPlayer, &model().magic_names).unwrap();
    changed["policy_state"]["public"]["elapsed_seconds"] =
        left["policy_state"]["public"]["elapsed_seconds"].clone();
    assert_eq!(left, changed);
    ctx.get_game_session_data()
        .left_player_data
        .borrow_mut()
        .mana = 0;
    let (empty, _) = observation::observe(&ctx, Master::LeftPlayer, &model().magic_names).unwrap();
    assert!(
        empty["mask"].as_array().unwrap()[1..]
            .iter()
            .all(|v| v == false)
    );
    assert!(observation::observe(&ctx, Master::LeftPlayer, &["missing".into()]).is_err());
}

#[test]
fn right_side_is_mirrored_and_unsupported_hand_falls_back() {
    let ctx = context();
    let (left, _) = observation::observe(&ctx, Master::LeftPlayer, &model().magic_names).unwrap();
    let (right, _) = observation::observe(&ctx, Master::RightPlayer, &model().magic_names).unwrap();
    assert_eq!(left["mask"], right["mask"]);
    assert_eq!(left["candidates"][0]["x"], 0.);
    assert_eq!(right["candidates"][0]["x"], 18.);
    ctx.get_game_session_data()
        .left_player_data
        .borrow_mut()
        .cards
        .push(404);
    assert!(observation::observe(&ctx, Master::LeftPlayer, &model().magic_names).is_err());
}

#[test]
fn config_rejects_unknown_models_duplicate_names_and_human_ids() {
    let mut c = Configuration {
        models: vec![model()],
        assignments: HashMap::from([(-1, "test-v9".into())]),
    };
    assert!(c.validate().is_ok());
    c.assignments.insert(1, "test-v9".into());
    assert!(c.validate().is_err());
    c.assignments.remove(&1);
    c.assignments.insert(-1, "other".into());
    assert!(c.validate().is_err());
    c.assignments.clear();
    c.models[0].magic_names.push("spell".into());
    assert!(c.validate().is_err());
}
