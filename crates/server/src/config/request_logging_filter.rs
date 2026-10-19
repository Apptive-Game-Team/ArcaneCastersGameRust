//! Logs the start and end of every HTTP request that passed the security chain.

use std::net::SocketAddr;
use std::time::Instant;

use axum::extract::{ConnectInfo, Request};
use axum::http::header::USER_AGENT;
use axum::middleware::Next;
use axum::response::Response;

pub async fn request_logging_filter(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let uri = request.uri().path().to_string();
    let ip = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip().to_string())
        .unwrap_or_else(|| "unknown".to_string());
    let user_agent = request
        .headers()
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("Unknown")
        .to_string();
    tracing::info!("[Request Start] method={method}, uri={uri}, ip={ip}, userAgent={user_agent}");
    let started_at = Instant::now();
    let response = next.run(request).await;
    tracing::info!(
        "[Request End] method={method}, uri={uri}, duration={}ms",
        started_at.elapsed().as_millis()
    );
    response
}
