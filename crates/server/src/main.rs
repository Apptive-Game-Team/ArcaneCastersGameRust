//! The `ac-game` binary. See AGENTS.md for the porting rules.
//!
//! One shared tokio runtime serves HTTP, WebSocket and the database; every game session runs on
//! its own OS thread and reaches the database through that runtime's handle.

use std::net::SocketAddr;
use std::sync::Arc;

use ac_data::game::parameter_service::ParameterService;
use ac_data::game::tag_repository::TagRepository;
use ac_data::server::server_identity::ServerIdentity;
use ac_data::server::server_status_service::ServerStatusService;
use ac_data::statistic::game_session_record_service::GameSessionRecordService;
use ac_game_server::app_state::{AppHooks, AppState};
use ac_game_server::config::AppConfig;
use ac_game_server::game::repository::magic_repository::DatabaseMagicCatalog;
use ac_game_server::game::repository::pve_scenario_repository::DatabasePveScenarioSource;
use ac_game_server::game::repository::tag_repository::DatabaseTagCatalog;
use ac_game_server::game::service::parameter_service::DatabaseParameterSource;
use ac_game_server::game_server::{DataSources, GameServer};
use ac_game_server::local::local_launcher;
use ac_game_server::management::{self, ManagementState};
use ac_game_server::router::app_router;
use ac_game_server::store::{BlockingLobbyNotifier, PostgresGameStore};
use anyhow::Context;
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::watch;
use tracing_subscriber::EnvFilter;

const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
// The runtime only waits on sockets and the database; session work runs on session threads.
const MAX_RUNTIME_WORKERS: usize = 4;
const MAX_BLOCKING_THREADS: usize = 64;

fn main() -> anyhow::Result<()> {
    // A server the desktop client runs reads its init line from stdin before anything starts,
    // and keeps stdout for its protocol lines.
    let args: Vec<String> = std::env::args().collect();
    if local_launcher::is_requested(&args) {
        install_panic_hook();
        std::process::exit(local_launcher::launch());
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    install_panic_hook();

    let workers = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .min(MAX_RUNTIME_WORKERS);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(workers)
        .max_blocking_threads(MAX_BLOCKING_THREADS)
        .enable_all()
        .build()
        .context("building the tokio runtime")?;
    runtime.block_on(run())
}

/// Every panic goes through the log, with the thread it happened on. A session thread's panic is
/// caught and ends the match; this makes sure the cause is still recorded.
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|message| (*message).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "non-string panic payload".to_string());
        let location = info
            .location()
            .map(|location| format!("{}:{}", location.file(), location.line()))
            .unwrap_or_default();
        tracing::error!(
            "[Panic] thread '{}' panicked at {}: {}",
            thread.name().unwrap_or("unnamed"),
            location,
            payload
        );
    }));
}

