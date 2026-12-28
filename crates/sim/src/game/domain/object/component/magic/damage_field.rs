use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;
use crate::game::dto::frame::gauge_category::GaugeCategory;
use crate::game::dto::frame::gauge_dto::GaugeDto;
use crate::game::util::source_key::SourceKey;

pub struct DamageField {
    base: ComponentBase,
    radius: f32,
    damage_per_hit: i32,
    interval: f64,
    duration: f32,
    slow_percent: f32,
    friendly_fire: bool,
    elapsed: Cell<f64>,
    targets: RefCell<BTreeMap<i32, (Weak<GameObject>, f64)>>,
}

impl DamageField {
    pub fn new(
        object: &GameObject,
        radius: f32,
        damage_per_hit: i32,
        interval: f64,
        duration: f32,
        slow_percent: f32,
        friendly_fire: bool,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(object),
            radius,
            damage_per_hit,
            interval: if interval.is_finite() && interval > 0.0 {
                interval
            } else {
                1.0
            },
            duration,
            slow_percent,
            friendly_fire,
            elapsed: Cell::new(0.0),
            targets: RefCell::new(BTreeMap::new()),
        })
    }

    fn clear_slow(&self, target: &GameObject) {
        if let Some(speed) = target.get_component::<dyn SpeedHolder>() {
            speed
                .get_speed()
                .borrow_mut()
                .remove_multiplier(SourceKey::of(self));
        }
    }

    fn clear_targets(&self) {
        let targets = std::mem::take(&mut *self.targets.borrow_mut());
        for (_, (target, _)) in targets {
            if let Some(target) = target.upgrade() {
                self.clear_slow(&target);
            }
        }
    }
}

impl Drop for DamageField {
    fn drop(&mut self) {
        // discard는 on_destroy를 호출하지 않으므로 컴포넌트 해제 시에도 감속을 정리한다.
        self.clear_targets();
    }
}

impl GaugeComponent for DamageField {
    fn get_gauge(&self) -> GaugeDto {
        GaugeDto {
            value: (self.duration as f64 - self.elapsed.get()).max(0.0) as f32,
            max_value: self.duration,
            category: GaugeCategory::Ttl,
        }
    }
}

