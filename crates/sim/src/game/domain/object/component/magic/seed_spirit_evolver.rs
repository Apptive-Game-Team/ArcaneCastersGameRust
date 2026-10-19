//! Port of `J/game/domain/object/component/magic/SeedSpiritEvolver.java`.

use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::dto::Master;

pub struct SeedSpiritEvolver;

impl SeedSpiritEvolver {
    /// Replaces every allied `SeedSpirit` within `radius` of `source` with an `evolved_prefab_type`
    /// at the same spot, and returns how many it replaced.
    pub fn evolve_allied_seed_spirits(
        source: &GameObject,
        radius: f32,
        evolved_prefab_type: PrefabType,
    ) -> i32 {
        let owner = source.get_master();
        let context = source.get_game_context();
        let mut evolved_count = 0;
        for target in context.overlap_sphere_all_of(source, radius) {
            if !Self::can_evolve(source, &target, owner) {
                continue;
            }
            let target_position = target.get_position();
            let target_master = target.get_master();
            target.destroy();
            GameObject::new(
                target_master,
                evolved_prefab_type,
                target_position,
                &context,
            );
            evolved_count += 1;
        }
        evolved_count
    }

    fn can_evolve(source: &GameObject, target: &GameObject, owner: Master) -> bool {
        if std::ptr::eq(source, target) || target.is_destroyed() {
            return false;
        }
        if owner != Master::None && target.get_master() != owner {
            return false;
        }
        target.get_type() == PrefabType::SeedSpirit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{FixedPhysics, context, detached};
    use crate::game::domain::object::vector3::Vector3;
    use std::rc::Rc;

    #[test]
    fn evolves_only_allied_seed_spirits_in_range_into_the_new_prefab_at_the_same_spot() {
        let context = context();
        let source = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Overgrowth,
            Vector3::ZERO,
        );
        let ally = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::SeedSpirit,
            Vector3::new(1.0, 0.0, 2.0),
        );
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::SeedSpirit,
            Vector3::new(2.0, 0.0, 2.0),
        );
        let other_type = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::new(3.0, 0.0, 2.0),
        );
        let physics = Rc::new(FixedPhysics::default());
        physics.objects.borrow_mut().extend([
            source.clone(),
            ally.clone(),
            enemy.clone(),
            other_type.clone(),
        ]);
        context.set_physics(physics);

        let count =
            SeedSpiritEvolver::evolve_allied_seed_spirits(&source, 3.0, PrefabType::TreeGolem);

        assert_eq!(count, 1);
        assert!(ally.is_destroyed());
        assert!(!enemy.is_destroyed() && !other_type.is_destroyed() && !source.is_destroyed());
        let created = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].get_type(), PrefabType::TreeGolem);
        assert_eq!(created[0].get_master(), Master::LeftPlayer);
        assert_eq!(created[0].get_position(), Vector3::new(1.0, 0.0, 2.0));
    }

    #[test]
    fn a_neutral_source_evolves_seed_spirits_of_either_side() {
        let context = context();
        let source = detached(
            &context,
            Master::None,
            PrefabType::Overgrowth,
            Vector3::ZERO,
        );
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::SeedSpirit,
            Vector3::RIGHT,
        );
        let physics = Rc::new(FixedPhysics::default());
        physics.objects.borrow_mut().push(enemy.clone());
        context.set_physics(physics);

        assert_eq!(
            SeedSpiritEvolver::evolve_allied_seed_spirits(&source, 3.0, PrefabType::TreeGolem),
            1
        );
    }
}
