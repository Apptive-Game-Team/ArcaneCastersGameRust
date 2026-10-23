use super::{
    custom_battle_request::{CustomBattleRequest, ENGINE_REVISION, OBSERVATION_SCHEMA},
    custom_battle_service::CustomBattleService,
    local_token_jwt_decoder::LOCAL_PLAYER_SCOPE,
};
use crate::{app_state::AppState, auth::config::web_security_config::RequestContext};
use axum::{
    Json, Router,
    extract::Path,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    frame: i32,
    action: usize,
}

fn permitted(c: &RequestContext, h: &HeaderMap, port: u16) -> bool {
    c.principal.as_ref().is_some_and(|p|p.has_authority(LOCAL_PLAYER_SCOPE))
        && h.get("host").and_then(|v|v.to_str().ok())==Some(format!("127.0.0.1:{port}").as_str())
        // 브라우저는 봇 서비스만 호출합니다. 서버 제어 경로로 직접 교차 출처 요청을 받지 않습니다.
        && !h.contains_key("origin")
}

pub fn routes(service: Arc<CustomBattleService>, port: u16) -> Router<AppState> {
    let status = service.clone();
    let create = service.clone();
    let observe = service.clone();
    let action = service.clone();
    Router::new()
    .route("/api/local/custom-battle/status",get(move|c:RequestContext,h:HeaderMap|async move {
        if !permitted(&c,&h,port) {return StatusCode::FORBIDDEN.into_response()}
        Json(json!({"engineRevision":ENGINE_REVISION,"staticSha256":status.hash,"observationSchema":OBSERVATION_SCHEMA,
            "active":!status.sessions.get_session_entries().is_empty()})).into_response()
    }))
    .route("/api/local/custom-battle",post(move|c:RequestContext,h:HeaderMap,Json(r):Json<CustomBattleRequest>|async move {
        if !permitted(&c,&h,port) {return StatusCode::FORBIDDEN.into_response()}
        blocking(move||create.create(r)).await
    }))
    .route("/api/local/custom-battle/{id}/observation",get(move|c:RequestContext,h:HeaderMap,Path(id):Path<String>|async move {
        if !permitted(&c,&h,port) {return StatusCode::FORBIDDEN.into_response()}
        blocking(move||observe.observe(&id)).await
    }))
    .route("/api/local/custom-battle/{id}/action",post(move|c:RequestContext,h:HeaderMap,Path(id):Path<String>,Json(r):Json<Action>|async move {
        if !permitted(&c,&h,port) {return StatusCode::FORBIDDEN.into_response()}
        blocking(move||action.action(&id,r.frame,r.action)).await
    }))
    .route("/api/local/custom-battle/{id}/close",post(move|c:RequestContext,h:HeaderMap,Path(id):Path<String>|async move {
        if !permitted(&c,&h,port) {return StatusCode::FORBIDDEN.into_response()}
        blocking(move||service.close(&id).map(|()|json!({"closed":true}))).await
    }))
}

async fn blocking(
    f: impl FnOnce() -> Result<serde_json::Value, String> + Send + 'static,
) -> Response {
    match tokio::task::spawn_blocking(f).await {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(reason)) => (StatusCode::CONFLICT, Json(json!({"error":reason}))).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
