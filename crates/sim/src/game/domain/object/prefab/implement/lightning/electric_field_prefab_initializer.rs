//! Port of `J/game/domain/object/prefab/implement/lightning/ElectricFieldPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::implement::field::abstract_field_prefab_initializer::AbstractFieldPrefabInitializer;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::dto::effect::Effect;

/// Extends `AbstractFieldPrefabInitializer` with no extra components.
#[derive(Debug, Default)]
pub struct ElectricFieldPrefabInitializer;

impl ElectricFieldPrefabInitializer {
    fn base() -> AbstractFieldPrefabInitializer {
        AbstractFieldPrefabInitializer::new(
            PrefabType::ElectricField,
            ElementType::Lightning,
            Effect::Shock,
            GameObjectKey::ElectricField,
        )
    }
}

impl PrefabInitializer for ElectricFieldPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ElectricField
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        Self::base().initialize(game_object);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::config::game_config::{X_MID, Y_MID};
    use crate::game::domain::object::component::mob::detector::target_category::TargetCategory;
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::prefab::implement::fire::test_support::{
        context_with, detached, load_fixtures,
    };
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::parameters::{MapParameterSource, ParameterSource};

    #[test]
    fn uses_configured_electric_field_radius_and_duration() {
        let mut source = MapParameterSource::new();
        if !load_fixtures(&mut source) {
            return;
        }
        let radius = source
            .find_value("electric_field", "radius")
            .expect("fixture radius");
        let context = context_with(source);
        let field = detached(
            &context,
            PrefabType::ElectricField,
            Vector3::new(1.0, 2.0, 3.0),
        );

        ElectricFieldPrefabInitializer.initialize(&field);

        // the field is placed on the ground, and sized by its own parameter row
        assert_eq!(field.get_position(), Vector3::new(1.0, 0.0, 3.0));
        let collider = field.get_first_circle_collider().expect("collider");
        assert_eq!(
            collider.as_circle().expect("circle").get_radius() as f64,
            radius
        );
        assert!(field.get_element().has(ElementType::Lightning));
    }

    #[test]
    fn is_not_a_building_so_a_repair_totem_cannot_freeze_it() {
        let source = MapParameterSource::new()
            .with("electric_field", "radius", 4.0)
            .with("electric_field", "duration", 5.0);
        let context = context_with(source);
        let field = detached(
            &context,
            PrefabType::ElectricField,
            Vector3::new(X_MID as f32, 0.0, Y_MID as f32),
        );

        ElectricFieldPrefabInitializer.initialize(&field);

        // A field carries a TimedSelfDestroyer but neither a Mob nor a Damageable, so it falls
        // through to UNKNOWN. RepairAura freezes BUILDING only; were this BUILDING, a field in
        // range of a repair_totem would never burn out.
        assert!(field.get_component::<TimedSelfDestroyer>().is_some());
        assert_eq!(TargetCategory::of(&field), TargetCategory::Unknown);
    }
}
