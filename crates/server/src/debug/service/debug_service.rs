//! Port of `J/debug/service/DebugService.java`: administrator test sessions, and summoning magic
//! or spawning a prefab into a running session.
//!
//! Every method may block (session creation, the database), so the controller calls them on
//! `spawn_blocking`.
//!
//! One difference from Java: `summonMagic` and `spawnPrefab` run the magic or create the object
//! straight from the HTTP thread in Java, racing the loop. The port's context lives on the loop
//! thread, so both are queued as game actions and run at the top of the next frame; the response
//! is the same success response, sent once the action is queued.

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use ac_protocol::common::{Master as WireMaster, SessionType, Vector3 as WireVector3};
use ac_protocol::debug::dto::debug_action_response_dto::DebugActionResponseDto;
use ac_protocol::debug::dto::debug_game_request_dto::DebugGameRequestDto;
use ac_protocol::debug::dto::debug_game_response_dto::DebugGameResponseDto;
use ac_protocol::debug::dto::debug_magic_info_dto::DebugMagicInfoDto;
use ac_protocol::debug::dto::debug_prefab_info_dto::DebugPrefabInfoDto;
use ac_protocol::debug::dto::debug_spawn_prefab_request_dto::DebugSpawnPrefabRequestDto;
use ac_protocol::debug::dto::debug_summon_magic_request_dto::DebugSummonMagicRequestDto;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::domain::magic::parser::database_magic_parser::{
    DatabaseMagicParser, INVALID_MAGIC_ID, MagicCatalog,
};
use ac_sim::game::domain::object::game_object::GameObject;
use ac_sim::game::domain::object::prefab::prefab_type::PrefabType;
use ac_sim::game::domain::object::vector3::Vector3;
use ac_sim::game::domain::session_object::SessionObject;
use ac_sim::game::domain::session_type::SessionType as SimSessionType;
use ac_sim::game::dto::Master;
use ac_sim::game::service::game_context::GameContext;
use ac_sim::game::util::random::{JavaRandom, RandomGenerator};
use tracing::{info, warn};

use crate::deck::service::deck_service::DeckService;
use crate::exception::global_exception_handler::AppError;
use crate::session::service::session_service::{SessionService, to_wire_map};
use crate::store::GameStore;

static SESSION_ID_COUNTER: AtomicI32 = AtomicI32::new(1);
const DEBUG_SESSION_PREFIX: &str = "debug-";
const DEBUG_PVE_SESSION_PREFIX: &str = "debug-pve-";
const DEBUG_PRACTICE_SESSION_PREFIX: &str = "debug-practice-";

const PLAYGROUND_REFUSED: &str = "Use the owner-only playground API.";
const NOT_RUNNING: &str = "Session not found or not running.";

/// The protocol's `Master` as the simulation's.
pub fn to_sim_master(master: WireMaster) -> Master {
    match master {
        WireMaster::LeftPlayer => Master::LeftPlayer,
        WireMaster::RightPlayer => Master::RightPlayer,
        WireMaster::None => Master::None,
    }
}

/// The protocol's `Vector3` as the simulation's.
pub fn to_sim_vector(vector: WireVector3) -> Vector3 {
    Vector3::new(vector.x, vector.y, vector.z)
}

fn action_response(success: bool, message: impl Into<String>) -> DebugActionResponseDto {
    DebugActionResponseDto {
        success,
        message: Some(message.into()),
    }
}

