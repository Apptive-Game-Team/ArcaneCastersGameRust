//! Wires the session code together: what Spring's component scan, `@Scheduled` and lifecycle
//! callbacks do for the Java server.
//!
//! [`GameServer::build`] takes the data sources (Postgres in the binary, in-memory fakes in tests)
//! and the shared [`AppState`], and returns the services plus the [`AppHooks`] the router calls.
//! [`GameServer::start`] runs the startup sequence and the scheduled sweeps; every sweep does its
//! blocking work on `spawn_blocking`, so the async runtime only waits.

use std::sync::Arc;
use std::time::Duration;

use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::magic::parser::database_magic_parser::{
    DatabaseMagicParser, MagicCatalog,
};
use ac_sim::game::domain::map::game_map_selector::ScenarioMapTypes;
use ac_sim::game::domain::object::prefab::prefab_provider::PrefabProvider;
use ac_sim::game::domain::parameters::{ParameterSource, Parameters};
use ac_sim::game::domain::session_object::{FrameSink, SpectatorSubscriptionRegistry};
use ac_sim::game::service::bot::bot_counter_evaluator::BotCounterEvaluator;
use ac_sim::game::service::bot::magic_metadata_service::MagicMetadataService;
use ac_sim::game::service::bot::tag_catalog::TagCatalog;
use ac_sim::game::service::pve::pve_scenario_registry::{PveScenarioRegistry, PveScenarioSource};
use ac_sim::game::service::system::bot_agent_system::BotThinkExecutor;
use async_trait::async_trait;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::app_state::{AppHooks, AppState};
use crate::bot::controller::bot_persona_controller::BotPersonaController;
use crate::bot::llm::bot_decision_source_factory::BotDecisionSourceFactory;
use crate::bot::llm::llm_api_key_provider::LlmApiKeyProvider;
use crate::bot::llm::llm_api_key_repository::{GameStoreLlmApiKeyRepository, LlmApiKeyRepository};
use crate::bot::llm::llm_bot_properties::LlmBotProperties;
use crate::bot::llm::llm_key_cipher::LlmKeyCipher;
use crate::bot::llm::llm_key_unavailability_recorder::LlmKeyUnavailabilityRecorder;
use crate::bot::service::bot_game_scheduler::BotGameScheduler;
use crate::debug::service::debug_service::DebugService;
use crate::deck::service::deck_service::DeckService;
use crate::game::config::bot_executor_config::BotThreadPool;
use crate::game::controller::input_controller::InputController;
use crate::game::controller::parameter_controller::ParameterController;
use crate::game::service::bot::bot_magic_catalog::{
    MagicMetadataInvalidation, MagicParserInvalidation, ParsedBotMagicCatalog,
};
use crate::game::service::cache_invalidation::CacheInvalidation;
use crate::management::HealthHooks;
use crate::playground::playground_configuration::SystemPlaygroundClock;
use crate::preview::magic_preview_service::{MagicPreviewService, PreviewInputSource};
use crate::server::controller::server_state_controller::ServerStateController;
use crate::server::service::server_status_tracker::{ExitProcess, ServerStatusTracker};
use crate::session::controller::session_server_controller::SessionServerController;
use crate::session::service::game_loop_watchdog::GameLoopWatchdog;
use crate::session::service::session_service::SessionService;
use crate::session::util::game_loop_factory::{GameLoopFactory, WordOnlineLoopFactory};
use crate::session::util::session_object_factory::{SessionObjectFactory, to_sim_map_properties};
use crate::statistic::service::statistic_service::GameResultSink;
use crate::store::{GameStore, LobbyNotifier};
use crate::websocket::frame_sink::MessagingFrameSink;

// Java's PingChecker fires each timeout from its own scheduler; the sweep is this often.
const PING_SWEEP_INTERVAL: Duration = Duration::from_millis(500);

/// The data sources the session code reads and writes.
pub struct DataSources {
    pub store: Arc<dyn GameStore>,
    pub lobby: Arc<dyn LobbyNotifier>,
    pub parameters: Arc<dyn ParameterSource>,
    /// Clears what `parameters` caches (`ParameterService.invalidateCache`).
    pub parameter_cache: Arc<dyn CacheInvalidation>,
    pub magic_catalog: Arc<dyn MagicCatalog>,
    pub tag_catalog: Arc<dyn TagCatalog>,
    pub pve_scenarios: Arc<dyn PveScenarioSource>,
    pub scenario_maps: Arc<dyn ScenarioMapTypes + Send + Sync>,
    /// The parameter snapshot the magic previews are recorded with.
    pub inputs: Arc<dyn PreviewInputSource>,
}

