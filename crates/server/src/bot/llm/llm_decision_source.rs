//! Port of `J/bot/llm/LlmDecisionSource.java`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ac_sim::game::domain::bot::bot_brain::InputDecision;
use ac_sim::game::domain::bot::bot_decision_source::BotDecisionSource;
use ac_sim::game::domain::bot::bot_eye::BotEye;
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::domain::parameters::Parameters;
use ac_sim::game::dto::Master;
use tracing::{Level, debug, enabled};

use super::llm_answer::LlmAnswer;
use super::llm_call_failure::LlmCallFailure;
use super::llm_candidate_builder::{LlmCandidateBuilder, STANDARD_TACTIC};
use super::llm_candidates::{Aim, LlmCandidates, Play};
use super::llm_executor::LlmExecutor;
use super::llm_http_client::{LlmHttpClient, LlmHttpError};
use super::llm_provider_client::{LlmProviderClient, error_message};
use super::llm_provider_health::{LlmProviderHealth, parse_retry_after_millis};

/// Requests between two logged request bodies, per bot.
pub const BODY_LOG_EVERY: i64 = 20;

/// Supplies the plaintext API key on the request thread.
pub type KeySupplier = Arc<dyn Fn() -> Result<String, LlmCallFailure> + Send + Sync>;

/// Asks an LLM provider which magic in hand to cast and where, without ever waiting for it.
///
/// [`think`](BotDecisionSource::think) runs on the shared bot executor, whose overflow runs on
/// the game loop thread, so it only ever looks at state and hands work off. When no request is in
/// flight and `min_interval_millis` has passed since the last one, it asks the rule brain what it
/// would do, builds the play menu from the snapshot with that decision as the standard play, and
/// submits the HTTP call to the dedicated LLM pool. A menu with a single play and no wait is cast
/// at once without asking. While the call is in flight it returns `None`, so the bot does
/// nothing. The next think after the call finishes returns its decision once.
///
/// When the call fails, or the pool is full, or the provider is backing off, the rule brain
/// decides that tick instead. [`LlmProviderHealth`] owns the back-off.
///
/// At DEBUG, the full request body is logged on the first request and every
/// [`BODY_LOG_EVERY`]th after it, and every answer is logged with its play. Neither carries the
/// API key, which only ever travels in a header.
///
/// Only one think runs at a time per bot (`BotAgentSystem` gates it), while the request thread
/// writes the outcome; the hand-off between them goes through `in_flight` and `completed`.
pub struct LlmDecisionSource {
    fallback: Box<dyn BotDecisionSource>,
    request: Arc<Request>,
    health: Arc<LlmProviderHealth>,
    executor: Arc<dyn LlmExecutor>,
    candidate_builder: LlmCandidateBuilder,
    model: String,
    min_interval_millis: i64,
    hand_off: Arc<HandOff>,
    // Written and read only by think, which never runs twice at once for one bot; behind a lock
    // because think takes `&self`.
    pacing: Mutex<Pacing>,
}

/// What the request thread needs, shared with it.
struct Request {
    client: Arc<dyn LlmProviderClient>,
    http_client: Arc<dyn LlmHttpClient>,
    key_supplier: KeySupplier,
}

/// Java's `AtomicBoolean inFlight` and `AtomicReference<Outcome> completed`.
#[derive(Default)]
struct HandOff {
    in_flight: AtomicBool,
    completed: Mutex<Option<Outcome>>,
}

impl HandOff {
    fn take_completed(&self) -> Option<Outcome> {
        self.completed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }

    fn complete(&self, outcome: Outcome) {
        *self
            .completed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(outcome);
    }
}

#[derive(Default)]
struct Pacing {
    requested_before: bool,
    last_request_at_millis: i64,
    request_count: i64,
}

struct Outcome {
    decision: Option<InputDecision>,
    play: Option<Play>,
    aim: Option<Aim>,
    failed: bool,
}

impl Outcome {
    fn failed() -> Self {
        Self {
            decision: None,
            play: None,
            aim: None,
            failed: true,
        }
    }
}

