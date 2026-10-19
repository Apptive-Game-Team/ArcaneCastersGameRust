//! Port of `J/game/domain/object/component/mob/component/SelfAttacker.java`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::game_object::GameObject;
use crate::game::util::interval_timer::IntervalTimer;

pub struct SelfAttacker {
    base: ComponentBase,
    attack_interval: f32,
    attack_info: AttackInfo,
    self_mob: RefCell<Option<Rc<dyn Mob>>>,
    counter: Cell<f32>,
}

impl SelfAttacker {
    pub fn new(game_object: &GameObject, attack_info: AttackInfo, interval: f32) -> Rc<Self> {
        Rc::new(Self::build(game_object, attack_info, interval))
    }

    /// The value itself, for `SelfHealer`, which embeds it.
    pub(crate) fn build(game_object: &GameObject, attack_info: AttackInfo, interval: f32) -> Self {
        Self {
            base: ComponentBase::new(game_object),
            attack_interval: interval,
            attack_info,
            self_mob: RefCell::new(None),
            counter: Cell::new(0.0),
        }
    }

    pub(crate) fn component_base(&self) -> &ComponentBase {
        &self.base
    }

    /// `start()`.
    pub(crate) fn start(&self) {
        *self.self_mob.borrow_mut() = self.game_object().get_component::<dyn Mob>();
    }

    /// `update()`.
    pub(crate) fn update(&self) {
        let delta_time = self.game_context().get_delta_time();
        self.counter.set(self.counter.get() + delta_time);

        if self.counter.get() > self.attack_interval {
            self.counter.set(IntervalTimer::carry_over(
                self.counter.get(),
                self.attack_interval,
                delta_time,
            ));
            // Java throws a NullPointerException when the object has no Mob.
            let self_mob = self
                .self_mob
                .borrow()
                .clone()
                .expect("self attacker has no mob");
            self_mob.on_damaged(self.attack_info.clone());
        }
    }
}

impl Component for SelfAttacker {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        SelfAttacker::start(self);
    }

    fn update(&self) {
        SelfAttacker::update(self);
    }
}
