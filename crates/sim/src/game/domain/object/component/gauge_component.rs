//! Port of `J/game/domain/object/component/GaugeComponent.java`.

use crate::game::dto::frame::gauge_dto::GaugeDto;

pub trait GaugeComponent {
    fn get_gauge(&self) -> GaugeDto;
}
