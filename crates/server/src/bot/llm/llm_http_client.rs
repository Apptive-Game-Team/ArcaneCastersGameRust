//! Port of `J/bot/llm/LlmHttpClient.java`.

use std::time::Duration;

use thiserror::Error;

/// One blocking JSON POST. Only ever called on the LLM request pool; tests replace it with a fake
/// so most tests touch no network.
pub trait LlmHttpClient: Send + Sync {
    fn post(
        &self,
        uri: &str,
        headers: &[(String, String)],
        body: &str,
    ) -> Result<LlmHttpResponse, LlmHttpError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmHttpResponse {
    pub status: i32,
    pub body: String,
    pub retry_after: Option<String>,
}

impl LlmHttpResponse {
    pub fn new(status: i32, body: impl Into<String>, retry_after: Option<&str>) -> Self {
        Self {
            status,
            body: body.into(),
            retry_after: retry_after.map(str::to_string),
        }
    }
}

/// Why a POST produced no response. Java tells `HttpTimeoutException` from other `IOException`s
/// to word its failure message; `Io` carries the simple name Java would print.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LlmHttpError {
    #[error("request timed out")]
    Timeout,
    #[error("{0}")]
    Io(String),
}

/// `LlmHttpClient.jdk(timeout)`: an async `reqwest` client with the configured connect and
/// request timeouts and no redirects, driven to completion on the calling thread through a
/// handle to the server's tokio runtime.
///
/// `post` blocks the calling thread, so it must run on the LLM request pool, never on a tokio
/// worker (`Handle::block_on` panics there) and never on the bot executor or the game loop. The
/// runtime behind the handle must be multi-threaded: a current-thread runtime cannot drive the
/// IO and timer drivers from another thread's `block_on`.
pub struct ReqwestLlmHttpClient {
    client: reqwest::Client,
    runtime: tokio::runtime::Handle,
}

impl ReqwestLlmHttpClient {
    pub fn new(timeout: Duration, runtime: tokio::runtime::Handle) -> Result<Self, LlmHttpError> {
        let client = reqwest::Client::builder()
            .connect_timeout(timeout)
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| LlmHttpError::Io("IOException".to_string()))?;
        Ok(Self { client, runtime })
    }
}

impl LlmHttpClient for ReqwestLlmHttpClient {
    fn post(
        &self,
        uri: &str,
        headers: &[(String, String)],
        body: &str,
    ) -> Result<LlmHttpResponse, LlmHttpError> {
        let mut request = self.client.post(uri).body(body.to_string());
        for (name, value) in headers {
            request = request.header(name.as_str(), value.as_str());
        }
        self.runtime.block_on(async move {
            let response = request.send().await.map_err(classify)?;
            let status = i32::from(response.status().as_u16());
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .map(str::to_string);
            let body = response.text().await.map_err(classify)?;
            Ok(LlmHttpResponse {
                status,
                body,
                retry_after,
            })
        })
    }
}

/// The error with nothing from the request in it: the URL may carry a query and the headers the
/// key, so only the kind survives.
fn classify(error: reqwest::Error) -> LlmHttpError {
    if error.is_timeout() {
        LlmHttpError::Timeout
    } else if error.is_connect() {
        LlmHttpError::Io("ConnectException".to_string())
    } else if error.is_builder() {
        LlmHttpError::Io("IllegalArgumentException".to_string())
    } else {
        LlmHttpError::Io("IOException".to_string())
    }
}

