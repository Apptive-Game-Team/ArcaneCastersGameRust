//! Port of `J/game/domain/bot/BotSideUtil.java`: reduces ternary noise and centralizes bot side
//! logic. Any side that is not `LeftPlayer` is treated as the right side, as Java does.

use std::cell::RefCell;

use crate::game::config::game_config;
use crate::game::domain::game_session_data::GameSessionData;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::player_data::PlayerData;
use crate::game::dto::Master;

pub fn get_player_position(bot_side: Master) -> Vector3 {
    if bot_side == Master::LeftPlayer {
        game_config::LEFT_PLAYER_POSITION
    } else {
        game_config::RIGHT_PLAYER_POSITION
    }
}

pub fn get_enemy_side(bot_side: Master) -> Master {
    if bot_side == Master::LeftPlayer {
        Master::RightPlayer
    } else {
        Master::LeftPlayer
    }
}

pub fn get_player_data(data: &GameSessionData, bot_side: Master) -> &RefCell<PlayerData> {
    if bot_side == Master::LeftPlayer {
        &data.left_player_data
    } else {
        &data.right_player_data
    }
}
