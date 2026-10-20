//! Port of `J/session/util/GameLoopFactory.java`, with the prototype-bean wiring Spring does for
//! `WordOnlineLoop`, `PveLoop` and their `GameContext`.
//!
//! The context is `!Send`, so a loop is built on the session's own thread: the session service
//! spawns the thread and calls [`GameLoopFactory::create`] there.

use std::rc::Rc;
use std::sync::Arc;

use ac_sim::game::domain::bot::bot_action::BotInputHandlerService;
use ac_sim::game::domain::bot::bot_clock::SystemMillisClock;
use ac_sim::game::domain::bot::bot_magic::BotMagicCatalog;
use ac_sim::game::domain::game_session_data::GameSessionData;
use ac_sim::game::domain::magic::parser::database_magic_parser::DatabaseMagicParser;
use ac_sim::game::domain::object::component::mob::mob::Mob;
use ac_sim::game::domain::object::component::mob::pve_scenario_components_impl::PveScenarioComponentsImpl;
use ac_sim::game::domain::object::prefab::implement::pve::simple_pve_boss_initializer::{
    BossMagicParserService, DatabaseBossMagicParser,
};
use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;
use ac_sim::game::domain::parameters::{ParameterSource, Parameters};
use ac_sim::game::domain::player_data::PlayerData;
use ac_sim::game::domain::session_object::{SessionObject, SpectatorSubscriptionRegistry};
use ac_sim::game::domain::session_type::SessionType;
use ac_sim::game::service::bot::bot_counter_evaluator::BotCounterScorer;
use ac_sim::game::service::card_select_visualizer::StatusCardSelectEffects;
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::service::game_loop::{GameLoop, GameLoopBody, GameLoopHandle, OnTerminated};
use ac_sim::game::service::game_timer::{GameTimer, SystemClock};
use ac_sim::game::service::mana_charger::ManaCharger;
use ac_sim::game::service::pve::pve_scenario_registry::PveScenarioRegistry;
use ac_sim::game::service::pve_loop::{OnResultDecided, PveLoop};
use ac_sim::game::service::system::bot_agent_system::{
    BotAgentSlots, BotAgentSystem, BotThinkExecutor, SharedMobHpReader,
};
use ac_sim::game::service::system::component_update_system::ComponentUpdateSystem;
use ac_sim::game::service::system::fever_time_system::FeverTimeSystem;
use ac_sim::game::service::system::game_action_system::GameActionSystem;
use ac_sim::game::service::system::game_object_add_remote_system::GameObjectAddRemoteSystem;
use ac_sim::game::service::system::game_object_state_initial_system::GameObjectStateInitialSystem;
use ac_sim::game::service::system::game_system::GameSystem;
use ac_sim::game::service::system::physic_system::PhysicSystem;
use ac_sim::game::service::system::sync_frame_data_system::SyncFrameDataSystem;
use ac_sim::game::service::word_online_loop::{
    PvpLoopHooks, WordOnlineLoop, WordOnlineLoopHooks, WordOnlineSystems,
};

use crate::bot::llm::bot_decision_source_factory::BotDecisionSourceFactory;
use crate::game::service::bot::bot_control::{
    BotPresence, ContextBotInputHandler, SessionBotControl,
};
use crate::game::service::end_persistence::EndPersistence;
use crate::game::service::session_hooks::DatabaseSessionHooks;
use crate::playground::playground_loop::PlaygroundLoops;
use crate::statistic::aspect::frame_interval_aspect::FrameIntervalRecorder;
use crate::statistic::aspect::update_time_aspect::TimedSystem;
use crate::statistic::service::statistic_service::StatisticRecorder;
use crate::store::GameStore;

/// A loop the session service can start: Java's `GameLoop.init` on top of the frame body.
pub trait SessionLoop: GameLoopBody {
    fn init(&mut self, session_object: Arc<SessionObject>, on_terminated: Option<OnTerminated>);
}

impl SessionLoop for WordOnlineLoop {
    fn init(&mut self, session_object: Arc<SessionObject>, on_terminated: Option<OnTerminated>) {
        WordOnlineLoop::init(self, session_object, on_terminated);
    }
}

