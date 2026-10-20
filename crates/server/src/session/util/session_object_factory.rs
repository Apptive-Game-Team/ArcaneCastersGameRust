//! Port of `J/session/util/SessionObjectFactory.java`.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::thread::{self, ScopedJoinHandle};

use ac_protocol::common::SessionType as WireSessionType;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::config::game_map_properties::{GameMapProperties, Selection};
use ac_sim::game::domain::bot::bot_persona::BotPersona;
use ac_sim::game::domain::magic::parser::database_magic_parser::MagicCatalog;
use ac_sim::game::domain::map::game_map::GameMap;
use ac_sim::game::domain::map::game_map_selector::{GameMapSelector, ScenarioMapTypes};
use ac_sim::game::domain::session_object::{FrameSink, SessionConfig, SessionObject};
use ac_sim::game::domain::session_type::SessionType;
use ac_sim::game::service::session_hooks::RatingRef;
use ac_sim::game::util::random::JavaRandom;

use crate::deck::service::deck_service::DeckService;
use crate::game::config::game_map_properties::{
    GameMapProperties as MapConfig, Selection as MapSelection,
};
use crate::game::service::bot::bot_control::to_sim_persona;
use crate::game::service::session_hooks::to_sim_rating_ref;
use crate::session::service::session_error::SessionError;
use crate::store::GameStore;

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
    store: Arc<dyn GameStore>,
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
        store: Arc<dyn GameStore>,
        map_properties: GameMapProperties,
        scenario_maps: Arc<dyn ScenarioMapTypes + Send + Sync>,
    ) -> Self {
        Self {
            frame_sink,
            deck_service,
            magic_repository,
            store,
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

        let right_id = match session_type {
            SessionType::PVE | SessionType::Playground => -1,
            SessionType::Practice | SessionType::PVP => required_uid2(session_dto)?,
        };
        if session_type == SessionType::Playground
            && (!session_id.starts_with("playground-") || uid1 <= 0 || session_dto.uid2 != Some(-1))
        {
            return Err(SessionError::IllegalArgument(
                "Invalid playground participants.".to_string(),
            ));
        }

        let sides = match session_type {
            SessionType::PVE => vec![SidePlan {
                participant_id: uid1,
                deck: if uid1 >= 0 {
                    DeckRead::Selected
                } else {
                    DeckRead::Skip
                },
                match_info: false,
            }],
            SessionType::Playground => vec![SidePlan {
                participant_id: uid1,
                deck: DeckRead::Skip,
                match_info: false,
            }],
            SessionType::Practice => vec![
                SidePlan {
                    participant_id: uid1,
                    deck: DeckRead::Selected,
                    match_info: true,
                },
                SidePlan {
                    participant_id: right_id,
                    deck: DeckRead::Selected,
                    match_info: true,
                },
            ],
            SessionType::PVP => vec![
                SidePlan {
                    participant_id: uid1,
                    deck: DeckRead::Snapshot(session_dto.left_deck_card_ids.as_deref()),
                    match_info: true,
                },
                SidePlan {
                    participant_id: right_id,
                    deck: DeckRead::Snapshot(session_dto.right_deck_card_ids.as_deref()),
                    match_info: true,
                },
            ],
        };
        let mut read = self.read_sides(&sides)?.into_iter();
        let mut left = read.next().unwrap_or_default();
        let mut right = read.next().unwrap_or_default();

        let mut config = SessionConfig::new(session_id, uid1, right_id);
        config.session_type = session_type;
        config.map = map;
        config.left_user_cards = std::mem::take(&mut left.cards);
        config.right_user_cards = std::mem::take(&mut right.cards);
        if session_type == SessionType::PVE {
            config.scenario_id = session_dto.scenario_id;
        }
        let session_object = self.new_session(config);
        for (side, values) in sides.iter().zip([left, right]) {
            values.store_on(&session_object, side.participant_id);
        }
        Ok(session_object)
    }

    /// Reads everything the session needs about each side before its loop starts. Every read
    /// waits one database round trip (about 190 ms from the US host to the Korean database) and
    /// none depends on another, so each runs on its own scoped thread and creation waits for the
    /// slowest read instead of their sum. The connection pool bounds how many run at once.
    fn read_sides(&self, sides: &[SidePlan<'_>]) -> Result<Vec<SideValues>, SessionError> {
        let deck_service = &self.deck_service;
        let magic_repository = &self.magic_repository;
        let store = &self.store;
        thread::scope(|scope| {
            let pending: Vec<_> = sides
                .iter()
                .map(|side| {
                    let id = side.participant_id;
                    let cards = match side.deck {
                        DeckRead::Skip => None,
                        DeckRead::Selected => {
                            Some(scope.spawn(move || deck_service.get_selected_cards(id)))
                        }
                        DeckRead::Snapshot(snapshot) => Some(scope.spawn(move || {
                            deck_service.get_participant_cards_with_snapshot(id, snapshot)
                        })),
                    };
                    // Bots and the empty slot carry negative ids and cast through the bot path,
                    // so only a human user costs an ownership query.
                    let owned_magic_ids = (id > 0)
                        .then(|| scope.spawn(move || magic_repository.find_user_magic_ids(id)));
                    let rating = side
                        .match_info
                        .then(|| scope.spawn(move || store.resolve_rating_ref(id)));
                    let novice_progress = side
                        .match_info
                        .then(|| scope.spawn(move || store.novice_progress(id)));
                    let persona = (side.match_info && id < 0)
                        .then(|| scope.spawn(move || store.find_bot_persona_or_default(id)));
                    let match_info = side.match_info;
                    (
                        cards,
                        owned_magic_ids,
                        rating,
                        novice_progress,
                        persona,
                        match_info,
                    )
                })
                .collect();
            pending
                .into_iter()
                .map(
                    |(cards, owned_magic_ids, rating, novice_progress, persona, match_info)| {
                        Ok(SideValues {
                            cards: cards.map(join).transpose()?.unwrap_or_default(),
                            owned_magic_ids: owned_magic_ids
                                .map(join)
                                .transpose()
                                .map_err(SessionError::internal)?,
                            rating: rating.map(join).transpose()?.map(to_sim_rating_ref),
                            novice_progress: novice_progress.map(join).transpose()?,
                            persona: persona.map(join).transpose()?.map(to_sim_persona),
                            match_info,
                        })
                    },
                )
                .collect()
        })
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

/// Where a side's deck comes from.
enum DeckRead<'a> {
    Skip,
    Selected,
    /// The lobby's matchmaking snapshot when it sent one, the selected deck otherwise.
    Snapshot(Option<&'a [i64]>),
}

/// What creation reads about one side.
struct SidePlan<'a> {
    participant_id: i64,
    deck: DeckRead<'a>,
    /// The rating and the bot takeover information, which a PVP or Practice loop's init would
    /// otherwise read on the loop thread.
    match_info: bool,
}

#[derive(Default)]
struct SideValues {
    cards: Vec<i64>,
    owned_magic_ids: Option<HashSet<i64>>,
    rating: Option<RatingRef>,
    novice_progress: Option<f64>,
    persona: Option<BotPersona>,
    match_info: bool,
}

impl SideValues {
    fn store_on(self, session_object: &SessionObject, participant_id: i64) {
        if let Some(magic_ids) = self.owned_magic_ids {
            session_object.set_owned_magic_ids(participant_id, magic_ids);
        }
        if let Some(rating) = self.rating {
            session_object.put_rating_at_start(participant_id, rating);
        }
        if self.match_info {
            // Humans get the default persona without a query, as the loop's init gives them.
            session_object.put_bot_persona(
                participant_id,
                self.persona.unwrap_or_else(BotPersona::default_persona),
            );
            session_object.put_novice_progress(participant_id, self.novice_progress.unwrap_or(1.0));
        }
    }
}

fn join<T>(handle: ScopedJoinHandle<'_, T>) -> T {
    handle
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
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
