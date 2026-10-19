//! Port of `J/server/service/ServerStatusTracker.java`: publishes this process to the `servers`
//! table (ACTIVE at startup, a heartbeat every `HEARTBEAT_INTERVAL_MS`, INACTIVE at shutdown) and
//! exits a DRAINING server once its last session ends.

use std::sync::Arc;

use ac_data::server::server_repository::ServerState;
use tracing::{debug, error, info};

use crate::session::service::session_service::SessionService;
use crate::store::GameStore;

/// What the tracker does when a draining server empties: Java's `SpringApplication.exit` and
/// `System.exit(0)`. The binary passes a graceful shutdown that writes INACTIVE on the way out.
pub type ExitProcess = Arc<dyn Fn() + Send + Sync>;

pub struct ServerStatusTracker {
    store: Arc<dyn GameStore>,
    session_service: Arc<SessionService>,
    exit_process: ExitProcess,
}

impl ServerStatusTracker {
    pub fn new(
        store: Arc<dyn GameStore>,
        session_service: Arc<SessionService>,
        exit_process: ExitProcess,
    ) -> Arc<Self> {
        Arc::new(Self {
            store,
            session_service,
            exit_process,
        })
    }

    /// `@PostConstruct onStart`.
    pub fn on_start(self: &Arc<Self>) {
        if let Err(failure) = self.store.set_server_status(ServerState::Active) {
            error!("[Server State] Failed to publish ACTIVE: {failure}");
        }
        let tracker = Arc::downgrade(self);
        self.session_service
            .subscribe_session_num_change(Arc::new(move |session_count| {
                if let Some(tracker) = tracker.upgrade() {
                    tracker.on_session_num_change(session_count);
                }
            }));
        self.heartbeat();
    }

    // No database write here. Every session start, end and reap raises this event, so writing
    // the row per event cost two connection acquisitions each while bot self-play was running.
    // The scheduled heartbeat republishes the count anyway, and nothing downstream needs it
    // sooner. The drain check stays - it is what lets a DRAINING server exit once it empties.
    pub fn on_session_num_change(&self, session_count: usize) {
        if session_count == 0 {
            self.on_session_zero();
        }
        debug!("[Server State] Session number changed: {}", session_count);
    }

    fn on_session_zero(&self) {
        info!("[Server State] num of game session is zero");
        if self.store.current_server_state() == ServerState::Draining {
            info!("[KILLING] kill server");
            (self.exit_process)();
        }
    }

    /// `@Scheduled heartbeat`.
    pub fn heartbeat(&self) {
        let session_count = self.session_service.get_active_sessions() as i32;
        if let Err(failure) = self.store.publish_heartbeat(session_count) {
            error!(
                "[Server State] Failed to publish heartbeat; sessionCount: {}: {}",
                session_count, failure
            );
        }
    }

    /// `@PreDestroy onDestroy`.
    pub fn on_destroy(&self) {
        if let Err(failure) = self.store.set_server_status(ServerState::Inactive) {
            error!("[Server State] Failed to publish INACTIVE: {failure}");
        }
    }
}
