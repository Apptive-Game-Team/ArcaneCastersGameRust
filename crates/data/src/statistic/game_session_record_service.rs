//! Durable lifecycle record for every non-debug game session (`GameSessionRecordService`).
//!
//! Recording must never break gameplay: every write is caught and logged.

use std::collections::HashMap;
use std::sync::Mutex;

use sqlx::PgPool;
use tracing::warn;

use crate::server::server_identity::ServerIdentity;
use crate::statistic::game_result::{GameSessionStatus, SessionType};
use crate::statistic::game_session_record_repository as repository;

const REASON_SERVER_RESTART: &str = "SERVER_RESTART";

pub struct GameSessionRecordService {
    pool: PgPool,
    identity: ServerIdentity,
    instance_id: String,
    server_version: String,
    // Row ids keyed by session id. An entry is claimed exactly once by remove(), so the
    // normal-end path and the watchdog cannot both resolve the same row.
    record_ids_by_session_id: Mutex<HashMap<String, i64>>,
}

impl GameSessionRecordService {
    pub fn new(
        pool: PgPool,
        identity: ServerIdentity,
        instance_id: String,
        server_version: String,
    ) -> Self {
        Self {
            pool,
            identity,
            instance_id,
            server_version,
            record_ids_by_session_id: Mutex::new(HashMap::new()),
        }
    }

    pub async fn record_start(
        &self,
        session_id: &str,
        left_user_id: i64,
        right_user_id: i64,
        session_type: SessionType,
    ) {
        match repository::insert(
            &self.pool,
            session_id,
            left_user_id,
            right_user_id,
            session_type,
            &self.identity.domain,
            self.identity.external_port,
            &self.instance_id,
            &self.server_version,
        )
        .await
        {
            Ok(id) => {
                self.ids().insert(session_id.to_string(), id);
            }
            Err(error) => warn!(
                "[SessionRecord] Failed to record session start; sessionId: {}: {}",
                session_id, error
            ),
        }
    }

    pub async fn record_end(
        &self,
        session_id: &str,
        status: GameSessionStatus,
        end_reason: Option<&str>,
        end_detail: Option<&str>,
        statistic_game_id: Option<i64>,
    ) {
        let Some(id) = self.ids().remove(session_id) else {
            return;
        };
        if let Err(error) = repository::mark_ended(
            &self.pool,
            id,
            status,
            end_reason,
            end_detail,
            statistic_game_id,
        )
        .await
        {
            warn!(
                "[SessionRecord] Failed to record session end; sessionId: {}, status: {:?}: {}",
                session_id, status, error
            );
        }
    }

    /// Rows left IN_PROGRESS by a previous process of this deployment can never be resolved by
    /// anyone else: the sessions lived in that process's memory. Sweeping them at startup keeps
    /// "IN_PROGRESS" meaning "actually running somewhere".
    pub async fn abandon_leftover_sessions(&self) {
        match repository::abandon_leftovers(
            &self.pool,
            &self.identity.domain,
            self.identity.external_port,
            &self.instance_id,
            REASON_SERVER_RESTART,
        )
        .await
        {
            Ok(abandoned) if abandoned > 0 => warn!(
                "[SessionRecord] Marked {} leftover session(s) ABANDONED after restart",
                abandoned
            ),
            Ok(_) => {}
            Err(error) => warn!(
                "[SessionRecord] Failed to abandon leftover sessions: {}",
                error
            ),
        }
    }

    fn ids(&self) -> std::sync::MutexGuard<'_, HashMap<String, i64>> {
        self.record_ids_by_session_id
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
