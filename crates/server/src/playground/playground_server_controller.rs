//! `POST /api/server/playgrounds`, called by the admin server to open a playground.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::response::Response;
use axum::routing::post;

use crate::app_state::{AppState, respond};
use crate::auth::config::web_security_config::{RequestContext, WORDONLINE_SERVER, pre_authorize};

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/server/playgrounds", post(create))
}

async fn create(State(state): State<AppState>, context: RequestContext, body: Bytes) -> Response {
    let result = async {
        pre_authorize(&context, &[WORDONLINE_SERVER])?;
        state.hooks.playground.create(&context, body).await
    };
    respond(&context, result.await)
}
