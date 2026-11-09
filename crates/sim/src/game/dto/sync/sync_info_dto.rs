use serde::{Deserialize, Serialize};

use crate::game::dto::frame::frame_info_dto::FrameInfoDto;
use crate::game::dto::frame::game_event_dto::GameEventDto;
use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
use crate::game::dto::frame::snapshot_response_dto::SnapshotResponseDto;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncInfoDto {
    pub r#type: String,
    pub remaining_time: i32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub practice_paused: bool,
    pub updated_mana: i32,
    pub left_player_hp: i32,
    pub right_player_hp: i32,
    pub snapshot_response_dto: SnapshotResponseDto,
    pub projectile_dtos: Vec<ProjectileDto>,
    /// Sync replaces the frame message every half second, so it carries that frame's events.
    pub events: Vec<GameEventDto>,
    /// Frames per second the session runs at. The client sizes its interpolation from it and
    /// treats a sync without the field, from an older server, as 20.
    pub tick_rate: i32,
}

impl SyncInfoDto {
    pub fn from_frame(
        frame: &FrameInfoDto,
        snapshot_response_dto: SnapshotResponseDto,
        tick_rate: i32,
    ) -> Self {
        Self {
            r#type: "sync".to_string(),
            remaining_time: frame.remaining_time,
            practice_paused: frame.practice_paused,
            updated_mana: frame.updated_mana,
            left_player_hp: frame.left_player_hp,
            right_player_hp: frame.right_player_hp,
            snapshot_response_dto,
            projectile_dtos: frame.objects.projectile.clone(),
            events: frame.events.clone(),
            tick_rate,
        }
    }
}
