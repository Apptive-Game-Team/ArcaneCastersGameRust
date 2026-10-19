//! Port of `J/game/util/GaugeExtractor.java`, and of the interface it reads,
//! `J/game/domain/object/component/GaugeComponent.java`.

use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::frame::gauge_category::GaugeCategory;
use crate::game::dto::frame::gauge_dto::GaugeDto;

/// `GaugeComponent`: a component that shows a bar on the client. List it in the component's
/// `component_interfaces!(GaugeComponent)` so the extractor finds it.
///
/// It sits here rather than in `domain/object/component/gauge_component.rs`, where the file
/// mapping puts it, only because that directory belonged to another track when the frame
/// builders were ported; moving it there changes no caller but the import.
pub trait GaugeComponent {
    fn get_gauge(&self) -> GaugeDto;
}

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
