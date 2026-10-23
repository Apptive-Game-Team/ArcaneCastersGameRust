//! Port of `J/local/LocalLauncher.java`.
//!
//! Starts a server the desktop client runs as its child process, controlled over stdin and
//! stdout (root plan, local hosting contracts, section 4).
//!
//! 1. Read the `init` line. No port is opened before the token is known. Temporary files go
//!    under `dataDir/tmp`.
//! 2. Send every log line to `dataDir/logs/local-server.log`, so stdout carries protocol lines
//!    only.
//! 3. Load the static data into memory and start the server on 127.0.0.1, port 0.
//! 4. Write `ready` with the port the operating system picked.
//! 5. Keep reading stdin: `shutdown` ends the running match and exits; end of input means the
//!    client is gone, and the server exits at once.
//!
//! Any failure before `ready` writes a single `error` line and exits with status 1.

use std::fs::OpenOptions;
use std::io::BufRead;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::Value;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing_subscriber::EnvFilter;

use super::local_database::LocalDatabase;
use super::local_init::LocalInit;
use super::local_profile_configuration::local_configuration;
use super::local_protocol::LocalProtocol;
use super::local_session_controller;
use super::local_session_service::LocalSessionService;
use super::local_startup_exception::LocalStartupException;
use super::local_static_data_importer::{LocalStaticDataImporter, SUPPORTED_SCHEMA_VERSION};
use super::local_statistic_service::LocalStatisticService;
use super::local_store::NoLobby;
use super::local_token_jwt_decoder::LocalTokenJwtDecoder;
use crate::app_state::{AppHooks, AppState};
use crate::auth::config::jwt_provider::JwtProvider;
use crate::game_server::{DataSources, GameServer};
use crate::router::app_router_with;

pub const PROFILE: &str = "local";
pub const LOG_FILE_NAME: &str = "local-server.log";
/// `shutdown` waits for the running match's result at most this long before the process exits.
pub const SHUTDOWN_EXIT_LIMIT: Duration = Duration::from_secs(8);
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

const PROFILES_ARGUMENT: &str = "--spring.profiles.active=";
const PROFILES_VARIABLE: &str = "SPRING_PROFILES_ACTIVE";
// The runtime only waits on sockets; session work runs on session threads.
const RUNTIME_WORKERS: usize = 2;

/// Whether the `local` profile was asked for, the only way this launcher takes over. The client
/// passes the Java server's argument, `--spring.profiles.active=local`, to either binary.
pub fn is_requested(args: &[String]) -> bool {
    let in_arguments = args
        .iter()
        .filter_map(|arg| arg.strip_prefix(PROFILES_ARGUMENT))
        .any(contains_local);
    in_arguments
        || std::env::var(PROFILES_VARIABLE)
            .ok()
            .is_some_and(|profiles| contains_local(&profiles))
}

fn contains_local(profiles: &str) -> bool {
    profiles
        .split(',')
        .any(|profile| profile.trim().eq_ignore_ascii_case(PROFILE))
}

/// Runs the local server until the client ends it; returns the exit status when startup fails.
pub fn launch() -> i32 {
    let protocol = Arc::new(LocalProtocol::new(Box::new(std::io::stdout())));
    match run(&protocol) {
        Ok(never) => match never {},
        Err(error) => {
            tracing::error!("[Local] Startup failed: {error}");
            protocol.error(&error.0);
            1
        }
    }
}

enum Never {}

fn run(protocol: &Arc<LocalProtocol>) -> Result<Never, LocalStartupException> {
    let init = LocalInit::parse(read_init_line().as_deref())?;
    use_data_dir_for_temporary_files(&init)?;
    start_logging(&init)?;
    tracing::info!("[Local] Starting; {init:?}");

    let running: Arc<OnceLock<Arc<LocalSessionService>>> = Arc::new(OnceLock::new());
    start_control_thread(running.clone())?;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(RUNTIME_WORKERS)
        .enable_all()
        .build()
        .map_err(|error| reason("cannot start the async runtime", error))?;
    runtime.block_on(async {
        let server = LocalServer::start(&init, protocol.clone()).await?;
        let _ = running.set(server.local_session_service.clone());
        protocol.ready(
            server.port,
            SERVER_VERSION,
            SUPPORTED_SCHEMA_VERSION,
            server.database.static_version(),
        );
        tracing::info!("[Local] Ready; port: {}", server.port);
        // The control thread ends the process.
        std::future::pending::<Result<Never, LocalStartupException>>().await
    })
}

