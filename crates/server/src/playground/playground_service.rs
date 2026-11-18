//! Port of `J/playground/PlaygroundService.java`.

use std::sync::Arc;
use std::time::Duration;

use ac_data::server::server_repository::ServerState;
use ac_protocol::common::SessionType;
use ac_protocol::debug::dto::debug_magic_info_dto::DebugMagicInfoDto;
use ac_protocol::playground::playground_info::PlaygroundInfo;
use ac_protocol::playground::playground_reply::PlaygroundReply;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::domain::magic::parser::database_magic_parser::{
    DatabaseMagicParser, MagicCatalog,
};
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::dto::Master;
use ac_sim::game::service::game_context::GameContext;
use axum::http::StatusCode;

use super::playground_loop::PlaygroundState;
use super::playground_registry::PlaygroundRegistry;
use crate::exception::global_exception_handler::AppError;
use crate::session::service::session_service::SessionService;
use crate::session::util::instant_format::format_instant;
use crate::store::GameStore;

const START_TIMEOUT: Duration = Duration::from_secs(2);
const SELECT_SIDE: &str = "Select LeftPlayer or RightPlayer.";

/// Java throws `ResponseStatusException(status, reason)` (404, 403, 410, 503, 400), but
/// `GlobalExceptionHandler`'s `@ExceptionHandler(Exception.class)` catches it before Spring's
/// status resolution, so on the wire it is 500 `error.internal`. Every such throw goes through
/// here, so the status can be honored in one place if the Java handler ever changes.
pub fn response_status(status: StatusCode, reason: &str) -> AppError {
    AppError::internal(response_status_message(status, reason))
}

/// `ResponseStatusException.getMessage()`: `404 NOT_FOUND "Playground not found."`.
fn response_status_message(status: StatusCode, reason: &str) -> String {
    let name = status
        .canonical_reason()
        .unwrap_or_default()
        .to_ascii_uppercase()
        .replace(' ', "_");
    format!("{} {name} \"{reason}\"", status.as_u16())
}

pub struct PlaygroundService {
    sessions: Arc<SessionService>,
    magics: Arc<DatabaseMagicParser>,
    server_url: String,
    store: Arc<dyn GameStore>,
    catalog: Arc<dyn MagicCatalog>,
    registry: Arc<PlaygroundRegistry>,
}

impl PlaygroundService {
    pub fn new(
        sessions: Arc<SessionService>,
        magics: Arc<DatabaseMagicParser>,
        server_url: String,
        store: Arc<dyn GameStore>,
        catalog: Arc<dyn MagicCatalog>,
        registry: Arc<PlaygroundRegistry>,
    ) -> Self {
        Self {
            sessions,
            magics,
            server_url,
            store,
            catalog,
            registry,
        }
    }

    pub fn registry(&self) -> &Arc<PlaygroundRegistry> {
        &self.registry
    }

    /// Blocking: reads the `magics` table.
    pub fn magics(&self) -> Vec<DebugMagicInfoDto> {
        self.catalog
            .get_all_magic()
            .into_iter()
            .map(|magic| DebugMagicInfoDto {
                id: magic.id,
                name: magic.name,
            })
            .collect()
    }

    /// Blocking: creates the session and waits up to two seconds for its first tick.
    pub fn create(&self, owner_id: i64) -> Result<PlaygroundInfo, AppError> {
        if owner_id <= 0 {
            return Err(response_status(StatusCode::BAD_REQUEST, "Invalid owner."));
        }
        if self.store.current_server_state() != ServerState::Active {
            return Err(response_status(
                StatusCode::SERVICE_UNAVAILABLE,
                "Server is not accepting sessions.",
            ));
        }
        let id = format!("playground-{}", uuid::Uuid::new_v4());
        self.sessions.create_session(&SessionDto {
            session_id: Some(id.clone()),
            uid1: Some(owner_id),
            uid2: Some(-1),
            session_type: Some(SessionType::Playground),
            scenario_id: None,
            left_deck_card_ids: Some(Vec::new()),
            right_deck_card_ids: Some(Vec::new()),
            tick_rate: None,
            start_protocol_version: None,
        })?;
        let state = self.owned_loop(&id, owner_id)?;
        if !state.handle().await_start(START_TIMEOUT) {
            state.handle().close();
            return Err(response_status(
                StatusCode::SERVICE_UNAVAILABLE,
                "Playground did not start.",
            ));
        }
        let url = self.server_url.clone();
        Ok(PlaygroundInfo {
            session_id: Some(id),
            server: Some(url.clone()),
            web_socket_url: Some(format!("{url}/ws")),
            owner_id,
            expires_at: Some(format_instant(state.get_expires_at())),
        })
    }

    pub fn owned_loop(&self, id: &str, owner_id: i64) -> Result<Arc<PlaygroundState>, AppError> {
        let session = self.sessions.get_session_object(id);
        let state = self.registry.get(id);
        let (Some(session), Some(state)) = (session, state) else {
            return Err(response_status(
                StatusCode::NOT_FOUND,
                "Playground not found.",
            ));
        };
        if session.get_left_user_id() != owner_id {
            return Err(response_status(
                StatusCode::FORBIDDEN,
                "Playground belongs to another developer.",
            ));
        }
        if state.is_expired() {
            return Err(response_status(StatusCode::GONE, "Playground expired."));
        }
        Ok(state)
    }

    /// Runs on the loop thread, inside a command. Casts for either side, without the hand, the
    /// ownership or the mana checks a player's cast goes through.
    pub fn cast(
        &self,
        state: &PlaygroundState,
        game_context: &GameContext,
        magic_id: i64,
        master: Option<Master>,
        position: Option<Vector3>,
    ) -> Result<PlaygroundReply, String> {
        let master = Self::require_side(master).map_err(|_| {
            // the message of the ResponseStatusException the command catches
            response_status_message(StatusCode::BAD_REQUEST, SELECT_SIDE)
        })?;
        let Some(position) = position.filter(|position| {
            magic_id > 0
                && position.x.is_finite()
                && position.y.is_finite()
                && position.z.is_finite()
                && position.x >= 0.0
                && position.x <= 18.0
                && position.z >= 0.0
                && position.z <= 10.0
        }) else {
            return Ok(state.reply(false, "Invalid magic or field position."));
        };
        let Some(magic) = self.magics.parse_magic_for_bot(magic_id) else {
            return Ok(state.reply(false, "Magic is not registered."));
        };
        magic.run(game_context, master, position);
        Ok(state.reply(true, "Magic cast."))
    }

    pub fn require_side(side: Option<Master>) -> Result<Master, AppError> {
        match side {
            Some(side @ (Master::LeftPlayer | Master::RightPlayer)) => Ok(side),
            _ => Err(response_status(StatusCode::BAD_REQUEST, SELECT_SIDE)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_status_messages_read_like_spring() {
        assert_eq!(
            response_status_message(StatusCode::NOT_FOUND, "Playground not found."),
            "404 NOT_FOUND \"Playground not found.\""
        );
        assert_eq!(
            response_status_message(StatusCode::SERVICE_UNAVAILABLE, "x"),
            "503 SERVICE_UNAVAILABLE \"x\""
        );
    }

    #[test]
    fn only_a_player_side_is_accepted() {
        assert_eq!(
            PlaygroundService::require_side(Some(Master::RightPlayer)).unwrap(),
            Master::RightPlayer
        );
        for side in [None, Some(Master::None)] {
            let error = PlaygroundService::require_side(side).unwrap_err();
            assert!(error.to_string().contains("400"));
        }
    }
}
