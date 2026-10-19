use serde::{Deserialize, Serialize};

use super::snapshot_object_dto::SnapshotObjectDto;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotResponseDto {
    pub frame: i32,
    pub objects: Vec<SnapshotObjectDto>,
    pub my_cards: Vec<i64>,
}
