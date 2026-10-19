pub mod playground_configuration;
pub mod playground_controller;
pub mod playground_immunity;
pub mod playground_loop;
pub mod playground_properties;
pub mod playground_registry;
pub mod playground_server_controller;
pub mod playground_service;
pub mod playground_subscription_guard;

use std::sync::Arc;

use ac_sim::game::domain::magic::parser::database_magic_parser::{
    DatabaseMagicParser, MagicCatalog,
};
use async_trait::async_trait;
use axum::body::Bytes;

use crate::app_state::{AppHooks, HttpResult};
use crate::auth::config::web_security_config::RequestContext;
use crate::exception::global_exception_handler::AppError;
use crate::session::service::session_service::SessionService;
use crate::store::GameStore;
use playground_configuration::PlaygroundClock;
use playground_controller::PlaygroundController;
use playground_loop::PlaygroundLoops;
use playground_properties::PlaygroundProperties;
use playground_registry::PlaygroundRegistry;
use playground_service::PlaygroundService;

/// Filled in by the session track. Routes are registered only when `PLAYGROUND_ENABLED` is
/// true; every async method runs after the authority check.
#[async_trait]
pub trait PlaygroundHooks: Send + Sync {
    /// `GET /api/dev/playgrounds/{id}/magics`.
    async fn magics(&self, _context: &RequestContext, _id: String) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `POST /api/dev/playgrounds/{id}/cast`, body `{magicId, master, position}`.
    async fn cast(&self, _context: &RequestContext, _id: String, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `POST /api/dev/playgrounds/{id}/clear`, body `{master}`.
    async fn clear(&self, _context: &RequestContext, _id: String, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `POST /api/dev/playgrounds/{id}/immunity`, body `{master, enabled}`.
    async fn immunity(&self, _context: &RequestContext, _id: String, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `GET /api/dev/playgrounds/{id}/snapshot`.
    async fn snapshot(&self, _context: &RequestContext, _id: String) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `DELETE /api/dev/playgrounds/{id}`.
    async fn close(&self, _context: &RequestContext, _id: String) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `POST /api/server/playgrounds`, body `{ownerId}`.
    async fn create(&self, _context: &RequestContext, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// For the STOMP subscription guard: the left user id of session `session_id` when its
    /// loop is a playground loop that still accepts commands, `None` otherwise. Called on the
    /// WebSocket task; must not block.
    fn accepting_playground_owner(&self, _session_id: &str) -> Option<i64> {
        None
    }
}

/// The loop side of the playground, for the loop factory: `None` when `PLAYGROUND_ENABLED` is
/// false, as Java's `@ConditionalOnProperty` then creates no `PlaygroundLoop` or clock bean.
pub fn playground_loops(
    properties: &PlaygroundProperties,
    clock: Arc<dyn PlaygroundClock>,
) -> Option<Arc<PlaygroundLoops>> {
    properties
        .enabled
        .then(|| Arc::new(PlaygroundLoops::new(PlaygroundRegistry::new(), clock)))
}

/// What the HTTP side of the playground reads.
pub struct PlaygroundDependencies {
    pub session_service: Arc<SessionService>,
    pub magic_parser: Arc<DatabaseMagicParser>,
    pub magic_catalog: Arc<dyn MagicCatalog>,
    pub store: Arc<dyn GameStore>,
    pub server_url: String,
}

/// Installs the playground hooks over the loops' registry. With the playground disabled
/// (`loops` is `None`) the hooks stay unimplemented: no routes, and no session is a playground
/// to the subscription guard.
pub fn install(
    hooks: &mut AppHooks,
    loops: Option<&PlaygroundLoops>,
    dependencies: PlaygroundDependencies,
) {
    let Some(loops) = loops else {
        return;
    };
    let service = PlaygroundService::new(
        dependencies.session_service,
        dependencies.magic_parser,
        dependencies.server_url,
        dependencies.store,
        dependencies.magic_catalog,
        loops.registry().clone(),
    );
    hooks.playground = Arc::new(PlaygroundController::new(Arc::new(service)));
}
