//! In-memory data sources for the session tests: what the Java tests get from mocked services.

#![allow(dead_code)]

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ac_data::bot::bot_persona::{
    BotBrainType, BotPersona, BotPersonaRequest, BotTemperament, BotTier,
};
use ac_data::bot::llm_api_key_repository::StoredLlmKey;
use ac_data::deck::deck_repository::CardsDto;
use ac_data::game::mmr_service::{RatingRef, ResultMmr, ResultType};
use ac_data::server::server_repository::ServerState;
use ac_data::statistic::game_result::{GameResult, GameSessionStatus, SessionType};
use ac_data::{DataError, DataResult};
use ac_game_server::game::service::cache_invalidation::CacheInvalidation;
use ac_game_server::game_server::DataSources;
use ac_game_server::store::{GameStore, LobbyNotifier};
use ac_sim::game::domain::magic::parser::database_magic_parser::MagicCatalog;
use ac_sim::game::domain::map::game_map::GameMap;
use ac_sim::game::domain::map::game_map_selector::ScenarioMapTypes;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::parameters::MapParameterSource;
use ac_sim::game::domain::pve::pve_scenario::PveScenario;
use ac_sim::game::domain::pve::pve_scenario_rules::PveScenarioRules;
use ac_sim::game::domain::pve::pve_win_condition::PveWinCondition;
use ac_sim::game::dto::magic_info_dto::MagicInfoDto;
use ac_sim::game::service::bot::tag_catalog::{TagCatalog, TagLookupError, TagSet};
use ac_sim::game::service::pve::pve_scenario_registry::{
    PveScenarioSource, PveScenarioSourceError,
};

#[derive(Debug, Clone, PartialEq)]
pub struct RecordEnd {
    pub session_id: String,
    pub status: GameSessionStatus,
    pub end_reason: Option<String>,
    pub end_detail: Option<String>,
    pub statistic_game_id: Option<i64>,
}

/// Everything the session code wrote, in order, plus the canned answers it reads.
#[derive(Default)]
pub struct FakeGameStore {
    pub calls: Mutex<Vec<String>>,
    pub record_starts: Mutex<Vec<(String, SessionType)>>,
    pub record_ends: Mutex<Vec<RecordEnd>>,
    started: Mutex<Vec<String>>,
    pub saved_results: Mutex<Vec<GameResult>>,
    pub fail_statistics: AtomicBool,
    pub marked_online: Mutex<Vec<i64>>,
    pub total_wins: Mutex<Vec<i64>>,
    pub novice_advanced: Mutex<Vec<i64>>,
    pub scenarios_finished: Mutex<Vec<(i64, Option<i64>)>>,
    /// `(left id, right id, new left rating, new right rating)` of every `save_match_result`.
    pub match_results: Mutex<Vec<(i64, i64, i16, i16)>>,
    pub rating_reads: Mutex<Vec<i64>>,
    pub fail_rating_save: AtomicBool,
    pub personas: Mutex<Vec<BotPersona>>,
    /// `users.mmr` rows; a user id missing here has no row.
    pub mmr: Mutex<HashMap<i64, i32>>,
    pub llm_keys: Mutex<HashMap<String, StoredLlmKey>>,
    pub unavailable_marks: Mutex<Vec<(String, i64, String)>>,
    pub decks: Mutex<HashMap<i64, Vec<i64>>>,
    pub state: Mutex<Option<ServerState>>,
    pub status_writes: Mutex<Vec<ServerState>>,
    pub heartbeats: Mutex<Vec<i32>>,
    pub fail_heartbeat: AtomicBool,
    pub target_bot_sessions: Mutex<Option<i32>>,
    pub fail_target_read: AtomicBool,
    pub abandon_calls: AtomicUsize,
}

impl FakeGameStore {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn call(&self, name: impl Into<String>) {
        self.calls.lock().unwrap().push(name.into());
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    pub fn set_deck(&self, user_id: i64, magic_ids: Vec<i64>) {
        self.decks.lock().unwrap().insert(user_id, magic_ids);
    }

