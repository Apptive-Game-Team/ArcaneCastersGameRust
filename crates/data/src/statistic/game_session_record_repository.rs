use sqlx::PgExecutor;

use crate::error::DataResult;
use crate::statistic::game_result::{GameSessionStatus, SessionType};

#[allow(clippy::too_many_arguments)]
pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    session_id: &str,
    left_user_id: i64,
    right_user_id: i64,
    session_type: SessionType,
    server_domain: &str,
    server_port: i32,
    server_instance_id: &str,
    server_version: &str,
) -> DataResult<i64> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO statistic_game_sessions(session_id, left_user_id, right_user_id, game_type, \
             server_domain, server_port, server_instance_id, server_version) \
         VALUES($1, $2, $3, $4::game_type, $5, $6, $7, $8) RETURNING id",
    )
    .bind(session_id)
    .bind(left_user_id)
    .bind(right_user_id)
    .bind(session_type.as_str())
    .bind(server_domain)
    .bind(server_port)
    .bind(server_instance_id)
    .bind(server_version)
    .fetch_one(db)
    .await?;
    Ok(id)
}

/// The status guard keeps a late writer (a zombie loop thread waking up after the watchdog
/// already resolved the row) from overwriting the recorded end. Returns whether a row changed.
pub async fn mark_ended<'e>(
    db: impl PgExecutor<'e>,
    id: i64,
    status: GameSessionStatus,
    end_reason: Option<&str>,
    end_detail: Option<&str>,
    statistic_game_id: Option<i64>,
) -> DataResult<bool> {
    let result = sqlx::query(
        "UPDATE statistic_game_sessions \
         SET status = $2, end_reason = $3, end_detail = $4, statistic_game_id = $5, \
             ended_at = now() \
         WHERE id = $1 AND status = 'IN_PROGRESS'",
    )
    .bind(id)
    .bind(status.as_str())
    .bind(end_reason)
    .bind(end_detail)
    .bind(statistic_game_id)
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Rows from a previous process of the same deployment (`instance_id <> current`): the process
/// that wrote them is gone, so nothing else will ever resolve them.
pub async fn abandon_leftovers<'e>(
    db: impl PgExecutor<'e>,
    server_domain: &str,
    server_port: i32,
    current_instance_id: &str,
    end_reason: &str,
) -> DataResult<u64> {
    let result = sqlx::query(
        "UPDATE statistic_game_sessions \
         SET status = 'ABANDONED', end_reason = $4, ended_at = now() \
         WHERE server_domain = $1 AND server_port = $2 AND server_instance_id <> $3 \
           AND status = 'IN_PROGRESS'",
    )
    .bind(server_domain)
    .bind(server_port)
    .bind(current_instance_id)
    .bind(end_reason)
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}