fn reason(what: &str, error: impl std::fmt::Display) -> LocalStartupException {
    LocalStartupException::new(format!("{what}: {error}"))
}

fn read_init_line() -> Option<String> {
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line.trim_end_matches(['\r', '\n']).to_string()),
    }
}

// Unity hands over a folder under AppData\LocalLow on Windows, and the bundle is unpacked there
// too. An executable carrying LocalLow's low integrity label runs as a low integrity process,
// which may write nowhere else, so nothing this process writes may land in %TEMP%. The Rust
// server writes no temporary file of its own (Java's came from Tomcat); the temp folder
// variables point at dataDir/tmp anyway, so nothing it links or starts later can reach %TEMP%.
fn use_data_dir_for_temporary_files(init: &LocalInit) -> Result<(), LocalStartupException> {
    let directory = init.temporary_directory();
    std::fs::create_dir_all(&directory)
        .map_err(|error| reason(&format!("cannot create {}", directory.display()), error))?;
    for variable in ["TMPDIR", "TMP", "TEMP"] {
        // SAFETY: called on the main thread before any other thread of this process starts
        // (the stdin reader, the runtime and the logger all start after it), so nothing reads the
        // environment concurrently.
        unsafe { std::env::set_var(variable, &directory) };
    }
    Ok(())
}

// Console output would mix with the protocol lines on stdout; logs go to dataDir/logs only.
fn start_logging(init: &LocalInit) -> Result<(), LocalStartupException> {
    let directory = init.log_directory();
    std::fs::create_dir_all(&directory)
        .map_err(|error| reason(&format!("cannot create {}", directory.display()), error))?;
    let path = directory.join(LOG_FILE_NAME);
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| reason(&format!("cannot open {}", path.display()), error))?;
    // A second start in the same process (tests) keeps the first subscriber.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new("info"))
        .with_ansi(false)
        .with_writer(Mutex::new(file))
        .try_init();
    Ok(())
}

// Started right after init so a client that dies during startup does not leave the server
// running until it is ready.
fn start_control_thread(
    running: Arc<OnceLock<Arc<LocalSessionService>>>,
) -> Result<(), LocalStartupException> {
    std::thread::Builder::new()
        .name("local-stdin".to_string())
        .spawn(move || {
            for line in std::io::stdin().lines() {
                // A broken pipe is the same as end of input: the client is gone.
                let Ok(line) = line else {
                    break;
                };
                if command_type(&line).as_deref() == Some("shutdown") {
                    shutdown(&running);
                }
            }
            tracing::info!("[Local] stdin closed; exiting");
            std::process::exit(0);
        })
        .map(|_| ())
        .map_err(|error| reason("cannot start the stdin reader", error))
}

fn command_type(line: &str) -> Option<String> {
    let node: Value = serde_json::from_str(line).ok()?;
    node.get("type").and_then(Value::as_str).map(str::to_string)
}

// Ends the running match first, so its matchResult line still reaches the client. A session
// that does not end in time is not allowed to keep the process alive.
fn shutdown(running: &OnceLock<Arc<LocalSessionService>>) -> ! {
    tracing::info!("[Local] shutdown requested");
    let _ = std::thread::Builder::new()
        .name("local-exit-limit".to_string())
        .spawn(|| {
            std::thread::sleep(SHUTDOWN_EXIT_LIMIT);
            std::process::exit(0);
        });
    if let Some(service) = running.get() {
        // Exiting matters more than a result for a match the client is abandoning anyway.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            service.abandon_running_sessions();
        }));
    }
    std::process::exit(0);
}

/// Everything between the `init` line and the `ready` line, without the stdin and stdout
/// handling, so tests can run a local server in their own process.
pub struct LocalServer {
    pub port: u16,
    pub database: Arc<LocalDatabase>,
    pub local_session_service: Arc<LocalSessionService>,
    pub game_server: Arc<GameServer>,
    shutdown: watch::Sender<bool>,
}

