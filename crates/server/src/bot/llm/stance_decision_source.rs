//! Port of `J/bot/llm/StanceDecisionSource.java`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use ac_sim::game::domain::bot::bot_brain::InputDecision;
use ac_sim::game::domain::bot::bot_decision_source::BotDecisionSource;
use ac_sim::game::domain::bot::bot_eye::BotEye;
use ac_sim::game::domain::parameters::Parameters;
use ac_sim::game::dto::Master;
use tracing::debug;

use super::jev_provider_client::JevProviderClient;
use super::llm_answer::truncate;
use super::llm_call_failure::LlmCallFailure;
use super::llm_candidate_builder::{LlmCandidateBuilder, UNPRICED_COST};
use super::llm_candidates::{LlmCandidates, Play};
use super::llm_decision_source::{KeySupplier, post};
use super::llm_executor::LlmExecutor;
use super::llm_http_client::LlmHttpClient;
use super::llm_json::{LlmJson, LlmJsonMap};
use super::llm_provider_client::LlmProviderClient;
use super::llm_provider_health::LlmProviderHealth;

/// Mana at or above which a plan that holds mana spends it anyway, so income is not wasted at the
/// cap.
pub const MANA_GUARD: i32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stance {
    Attack,
    Defend,
    Save,
}

impl Stance {
    const ALL: [Stance; 3] = [Stance::Attack, Stance::Defend, Stance::Save];

    pub fn key(self) -> &'static str {
        match self {
            Stance::Attack => "attack",
            Stance::Defend => "defend",
            Stance::Save => "save",
        }
    }

    pub fn from_key(key: Option<&str>) -> Option<Stance> {
        let key = key?;
        Self::ALL.into_iter().find(|stance| stance.key() == key)
    }

    fn to_bits(self) -> u8 {
        self as u8
    }

    fn from_bits(bits: u8) -> Stance {
        match bits {
            0 => Stance::Attack,
            2 => Stance::Save,
            _ => Stance::Defend,
        }
    }
}

/// Asks jev for a plan (attack, defend, save) and plays that plan every tick with code doing the
/// aiming.
///
/// `LlmDecisionSource` asks jev for one cast at a time, so the bot stands still while a request
/// is in flight and the cast lands on a snapshot that is already old. Here the request only
/// changes the stance; every think casts from the current snapshot under the stance it holds, so
/// the bot acts at the rule brain's pace and aims as well as the rule brain does:
///
/// - `attack`: the affordable play that lands the most damage per mana on the enemy base, else a
///   summon to push, else nothing until mana is nearly full.
/// - `defend`: the rule brain's play.
/// - `save`: nothing until the dearest card in hand is affordable, then that card.
///
/// An enemy unit close to the base overrides attack and save with the rule brain's play, so a
/// wrong plan costs tempo, never the base. A failed request leaves the stance as it was; a
/// provider that is backing off leaves the bot on the rule brain.
///
/// Only one think runs at a time per bot (`BotAgentSystem` gates it), while the request thread
/// writes the stance; the hand-off goes through the atomics.
pub struct StanceDecisionSource {
    fallback: Box<dyn BotDecisionSource>,
    request: Arc<StanceRequest>,
    health: Arc<LlmProviderHealth>,
    executor: Arc<dyn LlmExecutor>,
    candidate_builder: LlmCandidateBuilder,
    model: String,
    min_interval_millis: i64,
    in_flight: Arc<AtomicBool>,
    stance: Arc<AtomicU8>,
    // Written and read only by think, which never runs twice at once for one bot.
    pacing: Mutex<Pacing>,
}

struct StanceRequest {
    client: Arc<JevProviderClient>,
    http_client: Arc<dyn LlmHttpClient>,
    key_supplier: KeySupplier,
}

#[derive(Default)]
struct Pacing {
    requested_before: bool,
    last_request_at_millis: i64,
}

