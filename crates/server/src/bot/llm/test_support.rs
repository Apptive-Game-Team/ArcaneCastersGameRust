//! Fakes shared by the LLM brain tests, and the board of Java's `LlmTestFixtures`.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use ac_sim::game::domain::bot::bot_magic::{
    BotMagic, BotMagicCatalog, BotMagicKind, SummonedBodies,
};
use ac_sim::game::domain::bot::bot_visible_object::BotVisibleObject;
use ac_sim::game::domain::magic::element_type::ElementType;
use ac_sim::game::domain::parameters::{ParameterSource, Parameters};
use ac_sim::game::service::bot::bot_counter_evaluator::BotCounterScorer;

use super::MillisClock;
use super::llm_api_key_repository::{LlmApiKeyRepository, StoredKey};
use super::llm_executor::{LlmExecutor, LlmTask, RejectedExecution};
use super::llm_http_client::{LlmHttpClient, LlmHttpError, LlmHttpResponse};

/// A clock the test moves by hand.
#[derive(Clone)]
pub struct ManualClock(Arc<AtomicI64>);

impl ManualClock {
    pub fn new(start: i64) -> Self {
        Self(Arc::new(AtomicI64::new(start)))
    }

    pub fn clock(&self) -> MillisClock {
        let now = self.0.clone();
        Arc::new(move || now.load(Ordering::SeqCst))
    }

    pub fn set(&self, millis: i64) {
        self.0.store(millis, Ordering::SeqCst);
    }

    pub fn advance(&self, millis: i64) {
        self.0.fetch_add(millis, Ordering::SeqCst);
    }
}

/// Queues tasks until the test runs them, as Java's `ManualExecutor`.
#[derive(Default)]
pub struct ManualExecutor {
    queue: Mutex<VecDeque<LlmTask>>,
}

impl ManualExecutor {
    pub fn pending(&self) -> usize {
        self.queue.lock().expect("test lock").len()
    }

    pub fn run_all(&self) {
        loop {
            let task = self.queue.lock().expect("test lock").pop_front();
            match task {
                Some(task) => task(),
                None => return,
            }
        }
    }
}

impl LlmExecutor for ManualExecutor {
    fn execute(&self, task: LlmTask) -> Result<(), RejectedExecution> {
        self.queue.lock().expect("test lock").push_back(task);
        Ok(())
    }
}

/// Runs each task on the calling thread before returning, as Java's tests pass `Runnable::run`.
pub struct InlineExecutor;

impl LlmExecutor for InlineExecutor {
    fn execute(&self, task: LlmTask) -> Result<(), RejectedExecution> {
        task();
        Ok(())
    }
}

/// A pool that is always full.
pub struct RejectingExecutor;

impl LlmExecutor for RejectingExecutor {
    fn execute(&self, _task: LlmTask) -> Result<(), RejectedExecution> {
        Err(RejectedExecution)
    }
}

type PostFn =
    dyn Fn(&str, &[(String, String)], &str) -> Result<LlmHttpResponse, LlmHttpError> + Send + Sync;

/// An HTTP client made of a closure, as Java's lambda fakes.
pub struct FnHttpClient(Box<PostFn>);

impl FnHttpClient {
    pub fn new(
        post: impl Fn(&str, &[(String, String)], &str) -> Result<LlmHttpResponse, LlmHttpError>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self(Box::new(post))
    }
}

impl LlmHttpClient for FnHttpClient {
    fn post(
        &self,
        uri: &str,
        headers: &[(String, String)],
        body: &str,
    ) -> Result<LlmHttpResponse, LlmHttpError> {
        (self.0)(uri, headers, body)
    }
}

/// `llm_api_keys` in memory: rows by provider, every read counted, every write recorded.
#[derive(Default)]
pub struct FakeRepository {
    rows: Mutex<HashMap<String, Option<StoredKey>>>,
    reads: Mutex<HashMap<String, usize>>,
    marks: Mutex<Vec<(String, i64, String)>>,
    mark_attempts: Mutex<usize>,
    fail_reads: AtomicBool,
    fail_writes: AtomicBool,
}

