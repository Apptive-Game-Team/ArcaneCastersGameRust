//! Port of `J/game/domain/object/component/magic/SeedSpiritVineSummoner.java`.
//!
//! Summons a `PrefabType::Vine` under every allied `PrefabType::SeedSpirit` that comes within
//! `radius` of the building it rides on. The vine itself does the transformation: its
//! `OnStartSeedSpiritEvolver` replaces allied seed spirits inside the vine's radius with
//! `PrefabType::VineSpirit` as soon as the vine is created, and the seed spirit sits at the
//! vine's center, so it is always among them.
//!
//! The check runs every tick rather than on an interval, so a seed spirit walking straight
//! through the edge of the radius is not missed between two checks. A seed spirit that an earlier
//! vine in the same tick already transformed is destroyed by then and is skipped, so a clustered
//! group gets one vine, not one per spirit.

use std::rc::Rc;

use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

pub struct SeedSpiritVineSummoner {
    base: ComponentBase,
    radius: f32,
}

impl SeedSpiritVineSummoner {
    pub fn new(game_object: &GameObject, radius: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            radius: radius.max(0.0),
        })
    }

    pub fn radius(&self) -> f32 {
        self.radius
    }

    fn is_allied_seed_spirit(&self, game_object: &GameObject, target: &GameObject) -> bool {
        !std::ptr::eq(target, game_object)
            && !target.is_destroyed()
            && target.get_type() == PrefabType::SeedSpirit
            && target.get_master() == game_object.get_master()
    }
}

impl Component for SeedSpiritVineSummoner {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let game_object = self.game_object();
        if game_object.is_destroyed() {
            return;
        }

        let context = self.game_context();
        for target in context.overlap_sphere_all_of(&game_object, self.radius) {
            if !self.is_allied_seed_spirit(&game_object, &target) {
                continue;
            }
            GameObject::new(
                game_object.get_master(),
                PrefabType::Vine,
                target.get_position(),
                &context,
            );
            projection::create_projection_from_object(
                &context,
                &game_object,
                target.get_position(),
                "GrassGeneratorBloom",
                0.5,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{FixedPhysics, context, detached};
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../component/magic/SeedSpiritVineSummonerTest.java
    const RADIUS: f32 = 7.0;

    fn set_up(
        targets: &[(PrefabType, Master, Vector3)],
    ) -> (Rc<GameContext>, GameObjectRef, Vec<GameObjectRef>) {
        let context = context();
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let building = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::GrassGenerator,
            Vector3::ZERO,
        );
        let objects: Vec<GameObjectRef> = targets
            .iter()
            .map(|(prefab_type, master, position)| {
                detached(&context, *master, *prefab_type, *position)
            })
            .collect();
        physics.objects.borrow_mut().extend(objects.iter().cloned());
        (context, building, objects)
    }

    fn spawned(context: &GameContext) -> Vec<GameObjectRef> {
        context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
    }

    #[test]
    fn summons_a_vine_owned_by_the_building_at_an_allied_seed_spirit() {
        let (context, building, _objects) = set_up(&[(
            PrefabType::SeedSpirit,
            Master::LeftPlayer,
            Vector3::new(3.0, 0.0, 2.0),
        )]);

        SeedSpiritVineSummoner::new(&building, RADIUS).update();

        let spawned = spawned(&context);
        assert_eq!(spawned.len(), 1);
        let vine = &spawned[0];
        assert_eq!(vine.get_type(), PrefabType::Vine);
        assert_eq!(vine.get_master(), Master::LeftPlayer);
        assert_eq!(vine.get_position().get_x(), 3.0);
        assert_eq!(vine.get_position().get_z(), 2.0);
    }

    #[test]
    fn ignores_enemy_seed_spirits_and_other_units() {
        let (context, building, _objects) = set_up(&[
            (
                PrefabType::SeedSpirit,
                Master::RightPlayer,
                Vector3::new(1.0, 0.0, 0.0),
            ),
            (
                PrefabType::VineSpirit,
                Master::LeftPlayer,
                Vector3::new(2.0, 0.0, 0.0),
            ),
        ]);

        SeedSpiritVineSummoner::new(&building, RADIUS).update();

        assert!(spawned(&context).is_empty());
    }

    #[test]
    fn skips_a_seed_spirit_already_transformed_earlier_in_the_same_tick() {
        let (context, building, objects) = set_up(&[(
            PrefabType::SeedSpirit,
            Master::LeftPlayer,
            Vector3::new(1.0, 0.0, 0.0),
        )]);
        objects[0].destroy();

        SeedSpiritVineSummoner::new(&building, RADIUS).update();

        assert!(spawned(&context).is_empty());
    }
}
