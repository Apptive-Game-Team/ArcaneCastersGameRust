//! `/api/admin/bots`, bot persona administration for `SUPER_ADMIN` and `WORDONLINE_ADMIN`.

use async_trait::async_trait;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::get;

use crate::app_state::{AppState, HttpResult, respond};
use crate::auth::config::web_security_config::{ADMINS, RequestContext, pre_authorize};
use crate::exception::global_exception_handler::{AppError, parse_path_long};

#[async_trait]
pub trait BotPersonaHooks: Send + Sync {
    /// `GET /api/admin/bots`.
    async fn find_all(&self, _context: &RequestContext) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `GET /api/admin/bots/{id}`; 404 with an empty body when absent.
    async fn find_by_id(&self, _context: &RequestContext, _id: i64) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `POST /api/admin/bots`, body `BotPersonaRequestDto`.
    async fn create(&self, _context: &RequestContext, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `PUT /api/admin/bots/{id}`, body `BotPersonaRequestDto`.
    async fn update(&self, _context: &RequestContext, _id: i64, _body: Bytes) -> HttpResult {
        Err(AppError::NotImplemented)
    }

    /// `DELETE /api/admin/bots/{id}`; 204.
    async fn delete(&self, _context: &RequestContext, _id: i64) -> HttpResult {
        Err(AppError::NotImplemented)
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/admin/bots", get(find_all).post(create))
        .route(
            "/api/admin/bots/{id}",
            get(find_by_id).put(update).delete(delete),
        )
}

async fn find_all(State(state): State<AppState>, context: RequestContext) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.bot_persona.find_all(&context).await
    };
    respond(&context, result.await)
}

async fn find_by_id(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    let result = async {
        let id = parse_path_long("id", &id)?;
        pre_authorize(&context, &ADMINS)?;
        state.hooks.bot_persona.find_by_id(&context, id).await
    };
    respond(&context, result.await)
}

async fn create(State(state): State<AppState>, context: RequestContext, body: Bytes) -> Response {
    let result = async {
        pre_authorize(&context, &ADMINS)?;
        state.hooks.bot_persona.create(&context, body).await
    };
    respond(&context, result.await)
}

async fn update(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let result = async {
        let id = parse_path_long("id", &id)?;
        pre_authorize(&context, &ADMINS)?;
        state.hooks.bot_persona.update(&context, id, body).await
    };
    respond(&context, result.await)
}

async fn delete(
    State(state): State<AppState>,
    context: RequestContext,
    Path(id): Path<String>,
) -> Response {
    let result = async {
        let id = parse_path_long("id", &id)?;
        pre_authorize(&context, &ADMINS)?;
        state.hooks.bot_persona.delete(&context, id).await
    };
    respond(&context, result.await)
}

/// `BotPersonaController` over `BotPersonaService`.
pub struct BotPersonaController {
    store: std::sync::Arc<dyn crate::store::GameStore>,
}

impl BotPersonaController {
    pub fn new(store: std::sync::Arc<dyn crate::store::GameStore>) -> Self {
        Self { store }
    }
}

mod persona_mapping {
    use ac_data::bot::bot_persona::{
        BotBrainType as BrainType, BotPersona, BotPersonaRequest, BotTemperament as Temperament,
        BotTier as Tier,
    };
    use ac_protocol::bot::domain::bot_brain_type::BotBrainType;
    use ac_protocol::bot::domain::bot_temperament::BotTemperament;
    use ac_protocol::bot::domain::bot_tier::BotTier;
    use ac_protocol::bot::dto::bot_persona_request_dto::BotPersonaRequestDto;
    use ac_protocol::bot::dto::bot_persona_response_dto::BotPersonaResponseDto;

    use crate::exception::global_exception_handler::AppError;

    fn tier_to_wire(tier: Tier) -> BotTier {
        match tier {
            Tier::Hospitality => BotTier::Hospitality,
            Tier::Intro => BotTier::Intro,
            Tier::Beginner => BotTier::Beginner,
            Tier::Intermediate => BotTier::Intermediate,
            Tier::Advanced => BotTier::Advanced,
            Tier::Elite => BotTier::Elite,
        }
    }

    fn tier_from_wire(tier: BotTier) -> Tier {
        match tier {
            BotTier::Hospitality => Tier::Hospitality,
            BotTier::Intro => Tier::Intro,
            BotTier::Beginner => Tier::Beginner,
            BotTier::Intermediate => Tier::Intermediate,
            BotTier::Advanced => Tier::Advanced,
            BotTier::Elite => Tier::Elite,
        }
    }

    fn temperament_to_wire(temperament: Temperament) -> BotTemperament {
        match temperament {
            Temperament::Warm => BotTemperament::Warm,
            Temperament::Smug => BotTemperament::Smug,
            Temperament::Timid => BotTemperament::Timid,
            Temperament::Stoic => BotTemperament::Stoic,
        }
    }

    fn temperament_from_wire(temperament: BotTemperament) -> Temperament {
        match temperament {
            BotTemperament::Warm => Temperament::Warm,
            BotTemperament::Smug => Temperament::Smug,
            BotTemperament::Timid => Temperament::Timid,
            BotTemperament::Stoic => Temperament::Stoic,
        }
    }

