//! Port of `J/game/domain/object/component/mob/simple/TimedBehaviorMob.java`.
//!
//! The abstract parent of the simple mobs that act on a fixed interval. A subclass embeds this
//! struct, calls [`TimedBehaviorMob::update`] as `super.update()` and lists
//! `IntervalAttacker` through [`impl_timed_behavior_mob_traits!`].

use std::cell::{Cell, RefCell};
use std::rc::Weak;

use super::behavior::Behavior;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::stat::Stat;
use crate::game::util::interval_timer::IntervalTimer;

pub struct TimedBehaviorMob {
    mob: MobBase,
    attack_interval: RefCell<Stat>,
    behavior: RefCell<Option<Behavior>>,
    timer: Cell<f32>,
    attack_ready: Cell<bool>,
}

impl TimedBehaviorMob {
    pub fn build<T: Mob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        interval: f32,
        behavior: Option<Behavior>,
    ) -> Self {
        let this_mob: Weak<dyn Mob> = this.clone();
        Self {
            mob: MobBase::new(game_object, this_mob, max_hp, speed),
            attack_interval: RefCell::new(Stat::new(interval)),
            behavior: RefCell::new(behavior),
            timer: Cell::new(0.0),
            attack_ready: Cell::new(false),
        }
    }

    pub fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    pub fn get_attack_interval(&self) -> &RefCell<Stat> {
        &self.attack_interval
    }

    pub fn ready_attack(&self) {
        self.attack_ready.set(true);
    }

    /// `setBehavior`.
    pub fn set_behavior(&self, behavior: Option<Behavior>) {
        *self.behavior.borrow_mut() = behavior;
    }

    /// `TimedBehaviorMob.update()`.
    pub fn update(&self) {
        self.mob.update();
        let delta_time = self.mob.component_base().game_context().get_delta_time();
        self.timer.set(self.timer.get() + delta_time);
        let attack_interval = self.attack_interval.borrow().total();
        if self.attack_ready.get() || self.timer.get() >= attack_interval {
            // Java calls behavior.behave() and throws when it is still null.
            let behavior = self
                .behavior
                .borrow()
                .clone()
                .expect("timed behavior mob has no behavior");
            if behavior() {
                self.timer.set(if self.attack_ready.get() {
                    0.0
                } else {
                    IntervalTimer::carry_over(self.timer.get(), attack_interval, delta_time)
                });
                self.attack_ready.set(false);
            }
        }
    }
}

/// Implements `IntervalAttacker` for a `TimedBehaviorMob` subclass whose struct reaches its
/// `TimedBehaviorMob` through `$($path).+` (for example `parent`).
#[macro_export]
macro_rules! impl_timed_behavior_mob_traits {
    ($ty:ty, $($path:ident).+) => {
        impl $crate::game::domain::object::component::interval_attacker::IntervalAttacker for $ty {
            fn get_attack_interval(
                &self,
            ) -> &::std::cell::RefCell<$crate::game::domain::stat::Stat> {
                self.$($path).+.get_attack_interval()
            }
        }
    };
}
