use sqlx::{PgConnection, PgExecutor, Row, postgres::PgRow};

use crate::bot::bot_persona::{BotPersona, BotPersonaRequest, BotTemperament, BotTier};
use crate::error::{DataError, DataResult};

// The enum columns are read as text; sqlx will not decode a Postgres enum into a String.
const COLUMNS: &str = "user_id, name, tier::text AS tier, thinking_time_ms, \
    reaction_interval_frames, counter_aggression, enabled, hospitality, \
    temperament::text AS temperament";

fn map(row: &PgRow) -> DataResult<BotPersona> {
    let tier: String = row.try_get("tier")?;
    let temperament: String = row.try_get("temperament")?;
    Ok(BotPersona {
        user_id: row.try_get("user_id")?,
        name: row.try_get("name")?,
        tier: BotTier::parse(&tier)?,
        thinking_time_ms: row.try_get("thinking_time_ms")?,
        reaction_interval_frames: row.try_get("reaction_interval_frames")?,
        counter_aggression: row.try_get("counter_aggression")?,
        enabled: row.try_get("enabled")?,
        hospitality: row.try_get("hospitality")?,
        temperament: BotTemperament::parse(&temperament)?,
    })
}

pub async fn find_all<'e>(db: impl PgExecutor<'e>) -> DataResult<Vec<BotPersona>> {
    let rows = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM bot_personas ORDER BY user_id"
    ))
    .fetch_all(db)
    .await?;
    rows.iter().map(map).collect()
}

pub async fn find_by_user_id<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
) -> DataResult<Option<BotPersona>> {
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM bot_personas WHERE user_id = $1"
    ))
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    row.as_ref().map(map).transpose()
}

/// Inserts, then reads the row back on the same connection.
pub async fn create(
    conn: &mut PgConnection,
    request: &BotPersonaRequest,
) -> DataResult<BotPersona> {
    sqlx::query(
        "INSERT INTO bot_personas(user_id, name, tier, thinking_time_ms, reaction_interval_frames, \
                                  counter_aggression, enabled, hospitality, temperament) \
         VALUES($1, $2, $3::bot_tier, $4, $5, $6, $7, $8, $9::bot_temperament)",
    )
    .bind(request.user_id)
    .bind(&request.name)
    .bind(request.tier.as_str())
    .bind(request.thinking_time_ms)
    .bind(request.reaction_interval_frames)
    .bind(request.counter_aggression)
    .bind(request.enabled.unwrap_or(true))
    .bind(request.hospitality.unwrap_or(false))
    .bind(request.temperament.unwrap_or(BotTemperament::Warm).as_str())
    .execute(&mut *conn)
    .await?;
    find_by_user_id(&mut *conn, request.user_id)
        .await?
        .ok_or_else(|| DataError::InvalidArgument("Created bot persona not found.".to_string()))
}

/// Returns the number of rows updated.
pub async fn update<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
    request: &BotPersonaRequest,
) -> DataResult<u64> {
    let result = sqlx::query(
        "UPDATE bot_personas \
         SET name = $2, tier = $3::bot_tier, thinking_time_ms = $4, \
             reaction_interval_frames = $5, counter_aggression = $6, enabled = $7, \
             hospitality = $8, temperament = $9::bot_temperament \
         WHERE user_id = $1",
    )
    .bind(user_id)
    .bind(&request.name)
    .bind(request.tier.as_str())
    .bind(request.thinking_time_ms)
    .bind(request.reaction_interval_frames)
    .bind(request.counter_aggression)
    .bind(request.enabled.unwrap_or(true))
    .bind(request.hospitality.unwrap_or(false))
    .bind(request.temperament.unwrap_or(BotTemperament::Warm).as_str())
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}

pub async fn delete<'e>(db: impl PgExecutor<'e>, user_id: i64) -> DataResult<u64> {
    let result = sqlx::query("DELETE FROM bot_personas WHERE user_id = $1")
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(result.rows_affected())
}
