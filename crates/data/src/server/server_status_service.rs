use std::sync::Mutex;

use chrono::Utc;
use sqlx::PgPool;

use crate::error::DataResult;
use crate::server::server_identity::ServerIdentity;
use crate::server::server_repository::{self, ServerState, ServerStatusWrite};

/// Publishes this process to the `servers` table (`ServerStatusService`).
pub struct ServerStatusService {
    pool: PgPool,
    identity: ServerIdentity,
    instance_id: String,
    // Serializes publishStatus, like the ReentrantLock in Java.
    publish_lock: tokio::sync::Mutex<()>,
    current_state: Mutex<ServerState>,
}

impl ServerStatusService {
    pub fn new(pool: PgPool, identity: ServerIdentity, instance_id: String) -> Self {
        Self {
            pool,
            identity,
            instance_id,
            publish_lock: tokio::sync::Mutex::new(()),
            current_state: Mutex::new(ServerState::Active),
        }
    }

    pub fn current_state(&self) -> ServerState {
        *self
            .current_state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// INACTIVE also resets the session count to 0; any other state leaves it alone.
    pub async fn set_server_status(&self, state: ServerState) -> DataResult<()> {
        let _guard = self.publish_lock.lock().await;
        let session_count = (state == ServerState::Inactive).then_some(0);
        self.publish_status(state, session_count).await
    }

    pub async fn publish_heartbeat(&self, session_count: i32) -> DataResult<()> {
        let _guard = self.publish_lock.lock().await;
        self.publish_status(self.current_state(), Some(session_count))
            .await
    }

    pub async fn find_target_bot_sessions(&self) -> DataResult<Option<i32>> {
        server_repository::find_target_bot_sessions(
            &self.pool,
            &self.identity.domain,
            self.identity.external_port,
        )
        .await
    }

    // One transaction around the read and the write, so a row update takes one connection.
    async fn publish_status(
        &self,
        state: ServerState,
        session_count: Option<i32>,
    ) -> DataResult<()> {
        *self
            .current_state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = state;
        let mut tx = self.pool.begin().await?;
        server_repository::upsert_status(
            &mut tx,
            &ServerStatusWrite {
                protocol: &self.identity.protocol,
                domain: &self.identity.domain,
                port: self.identity.external_port,
                state,
                heartbeat_at: Utc::now(),
                session_count,
                max_sessions: self.identity.max_sessions,
                instance_id: &self.instance_id,
                internal_base_url: self.identity.internal_base_url_or_null(),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
