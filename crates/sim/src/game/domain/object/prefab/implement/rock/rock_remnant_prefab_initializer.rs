//! Port of `J/game/domain/object/prefab/implement/rock/RockRemnantPrefabInitializer.java`.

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
pub struct RockRemnantPrefabInitializer;

impl PrefabInitializer for RockRemnantPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::RockRemnant
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        // Shares the MiniRock footprint; a dedicated parameter row would need a data migration.
        let context = game_object.get_game_context();
        let remnant_parameters = context.get_parameters().object(GameObjectKey::MiniRock);
        game_object.add_collider(CircleCollider::new(
            game_object,
            remnant_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.add_component_immediately(StaticObstacle::new(game_object));
        game_object
            .add_component_immediately(TimedSelfDestroyer::new(game_object, TIME_TO_LIVE_SECONDS));
        game_object.set_element(ElementType::Rock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::damageable::Damageable;
    use crate::game::domain::object::component::effect::rock_death_remnant::RockDeathRemnant;
    use crate::game::domain::object::component::gauge_component::GaugeComponent;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::physic::collidable::Collidable;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::prefab::implement::fire::test_support::has_any;
    use crate::game::domain::object::prefab::implement::fire::test_support::{
        context_with, detached,
    };
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::parameters::MapParameterSource;
    use crate::game::dto::frame::gauge_category::GaugeCategory;
    use crate::game::service::game_context::GameContext;
    use std::rc::Rc;

    const REMNANT_RADIUS: f32 = 0.75;

    /// The object holds its context weakly, so the context is returned to keep it alive.
    fn initialized_remnant() -> (Rc<GameContext>, GameObjectRef) {
        let source = MapParameterSource::new().with("mini_rock", "radius", REMNANT_RADIUS as f64);
        let context = context_with(source);
        let remnant = detached(&context, PrefabType::RockRemnant, Vector3::ZERO);
        RockRemnantPrefabInitializer.initialize(&remnant);
        (context, remnant)
    }

    #[test]
    fn advertises_rock_remnant_prefab_type() {
        assert_eq!(
            RockRemnantPrefabInitializer.prefab_type(),
            PrefabType::RockRemnant
        );
    }

    #[test]
    fn blocks_path_with_immovable_solid_collider() {
        let (_context, remnant) = initialized_remnant();

        let collider = remnant.get_first_circle_collider().expect("collider");
        assert_eq!(
            collider.as_circle().expect("circle").get_radius(),
            REMNANT_RADIUS
        );
        assert!(!collider.is_trigger());
        assert_eq!(collider.get_inv_mass(), 0.0);
        assert!(!has_any::<RigidBody>(&remnant));
        assert!(has_any::<dyn Collidable>(&remnant));
    }

    #[test]
    fn has_no_combat_behaviour() {
        let (_context, remnant) = initialized_remnant();

        assert!(!has_any::<dyn Mob>(&remnant));
        assert!(!has_any::<dyn Damageable>(&remnant));
        assert!(remnant.get_element().native_has(ElementType::Rock));
    }

    #[test]
    fn expires_after_twenty_seconds() {
        let (_context, remnant) = initialized_remnant();

        let self_destroyer = remnant
            .get_component::<TimedSelfDestroyer>()
            .expect("self destroyer");
        let gauge = self_destroyer.get_gauge();
        assert_eq!(gauge.max_value, 20.0);
        assert_eq!(gauge.category, GaugeCategory::Ttl);
    }

    #[test]
    fn does_not_spawn_another_remnant() {
        let (_context, remnant) = initialized_remnant();

        assert!(!has_any::<RockDeathRemnant>(&remnant));
    }
}
