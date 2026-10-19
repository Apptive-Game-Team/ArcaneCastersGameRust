//! Port of `J/game/domain/bot/BotEye.java`.

use crate::game::domain::bot::bot_side_util;
use crate::game::domain::bot::bot_visible_object::{BotVisibleObject, MobHpReader};
use crate::game::domain::game_session_data::GameSessionData;
use crate::game::dto::Master;

/// What the bot saw at one frame, frozen. Built on the loop thread and handed to the bot
/// executor, so the brain never touches a live `GameObject`, card list or mana counter while a
/// frame is running. It owns plain data only, which is what makes it `Send`.
/// `card_list` holds the `magics.id` of every card in hand. `observed_at_seconds` is the game time
/// of the frame, or NaN when the caller did not say; it is what lets the bot tell how fast things
/// move.
#[derive(Debug, Clone, PartialEq)]
pub struct BotEye {
    pub game_object_list: Vec<BotVisibleObject>,
    pub card_list: Vec<i64>,
    pub mana: i32,
    pub enemy_player_hp: i32,
    pub observed_at_seconds: f64,
}

impl BotEye {
    pub fn new(
        game_object_list: Vec<BotVisibleObject>,
        card_list: Vec<i64>,
        mana: i32,
        enemy_player_hp: i32,
    ) -> Self {
        Self::with_observed_at(game_object_list, card_list, mana, enemy_player_hp, f64::NAN)
    }

    /// The canonical constructor, with the game time the frame was seen at.
    pub fn with_observed_at(
        game_object_list: Vec<BotVisibleObject>,
        card_list: Vec<i64>,
        mana: i32,
        enemy_player_hp: i32,
        observed_at_seconds: f64,
    ) -> Self {
        Self {
            game_object_list,
            card_list,
            mana,
            enemy_player_hp,
            observed_at_seconds,
        }
    }

    /// Must be called on the loop thread.
    pub fn observe(data: &GameSessionData, bot_side: Master, mob_hp: MobHpReader<'_>) -> Self {
        Self::observe_at(data, bot_side, mob_hp, f64::NAN)
    }

    /// Must be called on the loop thread.
    pub fn observe_at(
        data: &GameSessionData,
        bot_side: Master,
        mob_hp: MobHpReader<'_>,
        game_time_seconds: f64,
    ) -> Self {
        let (card_list, mana) = {
            let player_data = bot_side_util::get_player_data(data, bot_side).borrow();
            (player_data.cards.clone(), player_data.mana)
        };
        let enemy_player_hp =
            bot_side_util::get_player_data(data, bot_side_util::get_enemy_side(bot_side))
                .borrow()
                .hp;
        let game_object_list = data
            .game_objects_snapshot()
            .iter()
            .map(|game_object| BotVisibleObject::of(game_object, mob_hp))
            .collect();
        Self {
            game_object_list,
            card_list,
            mana,
            enemy_player_hp,
            observed_at_seconds: game_time_seconds,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::player_data::PlayerData;
    use crate::game::dto::Status;
    use crate::game::service::game_context::GameContext;
    use crate::game::service::mana_charger::ManaCharger;
    use std::rc::Rc;

    // The point of the snapshot is that nothing the loop thread does after it is taken can reach
    // the bot executor thread. This fails to compile if any part of it goes back to referencing
    // live state.
    fn assert_send<T: Send + 'static>() {}

    fn no_mob_hp(_: &GameObject) -> Option<i32> {
        None
    }

    struct Fixture {
        context: Rc<GameContext>,
        session_data: GameSessionData,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                context: GameContext::for_test(),
                session_data: GameSessionData::new(
                    PlayerData::new(ManaCharger::with_max_mana(10)),
                    PlayerData::new(ManaCharger::with_max_mana(10)),
                ),
            }
        }

        fn game_object(
            &self,
            master: Master,
            prefab: PrefabType,
            position: Vector3,
        ) -> GameObjectRef {
            let game_object = GameObject::new_detached(master, prefab, position, &self.context);
            game_object.set_status(Status::Idle);
            game_object
        }
    }

