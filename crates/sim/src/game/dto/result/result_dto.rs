use serde::{Deserialize, Serialize};

use super::result_mmr_dto::ResultMmrDto;
use super::result_type::ResultType;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultDto {
    pub r#type: String,
    pub left_player: ResultType,
    pub right_player: ResultType,
    pub last_left_player_mmr: i16,
    pub last_right_player_mmr: i16,
    pub new_left_player_mmr: i16,
    pub new_right_player_mmr: i16,
}

impl ResultDto {
    pub fn new(left_player: ResultType, right_player: ResultType, mmr: ResultMmrDto) -> Self {
        Self {
            r#type: "result".to_string(),
            left_player,
            right_player,
            last_left_player_mmr: mmr.last_left_mmr,
            last_right_player_mmr: mmr.last_right_mmr,
            new_left_player_mmr: mmr.new_left_mmr,
            new_right_player_mmr: mmr.new_right_mmr,
        }
    }
}
