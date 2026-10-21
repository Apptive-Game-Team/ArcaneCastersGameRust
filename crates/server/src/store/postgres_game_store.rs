//! [`GameStore`] over `ac-data`, and [`LobbyNotifier`] over the lobby client.
//!
//! Each call drives the async `ac-data` function on the shared runtime's handle with
//! `block_on`, so it must run on a thread outside the runtime (a session thread, a
//! `spawn_blocking` thread). There is no runtime per session.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use ac_data::bot::bot_persona::{BotPersona, BotPersonaRequest};
use ac_data::bot::llm_api_key_repository::{self, StoredLlmKey};
use ac_data::deck::deck_repository::{self, CardsDto};
use ac_data::game::mmr_service::{self, RatingRef, ResultMmr, ResultType};
use ac_data::server::server_repository::ServerState;
use ac_data::server::server_status_service::ServerStatusService;
use ac_data::statistic::game_result::{GameResult, GameSessionStatus, SessionType};
use ac_data::statistic::game_session_record_service::GameSessionRecordService;
use ac_data::{DataResult, PgPool};
use ac_data::{auth::user_repository, bot::bot_persona_service, game::user_scenario_repository};
use ac_data::{connection, statistic::statistic_repository};
use tokio::runtime::Handle;

use super::{GameStore, LobbyNotifier};
use crate::lobby::client::lobby_session_client::LobbySessionClient;

pub struct PostgresGameStore {
    pool: PgPool,
    handle: Handle,
    server_version: String,
    server_status: ServerStatusService,
    session_records: GameSessionRecordService,
}

impl PostgresGameStore {
    pub fn new(
        pool: PgPool,
        handle: Handle,
        server_version: String,
        server_status: ServerStatusService,
        session_records: GameSessionRecordService,
    ) -> Self {
        Self {
            pool,
            handle,
            server_version,
            server_status,
            session_records,
        }
    }

    fn block_on<F: Future>(&self, future: F) -> F::Output {
        self.handle.block_on(future)
    }
}

impl GameStore for PostgresGameStore {
    fn fetch_rating(&self, participant_id: i64) -> DataResult<i16> {
        self.block_on(mmr_service::fetch_rating(&self.pool, participant_id))
    }

    fn update_match_result(
        &self,
        left_user_id: i64,
        right_user_id: i64,
        outcome_left: ResultType,
        rate_humans_against_bots: bool,
    ) -> DataResult<ResultMmr> {
        self.block_on(mmr_service::update_match_result(
            &self.pool,
            left_user_id,
            right_user_id,
            outcome_left,
            rate_humans_against_bots,
        ))
    }

    fn resolve_rating_ref(&self, participant_id: i64) -> DataResult<RatingRef> {
        self.block_on(mmr_service::resolve_rating_ref(&self.pool, participant_id))
    }

    fn save_match_result(
        &self,
        left: RatingRef,
        right: RatingRef,
        new_left: i16,
        new_right: i16,
    ) -> DataResult<()> {
        self.block_on(mmr_service::save_match_result(
            &self.pool, &left, &right, new_left, new_right,
        ))
    }

    fn mark_online(&self, user_id: i64) -> DataResult<()> {
        self.block_on(user_repository::mark_online(&self.pool, user_id))
    }

    fn increment_total_wins(&self, user_id: i64) -> DataResult<()> {
        self.block_on(user_repository::increment_total_wins(&self.pool, user_id))
    }

    fn novice_progress(&self, user_id: i64) -> DataResult<f64> {
        self.block_on(user_repository::novice_progress(&self.pool, user_id))
    }

    fn advance_novice_progress(&self, user_id: i64) -> DataResult<()> {
        self.block_on(user_repository::advance_novice_progress_for_win(
            &self.pool, user_id,
        ))
    }

    fn get_selected_deck(&self, user_id: i64) -> DataResult<Vec<CardsDto>> {
        self.block_on(deck_repository::get_selected_deck(&self.pool, user_id))
    }

    fn get_magics(&self, magic_ids: &[i64]) -> DataResult<Vec<CardsDto>> {
        self.block_on(deck_repository::get_magics(&self.pool, magic_ids))
    }

    fn save_game_result(&self, result: &GameResult) -> DataResult<i64> {
        self.block_on(statistic_repository::save_game_result(
            &self.pool,
            result,
            &self.server_version,
        ))
    }

