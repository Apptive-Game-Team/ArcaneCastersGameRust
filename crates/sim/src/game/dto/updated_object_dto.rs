use serde::{Deserialize, Serialize};

use super::frame::gauge_dto::GaugeDto;
use super::wire::WireVector3;
use super::{Effect, Master, Status};

/// Updated object information sent to the client.
///
/// Java builds it from a `GameObject` (`UpdatedObjectDto(GameObject)`, `updateGauges`); that
/// constructor needs the object model and lands with it.
// TODO(sim-core): add `from_game_object` and `update_gauges` once GameObject and GaugeExtractor exist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdatedObjectDto {
    pub id: i32,
    pub status: Status,
    pub effects: Vec<Effect>,
    pub master: Master,
    pub position: WireVector3,
    pub gauges: Vec<GaugeDto>,
}
