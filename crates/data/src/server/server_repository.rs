//! The JPA `Server` entity as plain SQL. `target_bot_sessions` is read-only here: the admin
//! server writes it, and nothing in this crate may.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor};

use crate::error::DataResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerState {
    Active,
    Inactive,
    Draining,
}

impl ServerState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "ACTIVE",
            Self::Inactive => "INACTIVE",
            Self::Draining => "DRAINING",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerType {
    Game,
    Lobby,
    Account,
    Admin,
}

impl ServerType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Game => "GAME",
            Self::Lobby => "LOBBY",
            Self::Account => "ACCOUNT",
            Self::Admin => "ADMIN",
        }
    }
}

/// `findByDomainAndPort`: the row id, if any.
pub async fn find_id_by_domain_and_port(
    conn: &mut PgConnection,
    domain: &str,
    port: i32,
) -> DataResult<Option<i64>> {
    Ok(
        sqlx::query_scalar("SELECT id FROM servers WHERE domain = $1 AND port = $2 ORDER BY id")
            .bind(domain)
            .bind(port)
            .fetch_optional(conn)
            .await?,
    )
}

/// The admin's per-server override of the bot scheduler's target session count. `None` when the
/// row is missing or no override is set.
pub async fn find_target_bot_sessions<'e>(
    db: impl PgExecutor<'e>,
    domain: &str,
    port: i32,
) -> DataResult<Option<i32>> {
    let value: Option<Option<i32>> = sqlx::query_scalar(
        "SELECT target_bot_sessions FROM servers WHERE domain = $1 AND port = $2 ORDER BY id",
    )
    .bind(domain)
    .bind(port)
    .fetch_optional(db)
    .await?;
    Ok(value.flatten())
}

pub struct ServerStatusWrite<'a> {
    pub protocol: &'a str,
    pub domain: &'a str,
    pub port: i32,
    pub state: ServerState,
    pub heartbeat_at: DateTime<Utc>,
    /// Written only when `Some`; a new row starts at 0.
    pub session_count: Option<i32>,
    pub max_sessions: i32,
    pub instance_id: &'a str,
    pub internal_base_url: Option<&'a str>,
}

/// Inserts a new GAME row (`session_count` 0 unless given) or updates the existing one. Never
/// touches `target_bot_sessions`, protocol, domain, port or type of an existing row.
pub async fn upsert_status(
    conn: &mut PgConnection,
    write: &ServerStatusWrite<'_>,
) -> DataResult<()> {
    match find_id_by_domain_and_port(&mut *conn, write.domain, write.port).await? {
        Some(id) => {
            sqlx::query(
                "UPDATE servers SET state = $2, last_heartbeat_at = $3, \
                     session_count = COALESCE($4, session_count), max_sessions = $5, \
                     instance_id = $6, internal_base_url = $7 \
                 WHERE id = $1",
            )
            .bind(id)
            .bind(write.state.as_str())
            .bind(write.heartbeat_at)
            .bind(write.session_count)
            .bind(write.max_sessions)
            .bind(write.instance_id)
            .bind(write.internal_base_url)
            .execute(conn)
            .await?;
        }
        None => {
            sqlx::query(
                "INSERT INTO servers(protocol, domain, port, type, state, last_heartbeat_at, \
                     session_count, max_sessions, instance_id, internal_base_url) \
                 VALUES($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(write.protocol)
            .bind(write.domain)
            .bind(write.port)
            .bind(ServerType::Game.as_str())
            .bind(write.state.as_str())
            .bind(write.heartbeat_at)
            .bind(write.session_count.unwrap_or(0))
            .bind(write.max_sessions)
            .bind(write.instance_id)
            .bind(write.internal_base_url)
            .execute(conn)
            .await?;
        }
    }
    Ok(())
}