/// The production client against a fake provider on 127.0.0.1, end to end through the decision
/// source the way a bot uses it.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::llm::jev_provider_client::JevProviderClient;
    use crate::bot::llm::llm_decision_source::{LlmDecisionSource, post};
    use crate::bot::llm::llm_provider_client::LlmProviderClient;
    use crate::bot::llm::llm_provider_health::LlmProviderHealth;
    use crate::bot::llm::open_router_provider_client::OpenRouterProviderClient;
    use crate::bot::llm::test_support::fixtures::{self, FIRE_SHOT_ID};
    use crate::bot::llm::test_support::{InlineExecutor, ManualClock};
    use ac_sim::game::domain::bot::bot_brain::InputDecision;
    use ac_sim::game::domain::bot::bot_decision_source::BotDecisionSource;
    use ac_sim::game::domain::bot::bot_eye::BotEye;
    use ac_sim::game::domain::object::vector3::Vector3;
    use ac_sim::game::domain::parameters::Parameters;
    use ac_sim::game::dto::Master;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const TIMEOUT: Duration = Duration::from_millis(300);

    /// What the fake provider does with each request.
    #[derive(Clone)]
    enum Reply {
        Answer {
            status: u16,
            body: String,
            retry_after: Option<&'static str>,
        },
        /// Reads the request and never answers within the client timeout.
        Stall,
    }

    #[derive(Default, Clone)]
    struct Received {
        authorization: Option<String>,
        body: String,
    }

    /// A one-request-at-a-time HTTP/1.1 server on an ephemeral port. Returns its URL.
    fn serve(reply: Reply, received: Arc<Mutex<Vec<Received>>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut reader = BufReader::new(stream.try_clone().expect("clone"));
                let mut request = Received::default();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(value) = lower.strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                    if lower.starts_with("authorization:") {
                        request.authorization =
                            Some(line["authorization:".len()..].trim().to_string());
                    }
                }
                let mut body = vec![0; length];
                let _ = reader.read_exact(&mut body);
                request.body = String::from_utf8_lossy(&body).into_owned();
                received.lock().expect("test lock").push(request);
                match &reply {
                    Reply::Stall => std::thread::sleep(TIMEOUT * 5),
                    Reply::Answer {
                        status,
                        body,
                        retry_after,
                    } => {
                        let retry = retry_after
                            .map(|value| format!("Retry-After: {value}\r\n"))
                            .unwrap_or_default();
                        let response = format!(
                            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{retry}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(response.as_bytes());
                    }
                }
            }
        });
        format!("http://{address}/v1")
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("runtime")
    }

    struct RuleMarker;

    impl BotDecisionSource for RuleMarker {
        fn think(&self, _: &BotEye, _: &Parameters, _: Master, _: bool) -> Option<InputDecision> {
            Some(InputDecision {
                magic_id: FIRE_SHOT_ID,
                target: Vector3::new(6.0, 0.0, 6.5),
                rule_id: "rule.test".to_string(),
                reason: "rule".to_string(),
            })
        }
    }

    struct Run {
        first: Option<InputDecision>,
        second: Option<InputDecision>,
        health: Arc<LlmProviderHealth>,
    }

    /// Two thinks through an inline pool: the first sends the request and runs it to the end,
    /// the second reads the outcome.
    fn run(client: Arc<dyn LlmProviderClient>, runtime: &tokio::runtime::Runtime) -> Run {
        let clock = ManualClock::new(1_000_000);
        let health = Arc::new(LlmProviderHealth::new(client.r#type(), clock.clock()));
        let http =
            Arc::new(ReqwestLlmHttpClient::new(TIMEOUT, runtime.handle().clone()).expect("client"));
        let source = LlmDecisionSource::new(
            Box::new(RuleMarker),
            client,
            http,
            Arc::new(|| Ok("sk-live-test".to_string())),
            health.clone(),
            Arc::new(InlineExecutor),
            fixtures::builder(),
            "model-x".to_string(),
            1_500,
        );
        let think = || {
            source.think(
                &fixtures::eye(),
                &fixtures::parameters(),
                Master::LeftPlayer,
                false,
            )
        };
        let first = think();
        let second = think();
        Run {
            first,
            second,
            health,
        }
    }

    fn jev(url: &str) -> Arc<dyn LlmProviderClient> {
        Arc::new(JevProviderClient::new(url, "jev-latest"))
    }

    fn open_router(url: &str) -> Arc<dyn LlmProviderClient> {
        Arc::new(OpenRouterProviderClient::new(url, "openrouter/auto"))
    }

    fn answer(status: u16, body: &str, retry_after: Option<&'static str>) -> Reply {
        Reply::Answer {
            status,
            body: body.to_string(),
            retry_after,
        }
    }

    #[test]
    fn jev_answers_through_the_real_client() {
        let runtime = runtime();
        let received = Arc::new(Mutex::new(Vec::new()));
        let url = serve(
            answer(
                200,
                r#"{"answers":{"play":{"type":"choice","choice":"p1","confidence":0.9}}}"#,
                None,
            ),
            received.clone(),
        );

        let run = run(jev(&url), &runtime);

        assert_eq!(run.first, None, "the request is sent, the bot waits");
        let decision = run.second.expect("decision");
        assert_eq!(decision.rule_id, "llm.jev");
        assert_eq!(decision.target, Vector3::new(3.5, 0.0, 4.0));
        let received = received.lock().expect("test lock");
        assert_eq!(
            received[0].authorization.as_deref(),
            Some("Bearer sk-live-test")
        );
        assert!(
            received[0]
                .body
                .starts_with(r#"{"model":"model-x","state":{"side":"left""#)
        );
        assert_eq!(run.health.consecutive_failures(), 0);
    }

    #[test]
    fn open_router_answers_through_the_real_client() {
        let runtime = runtime();
        let received = Arc::new(Mutex::new(Vec::new()));
        let url = serve(
            answer(
                200,
                r#"{"choices":[{"message":{"role":"assistant","content":"{\"play\":\"p0\",\"reason\":\"hit the pair\"}"}}]}"#,
                None,
            ),
            received.clone(),
        );

        let run = run(open_router(&url), &runtime);

        assert_eq!(run.first, None);
        let decision = run.second.expect("decision");
        assert_eq!(decision.rule_id, "llm.openrouter");
        assert_eq!(decision.reason, "hit the pair");
        assert!(
            received.lock().expect("test lock")[0]
                .body
                .contains(r#""response_format":{"type":"json_object"}"#)
        );
    }

    #[test]
    fn a_rate_limited_answer_backs_off_and_names_the_provider_message() {
        let runtime = runtime();
        for (client, name) in [
            (jev as fn(&str) -> Arc<dyn LlmProviderClient>, "JEV"),
            (open_router, "OPENROUTER"),
        ] {
            let url = serve(
                answer(
                    429,
                    r#"{"error":{"code":429,"message":"slow down"}}"#,
                    Some("120"),
                ),
                Arc::new(Mutex::new(Vec::new())),
            );
            let http =
                ReqwestLlmHttpClient::new(TIMEOUT, runtime.handle().clone()).expect("client");
            let provider = client(&url);
            let failure = post(
                provider.as_ref(),
                &http,
                &(Arc::new(|| Ok("sk".to_string()))
                    as crate::bot::llm::llm_decision_source::KeySupplier),
                "{}",
                |body| provider.parse_response(body),
            )
            .expect_err("429 is a failure");
            assert_eq!(
                failure.message(),
                format!("{name} returned HTTP 429: slow down")
            );
            assert_eq!(failure.status(), 429);
            assert_eq!(failure.retry_after_millis(), 120_000);
            assert_eq!(failure.provider_message(), Some("slow down"));

            let url = serve(
                answer(
                    429,
                    r#"{"error":{"code":429,"message":"slow down"}}"#,
                    Some("120"),
                ),
                Arc::new(Mutex::new(Vec::new())),
            );
            let run = run(client(&url), &runtime);
            assert_eq!(run.first, None);
            assert_eq!(
                run.second.map(|decision| decision.rule_id).as_deref(),
                Some("rule.test")
            );
            assert!(
                run.health.is_backing_off(),
                "{name} backs off for Retry-After"
            );
        }
    }

    #[test]
    fn a_stalled_provider_times_out_and_the_rule_brain_plays() {
        let runtime = runtime();
        for (client, name) in [
            (jev as fn(&str) -> Arc<dyn LlmProviderClient>, "JEV"),
            (open_router, "OPENROUTER"),
        ] {
            let url = serve(Reply::Stall, Arc::new(Mutex::new(Vec::new())));
            let http =
                ReqwestLlmHttpClient::new(TIMEOUT, runtime.handle().clone()).expect("client");
            let provider = client(&url);
            let started = std::time::Instant::now();
            let failure = post(
                provider.as_ref(),
                &http,
                &(Arc::new(|| Ok("sk".to_string()))
                    as crate::bot::llm::llm_decision_source::KeySupplier),
                "{}",
                |body| provider.parse_response(body),
            )
            .expect_err("timeout is a failure");
            assert_eq!(failure.message(), format!("{name} request timed out"));
            assert_eq!(failure.status(), 0);
            assert!(started.elapsed() < TIMEOUT * 4);

            let url = serve(Reply::Stall, Arc::new(Mutex::new(Vec::new())));
            let run = run(client(&url), &runtime);
            assert_eq!(
                run.second.map(|decision| decision.rule_id).as_deref(),
                Some("rule.test")
            );
            assert_eq!(run.health.consecutive_failures(), 1);
        }
    }

    #[test]
    fn a_closed_port_is_an_io_failure() {
        let runtime = runtime();
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("free port")
            .port();
        // Windows의 localhost 연결 거절은 300ms보다 늦을 수 있다. timeout 분류 검사는 stalled-provider 테스트가 담당한다.
        let http = ReqwestLlmHttpClient::new(Duration::from_secs(5), runtime.handle().clone())
            .expect("client");

        let error = http
            .post(&format!("http://127.0.0.1:{port}/v1"), &[], "{}")
            .expect_err("nothing listens");

        assert_eq!(error, LlmHttpError::Io("ConnectException".to_string()));
    }
}
