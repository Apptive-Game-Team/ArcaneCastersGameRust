//! Outbound calls to the lobby about sessions owned by this process.
//!
//! Match tickets live in the lobby's Redis, so a session that ends here leaves the ticket stuck
//! in `MATCHED` until the lobby is told. The lobby also runs a reconciler, which makes this
//! notification a latency optimisation rather than a correctness requirement: every failure is
//! swallowed and logged, and attempts are bounded by a short timeout so a dead lobby cannot hold
//! the session teardown open.

use std::sync::Arc;

use reqwest::StatusCode;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};

use crate::lobby::client::lobby_service_token_provider::LobbyServiceTokenProvider;
use crate::lobby::config::lobby_properties::LobbyProperties;
use crate::lobby::dto::session_ended_notification_dto::SessionEndedNotificationDto;
use crate::server::service::server_instance_id_provider::ServerInstanceIdProvider;

const SESSION_ENDED_PATH: &str = "/api/internal/game-sessions/{sessionId}/ended";

enum PostError {
    /// 4xx: the lobby rejected the request itself; retrying the same payload cannot help.
    Rejected(StatusCode),
    Failed(String),
}

pub struct LobbySessionClient {
    properties: LobbyProperties,
    token_provider: LobbyServiceTokenProvider,
    instance_id_provider: Arc<ServerInstanceIdProvider>,
    http_client: reqwest::Client,
}

impl LobbySessionClient {
    pub fn new(
        properties: LobbyProperties,
        instance_id_provider: Arc<ServerInstanceIdProvider>,
    ) -> LobbySessionClient {
        let http_client = reqwest::Client::builder()
            .connect_timeout(properties.request_timeout)
            .timeout(properties.request_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap_or_default();
        LobbySessionClient {
            token_provider: LobbyServiceTokenProvider::new(&properties),
            properties,
            instance_id_provider,
            http_client,
        }
    }

    /// Tells the lobby that a session finished here so it can close the match ticket. Never
    /// fails: session teardown must complete even when the lobby is unreachable.
    pub async fn notify_session_ended(&self, session_id: &str) {
        let Some(base_url) = self
            .properties
            .base_url
            .as_deref()
            .filter(|_| self.properties.has_base_url())
        else {
            tracing::warn!(
                "[Lobby] Base URL is not configured; skipping session-ended notification; sessionId: {session_id}"
            );
            return;
        };

        let uri = session_ended_uri(base_url, session_id);
        let body = SessionEndedNotificationDto {
            instance_id: self.instance_id_provider.get_instance_id().to_string(),
        };
        let max_attempts = self.properties.max_attempts;

        for attempt in 1..=max_attempts {
            match self.post(&uri, &body).await {
                Ok(()) => {
                    tracing::info!(
                        "[Lobby] Session-ended notification accepted; sessionId: {session_id}"
                    );
                    return;
                }
                Err(PostError::Rejected(status)) => {
                    tracing::warn!(
                        "[Lobby] Session-ended notification rejected; sessionId: {session_id}, status: {status}"
                    );
                    return;
                }
                Err(PostError::Failed(error)) => {
                    tracing::warn!(
                        "[Lobby] Session-ended notification failed; sessionId: {session_id}, attempt: {attempt}/{max_attempts}: {error}"
                    );
                }
            }
        }

        tracing::warn!(
            "[Lobby] Giving up on session-ended notification; sessionId: {session_id}, the lobby reconciler must close the ticket"
        );
    }

    /// outbox의 한 번 전송 결과다. 원래 placement generation을 유지하고 실패를 ack하지 않는다.
    pub async fn deliver_session_ended(&self, session_id: &str, instance_id: &str) -> bool {
        let Some(base) = self
            .properties
            .base_url
            .as_deref()
            .filter(|_| self.properties.has_base_url())
        else {
            return false;
        };
        self.post(
            &session_ended_uri(base, session_id),
            &SessionEndedNotificationDto {
                instance_id: instance_id.into(),
            },
        )
        .await
        .is_ok()
    }

    async fn post(&self, uri: &str, body: &SessionEndedNotificationDto) -> Result<(), PostError> {
        let mut request = self
            .http_client
            .post(uri)
            .header(CONTENT_TYPE, "application/json")
            .json(body);
        if let Some(token) = self.token_provider.get_token() {
            request = request.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        let response = request
            .send()
            .await
            .map_err(|error| PostError::Failed(error.to_string()))?;
        let status = response.status();
        if status.is_client_error() {
            return Err(PostError::Rejected(status));
        }
        if !status.is_success() {
            // redirect를 따라가지 않으며 로비가 수락하지 않은 응답을 outbox ack로 삼지 않는다.
            return Err(PostError::Failed(format!("status {status}")));
        }
        Ok(())
    }
}

/// `UriComponentsBuilder.path(...).buildAndExpand(sessionId).encode()`: the session id is
/// percent-encoded as a path segment.
fn session_ended_uri(base_url: &str, session_id: &str) -> String {
    let encoded: String = session_id
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'.'
            | b'_'
            | b'~'
            | b'!'
            | b'$'
            | b'&'
            | b'\''
            | b'('
            | b')'
            | b'*'
            | b'+'
            | b','
            | b';'
            | b'='
            | b':'
            | b'@' => (byte as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect();
    format!(
        "{base_url}{}",
        SESSION_ENDED_PATH.replace("{sessionId}", &encoded)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_session_ended_path() {
        assert_eq!(
            session_ended_uri("http://lobby:8080", "session-1"),
            "http://lobby:8080/api/internal/game-sessions/session-1/ended"
        );
        assert_eq!(
            session_ended_uri("http://lobby", "a b/c"),
            "http://lobby/api/internal/game-sessions/a%20b%2Fc/ended"
        );
    }
    #[tokio::test]
    async fn redirects_are_not_acknowledged_or_followed_by_the_outbox_sender() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        for code in [301, 302, 307, 308, 200, 204] {
            let calls = Arc::new(AtomicUsize::new(0));
            let seen = calls.clone();
            let router = axum::Router::new().route(
                "/api/internal/game-sessions/outbox-http/ended",
                axum::routing::post(move || {
                    let seen = seen.clone();
                    async move {
                        seen.fetch_add(1, Ordering::SeqCst);
                        (
                            axum::http::StatusCode::from_u16(code).unwrap(),
                            [("Location", "http://127.0.0.1:1/never-follow")],
                        )
                    }
                }),
            );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            let client = LobbySessionClient::new(
                LobbyProperties::new(
                    Some(base),
                    None,
                    Some(std::time::Duration::from_secs(1)),
                    Some(1),
                ),
                Arc::new(ServerInstanceIdProvider::default()),
            );
            assert_eq!(
                client
                    .deliver_session_ended("outbox-http", "fixture-placement")
                    .await,
                code == 200 || code == 204,
                "status {code}"
            );
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            server.abort();
        }
    }
}
