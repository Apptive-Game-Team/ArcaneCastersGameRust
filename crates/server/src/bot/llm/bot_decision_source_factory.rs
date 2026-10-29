//! Port of `J/bot/llm/BotDecisionSourceFactory.java`.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ac_sim::game::domain::bot::bot_decision_source::BotDecisionSource;
use ac_sim::game::domain::bot::bot_magic::BotMagicCatalog;
use ac_sim::game::domain::bot::bot_persona::{BotBrainType, BotPersona};
use ac_sim::game::service::bot::bot_counter_evaluator::BotCounterScorer;
use tracing::{debug, warn};

use super::jev_provider_client::{CARD_INSTRUCTIONS, JevProviderClient};
use super::llm_api_key_provider::LlmApiKeyProvider;
use super::llm_bot_properties::LlmBotProperties;
use super::llm_call_failure::LlmCallFailure;
use super::llm_candidate_builder::{LlmCandidateBuilder, RandomSupplier, entropy_random};
use super::llm_decision_source::{KeySupplier, LlmDecisionSource};
use super::llm_executor::{LlmExecutor, LlmThreadPool};
use super::llm_http_client::{LlmHttpClient, LlmHttpError, LlmHttpResponse, ReqwestLlmHttpClient};
use super::llm_key_unavailability_recorder::LlmKeyUnavailabilityRecorder;
use super::llm_provider_client::LlmProviderClient;
use super::llm_provider_health::LlmProviderHealth;
use super::open_router_provider_client::OpenRouterProviderClient;
use super::stance_decision_source::StanceDecisionSource;
use super::{MillisClock, system_clock};

/// Picks the decision source a bot persona's `brain_type` asks for.
///
/// `RULE` gets the rule-based brain. `JEV` and `OPENROUTER` get an [`LlmDecisionSource`] (or,
/// for JEV in the default STANCE mode, a [`StanceDecisionSource`]) that falls back to that same
/// rule brain. Without `LLM_KEY_SECRET` no key can be read, so every LLM persona gets the rule
/// brain and one WARN says why.
///
/// Owns the LLM request pool. It is separate from the bot executor on purpose: that pool runs
/// overflow on the game loop thread, and a blocking HTTP call there would stall the match. This
/// one is small, bounded, and drops a request it has no room for; the bot then plays that tick
/// with the rule brain.
pub struct BotDecisionSourceFactory {
    properties: LlmBotProperties,
    key_provider: Option<Arc<LlmApiKeyProvider>>,
    http_client: Arc<dyn LlmHttpClient>,
    executor: Option<Arc<dyn LlmExecutor>>,
    jev_client: Arc<JevProviderClient>,
    card_client: Arc<JevProviderClient>,
    open_router_client: Arc<OpenRouterProviderClient>,
    health: HashMap<BotBrainType, Arc<LlmProviderHealth>>,
    secret_warned: AtomicBool,
    random: RandomSupplier,
}

impl BotDecisionSourceFactory {
    /// The production factory: requests go through a `reqwest` client driven by `runtime` (a
    /// handle to the server's multi-threaded tokio runtime, e.g. `Handle::current()` taken in
    /// `main`), on a pool of `pool_size` threads that is only started when a key can be read.
    pub fn new(
        properties: LlmBotProperties,
        key_provider: Option<Arc<LlmApiKeyProvider>>,
        recorder: Option<Arc<LlmKeyUnavailabilityRecorder>>,
        runtime: tokio::runtime::Handle,
    ) -> Result<Self, LlmHttpError> {
        let http_client = Arc::new(ReqwestLlmHttpClient::new(
            Duration::from_millis(properties.timeout_ms as u64),
            runtime,
        )?);
        let executor: Option<Arc<dyn LlmExecutor>> = if key_provider
            .as_ref()
            .is_some_and(|provider| provider.is_configured())
        {
            LlmThreadPool::new(properties.pool_size as usize)
                .map(|pool| pool as Arc<dyn LlmExecutor>)
        } else {
            None
        };
        Ok(Self::with_parts(
            properties,
            key_provider,
            recorder,
            http_client,
            executor,
            system_clock(),
            entropy_random(),
        ))
    }

