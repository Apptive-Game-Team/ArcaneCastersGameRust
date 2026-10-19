//! Port of `J/game/domain/object/component/mob/statemachine/StateMachineMob.java`.
//!
//! Java's states are inner classes that reach the enclosing mob through the implicit outer
//! `this`. A Rust state holds the mob weakly instead (`Weak<dyn AsBehaviorMob>`, or the concrete
//! subclass type for a subclass's own states), so the mob, which owns its current state, is not a
//! reference cycle.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::game_object::GameObject;

/// `StateMachineMob.State`.
pub trait State: Any {
    fn on_enter(&self);
    fn on_exit(&self);
    fn on_update(&self);
}

/// The fields and concrete methods of the abstract `StateMachineMob`, embedded by every subclass.
pub struct StateMachineMob {
    mob: MobBase,
    current_state: RefCell<Option<Rc<dyn State>>>,
    /// Stands in for a Java subclass that overrides `setState` with an empty body
    /// (`PveBrickGolemMob`): while set, `set_state` ignores every request.
    state_locked: Cell<bool>,
}

impl StateMachineMob {
    pub fn new(game_object: &GameObject, this: Weak<dyn Mob>, max_hp: i32, speed: f32) -> Self {
        Self {
            mob: MobBase::new(game_object, this, max_hp, speed),
            current_state: RefCell::new(None),
            state_locked: Cell::new(false),
        }
    }

    pub fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    /// `setState`. The old state's `onExit` and the new state's `onEnter` may themselves call
    /// `setState` (a move state that finds its target gone drops straight back to idle), so no
    /// borrow is held across either call.
    pub fn set_state(&self, new_state: Rc<dyn State>) {
        if self.state_locked.get() {
            return;
        }
        let old_state = self.current_state.borrow().clone();
        if let Some(old_state) = old_state {
            old_state.on_exit();
        }
        *self.current_state.borrow_mut() = Some(new_state.clone());
        new_state.on_enter();
    }

    /// Makes `set_state` a no-op for good; see `state_locked`.
    pub fn lock_state(&self) {
        self.state_locked.set(true);
    }

    /// `currentState`.
    pub fn current_state(&self) -> Option<Rc<dyn State>> {
        self.current_state.borrow().clone()
    }

    /// `currentState instanceof S`.
    pub fn is_in_state<S: State>(&self) -> bool {
        self.current_state
            .borrow()
            .as_ref()
            .is_some_and(|state| (state.as_ref() as &dyn Any).is::<S>())
    }

    /// `currentState` as the concrete state type, when it is one.
    pub fn current_state_as<S: State>(&self) -> Option<Rc<S>> {
        let state = self.current_state()?;
        (state as Rc<dyn Any>).downcast::<S>().ok()
    }

    /// `StateMachineMob.update()`: `Mob.update()`, then the current state.
    pub fn update(&self) {
        self.mob.update();
        if let Some(state) = self.current_state() {
            state.on_update();
        }
    }

    /// `StateMachineMob.onDestroy()`.
    pub fn on_destroy(&self) {
        if let Some(state) = self.current_state() {
            state.on_exit();
        }
    }
}
