use sqlx::{PgConnection, PgPool};

use crate::error::DataResult;
use crate::statistic::game_result::GameResult;

/// `event_schema_version` written on every row.
const EVENT_SCHEMA_VERSION: i32 = 1;

/// `StatisticService.saveGameResult` and `saveAbandonedGameResult` both end here: the game row,
/// its decks, its magics and its update-time rows go in ONE transaction (`@Transactional` in
/// Java), and the new `statistic_games.id` is returned.
pub async fn save_game_result(
    pool: &PgPool,
    result: &GameResult,
    server_version: &str,
) -> DataResult<i64> {
    let mut tx = pool.begin().await?;
    let game_id = save_game_result_dto(&mut tx, result, server_version).await?;
    tx.commit().await?;
    Ok(game_id)
}

/// The same statements on a caller-owned transaction.
pub async fn save_game_result_dto(
    conn: &mut PgConnection,
    result: &GameResult,
    server_version: &str,
) -> DataResult<i64> {
    let game_id = save_game(&mut *conn, result, server_version).await?;
    save_decks(&mut *conn, game_id, result).await?;
    save_magics(&mut *conn, game_id, result).await?;
    save_update_times(&mut *conn, game_id, result).await?;
    Ok(game_id)
}

async fn save_game(
    conn: &mut PgConnection,
    result: &GameResult,
    server_version: &str,
) -> DataResult<i64> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO statistic_games(outcome, win_user_id, loss_user_id, duration, game_type, \
                                     server_version, event_schema_version) \
         VALUES($1, $2, $3, $4, $5::game_type, $6, $7) RETURNING id",
    )
    .bind(result.outcome.as_str())
    .bind(result.win_user_id)
    .bind(result.loss_user_id)
    .bind(result.duration_seconds)
    .bind(result.session_type.as_str())
    .bind(server_version)
    .bind(EVENT_SCHEMA_VERSION)
    .fetch_one(conn)
    .await?;
    Ok(id)
}

async fn save_decks(conn: &mut PgConnection, game_id: i64, result: &GameResult) -> DataResult<()> {
    for deck in &result.decks {
        sqlx::query(
            "INSERT INTO statistic_game_decks(user_id, statistic_game_id, magic_id, count) \
             VALUES($1, $2, $3, $4)",
        )
        .bind(deck.user_id)
        .bind(game_id)
        .bind(deck.magic_id)
        .bind(deck.count)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn save_magics(conn: &mut PgConnection, game_id: i64, result: &GameResult) -> DataResult<()> {
    for magic in &result.magics {
        sqlx::query(
            "INSERT INTO statistic_game_magics(user_id, statistic_game_id, magic_id, count) \
             VALUES($1, $2, $3, $4)",
        )
        .bind(magic.user_id)
        .bind(game_id)
        .bind(magic.magic_id)
        .bind(magic.count)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn save_update_times(
    conn: &mut PgConnection,
    game_id: i64,
    result: &GameResult,
) -> DataResult<()> {
    for (name, statistic) in &result.update_times {
        sqlx::query(
            "INSERT INTO statistic_update_time(statistic_game_id, name, min_interval_ns, \
                                               max_interval_ns, mean_interval_ns) \
             VALUES($1, $2, $3, $4, $5)",
        )
        .bind(game_id)
        .bind(name)
        .bind(statistic.min_interval)
        .bind(statistic.max_interval)
        .bind(statistic.mean_interval)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
