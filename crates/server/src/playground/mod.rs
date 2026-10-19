pub mod playground_controller;
pub mod playground_properties;
pub mod playground_server_controller;
pub mod playground_subscription_guard;

use async_trait::async_trait;
use axum::body::Bytes;

use crate::app_state::HttpResult;
use crate::auth::config::web_security_config::RequestContext;
use crate::exception::global_exception_handler::AppError;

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