    pub fn add_persona(&self, user_id: i64, name: &str, hospitality: bool) {
        self.personas
            .lock()
            .unwrap()
            .push(persona(user_id, name, hospitality));
    }

    pub fn set_state(&self, state: ServerState) {
        *self.state.lock().unwrap() = Some(state);
    }

    pub fn record_ends(&self) -> Vec<RecordEnd> {
        self.record_ends.lock().unwrap().clone()
    }
}

pub fn persona(user_id: i64, name: &str, hospitality: bool) -> BotPersona {
    BotPersona {
        user_id,
        name: name.to_string(),
        tier: if hospitality {
            BotTier::Hospitality
        } else {
            BotTier::Beginner
        },
        thinking_time_ms: 0,
        reaction_interval_frames: 8,
        counter_aggression: 0.25,
        enabled: true,
        hospitality,
        temperament: BotTemperament::Warm,
        brain_type: BotBrainType::Rule,
        llm_model: None,
    }
}

impl GameStore for FakeGameStore {
    fn fetch_rating(&self, _participant_id: i64) -> DataResult<i16> {
        Ok(1000)
    }

    fn update_match_result(
        &self,
        left_user_id: i64,
        right_user_id: i64,
        _outcome_left: ResultType,
        _rate_humans_against_bots: bool,
    ) -> DataResult<ResultMmr> {
        self.call(format!(
            "update_match_result {left_user_id} {right_user_id}"
        ));
        Ok(ResultMmr {
            rating_a: 1000,
            rating_b: 1000,
            new_a: 1010,
            new_b: 990,
        })
    }

    fn resolve_rating_ref(&self, participant_id: i64) -> DataResult<RatingRef> {
        self.call(format!("resolve_rating_ref {participant_id}"));
        self.rating_reads.lock().unwrap().push(participant_id);
        Ok(RatingRef {
            participant_id,
            storage_id: participant_id,
            bot: participant_id < 0,
            rating: 1000,
        })
    }

    fn save_match_result(
        &self,
        left: RatingRef,
        right: RatingRef,
        new_left: i16,
        new_right: i16,
    ) -> DataResult<()> {
        self.call("save_match_result");
        if self.fail_rating_save.load(Ordering::SeqCst) {
            return Err(ac_data::DataError::InvalidArgument(
                "the rating save failed".to_string(),
            ));
        }
        self.match_results.lock().unwrap().push((
            left.participant_id,
            right.participant_id,
            new_left,
            new_right,
        ));
        Ok(())
    }

    fn mark_online(&self, user_id: i64) -> DataResult<()> {
        self.call(format!("mark_online {user_id}"));
        self.marked_online.lock().unwrap().push(user_id);
        Ok(())
    }

    fn increment_total_wins(&self, user_id: i64) -> DataResult<()> {
        self.call(format!("increment_total_wins {user_id}"));
        self.total_wins.lock().unwrap().push(user_id);
        Ok(())
    }

    fn novice_progress(&self, _user_id: i64) -> DataResult<f64> {
        Ok(1.0)
    }

    fn advance_novice_progress(&self, user_id: i64) -> DataResult<()> {
        self.call(format!("advance_novice_progress {user_id}"));
        self.novice_advanced.lock().unwrap().push(user_id);
        Ok(())
    }

    fn get_selected_deck(&self, user_id: i64) -> DataResult<Vec<CardsDto>> {
        let deck = self
            .decks
            .lock()
            .unwrap()
            .get(&user_id)
            .cloned()
            .unwrap_or_default();
        let mut cards: Vec<CardsDto> = Vec::new();
        for magic_id in deck {
            match cards.iter_mut().find(|card| card.id == magic_id) {
                Some(card) => card.count += 1,
                None => cards.push(CardsDto {
                    id: magic_id,
                    name: format!("magic_{magic_id}"),
                    count: 1,
                }),
            }
        }
        Ok(cards)
    }

