//! Session creation reads each side's deck, owned magics, rating and bot takeover information at
//! the same time, on the request thread, and stores them on the session for the loop's init.

mod support;

use std::collections::HashSet;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ac_game_server::deck::service::deck_service::DeckService;
use ac_game_server::session::util::session_object_factory::SessionObjectFactory;
use ac_protocol::common::SessionType;
use ac_protocol::session::dto::session_dto::SessionDto;
use ac_sim::game::config::game_map_properties::{GameMapProperties, Selection};
use ac_sim::game::domain::magic::parser::database_magic_parser::{MagicCatalog, MagicCatalogError};
use ac_sim::game::dto::magic_info_dto::MagicInfoDto;
use support::fakes::{FakeGameStore, OneScenario};
use support::sessions::RecordingFrames;

const READ_DELAY: Duration = Duration::from_millis(300);

/// Answers the ownership query after a database round trip's worth of waiting.
struct SlowMagics;

impl MagicCatalog for SlowMagics {
    fn get_all_magic(&self) -> Vec<MagicInfoDto> {
        Vec::new()
    }

    fn find_user_magic_ids(&self, user_id: i64) -> Result<HashSet<i64>, MagicCatalogError> {
        thread::sleep(READ_DELAY);
        Ok(HashSet::from([user_id * 10]))
    }
}

fn factory(store: Arc<FakeGameStore>) -> SessionObjectFactory {
    SessionObjectFactory::new(
        Arc::new(RecordingFrames::default()),
        DeckService::new(store.clone()),
        Arc::new(SlowMagics),
        store,
        GameMapProperties {
            selection: Selection::Grassland,
        },
        Arc::new(OneScenario),
    )
}

fn session_dto(uid2: i64, session_type: SessionType) -> SessionDto {
    SessionDto::new(
        Some("s-1".to_string()),
        Some(7),
        Some(uid2),
        Some(session_type),
        None,
        None,
        None,
        None,
    )
    .unwrap()
}

#[test]
fn both_sides_are_read_at_the_same_time() {
    let factory = factory(FakeGameStore::new());

    let started = Instant::now();
    let session = factory
        .create_session_object(&session_dto(8, SessionType::Pvp))
        .unwrap();
    let elapsed = started.elapsed();

    assert_eq!(*session.get_owned_magic_ids(7), HashSet::from([70]));
    assert_eq!(*session.get_owned_magic_ids(8), HashSet::from([80]));
    // One after the other the two ownership reads take 600 ms.
    assert!(
        elapsed < READ_DELAY * 2 - Duration::from_millis(50),
        "creation took {elapsed:?}"
    );
}

#[test]
fn a_practice_session_carries_the_rating_and_takeover_information_of_both_sides() {
    let store = FakeGameStore::new();
    let factory = factory(store.clone());

    let session = factory
        .create_session_object(&session_dto(-1, SessionType::Practice))
        .unwrap();

    for participant_id in [7, -1] {
        let rating = session.get_rating_at_start(participant_id).unwrap();
        assert_eq!(rating.participant_id, participant_id);
        assert!(session.has_takeover_info(participant_id));
    }
    assert!(session.get_owned_magic_ids(-1).is_empty());
    let mut reads = store.rating_reads.lock().unwrap().clone();
    reads.sort();
    assert_eq!(reads, [-1, 7]);
}

#[test]
fn a_practice_session_uses_the_lobby_deck_snapshot_and_keeps_the_bot_selected_deck() {
    let store = FakeGameStore::new();
    store.set_deck(7, vec![1, 2]);
    store.set_deck(-1, vec![3, 4]);
    let factory = factory(store);
    let mut dto = session_dto(-1, SessionType::Practice);
    dto.left_deck_card_ids = Some(vec![5; 15]);

    let session = factory.create_session_object(&dto).unwrap();

    assert_eq!(session.get_left_deck_card_ids(), vec![5; 15]);
    assert_eq!(session.get_right_deck_card_ids(), vec![3, 4]);
}

#[test]
fn a_legacy_practice_session_keeps_both_selected_decks() {
    let store = FakeGameStore::new();
    store.set_deck(7, vec![1, 2]);
    store.set_deck(-1, vec![3, 4]);
    let factory = factory(store);

    let session = factory
        .create_session_object(&session_dto(-1, SessionType::Practice))
        .unwrap();

    assert_eq!(session.get_left_deck_card_ids(), vec![1, 2]);
    assert_eq!(session.get_right_deck_card_ids(), vec![3, 4]);
}

#[test]
fn a_practice_session_rejects_an_invalid_snapshot_instead_of_using_the_selected_deck() {
    let store = FakeGameStore::new();
    store.set_deck(7, vec![1; 15]);
    let factory = factory(store);
    let mut dto = session_dto(-1, SessionType::Practice);
    dto.left_deck_card_ids = Some(Vec::new());

    assert!(factory.create_session_object(&dto).is_err());
}

#[test]
fn a_pve_session_reads_no_rating() {
    let store = FakeGameStore::new();
    let factory = factory(store.clone());

    let session = factory
        .create_session_object(&session_dto(-1, SessionType::Pve))
        .unwrap();

    assert!(session.get_rating_at_start(7).is_none());
    assert!(!session.has_takeover_info(7));
    assert!(store.rating_reads.lock().unwrap().is_empty());
}
