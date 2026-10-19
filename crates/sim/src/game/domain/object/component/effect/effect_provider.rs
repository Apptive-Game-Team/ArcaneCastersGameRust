//! Port of `J/game/domain/object/component/effect/EffectProvider.java`, with
//! `KnockbackEffectProvider.java` folded in as a variant (see `knockback_effect_provider.rs`).

use std::rc::Rc;

use super::effect_application::EffectApplication;
use super::receiver::effect_receiver::EffectReceiver;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::Effect;

pub struct EffectProvider {
    base: ComponentBase,
    pub(crate) effect: Effect,
    // Java's subclass KnockbackEffectProvider. A subclass cannot be found by its parent's
    // concrete type in Rust, and GrassSpread asks `getComponents(EffectProvider.class)`, so the
    // two are one type.
    pub(crate) knockback: bool,
}

impl EffectProvider {
    pub fn new(game_object: &GameObject, effect: Effect) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            effect,
            knockback: false,
        })
    }

    pub(crate) fn new_knockback(game_object: &GameObject, effect: Effect) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            effect,
            knockback: true,
        })
    }

    pub fn get_effect(&self) -> Effect {
        self.effect
    }
}

impl Collidable for EffectProvider {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        if self.knockback {
            self.knockback_on_collision_with_enemy(other_object);
            return;
        }
        if let Some(effect_receiver) = other_object.get_component::<dyn EffectReceiver>() {
            effect_receiver.on_receive_application(&EffectApplication::new(
                self.effect,
                Some(self.game_object()),
            ));
        }
    }
}

impl Component for EffectProvider {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(Collidable);
}
