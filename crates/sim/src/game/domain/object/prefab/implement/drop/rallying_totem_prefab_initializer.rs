//! Port of `J/game/domain/object/prefab/implement/drop/RallyingTotemPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::rallying_totem::RallyingTotem;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct RallyingTotemPrefabInitializer;

impl PrefabInitializer for RallyingTotemPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::RallyingTotem
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::RallyingTotem);
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component(RallyingTotem::new(
            game_object,
            p.float_value(ParameterKey::Speed),
            p.float_value(ParameterKey::Duration),
            p.float_value(ParameterKey::EffectRadius),
            p.float_value(ParameterKey::DetectionRange),
            p.float_value(ParameterKey::BuffDuration),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::item::Item;
    use crate::game::domain::object::prefab::implement::build::test_support::{
        component, initialize,
    };
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    const ROWS: &[(&str, &str, f64)] = &[
        ("rallying_totem", "radius", 0.6),
        ("rallying_totem", "speed", 5.0),
        ("rallying_totem", "duration", 10.0),
        ("rallying_totem", "effect_radius", 2.0),
        ("rallying_totem", "detection_range", 8.0),
        ("rallying_totem", "buff_duration", 10.0),
    ];

    // J/.../component/magic/RallyingTotemTest.prefabHasNoItemComponent
    #[test]
    fn prefab_has_no_item_component() {
        let built = initialize(
            &RallyingTotemPrefabInitializer,
            Master::LeftPlayer,
            Vector3::ZERO,
            ROWS,
        );

        assert!(component::<Item>(&built.game_object).is_none());
        assert!(component::<RallyingTotem>(&built.game_object).is_some());
    }

    // J/.../prefab/implement/TotemEffectRadiusPrefabInitializerTest: the rally zone is
    // EFFECT_RADIUS, not the body collider RADIUS.
    #[test]
    fn the_rally_zone_is_the_effect_radius() {
        let built = initialize(
            &RallyingTotemPrefabInitializer,
            Master::LeftPlayer,
            Vector3::ZERO,
            ROWS,
        );

        assert_eq!(
            component::<RallyingTotem>(&built.game_object)
                .unwrap()
                .zone_radius(),
            2.0
        );
    }
}