    /// Every collaborator injected, for tests and tools.
    pub fn with_parts(
        properties: LlmBotProperties,
        key_provider: Option<Arc<LlmApiKeyProvider>>,
        recorder: Option<Arc<LlmKeyUnavailabilityRecorder>>,
        http_client: Arc<dyn LlmHttpClient>,
        executor: Option<Arc<dyn LlmExecutor>>,
        clock: MillisClock,
        random: RandomSupplier,
    ) -> Self {
        let jev_client = Arc::new(JevProviderClient::new(
            &properties.jev_url,
            &properties.jev_default_model,
        ));
        let card_client = Arc::new(JevProviderClient::with_instructions(
            &properties.jev_url,
            &properties.jev_default_model,
            CARD_INSTRUCTIONS,
        ));
        let open_router_client = Arc::new(OpenRouterProviderClient::new(
            &properties.openrouter_url,
            &properties.openrouter_default_model,
        ));
        let mut health = HashMap::new();
        for provider in [BotBrainType::Jev, BotBrainType::Openrouter] {
            let recorder = recorder.clone();
            let key_provider = key_provider.clone();
            health.insert(
                provider,
                Arc::new(LlmProviderHealth::with_listener(
                    provider,
                    clock.clone(),
                    Box::new(move |failure: &LlmCallFailure| {
                        if let Some(recorder) = &recorder {
                            recorder.record_failure(provider, failure);
                        }
                        if let Some(key_provider) = &key_provider {
                            key_provider.invalidate(provider);
                        }
                    }),
                )),
            );
        }
        Self {
            properties,
            key_provider,
            http_client,
            executor,
            jev_client,
            card_client,
            open_router_client,
            health,
            secret_warned: AtomicBool::new(false),
            random,
        }
    }

    /// A factory that only ever hands out the rule brain, for tests and tools without a
    /// database.
    pub fn rule_only() -> Self {
        Self::with_parts(
            LlmBotProperties::defaults(),
            None,
            None,
            Arc::new(RuleOnlyHttpClient),
            None,
            system_clock(),
            entropy_random(),
        )
    }

    /// 검증된 참가자 snapshot에서 정책을 고정한다. 최소 한 슬롯이 인간이므로 모델 봇은 하나다.
    /// 키는 여기서 조회하지 않고 기존 request worker의 supplier가 읽는다.
    pub fn lockstep_models(
        &self,
        profiles: &[ac_data::game::lockstep_snapshot::ParticipantSnapshot; 2],
    ) -> (
        Vec<crate::lockstep_model::ModelPolicySnapshot>,
        Option<crate::lockstep_model::ModelGateway>,
    ) {
        use crate::lockstep_model::{ModelGateway, ModelSlot, policy_snapshot};

        let configured = self.executor.is_some()
            && self
                .key_provider
                .as_ref()
                .is_some_and(|provider| provider.is_configured());
        let mut policies = Vec::new();
        let mut slots = HashMap::new();
        let mut provider_type = BotBrainType::Rule;
        for (slot, profile) in profiles.iter().enumerate() {
            let Some(persona) = profile.persona.as_ref().map(|snapshot| &snapshot.persona) else {
                continue;
            };
            let brain_type = match persona.normalized_brain_type() {
                ac_data::bot::bot_persona::BotBrainType::Rule => continue,
                ac_data::bot::bot_persona::BotBrainType::Jev => BotBrainType::Jev,
                ac_data::bot::bot_persona::BotBrainType::Openrouter => BotBrainType::Openrouter,
            };
            let policy = policy_snapshot(slot, brain_type, &self.properties, configured);
            let usable = !policy.fallback_to_rule;
            policies.push(policy.clone());
            if !usable {
                continue;
            }
            let Some(health) = self.health.get(&brain_type).cloned() else {
                continue;
            };
            let client: Arc<dyn LlmProviderClient> = if brain_type == BotBrainType::Jev {
                if self.properties.jev_card() {
                    self.card_client.clone()
                } else {
                    self.jev_client.clone()
                }
            } else {
                self.open_router_client.clone()
            };
            let model = persona
                .normalized_llm_model()
                .unwrap_or_else(|| client.default_model().to_string());
            slots.insert(
                slot,
                Arc::new(ModelSlot {
                    brain_type,
                    client,
                    jev: (brain_type == BotBrainType::Jev).then(|| self.jev_client.clone()),
                    stance: brain_type == BotBrainType::Jev && self.properties.jev_stance(),
                    model,
                    health,
                    terminal_ticks: policy.terminal_ticks,
                    min_interval_ticks: policy.min_interval_ticks,
                }),
            );
            provider_type = brain_type;
        }
        let (Some(executor), Some(key_provider)) = (&self.executor, &self.key_provider) else {
            return (policies, None);
        };
        if slots.is_empty() {
            return (policies, None);
        }
        let key_provider = key_provider.clone();
        let supplier: KeySupplier = Arc::new(move || key_provider.require_key(provider_type));
        // SessionBotControl의 첫 generation은 0이며 ModelGateway의 초기값과 같다.
        let gateway =
            ModelGateway::new(slots, self.http_client.clone(), supplier, executor.clone());
        (policies, Some(gateway))
    }

