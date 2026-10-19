use serde::{Deserialize, Serialize};

use super::gauge_dto::GaugeDto;
use crate::game::dto::wire::WireGizmo;
use crate::game::dto::{Effect, Status};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotObjectDto {
    pub id: i32,
    pub prefab: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub master: String,
    pub status: Status,
    pub effects: Vec<Effect>,
    pub gizmos: Vec<WireGizmo>,
    pub gauges: Vec<GaugeDto>,
}
