//! Port of `SessionObjectFactoryOwnedMagicsTest`, plus the debug test session: owned magics are
//! read once on the request thread, for human users only.

mod support;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use ac_game_server::debug::service::debug_service::DebugService;
use ac_game_server::deck::service::deck_service::DeckService;
use ac_game_server::session::util::session_object_factory::SessionObjectFactory;
use ac_protocol::common::{Master, SessionType};
use ac_protocol::debug::dto::debug_game_request_dto::DebugGameRequestDto;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::config::game_map_properties::{GameMapProperties, Selection};
use ac_sim::game::domain::magic::magic_registry::MagicRegistry;
use ac_sim::game::domain::magic::parser::database_magic_parser::{
    DatabaseMagicParser, MagicCatalog, MagicCatalogError,
};
use ac_sim::game::dto::magic_info_dto::MagicInfoDto;
use support::fakes::{FakeGameStore, OneScenario};
use support::sessions::{RecordingFrames, fixture};

/// Hands out fixed owned magics and records every user it was asked about.
#[derive(Default)]
struct RecordingMagics {
    owned: HashMap<i64, HashSet<i64>>,
    reads: Mutex<Vec<i64>>,
}

impl MagicCatalog for RecordingMagics {
    fn get_all_magic(&self) -> Vec<MagicInfoDto> {
        Vec::new()
    }

    fn find_user_magic_ids(&self, user_id: i64) -> Result<HashSet<i64>, MagicCatalogError> {
        self.reads.lock().unwrap().push(user_id);
        Ok(self.owned.get(&user_id).cloned().unwrap_or_default())
    }
}

fn magics() -> Arc<RecordingMagics> {
    Arc::new(RecordingMagics {
        owned: HashMap::from([(7, HashSet::from([1, 2]))]),
        reads: Mutex::new(Vec::new()),
    })
}

#[test]
fn human_users_are_loaded_once_and_bots_are_skipped() {
    let catalog = magics();
    let store = FakeGameStore::new();
    let factory = SessionObjectFactory::new(
        Arc::new(RecordingFrames::default()),
        DeckService::new(store.clone()),
        catalog.clone(),
        store,
        GameMapProperties {
            selection: Selection::Grassland,
        },
        Arc::new(OneScenario),
    );

    let session = factory
        .create_session_object(
            &SessionDto::new(
                Some("s-1".to_string()),
                Some(7),
                Some(-1),
                Some(SessionType::Practice),
                None,
                None,
                None,
                None,
            )
            .unwrap(),
        )
        .unwrap();

    assert_eq!(*session.get_owned_magic_ids(7), HashSet::from([1, 2]));
    assert!(session.get_owned_magic_ids(-1).is_empty());
    assert_eq!(*catalog.reads.lock().unwrap(), [7]);
}

#[test]
fn a_debug_user_joining_a_test_session_has_owned_magics_loaded() {
    let fixture = fixture();
    let catalog = magics();
    let service = DebugService::new(
        fixture.service.clone(),
        DeckService::new(fixture.store.clone()),
        Arc::new(DatabaseMagicParser::new_unloaded(
            catalog.clone(),
            Arc::new(MagicRegistry::standard()),
        )),
        catalog.clone(),
        fixture.store.clone(),
    );

    let response = service
        .enter_test_session(&DebugGameRequestDto {
            side: Some(Master::LeftPlayer),
            user_id: 7,
            scenario_id: None,
        })
        .unwrap();

    let session = fixture
        .service
        .get_session_object(&response.session_id.unwrap())
        .unwrap();
    assert_eq!(*session.get_owned_magic_ids(7), HashSet::from([1, 2]));
    assert!(catalog.reads.lock().unwrap().contains(&7));
}