    /// 초기 기록의 정책과 실제 모델 이름을 유지하고 URL·key는 현재 서버 IO 설정만 사용한다.
    pub fn restore_lockstep_models(
        &self,
        policies: &[crate::lockstep_model::ModelPolicySnapshot],
        models: &[(usize, String)],
    ) -> Result<Option<crate::lockstep_model::ModelGateway>, &'static str> {
        use crate::lockstep_model::{ModelGateway, ModelSlot};
        let mut slots = HashMap::new();
        let mut provider_type = BotBrainType::Rule;
        for policy in policies.iter().filter(|p| !p.fallback_to_rule) {
            let brain_type = match policy.brain_type.as_str() {
                "Jev" | "JEV" => BotBrainType::Jev,
                "Openrouter" | "OPENROUTER" => BotBrainType::Openrouter,
                _ => return Err("invalid frozen model provider"),
            };
            let client: Arc<dyn LlmProviderClient> = match brain_type {
                BotBrainType::Jev if policy.mode == "CARD" => self.card_client.clone(),
                BotBrainType::Jev => self.jev_client.clone(),
                _ => self.open_router_client.clone(),
            };
            let model = models
                .iter()
                .find(|(slot, _)| *slot == policy.slot)
                .map(|(_, model)| model.clone())
                .ok_or("missing frozen model name")?;
            slots.insert(
                policy.slot,
                Arc::new(ModelSlot {
                    brain_type,
                    client,
                    jev: (brain_type == BotBrainType::Jev).then(|| self.jev_client.clone()),
                    stance: policy.mode == "STANCE",
                    model,
                    health: self
                        .health
                        .get(&brain_type)
                        .cloned()
                        .ok_or("model health unavailable")?,
                    terminal_ticks: policy.terminal_ticks,
                    min_interval_ticks: policy.min_interval_ticks,
                }),
            );
            provider_type = brain_type;
        }
        if slots.is_empty() {
            return Ok(None);
        }
        let provider = self
            .key_provider
            .clone()
            .ok_or("model key provider unavailable after restart")?;
        let executor = self
            .executor
            .clone()
            .ok_or("model executor unavailable after restart")?;
        let supplier: KeySupplier = Arc::new(move || provider.require_key(provider_type));
        Ok(Some(ModelGateway::new(
            slots,
            self.http_client.clone(),
            supplier,
            executor,
        )))
    }

    /// `rule` is the rule brain built for this persona; it is returned as is for a `RULE`
    /// persona and whenever no provider can be called, and is the fallback of an LLM source.
    pub fn create(
        &self,
        persona: &BotPersona,
        magic_catalog: Arc<dyn BotMagicCatalog>,
        counter_evaluator: Arc<dyn BotCounterScorer>,
        rule: Box<dyn BotDecisionSource>,
    ) -> Box<dyn BotDecisionSource> {
        let brain_type = persona.normalized_brain_type();
        if !brain_type.uses_llm() {
            return rule;
        }
        let (Some(executor), Some(key_provider)) = (&self.executor, &self.key_provider) else {
            self.warn_secret_once();
            return rule;
        };
        if !key_provider.is_configured() {
            self.warn_secret_once();
            return rule;
        }
        let Some(health) = self.health.get(&brain_type).cloned() else {
            return rule;
        };
        let client: Arc<dyn LlmProviderClient> = if brain_type == BotBrainType::Jev {
            self.jev_client.clone()
        } else {
            self.open_router_client.clone()
        };
        let model = persona
            .normalized_llm_model()
            .unwrap_or_else(|| client.default_model().to_string());
        debug!(
            "[LlmBot {}] Persona {} plays with model {}",
            brain_type, persona.name, model
        );
        let key_supplier: KeySupplier = {
            let key_provider = key_provider.clone();
            Arc::new(move || key_provider.require_key(brain_type))
        };
        let counter_evaluator = Some(counter_evaluator);
        let min_interval_millis = self.min_interval_millis(brain_type);
        if brain_type == BotBrainType::Jev && self.properties.jev_card() {
            return Box::new(LlmDecisionSource::new(
                rule,
                self.card_client.clone(),
                self.http_client.clone(),
                key_supplier,
                health,
                executor.clone(),
                LlmCandidateBuilder::cards(magic_catalog, counter_evaluator, self.random.clone()),
                model,
                min_interval_millis,
            ));
        }
        let candidate_builder =
            LlmCandidateBuilder::with_random(magic_catalog, counter_evaluator, self.random.clone());
        if brain_type == BotBrainType::Jev && self.properties.jev_stance() {
            return Box::new(StanceDecisionSource::new(
                rule,
                self.jev_client.clone(),
                self.http_client.clone(),
                key_supplier,
                health,
                executor.clone(),
                candidate_builder,
                model,
                min_interval_millis,
            ));
        }
        Box::new(LlmDecisionSource::new(
            rule,
            client,
            self.http_client.clone(),
            key_supplier,
            health,
            executor.clone(),
            candidate_builder,
            model,
            min_interval_millis,
        ))
    }

    /// jev answers in about 0.2 seconds, so it gets its own, shorter spacing between requests.
    pub fn min_interval_millis(&self, brain_type: BotBrainType) -> i64 {
        if brain_type == BotBrainType::Jev {
            self.properties.jev_min_interval_ms as i64
        } else {
            self.properties.min_interval_ms as i64
        }
    }

    /// `@PreDestroy shutdown`: stops the request pool.
    pub fn shutdown(&self) {
        if let Some(executor) = &self.executor {
            executor.shutdown();
        }
    }

    fn warn_secret_once(&self) {
        if self
            .secret_warned
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            warn!(
                "[LlmBot] LLM_KEY_SECRET is blank, so no provider API key can be read; every JEV and OPENROUTER bot persona plays with the rule brain"
            );
        }
    }
}