impl LlmDecisionSource {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        fallback: Box<dyn BotDecisionSource>,
        client: Arc<dyn LlmProviderClient>,
        http_client: Arc<dyn LlmHttpClient>,
        key_supplier: KeySupplier,
        health: Arc<LlmProviderHealth>,
        executor: Arc<dyn LlmExecutor>,
        candidate_builder: LlmCandidateBuilder,
        model: String,
        min_interval_millis: i64,
    ) -> Self {
        Self {
            fallback,
            request: Arc::new(Request {
                client,
                http_client,
                key_supplier,
            }),
            health,
            executor,
            candidate_builder,
            model,
            min_interval_millis,
            hand_off: Arc::new(HandOff::default()),
            pacing: Mutex::new(Pacing::default()),
        }
    }

    pub fn is_in_flight(&self) -> bool {
        self.hand_off.in_flight.load(Ordering::SeqCst)
    }

    fn client(&self) -> &dyn LlmProviderClient {
        self.request.client.as_ref()
    }

    fn fallback_think(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
    ) -> Option<InputDecision> {
        self.fallback.think(bot_eye, parameters, bot_side, overdue)
    }

    // The rule brain is stateless between calls (BotBrain keeps only its persona, parsers and the
    // hospitality director's fixed share), so asking it here changes nothing it decides later. A
    // panic only costs the standard play.
    fn standard_decision(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
    ) -> Option<InputDecision> {
        match catch_unwind(AssertUnwindSafe(|| {
            self.fallback_think(bot_eye, parameters, bot_side, overdue)
        })) {
            Ok(decision) => decision,
            Err(_) => {
                debug!(
                    "[LlmBot {}] Rule brain failed while building the standard play",
                    self.client().r#type()
                );
                None
            }
        }
    }

    /// The answer was given for the snapshot the request was built from, at least one reaction
    /// interval ago. Units have walked since, and a small blast aimed at where they were hits
    /// nothing. The model chose the magic and the kind of play; the point is recomputed from the
    /// current snapshot: the rule brain's fresh pick for a standard play, otherwise the fresh play
    /// of the same magic nearest the old point. A damage spell with no target left is dropped
    /// rather than cast into empty ground; a summon keeps its old point.
    fn reaim(
        &self,
        outcome: Outcome,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
    ) -> Option<InputDecision> {
        let decision = outcome.decision?;
        let Some(chosen) = outcome.play else {
            return Some(decision);
        };
        if outcome.aim.is_some() {
            // The model chose this spot for a summon; units walking past do not move it.
            return Some(decision);
        }
        let reaimed = catch_unwind(AssertUnwindSafe(|| {
            let standard = self.standard_decision(bot_eye, parameters, bot_side, overdue);
            if chosen.description.starts_with(STANDARD_TACTIC)
                && standard
                    .as_ref()
                    .is_some_and(|standard| standard.magic_id == decision.magic_id)
            {
                return standard.map(|standard| with_target(&decision, standard.target));
            }
            let fresh =
                self.candidate_builder
                    .build(bot_eye, parameters, bot_side, standard.as_ref());
            let nearest = fresh
                .plays()
                .iter()
                .map(|(_, play)| play)
                .filter(|play| play.magic_id == decision.magic_id)
                .min_by(|a, b| {
                    a.target
                        .distance(chosen.target)
                        .total_cmp(&b.target.distance(chosen.target))
                });
            match nearest {
                Some(play) => Some(with_target(&decision, play.target)),
                None if chosen.summon => Some(decision.clone()),
                None => None,
            }
        }));
        match reaimed {
            Ok(reaimed) => reaimed,
            Err(_) => {
                debug!(
                    "[LlmBot {}] Re-aiming failed, casting at the answered point",
                    self.client().r#type()
                );
                Some(decision)
            }
        }
    }
}

