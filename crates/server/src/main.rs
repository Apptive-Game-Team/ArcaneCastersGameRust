//! The `ac-game` binary. See AGENTS.md for the porting rules.

use std::net::SocketAddr;
use std::sync::Arc;

use ac_game_server::app_state::{AppHooks, AppState};
use ac_game_server::config::AppConfig;
use ac_game_server::management::{self, ManagementState};
use ac_game_server::router::app_router;
use anyhow::Context;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = Arc::new(AppConfig::load()?);
    for key in config.missing_required_keys() {
        tracing::warn!("[Config] {key} is not set");
    }
    let prometheus = management::install_recorder()?;

    let (shutdown_sender, shutdown) = watch::channel(false);
    let hooks = AppHooks::default();
    let state = AppState::new(config.clone(), hooks.clone(), shutdown.clone());

    let app = app_router(state).into_make_service_with_connect_info::<SocketAddr>();
    let management_app = management::routes(ManagementState::new(prometheus, hooks.health));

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

    tokio::spawn(async move {
        wait_for_signal().await;
        tracing::info!("Shutdown signal received");
        let _ = shutdown_sender.send(true);
    });

    let app_server =
        axum::serve(app_listener, app).with_graceful_shutdown(stopped(shutdown.clone()));
    let management_server =
        axum::serve(management_listener, management_app).with_graceful_shutdown(stopped(shutdown));
    let (app_result, management_result) = tokio::join!(async { app_server.await }, async {
        management_server.await
    });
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
