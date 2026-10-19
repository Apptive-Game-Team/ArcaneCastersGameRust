//! Port of `J/game/domain/object/component/effect/statuseffect/BurnStatusEffect.java`.

use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use super::wet_status_effect::WetStatusEffect;
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;
use crate::status_effect_accessors;

pub struct BurnStatusEffect {
    status: StatusEffectState,
}

impl BurnStatusEffect {
    pub fn new(owner: &GameObject, duration: f32, key: StatusEffectKey) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(owner, duration, key, Some(Effect::Burn)),
        })
    }
}

impl BaseStatusEffect for BurnStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}
}

impl Component for BurnStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn start(&self) {
        if let Some(wet) = self.game_object().get_component::<WetStatusEffect>() {
            wet.expire();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    // No Java test: wet and burn cancel each other, and the wet water element goes with them.
    #[test]
    fn wet_and_burn_cancel_each_other() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let wet = WetStatusEffect::new(&owner, 5.0, StatusEffectKey::WetReceive);
        owner.add_component_immediately(wet.clone());
        wet.start();
        assert!(owner.get_element().has(ElementType::Water));

        let burn = BurnStatusEffect::new(&owner, 5.0, StatusEffectKey::BurnReceive);
        owner.add_component_immediately(burn.clone());
        burn.start();

        assert!(!owner.get_element().has(ElementType::Water));
        assert!(!owner.has_effect(Effect::Wet));
        assert!(!owner.has_effect(Effect::Burn));
        owner.flush_components();
        assert!(owner.get_all_components().is_empty());
    }

    #[test]
    fn a_status_effect_expires_when_its_duration_runs_out() {
        let context = context();
        context.set_delta_time(0.5);
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let burn = BurnStatusEffect::new(&owner, 1.0, StatusEffectKey::BurnReceive);
        owner.add_component_immediately(burn.clone());
        burn.update();
        assert_eq!(burn.get_remaining(), 0.5);
        assert!(owner.has_effect(Effect::Burn));
        burn.update();
        assert!(!owner.has_effect(Effect::Burn));
        owner.flush_components();
        assert!(!owner.has_component::<BurnStatusEffect>());
    }
}