/// The rule-only factory makes no HTTP calls.
struct RuleOnlyHttpClient;

impl LlmHttpClient for RuleOnlyHttpClient {
    fn post(
        &self,
        _uri: &str,
        _headers: &[(String, String)],
        _body: &str,
    ) -> Result<LlmHttpResponse, LlmHttpError> {
        Err(LlmHttpError::Io(
            "The rule-only factory makes no HTTP calls.".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::llm::llm_api_key_repository::StoredKey;
    use crate::bot::llm::llm_bot_properties::{
        DEFAULT_MIN_INTERVAL_MS, JEV_MODE_CARD, LlmBotPropertyValues,
    };
    use crate::bot::llm::llm_key_cipher::LlmKeyCipher;
    use crate::bot::llm::test_support::fixtures;
    use crate::bot::llm::test_support::{
        FakeRepository, FnHttpClient, ManualExecutor, NeutralCounters,
    };
    use crate::config::property_source::PropertySource;
    use ac_sim::game::domain::bot::bot_brain::InputDecision;
    use ac_sim::game::domain::bot::bot_eye::BotEye;
    use ac_sim::game::domain::bot::bot_persona::{BotTemperament, BotTier};
    use ac_sim::game::domain::object::vector3::Vector3;
    use ac_sim::game::domain::parameters::Parameters;
    use ac_sim::game::dto::Master;
    use std::sync::Mutex;

    /// Marks the rule brain so a test can tell it came back unchanged.
    struct MarkerRule;

    const MARKER_RULE_ID: &str = "rule.marker";

    impl BotDecisionSource for MarkerRule {
        fn think(&self, _: &BotEye, _: &Parameters, _: Master, _: bool) -> Option<InputDecision> {
            Some(InputDecision {
                magic_id: fixtures::FIRE_SHOT_ID,
                target: Vector3::new(6.0, 0.0, 6.5),
                rule_id: MARKER_RULE_ID.to_string(),
                reason: "rule".to_string(),
            })
        }
    }

    fn persona(brain_type: BotBrainType) -> BotPersona {
        BotPersona {
            user_id: -7,
            name: "Bot".to_string(),
            tier: BotTier::Beginner,
            thinking_time_ms: 250,
            reaction_interval_frames: 8,
            counter_aggression: 0.25,
            enabled: true,
            hospitality: false,
            temperament: BotTemperament::Warm,
            brain_type,
            llm_model: None,
        }
    }

    /// A key provider over a fake table; `stored_key` puts a JEV row encrypted with `secret`.
    fn key_provider(secret: &str, stored_key: Option<&str>) -> Arc<LlmApiKeyProvider> {
        let repository = Arc::new(FakeRepository::default());
        let cipher = LlmKeyCipher::new(secret);
        if let Some(key) = stored_key {
            repository.set_row(
                "JEV",
                Some(StoredKey {
                    encrypted_key: cipher.encrypt("JEV", key).expect("encrypts"),
                    unavailable: false,
                    unavailable_reason: None,
                }),
            );
        }
        let recorder = Arc::new(LlmKeyUnavailabilityRecorder::new(
            repository.clone(),
            &LlmBotProperties::defaults(),
        ));
        Arc::new(LlmApiKeyProvider::new(repository, cipher, recorder))
    }

    struct Fixture {
        factory: BotDecisionSourceFactory,
        executor: Arc<ManualExecutor>,
        sent: Arc<Mutex<Vec<String>>>,
    }

    fn fixture(properties: LlmBotProperties, key_provider: Arc<LlmApiKeyProvider>) -> Fixture {
        let executor = Arc::new(ManualExecutor::default());
        let sent = Arc::new(Mutex::new(Vec::new()));
        let seen = sent.clone();
        let factory = BotDecisionSourceFactory::with_parts(
            properties,
            Some(key_provider),
            None,
            Arc::new(FnHttpClient::new(move |_, _, body| {
                seen.lock().expect("test lock").push(body.to_string());
                Ok(LlmHttpResponse::new(500, "", None))
            })),
            Some(executor.clone()),
            system_clock(),
            fixtures::seeded_random(7),
        );
        Fixture {
            factory,
            executor,
            sent,
        }
    }

    impl Fixture {
        fn create(&self, brain_type: BotBrainType) -> Box<dyn BotDecisionSource> {
            create(&self.factory, brain_type)
        }

        /// The rule brain answers at once and hands nothing to the request pool.
        fn is_rule(&self, source: &dyn BotDecisionSource) -> bool {
            let pending = self.executor.pending();
            think(source).is_some_and(|decision| decision.rule_id == MARKER_RULE_ID)
                && self.executor.pending() == pending
        }
    }

    fn create(
        factory: &BotDecisionSourceFactory,
        brain_type: BotBrainType,
    ) -> Box<dyn BotDecisionSource> {
        factory.create(
            &persona(brain_type),
            Arc::new(fixtures::catalog()),
            Arc::new(NeutralCounters),
            Box::new(MarkerRule),
        )
    }

    fn think(source: &dyn BotDecisionSource) -> Option<InputDecision> {
        source.think(
            &fixtures::eye(),
            &fixtures::parameters(),
            Master::LeftPlayer,
            false,
        )
    }

    #[test]
    fn rule_brain_type_gets_the_rule_brain() {
        let rule_only = create(&BotDecisionSourceFactory::rule_only(), BotBrainType::Rule);
        assert_eq!(
            think(rule_only.as_ref()).map(|decision| decision.rule_id),
            Some(MARKER_RULE_ID.to_string())
        );

        let fixture = fixture(LlmBotProperties::defaults(), key_provider("secret", None));
        assert!(fixture.is_rule(fixture.create(BotBrainType::Rule).as_ref()));
    }

    #[test]
    fn without_the_secret_an_llm_persona_plays_as_rule() {
        let fixture = fixture(LlmBotProperties::defaults(), key_provider("", None));

        assert!(fixture.is_rule(fixture.create(BotBrainType::Jev).as_ref()));
        assert!(fixture.is_rule(fixture.create(BotBrainType::Openrouter).as_ref()));
        assert_eq!(
            think(create(&BotDecisionSourceFactory::rule_only(), BotBrainType::Jev).as_ref())
                .map(|decision| decision.rule_id),
            Some(MARKER_RULE_ID.to_string())
        );
        fixture.factory.shutdown();
    }

    #[test]
    fn with_the_secret_an_llm_persona_gets_the_llm_source() {
        let fixture = fixture(LlmBotProperties::defaults(), key_provider("secret", None));

        // An LLM source sends its first request and waits instead of casting.
        let open_router = fixture.create(BotBrainType::Openrouter);
        assert_eq!(think(open_router.as_ref()), None);
        assert_eq!(fixture.executor.pending(), 1);
        // A stance source casts the rule brain's play at once (it starts on defend) and asks in
        // the background: jev plays in stance mode by default.
        let jev = fixture.create(BotBrainType::Jev);
        assert_eq!(
            think(jev.as_ref()).map(|decision| decision.rule_id),
            Some(MARKER_RULE_ID.to_string())
        );
        assert_eq!(fixture.executor.pending(), 2);
        fixture.factory.shutdown();
    }

    #[test]
    fn in_card_mode_a_jev_persona_gets_the_llm_source_with_the_card_menu() {
        let card = LlmBotProperties::new(LlmBotPropertyValues {
            jev_mode: Some("card".to_string()),
            ..LlmBotPropertyValues::default()
        });
        assert_eq!(card.jev_mode, JEV_MODE_CARD);
        let fixture = fixture(card, key_provider("secret", Some("sk-jev")));

        let jev = fixture.create(BotBrainType::Jev);
        assert_eq!(think(jev.as_ref()), None, "asks and waits");
        fixture.executor.run_all();

        let sent = fixture.sent.lock().expect("test lock");
        let body = sent.first().expect("one request");
        assert!(body.contains("You decide which card to play"));
        assert!(body.contains(r#""criteria":{"fire_shot":"#));
        fixture.factory.shutdown();
    }

    // LlmBeanWiringTest.spacesJevRequestsWithItsOwnInterval, bound from the environment.
    #[test]
    fn spaces_jev_requests_with_its_own_interval() {
        let properties = LlmBotProperties::from_source(&PropertySource::from_pairs(&[
            ("LLM_KEY_SECRET", "s3cret"),
            ("BOT_LLM_JEV_MIN_INTERVAL_MS", "300"),
        ]))
        .expect("valid properties");
        let fixture = fixture(properties, key_provider("s3cret", None));

        assert_eq!(fixture.factory.min_interval_millis(BotBrainType::Jev), 300);
        assert_eq!(
            fixture
                .factory
                .min_interval_millis(BotBrainType::Openrouter),
            DEFAULT_MIN_INTERVAL_MS as i64
        );
    }

    // LlmBeanWiringTest.buildsTheFactoryAndItsCollaborators: the production constructor builds
    // its HTTP client and request pool from the properties.
    #[test]
    fn builds_the_production_factory_and_its_collaborators() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("runtime");
        let properties = LlmBotProperties::from_source(&PropertySource::from_pairs(&[(
            "LLM_KEY_SECRET",
            "s3cret",
        )]))
        .expect("valid properties");
        let cipher = LlmKeyCipher::new(properties.key_secret());

        let configured = BotDecisionSourceFactory::new(
            properties.clone(),
            Some(key_provider("s3cret", None)),
            None,
            runtime.handle().clone(),
        )
        .expect("factory");
        let blank = BotDecisionSourceFactory::new(
            properties,
            Some(key_provider("", None)),
            None,
            runtime.handle().clone(),
        )
        .expect("factory");

        assert!(configured.executor.is_some());
        assert!(blank.executor.is_none(), "no pool without a secret");
        assert_eq!(
            cipher
                .encrypt("JEV", "sk-wiring")
                .and_then(|stored| cipher.decrypt("JEV", &stored))
                .as_deref(),
            Ok("sk-wiring")
        );
        configured.shutdown();
    }
}
