//! A session service over the fakes, with the production loop factory.

#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ac_game_server::deck::service::deck_service::DeckService;
use ac_game_server::game::config::session_teardown_executor::SessionTeardownExecutor;
use ac_game_server::game::service::bot::bot_magic_catalog::ParsedBotMagicCatalog;
use ac_game_server::session::service::session_service::SessionService;
use ac_game_server::session::util::game_loop_factory::{
    GameLoopFactory, LoopSpec, SessionLoop, WordOnlineLoopFactory,
};
use ac_game_server::session::util::session_object_factory::SessionObjectFactory;
use ac_game_server::websocket::spectator_subscription_registry::SpectatorSubscriptionRegistry;
use ac_protocol::common::SessionType;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::config::game_map_properties::{GameMapProperties, Selection};
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::magic::parser::database_magic_parser::DatabaseMagicParser;
use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;
use ac_sim::game::domain::parameters::{MapParameterSource, Parameters};
use ac_sim::game::domain::session_object::FrameSink;
use ac_sim::game::dto::frame_message::FrameMessage;
use ac_sim::game::service::bot::bot_counter_evaluator::BotCounterEvaluator;
use ac_sim::game::service::bot::magic_metadata_service::MagicMetadataService;
use ac_sim::game::service::game_loop::GameLoopHandle;
use ac_sim::game::service::pve::pve_scenario_registry::PveScenarioRegistry;
use ac_sim::game::service::system::bot_agent_system::SynchronousBotThinkExecutor;

use super::fakes::{
    FakeGameStore, NoMagics, NoTags, OneScenario, RecordingLobby, match_parameters,
};

#[derive(Default)]
pub struct RecordingFrames {
    pub sent: Mutex<Vec<(String, serde_json::Value)>>,
}

impl RecordingFrames {
    pub fn of_type(&self, message_type: &str) -> Vec<(String, serde_json::Value)> {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, payload)| payload["type"] == message_type)
            .cloned()
            .collect()
    }
}

impl FrameSink for RecordingFrames {
    fn convert_and_send(&self, destination: &str, message: FrameMessage<'_>) {
        self.sent.lock().unwrap().push((
            destination.to_string(),
            serde_json::to_value(message).unwrap(),
        ));
    }
}

pub fn loop_factory(
    store: Arc<FakeGameStore>,
    parameters: MapParameterSource,
) -> WordOnlineLoopFactory {
    let parameters = Arc::new(parameters);
    let magic_parser = Arc::new(DatabaseMagicParser::new_unloaded(
        Arc::new(NoMagics),
        Arc::new(MagicRegistry::standard()),
    ));
    let tags = Arc::new(NoTags);
    WordOnlineLoopFactory {
        tick_rate: 20,
        store,
        parameters: parameters.clone(),
        prefab_provider: Arc::new(PrefabProvider::standard()),
        magic_parser: magic_parser.clone(),
        spectators: Arc::new(SpectatorSubscriptionRegistry::new()),
        bot_executor: Arc::new(SynchronousBotThinkExecutor),
        bot_magic_catalog: Arc::new(ParsedBotMagicCatalog::new(
            magic_parser,
            Parameters::new(parameters),
        )),
        counter_evaluator: Arc::new(BotCounterEvaluator::new(
            Arc::new(MagicMetadataService::new(tags.clone())),
            tags,
        )),
        bot_decision_source_factory: Arc::new(
            ac_game_server::bot::llm::bot_decision_source_factory::BotDecisionSourceFactory::rule_only(),
        ),
        pve_scenario_registry: PveScenarioRegistry::new(Arc::new(OneScenario)),
        playground: None,
    }
}

/// The loop is built against a handle nobody watches, so the session never reports a first tick.
pub struct NeverStartingFactory(pub WordOnlineLoopFactory);

impl GameLoopFactory for NeverStartingFactory {
    fn default_tick_rate(&self) -> i32 {
        self.0.default_tick_rate()
    }

    fn create(&self, mut spec: LoopSpec) -> Box<dyn SessionLoop> {
        spec.handle = GameLoopHandle::new();
        let body = self.0.create(spec);
        body.game_loop().handle().close();
        body
    }
}

pub struct Fixture {
    pub service: Arc<SessionService>,
    pub executor: Arc<SessionTeardownExecutor>,
    pub store: Arc<FakeGameStore>,
    pub lobby: Arc<RecordingLobby>,
    pub frames: Arc<RecordingFrames>,
}

pub fn fixture() -> Fixture {
    let store = FakeGameStore::new();
    fixture_with(
        store.clone(),
        Arc::new(loop_factory(store, match_parameters(180_000.0))),
    )
}

pub fn fixture_with(store: Arc<FakeGameStore>, factory: Arc<dyn GameLoopFactory>) -> Fixture {
    fixture_with_executor(store, factory, SessionTeardownExecutor::new())
}

/// A fixture whose match end writes wait in a queue until `executor.run_queued()`.
pub fn queued_fixture() -> Fixture {
    let store = FakeGameStore::new();
    fixture_with_executor(
        store.clone(),
        Arc::new(loop_factory(store, match_parameters(180_000.0))),
        SessionTeardownExecutor::queued(),
    )
}

pub fn fixture_with_executor(
    store: Arc<FakeGameStore>,
    factory: Arc<dyn GameLoopFactory>,
    executor: Arc<SessionTeardownExecutor>,
) -> Fixture {
    let lobby = Arc::new(RecordingLobby::default());
    *lobby.calls_store.lock().unwrap() = Some(store.clone());
    let frames = Arc::new(RecordingFrames::default());
    let session_object_factory = SessionObjectFactory::new(
        frames.clone(),
        DeckService::new(store.clone()),
        Arc::new(NoMagics),
        store.clone(),
        GameMapProperties {
            selection: Selection::River,
        },
        Arc::new(OneScenario),
    );
    let service = SessionService::new(
        session_object_factory,
        factory,
        store.clone(),
        lobby.clone(),
    )
    .with_start_timeout(Duration::from_millis(300))
    .with_teardown_executor(executor.clone());
    Fixture {
        service,
        executor,
        store,
        lobby,
        frames,
    }
}

pub fn pvp(session_id: &str) -> SessionDto {
    session(session_id, 1, 2, Some(SessionType::Pvp), None)
}

pub fn session(
    session_id: &str,
    uid1: i64,
    uid2: i64,
    session_type: Option<SessionType>,
    scenario_id: Option<i64>,
) -> SessionDto {
    SessionDto {
        session_id: Some(session_id.to_string()),
        uid1: Some(uid1),
        uid2: Some(uid2),
        session_type,
        scenario_id,
        left_deck_card_ids: None,
        right_deck_card_ids: None,
        tick_rate: None,
        start_protocol_version: None,
    }
}

pub fn wait_until(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    condition()
}
