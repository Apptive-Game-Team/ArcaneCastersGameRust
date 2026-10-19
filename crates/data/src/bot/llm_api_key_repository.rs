//! Port of `J/bot/llm/LlmApiKeyRepository.java`: reads the encrypted provider API keys the admin
//! server writes to `llm_api_keys`, and writes `unavailable_until` and `unavailable_reason` when a
//! provider rejects a key. Every time comparison happens in SQL against `CURRENT_TIMESTAMP`: the
//! columns are `timestamp without time zone` and the servers may run in different time zones.

use sqlx::{PgExecutor, Row};

use crate::error::DataResult;

/// A stored key row. `unavailable` is true while `unavailable_until` is in the future.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredLlmKey {
    pub encrypted_key: String,
    pub unavailable: bool,
    pub unavailable_reason: Option<String>,
}

pub async fn find_stored_key<'e>(
    db: impl PgExecutor<'e>,
    provider: &str,
) -> DataResult<Option<StoredLlmKey>> {
    let row = sqlx::query(
        "SELECT encrypted_key, \
                (unavailable_until IS NOT NULL AND unavailable_until > CURRENT_TIMESTAMP) AS unavailable, \
                unavailable_reason \
         FROM llm_api_keys \
         WHERE provider = $1",
    )
    .bind(provider)
    .fetch_optional(db)
    .await?;
    row.map(|row| {
        Ok(StoredLlmKey {
            encrypted_key: row.try_get("encrypted_key")?,
            unavailable: row.try_get("unavailable")?,
            unavailable_reason: row.try_get("unavailable_reason")?,
        })
    })
    .transpose()
}

/// Marks the provider's key unavailable for `minutes` from now; returns the rows changed.
pub async fn mark_unavailable<'e>(
    db: impl PgExecutor<'e>,
    provider: &str,
    minutes: i64,
    reason: &str,
) -> DataResult<u64> {
    let result = sqlx::query(
        "UPDATE llm_api_keys \
         SET unavailable_until = CURRENT_TIMESTAMP + $2::bigint::integer * INTERVAL '1' MINUTE, \
             unavailable_reason = $3 \
         WHERE provider = $1",
    )
    .bind(provider)
    .bind(minutes)
    .bind(reason)
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}