impl Component for DamageField {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object()
            .draw_circle(Vector3::ZERO, self.radius, GizmoCategory::AreaOfEffect);
    }

    fn update(&self) {
        let object = self.game_object();
        if self.elapsed.get() >= self.duration as f64 {
            return;
        }
        let dt = (self.game_context().get_delta_time() as f64)
            .min((self.duration as f64 - self.elapsed.get()).max(0.0));
        let mut previous = std::mem::take(&mut *self.targets.borrow_mut());
        let mut current = BTreeMap::new();
        for target in self
            .game_context()
            .overlap_sphere_all_of(&object, self.radius)
        {
            if Rc::ptr_eq(&target, &object)
                || target.is_destroyed()
                || target.is_dying()
                || (!self.friendly_fire && target.get_master() == object.get_master())
            {
                continue;
            }
            let damageables = target.get_components::<dyn Damageable>();
            if damageables.is_empty() {
                continue;
            }
            let remainder = previous
                .remove(&target.get_id())
                .map_or(0.0, |(_, amount)| amount);
            // 대상별로 남은 시간을 보존해 긴 프레임에서도 타격을 빠뜨리지 않는다.
            let elapsed = remainder + dt;
            let hits = (elapsed / self.interval + 1e-7).floor();
            let damage = self.damage_per_hit.saturating_mul(hits as i32);
            if self.slow_percent > 0.0 {
                if let Some(speed) = target.get_component::<dyn SpeedHolder>() {
                    speed
                        .get_speed()
                        .borrow_mut()
                        .set_multiplier(SourceKey::of(self), 1.0 - self.slow_percent);
                }
            }
            current.insert(
                target.get_id(),
                (
                    Rc::downgrade(&target),
                    (elapsed - hits * self.interval).max(0.0),
                ),
            );
            if damage > 0 {
                target.set_status(Status::Damaged);
                let attack = AttackInfo::with_elements(damage, object.element_total())
                    .with_attacker(&object);
                for damageable in damageables {
                    damageable.on_damaged(attack.clone());
                }
            }
        }
        for (_, (target, _)) in previous {
            if let Some(target) = target.upgrade() {
                self.clear_slow(&target);
            }
        }
        *self.targets.borrow_mut() = current;
        self.elapsed.set(self.elapsed.get() + dt);
        if self.elapsed.get() + 0.00000001 >= self.duration as f64 {
            self.clear_targets();
            object.destroy();
        }
    }

    fn on_destroy(&self) {
        self.clear_targets();
    }
    component_interfaces!(GaugeComponent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, RecordingDamageable, TestMob, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    #[test]
    fn ticks_follow_the_interval_and_stop_at_lifetime() {
        for (per_hit, interval, duration, total) in [
            (30, 1.0, 5.0, 150),
            (35, 1.0, 10.0, 350),
            (30, 0.5, 5.0, 300),
            (30, 1.5, 5.0, 90),
        ] {
            let context = context();
            context.set_delta_time(0.05);
            let object = detached(
                &context,
                Master::LeftPlayer,
                PrefabType::RazorGale,
                Vector3::ZERO,
            );
            let victim = detached(
                &context,
                Master::RightPlayer,
                PrefabType::FireSlime,
                Vector3::RIGHT,
            );
            let damageable = RecordingDamageable::new(&victim);
            victim.add_component_immediately(damageable.clone());
            let physics = Rc::new(FixedPhysics::default());
            physics.objects.borrow_mut().push(victim.clone());
            context.set_physics(physics);
            let field = DamageField::new(&object, 2.0, per_hit, interval, duration, 0.0, true);
            for _ in 0..(duration * 20.0) as usize {
                field.update();
            }
            assert_eq!(
                damageable
                    .hits
                    .borrow()
                    .iter()
                    .map(|hit| hit.0.damage)
                    .sum::<i32>(),
                total
            );
            assert_eq!(damageable.hits.borrow().len(), (total / per_hit) as usize);
            assert!(object.is_destroyed());
        }
    }

    #[test]
    fn slow_ends_on_exit_and_preserves_other_speed_modifiers() {
        let context = context();
        context.set_delta_time(0.05);
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::SandStorm,
            Vector3::ZERO,
        );
        let victim = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        let mob = TestMob::new(&victim, 1000, 10.0);
        victim.add_component_immediately(mob.clone());
        let physics = Rc::new(FixedPhysics::default());
        physics.objects.borrow_mut().push(victim.clone());
        context.set_physics(physics.clone());
        let field = DamageField::new(&object, 2.0, 35, 1.0, 10.0, 0.5, false);
        mob.get_speed().borrow_mut().set_modifier_percent(-0.2);
        field.update();
        assert_eq!(mob.get_speed().borrow().total(), 4.0);
        physics.objects.borrow_mut().clear();
        field.update();
        assert_eq!(mob.get_speed().borrow().total(), 8.0);
    }

    #[test]
    fn discard_removes_field_slow_without_removing_other_speed_modifiers() {
        for destroy_first in [false, true] {
            let context = context();
            context.set_delta_time(0.05);
            let object = detached(
                &context,
                Master::LeftPlayer,
                PrefabType::SandStorm,
                Vector3::ZERO,
            );
            let victim = detached(
                &context,
                Master::RightPlayer,
                PrefabType::FireSlime,
                Vector3::RIGHT,
            );
            let mob = TestMob::new(&victim, 1000, 10.0);
            victim.add_component_immediately(mob.clone());
            mob.get_speed().borrow_mut().set_modifier_percent(-0.2);
            mob.get_speed()
                .borrow_mut()
                .set_multiplier(SourceKey::from_raw(123), 0.75);
            let physics = Rc::new(FixedPhysics::default());
            physics.objects.borrow_mut().push(victim.clone());
            context.set_physics(physics);
            object.add_component_immediately(DamageField::new(
                &object, 2.0, 35, 1.0, 10.0, 0.5, false,
            ));

            object.update();
            assert_eq!(mob.get_speed().borrow().total(), 3.0);
            if destroy_first {
                object.destroy();
            }
            object.discard();

            assert!(!victim.is_destroyed());
            assert_eq!(mob.get_speed().borrow().total(), 6.0);
        }
    }
}
