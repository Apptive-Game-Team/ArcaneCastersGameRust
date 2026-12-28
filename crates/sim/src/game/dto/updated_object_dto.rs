use serde::{Deserialize, Serialize};

use super::frame::gauge_dto::GaugeDto;
use super::{Effect, Master, Status};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::util::gauge_extractor;

/// Updated object information sent to the client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdatedObjectDto {
    pub id: i32,
    #[serde(rename = "carrierId", default, skip_serializing_if = "Option::is_none")]
    pub carrier_id: Option<i32>,
    #[serde(rename = "facingX", default, skip_serializing_if = "Option::is_none")]
    pub facing_x: Option<i8>,
    pub status: Status,
    pub effects: Vec<Effect>,
    pub master: Master,
    pub position: Vector3,
    pub gauges: Vec<GaugeDto>,
}

impl UpdatedObjectDto {
    /// `new UpdatedObjectDto(gameObject)`: the gauges first, then the object's current state.
    pub fn from_game_object(game_object: &GameObject) -> Self {
        let mut dto = Self {
            id: game_object.get_id(),
            facing_x: game_object.facing_x(),
            carrier_id: crate::game::domain::object::component::item::Item::carrier_id(game_object),
            status: game_object.get_status(),
            effects: Vec::new(),
            master: game_object.get_master(),
            position: game_object.get_position(),
            gauges: Vec::new(),
        };
        dto.update_gauges(game_object);
        dto.effects = game_object.get_effects();
        dto
    }

    /// Merges the object's current gauges into the list: a gauge replaces the one of its
    /// category, and a category the object no longer reports keeps its last value.
    pub fn update_gauges(&mut self, game_object: &GameObject) {
        gauge_extractor::merge_gauge_dto(game_object, &mut self.gauges);
    }
}
