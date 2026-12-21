//! 동일한 표적을 집중 공격하는 바다뱀.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, AttackState, Behavior, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::mob::statemachine::state_machine_mob::State;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::Status;
use crate::game::util::interval_timer::IntervalTimer;

pub const HYDRO_PUMP_PROJECTILE: &str = "SeaSerpentHydroPump";
pub const HYDRO_PUMP_DURATION: f32 = 0.35;
const BEAM_REFRESH_INTERVAL: f32 = 0.1;

pub struct SeaSerpentMob {
    parent: BehaviorMob,
    damage: i32,
    beam_target: RefCell<Weak<GameObject>>,
    hit_count: Cell<u32>,
    beam_refresh_timer: RefCell<IntervalTimer>,
}

impl SeaSerpentMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let owner = this.clone();
            let behavior: Behavior =
                Rc::new(move |target| owner.upgrade().is_some_and(|mob| mob.attack(target)));
            Self {
                parent: BehaviorMob::build(
                    game_object,
                    this,
                    max_hp,
                    speed,
                    target_mask,
                    attack_interval,
                    attack_range,
                    Some(behavior),
                    true,
                ),
                damage,
                beam_target: RefCell::new(Weak::new()),
                hit_count: Cell::new(0),
                beam_refresh_timer: RefCell::new(IntervalTimer::new()),
            }
        })
    }

    fn reset_beam(&self) {
        self.hit_count.set(0);
        *self.beam_target.borrow_mut() = Weak::new();
        *self.beam_refresh_timer.borrow_mut() = IntervalTimer::new();
    }

    fn stop_beam(&self) {
        let target = self.beam_target.borrow().upgrade();
        if let Some(target) = target {
            let serpent = self.parent.game_object();
            projection::create_projection(
                &serpent.get_game_context(),
                &serpent,
                &target,
                HYDRO_PUMP_PROJECTILE,
                0.0,
            );
        }
        self.reset_beam();
    }

    fn refresh_beam(&self, target: &GameObjectRef) {
        let same_target = self
            .beam_target
            .borrow()
            .upgrade()
            .is_some_and(|previous| Rc::ptr_eq(&previous, target));
        if !same_target {
            self.reset_beam();
            *self.beam_target.borrow_mut() = Rc::downgrade(target);
        }

        // 공격 속도가 느려져도 물줄기를 계속 이어서 그리도록 피해와 다른 주기로 갱신한다.
        let serpent = self.parent.game_object();
        let refreshed = self.beam_refresh_timer.borrow_mut().advance(
            serpent.get_game_context().get_delta_time(),
            BEAM_REFRESH_INTERVAL,
        );
        if !same_target || refreshed > 0 {
            projection::create_projection(
                &serpent.get_game_context(),
                &serpent,
                target,
                HYDRO_PUMP_PROJECTILE,
                HYDRO_PUMP_DURATION,
            );
        }
    }

    fn attack(&self, target: &GameObjectRef) -> bool {
        let Some(receiver) = target.get_component::<dyn Damageable>() else {
            return false;
        };
        let count = self.hit_count.get();
        let damage = self.damage.saturating_mul(1 << (count / 4).min(3));
        self.hit_count.set((count + 1).min(12));
        let serpent = self.parent.game_object();
        receiver.on_damaged(
            AttackInfo::with_elements(damage, serpent.element_total()).with_attacker(&serpent),
        );
        serpent.set_status(Status::Attack);
        true
    }
}

impl AsBehaviorMob for SeaSerpentMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }

    fn try_attack_target(&self, target: &GameObjectRef) -> bool {
        self.refresh_beam(target);
        self.parent.try_attack_target(target)
    }

    fn set_state(&self, next: Rc<dyn State>) {
        // 이동하거나 기절했을 때 남은 누적 피해를 잃는다.
        if !(next.as_ref() as &dyn Any).is::<AttackState>() {
            self.stop_beam();
        }
        self.parent.super_set_state(next);
    }
}

