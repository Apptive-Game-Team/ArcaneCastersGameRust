//! Port of `J/game/domain/object/component/build/RepairAura.java`.

use std::rc::Rc;

use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob_status_hooks::{PlayerHealth, SpeedHolder};
use crate::game::domain::object::component::timed_self_destroyer::TimedLifetime;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

/// Stops the lifetime of nearby allied buildings: every tick it calls
/// [`freeze`](crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer::freeze)
/// on every allied target in range whose category is `Building`, so that building's next tick does
/// not age it. Units and players are left alone, and so is everything that falls through to
/// `Unknown`: a spell effect such as an elemental field carries a lifetime but neither a Mob nor a
/// Damageable, and freezing one would leave it burning forever. It also skips any target carrying
/// a `RepairAura` of its own, so two repair totems in range of each other do not hold one another
/// alive. It does not rewind elapsed time, it does not heal, and it never touches its own
/// lifetime.
pub struct RepairAura {
    base: ComponentBase,
    radius: f32,
}

/// `TargetCategory`, from `mob/detector/TargetCategory.java`. It is private here until the mob
/// track ports the enum; replace this copy with theirs then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetCategory {
    Unit,
    Building,
    Player,
    Unknown,
}

impl TargetCategory {
    fn of(target: &GameObject) -> Self {
        if target.has_component::<dyn PlayerHealth>() {
            return Self::Player;
        }

        // getComponent(Mob.class): every Mob lists SpeedHolder, so the speed comes from the same
        // component
        if target.has_component::<dyn Mob>() {
            return match target.get_component::<dyn SpeedHolder>() {
                Some(mob) if mob.get_speed().borrow().total() > 0.0 => Self::Unit,
                _ => Self::Building,
            };
        }

        if target.has_component::<dyn Damageable>() {
            return Self::Building;
        }

        Self::Unknown
    }
}

impl RepairAura {
    pub fn new(game_object: &GameObject, radius: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            radius,
        })
    }

    fn can_repair(&self, target: &GameObjectRef) -> bool {
        let game_object = self.game_object();
        if Rc::ptr_eq(target, &game_object) {
            return false;
        }
        if target.get_master() != game_object.get_master() {
            return false;
        }
        if !target.has_component::<dyn TimedLifetime>() {
            return false;
        }
        if TargetCategory::of(target) != TargetCategory::Building {
            return false;
        }
        !target.has_component::<RepairAura>()
    }
}

