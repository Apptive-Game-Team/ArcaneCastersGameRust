use serde::{Deserialize, Serialize};

use super::room_info_dto::RoomInfoDto;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomListDto {
    pub rooms: Vec<RoomInfoDto>,
}