impl FakeRepository {
    pub fn set_row(&self, provider: &str, row: Option<StoredKey>) {
        self.rows
            .lock()
            .expect("test lock")
            .insert(provider.to_string(), row);
    }

    pub fn reads(&self, provider: &str) -> usize {
        self.reads
            .lock()
            .expect("test lock")
            .get(provider)
            .copied()
            .unwrap_or(0)
    }

    /// Successful `mark_unavailable` calls: provider, minutes, reason.
    pub fn marks(&self) -> Vec<(String, i64, String)> {
        self.marks.lock().expect("test lock").clone()
    }

    pub fn mark_attempts(&self) -> usize {
        *self.mark_attempts.lock().expect("test lock")
    }

    pub fn fail_reads(&self) {
        self.fail_reads.store(true, Ordering::SeqCst);
    }

    pub fn fail_writes(&self) {
        self.fail_writes.store(true, Ordering::SeqCst);
    }
}

impl LlmApiKeyRepository for FakeRepository {
    fn find_stored_key(&self, provider: &str) -> Result<Option<StoredKey>, String> {
        *self
            .reads
            .lock()
            .expect("test lock")
            .entry(provider.to_string())
            .or_insert(0) += 1;
        if self.fail_reads.load(Ordering::SeqCst) {
            return Err("db down".to_string());
        }
        Ok(self
            .rows
            .lock()
            .expect("test lock")
            .get(provider)
            .cloned()
            .flatten())
    }

    fn mark_unavailable(&self, provider: &str, minutes: i64, reason: &str) -> Result<u64, String> {
        *self.mark_attempts.lock().expect("test lock") += 1;
        if self.fail_writes.load(Ordering::SeqCst) {
            return Err("db down".to_string());
        }
        self.marks.lock().expect("test lock").push((
            provider.to_string(),
            minutes,
            reason.to_string(),
        ));
        Ok(1)
    }
}

/// Parameters as Java's Mockito fixtures give them: the listed values, and 0.0 for every other
/// read whatever default the caller passed.
#[derive(Default, Clone)]
pub struct ZeroDefaultParameters {
    exact: HashMap<(String, String), f64>,
    prefixed: Vec<(String, String, f64)>,
}

impl ZeroDefaultParameters {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, game_object: &str, parameter: &str, value: f64) -> Self {
        self.exact
            .insert((game_object.to_string(), parameter.to_string()), value);
        self
    }

    /// Every object whose name starts with `prefix`.
    pub fn with_prefix(mut self, prefix: &str, parameter: &str, value: f64) -> Self {
        self.prefixed
            .push((prefix.to_string(), parameter.to_string(), value));
        self
    }

    pub fn build(self) -> Parameters {
        Parameters::new(Arc::new(self))
    }
}

impl ParameterSource for ZeroDefaultParameters {
    fn find_value(&self, game_object: &str, parameter: &str) -> Option<f64> {
        self.exact
            .get(&(game_object.to_string(), parameter.to_string()))
            .copied()
            .or_else(|| {
                self.prefixed
                    .iter()
                    .find(|(prefix, name, _)| game_object.starts_with(prefix) && name == parameter)
                    .map(|(_, _, value)| *value)
            })
    }

    fn value_or_default(&self, game_object: &str, parameter: &str, _default_value: f64) -> f64 {
        self.find_value(game_object, parameter).unwrap_or(0.0)
    }
}

pub struct FakeMagic {
    id: i64,
    name: String,
    summoning: Option<SummonedBodies>,
}

