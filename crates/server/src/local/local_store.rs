//! [`LocalDatabase`] behind every trait the session code reads the shared database through, so
//! a locally hosted server runs the same Practice and PVE paths as a shared one.
//!
//! What Java's `@Profile("!local")` beans skip is a no-op here: no `servers` row
//! (`ServerStatusTracker`), no session lifecycle rows (`LocalGameSessionRecordService`), no
//! `statistic_games` (`LocalStatisticService` prints the result instead) and no lobby call.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use ac_data::bot::bot_persona::{BotPersona, BotPersonaRequest, is_bot};
use ac_data::bot::llm_api_key_repository::StoredLlmKey;
use ac_data::deck::deck_repository::CardsDto;
use ac_data::game::magic_repository::to_element;
use ac_data::game::mmr_service::{RatingRef, ResultMmr, ResultType};
use ac_data::game::tag_repository::to_game_object_name;
use ac_data::server::server_repository::ServerState;
use ac_data::statistic::game_result::{GameResult, GameSessionStatus, SessionType};
use ac_data::{DataError, DataResult};
use ac_sim::game::domain::magic::parser::database_magic_parser::{MagicCatalog, MagicCatalogError};
use ac_sim::game::domain::map::game_map::GameMap;
use ac_sim::game::domain::map::game_map_selector::ScenarioMapTypes;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::parameters::ParameterSource;
use ac_sim::game::domain::pve::pve_scenario::PveScenario;
use ac_sim::game::dto::magic_info_dto::MagicInfoDto;
use ac_sim::game::service::bot::tag_catalog::{TagCatalog, TagLookupError, TagSet};
use ac_sim::game::service::pve::pve_scenario_registry::{
    PveScenarioSource, PveScenarioSourceError,
};
use ac_sim::game::service::pve::pve_scenario_rows::build_scenario;

use super::local_database::LocalDatabase;
use crate::game::repository::magic_repository::element_type_of;
use crate::game::repository::pve_scenario_repository::to_rows;
use crate::game::service::cache_invalidation::CacheInvalidation;
use crate::preview::magic_preview_service::PreviewInputSource;
use crate::store::{GameStore, LobbyNotifier};

fn unsupported(what: &str) -> DataError {
    DataError::InvalidArgument(format!(
        "{what} is not available on a locally hosted server"
    ))
}

impl GameStore for LocalDatabase {
    fn fetch_rating(&self, participant_id: i64) -> DataResult<i16> {
        Ok(LocalDatabase::fetch_rating(self, participant_id))
    }

    fn update_match_result(
        &self,
        left_user_id: i64,
        right_user_id: i64,
        outcome_left: ResultType,
        rate_humans_against_bots: bool,
    ) -> DataResult<ResultMmr> {
        Ok(LocalDatabase::update_match_result(
            self,
            left_user_id,
            right_user_id,
            outcome_left,
            rate_humans_against_bots,
        ))
    }

    fn resolve_rating_ref(&self, participant_id: i64) -> DataResult<RatingRef> {
        Ok(LocalDatabase::resolve_rating_ref(self, participant_id))
    }

    fn save_match_result(
        &self,
        left: RatingRef,
        right: RatingRef,
        new_left: i16,
        new_right: i16,
    ) -> DataResult<()> {
        LocalDatabase::save_match_result(self, left, right, new_left, new_right);
        Ok(())
    }

    fn mark_online(&self, user_id: i64) -> DataResult<()> {
        LocalDatabase::mark_online(self, user_id);
        Ok(())
    }

    fn increment_total_wins(&self, user_id: i64) -> DataResult<()> {
        LocalDatabase::increment_total_wins(self, user_id);
        Ok(())
    }

    fn novice_progress(&self, user_id: i64) -> DataResult<f64> {
        Ok(LocalDatabase::novice_progress(self, user_id))
    }

    fn advance_novice_progress(&self, user_id: i64) -> DataResult<()> {
        LocalDatabase::advance_novice_progress(self, user_id);
        Ok(())
    }

    fn get_selected_deck(&self, user_id: i64) -> DataResult<Vec<CardsDto>> {
        Ok(LocalDatabase::get_selected_deck(self, user_id))
    }

