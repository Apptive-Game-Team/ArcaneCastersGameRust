//! Port of `J/game/domain/object/prefab/implement/subprefab/FireworkShellPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::on_start_attacker::OnStartAttacker;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct FireworkShellPrefabInitializer;

impl PrefabInitializer for FireworkShellPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FireworkShell
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context
            .get_parameters()
            .object(GameObjectKey::FireworkShell);
        // firework_shell.radius doubles as both the collider size and the OnStartAttacker blast
        // range below. It must stay equal to firework_tower.attack_range (checked by the
        // database migration) or the client indicator will advertise a blast area that does not
        // match this explosion.
        let radius = parameters.float_value(ParameterKey::Radius);
        game_object.add_collider(CircleCollider::new(game_object, radius, true));
        game_object.set_element(ElementType::Fire);
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            parameters.float_value(ParameterKey::Duration),
        ));
        game_object.add_component(OnStartAttacker::new(
            game_object,
            radius,
            parameters.int_value(ParameterKey::Damage),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::component::Component;
    use crate::game::domain::object::component::gauge_component::GaugeComponent;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::on_start_attacker::OnStartAttacker;
    use crate::game::domain::object::component::test_support::{context_with_parameters, detached};
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::{Master, Status};

    // J/.../prefab/implement/subprefab/FireworkShellPrefabInitializerTest.java
    #[test]
    fn advertises_firework_shell_prefab_type() {
        assert_eq!(
            FireworkShellPrefabInitializer.prefab_type(),
            PrefabType::FireworkShell
        );
    }

    #[test]
    fn wires_radius_duration_and_element_from_parameters() {
        let context = context_with_parameters(&[
            ("firework_shell", "radius", 2.5),
            ("firework_shell", "damage", 40.0),
            ("firework_shell", "duration", 1.5),
        ]);
        let shell = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireworkShell,
            Vector3::ZERO,
        );

        FireworkShellPrefabInitializer.initialize(&shell);

        let collider = shell.get_first_circle_collider().expect("circle collider");
        assert_eq!(collider.as_circle().unwrap().get_radius(), 2.5);
        assert!(collider.is_trigger());

        let destroyers = shell.get_components_to_add_of::<TimedSelfDestroyer>();
        assert_eq!(destroyers.len(), 1);
        assert_eq!(destroyers[0].get_gauge().max_value, 1.5);

        assert!(shell.get_element().has(ElementType::Fire));
        assert_eq!(shell.get_components_to_add_of::<OnStartAttacker>().len(), 1);
    }

    #[test]
    fn on_start_attacker_uses_the_same_radius_as_the_collider_to_damage_enemies_in_range() {
        let context = context_with_parameters(&[
            ("firework_shell", "radius", 2.0),
            ("firework_shell", "damage", 40.0),
            ("firework_shell", "duration", 1.5),
        ]);
        let shell = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireworkShell,
            Vector3::new(0.0, 0.0, 0.0),
        );
        FireworkShellPrefabInitializer.initialize(&shell);

        let enemy_in_range = detached(
            &context,
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(1.0, 0.0, 0.0),
        );
        let enemy_mob = DummyMob::new(&enemy_in_range, 100);
        enemy_in_range.add_component_immediately(enemy_mob.clone());
        enemy_in_range.set_status(Status::Idle);

        let session_data = context.get_game_session_data();
        session_data.push_game_object(shell.clone());
        session_data.push_game_object(enemy_in_range.clone());

        shell.get_components_to_add_of::<OnStartAttacker>()[0].start();

        assert_eq!(enemy_mob.get_hp(), 60);
    }
}