impl BotMagic for FakeMagic {
    fn id(&self) -> i64 {
        self.id
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn element(&self) -> ElementType {
        ElementType::None
    }

    fn kind(&self) -> BotMagicKind {
        BotMagicKind::Other
    }

    fn class_name(&self) -> &str {
        "TestMagic"
    }

    fn summoning(&self) -> Option<SummonedBodies> {
        self.summoning
    }
}

#[derive(Default)]
pub struct FakeCatalog {
    magics: HashMap<i64, Arc<dyn BotMagic>>,
}

impl FakeCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, magic: FakeMagic) -> Self {
        self.magics.insert(magic.id, Arc::new(magic));
        self
    }
}

impl BotMagicCatalog for FakeCatalog {
    fn get_magic(&self, magic_id: i64) -> Option<Arc<dyn BotMagic>> {
        self.magics.get(&magic_id).cloned()
    }

    fn get_all_magics(&self) -> Vec<Arc<dyn BotMagic>> {
        self.magics.values().cloned().collect()
    }
}

/// `mock(BotCounterEvaluator.class)`: zero for everything.
pub struct NeutralCounters;

impl BotCounterScorer for NeutralCounters {
    fn evaluate(&self, _: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
        0.0
    }

    fn evaluate_vulnerability(&self, _: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
        0.0
    }
}

/// Fixed scores per magic id, zero for the rest.
#[derive(Default)]
pub struct FixedCounters {
    evaluate: HashMap<i64, f64>,
    vulnerability: HashMap<i64, f64>,
}

impl FixedCounters {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn evaluate(mut self, magic_id: i64, score: f64) -> Self {
        self.evaluate.insert(magic_id, score);
        self
    }

    pub fn vulnerability(mut self, magic_id: i64, score: f64) -> Self {
        self.vulnerability.insert(magic_id, score);
        self
    }
}

impl BotCounterScorer for FixedCounters {
    fn evaluate(&self, magic: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
        self.evaluate.get(&magic.id()).copied().unwrap_or(0.0)
    }

    fn evaluate_vulnerability(&self, magic: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
        self.vulnerability.get(&magic.id()).copied().unwrap_or(0.0)
    }
}

/// Records the enemy lists `evaluate` is asked about.
pub struct RecordingCounters {
    pub seen: Arc<Mutex<Vec<Vec<BotVisibleObject>>>>,
}

impl BotCounterScorer for RecordingCounters {
    fn evaluate(&self, _: &dyn BotMagic, enemies: &[BotVisibleObject]) -> f64 {
        self.seen.lock().expect("test lock").push(enemies.to_vec());
        0.0
    }

    fn evaluate_vulnerability(&self, _: &dyn BotMagic, _: &[BotVisibleObject]) -> f64 {
        0.0
    }
}

/// Java's `LlmTestFixtures`: a small hand and a board shared by the LLM brain tests.
pub mod fixtures {
    use std::collections::HashMap;
    use std::sync::Arc;

    use ac_sim::game::domain::bot::bot_eye::BotEye;
    use ac_sim::game::domain::bot::bot_magic::SummonedBodies;
    use ac_sim::game::domain::bot::bot_visible_object::BotVisibleObject;
    use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
    use ac_sim::game::domain::object::vector3::Vector3;
    use ac_sim::game::domain::parameters::Parameters;
    use ac_sim::game::dto::Master;
    use ac_sim::game::service::bot::bot_counter_evaluator::BotCounterScorer;
    use ac_sim::game::util::random::JavaRandom;
    use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

    use super::{FakeCatalog, FakeMagic, NeutralCounters, ZeroDefaultParameters};
    use crate::bot::llm::llm_candidate_builder::{LlmCandidateBuilder, RandomSupplier};
    use crate::bot::llm::llm_candidates::LlmCandidates;
    use crate::bot::llm::magic_descriptions::MagicDescriptions;

    pub const FIRE_SHOT_ID: i64 = 3;
    pub const ROCK_GOLEM_ID: i64 = 7;
    pub const SLIME_SUMMON_ID: i64 = 9;

    pub fn magic(id: i64, name: &str) -> FakeMagic {
        FakeMagic {
            id,
            name: name.to_string(),
            summoning: None,
        }
    }

