//! Port of `J/game/domain/GameSessionData.java`.

use std::cell::{Ref, RefCell};
use std::rc::Rc;

use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::player_data::PlayerData;
use crate::game::dto::Master;
use crate::game::service::card_deck::CardDeck;

/// The objects of a session and each side's player data and deck. Loop thread only.
pub struct GameSessionData {
    pub left_player_data: RefCell<PlayerData>,
    pub right_player_data: RefCell<PlayerData>,
    // Shared with SimplePhysics, which queries the same list (Java hands it the list instance).
    game_objects: Rc<RefCell<Vec<GameObjectRef>>>,
    game_objects_to_add: RefCell<Vec<GameObjectRef>>,

    pub left_card_deck: RefCell<Option<CardDeck>>,
    pub right_card_deck: RefCell<Option<CardDeck>>,
}

impl GameSessionData {
    pub fn new(left_player_data: PlayerData, right_player_data: PlayerData) -> Self {
        Self {
            left_player_data: RefCell::new(left_player_data),
            right_player_data: RefCell::new(right_player_data),
            game_objects: Rc::new(RefCell::new(Vec::new())),
            game_objects_to_add: RefCell::new(Vec::new()),
            left_card_deck: RefCell::new(None),
            right_card_deck: RefCell::new(None),
        }
    }

    /// Queues a new object; `GameObjectAddRemoteSystem` moves it into the list next frame.
    pub fn add_game_object(&self, game_object: GameObjectRef) {
        self.game_objects_to_add.borrow_mut().push(game_object);
    }

    /// The live object list. Every caller that can reach a component, an object or the context
    /// while it holds a borrow must take a snapshot instead ([`game_objects_snapshot`]).
    ///
    /// [`game_objects_snapshot`]: Self::game_objects_snapshot
    pub fn game_objects(&self) -> &Rc<RefCell<Vec<GameObjectRef>>> {
        &self.game_objects
    }

    pub fn game_objects_ref(&self) -> Ref<'_, Vec<GameObjectRef>> {
        self.game_objects.borrow()
    }

    pub fn game_objects_snapshot(&self) -> Vec<GameObjectRef> {
        self.game_objects.borrow().clone()
    }

    /// `gameObjects.add(object)`: straight into the live list, bypassing the queue. Tests and
    /// session setup use it as Java does.
    pub fn push_game_object(&self, game_object: GameObjectRef) {
        self.game_objects.borrow_mut().push(game_object);
    }

    /// `gameObjects.remove(object)`, by identity.
    pub fn remove_game_object(&self, game_object: &GameObjectRef) {
        self.game_objects
            .borrow_mut()
            .retain(|candidate| !Rc::ptr_eq(candidate, game_object));
    }

    pub fn game_objects_to_add_len(&self) -> usize {
        self.game_objects_to_add.borrow().len()
    }

    pub fn game_objects_to_add_snapshot(&self) -> Vec<GameObjectRef> {
        self.game_objects_to_add.borrow().clone()
    }

    /// Empties the queue and returns what it held.
    pub fn take_game_objects_to_add(&self) -> Vec<GameObjectRef> {
        std::mem::take(&mut *self.game_objects_to_add.borrow_mut())
    }

    pub fn get_player_data(&self, master: Master) -> Option<&RefCell<PlayerData>> {
        match master {
            Master::LeftPlayer => Some(&self.left_player_data),
            Master::RightPlayer => Some(&self.right_player_data),
            Master::None => None,
        }
    }

    pub fn get_card_deck(&self, master: Master) -> Option<&RefCell<Option<CardDeck>>> {
        match master {
            Master::LeftPlayer => Some(&self.left_card_deck),
            Master::RightPlayer => Some(&self.right_card_deck),
            Master::None => None,
        }
    }

    pub fn init_card_deck(&self, left_card_deck: CardDeck, right_card_deck: CardDeck) {
        *self.left_card_deck.borrow_mut() = Some(left_card_deck);
        *self.right_card_deck.borrow_mut() = Some(right_card_deck);
    }
}
