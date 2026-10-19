//! Port of `J/game/domain/object/component/effect/statuseffect/AttackAuraStatusEffect.java`.

use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;
use crate::status_effect_accessors;

pub struct AttackAuraStatusEffect {
    status: StatusEffectState,
    element: ElementType,
}

impl AttackAuraStatusEffect {
    pub fn new(owner: &GameObject, element: ElementType, duration: f32) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(
                owner,
                duration,
                StatusEffectKey::Default,
                Some(Self::to_attack_aura(element)),
            ),
            element,
        })
    }

    pub fn get_element(&self) -> ElementType {
        self.element
    }

    fn to_attack_aura(element: ElementType) -> Effect {
        match element {
            ElementType::Fire => Effect::FireAttackAura,
            ElementType::Water => Effect::WaterAttackAura,
            ElementType::Nature => Effect::NatureAttackAura,
            ElementType::Lightning => Effect::LightningAttackAura,
            ElementType::Rock => Effect::RockAttackAura,
            ElementType::Wind => Effect::WindAttackAura,
            ElementType::None => Effect::None,
        }
    }
}

impl BaseStatusEffect for AttackAuraStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}
}

impl Component for AttackAuraStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn update(&self) {
        self.update_base();
    }

    fn on_destroy(&self) {
        self.on_destroy_base();
    }

    component_interfaces!(BaseStatusEffect);
}