    fn get_magics(&self, magic_ids: &[i64]) -> DataResult<Vec<CardsDto>> {
        Ok(LocalDatabase::get_magics(self, magic_ids))
    }

    // The local statistic service reports results on stdout; nothing reaches this.
    fn save_game_result(&self, _result: &GameResult) -> DataResult<i64> {
        Err(unsupported("statistic_games"))
    }

    fn record_start(
        &self,
        _session_id: &str,
        _left_user_id: i64,
        _right_user_id: i64,
        _session_type: SessionType,
    ) {
    }

    fn record_end(
        &self,
        _session_id: &str,
        _status: GameSessionStatus,
        _end_reason: Option<&str>,
        _end_detail: Option<&str>,
        _statistic_game_id: Option<i64>,
    ) {
    }

    fn abandon_leftover_sessions(&self) {}

    fn mark_scenario_finished(&self, user_id: i64, scenario_id: Option<i64>) -> DataResult<()> {
        LocalDatabase::mark_scenario_finished(self, user_id, scenario_id);
        Ok(())
    }

    fn find_all_bot_personas(&self) -> DataResult<Vec<BotPersona>> {
        LocalDatabase::find_all_bot_personas(self)
    }

    /// Enabled, not hospitality, and either the rule brain or an LLM brain whose provider has an
    /// available key row (`findMatchable`). The key table is empty locally, so only rule
    /// personas are matchable.
    fn find_matchable_bot_personas(&self) -> DataResult<Vec<BotPersona>> {
        Ok(LocalDatabase::find_all_bot_personas(self)?
            .into_iter()
            .filter(|persona| persona.enabled && !persona.hospitality)
            .filter(|persona| {
                !persona.brain_type.uses_llm()
                    || self.has_available_llm_key(persona.brain_type.as_str())
            })
            .collect())
    }

    fn find_mmr_by_user_ids(&self, user_ids: &[i64]) -> DataResult<HashMap<i64, i32>> {
        Ok(LocalDatabase::find_mmr_by_user_ids(self, user_ids))
    }

    fn find_bot_persona(&self, user_id: i64) -> DataResult<Option<BotPersona>> {
        Ok(LocalDatabase::find_all_bot_personas(self)?
            .into_iter()
            .find(|persona| persona.user_id == user_id))
    }

    fn find_bot_persona_or_default(&self, participant_id: i64) -> DataResult<BotPersona> {
        if !is_bot(participant_id) {
            return Ok(BotPersona::default_persona());
        }
        Ok(self
            .find_bot_persona(participant_id)?
            .unwrap_or_else(BotPersona::default_persona))
    }

    // The persona admin routes need an administrator authority the local token never carries.
    fn create_bot_persona(&self, _request: &BotPersonaRequest) -> DataResult<BotPersona> {
        Err(unsupported("bot persona editing"))
    }

    fn update_bot_persona(
        &self,
        _user_id: i64,
        _request: &BotPersonaRequest,
    ) -> DataResult<BotPersona> {
        Err(unsupported("bot persona editing"))
    }

    fn delete_bot_persona(&self, _user_id: i64) -> DataResult<()> {
        Err(unsupported("bot persona editing"))
    }

    // The local LLM_KEY_SECRET is empty, so no stored key could be decrypted: every LLM
    // persona plays with the rule brain.
    fn find_llm_stored_key(&self, _provider: &str) -> DataResult<Option<StoredLlmKey>> {
        Ok(None)
    }

    fn mark_llm_key_unavailable(
        &self,
        _provider: &str,
        _minutes: i64,
        _reason: &str,
    ) -> DataResult<u64> {
        Ok(0)
    }

    fn current_server_state(&self) -> ServerState {
        ServerState::Active
    }

    fn set_server_status(&self, _state: ServerState) -> DataResult<()> {
        Ok(())
    }

    fn publish_heartbeat(&self, _session_count: i32) -> DataResult<()> {
        Ok(())
    }

    fn find_target_bot_sessions(&self) -> DataResult<Option<i32>> {
        Ok(None)
    }

    fn is_database_up(&self) -> bool {
        true
    }
}

/// The client reports results to the lobby itself; a locally hosted server never calls it.
pub struct NoLobby;

impl LobbyNotifier for NoLobby {
    fn notify_session_ended(&self, _session_id: &str) {}
}

