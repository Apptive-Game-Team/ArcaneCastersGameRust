//! A whole match on its own thread: the server's path through the loop. The session thread builds
//! the context and the loop, other threads only queue actions, frames go out through the sink,
//! and the match ends one second after a result with the result message and `onTerminated`.

use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::magic::implement::build::AbstractSummonMagic;
use ac_sim::game::domain::magic::magic::BoundMagic;
use ac_sim::game::domain::object::prefab::{PrefabProvider, PrefabType};
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::domain::parameters::{MapParameterSource, Parameters};
use ac_sim::game::domain::session_object::{FrameSink, SessionConfig, SessionObject};
use ac_sim::game::dto::Master;
use ac_sim::game::dto::frame_message::FrameMessage;
use ac_sim::game::dto::input::magic_use_request_dto::MagicUseRequestDto;
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::game_loop::{GameLoop, GameLoopHandle, spawn_loop_thread};
use ac_sim::game::service::magic_input_handler::MagicLookup;
use ac_sim::game::service::session_hooks::NoSessionHooks;
use ac_sim::game::service::word_online_loop::{NoBotSystem, PvpLoopHooks, WordOnlineLoop};

const TOWER_ID: i64 = 34;

#[derive(Default)]
struct Sink {
    sent: Mutex<Vec<(String, serde_json::Value)>>,
}

impl Sink {
    fn types_sent_to(&self, destination: &str) -> Vec<String> {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|(to, _)| to == destination)
            .map(|(_, payload)| payload["type"].as_str().unwrap_or_default().to_string())
            .collect()
    }
}

impl FrameSink for Sink {
    fn convert_and_send(&self, destination: &str, message: FrameMessage<'_>) {
        self.sent.lock().unwrap().push((
            destination.to_string(),
            serde_json::to_value(message).unwrap(),
        ));
    }
}

struct Magics;

impl MagicLookup for Magics {
    fn parse_magic(
        &self,
        _user_id: i64,
        magic_id: i64,
        _owned_magic_ids: &std::collections::HashSet<i64>,
    ) -> Option<Arc<BoundMagic>> {
        self.get_magic(magic_id)
    }

    fn get_magic(&self, magic_id: i64) -> Option<Arc<BoundMagic>> {
        (magic_id == TOWER_ID).then(|| {
            Arc::new(BoundMagic::new(
                TOWER_ID,
                "tower",
                ElementType::Rock,
                Arc::new(AbstractSummonMagic::new(PrefabType::GroundTower)),
            ))
        })
    }
}

#[test]
fn a_match_runs_on_its_own_thread_and_ends_after_the_grace_second() {
    let sink = Arc::new(Sink::default());
    let session = SessionObject::new(SessionConfig::new("session-1", 11, 22), sink.clone());
    let handle = GameLoopHandle::new();
    let (terminated_tx, terminated_rx) = mpsc::channel();

    let thread_session = session.clone();
    let thread_handle = handle.clone();
    let thread = spawn_loop_thread("game-loop-session-1".into(), handle.clone(), move || {
        let source = MapParameterSource::new()
            .with("tower", "mana_cost", 3.0)
            .with("tower", "range", 20.0);
        let context = GameContext::for_test_with(
            Parameters::new(Arc::new(source)),
            // Bare prefabs except the terrain: this test is about the loop, not the initializers,
            // and the real ones need parameter rows it does not supply.
            Arc::new(terrain_only_prefabs()),
        );
        context.set_tick_rate(60).unwrap();
        context.set_magic_parser(Arc::new(Magics));
        let mut word_online_loop = WordOnlineLoop::standard(
            GameLoop::new(thread_handle, context, Rc::new(NoSessionHooks)),
            Box::new(NoBotSystem),
            Box::new(PvpLoopHooks),
        );
        word_online_loop.init(
            thread_session,
            Some(Box::new(move || terminated_tx.send(()).unwrap())),
        );
        Box::new(word_online_loop)
    })
    .unwrap();

    assert!(handle.await_start(Duration::from_secs(5)));
    assert!(session.get_game_loop().unwrap().handle.is_running());

    // Players become active in frame 1's state-initial system, after that frame's queued actions
    // ran; a slow runner can drain the cast inside frame 1 and find no caster. Cast from frame 2.
    let loop_handle = session.get_game_loop().unwrap().handle.clone();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while loop_handle.get_frame_num() < 2 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }

    // the STOMP inbound thread's useMagic: queued, run on the loop thread, answered to the user
    let cast_session = session.clone();
    assert!(
        session.submit_action("useMagic", move |context: &GameContext| {
            {
                let mut player_data = context
                    .get_game_session_data()
                    .left_player_data
                    .borrow_mut();
                player_data.mana = 10;
                player_data.add_card(TOWER_ID);
            }
            let response = context.get_magic_input_handler().unwrap().handle_input(
                context,
                11,
                &MagicUseRequestDto {
                    r#type: Some("useMagic".into()),
                    magic_id: TOWER_ID,
                    id: 1,
                    position: Some(Vector3::new(5.0, 0.0, 5.0)),
                },
            );
            cast_session.send_frame_info(11, FrameMessage::MagicValid(&response));
        })
    );
    std::thread::sleep(Duration::from_millis(200));
    assert!(session.submit_action("surrender", |context: &GameContext| {
        context.set_loser(Master::RightPlayer)
    }));

    terminated_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the loop ends one second after the result");
    thread.join().unwrap();
    assert!(!handle.is_running());

    let left = sink.types_sent_to("/game/session-1/frameInfos/11");
    // A cast queued right after the first tick can be answered (magicValid) inside frame 1, before
    // that frame's sync goes out, so only the frame stream's order is fixed.
    let first_frame_message = left.iter().find(|t| *t == "sync" || *t == "frame");
    assert_eq!(first_frame_message.map(String::as_str), Some("sync"));
    assert!(left.iter().any(|t| t == "frame"));
    assert!(left.iter().any(|t| t == "magicValid"));
    assert_eq!(left.iter().filter(|t| *t == "result").count(), 1);
    let sent = sink.sent.lock().unwrap();
    let magic_valid = sent
        .iter()
        .find(|(_, payload)| payload["type"] == "magicValid")
        .unwrap();
    assert_eq!(magic_valid.1["resultCode"], "SUCCESS");
    let tower_created = sent.iter().any(|(_, payload)| {
        payload["objects"]["create"]
            .as_array()
            .is_some_and(|created| created.iter().any(|object| object["type"] == "GroundTower"))
    });
    assert!(tower_created);
    let result = sent
        .iter()
        .find(|(_, payload)| payload["type"] == "result")
        .unwrap();
    assert_eq!(result.1["leftPlayer"], "Win");
    drop(sent);
    // nobody watches, so nothing went to the spectator destination
    assert!(
        sink.types_sent_to("/game/session-1/frameInfos/0")
            .is_empty()
    );
}

fn terrain_only_prefabs() -> PrefabProvider {
    let mut provider = PrefabProvider::new();
    ac_sim::game::domain::object::prefab::implement::terrain::register(&mut provider);
    provider
}