impl Component for RepairAura {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object()
            .draw_circle(Vector3::ZERO, self.radius, GizmoCategory::AreaOfEffect);
    }

    fn update(&self) {
        let game_object = self.game_object();
        if game_object.get_master() == Master::None {
            return;
        }

        for target in self
            .game_context()
            .overlap_sphere_all_of(&game_object, self.radius)
        {
            if self.can_repair(&target) {
                if let Some(lifetime) = target.get_component::<dyn TimedLifetime>() {
                    lifetime.timed_self_destroyer().freeze();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::damageable::Damageable;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, RecordingDamageable, TestMob, context, detached,
    };
    use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../component/build/RepairAuraTest.java
    struct Fixture {
        context: Rc<GameContext>,
        physics: Rc<FixedPhysics>,
        totem: GameObjectRef,
        aura: Rc<RepairAura>,
    }

    fn fixture(master: Master) -> Fixture {
        let context = context();
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let totem = detached(&context, master, PrefabType::DragonFlame, Vector3::ZERO);
        let aura = RepairAura::new(&totem, 5.0);
        Fixture {
            context,
            physics,
            totem,
            aura,
        }
    }

    /// An ally with a lifetime, a Mob of the given speed, which `TargetCategory::of` reads as a
    /// building at speed 0 and as a unit above it.
    fn ally(
        fixture: &Fixture,
        master: Master,
        speed: Option<f32>,
    ) -> (GameObjectRef, Rc<TimedSelfDestroyer>) {
        let target = detached(
            &fixture.context,
            master,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let lifetime = TimedSelfDestroyer::new(&target, 100.0);
        target.add_component_immediately(lifetime.clone());
        if let Some(speed) = speed {
            target.add_component_immediately(TestMob::new(&target, 10, speed));
        }
        (target, lifetime)
    }

    fn is_frozen(lifetime: &TimedSelfDestroyer) -> bool {
        lifetime.frozen.get()
    }

    #[test]
    fn freezes_the_lifetime_of_allied_targets_in_range() {
        let fixture = fixture(Master::LeftPlayer);
        let (target, lifetime) = ally(&fixture, Master::LeftPlayer, Some(0.0));
        fixture.physics.objects.borrow_mut().push(target);
        fixture.aura.update();
        assert!(is_frozen(&lifetime));
    }

    #[test]
    fn freezes_every_tick_so_the_hold_lasts_while_the_target_stays_in_range() {
        let fixture = fixture(Master::LeftPlayer);
        fixture.context.set_delta_time(1.0);
        let (target, lifetime) = ally(&fixture, Master::LeftPlayer, Some(0.0));
        fixture.physics.objects.borrow_mut().push(target);
        for _ in 0..3 {
            fixture.aura.update();
            lifetime.update();
        }
        assert_eq!(lifetime.elapsed_time.get(), 0.0);
    }

    #[test]
    fn never_rewinds_elapsed_time() {
        let fixture = fixture(Master::LeftPlayer);
        fixture.context.set_delta_time(1.0);
        let (target, lifetime) = ally(&fixture, Master::LeftPlayer, Some(0.0));
        fixture.physics.objects.borrow_mut().push(target);
        lifetime.update();
        fixture.aura.update();
        lifetime.update();
        assert_eq!(lifetime.elapsed_time.get(), 1.0);
    }

    #[test]
    fn ignores_enemy_targets_even_with_a_lifetime() {
        let fixture = fixture(Master::LeftPlayer);
        let (target, lifetime) = ally(&fixture, Master::RightPlayer, Some(0.0));
        fixture.physics.objects.borrow_mut().push(target);
        fixture.aura.update();
        assert!(!is_frozen(&lifetime));
    }

    #[test]
    fn never_freezes_its_own_lifetime_even_if_it_overlaps_itself() {
        let fixture = fixture(Master::LeftPlayer);
        let own = TimedSelfDestroyer::new(&fixture.totem, 100.0);
        fixture.totem.add_component_immediately(own.clone());
        // overlapSphereAll can include the totem itself among the results
        fixture
            .physics
            .objects
            .borrow_mut()
            .push(fixture.totem.clone());
        fixture.aura.update();
        assert!(!is_frozen(&own));
    }

    #[test]
    fn does_nothing_for_a_target_with_no_lifetime() {
        let fixture = fixture(Master::LeftPlayer);
        let target = detached(
            &fixture.context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        fixture.physics.objects.borrow_mut().push(target);
        fixture.aura.update();
    }

    #[test]
    fn does_nothing_while_it_has_no_master() {
        let fixture = fixture(Master::None);
        let (target, lifetime) = ally(&fixture, Master::None, Some(0.0));
        fixture.physics.objects.borrow_mut().push(target);
        fixture.aura.update();
        assert_eq!(fixture.physics.sphere_queries.get(), 0);
        assert!(!is_frozen(&lifetime));
    }

    #[test]
    fn ignores_allied_non_building_targets_with_no_mob_or_damageable() {
        // TargetCategory.of() falls back to UNKNOWN when the target has neither a Mob nor a
        // Damageable component, which is what an elemental field or a spell effect looks like
        // even though it carries a lifetime.
        let fixture = fixture(Master::LeftPlayer);
        let (field, lifetime) = ally(&fixture, Master::LeftPlayer, None);
        fixture.physics.objects.borrow_mut().push(field);
        fixture.aura.update();
        assert!(!is_frozen(&lifetime));
    }

    #[test]
    fn a_damageable_without_a_mob_counts_as_a_building() {
        let fixture = fixture(Master::LeftPlayer);
        let (target, lifetime) = ally(&fixture, Master::LeftPlayer, None);
        target.add_component_immediately(RecordingDamageable::new(&target));
        assert!(target.has_component::<dyn Damageable>());
        fixture.physics.objects.borrow_mut().push(target);
        fixture.aura.update();
        assert!(is_frozen(&lifetime));
    }

    #[test]
    fn ignores_allied_units_with_positive_speed() {
        // a Mob whose speed is above 0 is a UNIT (a tadpole, say), which repair_totem must not freeze
        let fixture = fixture(Master::LeftPlayer);
        let (unit, lifetime) = ally(&fixture, Master::LeftPlayer, Some(1.0));
        fixture.physics.objects.borrow_mut().push(unit);
        fixture.aura.update();
        assert!(!is_frozen(&lifetime));
    }

    #[test]
    fn ignores_another_repair_totem_even_though_it_is_an_allied_building() {
        let fixture = fixture(Master::LeftPlayer);
        let (other_totem, lifetime) = ally(&fixture, Master::LeftPlayer, Some(0.0));
        other_totem.add_component_immediately(RepairAura::new(&other_totem, 5.0));
        fixture.physics.objects.borrow_mut().push(other_totem);
        fixture.aura.update();
        assert!(!is_frozen(&lifetime));
    }
}