    fn record_start(
        &self,
        session_id: &str,
        left_user_id: i64,
        right_user_id: i64,
        session_type: SessionType,
    ) {
        self.block_on(self.session_records.record_start(
            session_id,
            left_user_id,
            right_user_id,
            session_type,
        ));
    }

    fn record_end(
        &self,
        session_id: &str,
        status: GameSessionStatus,
        end_reason: Option<&str>,
        end_detail: Option<&str>,
        statistic_game_id: Option<i64>,
    ) {
        self.block_on(self.session_records.record_end(
            session_id,
            status,
            end_reason,
            end_detail,
            statistic_game_id,
        ));
    }

    fn abandon_leftover_sessions(&self) {
        self.block_on(self.session_records.abandon_leftover_sessions());
    }

    fn mark_scenario_finished(&self, user_id: i64, scenario_id: Option<i64>) -> DataResult<()> {
        self.block_on(user_scenario_repository::mark_finished(
            &self.pool,
            user_id,
            scenario_id,
        ))
    }

    fn find_all_bot_personas(&self) -> DataResult<Vec<BotPersona>> {
        self.block_on(bot_persona_service::find_all(&self.pool))
    }

    fn find_matchable_bot_personas(&self) -> DataResult<Vec<BotPersona>> {
        self.block_on(bot_persona_service::find_matchable(&self.pool))
    }

    fn find_mmr_by_user_ids(&self, user_ids: &[i64]) -> DataResult<HashMap<i64, i32>> {
        self.block_on(bot_persona_service::find_mmr_by_user_ids(
            &self.pool, user_ids,
        ))
    }

    fn find_llm_stored_key(&self, provider: &str) -> DataResult<Option<StoredLlmKey>> {
        self.block_on(llm_api_key_repository::find_stored_key(
            &self.pool, provider,
        ))
    }

    fn mark_llm_key_unavailable(
        &self,
        provider: &str,
        minutes: i64,
        reason: &str,
    ) -> DataResult<u64> {
        self.block_on(llm_api_key_repository::mark_unavailable(
            &self.pool, provider, minutes, reason,
        ))
    }

    fn find_bot_persona(&self, user_id: i64) -> DataResult<Option<BotPersona>> {
        self.block_on(bot_persona_service::find_by_user_id(&self.pool, user_id))
    }

    fn find_bot_persona_or_default(&self, participant_id: i64) -> DataResult<BotPersona> {
        self.block_on(bot_persona_service::find_by_participant_id_or_default(
            &self.pool,
            participant_id,
        ))
    }

    fn create_bot_persona(&self, request: &BotPersonaRequest) -> DataResult<BotPersona> {
        self.block_on(bot_persona_service::create(&self.pool, request))
    }

    fn update_bot_persona(
        &self,
        user_id: i64,
        request: &BotPersonaRequest,
    ) -> DataResult<BotPersona> {
        self.block_on(bot_persona_service::update(&self.pool, user_id, request))
    }

    fn delete_bot_persona(&self, user_id: i64) -> DataResult<()> {
        self.block_on(bot_persona_service::delete(&self.pool, user_id))
    }

    fn current_server_state(&self) -> ServerState {
        self.server_status.current_state()
    }

    fn set_server_status(&self, state: ServerState) -> DataResult<()> {
        self.block_on(self.server_status.set_server_status(state))
    }

    fn publish_heartbeat(&self, session_count: i32) -> DataResult<()> {
        self.block_on(self.server_status.publish_heartbeat(session_count))
    }

    fn find_target_bot_sessions(&self) -> DataResult<Option<i32>> {
        self.block_on(self.server_status.find_target_bot_sessions())
    }

    fn is_database_up(&self) -> bool {
        self.block_on(connection::is_valid(&self.pool))
    }
}

pub struct BlockingLobbyNotifier {
    client: Arc<LobbySessionClient>,
    handle: Handle,
}

impl BlockingLobbyNotifier {
    pub fn new(client: Arc<LobbySessionClient>, handle: Handle) -> Self {
        Self { client, handle }
    }
}

impl LobbyNotifier for BlockingLobbyNotifier {
    fn notify_session_ended(&self, session_id: &str) {
        self.handle
            .block_on(self.client.notify_session_ended(session_id));
    }
}
