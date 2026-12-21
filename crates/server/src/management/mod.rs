//! The management server on `MANAGEMENT_PORT`: `/actuator/health` and `/actuator/prometheus`,
//! both unauthenticated. The port must stay reachable only from the Prometheus host.

use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};

use crate::config::application_properties::APPLICATION_NAME;

const ACTUATOR_JSON: &str = "application/vnd.spring-boot.actuator.v3+json";
const PROMETHEUS_TEXT: &str = "text/plain; version=0.0.4; charset=utf-8";

/// Filled in by the data track: Java's health includes the datasource check.
#[async_trait]
pub trait HealthHooks: Send + Sync {
    async fn is_up(&self) -> bool {
        true
    }
}

/// Installs the global metrics recorder with the `application` tag on every series, and
/// registers the process metrics. Call once per process.
pub fn install_recorder() -> anyhow::Result<PrometheusHandle> {
    let handle = PrometheusBuilder::new()
        .add_global_label("application", APPLICATION_NAME)
        .install_recorder()?;
    #[cfg(feature = "process-metrics")]
    metrics_process::Collector::default().describe();
    metrics::describe_gauge!(
        "process_uptime_seconds",
        metrics::Unit::Seconds,
        "The uptime of the process"
    );
    Ok(handle)
}

#[derive(Clone)]
pub struct ManagementState {
    prometheus: PrometheusHandle,
    health: Arc<dyn HealthHooks>,
    #[cfg(feature = "process-metrics")]
    collector: Arc<metrics_process::Collector>,
    started_at: Instant,
}

impl ManagementState {
    pub fn new(prometheus: PrometheusHandle, health: Arc<dyn HealthHooks>) -> ManagementState {
        ManagementState {
            prometheus,
            health,
            #[cfg(feature = "process-metrics")]
            collector: Arc::new(metrics_process::Collector::default()),
            started_at: Instant::now(),
        }
    }
}

pub fn routes(state: ManagementState) -> Router {
    Router::new()
        .route("/actuator/health", get(health))
        .route("/actuator/prometheus", get(prometheus))
        .with_state(state)
}

async fn health(State(state): State<ManagementState>) -> Response {
    let (status, body) = if state.health.is_up().await {
        (StatusCode::OK, r#"{"status":"UP"}"#)
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, r#"{"status":"DOWN"}"#)
    };
    (status, [(CONTENT_TYPE, ACTUATOR_JSON)], body).into_response()
}

async fn prometheus(State(state): State<ManagementState>) -> Response {
    #[cfg(feature = "process-metrics")]
    state.collector.collect();
    metrics::gauge!("process_uptime_seconds").set(state.started_at.elapsed().as_secs_f64());
    ([(CONTENT_TYPE, PROMETHEUS_TEXT)], state.prometheus.render()).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    struct Down;

    #[async_trait]
    impl HealthHooks for Down {
        async fn is_up(&self) -> bool {
            false
        }
    }

    struct Up;

    impl HealthHooks for Up {}

    fn handle() -> PrometheusHandle {
        PrometheusBuilder::new()
            .add_global_label("application", APPLICATION_NAME)
            .build_recorder()
            .handle()
    }

    async fn get_body(router: Router, path: &str) -> (StatusCode, String) {
        let response = router
            .oneshot(
                axum::http::Request::get(path)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn health_answers_like_spring_actuator() {
        let router = routes(ManagementState::new(handle(), Arc::new(Up)));
        assert_eq!(
            get_body(router, "/actuator/health").await,
            (StatusCode::OK, r#"{"status":"UP"}"#.to_string())
        );
        let router = routes(ManagementState::new(handle(), Arc::new(Down)));
        assert_eq!(
            get_body(router, "/actuator/health").await.0,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[tokio::test]
    async fn prometheus_endpoint_renders_and_other_paths_are_absent() {
        let router = routes(ManagementState::new(handle(), Arc::new(Up)));
        assert_eq!(
            get_body(router.clone(), "/actuator/prometheus").await.0,
            StatusCode::OK
        );
        assert_eq!(
            get_body(router, "/actuator/env").await.0,
            StatusCode::NOT_FOUND
        );
    }
}
