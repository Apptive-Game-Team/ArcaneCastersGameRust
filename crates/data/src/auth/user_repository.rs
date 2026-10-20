//! `UserRepository`, plus the user-level rules of `UserService` (bots never touch the table).

use sqlx::{PgExecutor, Row};
use tracing::info;

use crate::error::DataResult;

/// `users.status` is a varchar holding the Java `UserStatus` names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserStatus {
    Online,
    OnMatching,
    OnPlaying,
}

impl UserStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Online => "Online",
            Self::OnMatching => "OnMatching",
            Self::OnPlaying => "OnPlaying",
        }
    }
}

/// UserService.NOVICE_PROGRESS_PER_WIN
pub const NOVICE_PROGRESS_PER_WIN: f64 = 0.15;

pub async fn get_selected_deck_id<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
) -> DataResult<Option<i64>> {
    let row = sqlx::query("SELECT selected_deck_id FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(db)
        .await?;
    // A row with a NULL selected_deck_id reads as empty, like Java's Optional of a null.
    Ok(match row {
        Some(row) => row.try_get::<Option<i64>, _>("selected_deck_id")?,
        None => None,
    })
}

pub async fn get_mmr<'e>(db: impl PgExecutor<'e>, user_id: i64) -> DataResult<Option<i16>> {
    let row = sqlx::query("SELECT mmr FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(db)
        .await?;
    Ok(match row {
        Some(row) => Some(row.try_get::<i16, _>("mmr")?),
        None => None,
    })
}

pub async fn set_mmr<'e>(db: impl PgExecutor<'e>, user_id: i64, mmr: i16) -> DataResult<()> {
    sqlx::query("UPDATE users SET mmr = $2 WHERE id = $1")
        .bind(user_id)
        .bind(mmr)
        .execute(db)
        .await?;
    Ok(())
}

/// Moves the stored rating by `delta` in one statement, so two overlapping matches of the same
/// participant both count. `fallback_mmr` stands in for a rating that was never set.
pub async fn add_mmr<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
    delta: i16,
    fallback_mmr: i16,
) -> DataResult<()> {
    sqlx::query("UPDATE users SET mmr = COALESCE(mmr, $3::smallint) + $2::smallint WHERE id = $1")
        .bind(user_id)
        .bind(delta)
        .bind(fallback_mmr)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn update_status<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
    status: UserStatus,
) -> DataResult<()> {
    sqlx::query("UPDATE users SET status = $2 WHERE id = $1")
        .bind(user_id)
        .bind(status.as_str())
        .execute(db)
        .await?;
    Ok(())
}

pub async fn increment_total_wins<'e>(db: impl PgExecutor<'e>, user_id: i64) -> DataResult<()> {
    sqlx::query("update users set total_wins = coalesce(total_wins, 0) + 1 where id = $1")
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

/// How far the player is through the tutorial, from 0.5 to 1.0. Missing rows answer 1.0.
///
/// The column is `real`. Java's `getDouble` parses the shortest text of the float4, so 0.15
/// reads as 0.15 and not as 0.15000000596; the same is done here.
pub async fn get_novice_progress<'e>(db: impl PgExecutor<'e>, user_id: i64) -> DataResult<f64> {
    let row = sqlx::query("select novice_progress from users where id = $1")
        .bind(user_id)
        .fetch_optional(db)
        .await?;
    Ok(match row {
        Some(row) => float4_as_java_double(row.try_get::<f32, _>("novice_progress")?),
        None => 1.0,
    })
}

/// Moves the player along the tutorial, never past the end. Returns true when this call moved
/// them.
pub async fn advance_novice_progress<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
    step: f64,
) -> DataResult<bool> {
    let result = sqlx::query(
        "update users set novice_progress = least(1.0, novice_progress + $2) \
         where id = $1 and novice_progress < 1.0",
    )
    .bind(user_id)
    .bind(step)
    .execute(db)
    .await?;
    Ok(result.rows_affected() > 0)
}

fn float4_as_java_double(value: f32) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(f64::from(value))
}

// ---- UserService ----

/// Bots (negative ids) are never marked online.
pub async fn mark_online<'e>(db: impl PgExecutor<'e>, user_id: i64) -> DataResult<()> {
    if user_id < 0 {
        return Ok(());
    }
    update_status(db, user_id, UserStatus::Online).await
}

/// Bots and unknown users answer 1.0: nothing holds back against them.
pub async fn novice_progress<'e>(db: impl PgExecutor<'e>, user_id: i64) -> DataResult<f64> {
    if user_id < 0 {
        return Ok(1.0);
    }
    get_novice_progress(db, user_id).await
}

pub async fn advance_novice_progress_for_win<'e>(
    db: impl PgExecutor<'e>,
    user_id: i64,
) -> DataResult<()> {
    if user_id < 0 {
        return Ok(());
    }
    if advance_novice_progress(db, user_id, NOVICE_PROGRESS_PER_WIN).await? {
        info!(
            "[User] Advanced novice progress by {}; userId: {}",
            NOVICE_PROGRESS_PER_WIN, user_id
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float4_reads_like_jdbc() {
        assert_eq!(float4_as_java_double(0.15_f32), 0.15_f64);
        assert_eq!(float4_as_java_double(0.5), 0.5);
    }
}
