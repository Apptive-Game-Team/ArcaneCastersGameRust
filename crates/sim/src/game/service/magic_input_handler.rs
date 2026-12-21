//! Port of `J/game/service/MagicInputHandler.java`.
//!
//! One per session (a prototype bean in Java), kept on the context. Every method runs on the loop
//! thread: the STOMP inbound thread and the bot executor queue their casts on the game action
//! queue instead of calling here, so card and mana deduction and the whole magic execution can
//! never interleave with a frame.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;

use tracing::{trace, warn};

use super::cast_placement;
use super::game_context::GameContext;
use crate::game::domain::magic::magic::BoundMagic;
use crate::game::domain::magic::parser::database_magic_parser::{
    DatabaseMagicParser, INVALID_MAGIC_ID,
};
use crate::game::domain::magic::parser::magic_parser::MagicParser;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::player_data::PlayerData;
use crate::game::dto::Master;
use crate::game::dto::input::input_handle_event::InputHandleEvent;
use crate::game::dto::input::input_request_dto::InputRequestDto;
use crate::game::dto::input::input_response_dto::InputResponseDto;
use crate::game::dto::input::input_result_code::InputResultCode;
use crate::game::dto::input::magic_use_request_dto::MagicUseRequestDto;
use crate::game::util::synchronous_flow_publisher::{FlowSubscription, SynchronousFlowPublisher};

pub const MAP_MIN_X: f32 = 0.0;
pub const MAP_MAX_X: f32 = 18.0;
pub const MAP_MIN_Z: f32 = 0.0;
pub const MAP_MAX_Z: f32 = 10.0;

/// Where Java's `magicParser.parseMagic` / `getMagic` lands; a test can stand in for the
/// database-backed parser.
pub trait MagicLookup {
    /// `parseMagic(userId, magicId)`: the magic, refused when the user does not own it.
    fn parse_magic(
        &self,
        user_id: i64,
        magic_id: i64,
        owned_magic_ids: &HashSet<i64>,
    ) -> Option<Arc<BoundMagic>>;
    /// `getMagic(magicId)`.
    fn get_magic(&self, magic_id: i64) -> Option<Arc<BoundMagic>>;
}

impl MagicLookup for DatabaseMagicParser {
    fn parse_magic(
        &self,
        user_id: i64,
        magic_id: i64,
        owned_magic_ids: &HashSet<i64>,
    ) -> Option<Arc<BoundMagic>> {
        MagicParser::parse_magic(self, user_id, magic_id, owned_magic_ids)
    }

    fn get_magic(&self, magic_id: i64) -> Option<Arc<BoundMagic>> {
        DatabaseMagicParser::get_magic(self, magic_id)
    }
}

pub struct MagicInputHandler {
    magic_parser: Arc<dyn MagicLookup + Send + Sync>,
    input_event_publisher: SynchronousFlowPublisher<InputHandleEvent>,
}

impl std::fmt::Debug for MagicInputHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MagicInputHandler").finish_non_exhaustive()
    }
}

fn player_data(game_context: &GameContext, master: Master) -> &RefCell<PlayerData> {
    game_context
        .get_game_session_data()
        .get_player_data(master)
        .unwrap_or_else(|| panic!("no player data for side {master:?}"))
}

fn mana_of(player_data: &RefCell<PlayerData>) -> i32 {
    player_data.borrow().mana
}

impl MagicInputHandler {
    pub fn new(magic_parser: Arc<dyn MagicLookup + Send + Sync>) -> Self {
        Self {
            magic_parser,
            input_event_publisher: SynchronousFlowPublisher::new(),
        }
    }

    pub fn subscribe(&self, subscriber: impl Fn(&InputHandleEvent) + 'static) -> FlowSubscription {
        self.input_event_publisher.subscribe(subscriber)
    }

    fn publish(&self, event: InputHandleEvent) {
        self.input_event_publisher.publish(&event);
    }

    fn fail(
        &self,
        master: Master,
        result_code: InputResultCode,
        message: &str,
        valid: bool,
        mana: i32,
        request_id: i32,
    ) -> InputResponseDto {
        self.publish(InputHandleEvent::fail(master, result_code));
        InputResponseDto::with_message(
            message.to_string(),
            valid,
            result_code,
            mana,
            request_id,
            -1,
        )
    }