crate::impl_behavior_mob_component!(SeaSerpentMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
    use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;

    #[test]
    fn continuous_damage_increases_every_four_hits_and_resets_on_interruption() {
        let context = context();
        let serpent = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::SeaSerpent,
            Vector3::ZERO,
        );
        let first = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(4.0, 0.0, 0.0),
        );
        let second = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(5.0, 0.0, 0.0),
        );
        for object in [&serpent, &first, &second] {
            object.set_status(Status::Idle);
            object.add_collider(CircleCollider::new(object, 0.25, false));
        }
        let first_hits = RecordingDamageable::new(&first);
        let second_hits = RecordingDamageable::new(&second);
        first.add_component_immediately(first_hits.clone());
        second.add_component_immediately(second_hits.clone());
        let mob = SeaSerpentMob::new(&serpent, 300, 0.55, 3, 5, 0.25, 7.0);

        context.set_delta_time(0.25);
        mob.parent.take_target(first.clone());
        mob.parent.set_attack();
        for _ in 0..17 {
            mob.parent.update();
        }
        let hits: Vec<i32> = first_hits
            .hits
            .borrow()
            .iter()
            .map(|hit| hit.0.damage)
            .collect();
        assert_eq!(
            hits,
            [
                5, 5, 5, 5, 10, 10, 10, 10, 20, 20, 20, 20, 40, 40, 40, 40, 40
            ]
        );
        assert!(second_hits.hits.borrow().is_empty());
        mob.parent.take_target(second.clone());
        mob.parent.update();
        assert_eq!(second_hits.hits.borrow()[0].0.damage, 5);
        for _ in 0..4 {
            mob.parent.update();
        }
        mob.parent.set_idle();
        mob.parent.set_attack();
        mob.parent.update();
        assert_eq!(second_hits.hits.borrow().last().unwrap().0.damage, 5);

        let projections = context.drain_events::<ProjectileDto>();
        assert_eq!(projections.len(), 24);
        assert_eq!(projections[22].duration, 0.0);
        assert_eq!(projections[23].duration, HYDRO_PUMP_DURATION);
        assert_eq!(
            projections[23].start,
            ProjectileTarget::Reference(ReferenceProjectileTarget {
                id: serpent.get_id(),
            }),
        );
        assert_eq!(
            projections[23].end,
            ProjectileTarget::Reference(ReferenceProjectileTarget {
                id: second.get_id(),
            }),
        );
    }

    #[test]
    fn beam_refreshes_between_damage_ticks_and_stops_on_stun() {
        let context = context();
        let serpent = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::SeaSerpent,
            Vector3::ZERO,
        );
        let target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(4.0, 0.0, 0.0),
        );
        for object in [&serpent, &target] {
            object.set_status(Status::Idle);
            object.add_collider(CircleCollider::new(object, 0.25, false));
        }
        let damageable = RecordingDamageable::new(&target);
        target.add_component_immediately(damageable.clone());
        let mob = SeaSerpentMob::new(&serpent, 300, 0.55, 3, 5, 1.0, 7.0);
        context.set_delta_time(0.05);
        mob.parent.take_target(target);
        mob.parent.set_attack();

        for _ in 0..10 {
            mob.parent.update();
        }
        assert_eq!(damageable.hits.borrow().len(), 1);
        let projections = context.drain_events::<ProjectileDto>();
        assert_eq!(projections.len(), 6);
        assert!(
            projections
                .iter()
                .all(|beam| beam.duration == HYDRO_PUMP_DURATION)
        );

        mob.parent.set_stun(1.0);
        let stopped = context.drain_events::<ProjectileDto>();
        assert_eq!(stopped.len(), 1);
        assert_eq!(stopped[0].duration, 0.0);
        mob.parent.update();
        assert!(context.drain_events::<ProjectileDto>().is_empty());
        assert_eq!(damageable.hits.borrow().len(), 1);
    }
}