    fn brain_type_to_wire(brain_type: BrainType) -> BotBrainType {
        match brain_type {
            BrainType::Rule => BotBrainType::Rule,
            BrainType::Jev => BotBrainType::Jev,
            BrainType::Openrouter => BotBrainType::Openrouter,
        }
    }

    fn brain_type_from_wire(brain_type: BotBrainType) -> BrainType {
        match brain_type {
            BotBrainType::Rule => BrainType::Rule,
            BotBrainType::Jev => BrainType::Jev,
            BotBrainType::Openrouter => BrainType::Openrouter,
        }
    }

    pub fn to_response(persona: BotPersona) -> BotPersonaResponseDto {
        // `normalizedTemperament`, `normalizedBrainType` and `normalizedLlmModel`.
        let llm_model = persona.normalized_llm_model();
        let brain_type = brain_type_to_wire(persona.normalized_brain_type());
        BotPersonaResponseDto {
            user_id: persona.user_id,
            name: Some(persona.name),
            tier: Some(tier_to_wire(persona.tier)),
            thinking_time_ms: persona.thinking_time_ms,
            reaction_interval_frames: persona.reaction_interval_frames,
            counter_aggression: persona.counter_aggression,
            enabled: persona.enabled,
            hospitality: persona.hospitality,
            temperament: Some(temperament_to_wire(persona.temperament)),
            brain_type,
            llm_model,
        }
    }

    /// Java writes a null name or tier into NOT NULL columns and fails with a 500.
    pub fn to_request(dto: BotPersonaRequestDto) -> Result<BotPersonaRequest, AppError> {
        Ok(BotPersonaRequest {
            user_id: dto.user_id,
            name: dto
                .name
                .ok_or_else(|| AppError::internal("bot persona name is null"))?,
            tier: tier_from_wire(
                dto.tier
                    .ok_or_else(|| AppError::internal("bot persona tier is null"))?,
            ),
            thinking_time_ms: dto.thinking_time_ms,
            reaction_interval_frames: dto.reaction_interval_frames,
            counter_aggression: dto.counter_aggression,
            enabled: dto.enabled,
            hospitality: dto.hospitality,
            temperament: dto.temperament.map(temperament_from_wire),
            brain_type: dto.brain_type.map(brain_type_from_wire),
            llm_model: dto.llm_model,
        })
    }
}

fn data_error(error: ac_data::DataError) -> AppError {
    match error {
        ac_data::DataError::InvalidArgument(message) => AppError::IllegalArgument(message),
        other => AppError::internal(other),
    }
}

fn ok_json<T: serde::Serialize>(body: &T) -> axum::response::Response {
    use axum::response::IntoResponse;
    (axum::http::StatusCode::OK, axum::Json(body)).into_response()
}

#[async_trait]
impl BotPersonaHooks for BotPersonaController {
    async fn find_all(&self, _context: &RequestContext) -> HttpResult {
        let store = self.store.clone();
        let personas = crate::session::controller::session_server_controller::blocking(move || {
            store.find_all_bot_personas()
        })
        .await?
        .map_err(data_error)?;
        let body: Vec<_> = personas
            .into_iter()
            .map(persona_mapping::to_response)
            .collect();
        Ok(ok_json(&body))
    }

    async fn find_by_id(&self, _context: &RequestContext, id: i64) -> HttpResult {
        use axum::response::IntoResponse;

        let store = self.store.clone();
        let persona = crate::session::controller::session_server_controller::blocking(move || {
            store.find_bot_persona(id)
        })
        .await?
        .map_err(data_error)?;
        Ok(match persona {
            Some(persona) => ok_json(&persona_mapping::to_response(persona)),
            None => axum::http::StatusCode::NOT_FOUND.into_response(),
        })
    }

    async fn create(&self, _context: &RequestContext, body: Bytes) -> HttpResult {
        let request = persona_mapping::to_request(
            crate::exception::global_exception_handler::read_json_body(&body)?,
        )?;
        let store = self.store.clone();
        let persona = crate::session::controller::session_server_controller::blocking(move || {
            store.create_bot_persona(&request)
        })
        .await?
        .map_err(data_error)?;
        Ok(ok_json(&persona_mapping::to_response(persona)))
    }

    async fn update(&self, _context: &RequestContext, id: i64, body: Bytes) -> HttpResult {
        let request = persona_mapping::to_request(
            crate::exception::global_exception_handler::read_json_body(&body)?,
        )?;
        let store = self.store.clone();
        let persona = crate::session::controller::session_server_controller::blocking(move || {
            store.update_bot_persona(id, &request)
        })
        .await?
        .map_err(data_error)?;
        Ok(ok_json(&persona_mapping::to_response(persona)))
    }

    async fn delete(&self, _context: &RequestContext, id: i64) -> HttpResult {
        use axum::response::IntoResponse;

        let store = self.store.clone();
        crate::session::controller::session_server_controller::blocking(move || {
            store.delete_bot_persona(id)
        })
        .await?
        .map_err(data_error)?;
        Ok(axum::http::StatusCode::NO_CONTENT.into_response())
    }
}
