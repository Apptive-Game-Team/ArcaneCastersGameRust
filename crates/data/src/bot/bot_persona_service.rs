use sqlx::PgPool;

use crate::bot::bot_persona::{
    BotPersona, BotPersonaRequest, BotTemperament, is_bot, require_bot_user_id,
};
use crate::bot::bot_persona_repository as repository;
use crate::error::{DataError, DataResult};

pub async fn find_all(pool: &PgPool) -> DataResult<Vec<BotPersona>> {
    repository::find_all(pool).await
}

pub async fn find_enabled(pool: &PgPool) -> DataResult<Vec<BotPersona>> {
    Ok(find_all(pool)
        .await?
        .into_iter()
        .filter(|persona| persona.enabled)
        .collect())
}

/// `pick` receives the number of enabled personas and returns an index below it, so the caller
/// owns the randomness (the context RNG, a seeded one in tests).
pub async fn find_random_enabled(
    pool: &PgPool,
    pick: impl FnOnce(usize) -> usize,
) -> DataResult<Option<BotPersona>> {
    let mut enabled = find_enabled(pool).await?;
    if enabled.is_empty() {
        return Ok(None);
    }
    let index = pick(enabled.len()).min(enabled.len() - 1);
    Ok(Some(enabled.swap_remove(index)))
}

pub async fn find_by_user_id(pool: &PgPool, user_id: i64) -> DataResult<Option<BotPersona>> {
    repository::find_by_user_id(pool, user_id).await
}

pub async fn find_or_default(pool: &PgPool, user_id: i64) -> DataResult<BotPersona> {
    Ok(find_by_user_id(pool, user_id)
        .await?
        .unwrap_or_else(BotPersona::default_persona))
}

pub async fn find_by_participant_id_or_default(
    pool: &PgPool,
    participant_id: i64,
) -> DataResult<BotPersona> {
    if !is_bot(participant_id) {
        return Ok(BotPersona::default_persona());
    }
    find_or_default(pool, participant_id).await
}

fn normalize(request: &BotPersonaRequest) -> BotPersonaRequest {
    BotPersonaRequest {
        user_id: request.user_id,
        name: request.name.clone(),
        tier: request.tier,
        thinking_time_ms: request.thinking_time_ms.max(0),
        reaction_interval_frames: request.reaction_interval_frames.max(1),
        counter_aggression: request.counter_aggression.clamp(-1.0, 1.0),
        enabled: request.enabled,
        hospitality: request.hospitality,
        temperament: Some(request.temperament.unwrap_or(BotTemperament::Warm)),
    }
}

// The three writers are @Transactional in Java: one transaction each.

pub async fn create(pool: &PgPool, request: &BotPersonaRequest) -> DataResult<BotPersona> {
    require_bot_user_id(request.user_id)?;
    let mut tx = pool.begin().await?;
    let persona = repository::create(&mut tx, &normalize(request)).await?;
    tx.commit().await?;
    Ok(persona)
}

pub async fn update(
    pool: &PgPool,
    user_id: i64,
    request: &BotPersonaRequest,
) -> DataResult<BotPersona> {
    require_bot_user_id(user_id)?;
    if request.user_id != user_id {
        return Err(DataError::InvalidArgument(
            "Bot user ID cannot be changed.".to_string(),
        ));
    }
    let mut tx = pool.begin().await?;
    if repository::update(&mut *tx, user_id, &normalize(request)).await? == 0 {
        return Err(DataError::InvalidArgument(format!(
            "Bot persona not found: {user_id}"
        )));
    }
    let persona = repository::find_by_user_id(&mut *tx, user_id)
        .await?
        .ok_or_else(|| DataError::InvalidArgument(format!("Bot persona not found: {user_id}")))?;
    tx.commit().await?;
    Ok(persona)
}

pub async fn delete(pool: &PgPool, user_id: i64) -> DataResult<()> {
    require_bot_user_id(user_id)?;
    if repository::delete(pool, user_id).await? == 0 {
        return Err(DataError::InvalidArgument(format!(
            "Bot persona not found: {user_id}"
        )));
    }
    Ok(())
}