    /// A human cast.
    pub fn handle_input(
        &self,
        game_context: &GameContext,
        user_id: i64,
        input_request_dto: &MagicUseRequestDto,
    ) -> InputResponseDto {
        let master = game_context
            .get_session_object()
            .and_then(|session_object| session_object.get_user_side(user_id))
            .unwrap_or_else(|| panic!("user {user_id} does not play in this session"));
        let player_data = player_data(game_context, master);
        if game_context.get_result_checker().check_result() {
            return self.reject_after_game_end(master, mana_of(player_data), input_request_dto.id);
        }

        let magic_id = input_request_dto.magic_id;
        let Some(requested_position) = input_request_dto
            .position
            .filter(|_| magic_id > INVALID_MAGIC_ID)
        else {
            trace!(
                "{:?}: magic use request is missing magicId or position",
                master
            );
            return self.fail(
                master,
                InputResultCode::FailInvalidMagic,
                "Invalid magic.",
                false,
                mana_of(player_data),
                input_request_dto.id,
            );
        };

        if !player_data.borrow().cards.contains(&magic_id) {
            trace!("{:?}: magic {} is not in hand", master, magic_id);
            return self.fail(
                master,
                InputResultCode::FailLackOfCard,
                "Cannot use cards.",
                false,
                mana_of(player_data),
                input_request_dto.id,
            );
        }

        let owned_magic_ids = game_context
            .get_session_object()
            .map(|session_object| session_object.get_owned_magic_ids(user_id))
            .unwrap_or_default();
        let Some(magic) = self
            .magic_parser
            .parse_magic(user_id, magic_id, &owned_magic_ids)
        else {
            // The card names a magic the server does not know or the player does not own.
            // Nothing can be priced, so the card is discarded to the bottom of the deck free of
            // charge.
            trace!(
                "{:?}: magic {} is not valid : could not resolve",
                master, magic_id
            );
            discard_card(game_context, master, player_data, magic_id);
            return self.fail(
                master,
                InputResultCode::FailInvalidMagic,
                "Invalid magic.",
                true,
                mana_of(player_data),
                input_request_dto.id,
            );
        };

        let response = self.cast_card(
            game_context,
            master,
            &magic,
            magic_id,
            requested_position,
            input_request_dto.id,
        );
        if response.valid && response.magic_id != -1 {
            // StatisticAspect.afterHandleInput
            game_context
                .session_hooks()
                .save_magic(master, user_id, response.magic_id);
        }
        response
    }

    /// A bot playing a card from its hand. `BotAgent` decides on the bot executor thread but
    /// dispatches through the game action queue, so the cast itself lands here between frames.
    pub fn handle_bot_player_input(
        &self,
        game_context: &GameContext,
        master: Master,
        input_request_dto: &InputRequestDto,
    ) -> InputResponseDto {
        let player_data = player_data(game_context, master);
        if game_context.get_result_checker().check_result() {
            return self.reject_after_game_end(master, mana_of(player_data), input_request_dto.id);
        }

        let magic_id = input_request_dto.magic_id;
        if !player_data.borrow().cards.contains(&magic_id) {
            trace!("{:?}: magic {} is not in hand", master, magic_id);
            return self.fail(
                master,
                InputResultCode::FailLackOfCard,
                "Cannot use cards.",
                false,
                mana_of(player_data),
                input_request_dto.id,
            );
        }

        let Some(magic) = self.magic_parser.get_magic(magic_id) else {
            trace!(
                "{:?}: magic {} is not valid : could not resolve",
                master, magic_id
            );
            discard_card(game_context, master, player_data, magic_id);
            return self.fail(
                master,
                InputResultCode::FailInvalidMagic,
                "Invalid magic.",
                true,
                mana_of(player_data),
                input_request_dto.id,
            );
        };

        let requested_position = input_request_dto
            .position
            .unwrap_or_else(|| panic!("bot cast of magic {magic_id} carries no position"));
        let response = self.cast_card(
            game_context,
            master,
            &magic,
            magic_id,
            requested_position,
            input_request_dto.id,
        );
        if response.valid && response.magic_id != -1 {
            // StatisticAspect.afterHandleBotPlayerInput: a bot carries a side, not a user id
            match game_context
                .get_session_object()
                .and_then(|session_object| session_object.get_user_id(master))
            {
                Some(user_id) => {
                    game_context
                        .session_hooks()
                        .save_magic(master, user_id, response.magic_id)
                }
                None => warn!(
                    "[Statistic] no user id for side {:?}; the cast of magic {} is not recorded",
                    master, response.magic_id
                ),
            }
        }
        response
    }