    fn get_magics(&self, magic_ids: &[i64]) -> DataResult<Vec<CardsDto>> {
        Ok(magic_ids
            .iter()
            .filter(|magic_id| **magic_id > 0)
            .map(|magic_id| CardsDto {
                id: *magic_id,
                name: format!("magic_{magic_id}"),
                count: 1,
            })
            .collect())
    }

    fn save_game_result(&self, result: &GameResult) -> DataResult<i64> {
        self.call("save_game_result");
        if self.fail_statistics.load(Ordering::SeqCst) {
            return Err(DataError::Config("statistics are down".to_string()));
        }
        let mut saved = self.saved_results.lock().unwrap();
        saved.push(result.clone());
        Ok(100 + saved.len() as i64)
    }

    fn record_start(
        &self,
        session_id: &str,
        _left_user_id: i64,
        _right_user_id: i64,
        session_type: SessionType,
    ) {
        self.call(format!("record_start {session_id}"));
        self.started.lock().unwrap().push(session_id.to_string());
        self.record_starts
            .lock()
            .unwrap()
            .push((session_id.to_string(), session_type));
    }

    fn record_end(
        &self,
        session_id: &str,
        status: GameSessionStatus,
        end_reason: Option<&str>,
        end_detail: Option<&str>,
        statistic_game_id: Option<i64>,
    ) {
        // Like the real service: only a row this process started is resolved, once.
        let mut started = self.started.lock().unwrap();
        let Some(index) = started.iter().position(|id| id == session_id) else {
            return;
        };
        started.remove(index);
        drop(started);
        self.call(format!("record_end {session_id}"));
        self.record_ends.lock().unwrap().push(RecordEnd {
            session_id: session_id.to_string(),
            status,
            end_reason: end_reason.map(str::to_string),
            end_detail: end_detail.map(str::to_string),
            statistic_game_id,
        });
    }

    fn abandon_leftover_sessions(&self) {
        self.call("abandon_leftover_sessions");
        self.abandon_calls.fetch_add(1, Ordering::SeqCst);
    }

    fn mark_scenario_finished(&self, user_id: i64, scenario_id: Option<i64>) -> DataResult<()> {
        self.call(format!("mark_scenario_finished {user_id}"));
        self.scenarios_finished
            .lock()
            .unwrap()
            .push((user_id, scenario_id));
        Ok(())
    }

    fn find_all_bot_personas(&self) -> DataResult<Vec<BotPersona>> {
        Ok(self.personas.lock().unwrap().clone())
    }

    /// Enabled and not hospitality; an LLM brain also needs an available key row.
    fn find_matchable_bot_personas(&self) -> DataResult<Vec<BotPersona>> {
        self.call("find_matchable_bot_personas");
        let keys = self.llm_keys.lock().unwrap();
        Ok(self
            .personas
            .lock()
            .unwrap()
            .iter()
            .filter(|persona| persona.enabled && !persona.hospitality)
            .filter(|persona| {
                !persona.brain_type.uses_llm()
                    || keys
                        .get(persona.brain_type.as_str())
                        .is_some_and(|key| !key.unavailable)
            })
            .cloned()
            .collect())
    }

    fn find_mmr_by_user_ids(&self, user_ids: &[i64]) -> DataResult<HashMap<i64, i32>> {
        self.call("find_mmr_by_user_ids");
        let mmr = self.mmr.lock().unwrap();
        Ok(user_ids
            .iter()
            .filter_map(|id| mmr.get(id).map(|value| (*id, *value)))
            .collect())
    }

    fn find_llm_stored_key(&self, provider: &str) -> DataResult<Option<StoredLlmKey>> {
        Ok(self.llm_keys.lock().unwrap().get(provider).cloned())
    }

