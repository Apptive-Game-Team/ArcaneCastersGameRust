//! Port of `J/game/domain/object/prefab/implement/misc/VineColonyPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::simple::summon_mob::SummonMob;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct VineColonyPrefabInitializer;

impl PrefabInitializer for VineColonyPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::VineColony
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::VineColony);
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            p.int_value(ParameterKey::Mass),
        ));
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            false,
        ));
        // Speed 0 leaves the colony classified as a building (see the test).
        game_object.add_component_immediately(SummonMob::new(
            game_object,
            p.int_value(ParameterKey::Hp),
            0.0,
            p.int_value(ParameterKey::AttackInterval) as f32,
            p.int_value(ParameterKey::AttackRange) as f32,
            PrefabType::Vine,
        ));
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            p.float_value(ParameterKey::Duration),
        ));
        game_object.set_element(ElementType::Nature);
        game_object.add_component_immediately(CommonEffectReceiver::new(game_object));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::gauge_component::GaugeComponent;
    use crate::game::domain::object::component::mob::detector::target_category::TargetCategory;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::domain::object::prefab::implement::misc::test_support::{
        context_with, first_component, has_component, initialized,
    };
    use crate::game::domain::parameters::MapParameterSource;
    use crate::game::dto::frame::gauge_category::GaugeCategory;
    use crate::game::service::game_context::GameContext;
    use std::rc::Rc;

    fn initialized_vine_colony() -> (Rc<GameContext>, GameObjectRef) {
        let mut source = MapParameterSource::new();
        for (parameter, value) in [
            ("mass", 3.0),
            ("radius", 1.0),
            ("hp", 40.0),
            // DAMAGE stays non-zero even though the initializer no longer reads it: a missing row
            // would fail the test, but a damage wrongly put back into the speed slot would pass
            // the classification test unnoticed if it were 0.
            ("damage", 9.0),
            ("attack_interval", 1.0),
            ("attack_range", 3.0),
            ("duration", 15.0),
        ] {
            source.insert("vine_colony", parameter, value);
        }
        let context = context_with(source);
        let vine_colony = initialized(&context, &VineColonyPrefabInitializer);
        (context, vine_colony)
    }

    #[test]
    fn uses_vine_colony_duration_for_lifetime() {
        let (_context, vine_colony) = initialized_vine_colony();

        let self_destroyer =
            first_component::<TimedSelfDestroyer>(&vine_colony).expect("has a lifetime");
        let gauge = self_destroyer.get_gauge();

        assert_eq!(gauge.max_value, 15.0);
        assert_eq!(gauge.category, GaugeCategory::Ttl);
        assert!(vine_colony.get_element().native_has(ElementType::Nature));
        assert!(has_component::<RigidBody>(&vine_colony));
        assert!(has_component::<SummonMob>(&vine_colony));
        let collider = vine_colony
            .get_first_circle_collider()
            .expect("has a circle collider");
        assert_eq!(collider.as_circle().expect("a circle").get_radius(), 1.0);
    }

    #[test]
    fn classifies_vine_colony_as_building_by_leaving_summon_mob_speed_at_zero() {
        let (_context, vine_colony) = initialized_vine_colony();

        let summon_mob = first_component::<SummonMob>(&vine_colony).expect("has a SummonMob");

        assert_eq!(summon_mob.get_speed().borrow().total(), 0.0);
        assert_eq!(TargetCategory::of(&vine_colony), TargetCategory::Building);
    }
}
