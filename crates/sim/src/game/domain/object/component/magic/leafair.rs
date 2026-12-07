//! Port of `J/game/domain/object/component/magic/Leafair.java`.

use std::rc::{Rc, Weak};

use super::drop::Drop;
use super::mob_damageables;
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob::detector::target_category::TargetCategory;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::component::timed_self_destroyer::TimedLifetime;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::{Master, Status};

pub struct Leafair {
    drop: Drop,
    heal_amount: i32,
    radius: f32,
}

impl Leafair {
    pub fn new(game_object: &GameObject, heal_amount: i32, radius: f32) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            drop: Drop::build(game_object, 0, this.clone()),
            heal_amount,
            radius,
        })
    }

    fn repair(&self, target: &GameObjectRef) -> bool {
        let mut handled = false;
        let mobs = mob_damageables(target);
        if !mobs.is_empty() {
            let heal = AttackInfo::new(-self.heal_amount, ElementType::None);
            for mob in mobs {
                mob.on_damaged(heal.clone());
            }
            handled = true;
        }
        if let Some(lifetime) = target.get_component::<dyn TimedLifetime>() {
            lifetime.timed_self_destroyer().recover();
            handled = true;
        }
        handled
    }
}

impl Mob for Leafair {
    fn mob_base(&self) -> &MobBase {
        &self.drop.mob
    }

    fn on_death(&self) {
        self.drop.on_death();
    }
}

crate::impl_mob_damageable!(Leafair);
crate::impl_mob_traits!(Leafair);

impl Collidable for Leafair {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {
        // Leafair uses overlapSphereAll in update because same-owner collisions are filtered out.
    }
}

impl Component for Leafair {
    fn base(&self) -> &ComponentBase {
        Component::base(&self.drop)
    }

    fn update(&self) {
        self.drop.update_drop();
        let game_object = self.game_object();
        let owner = game_object.get_master();
        if game_object.is_destroyed() || owner == Master::None {
            return;
        }
        for target in self
            .game_context()
            .overlap_sphere_all_of(&game_object, self.radius)
        {
            if target.get_master() == owner
                && !target.is_destroyed()
                && !target.is_dying()
                && !target.has_component::<Drop>()
                && !target.has_component::<Self>()
                && TargetCategory::of(&target) == TargetCategory::Building
                && target
                    .get_component::<dyn Mob>()
                    .is_none_or(|mob| mob.get_speed().borrow().original_stat() == 0.0)
                && self.repair(&target)
            {
                game_object.set_status(Status::Attack);
                game_object.destroy();
                return;
            }
        }
    }

    component_interfaces!(
        Mob,
        Damageable,
        SpeedHolder,
        GaugeComponent,
        PveHealthMob,
        Collidable
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, TestMob, context, detached,
    };
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::util::physics::Physics;

    use crate::game::domain::object::component::test_support::FixedPhysics;

    fn leafair(
        context: &crate::game::service::game_context::GameContext,
    ) -> (GameObjectRef, Rc<Leafair>) {
        let object = detached(
            context,
            Master::LeftPlayer,
            PrefabType::Leafair,
            Vector3::new(3.0, 3.0, 3.0),
        );
        let leafair = Leafair::new(&object, 4, 2.0);
        object.add_component_immediately(leafair.clone());
        (object, leafair)
    }

    #[test]
    fn heals_an_allied_building_in_range_and_is_spent() {
        let context = context();
        context.set_delta_time(0.0);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone() as Rc<dyn Physics>);
        let (object, leafair) = leafair(&context);
        let ally = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RepairTotem,
            Vector3::new(3.0, 3.0, 3.0),
        );
        let ally_mob = TestMob::new(&ally, 10, 0.0);
        ally_mob.on_damaged(AttackInfo::new(6, ElementType::None));
        ally.add_component_immediately(ally_mob.clone());
        let lifetime = TimedSelfDestroyer::new(&ally, 10.0);
        context.set_delta_time(3.0);
        lifetime.update();
        context.set_delta_time(0.0);
        ally.add_component_immediately(lifetime.clone());
        physics.objects.borrow_mut().push(ally.clone());

        leafair.update();

        assert!(object.is_destroyed());
        assert_eq!(object.get_status(), Status::Destroyed);
        assert_eq!(ally_mob.get_hp(), 8);
        assert_eq!(lifetime.get_gauge().value, 10.0);
    }

    #[test]
    fn ignores_enemies_and_allied_units() {
        let context = context();
        context.set_delta_time(0.0);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone() as Rc<dyn Physics>);
        let (object, leafair) = leafair(&context);
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(3.0, 3.0, 3.0),
        );
        let damageable = RecordingDamageable::new(&enemy);
        enemy.add_component_immediately(damageable.clone());
        physics.objects.borrow_mut().push(enemy.clone());
        let ally = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        let ally_mob = TestMob::new(&ally, 10, 1.0);
        Mob::get_speed(ally_mob.as_ref())
            .borrow_mut()
            .set_modifier_percent(-1.0);
        ally_mob.on_damaged(AttackInfo::new(6, ElementType::None));
        ally.add_component_immediately(ally_mob.clone());
        physics.objects.borrow_mut().push(ally);

        leafair.update();

        assert!(damageable.hits.borrow().is_empty());
        assert_eq!(ally_mob.get_hp(), 4);
        assert!(!object.is_destroyed());
    }

    #[test]
    fn ignores_collisions_because_it_works_by_area() {
        let context = context();
        let (object, leafair) = leafair(&context);
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        let damageable = RecordingDamageable::new(&enemy);
        enemy.add_component_immediately(damageable.clone());

        leafair.on_collision_with_enemy(&enemy);

        assert!(damageable.hits.borrow().is_empty());
        assert!(!object.is_destroyed());
    }
}