pub struct GameServer {
    pub session_service: Arc<SessionService>,
    pub watchdog: Arc<GameLoopWatchdog>,
    pub tracker: Arc<ServerStatusTracker>,
    pub bot_game_scheduler: Arc<BotGameScheduler>,
    pub bot_thread_pool: Arc<BotThreadPool>,
    pub bot_decision_source_factory: Arc<BotDecisionSourceFactory>,
    pub magic_parser: Arc<DatabaseMagicParser>,
    pub store: Arc<dyn GameStore>,
    pub preview_service: MagicPreviewService,
    pub tutorial_service: Arc<crate::tutorial::tutorial_service::TutorialService>,
    hooks: AppHooks,
    heartbeat_interval: Duration,
    watchdog_interval: Duration,
    bot_auto_match_interval: Duration,
}

impl GameServer {
    pub fn build(
        state: &AppState,
        sources: DataSources,
        exit_process: ExitProcess,
    ) -> anyhow::Result<GameServer> {
        GameServer::build_with_result_sink(state, sources, exit_process, None)
    }

    /// [`build`](Self::build), with match results going to `result_sink` instead of
    /// `statistic_games` when one is given (a locally hosted server).
    pub fn build_with_result_sink(
        state: &AppState,
        sources: DataSources,
        exit_process: ExitProcess,
        result_sink: Option<Arc<dyn GameResultSink>>,
    ) -> anyhow::Result<GameServer> {
        let config = &state.config;
        let DataSources {
            store,
            lobby,
            parameters,
            parameter_cache,
            magic_catalog,
            tag_catalog,
            pve_scenarios,
            scenario_maps,
            inputs,
        } = sources;

        let magic_parser = Arc::new(DatabaseMagicParser::new_unloaded(
            magic_catalog.clone(),
            Arc::new(MagicRegistry::standard()),
        ));
        let magic_metadata = Arc::new(MagicMetadataService::new(tag_catalog.clone()));
        let counter_evaluator = Arc::new(BotCounterEvaluator::new(
            magic_metadata.clone(),
            tag_catalog,
        ));
        let bot_magic_catalog = Arc::new(ParsedBotMagicCatalog::new(
            magic_parser.clone(),
            Parameters::new(parameters.clone()),
        ));
        let bot_thread_pool = BotThreadPool::new(&config.bot_executor)?;
        let bot_decision_source_factory = Arc::new(build_bot_decision_source_factory(
            &config.bot_llm,
            store.clone(),
        )?);

        let frame_sink: Arc<dyn FrameSink> =
            Arc::new(MessagingFrameSink::new(state.messaging_template.clone()));
        let spectators: Arc<dyn SpectatorSubscriptionRegistry> = state.spectator_registry.clone();
        let playground_loops = crate::playground::playground_loops(
            &config.playground,
            Arc::new(SystemPlaygroundClock),
        );
        let loop_factory: Arc<dyn GameLoopFactory> = Arc::new(WordOnlineLoopFactory {
            tick_rate: config.game_tick.tick_rate as i32,
            store: store.clone(),
            parameters: parameters.clone(),
            prefab_provider: Arc::new(PrefabProvider::standard()),
            magic_parser: magic_parser.clone(),
            spectators,
            bot_executor: bot_thread_pool.clone() as Arc<dyn BotThinkExecutor>,
            bot_magic_catalog: bot_magic_catalog.clone(),
            counter_evaluator,
            bot_decision_source_factory: bot_decision_source_factory.clone(),
            pve_scenario_registry: PveScenarioRegistry::new(pve_scenarios),
            playground: playground_loops.clone(),
        });
        let session_object_factory = SessionObjectFactory::new(
            frame_sink,
            DeckService::new(store.clone()),
            magic_catalog.clone(),
            store.clone(),
            to_sim_map_properties(&config.game_map),
            scenario_maps,
        );
        let mut session_service =
            SessionService::new(session_object_factory, loop_factory, store.clone(), lobby)
                .with_learned(bot_decision_source_factory.learned_runtime());
        if let Some(result_sink) = result_sink {
            session_service = session_service.with_game_result_sink(result_sink);
        }

        let watchdog = Arc::new(GameLoopWatchdog::new(
            session_service.clone(),
            config.watchdog.stuck_threshold,
            state.frame_rate_alerter.clone(),
        ));
        let tracker =
            ServerStatusTracker::new(store.clone(), session_service.clone(), exit_process);
        let bot_game_scheduler = Arc::new(BotGameScheduler::new(
            Arc::new(session_service.clone()),
            store.clone(),
            config.bot_auto_match.clone(),
            Some(config.server.max_sessions),
        ));

        let preview_service =
            crate::preview::build_service(inputs, magic_parser.clone(), config.preview.clone());
        let caches: Vec<Arc<dyn CacheInvalidation>> = vec![
            parameter_cache,
            Arc::new(MagicParserInvalidation(magic_parser.clone())),
            bot_magic_catalog,
            Arc::new(MagicMetadataInvalidation(magic_metadata)),
            Arc::new(preview_service.clone()),
        ];
        let defaults = AppHooks::default();
        let tutorial_service = Arc::new(crate::tutorial::tutorial_service::TutorialService::new(
            Parameters::new(parameters),
            magic_parser.clone(),
            config.tutorial.clone(),
            config.server.server_url(),
            store.clone(),
        ));
        let mut hooks = AppHooks {
            tutorial: Arc::new(crate::tutorial::tutorial_controller::TutorialController(
                tutorial_service.clone(),
            )),
            session_server: Arc::new(SessionServerController::new(
                session_service.clone(),
                store.clone(),
                config.server.server_url(),
                state.instance_id_provider.get_instance_id().to_string(),
            )),
            server_state: Arc::new(ServerStateController::new(
                store.clone(),
                session_service.clone(),
            )),
            parameter: Arc::new(ParameterController::new(caches)),
            bot_persona: Arc::new(BotPersonaController::new(store.clone())),
            input: Arc::new(InputController::new(session_service.clone())),
            health: Arc::new(DatabaseHealth(store.clone())),
            ..defaults
        };
        crate::preview::install(&mut hooks, preview_service.clone());
        crate::debug::install(
            &mut hooks,
            DebugService::new(
                session_service.clone(),
                DeckService::new(store.clone()),
                magic_parser.clone(),
                magic_catalog.clone(),
                store.clone(),
            ),
            config.server.server_url(),
        );
        crate::playground::install(
            &mut hooks,
            playground_loops.as_deref(),
            crate::playground::PlaygroundDependencies {
                session_service: session_service.clone(),
                magic_parser: magic_parser.clone(),
                magic_catalog,
                store: store.clone(),
                server_url: config.server.server_url(),
            },
        );

        Ok(GameServer {
            session_service,
            watchdog,
            tracker,
            bot_game_scheduler,
            bot_thread_pool,
            bot_decision_source_factory,
            magic_parser,
            store,
            preview_service,
            tutorial_service,
            hooks,
            heartbeat_interval: Duration::from_millis(config.server.heartbeat_interval_ms),
            watchdog_interval: config.watchdog.check_interval,
            bot_auto_match_interval: config.bot_auto_match.check_interval,
        })
    }

