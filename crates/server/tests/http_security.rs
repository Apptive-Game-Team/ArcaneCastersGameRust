//! The filter chain and method security of the public app, against a fake account server.

mod support;

use ac_game_server::app_state::AppHooks;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use support::{admin_token, expired_token, player_token, server_token, start_app};
use tower::ServiceExt;

async fn call(
    router: &axum::Router,
    request: Request<Body>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, headers, String::from_utf8(body.to_vec()).unwrap())
}

fn get(path: &str, token: Option<&str>) -> Request<Body> {
    let mut builder = Request::get(path).header("accept-language", "en");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    builder.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn healthcheck_is_open() {
    let app = start_app(AppHooks::default(), &[]).await;
    let (status, _, body) = call(&app.router, get("/healthcheck", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "OK ac-game");
}

#[tokio::test]
async fn permit_all_routes_still_run_method_security() {
    let app = start_app(AppHooks::default(), &[]).await;
    let (status, headers, body) = call(&app.router, get("/api/server/game-sessions", None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers["content-type"], "text/plain;charset=UTF-8");
    assert_eq!(body, "Unauthorized.");

    let token = player_token(7);
    let (status, _, _) = call(&app.router, get("/api/server/game-sessions", Some(&token))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let token = server_token();
    let (status, _, _) = call(&app.router, get("/api/server/game-sessions", Some(&token))).await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
}

#[tokio::test]
async fn korean_is_the_default_locale() {
    let app = start_app(AppHooks::default(), &[]).await;
    let request = Request::get("/api/debug/magics")
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = call(&app.router, request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, "인증되지 않았습니다.");
}

#[tokio::test]
async fn an_invalid_token_is_rejected_before_any_route() {
    let app = start_app(AppHooks::default(), &[]).await;
    for token in ["not-a-jwt".to_string(), expired_token()] {
        let (status, _, body) = call(&app.router, get("/healthcheck", Some(&token))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body, "");
    }
}

#[tokio::test]
async fn protected_routes_need_authentication_then_authority() {
    let app = start_app(AppHooks::default(), &[]).await;
    let (status, _, body) = call(&app.router, get("/api/admin/bots", None)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, "");

    let token = player_token(7);
    let (status, _, body) = call(&app.router, get("/api/admin/bots", Some(&token))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, "Unauthorized.");

    let token = admin_token(7);
    let (status, _, _) = call(&app.router, get("/api/admin/bots", Some(&token))).await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
    let (status, _, _) = call(&app.router, get("/api/admin/bots/abc", Some(&token))).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn unmapped_paths_answer_like_spring() {
    let app = start_app(AppHooks::default(), &[]).await;
    let (status, _, _) = call(&app.router, get("/api/users", None)).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let (status, _, _) = call(&app.router, get("/nowhere", None)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let token = player_token(1);
    let (status, _, body) = call(&app.router, get("/nowhere", Some(&token))).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, "Internal server error.");
    let request = Request::delete("/healthcheck").body(Body::empty()).unwrap();
    let (status, _, _) = call(&app.router, request).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn playground_routes_follow_the_flag() {
    let token = admin_token(7);
    let enabled = start_app(AppHooks::default(), &[]).await;
    let (status, _, _) = call(
        &enabled.router,
        get("/api/dev/playgrounds/p1/magics", Some(&token)),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED);

    let disabled = start_app(AppHooks::default(), &[("PLAYGROUND_ENABLED", "false")]).await;
    let (status, _, _) = call(
        &disabled.router,
        get("/api/dev/playgrounds/p1/magics", Some(&token)),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn cors_allows_the_listed_origins_only() {
    let app = start_app(AppHooks::default(), &[]).await;
    let preflight = Request::options("/api/server/game-sessions")
        .header("origin", "https://html-classic.itch.zone")
        .header("access-control-request-method", "POST")
        .header(
            "access-control-request-headers",
            "authorization, content-type",
        )
        .body(Body::empty())
        .unwrap();
    let (status, headers, _) = call(&app.router, preflight).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers["access-control-allow-origin"],
        "https://html-classic.itch.zone"
    );
    assert_eq!(headers["access-control-allow-methods"], "POST");
    assert_eq!(
        headers["access-control-allow-headers"],
        "authorization, content-type"
    );
    assert_eq!(headers["access-control-allow-credentials"], "true");
    assert_eq!(headers["access-control-max-age"], "1800");

    let request = Request::get("/healthcheck")
        .header("origin", "http://localhost:5173")
        .body(Body::empty())
        .unwrap();
    let (status, headers, _) = call(&app.router, request).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers["access-control-allow-origin"],
        "http://localhost:5173"
    );

    let request = Request::get("/healthcheck")
        .header("origin", "https://evil.example")
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = call(&app.router, request).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, "Invalid CORS request");
}
