use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::response::Response;
use axum::routing::post;

use crate::app_state::AppState;
use crate::auth::config::web_security_config::{RequestContext, WORDONLINE_SERVER, pre_authorize};

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/server/tutorial/battles", post(create))
}

async fn create(State(state): State<AppState>, context: RequestContext, body: Bytes) -> Response {
    if let Err(error) = pre_authorize(&context, &[WORDONLINE_SERVER]) {
        return error.into_response_for(context.locale);
    }
    state.hooks.tutorial.create(&context, body).await
}
