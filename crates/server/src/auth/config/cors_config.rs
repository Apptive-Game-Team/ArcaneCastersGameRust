//! CORS, after `CorsConfig` applied by Spring Security's `CorsFilter` (`DefaultCorsProcessor`).
//!
//! Allowed origins are the patterns below, every method and header, credentials allowed. A
//! request from any other origin is rejected with 403 `Invalid CORS request`, which also
//! covers the `/ws` handshake from a browser: the endpoint's own `setAllowedOrigins("*")` only
//! runs after this filter.

use axum::extract::Request;
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_MAX_AGE, ACCESS_CONTROL_REQUEST_HEADERS,
    ACCESS_CONTROL_REQUEST_METHOD, HOST, ORIGIN, VARY,
};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

pub const ALLOWED_ORIGIN_PATTERNS: [&str; 11] = [
    "http://localhost:*",
    "https://word-online.yunseong.dev",
    "https://apptive-game-team.github.io",
    "https://word-online.vercel.app",
    "https://word-online.apps.tossmini.com",
    "https://word-online.private-apps.tossmini.com",
    "https://team6515.itch.io",
    "https://html-classic.itch.zone",
    "https://assets-production.game-ping.kr",
    "https://www.game-ping.kr",
    "https://arcanecasters.theevilent.com",
];

/// Spring's `CorsConfiguration.OriginPattern`: `*` matches any run of characters.
pub fn is_allowed_origin(origin: &str) -> bool {
    let origin = origin.trim().trim_end_matches('/');
    ALLOWED_ORIGIN_PATTERNS
        .iter()
        .any(|pattern| matches_pattern(pattern, origin))
}

fn matches_pattern(pattern: &str, value: &str) -> bool {
    if !pattern.contains('*') {
        return pattern.eq_ignore_ascii_case(value);
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    let mut rest = value;
    for (index, part) in parts.iter().enumerate() {
        if index == 0 {
            let Some(stripped) = rest.strip_prefix(part) else {
                return false;
            };
            rest = stripped;
        } else if index == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(position) = rest.find(part) else {
                return false;
            };
            rest = &rest[position + part.len()..];
        }
    }
    rest.is_empty()
}

/// `CorsUtils.isCorsRequest`: an `Origin` header that differs from the request's own scheme,
/// host and port. The app listens on plain HTTP, so the request scheme is `http`.
fn is_cors_request(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(ORIGIN).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Some(host) = headers.get(HOST).and_then(|v| v.to_str().ok()) else {
        return true;
    };
    let Some((scheme, authority)) = origin.split_once("://") else {
        return true;
    };
    let default_port = |scheme: &str| {
        if scheme.eq_ignore_ascii_case("https") {
            443
        } else {
            80
        }
    };
    let split = |authority: &str, fallback: u16| -> (String, u16) {
        match authority.rsplit_once(':') {
            Some((name, port)) if !name.ends_with(']') || authority.starts_with('[') => {
                match port.parse::<u16>() {
                    Ok(port) => (name.to_ascii_lowercase(), port),
                    Err(_) => (authority.to_ascii_lowercase(), fallback),
                }
            }
            _ => (authority.to_ascii_lowercase(), fallback),
        }
    };
    let (origin_host, origin_port) = split(authority.trim_end_matches('/'), default_port(scheme));
    let (request_host, request_port) = split(host, 80);
    !(scheme.eq_ignore_ascii_case("http")
        && origin_host == request_host
        && origin_port == request_port)
}

pub async fn cors_filter(request: Request, next: Next) -> Response {
    let headers = request.headers();
    if !is_cors_request(headers) {
        let mut response = next.run(request).await;
        add_vary(response.headers_mut());
        return response;
    }

    let origin = headers
        .get(ORIGIN)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !is_allowed_origin(&origin) {
        let mut response = (StatusCode::FORBIDDEN, "Invalid CORS request").into_response();
        add_vary(response.headers_mut());
        return response;
    }

    let preflight =
        request.method() == Method::OPTIONS && headers.contains_key(ACCESS_CONTROL_REQUEST_METHOD);
    if preflight {
        let mut response = StatusCode::OK.into_response();
        let out = response.headers_mut();
        add_vary(out);
        insert(out, ACCESS_CONTROL_ALLOW_ORIGIN, &origin);
        if let Some(method) = headers.get(ACCESS_CONTROL_REQUEST_METHOD) {
            out.insert(ACCESS_CONTROL_ALLOW_METHODS, method.clone());
        }
        let requested_headers: Vec<String> = headers
            .get_all(ACCESS_CONTROL_REQUEST_HEADERS)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
        if !requested_headers.is_empty() {
            insert(
                out,
                ACCESS_CONTROL_ALLOW_HEADERS,
                &requested_headers.join(", "),
            );
        }
        out.insert(
            ACCESS_CONTROL_ALLOW_CREDENTIALS,
            HeaderValue::from_static("true"),
        );
        out.insert(ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("1800"));
        return response;
    }

    let mut response = next.run(request).await;
    let out = response.headers_mut();
    add_vary(out);
    if !out.contains_key(ACCESS_CONTROL_ALLOW_ORIGIN) {
        insert(out, ACCESS_CONTROL_ALLOW_ORIGIN, &origin);
        out.insert(
            ACCESS_CONTROL_ALLOW_CREDENTIALS,
            HeaderValue::from_static("true"),
        );
    }
    response
}

fn insert(headers: &mut HeaderMap, name: axum::http::HeaderName, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        headers.insert(name, value);
    }
}

fn add_vary(headers: &mut HeaderMap) {
    for value in [
        "Origin",
        "Access-Control-Request-Method",
        "Access-Control-Request-Headers",
    ] {
        let present = headers
            .get_all(VARY)
            .iter()
            .any(|existing| existing.to_str().is_ok_and(|v| v.contains(value)));
        if !present {
            headers.append(VARY, HeaderValue::from_static(value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_patterns_match_like_spring() {
        assert!(is_allowed_origin("http://localhost:5173"));
        assert!(is_allowed_origin("https://html-classic.itch.zone"));
        assert!(is_allowed_origin("https://ArcaneCasters.theevilent.com"));
        assert!(!is_allowed_origin("http://localhost"));
        assert!(!is_allowed_origin("https://evil.example"));
        assert!(!is_allowed_origin("https://team6515.itch.io.evil.example"));
    }

    #[test]
    fn same_origin_is_not_a_cors_request() {
        let mut headers = HeaderMap::new();
        headers.insert(HOST, HeaderValue::from_static("game.example:7777"));
        headers.insert(ORIGIN, HeaderValue::from_static("http://game.example:7777"));
        assert!(!is_cors_request(&headers));
        headers.insert(ORIGIN, HeaderValue::from_static("https://game.example"));
        assert!(is_cors_request(&headers));
    }
}