    /// The shared tail of a card cast: range, placement, mana and the magic itself.
    fn cast_card(
        &self,
        game_context: &GameContext,
        master: Master,
        magic: &BoundMagic,
        card_id: i64,
        requested_position: Vector3,
        request_id: i32,
    ) -> InputResponseDto {
        let player_data = player_data(game_context, master);
        let magic_id = card_id;
        if magic.name == "shock_overload" {
            return self.fail(
                master,
                InputResultCode::FailInvalidMagic,
                "Invalid magic.",
                false,
                mana_of(player_data),
                request_id,
            );
        }
        let Some(cast_origin) = game_context
            .find_player_game_object(master)
            .map(|game_object| game_object.get_position())
        else {
            trace!(
                "{:?}: magic {} is not valid : caster not found",
                master, magic_id
            );
            return self.fail(
                master,
                InputResultCode::FailInvalidPlace,
                "Caster is not found.",
                false,
                mana_of(player_data),
                request_id,
            );
        };
        let cast_range = cast_range(game_context, magic);
        let cast_position = clamp_to_range(
            cast_origin,
            clamp_to_map_bounds(requested_position),
            cast_range,
        );

        // 자리가 막혔으면 가까운 빈자리로 옮기고, 빈자리가 없을 때만 카드와 마나를 쓰기 전에 거절한다.
        let Some(cast_position) = cast_placement::resolve_spot(
            game_context,
            magic,
            cast_position,
            cast_origin,
            cast_range,
        ) else {
            trace!(
                "{:?}: magic {} is not valid : no free spot to place",
                master, magic_id
            );
            return self.fail(
                master,
                InputResultCode::FailInvalidPlace,
                "Cannot place here.",
                false,
                mana_of(player_data),
                request_id,
            );
        };

        let mana_cost = mana_cost(game_context, magic);
        let valid = player_data.borrow_mut().use_card(card_id, mana_cost);

        if !valid {
            trace!("{:?}: magic {} is not valid : cannot use", master, magic_id);
            return self.fail(
                master,
                InputResultCode::FailInsufficientMana,
                "Insufficient mana.",
                false,
                mana_of(player_data),
                request_id,
            );
        }

        magic.run_with_origin(game_context, master, Some(cast_origin), cast_position);
        return_card(game_context, master, card_id);

        self.publish(InputHandleEvent {
            master,
            result_code: InputResultCode::Success,
            magic_id: magic.id,
        });
        InputResponseDto::new(
            true,
            InputResultCode::Success,
            mana_of(player_data),
            request_id,
            magic.id,
        )
    }

    /// A magic cast without a card (the PVE boss, a bot spell): mana only.
    pub fn handle_bot_magic_input(
        &self,
        game_context: &GameContext,
        master: Master,
        magic: Option<&BoundMagic>,
        position: Vector3,
        cast_origin: Option<Vector3>,
    ) -> InputResponseDto {
        let player_data = player_data(game_context, master);
        if game_context.get_result_checker().check_result() {
            return self.reject_after_game_end(master, mana_of(player_data), -1);
        }

        let Some(magic) = magic else {
            return self.fail(
                master,
                InputResultCode::FailInvalidMagic,
                "invalid bot magic",
                false,
                mana_of(player_data),
                -1,
            );
        };

        if magic.name == "shock_overload" {
            return self.fail(
                master,
                InputResultCode::FailInvalidMagic,
                "Invalid magic.",
                false,
                mana_of(player_data),
                -1,
            );
        }

        let range_origin = cast_origin.or_else(|| {
            game_context
                .find_player_game_object(master)
                .map(|game_object| game_object.get_position())
        });
        let Some(range_origin) = range_origin else {
            return self.fail(
                master,
                InputResultCode::FailInvalidPlace,
                "invalid place",
                false,
                mana_of(player_data),
                -1,
            );
        };
        let cast_position = clamp_to_range(
            range_origin,
            clamp_to_map_bounds(position),
            cast_range(game_context, magic),
        );

        let mana_cost = mana_cost(game_context, magic);
        if !player_data.borrow_mut().spend_mana(mana_cost) {
            return self.fail(
                master,
                InputResultCode::FailInsufficientMana,
                "insufficient mana",
                false,
                mana_of(player_data),
                -1,
            );
        }

        magic.run_with_origin(game_context, master, Some(range_origin), cast_position);
        self.publish(InputHandleEvent {
            master,
            result_code: InputResultCode::Success,
            magic_id: magic.id,
        });
        InputResponseDto::new(
            true,
            InputResultCode::Success,
            mana_of(player_data),
            -1,
            magic.id,
        )
    }

