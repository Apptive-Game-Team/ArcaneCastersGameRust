//! Shared state of the HTTP and WebSocket servers, and the hooks the session track fills in.

use std::sync::Arc;

use async_trait::async_trait;
use axum::response::Response;
use tokio::sync::watch;

use crate::alert::discord_notifier::{AlertSink, DiscordNotifier};
use crate::alert::frame_rate_alerter::FrameRateAlerter;
use crate::auth::config::jwt_provider::JwtProvider;
use crate::auth::config::web_security_config::RequestContext;
use crate::bot::controller::bot_persona_controller::BotPersonaHooks;
use crate::config::AppConfig;
use crate::debug::controller::debug_controller::DebugHooks;
use crate::exception::global_exception_handler::AppError;
use crate::game::controller::input_controller::InputHooks;
use crate::game::controller::parameter_controller::ParameterHooks;
use crate::lobby::client::lobby_session_client::LobbySessionClient;
use crate::management::HealthHooks;
use crate::playground::PlaygroundHooks;
use crate::preview::magic_preview_controller::MagicPreviewHooks;
use crate::server::controller::server_state_controller::ServerStateHooks;
use crate::server::service::server_instance_id_provider::ServerInstanceIdProvider;
use crate::session::controller::session_server_controller::SessionServerHooks;
use crate::websocket::simple_broker::{SimpMessagingTemplate, SimpleBroker};
use crate::websocket::spectator_subscription_registry::SpectatorSubscriptionRegistry;

pub type HttpResult = Result<Response, AppError>;

/// Turns a handler result into the response, localizing errors for the caller.
pub fn respond(context: &RequestContext, result: HttpResult) -> Response {
    result.unwrap_or_else(|error| error.into_response_for(context.locale))
}

/// Every behavior the server base delegates. Each defaults to [`Unimplemented`]: HTTP routes
/// answer 501, input is dropped, no playground exists and health is UP.
#[derive(Clone)]
pub struct AppHooks {
    pub session_server: Arc<dyn SessionServerHooks>,
    pub server_state: Arc<dyn ServerStateHooks>,
    pub parameter: Arc<dyn ParameterHooks>,
    pub bot_persona: Arc<dyn BotPersonaHooks>,
    pub debug: Arc<dyn DebugHooks>,
    pub playground: Arc<dyn PlaygroundHooks>,
    pub magic_preview: Arc<dyn MagicPreviewHooks>,
    pub input: Arc<dyn InputHooks>,
    pub health: Arc<dyn HealthHooks>,
}

impl Default for AppHooks {
    fn default() -> Self {
        let unimplemented = Arc::new(Unimplemented);
        AppHooks {
            session_server: unimplemented.clone(),
            server_state: unimplemented.clone(),
            parameter: unimplemented.clone(),
            bot_persona: unimplemented.clone(),
            debug: unimplemented.clone(),
            playground: unimplemented.clone(),
            magic_preview: unimplemented.clone(),
            input: unimplemented.clone(),
            health: unimplemented,
        }
    }
}

/// The default for every hook.
#[derive(Debug, Default, Clone, Copy)]
pub struct Unimplemented;

#[async_trait]
impl SessionServerHooks for Unimplemented {}
#[async_trait]
impl ServerStateHooks for Unimplemented {}
#[async_trait]
impl ParameterHooks for Unimplemented {}
#[async_trait]
impl BotPersonaHooks for Unimplemented {}
#[async_trait]
impl DebugHooks for Unimplemented {}
#[async_trait]
impl PlaygroundHooks for Unimplemented {}
#[async_trait]
impl MagicPreviewHooks for Unimplemented {}
impl InputHooks for Unimplemented {}
#[async_trait]
impl HealthHooks for Unimplemented {}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub hooks: AppHooks,
    pub jwt_provider: Arc<JwtProvider>,
    pub broker: Arc<SimpleBroker>,
    pub lockstep: Arc<crate::lockstep::LockstepRegistry>,
    pub lockstep_database: Option<ac_data::PgPool>,
    /// Publishes JSON to STOMP destinations; callable from game loop threads.
    pub messaging_template: SimpMessagingTemplate,
    pub spectator_registry: Arc<SpectatorSubscriptionRegistry>,
    pub instance_id_provider: Arc<ServerInstanceIdProvider>,
    pub lobby_session_client: Arc<LobbySessionClient>,
    pub discord_notifier: Arc<DiscordNotifier>,
    pub frame_rate_alerter: Arc<FrameRateAlerter>,
    /// Flips to `true` when the process is shutting down; WebSocket sessions close on it.
    pub shutdown: watch::Receiver<bool>,
}

impl AppState {
    /// Must run inside a tokio runtime (the Discord notifier starts its sender task).
    pub fn new(
        config: Arc<AppConfig>,
        hooks: AppHooks,
        shutdown: watch::Receiver<bool>,
    ) -> AppState {
        let broker = Arc::new(SimpleBroker::new());
        let instance_id_provider = Arc::new(ServerInstanceIdProvider::default());
        let discord_notifier = Arc::new(DiscordNotifier::new(&config.alert));
        let alert_sink: Arc<dyn AlertSink> = discord_notifier.clone();
        let lockstep = Arc::new(crate::lockstep::LockstepRegistry::default());
        lockstep.start(SimpMessagingTemplate::new(broker.clone()), shutdown.clone());
        AppState {
            lockstep,
            lockstep_database: None,
            jwt_provider: Arc::new(JwtProvider::new(&config.account)),
            messaging_template: SimpMessagingTemplate::new(broker.clone()),
            broker,
            spectator_registry: Arc::new(SpectatorSubscriptionRegistry::new()),
            lobby_session_client: Arc::new(LobbySessionClient::new(
                config.lobby.clone(),
                instance_id_provider.clone(),
            )),
            instance_id_provider,
            frame_rate_alerter: Arc::new(FrameRateAlerter::new(&config.alert, alert_sink)),
            discord_notifier,
            config,
            hooks,
            shutdown,
        }
    }
}
