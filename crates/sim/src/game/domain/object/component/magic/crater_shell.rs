//! Port of `J/game/domain/object/component/magic/CraterShell.java`.
//!
//! Independent, non-homing shell: the damage query runs at the copied landing point on arrival.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::can_attack;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;

const ARC_HEIGHT: f32 = 2.5;

pub struct CraterShell {
    base: ComponentBase,
    speed: f32,
    blast_radius: f32,
    origin: Cell<Vector3>,
    impact: Cell<Option<Vector3>>,
    attack: RefCell<Option<AttackInfo>>,
    duration: Cell<f32>,
    elapsed: Cell<f32>,
    spent: Cell<bool>,
}

impl CraterShell {
    pub fn new(game_object: &GameObject, speed: f32, blast_radius: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            speed,
            blast_radius,
            origin: Cell::new(Vector3::ZERO),
            impact: Cell::new(None),
            attack: RefCell::new(None),
            duration: Cell::new(0.0),
            elapsed: Cell::new(0.0),
            spent: Cell::new(false),
        })
    }

    pub fn launch(&self, target: Vector3, damage: i32, shooter: &GameObject) {
        let origin = self.game_object().get_position();
        let impact = Vector3::new(target.get_x(), 0.0, target.get_z());
        self.origin.set(origin);
        self.impact.set(Some(impact));
        self.duration
            .set(0.1f32.max(origin.grounded().distance(impact) as f32 / 0.1f32.max(self.speed)));
        *self.attack.borrow_mut() =
            Some(AttackInfo::with_elements(damage, shooter.element_total()).with_attacker(shooter));
    }
}

impl Component for CraterShell {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let Some(impact) = self.impact.get() else {
            return;
        };
        if self.spent.get() {
            return;
        }
        let context = self.game_context();
        let game_object = self.game_object();
        self.elapsed
            .set(self.elapsed.get() + context.get_delta_time());
        let progress = (self.elapsed.get() / self.duration.get()).clamp(0.0, 1.0);
        let position = Vector3::lerp(self.origin.get(), impact, progress);
        game_object.set_position(Vector3::new(
            position.get_x(),
            position.get_y() + 4.0 * ARC_HEIGHT * progress * (1.0 - progress),
            position.get_z(),
        ));
        if progress < 1.0 {
            return;
        }
        self.spent.set(true);
        let attack = self.attack.borrow().clone();
        for enemy in context.overlap_sphere_all_of(&game_object, self.blast_radius) {
            if !enemy.is_active()
                || enemy.is_dying()
                || !can_attack(&game_object, &enemy)
                || (TargetMask::of(&enemy) & TargetMask::Ground.bit()) == 0
            {
                continue;
            }
            for damageable in enemy.get_components::<dyn Damageable>() {
                if let Some(attack) = &attack {
                    damageable.on_damaged(attack.clone());
                }
            }
        }
        GameObject::new(
            game_object.get_master(),
            PrefabType::CraterExplosion,
            impact,
            &context,
        );
        game_object.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::test_support::{FixedPhysics, context, detached};
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

    // J/.../component/magic/CraterShellTest.java

    fn object(context: &GameContext, master: Master, position: Vector3) -> GameObjectRef {
        let object = detached(context, master, PrefabType::MiniRock, position);
        object.set_status(Status::Idle);
        object
    }

    fn add_mob(object: &GameObjectRef) -> Rc<DummyMob> {
        let mob = DummyMob::new(object, 100);
        object.add_component_immediately(mob.clone());
        mob
    }

    fn explosions(context: &GameContext) -> usize {
        context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .iter()
            .filter(|created| created.get_type() == PrefabType::CraterExplosion)
            .count()
    }

    #[test]
    fn waits_for_landing_then_hits_only_ground_enemies_once_even_after_shooter_dies() {
        let context = context();
        context.set_delta_time(0.25);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let shooter = object(&context, Master::LeftPlayer, Vector3::ZERO);
        shooter.set_elements([ElementType::Fire, ElementType::Rock]);
        let shell = object(&context, Master::LeftPlayer, Vector3::ZERO);
        let enemy = object(&context, Master::RightPlayer, Vector3::new(6.0, 0.0, 0.0));
        let victim = add_mob(&enemy);
        let ally = object(&context, Master::LeftPlayer, Vector3::new(6.0, 0.0, 0.0));
        let friend = add_mob(&ally);
        let air = object(&context, Master::RightPlayer, Vector3::new(6.0, 2.0, 0.0));
        let flier = add_mob(&air);
        let dead = object(&context, Master::RightPlayer, Vector3::new(6.0, 0.0, 0.0));
        let corpse = add_mob(&dead);
        dead.destroy();
        physics.objects.borrow_mut().extend([
            enemy.clone(),
            ally.clone(),
            air.clone(),
            dead.clone(),
        ]);
        let flight = CraterShell::new(&shell, 6.0, 1.4);
        // Rust's Vector3 is Copy, so launch cannot retain the caller's aim vector.
        flight.launch(Vector3::new(6.0, 0.0, 0.0), 40, &shooter);
        shooter.destroy();

        flight.update();
        flight.update();
        flight.update();
        assert_eq!(victim.get_hp(), 100);
        assert!(shell.get_position().get_y() > 0.0);
        flight.update();
        flight.update();

        assert_eq!(shell.get_position().get_x(), 6.0);
        assert_eq!(shell.get_position().get_y(), 0.0);
        assert_eq!(victim.get_hp(), 60);
        assert_eq!(friend.get_hp(), 100);
        assert_eq!(flier.get_hp(), 100);
        assert_eq!(corpse.get_hp(), 100);
        assert!(shell.is_destroyed());
        assert_eq!(physics.sphere_queries.get(), 1);
        assert_eq!(explosions(&context), 1);
    }

    #[test]
    fn zero_distance_shot_still_has_finite_flight_and_single_impact() {
        let context = context();
        context.set_delta_time(0.05);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let shooter = object(&context, Master::LeftPlayer, Vector3::ZERO);
        let shell = object(&context, Master::LeftPlayer, Vector3::ZERO);
        let flight = CraterShell::new(&shell, 6.0, 1.0);
        flight.launch(Vector3::ZERO, 40, &shooter);

        flight.update();
        assert!(!shell.is_destroyed());
        flight.update();
        flight.update();
        assert!(shell.is_destroyed());
        assert_eq!(physics.sphere_queries.get(), 1);
    }
}