    fn reject_after_game_end(
        &self,
        master: Master,
        mana: i32,
        request_id: i32,
    ) -> InputResponseDto {
        self.fail(
            master,
            InputResultCode::FailGameEnded,
            "Game has ended.",
            false,
            mana,
            request_id,
        )
    }
}

fn discard_card(
    game_context: &GameContext,
    master: Master,
    player_data: &RefCell<PlayerData>,
    magic_id: i64,
) {
    {
        let mut player_data = player_data.borrow_mut();
        if let Some(index) = player_data.cards.iter().position(|card| *card == magic_id) {
            player_data.cards.remove(index);
        }
    }
    return_card(game_context, master, magic_id);
}

fn return_card(game_context: &GameContext, master: Master, magic_id: i64) {
    if let Some(deck) = game_context.get_game_session_data().get_card_deck(master) {
        if let Some(deck) = deck.borrow_mut().as_mut() {
            deck.return_card(magic_id);
        }
    }
}

fn mana_cost(game_context: &GameContext, magic: &BoundMagic) -> i32 {
    game_context
        .get_parameters()
        .get_value(parameter_key(magic), "mana_cost") as i32
}

fn cast_range(game_context: &GameContext, magic: &BoundMagic) -> f64 {
    use crate::game::domain::magic::implement::shoot::is_ranged_shot;
    use crate::game::domain::parameter::DEFAULT_SHOT_RANGE;
    let name = parameter_key(magic);
    let parameters = game_context.get_parameters();
    if is_ranged_shot(name) {
        parameters.get_value_or_default(name, "range", DEFAULT_SHOT_RANGE)
    } else {
        parameters.get_value(name, "range")
    }
}

// game_objects.name equals magics.name, so mana_cost and range are read under the magic's own
// name. There is no cast type left to key them by.
fn parameter_key(magic: &BoundMagic) -> &str {
    &magic.name
}

fn clamp_to_range(origin: Vector3, position: Vector3, range: f64) -> Vector3 {
    let distance = origin.distance(position);
    if distance <= range || distance == 0.0 {
        return position;
    }

    origin.plus(position.subtract(origin).normalize().multiply(range as f32))
}

fn clamp_to_map_bounds(position: Vector3) -> Vector3 {
    Vector3::new(
        position.get_x().clamp(MAP_MIN_X, MAP_MAX_X),
        position.get_y(),
        position.get_z().clamp(MAP_MIN_Z, MAP_MAX_Z),
    )
}

#[cfg(test)]
mod tests {
    //! `MagicInputHandlerGameEndTest`, `MagicInputHandlerParameterKeyTest` and
    //! `MagicInputHandlerPayloadTest`, plus the statistics hook.

    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::magic::magic::Magic;
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::parameters::{MapParameterSource, Parameters};
    use crate::game::domain::session_object::test_support::RecordingSink;
    use crate::game::domain::session_object::{SessionConfig, SessionObject};
    use crate::game::service::session_hooks::test_support::RecordingHooks;

    const LEAFAIR_ID: i64 = 34;
    const LEAFAIR: &str = "leafair";