    pub fn summon(
        id: i64,
        name: &str,
        prefab: PrefabType,
        quantity: i32,
        airborne: bool,
    ) -> FakeMagic {
        FakeMagic {
            id,
            name: name.to_string(),
            summoning: Some(SummonedBodies {
                prefab,
                quantity,
                airborne,
            }),
        }
    }

    pub fn catalog() -> FakeCatalog {
        FakeCatalog::new()
            .with(magic(FIRE_SHOT_ID, "fire_shot"))
            .with(summon(
                ROCK_GOLEM_ID,
                "rock_golem_summon",
                PrefabType::RockGolem,
                1,
                false,
            ))
            .with(summon(
                SLIME_SUMMON_ID,
                "wind_slime_summon",
                PrefabType::WindSlime,
                2,
                true,
            ))
    }

    pub fn full_hand() -> Vec<i64> {
        vec![FIRE_SHOT_ID, ROCK_GOLEM_ID, SLIME_SUMMON_ID]
    }

    /// fire_shot costs 3 and deals 20 in radius 1.5 within range 10; rock_golem_summon costs 8
    /// and wind_slime_summon 4, both within range 6.
    pub fn parameters_builder() -> ZeroDefaultParameters {
        ZeroDefaultParameters::new()
            .with("fire_shot", "mana_cost", 3.0)
            .with("fire_shot", "damage", 20.0)
            .with("fire_shot", "radius", 1.5)
            .with("fire_shot", "range", 10.0)
            .with("rock_golem_summon", "mana_cost", 8.0)
            .with("rock_golem_summon", "range", 6.0)
            .with("wind_slime_summon", "mana_cost", 4.0)
            .with("wind_slime_summon", "range", 6.0)
    }

    pub fn parameters() -> Parameters {
        parameters_builder().build()
    }

    /// A targetable object at `(x, 0, z)`.
    pub fn visible(
        id: i32,
        master: Master,
        r#type: PrefabType,
        (x, z): (f32, f32),
        hp: i32,
        mob: bool,
    ) -> BotVisibleObject {
        BotVisibleObject {
            id,
            master,
            r#type,
            position: Vector3::new(x, 0.0, z),
            hp,
            mob,
            targetable: true,
        }
    }

    /// The bot plays the left side with 5 mana: fire_shot is affordable, the golem is not.
    /// Three enemy slimes and an enemy projectile push toward the bot's base at (1, 5); the one
    /// at (3.5, 4) is ahead of the other two, which stand together around (5, 5) with the
    /// projectile.
    pub fn eye() -> BotEye {
        eye_with(vec![FIRE_SHOT_ID, ROCK_GOLEM_ID], 5)
    }

    pub fn eye_with(cards: Vec<i64>, mana: i32) -> BotEye {
        use Master::{LeftPlayer, RightPlayer};
        use PrefabType::{FireShot, FireSlime, Player};
        BotEye::new(
            vec![
                visible(1, RightPlayer, Player, (17.0, 5.0), 88, true),
                visible(2, LeftPlayer, Player, (1.0, 5.0), 90, true),
                visible(10, RightPlayer, FireSlime, (12.0, 4.0), 30, true),
                visible(11, RightPlayer, FireSlime, (6.0, 6.0), 25, true),
                visible(13, RightPlayer, FireSlime, (6.5, 5.5), 15, true),
                visible(14, RightPlayer, FireSlime, (3.5, 4.0), 20, true),
                visible(12, RightPlayer, FireShot, (5.0, 5.0), 10, false),
                visible(20, LeftPlayer, FireSlime, (4.0, 5.0), 40, true),
            ],
            cards,
            mana,
            88,
        )
    }

    /// A board with a single enemy slime far down the lane: nothing is urgent.
    pub fn quiet_eye(cards: Vec<i64>, mana: i32) -> BotEye {
        use Master::{LeftPlayer, RightPlayer};
        use PrefabType::{FireSlime, Player};
        BotEye::new(
            vec![
                visible(1, RightPlayer, Player, (17.0, 5.0), 88, true),
                visible(2, LeftPlayer, Player, (1.0, 5.0), 90, true),
                visible(10, RightPlayer, FireSlime, (14.0, 4.0), 30, true),
            ],
            cards,
            mana,
            88,
        )
    }

