use serde::{Deserialize, Serialize};

use super::game_event_dto::GameEventDto;
use super::objects_info_dto::ObjectsInfoDto;
use super::snapshot_response_dto::SnapshotResponseDto;
use crate::game::dto::card_info_dto::CardInfoDto;
use crate::game::dto::sync::sync_info_dto::SyncInfoDto;

/// Frame information sent to the client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameInfoDto {
    pub r#type: String,
    pub remaining_time: i32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub practice_paused: bool,
    pub updated_mana: i32,
    pub left_player_hp: i32,
    pub right_player_hp: i32,
    pub cards: CardInfoDto,
    pub objects: ObjectsInfoDto,
    pub events: Vec<GameEventDto>,
}

impl FrameInfoDto {
    /// `updated_mana` starts at 0 like the Java field; the loop sets it afterwards.
    pub fn new(
        remaining_time: i64,
        cards: CardInfoDto,
        objects: ObjectsInfoDto,
        left_player_hp: i32,
        right_player_hp: i32,
        events: Vec<GameEventDto>,
    ) -> Self {
        Self {
            r#type: "frame".to_string(),
            // Java narrows the long with a cast.
            remaining_time: remaining_time as i32,
            practice_paused: false,
            updated_mana: 0,
            left_player_hp,
            right_player_hp,
            cards,
            objects,
            events,
        }
    }

    /// Frame for spectators: no player-specific card information and no mana.
    pub fn create_broadcast_dto(
        remaining_time: i64,
        objects: ObjectsInfoDto,
        left_player_hp: i32,
        right_player_hp: i32,
        events: Vec<GameEventDto>,
    ) -> Self {
        let mut dto = Self::new(
            remaining_time,
            CardInfoDto::default(),
            objects,
            left_player_hp,
            right_player_hp,
            events,
        );
        dto.updated_mana = 0;
        dto
    }

    pub fn to_sync_dto(
        &self,
        snapshot_response_dto: SnapshotResponseDto,
        tick_rate: i32,
    ) -> SyncInfoDto {
        SyncInfoDto::from_frame(self, snapshot_response_dto, tick_rate)
    }
}
