//! Port of `J/game/util/SnapshotMapper.java`.

use super::gauge_extractor;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::frame::snapshot_object_dto::SnapshotObjectDto;

pub fn to_dto(g: &GameObject) -> SnapshotObjectDto {
    let p = g.get_position();

    SnapshotObjectDto {
        id: g.get_id(),
        facing_x: g.facing_x(),
        carrier_id: crate::game::domain::object::component::item::Item::carrier_id(g),
        prefab: g.get_type().name().to_string(),
        x: p.get_x(),
        y: p.get_y(),
        z: p.get_z(),
        master: format!("{:?}", g.get_master()),
        status: g.get_status(),
        effects: g.get_effects(),
        gizmos: g.get_gizmos(),
        gauges: gauge_extractor::extract_gauge_dto(g),
    }
}

#[cfg(test)]
mod tests {
    //! `SnapshotMapperTest`, plus the gauge merge it relies on.

    use std::rc::Rc;

    use super::*;
    use crate::game::domain::debug::{Gizmo, GizmoCategory};
    use crate::game::domain::object::component::{Component, ComponentBase};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::frame::gauge_category::GaugeCategory;
    use crate::game::dto::frame::gauge_dto::GaugeDto;
    use crate::game::dto::{Effect, Master, Status};
    use crate::game::service::game_context::GameContext;
    use crate::game::util::gauge_extractor::GaugeComponent;

    fn object(context: &GameContext) -> crate::game::domain::object::game_object::GameObjectRef {
        let object = crate::game::domain::object::game_object::GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::FireShot,
            Vector3::new(1.0, 2.0, 3.0),
            context,
        );
        object.set_status(Status::Move);
        object
    }

    #[test]
    fn maps_every_field_with_the_java_names() {
        let context = GameContext::for_test();
        let object = object(&context);

        let dto = to_dto(&object);

        assert_eq!(dto.id, object.get_id());
        assert_eq!(dto.prefab, "FireShot");
        assert_eq!((dto.x, dto.y, dto.z), (1.0, 2.0, 3.0));
        assert_eq!(dto.master, "LeftPlayer");
        assert_eq!(dto.status, Status::Move);
        assert!(dto.effects.is_empty());
        assert!(dto.gizmos.is_empty());
        assert!(dto.gauges.is_empty());
    }

    #[test]
    fn non_empty_effects_and_gizmos_are_snapshotted() {
        let context = GameContext::for_test();
        let object = object(&context);
        object.add_effect(Effect::Burn);
        object.draw_circle(Vector3::ZERO, 1.0, GizmoCategory::Collider);

        let dto = to_dto(&object);
        object.clear_effects();

        assert_eq!(dto.effects, [Effect::Burn]);
        assert_eq!(
            dto.gizmos,
            [Gizmo::circle(Vector3::ZERO, 1.0, GizmoCategory::Collider)]
        );
    }

    struct Bar {
        base: ComponentBase,
        gauge: GaugeDto,
    }

    impl GaugeComponent for Bar {
        fn get_gauge(&self) -> GaugeDto {
            self.gauge
        }
    }

    impl Component for Bar {
        fn base(&self) -> &ComponentBase {
            &self.base
        }
        crate::component_interfaces!(GaugeComponent);
    }

    #[test]
    fn a_later_gauge_replaces_its_category_and_a_negative_max_is_skipped() {
        let context = GameContext::for_test();
        let object = object(&context);
        for (value, max_value, category) in [
            (1.0, 10.0, GaugeCategory::Hp),
            (5.0, -1.0, GaugeCategory::Ttl),
            (2.0, 10.0, GaugeCategory::Hp),
        ] {
            object.add_component_immediately(Rc::new(Bar {
                base: ComponentBase::new(&object),
                gauge: GaugeDto {
                    value,
                    max_value,
                    category,
                },
            }));
        }

        let dto = to_dto(&object);

        assert_eq!(
            dto.gauges,
            [GaugeDto {
                value: 2.0,
                max_value: 10.0,
                category: GaugeCategory::Hp
            }]
        );
    }
}