    /// The hooks the router calls.
    pub fn hooks(&self) -> AppHooks {
        self.hooks.clone()
    }

    /// The startup sequence (ACTIVE and the first heartbeat, then the leftover sessions of the
    /// previous process), then the scheduled sweeps until `shutdown` flips.
    pub async fn start(&self, shutdown: watch::Receiver<bool>) -> Vec<JoinHandle<()>> {
        let tracker = self.tracker.clone();
        let store = self.store.clone();
        let magic_parser = self.magic_parser.clone();
        let preview_service = self.preview_service.clone();
        let started = tokio::task::spawn_blocking(move || {
            tracker.on_start();
            store.abandon_leftover_sessions();
            // Java's @PostConstruct loads the magics at boot; a failure is retried on first use.
            let _ = magic_parser.get_all_magics();
            // ApplicationReadyEvent: the previews are recorded once the magics are loaded.
            preview_service.warm_up();
        })
        .await;
        if let Err(error) = started {
            tracing::error!("[Server] startup sequence failed: {error}");
        }

        let tracker = self.tracker.clone();
        let watchdog = self.watchdog.clone();
        let scheduler = self.bot_game_scheduler.clone();
        let sessions = self.session_service.clone();
        let tutorials = self.tutorial_service.clone();
        vec![
            schedule(
                "tutorial cleanup",
                Duration::from_secs(60),
                false,
                shutdown.clone(),
                move || tutorials.cleanup(),
            ),
            schedule(
                "heartbeat",
                self.heartbeat_interval,
                false,
                shutdown.clone(),
                move || tracker.heartbeat(),
            ),
            schedule(
                "watchdog",
                self.watchdog_interval,
                false,
                shutdown.clone(),
                move || watchdog.reap_stuck_sessions(),
            ),
            schedule(
                "bot auto match",
                self.bot_auto_match_interval,
                true,
                shutdown.clone(),
                move || scheduler.ensure_bot_game_when_idle(),
            ),
            schedule("ping", PING_SWEEP_INTERVAL, false, shutdown, move || {
                sessions.poll_ping_timeouts()
            }),
        ]
    }