impl StanceDecisionSource {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        fallback: Box<dyn BotDecisionSource>,
        client: Arc<JevProviderClient>,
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
            request: Arc::new(StanceRequest {
                client,
                http_client,
                key_supplier,
            }),
            health,
            executor,
            candidate_builder,
            model,
            min_interval_millis,
            in_flight: Arc::new(AtomicBool::new(false)),
            stance: Arc::new(AtomicU8::new(Stance::Defend.to_bits())),
            pacing: Mutex::new(Pacing::default()),
        }
    }

    pub fn stance(&self) -> Stance {
        Stance::from_bits(self.stance.load(Ordering::SeqCst))
    }

    fn standard_decision(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
    ) -> Option<InputDecision> {
        match catch_unwind(AssertUnwindSafe(|| {
            self.fallback.think(bot_eye, parameters, bot_side, overdue)
        })) {
            Ok(decision) => decision,
            Err(_) => {
                debug!("[StanceBot] Rule brain failed");
                None
            }
        }
    }

    fn maybe_ask(&self, turn: &Turn<'_>) {
        if self.in_flight.load(Ordering::SeqCst) {
            return;
        }
        let now = self.health.now();
        let mut pacing = self
            .pacing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if pacing.requested_before && now - pacing.last_request_at_millis < self.min_interval_millis
        {
            return;
        }
        let body = match self.request.client.stance_body(
            &turn.criteria(),
            turn.candidates.state(),
            &self.model,
        ) {
            Ok(body) => body,
            Err(failure) => {
                drop(pacing);
                self.health.record_failure(&failure);
                return;
            }
        };
        pacing.requested_before = true;
        pacing.last_request_at_millis = now;
        drop(pacing);
        self.in_flight.store(true, Ordering::SeqCst);
        let request = self.request.clone();
        let health = self.health.clone();
        let in_flight = self.in_flight.clone();
        let stance = self.stance.clone();
        let submitted = self.executor.execute(Box::new(move || {
            call(&request, &health, &in_flight, &stance, &body);
        }));
        if submitted.is_err() {
            self.in_flight.store(false, Ordering::SeqCst);
        }
    }
}

impl BotDecisionSource for StanceDecisionSource {
    fn think(
        &self,
        bot_eye: &BotEye,
        parameters: &Parameters,
        bot_side: Master,
        overdue: bool,
    ) -> Option<InputDecision> {
        let rule = self.standard_decision(bot_eye, parameters, bot_side, overdue);
        if self.health.is_backing_off() {
            return rule;
        }
        let built = catch_unwind(AssertUnwindSafe(|| {
            self.candidate_builder
                .build(bot_eye, parameters, bot_side, None)
        }));
        let candidates = match built {
            Ok(candidates) => candidates,
            Err(_) => {
                debug!("[StanceBot] Building the plays failed, rule brain decides this tick");
                return rule;
            }
        };
        let turn = Turn::new(bot_eye, &candidates, rule);
        self.maybe_ask(&turn);
        turn.play(self.stance())
    }
}

/// Clears `in_flight` when the request ends, however it ends.
struct InFlightGuard<'a>(&'a AtomicBool);

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

// Runs on the LLM request pool.
fn call(
    request: &StanceRequest,
    health: &LlmProviderHealth,
    in_flight: &AtomicBool,
    stance: &AtomicU8,
    body: &str,
) {
    let _guard = InFlightGuard(in_flight);
    let client = request.client.as_ref();
    let result = catch_unwind(AssertUnwindSafe(|| {
        post(
            client,
            request.http_client.as_ref(),
            &request.key_supplier,
            body,
            |body| client.parse_stance(body),
        )
    }));
    let answer = match result {
        Ok(Ok(answer)) => answer,
        Ok(Err(failure)) => {
            health.record_failure(&failure);
            return;
        }
        Err(_) => {
            health.record_failure(&LlmCallFailure::new(format!(
                "{} request failed: RuntimeException",
                client.r#type()
            )));
            return;
        }
    };
    health.record_success();
    if let Some(chosen) = Stance::from_key(answer.play_key.as_deref()) {
        let before = Stance::from_bits(stance.swap(chosen.to_bits(), Ordering::SeqCst));
        debug!(
            "[StanceBot] Answer stance={} confidence={} (was {})",
            chosen.key(),
            answer.confidence.map_or_else(
                || "null".to_string(),
                |confidence| format!("{confidence:?}")
            ),
            before.key()
        );
    }
}

/// What each plan would cast on one snapshot.
pub struct Turn<'a> {
    eye: &'a BotEye,
    candidates: &'a LlmCandidates,
    rule: Option<InputDecision>,
    urgent: bool,
    dearest_cost: i32,
}