/// What one session's loop is built from.
pub struct LoopSpec {
    pub handle: Arc<GameLoopHandle>,
    pub session_object: Arc<SessionObject>,
    /// The session's own tick rate, already validated; `None` runs at `game.tick-rate`.
    pub tick_rate: Option<i32>,
    pub statistics: Arc<StatisticRecorder>,
    pub bot_presence: Arc<BotPresence>,
    /// Where `handle_game_end` hands the writes that follow the result broadcast.
    pub end_persistence: Arc<EndPersistence>,
    /// Called by a PVE loop when the result is decided, before it is broadcast.
    pub on_result_decided: OnResultDecided,
}

pub trait GameLoopFactory: Send + Sync {
    /// The configured tick rate, which a session without its own runs at.
    fn default_tick_rate(&self) -> i32;

    /// Builds the loop on the calling (loop) thread. A setup failure panics, as Java's bean
    /// creation throws; the caller turns it into a failed session creation.
    fn create(&self, spec: LoopSpec) -> Box<dyn SessionLoop>;
}

/// Everything shared by every session's loop.
#[derive(Clone)]
pub struct WordOnlineLoopFactory {
    pub tick_rate: i32,
    pub store: Arc<dyn GameStore>,
    pub parameters: Arc<dyn ParameterSource>,
    pub prefab_provider: Arc<PrefabProvider>,
    pub magic_parser: Arc<DatabaseMagicParser>,
    pub spectators: Arc<dyn SpectatorSubscriptionRegistry>,
    pub bot_executor: Arc<dyn BotThinkExecutor>,
    pub bot_magic_catalog: Arc<dyn BotMagicCatalog>,
    pub counter_evaluator: Arc<dyn BotCounterScorer>,
    /// Picks each bot's decision source from its persona's brain type.
    pub bot_decision_source_factory: Arc<BotDecisionSourceFactory>,
    pub pve_scenario_registry: PveScenarioRegistry,
    /// The playground loops when `playground.enabled`; a Playground session needs them.
    pub playground: Option<Arc<PlaygroundLoops>>,
}

impl WordOnlineLoopFactory {
    fn new_context(&self, spec: &LoopSpec) -> Rc<GameContext> {
        let parameters = Parameters::new(self.parameters.clone());
        let session_data = GameSessionData::new(
            PlayerData::new(ManaCharger::new(&parameters)),
            PlayerData::new(ManaCharger::new(&parameters)),
        );
        let game_timer = GameTimer::new(&parameters, Rc::new(SystemClock));
        let game_context = GameContext::new(
            parameters,
            session_data,
            game_timer,
            self.prefab_provider.clone(),
        );
        // The loop comes back at the configured tick rate; a session that asks for its own rate
        // overrides it before the loop is initialized.
        let tick_rate = spec.tick_rate.unwrap_or(self.tick_rate);
        game_context
            .set_tick_rate(tick_rate)
            .unwrap_or_else(|error| panic!("{error}"));
        game_context.set_magic_parser(self.magic_parser.clone());
        game_context.set_card_select_effects(Some(Arc::new(StatusCardSelectEffects)));
        // PVE bosses parse their magics by name (`parseMagicForBot`) when their prefab starts.
        game_context.insert_service(Rc::new(BossMagicParserService {
            parser: Box::new(DatabaseBossMagicParser::new(self.magic_parser.clone())),
        }));
        game_context
    }
}

/// The factory a playground session's bots use: only the rule brain, made once per process.
fn rule_only_decision_source_factory() -> Arc<BotDecisionSourceFactory> {
    static RULE_ONLY: std::sync::OnceLock<Arc<BotDecisionSourceFactory>> =
        std::sync::OnceLock::new();
    RULE_ONLY
        .get_or_init(|| Arc::new(BotDecisionSourceFactory::rule_only()))
        .clone()
}

/// Reads a mob's hit points for the bot's snapshot (`go.getComponent(Mob.class).getHp()`).
pub fn mob_hp_reader() -> SharedMobHpReader {
    Rc::new(|game_object| {
        game_object
            .get_component::<dyn Mob>()
            .map(|mob| mob.get_hp())
    })
}