async fn run() -> anyhow::Result<()> {
    let config = Arc::new(AppConfig::load()?);
    for key in config.missing_required_keys() {
        tracing::warn!("[Config] {key} is not set");
    }
    let prometheus = management::install_recorder()?;

    // Connects on first use: a database that is down at boot leaves the server up, logging each
    // failed query, and `/actuator/health` reports DOWN until it is reachable.
    let pool = ac_data::connect_lazy(
        config
            .datasource
            .url
            .as_deref()
            .context("DATABASE_URL is not set")?,
        config.datasource.username.as_deref().unwrap_or_default(),
        config.datasource.password.as_deref().unwrap_or_default(),
    )
    .context("configuring the database pool")?;
    let handle = Handle::current();

    let (shutdown_sender, shutdown) = watch::channel(false);
    let shutdown_sender = Arc::new(shutdown_sender);
    let mut state = AppState::new(config.clone(), AppHooks::default(), shutdown.clone());

    let instance_id = state.instance_id_provider.get_instance_id().to_string();
    let identity = ServerIdentity::new(
        config.server.protocol.clone().unwrap_or_default(),
        config.server.domain.clone().unwrap_or_default(),
        config.server.external_port.unwrap_or_default(),
        config.server.max_sessions,
        Some(config.server.internal_base_url.clone()),
    );
    let store = Arc::new(PostgresGameStore::new(
        pool.clone(),
        handle.clone(),
        SERVER_VERSION.to_string(),
        ServerStatusService::new(pool.clone(), identity.clone(), instance_id.clone()),
        GameSessionRecordService::new(
            pool.clone(),
            identity,
            instance_id,
            SERVER_VERSION.to_string(),
        ),
    ));
    let parameter_service = Arc::new(ParameterService::new(pool.clone(), handle.clone()));
    // Java's `@PostConstruct`: one query for every parameter row, so no loop thread waits on a
    // per-row round trip. A failure is logged and leaves per-row lookups.
    parameter_service.load_all().await;
    let parameters = Arc::new(DatabaseParameterSource::new(parameter_service));
    let pve_scenarios = Arc::new(DatabasePveScenarioSource::new(pool.clone(), handle.clone()));
    let sources = DataSources {
        store,
        lobby: Arc::new(BlockingLobbyNotifier::new(
            state.lobby_session_client.clone(),
            handle.clone(),
        )),
        parameters: parameters.clone(),
        parameter_cache: parameters,
        magic_catalog: Arc::new(DatabaseMagicCatalog::new(pool.clone(), handle.clone())),
        tag_catalog: Arc::new(DatabaseTagCatalog::new(Arc::new(TagRepository::new(
            pool.clone(),
            handle.clone(),
        )))),
        pve_scenarios: pve_scenarios.clone(),
        scenario_maps: pve_scenarios,
        inputs: Arc::new(ac_game_server::preview::DatabasePreviewInputs::new(
            pool.clone(),
            handle.clone(),
        )),
    };
    let exit_sender = shutdown_sender.clone();
    let game_server = Arc::new(GameServer::build(
        &state,
        sources,
        Arc::new(move || {
            let _ = exit_sender.send(true);
        }),
    )?);
    state.hooks = game_server.hooks();

    let app = app_router(state.clone()).into_make_service_with_connect_info::<SocketAddr>();
    let management_app =
        management::routes(ManagementState::new(prometheus, state.hooks.health.clone()));

    let app_listener = TcpListener::bind(("0.0.0.0", config.server.port))
        .await
        .with_context(|| format!("binding PORT {}", config.server.port))?;
    let management_listener = TcpListener::bind(("0.0.0.0", config.management_port))
        .await
        .with_context(|| format!("binding MANAGEMENT_PORT {}", config.management_port))?;
    tracing::info!(
        "Started ac-game; port: {}, management port: {}",
        config.server.port,
        config.management_port
    );

    // The startup sequence waits on the database; run it beside the listeners so `/healthcheck`
    // answers while a database that is down at boot times out.
    let starting = game_server.clone();
    let startup_shutdown = shutdown.clone();
    let scheduled = tokio::spawn(async move { starting.start(startup_shutdown).await });

    let signal_sender = shutdown_sender.clone();
    tokio::spawn(async move {
        wait_for_signal().await;
        tracing::info!("Shutdown signal received");
        let _ = signal_sender.send(true);
    });

    let app_server =
        axum::serve(app_listener, app).with_graceful_shutdown(stopped(shutdown.clone()));
    let management_server = axum::serve(management_listener, management_app)
        .with_graceful_shutdown(stopped(shutdown.clone()));
    let (app_result, management_result) = tokio::join!(async { app_server.await }, async {
        management_server.await
    });

    // A startup sequence still waiting on the database is dropped rather than waited out.
    if !scheduled.is_finished() {
        scheduled.abort();
    }
    let scheduled = match scheduled.await {
        Ok(tasks) => tasks,
        Err(error) if error.is_cancelled() => Vec::new(),
        Err(error) => {
            tracing::error!("[Server] startup task failed: {error}");
            Vec::new()
        }
    };
    for task in scheduled {
        task.abort();
    }
    game_server.stop().await;
    app_result.context("app server")?;
    management_result.context("management server")?;
    Ok(())
}

async fn stopped(mut shutdown: watch::Receiver<bool>) {
    let _ = shutdown.wait_for(|stopping| *stopping).await;
}

async fn wait_for_signal() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::warn!("Cannot listen for SIGTERM: {error}");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = interrupt => {}
        _ = terminate => {}
    }
}