impl LocalServer {
    pub async fn start(
        init: &LocalInit,
        protocol: Arc<LocalProtocol>,
    ) -> Result<LocalServer, LocalStartupException> {
        // Built and filled before anything can read it, so the import finishes before the first
        // query and before the port opens.
        let imported = LocalStaticDataImporter::import_from(&init.static_data_path)?;
        let database = Arc::new(LocalDatabase::new(imported));
        let config = Arc::new(
            local_configuration().map_err(|error| reason("invalid local configuration", error))?,
        );

        let (shutdown, shutdown_receiver) = watch::channel(false);
        let mut state = AppState::new(config, AppHooks::default(), shutdown_receiver.clone());
        let decoder = Arc::new(LocalTokenJwtDecoder::new(&init.token));
        state.jwt_provider = Arc::new(JwtProvider::local(decoder.clone()));

        let sources = DataSources {
            store: database.clone(),
            lobby: Arc::new(NoLobby),
            parameters: database.clone(),
            parameter_cache: database.clone(),
            magic_catalog: database.clone(),
            tag_catalog: database.clone(),
            pve_scenarios: database.clone(),
            scenario_maps: database.clone(),
            inputs: database.clone(),
        };
        let statistics = Arc::new(LocalStatisticService::new(
            protocol,
            SERVER_VERSION.to_string(),
        ));
        let exit_sender = shutdown.clone();
        let game_server = Arc::new(
            GameServer::build_with_result_sink(
                &state,
                sources,
                Arc::new(move || {
                    let _ = exit_sender.send(true);
                }),
                Some(statistics.clone()),
            )
            .map_err(|error| reason("cannot build the game server", error))?,
        );
        state.hooks = game_server.hooks();
        let local_session_service = Arc::new(LocalSessionService::new(
            game_server.session_service.clone(),
            statistics,
            decoder.clone(),
            database.clone(),
        ));

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|error| reason("cannot open a port on 127.0.0.1", error))?;
        let port = listener
            .local_addr()
            .map_err(|error| reason("cannot read the open port", error))?
            .port();
        local_session_service.set_port(port);

        use sha2::Digest;
        let static_bytes = std::fs::read(&init.static_data_path)
            .map_err(|error| reason("cannot hash static data", error))?;
        let hash = format!("{:x}", sha2::Sha256::digest(&static_bytes));
        let custom = Arc::new(super::custom_battle_service::CustomBattleService::new(
            hash,
            game_server.session_service.clone(),
            database.clone(),
            decoder,
        ));
        let expiry = custom.clone();
        let mut expiry_stop = shutdown_receiver.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(1)) => expiry.expire(),
                    _ = expiry_stop.changed() => break,
                }
            }
        });

        // The startup sequence loads the magics; Java's context refresh does it before ready.
        let _scheduled = game_server.start(shutdown_receiver.clone()).await;

        let app = app_router_with(
            state,
            local_session_controller::routes(local_session_service.clone())
                .merge(super::custom_battle_controller::routes(custom, port)),
        )
        .into_make_service_with_connect_info::<SocketAddr>();
        let mut stopped = shutdown_receiver;
        tokio::spawn(async move {
            let served = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = stopped.wait_for(|stopping| *stopping).await;
                })
                .await;
            if let Err(error) = served {
                tracing::error!("[Local] server stopped: {error}");
            }
        });

        Ok(LocalServer {
            port,
            database,
            local_session_service,
            game_server,
            shutdown,
        })
    }

    /// Stops accepting connections and the scheduled sweeps (tests; the process just exits).
    pub fn stop(&self) {
        let _ = self.shutdown.send(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn launcher_takes_over_only_for_the_local_profile() {
        assert!(is_requested(&args(&["--spring.profiles.active=local"])));
        assert!(is_requested(&args(&[
            "--spring.profiles.active=dev, local"
        ])));
        // Only when the variable is not set in the environment running the tests.
        if std::env::var(PROFILES_VARIABLE).is_err() {
            assert!(!is_requested(&args(&[
                "--spring.profiles.active=localhost"
            ])));
            assert!(!is_requested(&args(&[])));
        }
    }
}