impl GameLoopFactory for WordOnlineLoopFactory {
    fn default_tick_rate(&self) -> i32 {
        self.tick_rate
    }

    fn create(&self, spec: LoopSpec) -> Box<dyn SessionLoop> {
        let game_context = self.new_context(&spec);
        let session_hooks = Rc::new(DatabaseSessionHooks::new(
            self.store.clone(),
            spec.statistics.clone(),
            spec.end_persistence.clone(),
        ));
        let mut base = GameLoop::new(spec.handle.clone(), game_context.clone(), session_hooks);
        base.set_spectator_subscription_registry(Some(self.spectators.clone()));

        let slots = Rc::new(BotAgentSlots::new());
        let bot_control = Rc::new(SessionBotControl::new(
            spec.session_object.clone(),
            slots.clone(),
            spec.bot_presence.clone(),
            self.store.clone(),
            self.bot_magic_catalog.clone(),
            self.counter_evaluator.clone(),
            match spec.session_object.get_session_type() {
                // Java's PlaygroundLoop is built with BotDecisionSourceFactory.ruleOnly().
                SessionType::Playground => rule_only_decision_source_factory(),
                _ => self.bot_decision_source_factory.clone(),
            },
        ));
        game_context.set_bot_control(Some(bot_control.clone()));
        game_context.insert_service(bot_control);
        game_context.insert_service(Rc::new(BotInputHandlerService(Rc::new(
            ContextBotInputHandler,
        ))));
        let bot_system = BotAgentSystem::new(
            self.bot_executor.clone(),
            slots,
            mob_hp_reader(),
            Arc::new(SystemMillisClock),
        );

        let systems = timed_systems(&base, Box::new(bot_system), &spec.statistics);
        let hooks: Box<dyn WordOnlineLoopHooks> = match spec.session_object.get_session_type() {
            SessionType::PVE => {
                let mut pve_loop = PveLoop::new(
                    self.pve_scenario_registry.clone(),
                    Rc::new(PveScenarioComponentsImpl::standard()),
                );
                pve_loop.set_on_result_decided(Some(spec.on_result_decided));
                Box::new(pve_loop)
            }
            SessionType::Playground => match &self.playground {
                Some(playground) => Box::new(playground.new_loop()),
                // Java has no PlaygroundLoop bean when the playground is off; the session fails.
                None => panic!("playground is disabled; no PlaygroundLoop"),
            },
            _ => Box::new(PvpLoopHooks),
        };
        Box::new(WordOnlineLoop::new(base, systems, hooks))
    }
}

/// The production systems, each timed into the session's statistics under its Java class name.
pub fn timed_systems(
    base: &GameLoop,
    bot_system: Box<dyn GameSystem>,
    statistics: &Arc<StatisticRecorder>,
) -> WordOnlineSystems {
    let timed = |name: &'static str, system: Box<dyn GameSystem>| -> Box<dyn GameSystem> {
        TimedSystem::new(name, system, statistics.clone())
    };
    WordOnlineSystems {
        frame_data_system: Box::new(FrameIntervalRecorder::new(
            SyncFrameDataSystem::new(base.last_snapshot().clone()),
            statistics.clone(),
        )),
        game_action_system: timed("GameActionSystem", Box::new(GameActionSystem)),
        bot_system: timed("BotAgentSystem", bot_system),
        fever_time_system: timed("FeverTimeSystem", Box::new(FeverTimeSystem::new())),
        game_object_state_initial_system: timed(
            "GameObjectStateInitialSystem",
            Box::new(GameObjectStateInitialSystem),
        ),
        component_update_system: timed(
            "ComponentUpdateSystem",
            Box::new(ComponentUpdateSystem::new()),
        ),
        physic_system: timed("PhysicSystem", Box::new(PhysicSystem::new())),
        game_object_add_remove_system: timed(
            "GameObjectAddRemoteSystem",
            Box::new(GameObjectAddRemoteSystem),
        ),
    }
}
