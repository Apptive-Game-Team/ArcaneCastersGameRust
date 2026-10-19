//! Port of `J/game/domain/object/prefab/implement/subprefab/TitanFistPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::on_start_attacker::OnStartAttacker;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct TitanFistPrefabInitializer;

impl PrefabInitializer for TitanFistPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::TitanFist
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters().object(GameObjectKey::TitanFist);
        let radius = parameters.float_value(ParameterKey::Radius);
        game_object.add_collider(CircleCollider::new(game_object, radius, true));
        game_object.set_element(ElementType::Rock);
        game_object.add_component(OnStartAttacker::new(
            game_object,
            radius,
            parameters.int_value(ParameterKey::Damage),
        ));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            parameters.float_value(ParameterKey::Duration),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::gauge_component::GaugeComponent;
    use crate::game::domain::object::component::on_start_attacker::OnStartAttacker;
    use crate::game::domain::object::component::test_support::{context_with_parameters, detached};
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::dto::frame::gauge_category::GaugeCategory;

    // J/.../prefab/implement/subprefab/TitanFistPrefabInitializerTest.java
    #[test]
    fn configures_rock_area_attack_and_presentation_lifetime() {
        let context = context_with_parameters(&[
            ("titan_fist", "radius", 2.0),
            ("titan_fist", "damage", 30.0),
            ("titan_fist", "duration", 1.0),
        ]);
        let fist = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::TitanFist,
            Vector3::ZERO,
        );

        TitanFistPrefabInitializer.initialize(&fist);

        assert!(fist.get_element().native_has(ElementType::Rock));
        assert_eq!(fist.get_components_to_add_of::<OnStartAttacker>().len(), 1);
        let collider = fist.get_first_circle_collider().expect("circle collider");
        assert_eq!(collider.as_circle().unwrap().get_radius(), 2.0);
        assert!(collider.is_trigger());

        let lifetime = &fist.get_components_to_add_of::<TimedSelfDestroyer>()[0];
        let gauge = lifetime.get_gauge();
        assert_eq!(gauge.max_value, 1.0);
        assert_eq!(gauge.category, GaugeCategory::Ttl);
    }
}
