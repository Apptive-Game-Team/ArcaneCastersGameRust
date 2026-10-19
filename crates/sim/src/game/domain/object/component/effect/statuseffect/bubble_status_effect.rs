//! Port of `J/game/domain/object/component/effect/statuseffect/BubbleStatusEffect.java`.

use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damage_interceptor::DamageInterceptor;
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;
use crate::status_effect_accessors;

pub struct BubbleStatusEffect {
    status: StatusEffectState,
}

impl BubbleStatusEffect {
    pub fn new(owner: &GameObject, duration: f32, key: StatusEffectKey) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(owner, duration, key, Some(Effect::Bubble)),
        })
    }
}

impl DamageInterceptor for BubbleStatusEffect {
    fn before_damage(&self, attack_info: &AttackInfo) -> bool {
        if attack_info.get_damage() <= 0 {
            return false;
        }
        self.expire();
        true
    }
}

impl BaseStatusEffect for BubbleStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}
}

impl Component for BubbleStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn update(&self) {
        self.update_base();
    }

    fn on_destroy(&self) {
        self.on_destroy_base();
    }

    component_interfaces!(BaseStatusEffect, DamageInterceptor);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    // No Java test: the bubble absorbs one damaging hit.
    #[test]
    fn absorbs_one_damaging_hit_and_pops() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let bubble = BubbleStatusEffect::new(&owner, 8.0, StatusEffectKey::BubbleReceive);
        owner.add_component_immediately(bubble.clone());

        assert!(!bubble.before_damage(&AttackInfo::new(0, ElementType::None)));
        assert!(owner.has_effect(Effect::Bubble));
        assert!(bubble.before_damage(&AttackInfo::new(3, ElementType::None)));
        assert!(!owner.has_effect(Effect::Bubble));
        assert_eq!(owner.get_components::<dyn DamageInterceptor>().len(), 1);
    }
}