impl<'a> Turn<'a> {
    pub fn new(
        eye: &'a BotEye,
        candidates: &'a LlmCandidates,
        rule: Option<InputDecision>,
    ) -> Self {
        Self {
            eye,
            candidates,
            rule,
            urgent: candidates
                .state()
                .get("enemyNearOurBase")
                .and_then(LlmJson::as_bool)
                == Some(true),
            dearest_cost: dearest_cost(candidates.state()),
        }
    }

    pub fn play(&self, stance: Stance) -> Option<InputDecision> {
        if stance == Stance::Defend || self.urgent {
            return self.rule.clone();
        }
        let play = if stance == Stance::Attack {
            self.attack_play()
        } else {
            self.save_play()
        };
        if let Some(play) = play {
            return Some(cast(play, stance));
        }
        if self.eye.mana >= MANA_GUARD {
            self.rule.clone()
        } else {
            None
        }
    }

    fn plays(&self) -> impl Iterator<Item = &'a Play> {
        self.candidates.plays().iter().map(|(_, play)| play)
    }

    fn attack_play(&self) -> Option<&'a Play> {
        let base_hit = first_max_by(self.plays().filter(|play| play.base_damage > 0.0), |play| {
            play.base_damage / play.mana_cost.max(1) as f64
        });
        if base_hit.is_some() {
            return base_hit;
        }
        first_max_by(self.plays().filter(|play| play.summon), |play| {
            play.mana_cost as f64
        })
    }

    fn save_play(&self) -> Option<&'a Play> {
        first_max_by(
            self.plays()
                .filter(|play| play.mana_cost >= self.dearest_cost),
            |play| play.base_damage + play.unit_damage,
        )
    }

    /// The option text jev reads for each plan, saying what it would cast right now.
    pub fn criteria(&self) -> LlmJsonMap {
        const BLOCKED: &str =
            "not possible now, an enemy unit is close to our base, so this defends instead.";
        let mut criteria = LlmJsonMap::new();
        let attack = if self.urgent {
            BLOCKED.to_string()
        } else {
            self.attack_play().map_or_else(
                || "nothing in hand can reach the enemy base or push; hold mana.".to_string(),
                |play| format!("cast {}", play.description),
            )
        };
        criteria.put(Stance::Attack.key(), format!("Attack: {attack}"));
        let defend = match &self.rule {
            None => "nothing to defend with right now; hold mana.".to_string(),
            Some(rule) => format!("the cautious rule bot's play: {}", self.describe(rule)),
        };
        criteria.put(Stance::Defend.key(), format!("Defend: {defend}"));
        let save = if self.urgent {
            BLOCKED.to_string()
        } else {
            self.save_play().map_or_else(
                || {
                    format!(
                        "cast nothing until the dearest card in hand (cost {}) is affordable; mana is {} now.",
                        self.dearest_cost, self.eye.mana
                    )
                },
                |play| format!("the dearest card is affordable, cast {}", play.description),
            )
        };
        criteria.put(Stance::Save.key(), format!("Save: {save}"));
        criteria
    }

    fn describe(&self, decision: &InputDecision) -> String {
        self.plays()
            .filter(|play| play.magic_id == decision.magic_id)
            .min_by(|a, b| {
                a.target
                    .distance(decision.target)
                    .total_cmp(&b.target.distance(decision.target))
            })
            .map_or_else(|| decision.reason.clone(), |play| play.description.clone())
    }
}

fn cast(play: &Play, stance: Stance) -> InputDecision {
    InputDecision {
        magic_id: play.magic_id,
        target: play.target,
        rule_id: format!("llm.jev.{}", stance.key()),
        reason: truncate(&format!("{}: {}", stance.key(), play.description)),
    }
}

fn dearest_cost(state: &LlmJsonMap) -> i32 {
    let Some(cards) = state.get("hand").and_then(LlmJson::as_list) else {
        return i32::MAX;
    };
    cards
        .iter()
        .filter_map(LlmJson::as_map)
        .filter_map(|card| card.get("cost").and_then(LlmJson::as_number_int))
        .filter(|&cost| cost < UNPRICED_COST)
        .max()
        .unwrap_or(i32::MAX)
}

