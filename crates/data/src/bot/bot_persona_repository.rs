use std::collections::HashMap;

use sqlx::{PgConnection, PgExecutor, Row, postgres::PgRow};

use crate::bot::bot_persona::{
    BotBrainType, BotPersona, BotPersonaRequest, BotTemperament, BotTier, normalize_llm_model,
};
use crate::error::{DataError, DataResult};

// The enum columns are read as text; sqlx will not decode a Postgres enum into a String.
const COLUMNS: &str = "user_id, name, tier::text AS tier, thinking_time_ms, \
    reaction_interval_frames, counter_aggression, enabled, hospitality, \
    temperament::text AS temperament, brain_type, llm_model";

/// The persona rule shared with the lobby: enabled, not hospitality, and either the rule brain
/// or an LLM brain whose provider has a key row that is not currently unavailable.
const FIND_MATCHABLE: &str = "\
    SELECT bp.user_id, bp.name, bp.tier::text AS tier, bp.thinking_time_ms, \
           bp.reaction_interval_frames, bp.counter_aggression, bp.enabled, bp.hospitality, \
           bp.temperament::text AS temperament, bp.brain_type, bp.llm_model \
    FROM bot_personas bp \
    WHERE bp.enabled \
      AND NOT bp.hospitality \
      AND (bp.brain_type = 'RULE' \
           OR EXISTS (SELECT 1 FROM llm_api_keys k \
                      WHERE k.provider = bp.brain_type \
                        AND (k.unavailable_until IS NULL OR k.unavailable_until <= CURRENT_TIMESTAMP))) \
    ORDER BY bp.user_id";

fn map(row: &PgRow) -> DataResult<BotPersona> {
    let tier: String = row.try_get("tier")?;
    let temperament: String = row.try_get("temperament")?;
    let brain_type: Option<String> = row.try_get("brain_type")?;
    let llm_model: Option<String> = row.try_get("llm_model")?;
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
        brain_type: BotBrainType::from_database(brain_type.as_deref()),
        llm_model: normalize_llm_model(llm_model.as_deref()),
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

pub async fn find_matchable<'e>(db: impl PgExecutor<'e>) -> DataResult<Vec<BotPersona>> {
    let rows = sqlx::query(FIND_MATCHABLE).fetch_all(db).await?;
    rows.iter().map(map).collect()
}

/// Mmr per user id for the ids that have a `users` row; the others are left out.
pub async fn find_mmr_by_user_ids<'e>(
    db: impl PgExecutor<'e>,
    user_ids: &[i64],
) -> DataResult<HashMap<i64, i32>> {
    if user_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query("SELECT id, mmr FROM users WHERE id = ANY($1)")
        .bind(user_ids)
        .fetch_all(db)
        .await?;
    let mut mmr_by_user_id = HashMap::with_capacity(rows.len());
    for row in &rows {
        let id: i64 = row.try_get("id")?;
        // `users.mmr` is smallint; Java reads it with getInt.
        let mmr: i16 = row.try_get("mmr")?;
        mmr_by_user_id.insert(id, i32::from(mmr));
    }
    Ok(mmr_by_user_id)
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
                                  counter_aggression, enabled, hospitality, temperament, \
                                  brain_type, llm_model) \
         VALUES($1, $2, $3::bot_tier, $4, $5, $6, $7, $8, $9::bot_temperament, $10, $11)",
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
    .bind(request.brain_type.unwrap_or(BotBrainType::Rule).as_str())
    .bind(normalize_llm_model(request.llm_model.as_deref()))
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
             hospitality = $8, temperament = $9::bot_temperament, \
             brain_type = $10, llm_model = $11 \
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
    .bind(request.brain_type.unwrap_or(BotBrainType::Rule).as_str())
    .bind(normalize_llm_model(request.llm_model.as_deref()))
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