    fn mark_llm_key_unavailable(
        &self,
        provider: &str,
        minutes: i64,
        reason: &str,
    ) -> DataResult<u64> {
        let mut keys = self.llm_keys.lock().unwrap();
        let Some(key) = keys.get_mut(provider) else {
            return Ok(0);
        };
        key.unavailable = true;
        key.unavailable_reason = Some(reason.to_string());
        self.unavailable_marks.lock().unwrap().push((
            provider.to_string(),
            minutes,
            reason.to_string(),
        ));
        Ok(1)
    }

    fn find_bot_persona(&self, user_id: i64) -> DataResult<Option<BotPersona>> {
        Ok(self
            .personas
            .lock()
            .unwrap()
            .iter()
            .find(|persona| persona.user_id == user_id)
            .cloned())
    }

    fn find_bot_persona_or_default(&self, participant_id: i64) -> DataResult<BotPersona> {
        if participant_id >= 0 {
            return Ok(BotPersona::default_persona());
        }
        Ok(self
            .find_bot_persona(participant_id)?
            .unwrap_or_else(BotPersona::default_persona))
    }

    fn create_bot_persona(&self, request: &BotPersonaRequest) -> DataResult<BotPersona> {
        if request.user_id >= 0 {
            return Err(DataError::InvalidArgument(format!(
                "Bot user ID must be negative: {}",
                request.user_id
            )));
        }
        let created = BotPersona {
            user_id: request.user_id,
            name: request.name.clone(),
            tier: request.tier,
            thinking_time_ms: request.thinking_time_ms,
            reaction_interval_frames: request.reaction_interval_frames,
            counter_aggression: request.counter_aggression,
            enabled: request.enabled.unwrap_or(true),
            hospitality: request.hospitality.unwrap_or(false),
            temperament: request.temperament.unwrap_or(BotTemperament::Warm),
            brain_type: request.brain_type.unwrap_or(BotBrainType::Rule),
            llm_model: request.llm_model.clone(),
        };
        self.personas.lock().unwrap().push(created.clone());
        Ok(created)
    }

    fn update_bot_persona(
        &self,
        user_id: i64,
        request: &BotPersonaRequest,
    ) -> DataResult<BotPersona> {
        self.delete_bot_persona(user_id)?;
        self.create_bot_persona(request)
    }

    fn delete_bot_persona(&self, user_id: i64) -> DataResult<()> {
        let mut personas = self.personas.lock().unwrap();
        let before = personas.len();
        personas.retain(|persona| persona.user_id != user_id);
        if personas.len() == before {
            return Err(DataError::InvalidArgument(format!(
                "Bot persona not found: {user_id}"
            )));
        }
        Ok(())
    }

    fn current_server_state(&self) -> ServerState {
        self.state.lock().unwrap().unwrap_or(ServerState::Active)
    }

    fn set_server_status(&self, state: ServerState) -> DataResult<()> {
        self.call(format!("set_server_status {}", state.as_str()));
        *self.state.lock().unwrap() = Some(state);
        self.status_writes.lock().unwrap().push(state);
        Ok(())
    }

    fn publish_heartbeat(&self, session_count: i32) -> DataResult<()> {
        self.call(format!("publish_heartbeat {session_count}"));
        if self.fail_heartbeat.load(Ordering::SeqCst) {
            return Err(DataError::Config("database down".to_string()));
        }
        self.heartbeats.lock().unwrap().push(session_count);
        Ok(())
    }

    fn find_target_bot_sessions(&self) -> DataResult<Option<i32>> {
        self.call("find_target_bot_sessions");
        if self.fail_target_read.load(Ordering::SeqCst) {
            return Err(DataError::Config("database down".to_string()));
        }
        Ok(*self.target_bot_sessions.lock().unwrap())
    }

