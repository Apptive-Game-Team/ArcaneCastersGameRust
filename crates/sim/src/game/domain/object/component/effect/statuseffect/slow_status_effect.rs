//! Port of `J/game/domain/object/component/effect/statuseffect/SlowStatusEffect.java`.

use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::game_object::GameObject;
use crate::status_effect_accessors;

pub struct SlowStatusEffect {
    status: StatusEffectState,
    amount: f32,
}

impl SlowStatusEffect {
    pub fn new(owner: &GameObject, duration: f32, amount: f32, key: StatusEffectKey) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(owner, duration, key, None),
            amount,
        })
    }
}

impl BaseStatusEffect for SlowStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}

    fn expire(&self) {
        // every Mob lists SpeedHolder
        if let Some(mob) = self.game_object().get_component::<dyn SpeedHolder>() {
            mob.get_speed().borrow_mut().set_modifier_percent(0.0);
        }
        self.expire_base();
    }
}

impl Component for SlowStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn start(&self) {
        if let Some(mob) = self.game_object().get_component::<dyn SpeedHolder>() {
            mob.get_speed()
                .borrow_mut()
                .set_modifier_percent(-self.amount);
        }
    }

    fn update(&self) {
        self.update_base();
    }

    fn on_destroy(&self) {
        self.on_destroy_base();
    }

    component_interfaces!(BaseStatusEffect);
}
