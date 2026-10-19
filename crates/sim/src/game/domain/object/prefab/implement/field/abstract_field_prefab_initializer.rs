//! Port of `J/game/domain/object/prefab/implement/field/AbstractFieldPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::domain::parameters::Parameters;
use crate::game::dto::effect::Effect;

/// Hook for `addExtraComponents(gameObject, parameters)`: additional components (for example
/// element-specific effect receivers) added between the primary effect and the lifetime.
pub type ExtraComponents = fn(&GameObjectRef, &Parameters);

/// Common scaffold for all elemental-field prefabs. A Java subclass supplies the element, its
/// primary effect and the `GameObjectKey` that holds the radius and duration; here each
/// subclass bean is one instance with those values, plus `extra_components` when it overrides
/// `addExtraComponents`.
#[derive(Debug, Clone, Copy)]
pub struct AbstractFieldPrefabInitializer {
    prefab_type: PrefabType,
    element_type: ElementType,
    primary_effect: Effect,
    game_object_key: GameObjectKey,
    extra_components: ExtraComponents,
}

impl AbstractFieldPrefabInitializer {
    pub fn new(
        prefab_type: PrefabType,
        element_type: ElementType,
        primary_effect: Effect,
        game_object_key: GameObjectKey,
    ) -> Self {
        Self::with_extra_components(
            prefab_type,
            element_type,
            primary_effect,
            game_object_key,
            |_, _| {},
        )
    }

    pub fn with_extra_components(
        prefab_type: PrefabType,
        element_type: ElementType,
        primary_effect: Effect,
        game_object_key: GameObjectKey,
        extra_components: ExtraComponents,
    ) -> Self {
        Self {
            prefab_type,
            element_type,
            primary_effect,
            game_object_key,
            extra_components,
        }
    }
}

impl PrefabInitializer for AbstractFieldPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        self.prefab_type
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        game_object.set_position(game_object.get_position().grounded());
        let context = game_object.get_game_context();
        let parameters = context.get_parameters();
        let field_parameters = parameters.object(self.game_object_key);
        game_object.add_collider(CircleCollider::new(
            game_object,
            field_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(self.element_type);
        game_object
            .add_component_immediately(EffectProvider::new(game_object, self.primary_effect));
        (self.extra_components)(game_object, parameters);
        game_object.add_component_immediately(TimedSelfDestroyer::new(
            game_object,
            field_parameters.float_value(ParameterKey::Duration),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::gauge_component::GaugeComponent;
    use crate::game::domain::object::component::test_support::{context_with_parameters, detached};
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    #[test]
    fn grounds_the_field_and_adds_effect_provider_then_lifetime() {
        let context = context_with_parameters(&[
            ("fire_field", "radius", 2.0),
            ("fire_field", "duration", 4.0),
        ]);
        let field = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireField,
            Vector3::new(1.0, 5.0, 2.0),
        );

        AbstractFieldPrefabInitializer::new(
            PrefabType::FireField,
            ElementType::Fire,
            Effect::Burn,
            GameObjectKey::FireField,
        )
        .initialize(&field);

        assert_eq!(field.get_position(), Vector3::new(1.0, 0.0, 2.0));
        let collider = field.get_first_circle_collider().unwrap();
        assert_eq!(collider.as_circle().unwrap().get_radius(), 2.0);
        assert!(collider.is_trigger());
        assert!(field.get_element().has(ElementType::Fire));
        assert!(field.get_component::<EffectProvider>().is_some());
        let destroyer = field.get_component::<TimedSelfDestroyer>().unwrap();
        assert_eq!(destroyer.get_gauge().max_value, 4.0);
    }
}
