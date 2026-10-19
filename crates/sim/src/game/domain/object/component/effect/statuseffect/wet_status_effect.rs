//! Port of `J/game/domain/object/component/effect/statuseffect/WetStatusEffect.java`.

use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use super::burn_status_effect::BurnStatusEffect;
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;
use crate::game::util::source_key::SourceKey;
use crate::status_effect_accessors;

pub struct WetStatusEffect {
    status: StatusEffectState,
}

impl WetStatusEffect {
    pub fn new(owner: &GameObject, duration: f32, key: StatusEffectKey) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(owner, duration, key, Some(Effect::Wet)),
        })
    }
}

impl BaseStatusEffect for WetStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}

    fn expire(&self) {
        self.game_object()
            .remove_temp_element(ElementType::Water, SourceKey::of(self));
        self.expire_base();
    }
}

impl Component for WetStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn start(&self) {
        let game_object = self.game_object();
        game_object.add_temp_element(ElementType::Water, SourceKey::of(self));
        if let Some(burn) = game_object.get_component::<BurnStatusEffect>() {
            burn.expire();
            self.expire();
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