/// `Stream.max(Comparator.comparingDouble(key))`: the first of the greatest.
fn first_max_by<T>(items: impl Iterator<Item = T>, key: impl Fn(&T) -> f64) -> Option<T> {
    let mut best: Option<(f64, T)> = None;
    for item in items {
        let item_key = key(&item);
        if best
            .as_ref()
            .is_none_or(|(best_key, _)| item_key.total_cmp(best_key).is_gt())
        {
            best = Some((item_key, item));
        }
    }
    best.map(|(_, item)| item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::llm::llm_http_client::LlmHttpResponse;
    use crate::bot::llm::test_support::fixtures::{
        self, FIRE_SHOT_ID, ROCK_GOLEM_ID, SLIME_SUMMON_ID,
    };
    use crate::bot::llm::test_support::{FnHttpClient, ManualClock, ManualExecutor};
    use ac_sim::game::domain::bot::bot_persona::BotBrainType;
    use ac_sim::game::domain::object::vector3::Vector3;

    fn rule_decision() -> InputDecision {
        InputDecision {
            magic_id: FIRE_SHOT_ID,
            target: Vector3::new(6.0, 0.0, 6.5),
            rule_id: "rule.test".to_string(),
            reason: "rule".to_string(),
        }
    }

    struct FixedRule;

    impl BotDecisionSource for FixedRule {
        fn think(&self, _: &BotEye, _: &Parameters, _: Master, _: bool) -> Option<InputDecision> {
            Some(rule_decision())
        }
    }

    struct Fixture {
        executor: Arc<ManualExecutor>,
        answer: Arc<Mutex<String>>,
        _clock: ManualClock,
        health: Arc<LlmProviderHealth>,
    }

    impl Fixture {
        fn new() -> Self {
            let clock = ManualClock::new(1_000_000);
            Self {
                executor: Arc::new(ManualExecutor::default()),
                answer: Arc::new(Mutex::new(stance_answer("attack"))),
                health: Arc::new(LlmProviderHealth::new(BotBrainType::Jev, clock.clock())),
                _clock: clock,
            }
        }

        fn source(&self) -> StanceDecisionSource {
            let answer = self.answer.clone();
            let http = FnHttpClient::new(move |_, _, _| {
                Ok(LlmHttpResponse::new(
                    200,
                    answer.lock().expect("test lock").clone(),
                    None,
                ))
            });
            StanceDecisionSource::new(
                Box::new(FixedRule),
                Arc::new(JevProviderClient::new(
                    "https://jev.test/v1/systemone",
                    "jev-latest",
                )),
                Arc::new(http),
                Arc::new(|| Ok("key".to_string())),
                self.health.clone(),
                self.executor.clone(),
                fixtures::builder(),
                "jev-latest".to_string(),
                500,
            )
        }
    }

    fn stance_answer(key: &str) -> String {
        format!(
            r#"{{"answers":{{"stance":{{"type":"choice","choice":"{key}","confidence":0.8}}}}}}"#
        )
    }

    fn think(source: &StanceDecisionSource, eye: &BotEye) -> Option<InputDecision> {
        source.think(eye, &fixtures::parameters(), Master::LeftPlayer, false)
    }

    fn candidates(eye: &BotEye, parameters: &Parameters) -> LlmCandidates {
        fixtures::builder().build(eye, parameters, Master::LeftPlayer, None)
    }

    fn quiet(cards: Vec<i64>, mana: i32) -> BotEye {
        fixtures::quiet_eye(cards, mana)
    }

    #[test]
    fn starts_on_defend_which_is_the_rule_play() {
        let fixture = Fixture::new();
        let source = fixture.source();

        let decision = think(&source, &quiet(vec![FIRE_SHOT_ID, SLIME_SUMMON_ID], 5));

        assert_eq!(source.stance(), Stance::Defend);
        assert_eq!(decision, Some(rule_decision()));
    }

    #[test]
    fn casts_under_the_current_stance_while_the_request_is_in_flight() {
        let fixture = Fixture::new();
        let source = fixture.source();
        let quiet = quiet(vec![FIRE_SHOT_ID, SLIME_SUMMON_ID], 5);

        assert_eq!(
            think(&source, &quiet),
            Some(rule_decision()),
            "acts at once, not after the answer"
        );
        assert_eq!(fixture.executor.pending(), 1);
        assert_eq!(think(&source, &quiet), Some(rule_decision()));
        assert_eq!(
            fixture.executor.pending(),
            1,
            "no second request while one is in flight"
        );

        fixture.executor.run_all();

        assert_eq!(source.stance(), Stance::Attack);
    }

    #[test]
    fn attack_hits_the_enemy_base_when_a_spell_reaches_it() {
        let parameters = fixtures::parameters_builder()
            .with("fire_shot", "range", 20.0)
            .build();
        let eye = quiet(vec![FIRE_SHOT_ID, SLIME_SUMMON_ID], 5);
        let candidates = candidates(&eye, &parameters);

        let decision = Turn::new(&eye, &candidates, Some(rule_decision()))
            .play(Stance::Attack)
            .expect("decision");

        assert_eq!(decision.magic_id, FIRE_SHOT_ID);
        assert_eq!(decision.target, Vector3::new(17.0, 0.0, 5.0));
        assert_eq!(decision.rule_id, "llm.jev.attack");
    }

    #[test]
    fn attack_summons_to_push_when_nothing_reaches_the_base() {
        let eye = quiet(vec![FIRE_SHOT_ID, SLIME_SUMMON_ID], 5);
        let candidates = candidates(&eye, &fixtures::parameters());

        let decision = Turn::new(&eye, &candidates, Some(rule_decision())).play(Stance::Attack);

        assert_eq!(
            decision.map(|decision| decision.magic_id),
            Some(SLIME_SUMMON_ID)
        );
    }

    #[test]
    fn save_holds_until_the_dearest_card_is_affordable() {
        let cards = vec![FIRE_SHOT_ID, ROCK_GOLEM_ID];
        let poor = quiet(cards.clone(), 5);
        let poor_candidates = candidates(&poor, &fixtures::parameters());
        let rich = quiet(cards, 9);
        let rich_candidates = candidates(&rich, &fixtures::parameters());

        assert_eq!(
            Turn::new(&poor, &poor_candidates, Some(rule_decision())).play(Stance::Save),
            None
        );
        assert_eq!(
            Turn::new(&rich, &rich_candidates, Some(rule_decision()))
                .play(Stance::Save)
                .map(|decision| decision.magic_id),
            Some(ROCK_GOLEM_ID)
        );
    }

    #[test]
    fn an_enemy_close_to_the_base_overrides_attack_and_save() {
        let eye = fixtures::eye();
        let candidates = candidates(&eye, &fixtures::parameters());
        let turn = Turn::new(&eye, &candidates, Some(rule_decision()));

        assert_eq!(turn.play(Stance::Attack), Some(rule_decision()));
        assert_eq!(turn.play(Stance::Save), Some(rule_decision()));
    }

    #[test]
    fn an_unknown_answer_keeps_the_stance() {
        let fixture = Fixture::new();
        *fixture.answer.lock().expect("test lock") = stance_answer("p0");
        let source = fixture.source();

        think(&source, &fixtures::eye());
        fixture.executor.run_all();

        assert_eq!(source.stance(), Stance::Defend);
    }

    #[test]
    fn criteria_offer_every_stance() {
        let eye = quiet(vec![FIRE_SHOT_ID, ROCK_GOLEM_ID], 5);
        let candidates = candidates(&eye, &fixtures::parameters());
        let criteria = Turn::new(&eye, &candidates, Some(rule_decision())).criteria();

        assert_eq!(
            criteria.keys().collect::<Vec<_>>(),
            ["attack", "defend", "save"]
        );
        let save = criteria.get_str("save").unwrap_or_default();
        assert!(save.contains("cost 8"));
        assert!(save.contains("mana is 5"));
    }

    #[test]
    fn a_failed_request_leaves_the_stance_and_counts_against_the_provider() {
        let fixture = Fixture::new();
        *fixture.answer.lock().expect("test lock") = "not json".to_string();
        let source = fixture.source();

        think(&source, &quiet(vec![FIRE_SHOT_ID], 5));
        fixture.executor.run_all();

        assert_eq!(source.stance(), Stance::Defend);
        assert_eq!(fixture.health.consecutive_failures(), 1);
    }
}