impl BotDecisionSource for LlmDecisionSource {
    fn think(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
    ) -> Option<InputDecision> {
        if let Some(outcome) = self.hand_off.take_completed() {
            if outcome.failed {
                return self.fallback_think(bot_eye, parameters, bot_side, overdue);
            }
            return if still_in_hand(outcome.decision.as_ref(), bot_eye) {
                self.reaim(outcome, bot_eye, parameters, bot_side, overdue)
            } else {
                None
            };
        }
        if self.hand_off.in_flight.load(Ordering::SeqCst) {
            return None;
        }
        if self.health.is_backing_off() {
            return self.fallback_think(bot_eye, parameters, bot_side, overdue);
        }
        let now = self.health.now();
        let mut pacing = self
            .pacing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if pacing.requested_before && now - pacing.last_request_at_millis < self.min_interval_millis
        {
            return None;
        }

        let built = catch_unwind(AssertUnwindSafe(|| {
            let standard = self.standard_decision(bot_eye, parameters, bot_side, overdue);
            let candidates =
                self.candidate_builder
                    .build(bot_eye, parameters, bot_side, standard.as_ref());
            if !candidates.has_plays() {
                return Ok(Built::Nothing);
            }
            if candidates.plays().len() == 1 && !candidates.offers_wait() {
                let only_key = candidates.plays()[0].0.clone();
                let reason = format!(
                    "Only play: {}",
                    candidates.describe(Some(&only_key)).unwrap_or("null")
                );
                return Ok(Built::Cast(
                    LlmAnswer::new(only_key, Some(reason), None)
                        .to_decision(&candidates, self.client().rule_id()),
                ));
            }
            let body = self.client().request_body(&candidates, &self.model)?;
            Ok(Built::Ask(candidates, body))
        }));
        let (candidates, body) = match built {
            Ok(Ok(Built::Nothing)) => return None,
            Ok(Ok(Built::Cast(decision))) => return decision,
            Ok(Ok(Built::Ask(candidates, body))) => (candidates, body),
            Ok(Err(failure)) => {
                drop(pacing);
                self.health.record_failure(&failure);
                return self.fallback_think(bot_eye, parameters, bot_side, overdue);
            }
            Err(_) => {
                drop(pacing);
                debug!(
                    "[LlmBot {}] Building the request failed",
                    self.client().r#type()
                );
                return self.fallback_think(bot_eye, parameters, bot_side, overdue);
            }
        };

        pacing.requested_before = true;
        pacing.last_request_at_millis = now;
        pacing.request_count += 1;
        let request_count = pacing.request_count;
        drop(pacing);
        if enabled!(Level::DEBUG) && should_log_body(request_count) {
            debug!(
                "[LlmBot {}] Request #{} body: {}",
                self.client().r#type(),
                request_count,
                body
            );
        }
        self.hand_off.in_flight.store(true, Ordering::SeqCst);
        let request = self.request.clone();
        let health = self.health.clone();
        let hand_off = self.hand_off.clone();
        let submitted = self.executor.execute(Box::new(move || {
            call(&request, &health, &hand_off, &candidates, &body);
        }));
        if submitted.is_err() {
            self.hand_off.in_flight.store(false, Ordering::SeqCst);
            debug!(
                "[LlmBot {}] Request pool full, rule brain decides this tick",
                self.client().r#type()
            );
            return self.fallback_think(bot_eye, parameters, bot_side, overdue);
        }
        None
    }
}

enum Built {
    Nothing,
    Cast(Option<InputDecision>),
    Ask(LlmCandidates, String),
}

/// Clears `in_flight` when the request ends, however it ends, after the outcome is stored, so a
/// think that sees no request in flight also sees its outcome.
struct InFlightGuard<'a>(&'a HandOff);

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.0.in_flight.store(false, Ordering::SeqCst);
    }
}

// Runs on the LLM request pool.
fn call(
    request: &Request,
    health: &LlmProviderHealth,
    hand_off: &HandOff,
    candidates: &LlmCandidates,
    body: &str,
) {
    let _guard = InFlightGuard(hand_off);
    let client = request.client.as_ref();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let answer = post(
            client,
            request.http_client.as_ref(),
            &request.key_supplier,
            body,
            |body| client.parse_response(body),
        )?;
        health.record_success();
        let decision = answer.to_decision(candidates, client.rule_id());
        debug!(
            "[LlmBot {}] Answer play={} aim={} confidence={} mana={} pressure={} options={:?} -> {}",
            client.r#type(),
            answer.play_key.as_deref().unwrap_or("null"),
            answer.aim_key.as_deref().unwrap_or("null"),
            answer.confidence.map_or_else(
                || "null".to_string(),
                |confidence| format!("{confidence:?}")
            ),
            candidates
                .state()
                .get("mana")
                .map_or_else(|| "null".to_string(), ToString::to_string),
            candidates
                .state()
                .get("pressure")
                .map_or_else(|| "null".to_string(), ToString::to_string),
            candidates.criteria().keys().collect::<Vec<_>>(),
            candidates
                .describe(answer.play_key.as_deref())
                .unwrap_or("null")
        );
        let play = answer
            .play_key
            .as_deref()
            .and_then(|key| candidates.play(key))
            .cloned();
        let aim = play.as_ref().and_then(|play| {
            answer
                .aim_key
                .as_deref()
                .and_then(|key| play.aim(key))
                .cloned()
        });
        Ok::<Outcome, LlmCallFailure>(Outcome {
            decision,
            play,
            aim,
            failed: false,
        })
    }));
    let failure = match result {
        Ok(Ok(outcome)) => {
            hand_off.complete(outcome);
            return;
        }
        Ok(Err(failure)) => failure,
        Err(_) => LlmCallFailure::new(format!(
            "{} request failed: RuntimeException",
            client.r#type()
        )),
    };
    health.record_failure(&failure);
    hand_off.complete(Outcome::failed());
}