    #[test]
    fn disabled_overload_is_rejected_for_cards_and_cardless_casts_without_spending_mana() {
        let f = fixture();
        let implementation = Arc::new(RecordingMagic::default());
        let magic = BoundMagic::new(
            67,
            "shock_overload",
            ElementType::Lightning,
            implementation.clone(),
        );
        let card = f.handler.cast_card(
            &f.context,
            Master::LeftPlayer,
            &magic,
            LEAFAIR_ID,
            Vector3::ZERO,
            1,
        );
        let cardless = f.handler.handle_bot_magic_input(
            &f.context,
            Master::LeftPlayer,
            Some(&magic),
            Vector3::ZERO,
            None,
        );
        assert_eq!(card.result_code, InputResultCode::FailInvalidMagic);
        assert_eq!(cardless.result_code, InputResultCode::FailInvalidMagic);
        assert_eq!(f.mana(), 50);
        assert_eq!(f.cards(), [LEAFAIR_ID]);
        assert!(implementation.runs.lock().unwrap().is_empty());
    }

    #[derive(Default)]
    struct RecordingMagic {
        runs: Mutex<Vec<(Option<Vector3>, Vector3)>>,
    }

    impl Magic for RecordingMagic {
        fn run(&self, _: &GameContext, _: Master, position: Vector3) {
            self.runs.lock().unwrap().push((None, position));
        }
        fn run_with_origin(
            &self,
            _: &GameContext,
            _: Master,
            origin: Option<Vector3>,
            position: Vector3,
        ) {
            self.runs.lock().unwrap().push((origin, position));
        }
    }

    #[derive(Default)]
    struct Parser {
        magic: Arc<RecordingMagic>,
        lookups: AtomicUsize,
        // The owned set each parse_magic call received.
        owned_seen: std::sync::Mutex<Vec<HashSet<i64>>>,
    }

    impl Parser {
        fn leafair(&self) -> Arc<BoundMagic> {
            Arc::new(BoundMagic::new(
                LEAFAIR_ID,
                LEAFAIR,
                ElementType::Nature,
                self.magic.clone(),
            ))
        }
    }

    impl MagicLookup for Parser {
        fn parse_magic(
            &self,
            _user_id: i64,
            magic_id: i64,
            owned_magic_ids: &HashSet<i64>,
        ) -> Option<Arc<BoundMagic>> {
            self.owned_seen
                .lock()
                .unwrap()
                .push(owned_magic_ids.clone());
            self.get_magic(magic_id)
        }
        fn get_magic(&self, magic_id: i64) -> Option<Arc<BoundMagic>> {
            self.lookups.fetch_add(1, Ordering::SeqCst);
            (magic_id == LEAFAIR_ID).then(|| self.leafair())
        }
    }

    struct Fixture {
        context: Rc<GameContext>,
        parser: Arc<Parser>,
        handler: MagicInputHandler,
        hooks: Rc<RecordingHooks>,
    }

    fn fixture() -> Fixture {
        let source = MapParameterSource::new()
            .with(LEAFAIR, "mana_cost", 20.0)
            .with(LEAFAIR, "range", 18.0);
        let context = GameContext::for_test_with(
            Parameters::new(Arc::new(source)),
            Arc::new(PrefabProvider::new()),
        );
        context.init(SessionObject::new(
            SessionConfig::new("s", 1, 2),
            Arc::new(RecordingSink::default()),
        ));
        let hooks = Rc::new(RecordingHooks::default());
        context.set_session_hooks(hooks.clone());
        let caster = context.spawn(
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::new(1.0, 0.0, 1.0),
        );
        context.get_game_session_data().push_game_object(caster);
        {
            let mut player_data = context
                .get_game_session_data()
                .left_player_data
                .borrow_mut();
            player_data.mana = 50;
            player_data.add_card(LEAFAIR_ID);
        }
        let parser = Arc::new(Parser::default());
        let handler = MagicInputHandler::new(parser.clone());
        Fixture {
            context,
            parser,
            handler,
            hooks,
        }
    }

    impl Fixture {
        fn cards(&self) -> Vec<i64> {
            self.context
                .get_game_session_data()
                .left_player_data
                .borrow()
                .cards
                .clone()
        }

        fn mana(&self) -> i32 {
            self.context
                .get_game_session_data()
                .left_player_data
                .borrow()
                .mana
        }

