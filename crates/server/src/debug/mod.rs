pub mod controller;
pub mod service;

use std::sync::Arc;

use crate::app_state::AppHooks;
use controller::debug_controller::DebugController;
use service::debug_service::DebugService;

/// Installs the `/api/debug` hooks. `server_url` is what `ServerUrlProvider.getServerUrl()`
/// returns, for the room list.
pub fn install(hooks: &mut AppHooks, service: DebugService, server_url: String) {
    hooks.debug = Arc::new(DebugController::new(Arc::new(service), server_url));
}