    /// `@PreDestroy`: INACTIVE on the `servers` row, and the bot pool stops taking work.
    pub async fn stop(&self) {
        let tracker = self.tracker.clone();
        let _ = tokio::task::spawn_blocking(move || tracker.on_destroy()).await;
        // Lifecycle beans stop before the data source goes: the match end writes still pending
        // drain while the database and the lobby client are alive.
        let teardown = self.session_service.teardown_executor().clone();
        let _ = tokio::task::spawn_blocking(move || teardown.stop()).await;
        self.preview_service.close();
        let tutorials = self.tutorial_service.clone();
        let _ = tokio::task::spawn_blocking(move || tutorials.close_all()).await;
        self.bot_thread_pool.shutdown();
        self.bot_decision_source_factory.shutdown();
    }
}

/// Java's `LlmKeyUnavailabilityRecorder`, `LlmApiKeyProvider` and `BotDecisionSourceFactory`
/// beans. The LLM requests run their HTTP calls on the runtime this is built on, which must be
/// the server's multi-threaded one.
fn build_bot_decision_source_factory(
    properties: &LlmBotProperties,
    store: Arc<dyn GameStore>,
) -> anyhow::Result<BotDecisionSourceFactory> {
    let repository: Arc<dyn LlmApiKeyRepository> = Arc::new(GameStoreLlmApiKeyRepository(store));
    let recorder = Arc::new(LlmKeyUnavailabilityRecorder::new(
        repository.clone(),
        properties,
    ));
    let key_provider = Arc::new(LlmApiKeyProvider::new(
        repository,
        LlmKeyCipher::new(properties.key_secret()),
        recorder.clone(),
    ));
    let runtime = tokio::runtime::Handle::try_current().map_err(|error| {
        anyhow::anyhow!("the LLM bot brain needs the server's tokio runtime: {error}")
    })?;
    let learned = crate::bot::learned::runtime::Runtime::from_env(runtime.clone())?;
    BotDecisionSourceFactory::new(
        properties.clone(),
        Some(key_provider),
        Some(recorder),
        runtime,
    )
    .map(|factory| factory.with_learned(learned))
    .map_err(|error| anyhow::anyhow!("building the LLM HTTP client: {error}"))
}

/// `@Scheduled(fixedDelay = interval)`: runs `work` on a blocking thread, waits `interval` after
/// it finishes, and repeats until shutdown. `run_first` runs once right away, as Spring does for
/// a fixed delay with no initial delay; the others wait one interval first.
fn schedule(
    name: &'static str,
    interval: Duration,
    run_first: bool,
    shutdown: watch::Receiver<bool>,
    work: impl Fn() + Send + Sync + 'static,
) -> JoinHandle<()> {
    let work = Arc::new(work);
    tokio::spawn(async move {
        let mut first = run_first;
        loop {
            if !first && !wait_or_stop(interval, shutdown.clone()).await {
                return;
            }
            first = false;
            if *shutdown.borrow() {
                return;
            }
            let work = work.clone();
            if let Err(error) = tokio::task::spawn_blocking(move || work()).await {
                tracing::error!("[Scheduler] {name} failed: {error}");
            }
        }
    })
}

/// Sleeps `interval`; false when shutdown arrived first.
async fn wait_or_stop(interval: Duration, mut shutdown: watch::Receiver<bool>) -> bool {
    tokio::select! {
        _ = tokio::time::sleep(interval) => true,
        _ = shutdown.wait_for(|stopping| *stopping) => false,
    }
}

/// `/actuator/health` with the datasource check.
struct DatabaseHealth(Arc<dyn GameStore>);

#[async_trait]
impl HealthHooks for DatabaseHealth {
    async fn is_up(&self) -> bool {
        let store = self.0.clone();
        tokio::task::spawn_blocking(move || store.is_database_up())
            .await
            .unwrap_or(false)
    }
}