    #[test]
    fn the_snapshot_can_cross_to_the_executor_thread() {
        assert_send::<BotEye>();
    }

    #[test]
    fn copies_what_the_side_can_see() {
        let fixture = Fixture::new();
        fixture.session_data.left_player_data.borrow_mut().mana = 7;
        fixture
            .session_data
            .left_player_data
            .borrow_mut()
            .cards
            .push(34);
        fixture.session_data.push_game_object(fixture.game_object(
            Master::RightPlayer,
            PrefabType::Player,
            Vector3::new(1.0, 0.0, 2.0),
        ));

        let eye = BotEye::observe(&fixture.session_data, Master::LeftPlayer, &no_mob_hp);

        assert_eq!(eye.mana, 7);
        assert_eq!(eye.card_list, [34]);
        assert_eq!(eye.game_object_list.len(), 1);
        let visible = &eye.game_object_list[0];
        assert_eq!(visible.master, Master::RightPlayer);
        assert_eq!(visible.r#type, PrefabType::Player);
        assert_eq!(visible.position, Vector3::new(1.0, 0.0, 2.0));
        assert!(!visible.mob);
    }

    // The loop thread moves objects every frame, so the snapshot has to hold its own copy.
    #[test]
    fn keeps_the_position_the_object_had_when_observed() {
        let fixture = Fixture::new();
        let live = fixture.game_object(
            Master::RightPlayer,
            PrefabType::Player,
            Vector3::new(1.0, 0.0, 2.0),
        );
        fixture.session_data.push_game_object(live.clone());

        let eye = BotEye::observe(&fixture.session_data, Master::LeftPlayer, &no_mob_hp);
        live.set_position(Vector3::new(9.0, 0.0, 2.0));

        assert_eq!(
            eye.game_object_list[0].position,
            Vector3::new(1.0, 0.0, 2.0)
        );
    }

    #[test]
    fn is_not_affected_by_later_changes_to_the_world_or_the_hand() {
        let fixture = Fixture::new();
        fixture.session_data.left_player_data.borrow_mut().mana = 7;
        fixture
            .session_data
            .left_player_data
            .borrow_mut()
            .cards
            .push(34);
        let object = fixture.game_object(
            Master::RightPlayer,
            PrefabType::Player,
            Vector3::new(1.0, 0.0, 2.0),
        );
        fixture.session_data.push_game_object(object.clone());

        let eye = BotEye::observe(&fixture.session_data, Master::LeftPlayer, &no_mob_hp);

        fixture.session_data.left_player_data.borrow_mut().mana = 0;
        fixture
            .session_data
            .left_player_data
            .borrow_mut()
            .cards
            .clear();
        fixture.session_data.remove_game_object(&object);

        assert_eq!(eye.mana, 7);
        assert_eq!(eye.card_list, [34]);
        assert_eq!(eye.game_object_list.len(), 1);
    }

    #[test]
    fn reads_the_mana_and_hand_of_the_side_it_is_asked_about() {
        let fixture = Fixture::new();
        fixture.session_data.left_player_data.borrow_mut().mana = 1;
        fixture.session_data.right_player_data.borrow_mut().mana = 9;
        fixture
            .session_data
            .right_player_data
            .borrow_mut()
            .cards
            .push(12);

        let eye = BotEye::observe(&fixture.session_data, Master::RightPlayer, &no_mob_hp);

        assert_eq!(eye.mana, 9);
        assert_eq!(eye.card_list, [12]);
    }

    #[test]
    fn takes_the_enemy_player_hp_from_the_other_side() {
        let fixture = Fixture::new();
        fixture.session_data.left_player_data.borrow_mut().hp = 30;
        fixture.session_data.right_player_data.borrow_mut().hp = 80;

        let eye = BotEye::observe(&fixture.session_data, Master::LeftPlayer, &no_mob_hp);

        assert_eq!(eye.enemy_player_hp, 80);
    }
}
