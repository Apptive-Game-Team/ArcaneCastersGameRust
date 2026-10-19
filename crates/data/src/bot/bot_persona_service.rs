use std::collections::HashMap;

use sqlx::PgPool;

use crate::bot::bot_persona::{
    BotBrainType, BotPersona, BotPersonaRequest, BotTemperament, LLM_MODEL_MAX_LENGTH, is_bot,
    normalize_llm_model, require_bot_user_id,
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

/// Personas a match may use now: see `bot_persona_repository::find_matchable`.
pub async fn find_matchable(pool: &PgPool) -> DataResult<Vec<BotPersona>> {
    repository::find_matchable(pool).await
}

/// Mmr per user id for the ids that have a `users` row; the others are left out.
pub async fn find_mmr_by_user_ids(
    pool: &PgPool,
    user_ids: &[i64],
) -> DataResult<HashMap<i64, i32>> {
    repository::find_mmr_by_user_ids(pool, user_ids).await
}

/// `pick` receives the number of matchable personas and returns an index below it, so the caller
/// owns the randomness (the context RNG, a seeded one in tests).
pub async fn find_random_matchable(
    pool: &PgPool,
    pick: impl FnOnce(usize) -> usize,
) -> DataResult<Option<BotPersona>> {
    let mut matchable = find_matchable(pool).await?;
    if matchable.is_empty() {
        return Ok(None);
    }
    let index = pick(matchable.len()).min(matchable.len() - 1);
    Ok(Some(matchable.swap_remove(index)))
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

fn normalize(request: &BotPersonaRequest) -> DataResult<BotPersonaRequest> {
    Ok(BotPersonaRequest {
        user_id: request.user_id,
        name: request.name.clone(),
        tier: request.tier,
        thinking_time_ms: request.thinking_time_ms.max(0),
        reaction_interval_frames: request.reaction_interval_frames.max(1),
        counter_aggression: request.counter_aggression.clamp(-1.0, 1.0),
        enabled: request.enabled,
        hospitality: request.hospitality,
        temperament: Some(request.temperament.unwrap_or(BotTemperament::Warm)),
        brain_type: Some(request.brain_type.unwrap_or(BotBrainType::Rule)),
        llm_model: normalize_request_llm_model(request.llm_model.as_deref())?,
    })
}

fn normalize_request_llm_model(llm_model: Option<&str>) -> DataResult<Option<String>> {
    let normalized = normalize_llm_model(llm_model);
    if let Some(model) = &normalized
        && model.encode_utf16().count() > LLM_MODEL_MAX_LENGTH
    {
        return Err(DataError::InvalidArgument(format!(
            "LLM model name must be at most {LLM_MODEL_MAX_LENGTH} characters."
        )));
    }
    Ok(normalized)
}

// The three writers are @Transactional in Java: one transaction each.

pub async fn create(pool: &PgPool, request: &BotPersonaRequest) -> DataResult<BotPersona> {
    require_bot_user_id(request.user_id)?;
    let mut tx = pool.begin().await?;
    let persona = repository::create(&mut tx, &normalize(request)?).await?;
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
    if repository::update(&mut *tx, user_id, &normalize(request)?).await? == 0 {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::bot_persona::BotTier;

    fn request(brain_type: Option<BotBrainType>, llm_model: Option<&str>) -> BotPersonaRequest {
        BotPersonaRequest {
            user_id: -7,
            name: "Bot".to_string(),
            tier: BotTier::Beginner,
            thinking_time_ms: 250,
            reaction_interval_frames: 8,
            counter_aggression: 0.25,
            enabled: Some(true),
            hospitality: Some(false),
            temperament: Some(BotTemperament::Warm),
            brain_type,
            llm_model: llm_model.map(str::to_string),
        }
    }

    #[test]
    fn normalizes_the_brain_choice_on_create() {
        let saved = normalize(&request(None, Some("  jev-pro "))).unwrap();
        assert_eq!(saved.brain_type, Some(BotBrainType::Rule));
        assert_eq!(saved.llm_model.as_deref(), Some("jev-pro"));
    }

    #[test]
    fn rejects_a_model_name_longer_than_the_column() {
        let error = normalize(&request(
            Some(BotBrainType::Openrouter),
            Some(&"m".repeat(101)),
        ))
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            DataError::InvalidArgument(
                "LLM model name must be at most 100 characters.".to_string()
            )
            .to_string()
        );
        assert!(normalize(&request(None, Some(&"m".repeat(100)))).is_ok());
        // Length counts UTF-16 units like Java: 50 astral characters are 100 units, 51 are 102.
        assert!(normalize(&request(None, Some(&"😀".repeat(50)))).is_ok());
        assert!(normalize(&request(None, Some(&"😀".repeat(51)))).is_err());
    }
}
