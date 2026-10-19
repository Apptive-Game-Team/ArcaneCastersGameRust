//! Port of `J/game/util/GaugeExtractor.java`.

use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::frame::gauge_category::GaugeCategory;
use crate::game::dto::frame::gauge_dto::GaugeDto;

/// The extractor walks the one `GaugeComponent` trait every component lists in its
/// `component_interfaces!`. A second copy of the trait used to live here, so the extractor found
/// no component and the client got no gauges.
pub use crate::game::domain::object::component::gauge_component::GaugeComponent;

pub fn extract_gauge_dto(game_object: &GameObject) -> Vec<GaugeDto> {
    let mut gauges = Vec::new();
    merge_gauge_dto(game_object, &mut gauges);
    gauges
}

pub fn merge_gauge_dto(game_object: &GameObject, gauges: &mut Vec<GaugeDto>) {
    for gauge_component in game_object.get_components::<dyn GaugeComponent>() {
        let gauge_dto = gauge_component.get_gauge();
        if gauge_dto.max_value < 0.0 {
            continue;
        }

        remove_gauge_by_category(gauges, gauge_dto.category);
        gauges.push(gauge_dto);
    }
}

fn remove_gauge_by_category(gauges: &mut Vec<GaugeDto>, category: GaugeCategory) {
    if let Some(index) = gauges.iter().position(|gauge| gauge.category == category) {
        gauges.remove(index);
    }
}
