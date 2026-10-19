//! Port of `J/game/domain/object/component/effect/statuseffect/BaseStatusEffect.java`.
//!
//! The abstract class becomes the [`BaseStatusEffect`] trait plus [`StatusEffectState`], the
//! fields every subclass shares. A concrete effect embeds the state, implements the trait and lists
//! it in `component_interfaces!`, so `get_components::<dyn BaseStatusEffect>()` finds every
//! subclass the way `getComponents(BaseStatusEffect.class)` does.
//!
//! Java's `protected expire()` is overridden by several subclasses, which call `super.expire()`.
//! Here `expire` is the overridable method and [`BaseStatusEffect::expire_base`] is
//! `super.expire()`; the same split holds for `update` ([`BaseStatusEffect::update_base`]) and
//! `onDestroy` ([`BaseStatusEffect::on_destroy_base`]), which the `Component` impl of each effect
//! forwards to.

use std::cell::Cell;

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;

pub struct StatusEffectState {
    base: ComponentBase,
    initial_duration: Cell<f32>,
    remaining: Cell<f32>,
    key: StatusEffectKey,
    visual_effect: Option<Effect>,
}

impl StatusEffectState {
    /// Both Java constructors: `visual_effect` is `None` for the three-argument one. A visual
    /// effect is added to the owner right away.
    pub fn new(
        owner: &GameObject,
        duration: f32,
        key: StatusEffectKey,
        visual_effect: Option<Effect>,
    ) -> Self {
        if let Some(visual_effect) = visual_effect {
            owner.add_effect(visual_effect);
        }
        Self {
            base: ComponentBase::new(owner),
            initial_duration: Cell::new(duration),
            remaining: Cell::new(duration),
            key,
            visual_effect,
        }
    }

    pub fn base(&self) -> &ComponentBase {
        &self.base
    }

    pub fn initial_duration(&self) -> f32 {
        self.initial_duration.get()
    }

    pub fn get_remaining(&self) -> f32 {
        self.remaining.get()
    }

    pub fn set_remaining(&self, remaining: f32) {
        self.remaining.set(remaining);
    }
}

/// Implement it with `status_effect_accessors!(field)` for the two plumbing methods.
pub trait BaseStatusEffect: Component {
    fn status(&self) -> &StatusEffectState;

    /// `self` as a component, for `removeComponent(this)`.
    fn as_component(&self) -> &dyn Component;

    fn on_attacked(&self, attack_type: ElementType);

    fn get_key(&self) -> StatusEffectKey {
        self.status().key
    }

    fn get_remaining(&self) -> f32 {
        self.status().remaining.get()
    }

    fn reset_duration(&self) {
        let state = self.status();
        state.remaining.set(state.initial_duration.get());
    }

    /// `expire()`. Subclasses that override it end with [`expire_base`](Self::expire_base).
    fn expire(&self) {
        self.expire_base();
    }

    /// `BaseStatusEffect.expire()`
    fn expire_base(&self) {
        let state = self.status();
        let game_object = self.game_object();
        if let Some(visual_effect) = state.visual_effect {
            game_object.remove_effect(visual_effect);
        }
        game_object.remove_component(self.as_component());
    }

    /// `BaseStatusEffect.update()`
    fn update_base(&self) {
        let state = self.status();
        let dt = self.game_context().get_delta_time();
        state.remaining.set(state.remaining.get() - dt);
        if state.remaining.get() <= 0.0 {
            self.expire();
        }
    }

    fn refresh(&self, duration: f32) {
        let state = self.status();
        state.initial_duration.set(duration);
        state.remaining.set(duration);
        self.start();
    }

    fn extend(&self, duration: f32) {
        let state = self.status();
        state.remaining.set(state.remaining.get() + duration);
    }

    /// `BaseStatusEffect.onDestroy()`
    fn on_destroy_base(&self) {
        if let Some(visual_effect) = self.status().visual_effect {
            self.game_object().remove_effect(visual_effect);
        }
    }
}

/// Inside `impl BaseStatusEffect for X`: the two accessors, for a state kept in `$field`.
#[macro_export]
macro_rules! status_effect_accessors {
    ($field:ident) => {
        fn status(
            &self,
        ) -> &$crate::game::domain::object::component::effect::statuseffect::base_status_effect::StatusEffectState
        {
            &self.$field
        }

        fn as_component(&self) -> &dyn $crate::game::domain::object::component::component::Component {
            self
        }
    };
}
