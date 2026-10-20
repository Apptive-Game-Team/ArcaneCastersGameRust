//! Port of `J/session/util/SessionObjectFactory.java`.

use std::sync::{Arc, Mutex};

use ac_protocol::common::SessionType as WireSessionType;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::config::game_map_properties::{GameMapProperties, Selection};
use ac_sim::game::domain::magic::parser::database_magic_parser::MagicCatalog;
use ac_sim::game::domain::map::game_map::GameMap;
use ac_sim::game::domain::map::game_map_selector::{GameMapSelector, ScenarioMapTypes};
use ac_sim::game::domain::session_object::{FrameSink, SessionConfig, SessionObject};
use ac_sim::game::domain::session_type::SessionType;
use ac_sim::game::util::random::JavaRandom;

use crate::deck::service::deck_service::DeckService;
use crate::game::config::game_map_properties::{
    GameMapProperties as MapConfig, Selection as MapSelection,
};
use crate::session::service::session_error::SessionError;

pub fn to_sim_session_type(session_type: WireSessionType) -> SessionType {
    match session_type {
        WireSessionType::Pvp => SessionType::PVP,
        WireSessionType::Practice => SessionType::Practice,
        WireSessionType::Pve => SessionType::PVE,
        WireSessionType::Playground => SessionType::Playground,
    }
}

pub fn to_sim_map_properties(config: &MapConfig) -> GameMapProperties {
    GameMapProperties {
        selection: match config.selection {
            MapSelection::Random => Selection::Random,
            MapSelection::Grassland => Selection::Grassland,
            MapSelection::River => Selection::River,
        },
    }
}

pub struct SessionObjectFactory {
    frame_sink: Arc<dyn FrameSink>,
    deck_service: DeckService,
    magic_repository: Arc<dyn MagicCatalog>,
    map_properties: GameMapProperties,
    scenario_maps: Arc<dyn ScenarioMapTypes + Send + Sync>,
    // Java's GameMapSelector keeps one `new Random()` for the process.
    map_random: Mutex<JavaRandom>,
}

impl SessionObjectFactory {
    pub fn new(
        frame_sink: Arc<dyn FrameSink>,
        deck_service: DeckService,
        magic_repository: Arc<dyn MagicCatalog>,
        map_properties: GameMapProperties,
        scenario_maps: Arc<dyn ScenarioMapTypes + Send + Sync>,
    ) -> Self {
        Self {
            frame_sink,
            deck_service,
            magic_repository,
            map_properties,
            scenario_maps,
            map_random: Mutex::new(JavaRandom::from_entropy()),
        }
    }

    pub fn create_session_object(
        &self,
        session_dto: &SessionDto,
    ) -> Result<Arc<SessionObject>, SessionError> {
        // Java unboxes these Longs and dereferences the id, so a missing one is a 500.
        let session_id = session_dto
            .session_id
            .clone()
            .ok_or_else(|| SessionError::internal("sessionId is null"))?;
        let uid1 = session_dto
            .uid1
            .ok_or_else(|| SessionError::internal("uid1 is null"))?;

        let session_type = resolve_session_type(session_dto, &session_id, uid1)?;

        // The map is decided here, once, and stored on the session. The creation response and
        // the loop both read it from the session, so neither can disagree with the other.
        let map = self.choose_map(session_type, session_dto.scenario_id);

        let session_object = match session_type {
            SessionType::PVE => {
                let left_cards = if uid1 >= 0 {
                    self.deck_service.get_selected_cards(uid1)?
                } else {
                    Vec::new()
                };
                let mut config = SessionConfig::new(session_id, uid1, -1);
                config.left_user_cards = left_cards;
                config.session_type = SessionType::PVE;
                config.scenario_id = session_dto.scenario_id;
                config.map = map;
                self.new_session(config)
            }
            SessionType::Playground => {
                if !session_id.starts_with("playground-")
                    || uid1 <= 0
                    || session_dto.uid2 != Some(-1)
                {
                    return Err(SessionError::IllegalArgument(
                        "Invalid playground participants.".to_string(),
                    ));
                }
                let mut config = SessionConfig::new(session_id, uid1, -1);
                config.session_type = SessionType::Playground;
                config.map = map;
                self.new_session(config)
            }
            SessionType::Practice => {
                let uid2 = required_uid2(session_dto)?;
                let mut config = SessionConfig::new(session_id, uid1, uid2);
                config.left_user_cards = self.deck_service.get_participant_cards(uid1)?;
                config.right_user_cards = self.deck_service.get_participant_cards(uid2)?;
                config.session_type = SessionType::Practice;
                config.map = map;
                self.new_session(config)
            }
            SessionType::PVP => {
                let uid2 = required_uid2(session_dto)?;
                let mut config = SessionConfig::new(session_id, uid1, uid2);
                config.left_user_cards = self.deck_service.get_participant_cards_with_snapshot(
                    uid1,
                    session_dto.left_deck_card_ids.as_deref(),
                )?;
                config.right_user_cards = self.deck_service.get_participant_cards_with_snapshot(
                    uid2,
                    session_dto.right_deck_card_ids.as_deref(),
                )?;
                config.map = map;
                self.new_session(config)
            }
        };
        self.load_owned_magics(&session_object, uid1)?;
        if let Some(uid2) = session_dto.uid2 {
            self.load_owned_magics(&session_object, uid2)?;
        }
        Ok(session_object)
    }

    // Bots and the empty slot carry negative ids and cast through the bot path, so only a human
    // user costs a query. This runs on the request thread, before the loop starts.
    fn load_owned_magics(
        &self,
        session_object: &SessionObject,
        user_id: i64,
    ) -> Result<(), SessionError> {
        if user_id > 0 {
            let magic_ids = self
                .magic_repository
                .find_user_magic_ids(user_id)
                .map_err(SessionError::internal)?;
            session_object.set_owned_magic_ids(user_id, magic_ids);
        }
        Ok(())
    }

    fn new_session(&self, config: SessionConfig) -> Arc<SessionObject> {
        SessionObject::new(config, self.frame_sink.clone())
    }

    fn choose_map(&self, session_type: SessionType, scenario_id: Option<i64>) -> GameMap {
        let mut random = self
            .map_random
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        GameMapSelector::new(
            self.map_properties,
            &mut *random,
            self.scenario_maps.as_ref(),
        )
        .choose(session_type, scenario_id)
    }
}

fn required_uid2(session_dto: &SessionDto) -> Result<i64, SessionError> {
    session_dto
        .uid2
        .ok_or_else(|| SessionError::internal("uid2 is null"))
}

fn resolve_session_type(
    session_dto: &SessionDto,
    session_id: &str,
    uid1: i64,
) -> Result<SessionType, SessionError> {
    if let Some(session_type) = session_dto.session_type {
        return Ok(to_sim_session_type(session_type));
    }

    if session_id.to_lowercase().contains("pve") {
        return Ok(SessionType::PVE);
    }

    let uid2 = required_uid2(session_dto)?;
    if uid1 < 0 || uid2 < 0 {
        return Ok(SessionType::Practice);
    }

    Ok(SessionType::PVP)
}
