//! Port of `J/game/domain/object/component/effect/statuseffect/InspiredStatusEffect.java`.

use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::interval_attacker::IntervalAttacker;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;
use crate::status_effect_accessors;

const ATTACK_SPEED_BONUS_PERCENT: f32 = 0.5;
const ATTACK_INTERVAL_MODIFIER: f32 =
    -ATTACK_SPEED_BONUS_PERCENT / (1.0 + ATTACK_SPEED_BONUS_PERCENT);

pub struct InspiredStatusEffect {
    status: StatusEffectState,
}

impl InspiredStatusEffect {
    pub fn new(owner: &GameObject, duration: f32, key: StatusEffectKey) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(owner, duration, key, Some(Effect::Inspired)),
        })
    }

    fn apply_attack_speed_modifier(&self, modifier: f32) {
        for attacker in self.game_object().get_components::<dyn IntervalAttacker>() {
            attacker
                .get_attack_interval()
                .borrow_mut()
                .set_modifier_percent(modifier);
        }
    }
}

impl BaseStatusEffect for InspiredStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}

    fn expire(&self) {
        self.apply_attack_speed_modifier(0.0);
        self.expire_base();
    }
}

impl Component for InspiredStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn start(&self) {
        self.apply_attack_speed_modifier(ATTACK_INTERVAL_MODIFIER);
    }

    fn update(&self) {
        self.update_base();
    }

    fn on_destroy(&self) {
        self.on_destroy_base();
    }

    component_interfaces!(BaseStatusEffect);
}