        fn use_magic(&self, magic_id: i64, position: Option<Vector3>) -> InputResponseDto {
            self.handler.handle_input(
                &self.context,
                1,
                &MagicUseRequestDto {
                    r#type: Some("useMagic".into()),
                    magic_id,
                    id: 7,
                    position,
                },
            )
        }
    }

    fn assert_rejected(response: &InputResponseDto, request_id: i32) {
        assert!(!response.valid);
        assert_eq!(response.result_code, InputResultCode::FailGameEnded);
        assert_eq!(response.message, "Game has ended.");
        assert_eq!(response.updated_mana, 50);
        assert_eq!(response.id, request_id);
    }

    // ---- MagicInputHandlerGameEndTest ----

    #[test]
    fn rejects_player_cast_after_end_without_using_card() {
        let f = fixture();
        f.context.get_result_checker().set_end();

        let response = f.use_magic(LEAFAIR_ID, Some(Vector3::new(1.0, 0.0, 1.0)));

        assert_rejected(&response, 7);
        assert_eq!(f.cards(), [LEAFAIR_ID]);
        assert_eq!(f.parser.lookups.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn rejects_bot_player_cast_after_end_without_using_card() {
        let f = fixture();
        f.context.get_result_checker().set_end();
        let request = InputRequestDto {
            magic_id: LEAFAIR_ID,
            id: 8,
            position: Some(Vector3::new(1.0, 0.0, 1.0)),
            ..InputRequestDto::default()
        };

        let response = f
            .handler
            .handle_bot_player_input(&f.context, Master::LeftPlayer, &request);

        assert_rejected(&response, 8);
        assert_eq!(f.cards(), [LEAFAIR_ID]);
        assert_eq!(f.parser.lookups.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn rejects_bot_magic_cast_after_end_without_spending_mana() {
        let f = fixture();
        f.context.get_result_checker().set_end();
        let magic = f.parser.leafair();

        let response = f.handler.handle_bot_magic_input(
            &f.context,
            Master::LeftPlayer,
            Some(&magic),
            Vector3::new(1.0, 0.0, 1.0),
            Some(Vector3::ZERO),
        );

        assert_rejected(&response, -1);
        assert_eq!(f.mana(), 50);
        assert!(f.parser.magic.runs.lock().unwrap().is_empty());
    }

    // ---- owned magics are read from the session object, not the database ----

    #[test]
    fn hands_the_parser_the_owned_magic_ids_stored_on_the_session_object() {
        let f = fixture();
        f.context
            .get_session_object()
            .unwrap()
            .set_owned_magic_ids(1, HashSet::from([LEAFAIR_ID]));

        f.use_magic(LEAFAIR_ID, Some(Vector3::new(9.0, 0.0, 5.0)));

        assert_eq!(
            *f.parser.owned_seen.lock().unwrap(),
            [HashSet::from([LEAFAIR_ID])]
        );
    }

    #[test]
    fn a_user_whose_owned_magics_were_never_loaded_owns_nothing() {
        let f = fixture();

        f.use_magic(LEAFAIR_ID, Some(Vector3::new(9.0, 0.0, 5.0)));

        assert_eq!(*f.parser.owned_seen.lock().unwrap(), [HashSet::new()]);
    }

    // ---- MagicInputHandlerParameterKeyTest ----

    #[test]
    fn charges_the_mana_cost_and_clamps_to_the_range_stored_under_the_magic_name() {
        let f = fixture();

        let response = f.use_magic(LEAFAIR_ID, Some(Vector3::new(9.0, 0.0, 5.0)));

        assert_eq!(response.result_code, InputResultCode::Success);
        assert!(response.valid);
        assert_eq!(response.updated_mana, 30);
        assert_eq!(f.mana(), 30);
        assert!(f.cards().is_empty());
        assert_eq!(
            *f.parser.magic.runs.lock().unwrap(),
            [(
                Some(Vector3::new(1.0, 0.0, 1.0)),
                Vector3::new(9.0, 0.0, 5.0)
            )]
        );
        // the card goes back to the bottom of the deck
        let deck = f.context.get_game_session_data().left_card_deck.borrow();
        assert_eq!(deck.as_ref().unwrap().remaining_cards(), [LEAFAIR_ID]);
        // StatisticAspect
        assert_eq!(*f.hooks.saved_magics.borrow(), [(1, LEAFAIR_ID)]);
    }

    #[test]
    fn clamps_a_far_aim_to_the_range_and_the_map() {
        let source = MapParameterSource::new()
            .with(LEAFAIR, "mana_cost", 1.0)
            .with(LEAFAIR, "range", 2.0);
        let f = fixture();
        let context = GameContext::for_test_with(
            Parameters::new(Arc::new(source)),
            Arc::new(PrefabProvider::new()),
        );
        context.init(f.context.get_session_object().unwrap());
        let caster = context.spawn(
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::new(1.0, 0.0, 1.0),
        );
        context.get_game_session_data().push_game_object(caster);
        {
            let mut player_data = context
                .get_game_session_data()
                .left_player_data
                .borrow_mut();
            player_data.mana = 5;
            player_data.add_card(LEAFAIR_ID);
        }

        let response = f.handler.handle_input(
            &context,
            1,
            &MagicUseRequestDto {
                r#type: None,
                magic_id: LEAFAIR_ID,
                id: 1,
                position: Some(Vector3::new(1.0, 0.0, -40.0)),
            },
        );

        assert!(response.valid);
        let runs = f.parser.magic.runs.lock().unwrap();
        // clamped to z = 0 first, then to 2 units from the caster along -z
        assert_eq!(runs[0].1, Vector3::new(1.0, 0.0, 0.0));
    }

    // ---- MagicInputHandlerPayloadTest ----

    #[test]
    fn missing_position_is_rejected_without_touching_cards() {
        let f = fixture();
        let response = f.use_magic(LEAFAIR_ID, None);
        assert_eq!(response.result_code, InputResultCode::FailInvalidMagic);
        assert!(!response.valid);
        assert_eq!(f.cards(), [LEAFAIR_ID]);
    }

    #[test]
    fn missing_magic_id_is_rejected_without_touching_cards() {
        let f = fixture();
        let response = f.use_magic(0, Some(Vector3::new(1.0, 0.0, 1.0)));
        assert_eq!(response.result_code, InputResultCode::FailInvalidMagic);
        assert!(!response.valid);
        assert_eq!(f.cards(), [LEAFAIR_ID]);
    }

    // A card the hand does not hold is refused before the magic is even looked up.
    #[test]
    fn magic_not_in_hand_is_rejected() {
        let f = fixture();
        let response = f.use_magic(99, Some(Vector3::new(1.0, 0.0, 1.0)));
        assert_eq!(response.result_code, InputResultCode::FailLackOfCard);
        assert_eq!(f.cards(), [LEAFAIR_ID]);
        assert_eq!(f.parser.lookups.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn an_unknown_card_is_discarded_free_of_charge() {
        let f = fixture();
        f.context
            .get_game_session_data()
            .left_player_data
            .borrow_mut()
            .add_card(77);

        let response = f.use_magic(77, Some(Vector3::new(1.0, 0.0, 1.0)));

        assert_eq!(response.result_code, InputResultCode::FailInvalidMagic);
        assert!(response.valid);
        assert_eq!(f.cards(), [LEAFAIR_ID]);
        assert_eq!(f.mana(), 50);
        assert!(f.hooks.saved_magics.borrow().is_empty());
    }

    #[test]
    fn insufficient_mana_keeps_the_card() {
        let f = fixture();
        f.context
            .get_game_session_data()
            .left_player_data
            .borrow_mut()
            .mana = 10;
        let response = f.use_magic(LEAFAIR_ID, Some(Vector3::new(2.0, 0.0, 2.0)));
        assert_eq!(response.result_code, InputResultCode::FailInsufficientMana);
        assert_eq!(f.cards(), [LEAFAIR_ID]);
    }

    #[test]
    fn subscribers_hear_every_outcome() {
        let f = fixture();
        let heard = Rc::new(Cell::new(0));
        let counter = heard.clone();
        let _subscription = f.handler.subscribe(move |_| counter.set(counter.get() + 1));
        f.use_magic(99, Some(Vector3::ZERO));
        f.use_magic(LEAFAIR_ID, Some(Vector3::new(2.0, 0.0, 2.0)));
        assert_eq!(heard.get(), 2);
    }
}