pub struct DebugService {
    session_service: Arc<SessionService>,
    deck_service: DeckService,
    magic_parser: Arc<DatabaseMagicParser>,
    /// `MagicRepository`.
    magic_repository: Arc<dyn MagicCatalog>,
    /// `BotPersonaService.findRandomMatchable` reads the matchable personas from here.
    store: Arc<dyn GameStore>,
    random: Mutex<JavaRandom>,
    debug_session: Mutex<Option<Arc<SessionObject>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl DebugService {
    pub fn new(
        session_service: Arc<SessionService>,
        deck_service: DeckService,
        magic_parser: Arc<DatabaseMagicParser>,
        magic_repository: Arc<dyn MagicCatalog>,
        store: Arc<dyn GameStore>,
    ) -> Self {
        Self {
            session_service,
            deck_service,
            magic_parser,
            magic_repository,
            store,
            random: Mutex::new(JavaRandom::from_entropy()),
            debug_session: Mutex::new(None),
        }
    }

    pub fn session_service(&self) -> &Arc<SessionService> {
        &self.session_service
    }

    pub fn enter_practice_session(
        &self,
        request: &DebugGameRequestDto,
    ) -> Result<DebugGameResponseDto, AppError> {
        let matchable = self
            .store
            .find_matchable_bot_personas()
            .map_err(AppError::internal)?;
        if matchable.is_empty() {
            // IllegalStateException: the catch-all handler's 500
            return Err(AppError::internal("No matchable bot persona is available."));
        }
        let index = lock(&self.random).next_int_bound(matchable.len() as i32) as usize;
        let opponent = &matchable[index];
        let created = self.create_practice_debug_session(request.user_id, opponent.user_id)?;
        let dto = response(&created);
        info!(
            "Entering practice session userId: {}, botUserId: {}, botName: {}",
            request.user_id, opponent.user_id, opponent.name
        );
        Ok(dto)
    }

    pub fn enter_pve_session(
        &self,
        request: &DebugGameRequestDto,
    ) -> Result<DebugGameResponseDto, AppError> {
        let created = self.create_pve_debug_session(request.user_id, -1, request.scenario_id)?;
        let dto = response(&created);
        info!(
            "Entering PVE debug session userId: {}, scenarioId: {:?}",
            request.user_id, request.scenario_id
        );
        Ok(dto)
    }

    pub fn enter_test_session(
        &self,
        request: &DebugGameRequestDto,
    ) -> Result<DebugGameResponseDto, AppError> {
        let session = self.get_debug_session()?;
        let dto = response(&session);
        info!(
            "Entering test session userId: {}, side: {:?}",
            request.user_id, request.side
        );
        let user_id = request.user_id;
        if user_id > 0 {
            let magic_ids = self
                .magic_repository
                .find_user_magic_ids(user_id)
                .map_err(AppError::internal)?;
            session.set_owned_magic_ids(user_id, magic_ids);
        }
        match request.side {
            Some(WireMaster::LeftPlayer) => {
                info!("left");
                let cards = self.selected_cards(user_id)?;
                session.set_left_user(user_id, cards);
            }
            Some(WireMaster::RightPlayer) => {
                info!("right");
                let cards = self.selected_cards(user_id)?;
                session.set_right_user(user_id, cards);
            }
            _ => {}
        }
        Ok(dto)
    }

    fn selected_cards(&self, user_id: i64) -> Result<Vec<i64>, AppError> {
        self.deck_service
            .get_selected_cards(user_id)
            .map_err(AppError::internal)
    }

    fn get_debug_session(&self) -> Result<Arc<SessionObject>, AppError> {
        let current = lock(&self.debug_session).clone();
        if let Some(session) = current.filter(|session| is_active(session)) {
            return Ok(session);
        }
        self.create_debug_session(DEBUG_SESSION_PREFIX, 0, 0, SessionType::Pvp, None)
    }

    fn create_pve_debug_session(
        &self,
        uid1: i64,
        uid2: i64,
        scenario_id: Option<i64>,
    ) -> Result<Arc<SessionObject>, AppError> {
        self.create_debug_session(
            DEBUG_PVE_SESSION_PREFIX,
            uid1,
            uid2,
            SessionType::Pve,
            scenario_id,
        )
    }

    fn create_practice_debug_session(
        &self,
        uid1: i64,
        uid2: i64,
    ) -> Result<Arc<SessionObject>, AppError> {
        self.create_debug_session(
            DEBUG_PRACTICE_SESSION_PREFIX,
            uid1,
            uid2,
            SessionType::Practice,
            None,
        )
    }

    fn create_debug_session(
        &self,
        session_prefix: &str,
        uid1: i64,
        uid2: i64,
        session_type: SessionType,
        scenario_id: Option<i64>,
    ) -> Result<Arc<SessionObject>, AppError> {
        let session_dto = SessionDto {
            session_id: Some(format!(
                "{session_prefix}{}",
                SESSION_ID_COUNTER.fetch_add(1, Ordering::SeqCst)
            )),
            uid1: Some(uid1),
            uid2: Some(uid2),
            session_type: Some(session_type),
            scenario_id,
            left_deck_card_ids: None,
            right_deck_card_ids: None,
            tick_rate: None,
            start_protocol_version: None,
        };
        let created = self.session_service.create_session(&session_dto)?;
        *lock(&self.debug_session) = Some(created.clone());
        Ok(created)
    }

    /// `Err` only where Java would throw out of `magic.run` (a request without a master or a
    /// position), which the catch-all handler answers with 500.
    pub fn summon_magic(
        &self,
        request: &DebugSummonMagicRequestDto,
    ) -> Result<DebugActionResponseDto, AppError> {
        let session_id = request.session_id.clone().unwrap_or_default();
        let session = match self.running_session(&session_id) {
            Ok(session) => session,
            Err(refusal) => {
                if refusal.message.as_deref() == Some(NOT_RUNNING) {
                    warn!("summonMagic: session not found or not running: {session_id}");
                }
                return Ok(refusal);
            }
        };

        let Some(magic_id) = request.magic_id else {
            warn!("summonMagic: magicId missing");
            return Ok(action_response(false, "Magic id is required."));
        };
        if magic_id <= INVALID_MAGIC_ID {
            warn!("summonMagic: magicId invalid {magic_id}");
            return Ok(action_response(false, "Magic id must be positive."));
        }

        let Some(magic) = self.magic_parser.parse_magic_for_bot(magic_id) else {
            warn!("summonMagic: magic not found. magicId: {magic_id}");
            return Ok(action_response(
                false,
                format!("Magic not found for id: {magic_id}"),
            ));
        };

        let (master, position) = target(request.master, request.position)?;
        submit(&session, "debugSummonMagic", move |game_context| {
            magic.run(game_context, master, position)
        })?;
        info!(
            "summonMagic: magicId {} summoned for {:?} in session {}",
            magic_id, master, session_id
        );
        Ok(action_response(true, "Magic summoned successfully."))
    }

    pub fn spawn_prefab(
        &self,
        request: &DebugSpawnPrefabRequestDto,
    ) -> Result<DebugActionResponseDto, AppError> {
        let session_id = request.session_id.clone().unwrap_or_default();
        let session = match self.running_session(&session_id) {
            Ok(session) => session,
            Err(refusal) => {
                if refusal.message.as_deref() == Some(NOT_RUNNING) {
                    warn!("spawnPrefab: session not found or not running: {session_id}");
                }
                return Ok(refusal);
            }
        };

        let Some(prefab_id) = request
            .prefab_id
            .as_deref()
            .filter(|prefab_id| !prefab_id.trim().is_empty())
        else {
            warn!("spawnPrefab: prefabId missing");
            return Ok(action_response(false, "Prefab id is required."));
        };

        let Some(prefab_type) = resolve_prefab_type(prefab_id) else {
            warn!("spawnPrefab: prefab not found. prefabId: {prefab_id}");
            return Ok(action_response(
                false,
                format!("Prefab not found for id: {prefab_id}"),
            ));
        };

        let (master, position) = target(request.master, request.position)?;
        submit(&session, "debugSpawnPrefab", move |game_context| {
            GameObject::new(master, prefab_type, position, game_context);
        })?;
        info!(
            "spawnPrefab: prefabId {}, prefabType {:?} spawned for {:?} in session {}",
            prefab_id, prefab_type, master, session_id
        );
        Ok(action_response(true, "Prefab spawned successfully."))
    }

    /// The session to act on, or the refusal Java answers with.
    fn running_session(
        &self,
        session_id: &str,
    ) -> Result<Arc<SessionObject>, DebugActionResponseDto> {
        let session = self.session_service.get_session_object(session_id);
        if session
            .as_ref()
            .is_some_and(|session| session.get_session_type() == SimSessionType::Playground)
        {
            return Err(action_response(false, PLAYGROUND_REFUSED));
        }
        match session {
            Some(session) if is_active(&session) => Ok(session),
            _ => Err(action_response(false, NOT_RUNNING)),
        }
    }

    /// Blocking: reads the `magics` table.
    pub fn get_magic_list(&self) -> Vec<DebugMagicInfoDto> {
        self.magic_repository
            .get_all_magic()
            .into_iter()
            .map(|magic_info| DebugMagicInfoDto {
                id: magic_info.id,
                name: magic_info.name,
            })
            .collect()
    }

    pub fn get_prefab_list(&self) -> Vec<DebugPrefabInfoDto> {
        PrefabType::VALUES
            .into_iter()
            .map(|prefab_type| DebugPrefabInfoDto {
                id: Some(prefab_type.get_bean_name().to_string()),
                name: Some(prefab_type.name().to_string()),
            })
            .collect()
    }
}

fn response(session: &SessionObject) -> DebugGameResponseDto {
    DebugGameResponseDto {
        session_id: Some(session.get_session_id().to_string()),
        map_type: Some(to_wire_map(session.get_map())),
    }
}

fn is_active(session: &SessionObject) -> bool {
    session
        .get_game_loop()
        .is_some_and(|link| link.handle.is_running())
}

fn resolve_prefab_type(prefab_id: &str) -> Option<PrefabType> {
    PrefabType::VALUES
        .into_iter()
        .find(|prefab_type| prefab_type.get_bean_name() == prefab_id)
}

/// Java passes a null master or position on to the magic or the object, which throws there.
fn target(
    master: Option<WireMaster>,
    position: Option<WireVector3>,
) -> Result<(Master, Vector3), AppError> {
    match (master, position) {
        (Some(master), Some(position)) => Ok((to_sim_master(master), to_sim_vector(position))),
        (None, _) => Err(AppError::internal("master is null")),
        (_, None) => Err(AppError::internal("position is null")),
    }
}

fn submit(
    session: &SessionObject,
    name: &str,
    action: impl FnOnce(&GameContext) + Send + 'static,
) -> Result<(), AppError> {
    if session.submit_action(name, action) {
        Ok(())
    } else {
        Err(AppError::internal(format!(
            "game action queue is full; sessionId: {}",
            session.get_session_id()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefab_ids_are_bean_names_and_the_first_match_wins() {
        assert_eq!(
            resolve_prefab_type("fire_slime_prefab"),
            Some(PrefabType::FireSlime)
        );
        assert_eq!(resolve_prefab_type("FireSlime"), None);
        assert_eq!(resolve_prefab_type("nothing"), None);
    }

    #[test]
    fn a_missing_master_or_position_is_an_internal_error() {
        assert!(target(None, Some(WireVector3::default())).is_err());
        assert!(target(Some(WireMaster::LeftPlayer), None).is_err());
        let (master, position) = target(
            Some(WireMaster::RightPlayer),
            Some(WireVector3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            }),
        )
        .unwrap();
        assert_eq!(master, Master::RightPlayer);
        assert_eq!(position, Vector3::new(1.0, 2.0, 3.0));
    }
}