    /// `() -> new Random(seed)`.
    pub fn seeded_random(seed: i64) -> RandomSupplier {
        Arc::new(move || Box::new(JavaRandom::new(seed)))
    }

    pub fn builder() -> LlmCandidateBuilder {
        builder_with(Some(Arc::new(NeutralCounters)))
    }

    pub fn builder_with(counters: Option<Arc<dyn BotCounterScorer>>) -> LlmCandidateBuilder {
        LlmCandidateBuilder::with_random(Arc::new(catalog()), counters, seeded_random(7))
    }

    /// The CARD menu with the given card text instead of the bundled magic book.
    pub fn card_builder_with_text(texts: &[(&str, &str)]) -> LlmCandidateBuilder {
        let by_name: HashMap<String, String> = texts
            .iter()
            .map(|(name, text)| (name.to_string(), text.to_string()))
            .collect();
        LlmCandidateBuilder::with_options(
            Arc::new(catalog()),
            Some(Arc::new(NeutralCounters)),
            seeded_random(7),
            true,
            Arc::new(MagicDescriptions::new(by_name)),
        )
    }

    /// `LlmCandidateBuilder.cards(lookup(), neutralCounters())`, seeded.
    pub fn card_builder_bundled() -> LlmCandidateBuilder {
        LlmCandidateBuilder::cards(
            Arc::new(catalog()),
            Some(Arc::new(NeutralCounters)),
            seeded_random(7),
        )
    }

    pub fn candidates() -> LlmCandidates {
        builder().build(&eye(), &parameters(), Master::LeftPlayer, None)
    }

    /// A JSON value that keeps the order of object keys, for checking the order a body wrote.
    enum Ordered {
        Object(Vec<(String, Ordered)>),
        Other,
    }

    impl<'de> Deserialize<'de> for Ordered {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            deserializer.deserialize_any(OrderedVisitor)
        }
    }

    struct OrderedVisitor;

    impl<'de> Visitor<'de> for OrderedVisitor {
        type Value = Ordered;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("any JSON value")
        }

        fn visit_bool<E>(self, _: bool) -> Result<Ordered, E> {
            Ok(Ordered::Other)
        }

        fn visit_i64<E>(self, _: i64) -> Result<Ordered, E> {
            Ok(Ordered::Other)
        }

        fn visit_u64<E>(self, _: u64) -> Result<Ordered, E> {
            Ok(Ordered::Other)
        }

        fn visit_f64<E>(self, _: f64) -> Result<Ordered, E> {
            Ok(Ordered::Other)
        }

        fn visit_str<E>(self, _: &str) -> Result<Ordered, E> {
            Ok(Ordered::Other)
        }

        fn visit_unit<E>(self) -> Result<Ordered, E> {
            Ok(Ordered::Other)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Ordered, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(Ordered::Other)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
            let mut entries = Vec::new();
            while let Some((key, value)) = map.next_entry::<String, Ordered>()? {
                entries.push((key, value));
            }
            Ok(Ordered::Object(entries))
        }
    }

    /// The keys of the object at `path` in `body`, in the order they were written.
    pub fn ordered_field_names(body: &str, path: &[&str]) -> Vec<String> {
        let mut node: Ordered = serde_json::from_str(body).expect("valid JSON");
        for step in path {
            node = match node {
                Ordered::Object(entries) => entries
                    .into_iter()
                    .find(|(key, _)| key == step)
                    .map(|(_, value)| value)
                    .expect("path exists"),
                Ordered::Other => panic!("{step} is not inside an object"),
            };
        }
        match node {
            Ordered::Object(entries) => entries.into_iter().map(|(key, _)| key).collect(),
            Ordered::Other => Vec::new(),
        }
    }
}
