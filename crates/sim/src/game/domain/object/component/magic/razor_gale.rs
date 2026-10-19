//! Port of `J/game/domain/object/component/magic/RazorGale.java`.

use std::cell::Cell;
use std::rc::Rc;

use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;
use crate::game::util::interval_timer::IntervalTimer;

pub struct RazorGale {
    base: ComponentBase,
    radius: f32,
    attack_interval: f32,
    attack_info: AttackInfo,
    counter: Cell<f32>,
}

impl RazorGale {
    pub fn new(
        game_object: &GameObject,
        damage: i32,
        radius: f32,
        attack_interval: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            radius,
            attack_interval,
            attack_info: AttackInfo::with_elements(damage, game_object.element_total())
                .with_attacker(game_object),
            counter: Cell::new(0.0),
        })
    }

    fn damage(&self, target: &GameObjectRef) {
        let damageables = target.get_components::<dyn Damageable>();
        if damageables.is_empty() {
            return;
        }
        target.set_status(Status::Damaged);
        for damageable in damageables {
            damageable.on_damaged(self.attack_info.clone());
        }
    }
}

impl Component for RazorGale {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object()
            .draw_circle(Vector3::ZERO, self.radius, GizmoCategory::AreaOfEffect);
    }

    fn update(&self) {
        let delta_time = self.game_context().get_delta_time();
        self.counter.set(self.counter.get() + delta_time);
        if self.counter.get() < self.attack_interval {
            return;
        }
        self.counter.set(IntervalTimer::carry_over(
            self.counter.get(),
            self.attack_interval,
            delta_time,
        ));

        let game_object = self.game_object();
        for target in self
            .game_context()
            .overlap_sphere_all_of(&game_object, self.radius)
        {
            if !Rc::ptr_eq(&target, &game_object) {
                self.damage(&target);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    #[test]
    fn hits_everything_damageable_in_range_once_per_interval_but_not_itself() {
        let context = context();
        context.set_delta_time(0.5);
        let gale_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RazorGale,
            Vector3::ZERO,
        );
        let gale = RazorGale::new(&gale_object, 4, 2.0, 1.0);
        let victim = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        let damageable = RecordingDamageable::new(&victim);
        victim.add_component_immediately(damageable.clone());
        let physics = Rc::new(FixedPhysics::default());
        physics
            .objects
            .borrow_mut()
            .extend([gale_object.clone(), victim.clone()]);
        context.set_physics(physics);

        gale.update();
        assert!(damageable.hits.borrow().is_empty());
        gale.update();

        assert_eq!(damageable.hits.borrow().len(), 1);
        assert_eq!(damageable.hits.borrow()[0].0.damage, 4);
    }
}
