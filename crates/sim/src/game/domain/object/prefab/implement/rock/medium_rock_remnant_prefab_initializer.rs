//! Port of `J/game/domain/object/prefab/implement/rock/MediumRockRemnantPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::static_obstacle::StaticObstacle;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

const TIME_TO_LIVE_SECONDS: f32 = 20.0;

#[derive(Debug, Default)]
pub struct MediumRockRemnantPrefabInitializer;

impl PrefabInitializer for MediumRockRemnantPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::MediumRockRemnant
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let remnant_parameters = context
            .get_parameters()
            .object(GameObjectKey::MediumRockRemnant);
        game_object.add_collider(CircleCollider::new(
            game_object,
            remnant_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component(StaticObstacle::new(game_object));
        game_object.add_component(TimedSelfDestroyer::new(game_object, TIME_TO_LIVE_SECONDS));
        game_object.set_element(ElementType::Rock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::damageable::Damageable;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::physic::collidable::Collidable;
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::prefab::implement::fire::test_support::{
        context_with, detached, has_any,
    };
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::parameters::MapParameterSource;

    #[test]
    fn is_large_solid_rock_rubble_without_combat_behaviour() {
        let context =
            context_with(MapParameterSource::new().with("medium_rock_remnant", "radius", 1.0));
        let remnant = detached(&context, PrefabType::MediumRockRemnant, Vector3::ZERO);

        MediumRockRemnantPrefabInitializer.initialize(&remnant);

        let collider = remnant.get_first_circle_collider().expect("collider");
        assert_eq!(collider.as_circle().expect("circle").get_radius(), 1.0);
        assert!(!collider.is_trigger());
        assert_eq!(collider.get_inv_mass(), 0.0);
        assert!(has_any::<dyn Collidable>(&remnant));
        assert!(has_any::<TimedSelfDestroyer>(&remnant));
        assert!(!has_any::<dyn Mob>(&remnant));
        assert!(!has_any::<dyn Damageable>(&remnant));
        assert!(remnant.get_element().native_has(ElementType::Rock));
    }
}