impl ParameterSource for LocalDatabase {
    fn find_value(&self, game_object: &str, parameter: &str) -> Option<f64> {
        self.find_parameter_value(game_object, parameter)
    }
}

impl CacheInvalidation for LocalDatabase {
    fn invalidate_cache(&self) {
        LocalDatabase::invalidate_cache(self);
    }
}

impl MagicCatalog for LocalDatabase {
    fn get_all_magic(&self) -> Vec<MagicInfoDto> {
        LocalDatabase::get_all_magic(self)
            .into_iter()
            .map(|(id, name, element)| MagicInfoDto {
                id: Some(id),
                element: Some(element_type_of(&to_element(&name, element.as_deref()))),
                name: Some(name),
            })
            .collect()
    }

    fn find_user_magic_ids(&self, user_id: i64) -> Result<HashSet<i64>, MagicCatalogError> {
        Ok(LocalDatabase::find_user_magic_ids(self, user_id))
    }
}

impl TagCatalog for LocalDatabase {
    fn get_magic_tags(&self, magic_id: i64) -> Result<TagSet, TagLookupError> {
        Ok(LocalDatabase::get_magic_tags(self, magic_id))
    }

    fn get_game_object_tags(&self, prefab_type: PrefabType) -> Result<TagSet, TagLookupError> {
        Ok(LocalDatabase::get_game_object_tags(
            self,
            &to_game_object_name(prefab_type.name()),
        ))
    }

    fn get_counter_weight(
        &self,
        attacker_tags: &BTreeSet<String>,
        target_tags: &BTreeSet<String>,
    ) -> Result<f64, TagLookupError> {
        Ok(LocalDatabase::get_counter_weight(
            self,
            attacker_tags,
            target_tags,
        ))
    }

    fn invalidate_cache(&self) {
        LocalDatabase::invalidate_cache(self);
    }
}

impl PveScenarioSource for LocalDatabase {
    fn find_by_id(&self, scenario_id: i64) -> Result<Option<PveScenario>, PveScenarioSourceError> {
        let rows = self
            .find_scenario(scenario_id)
            .map_err(|error| PveScenarioSourceError(error.to_string()))?;
        let Some(rows) = rows else {
            return Ok(None);
        };
        build_scenario(&to_rows(rows)).map_err(|error| PveScenarioSourceError(error.to_string()))
    }
}

impl ScenarioMapTypes for LocalDatabase {
    fn find_map_type(&self, scenario_id: i64) -> Option<GameMap> {
        LocalDatabase::find_map_type(self, scenario_id)
            .as_deref()
            .and_then(GameMap::value_of)
    }
}

impl PreviewInputSource for LocalDatabase {
    fn snapshot(&self) -> anyhow::Result<BTreeMap<String, f64>> {
        Ok(self.parameter_snapshot())
    }
}

#[cfg(test)]
mod tests {
    use ac_data::bot::bot_persona::BotBrainType;
    use serde_json::json;

    use super::*;
    use crate::local::local_static_data_importer::LocalStaticDataImporter;

    // A static.json that carries the LLM bot columns imports, and an LLM persona without a key
    // row is not matchable, as on the Java local server.
    #[test]
    fn llm_personas_import_and_only_rule_personas_are_matchable() {
        let database = LocalDatabase::new(
            LocalStaticDataImporter::import(&json!({
                "schemaVersion": 1, "staticVersion": "v",
                "tables": {
                    "bot_personas": {
                        "columns": ["user_id", "name", "brain_type", "llm_model"],
                        "rows": [[-17, "rule", "RULE", null], [-18, "llm", "JEV", " jev-pro "]]
                    },
                    "llm_api_keys": {"columns": ["provider", "encrypted_key", "key_hint"], "rows": []}
                }
            }))
            .unwrap(),
        );

        let personas = database.find_all_bot_personas().unwrap();
        assert_eq!(personas[0].brain_type, BotBrainType::Jev);
        assert_eq!(personas[0].llm_model.as_deref(), Some("jev-pro"));
        assert_eq!(personas[1].brain_type, BotBrainType::Rule);
        let matchable: Vec<i64> = database
            .find_matchable_bot_personas()
            .unwrap()
            .iter()
            .map(|persona| persona.user_id)
            .collect();
        assert_eq!(matchable, vec![-17]);
    }
}