/// The request thread's half of one call: reads the key, posts the body, and turns a non-2xx
/// status or a transport error into the failure Java words. Shared with `StanceDecisionSource`.
pub(super) fn post(
    client: &dyn LlmProviderClient,
    http_client: &dyn LlmHttpClient,
    key_supplier: &KeySupplier,
    body: &str,
    parse: impl FnOnce(&str) -> Result<LlmAnswer, LlmCallFailure>,
) -> Result<LlmAnswer, LlmCallFailure> {
    let api_key = key_supplier()?;
    let response = http_client
        .post(client.uri(), &client.headers(&api_key), body)
        .map_err(|error| match error {
            LlmHttpError::Timeout => {
                LlmCallFailure::new(format!("{} request timed out", client.r#type()))
            }
            LlmHttpError::Io(kind) => {
                LlmCallFailure::new(format!("{} request failed: {kind}", client.r#type()))
            }
        })?;
    if !(200..300).contains(&response.status) {
        let message = error_message(&response.body);
        return Err(LlmCallFailure::with_provider_message(
            format!(
                "{} returned HTTP {}{}",
                client.r#type(),
                response.status,
                message
                    .as_deref()
                    .map(|message| format!(": {message}"))
                    .unwrap_or_default()
            ),
            response.status,
            parse_retry_after_millis(response.retry_after.as_deref()),
            message,
        ));
    }
    parse(&response.body)
}

// The answer was asked about an older snapshot; a card played or cycled since then is dropped
// here rather than sent for the input handler to refuse.
fn still_in_hand(decision: Option<&InputDecision>, bot_eye: &BotEye) -> bool {
    decision.is_some_and(|decision| bot_eye.card_list.contains(&decision.magic_id))
}

/// The first request and every [`BODY_LOG_EVERY`]th after it.
pub fn should_log_body(request_number: i64) -> bool {
    request_number % BODY_LOG_EVERY == 1
}

fn with_target(decision: &InputDecision, target: Vector3) -> InputDecision {
    InputDecision {
        magic_id: decision.magic_id,
        target,
        rule_id: decision.rule_id.clone(),
        reason: decision.reason.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::llm::jev_provider_client::JevProviderClient;
    use crate::bot::llm::llm_bot_properties::{DEFAULT_JEV_MODEL, DEFAULT_JEV_URL};
    use crate::bot::llm::llm_http_client::LlmHttpResponse;
    use crate::bot::llm::llm_provider_health::{BACKOFF_MILLIS, FAILURES_BEFORE_BACKOFF};
    use crate::bot::llm::test_support::fixtures::{
        self, FIRE_SHOT_ID, ROCK_GOLEM_ID, SLIME_SUMMON_ID,
    };
    use crate::bot::llm::test_support::{
        FnHttpClient, ManualClock, ManualExecutor, RejectingExecutor,
    };
    use ac_sim::game::domain::bot::bot_persona::BotBrainType;
    use ac_sim::game::domain::bot::bot_visible_object::BotVisibleObject;
    use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
    use std::sync::atomic::AtomicI32;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    const JEV_ANSWER: &str = r#"{"answers":{"play":{"type":"choice","choice":"p1","confidence":0.9}}}
"#;
    const MIN_INTERVAL: i64 = 1_500;

    /// Lands next to the best blast at (6, 6), so it takes that play's place as p0.
    fn rule_decision() -> InputDecision {
        InputDecision {
            magic_id: FIRE_SHOT_ID,
            target: Vector3::new(6.0, 0.0, 6.5),
            rule_id: "rule.test".to_string(),
            reason: "rule".to_string(),
        }
    }

    struct CountingRule {
        calls: Arc<AtomicI32>,
    }

    impl BotDecisionSource for CountingRule {
        fn think(&self, _: &BotEye, _: &Parameters, _: Master, _: bool) -> Option<InputDecision> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Some(rule_decision())
        }
    }

    struct ScriptedHttp {
        next: Mutex<LlmHttpResponse>,
        calls: AtomicI32,
    }

    impl LlmHttpClient for ScriptedHttp {
        fn post(
            &self,
            _: &str,
            _: &[(String, String)],
            _: &str,
        ) -> Result<LlmHttpResponse, LlmHttpError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(self.next.lock().expect("test lock").clone())
        }
    }

    struct Fixture {
        clock: ManualClock,
        health: Arc<LlmProviderHealth>,
        rule_calls: Arc<AtomicI32>,
        executor: Arc<ManualExecutor>,
        parameters: Parameters,
        eye: BotEye,
        http: Arc<ScriptedHttp>,
    }

    impl Fixture {
        fn new() -> Self {
            let clock = ManualClock::new(1_000_000);
            Self {
                health: Arc::new(LlmProviderHealth::new(BotBrainType::Jev, clock.clock())),
                clock,
                rule_calls: Arc::new(AtomicI32::new(0)),
                executor: Arc::new(ManualExecutor::default()),
                parameters: fixtures::parameters(),
                eye: fixtures::eye(),
                http: Arc::new(ScriptedHttp {
                    next: Mutex::new(LlmHttpResponse::new(200, JEV_ANSWER, None)),
                    calls: AtomicI32::new(0),
                }),
            }
        }

        fn respond(&self, response: LlmHttpResponse) {
            *self.http.next.lock().expect("test lock") = response;
        }

        fn rule(&self) -> Box<dyn BotDecisionSource> {
            Box::new(CountingRule {
                calls: self.rule_calls.clone(),
            })
        }

        fn source(&self) -> LlmDecisionSource {
            self.source_with(self.http.clone(), self.executor.clone())
        }

        fn source_with(
            &self,
            http: Arc<dyn LlmHttpClient>,
            executor: Arc<dyn LlmExecutor>,
        ) -> LlmDecisionSource {
            self.build(
                self.rule(),
                http,
                Arc::new(|| Ok("sk-test".to_string())),
                executor,
                fixtures::builder(),
            )
        }

        fn build(
            &self,
            rule: Box<dyn BotDecisionSource>,
            http: Arc<dyn LlmHttpClient>,
            key_supplier: KeySupplier,
            executor: Arc<dyn LlmExecutor>,
            builder: LlmCandidateBuilder,
        ) -> LlmDecisionSource {
            LlmDecisionSource::new(
                rule,
                Arc::new(client()),
                http,
                key_supplier,
                self.health.clone(),
                executor,
                builder,
                "jev-latest".to_string(),
                MIN_INTERVAL,
            )
        }

        fn think(&self, source: &LlmDecisionSource) -> Option<InputDecision> {
            source.think(&self.eye, &self.parameters, Master::LeftPlayer, false)
        }

        fn rule_calls(&self) -> i32 {
            self.rule_calls.load(Ordering::SeqCst)
        }

        fn http_calls(&self) -> i32 {
            self.http.calls.load(Ordering::SeqCst)
        }
    }

    fn client() -> JevProviderClient {
        JevProviderClient::new(DEFAULT_JEV_URL, DEFAULT_JEV_MODEL)
    }

    #[test]
    fn does_nothing_while_in_flight_then_returns_the_decision_once() {
        let fixture = Fixture::new();
        let source = fixture.source();

        assert_eq!(fixture.think(&source), None);
        assert_eq!(fixture.executor.pending(), 1);
        assert!(source.is_in_flight());
        assert_eq!(fixture.think(&source), None);
        assert_eq!(
            fixture.executor.pending(),
            1,
            "no second request while one is in flight"
        );

        fixture.executor.run_all();

        let decision = fixture.think(&source).expect("decision");
        assert_eq!(decision.magic_id, FIRE_SHOT_ID);
        assert_eq!(decision.target, Vector3::new(3.5, 0.0, 4.0));
        assert_eq!(decision.rule_id, "llm.jev");
        assert_eq!(
            fixture.think(&source),
            None,
            "returned once, and the interval has not passed"
        );
        assert_eq!(
            fixture.rule_calls(),
            2,
            "asked for the standard play, then again to re-aim at cast time"
        );
    }

    #[test]
    fn reaims_the_answered_play_at_the_current_snapshot() {
        let fixture = Fixture::new();
        let source = fixture.source();
        fixture.think(&source);
        fixture.executor.run_all();

        // The answered play aims at the FireSlime at (3.5, 4); it has walked on by the time the
        // answer is cast.
        let moved = BotEye::new(
            fixture
                .eye
                .game_object_list
                .iter()
                .map(|object| {
                    if object.id == 14 {
                        BotVisibleObject {
                            position: Vector3::new(2.5, 0.0, 4.5),
                            ..*object
                        }
                    } else {
                        *object
                    }
                })
                .collect(),
            fixture.eye.card_list.clone(),
            fixture.eye.mana,
            fixture.eye.enemy_player_hp,
        );

        let decision = source
            .think(&moved, &fixture.parameters, Master::LeftPlayer, false)
            .expect("decision");

        assert_eq!(decision.magic_id, FIRE_SHOT_ID);
        assert!(decision.target.distance(Vector3::new(2.5, 0.0, 4.5)) < 0.01);
    }

    #[test]
    fn waits_for_the_minimum_interval_between_requests() {
        let fixture = Fixture::new();
        let source = fixture.source();
        fixture.think(&source);
        fixture.executor.run_all();
        fixture.think(&source);

        fixture.clock.advance(MIN_INTERVAL - 1);
        assert_eq!(fixture.think(&source), None);
        assert_eq!(fixture.executor.pending(), 0);

        fixture.clock.advance(1);
        fixture.think(&source);
        assert_eq!(fixture.executor.pending(), 1);
    }

    #[test]
    fn sends_the_key_as_a_bearer_header() {
        let fixture = Fixture::new();
        let authorization = Arc::new(Mutex::new(String::new()));
        let seen = authorization.clone();
        let source = fixture.source_with(
            Arc::new(FnHttpClient::new(move |_, headers, _| {
                if let Some((_, value)) = headers.iter().find(|(name, _)| name == "Authorization") {
                    seen.lock().expect("test lock").push_str(value);
                }
                Ok(LlmHttpResponse::new(200, JEV_ANSWER, None))
            })),
            fixture.executor.clone(),
        );

        fixture.think(&source);
        fixture.executor.run_all();

        assert_eq!(*authorization.lock().expect("test lock"), "Bearer sk-test");
    }

    #[test]
    fn falls_back_to_the_rule_brain_on_failure() {
        let fixture = Fixture::new();
        fixture.respond(LlmHttpResponse::new(
            500,
            r#"{"error":{"code":500,"message":"upstream"}}"#,
            None,
        ));
        let source = fixture.source();

        fixture.think(&source);
        fixture.executor.run_all();

        assert_eq!(fixture.think(&source), Some(rule_decision()));
        assert_eq!(
            fixture.rule_calls(),
            2,
            "once for the standard play, once as the fallback"
        );
        assert_eq!(fixture.health.consecutive_failures(), 1);
    }

    #[test]
    fn falls_back_when_the_key_is_missing_or_the_call_times_out() {
        let fixture = Fixture::new();
        let missing_key = fixture.build(
            fixture.rule(),
            fixture.http.clone(),
            Arc::new(|| Err(LlmCallFailure::new("No API key is stored for JEV."))),
            fixture.executor.clone(),
            fixtures::builder(),
        );
        fixture.think(&missing_key);
        fixture.executor.run_all();
        assert_eq!(fixture.think(&missing_key), Some(rule_decision()));
        assert_eq!(fixture.http_calls(), 0);

        let timeout = fixture.source_with(
            Arc::new(FnHttpClient::new(|_, _, _| Err(LlmHttpError::Timeout))),
            fixture.executor.clone(),
        );
        fixture.think(&timeout);
        fixture.executor.run_all();
        assert_eq!(fixture.think(&timeout), Some(rule_decision()));
    }

    #[test]
    fn an_unparseable_answer_falls_back_but_a_wait_answer_casts_nothing() {
        let fixture = Fixture::new();
        fixture.respond(LlmHttpResponse::new(200, "not json", None));
        let source = fixture.source();
        fixture.think(&source);
        fixture.executor.run_all();
        assert_eq!(fixture.think(&source), Some(rule_decision()));

        fixture.clock.advance(MIN_INTERVAL);
        fixture.respond(LlmHttpResponse::new(
            200,
            r#"{"answers":{"play":{"choice":"wait"}}}"#,
            None,
        ));
        fixture.think(&source);
        fixture.executor.run_all();
        assert_eq!(fixture.think(&source), None);
        assert_eq!(fixture.rule_calls(), 3, "standard, fallback, standard");
        assert_eq!(fixture.health.consecutive_failures(), 0);
    }

    #[test]
    fn backs_off_after_three_failures_and_plays_the_rule_brain_meanwhile() {
        let fixture = Fixture::new();
        fixture.respond(LlmHttpResponse::new(
            401,
            r#"{"error":{"code":401,"message":"bad key"}}"#,
            None,
        ));
        let source = fixture.source();

        for _ in 0..FAILURES_BEFORE_BACKOFF {
            fixture.think(&source);
            fixture.executor.run_all();
            fixture.think(&source);
            fixture.clock.advance(MIN_INTERVAL);
        }
        assert_eq!(fixture.http_calls(), 3);
        assert!(fixture.health.is_backing_off());

        assert_eq!(fixture.think(&source), Some(rule_decision()));
        assert_eq!(
            fixture.executor.pending(),
            0,
            "no request during the back-off"
        );

        fixture.clock.advance(BACKOFF_MILLIS);
        assert!(!fixture.health.is_backing_off());
        fixture.think(&source);
        assert_eq!(fixture.executor.pending(), 1);
    }

    #[test]
    fn honours_retry_after_on_rate_limit() {
        let fixture = Fixture::new();
        fixture.respond(LlmHttpResponse::new(429, "{}", Some("120")));
        let source = fixture.source();

        fixture.think(&source);
        fixture.executor.run_all();

        assert!(
            fixture.health.is_backing_off(),
            "one 429 with Retry-After backs off at once"
        );
        fixture.clock.advance(119_000);
        assert!(fixture.health.is_backing_off());
        fixture.clock.advance(1_000);
        assert!(!fixture.health.is_backing_off());
    }

    #[test]
    fn a_full_pool_drops_the_request_and_uses_the_rule_brain() {
        let fixture = Fixture::new();
        let source = fixture.source_with(fixture.http.clone(), Arc::new(RejectingExecutor));

        assert_eq!(fixture.think(&source), Some(rule_decision()));
        assert!(!source.is_in_flight());
    }

    #[test]
    fn a_card_played_meanwhile_is_dropped() {
        let fixture = Fixture::new();
        let source = fixture.source();
        fixture.think(&source);
        fixture.executor.run_all();

        let later = fixtures::eye_with(vec![ROCK_GOLEM_ID], 9);
        assert_eq!(
            source.think(&later, &fixture.parameters, Master::LeftPlayer, false),
            None
        );
    }

    #[test]
    fn only_wait_possible_sends_no_request() {
        let fixture = Fixture::new();
        let source = fixture.source();
        let poor = fixtures::eye_with(fixture.eye.card_list.clone(), 1);

        assert_eq!(
            source.think(&poor, &fixture.parameters, Master::LeftPlayer, false),
            None
        );
        assert_eq!(fixture.executor.pending(), 0);
    }

    #[test]
    fn never_blocks_the_caller_on_a_slow_provider() {
        let fixture = Fixture::new();
        let (release, released) = mpsc::channel::<()>();
        let released = Mutex::new(released);
        let pool = crate::bot::llm::llm_executor::LlmThreadPool::new(1).expect("pool");
        let source = fixture.source_with(
            Arc::new(FnHttpClient::new(move |_, _, _| {
                let _ = released
                    .lock()
                    .expect("test lock")
                    .recv_timeout(Duration::from_secs(5));
                Ok(LlmHttpResponse::new(200, JEV_ANSWER, None))
            })),
            pool.clone(),
        );

        let started = Instant::now();
        assert_eq!(fixture.think(&source), None);
        for _ in 0..10 {
            assert_eq!(fixture.think(&source), None);
        }
        assert!(started.elapsed() < Duration::from_millis(500));

        let _ = release.send(());
        let deadline = Instant::now() + Duration::from_secs(2);
        while source.is_in_flight() && Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert_eq!(
            fixture.think(&source).map(|decision| decision.magic_id),
            Some(FIRE_SHOT_ID)
        );
        pool.shutdown();
    }

    #[test]
    fn offers_the_rule_brains_play_and_maps_it_back() {
        let fixture = Fixture::new();
        let sent = Arc::new(Mutex::new(String::new()));
        let seen = sent.clone();
        let source = fixture.source_with(
            Arc::new(FnHttpClient::new(move |_, _, body| {
                seen.lock().expect("test lock").push_str(body);
                Ok(LlmHttpResponse::new(
                    200,
                    r#"{"answers":{"play":{"choice":"p0"}}}"#,
                    None,
                ))
            })),
            fixture.executor.clone(),
        );

        fixture.think(&source);
        fixture.executor.run_all();

        assert!(
            sent.lock()
                .expect("test lock")
                .contains(r#""p0":"STANDARD TACTIC (what the rule bot would do: rule)"#)
        );
        let decision = fixture.think(&source).expect("decision");
        assert_eq!(decision.target, rule_decision().target);
        assert_eq!(decision.rule_id, "llm.jev");
        assert!(decision.reason.starts_with("STANDARD TACTIC"));
    }

    struct PanickingRule;

    impl BotDecisionSource for PanickingRule {
        fn think(&self, _: &BotEye, _: &Parameters, _: Master, _: bool) -> Option<InputDecision> {
            panic!("boom")
        }
    }

    struct SilentRule;

    impl BotDecisionSource for SilentRule {
        fn think(&self, _: &BotEye, _: &Parameters, _: Master, _: bool) -> Option<InputDecision> {
            None
        }
    }

    #[test]
    fn a_throwing_rule_brain_only_costs_the_standard_play() {
        let fixture = Fixture::new();
        let source = fixture.build(
            Box::new(PanickingRule),
            fixture.http.clone(),
            Arc::new(|| Ok("sk-test".to_string())),
            fixture.executor.clone(),
            fixtures::builder(),
        );

        assert_eq!(fixture.think(&source), None);
        assert_eq!(fixture.executor.pending(), 1);
    }

    #[test]
    fn a_single_play_without_wait_is_cast_without_asking() {
        let fixture = Fixture::new();
        let lone = BotEye::new(
            vec![fixtures::visible(
                11,
                Master::RightPlayer,
                PrefabType::FireSlime,
                (4.0, 5.0),
                25,
                true,
            )],
            vec![FIRE_SHOT_ID],
            5,
            88,
        );
        let source = fixture.build(
            Box::new(SilentRule),
            fixture.http.clone(),
            Arc::new(|| Ok("sk-test".to_string())),
            fixture.executor.clone(),
            fixtures::builder(),
        );

        let decision = source
            .think(&lone, &fixture.parameters, Master::LeftPlayer, false)
            .expect("decision");

        assert_eq!(decision.target, Vector3::new(4.0, 0.0, 5.0));
        assert!(decision.reason.starts_with("Only play: fire_shot"));
        assert_eq!(fixture.executor.pending(), 0);
        assert_eq!(fixture.http_calls(), 0);
    }

    #[test]
    fn logs_the_body_on_the_first_request_and_every_twentieth_after_it() {
        assert!(should_log_body(1));
        assert!(!should_log_body(2));
        assert!(!should_log_body(20));
        assert!(should_log_body(21));
    }

    #[test]
    fn a_spot_the_model_chose_for_a_summon_is_kept_at_cast_time() {
        let fixture = Fixture::new();
        fixture.respond(LlmHttpResponse::new(
            200,
            r#"{"answers":{"play":{"choice":"wind_slime_summon","confidence":0.9},
                 "aim_wind_slime_summon":{"choice":"near_high"}}}"#,
            None,
        ));
        let hand = fixtures::eye_with(vec![SLIME_SUMMON_ID], 5);
        let near_high = fixtures::card_builder_bundled()
            .build(&hand, &fixture.parameters, Master::LeftPlayer, None)
            .play("wind_slime_summon")
            .and_then(|play| play.aim("near_high"))
            .map(|aim| aim.target)
            .expect("near_high aim");
        let source = fixture.build(
            fixture.rule(),
            fixture.http.clone(),
            Arc::new(|| Ok("sk-test".to_string())),
            fixture.executor.clone(),
            fixtures::card_builder_bundled(),
        );

        source.think(&hand, &fixture.parameters, Master::LeftPlayer, false);
        fixture.executor.run_all();

        assert_eq!(
            source
                .think(&hand, &fixture.parameters, Master::LeftPlayer, false)
                .map(|decision| decision.target),
            Some(near_high)
        );
    }

    #[test]
    fn a_request_thread_that_panics_still_clears_in_flight_and_falls_back() {
        let fixture = Fixture::new();
        let source = fixture.source_with(
            Arc::new(FnHttpClient::new(|_, _, _| panic!("transport bug"))),
            fixture.executor.clone(),
        );

        fixture.think(&source);
        fixture.executor.run_all();

        assert!(!source.is_in_flight());
        assert_eq!(fixture.think(&source), Some(rule_decision()));
        assert_eq!(fixture.health.consecutive_failures(), 1);
    }
}