    fn is_database_up(&self) -> bool {
        true
    }
}

#[derive(Default)]
pub struct RecordingLobby {
    pub notified: Mutex<Vec<String>>,
    pub calls_store: Mutex<Option<Arc<FakeGameStore>>>,
}

impl RecordingLobby {
    pub fn notified(&self) -> Vec<String> {
        self.notified.lock().unwrap().clone()
    }
}

impl LobbyNotifier for RecordingLobby {
    fn notify_session_ended(&self, session_id: &str) {
        if let Some(store) = self.calls_store.lock().unwrap().as_ref() {
            store.call(format!("notify_lobby {session_id}"));
        }
        self.notified.lock().unwrap().push(session_id.to_string());
    }
}

pub struct NoMagics;

impl MagicCatalog for NoMagics {
    fn get_all_magic(&self) -> Vec<MagicInfoDto> {
        Vec::new()
    }

    fn find_user_magic_ids(
        &self,
        _user_id: i64,
    ) -> Result<
        std::collections::HashSet<i64>,
        ac_sim::game::domain::magic::parser::database_magic_parser::MagicCatalogError,
    > {
        Ok(std::collections::HashSet::new())
    }
}

pub struct NoTags;

impl TagCatalog for NoTags {
    fn get_magic_tags(&self, _magic_id: i64) -> Result<TagSet, TagLookupError> {
        Ok(Arc::new(BTreeSet::new()))
    }

    fn get_game_object_tags(&self, _prefab_type: PrefabType) -> Result<TagSet, TagLookupError> {
        Ok(Arc::new(BTreeSet::new()))
    }

    fn get_counter_weight(
        &self,
        _attacker_tags: &BTreeSet<String>,
        _target_tags: &BTreeSet<String>,
    ) -> Result<f64, TagLookupError> {
        Ok(0.0)
    }

    fn invalidate_cache(&self) {}
}

/// Scenario 1 exists, has no objects and is cleared by surviving one second; every scenario is on
/// the fortress map.
pub struct OneScenario;

impl PveScenarioSource for OneScenario {
    fn find_by_id(&self, scenario_id: i64) -> Result<Option<PveScenario>, PveScenarioSourceError> {
        Ok((scenario_id == 1).then(|| {
            PveScenario::without_shields(
                vec![],
                vec![],
                vec![],
                PveScenarioRules {
                    win_condition: PveWinCondition::Survive,
                    survive_seconds: Some(1),
                },
            )
        }))
    }
}

impl ScenarioMapTypes for OneScenario {
    fn find_map_type(&self, _scenario_id: i64) -> Option<GameMap> {
        Some(GameMap::Fortress)
    }
}

#[derive(Default)]
pub struct CountingCache(pub AtomicUsize);

impl CacheInvalidation for CountingCache {
    fn invalidate_cache(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// The parameters a match needs to start: the match clock and the mana cap.
/// What a match reads before its first frame: the clock, the mana pool and the player objects'
/// hit points. Without `player.hp` the player prefab panics, both players are dropped, and a PVE
/// match ends on whichever check sees the missing player first.
pub fn match_parameters(duration_millis: f64) -> MapParameterSource {
    MapParameterSource::new()
        .with("game", "duration", duration_millis)
        .with("game", "fever_duration", 0.0)
        .with("player", "max_mana", 10.0)
        .with("player", "hp", 1000.0)
}

pub fn data_sources(
    store: Arc<FakeGameStore>,
    lobby: Arc<RecordingLobby>,
    parameters: MapParameterSource,
    parameter_cache: Arc<dyn CacheInvalidation>,
) -> DataSources {
    DataSources {
        store,
        lobby,
        parameters: Arc::new(parameters),
        parameter_cache,
        magic_catalog: Arc::new(NoMagics),
        tag_catalog: Arc::new(NoTags),
        pve_scenarios: Arc::new(OneScenario),
        scenario_maps: Arc::new(OneScenario),
        inputs: Arc::new(NoPreviewInputs),
    }
}

/// An empty parameter snapshot for the magic previews.
pub struct NoPreviewInputs;

impl ac_game_server::preview::magic_preview_service::PreviewInputSource for NoPreviewInputs {
    fn snapshot(&self) -> anyhow::Result<std::collections::BTreeMap<String, f64>> {
        Ok(std::collections::BTreeMap::new())
    }
}
