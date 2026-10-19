//! `MagicPreviewControllerSecurityTest` and the response shape of `/api/server/magic-previews`.

mod support;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use ac_game_server::app_state::AppHooks;
use ac_game_server::preview::magic_preview_service::{
    MagicPreviewService, PreviewClipRecorder, PreviewInputSource, PreviewMagicSource, hash,
};
use ac_game_server::preview::preview_properties::PreviewProperties;
use ac_game_server::preview::preview_recorder::PreviewFailure;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::magic::magic::BoundMagic;
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use support::{admin_token, player_token, server_token, start_app};
use tower::ServiceExt;

struct NoInputs;

impl PreviewInputSource for NoInputs {
    fn snapshot(&self) -> anyhow::Result<BTreeMap<String, f64>> {
        Ok(BTreeMap::new())
    }
}

struct FireShotOnly;

impl PreviewMagicSource for FireShotOnly {
    fn get_all_magics(&self) -> Vec<Arc<BoundMagic>> {
        let implementation = MagicRegistry::standard().get_bean("fire_shot").unwrap();
        vec![Arc::new(BoundMagic::new(
            1,
            "fire_shot",
            ElementType::Fire,
            implementation,
        ))]
    }
}

struct FixedRecorder;

const CLIP: &[u8] = br#"{"version":2,"magic":"fire_shot"}"#;

impl PreviewClipRecorder for FixedRecorder {
    fn record(
        &self,
        _name: &str,
        _inputs: &BTreeMap<String, f64>,
        _magics: &BTreeMap<String, Arc<BoundMagic>>,
        _cancel: &AtomicBool,
    ) -> Result<Vec<u8>, PreviewFailure> {
        Ok(CLIP.to_vec())
    }
}

fn ready_service() -> MagicPreviewService {
    let service = MagicPreviewService::new(
        Arc::new(NoInputs),
        Arc::new(FireShotOnly),
        Arc::new(FixedRecorder),
        PreviewProperties {
            max_objects: 512,
            max_ticks: 600,
            max_clip_bytes: 4 * 1024 * 1024,
        },
    );
    service.warm_up();
    let deadline = Instant::now() + Duration::from_secs(5);
    while service.catalog().status.as_deref() != Some("ready") {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    service
}

async fn get(
    router: &axum::Router,
    path: &str,
    token: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut builder = Request::get(path).header("accept-language", "en");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let response = router
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, headers, body.to_vec())
}

#[tokio::test]
async fn service_authority_is_required_even_though_server_routes_pass_the_http_filter() {
    let service = ready_service();
    let mut hooks = AppHooks::default();
    ac_game_server::preview::install(&mut hooks, service.clone());
    let app = start_app(hooks, &[]).await;
    let revision = service.catalog().revision.unwrap();
    let recording_path = format!("/api/server/magic-previews/fire_shot?revision={revision}");

    for token in [None, Some(player_token(7)), Some(admin_token(7))] {
        let (status, _, _) = get(&app.router, "/api/server/magic-previews", token.as_deref()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _, _) = get(&app.router, &recording_path, token.as_deref()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    let token = server_token();
    let (status, headers, body) =
        get(&app.router, "/api/server/magic-previews", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(headers["retry-after"], "5");
    let catalog: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(catalog["status"], "ready");
    assert_eq!(
        catalog["magics"],
        serde_json::json!([{"name": "fire_shot", "hash": hash(CLIP), "bytes": CLIP.len(), "available": true}])
    );

    let (status, headers, body) = get(&app.router, &recording_path, Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, CLIP);
    assert_eq!(headers["content-type"], "application/json");
    assert_eq!(headers["cache-control"], "no-store");
    assert_eq!(headers["etag"], format!("\"{}\"", hash(CLIP)).as_str());

    // ResponseStatusException reaches Java's catch-all handler: 500 error.internal.
    let (status, _, _) = get(
        &app.router,
        "/api/server/magic-previews/fire_shot?revision=old",
        Some(&token),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let (status, _, _) = get(
        &app.router,
        &format!("/api/server/magic-previews/missing?revision={revision}"),
        Some(&token),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    service.close();
}
