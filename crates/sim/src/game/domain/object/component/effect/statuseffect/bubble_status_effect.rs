//! Port of `J/game/domain/object/component/effect/statuseffect/BubbleStatusEffect.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damage_interceptor::DamageInterceptor;
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;
use crate::game::dto::frame::game_event_dto::GameEventDto;
use crate::game::dto::frame::{gauge_category::GaugeCategory, gauge_dto::GaugeDto};
use crate::status_effect_accessors;

pub struct BubbleStatusEffect {
    status: StatusEffectState,
    layers: Cell<u8>,
}

impl BubbleStatusEffect {
    const MAX_LAYERS: u8 = 3;

    // A generator can fire before a previous application or removal has been flushed.
    fn active_on(owner: &GameObject) -> Option<Rc<Self>> {
        owner
            .get_component::<Self>()
            .filter(|bubble| bubble.layers.get() > 0)
            .or_else(|| {
                owner
                    .get_components_to_add_of::<Self>()
                    .into_iter()
                    .find(|bubble| bubble.layers.get() > 0)
            })
    }

    pub fn is_full(owner: &GameObject) -> bool {
        Self::active_on(owner).is_some_and(|bubble| bubble.layers.get() == Self::MAX_LAYERS)
    }

    pub fn grant(owner: &GameObject, duration: f32) {
        if let Some(bubble) = Self::active_on(owner) {
            if bubble.layers.get() < Self::MAX_LAYERS {
                bubble.layers.set(bubble.layers.get() + 1);
                bubble.refresh(duration);
                owner.apply_update();
            }
        } else {
            owner.add_component(Self::new(owner, duration, StatusEffectKey::BubbleReceive));
        }
    }

    pub fn new(owner: &GameObject, duration: f32, key: StatusEffectKey) -> Rc<Self> {
        Rc::new(Self {
            layers: Cell::new(1),
            status: StatusEffectState::new(owner, duration, key, Some(Effect::Bubble)),
        })
    }
}

impl DamageInterceptor for BubbleStatusEffect {
    fn before_damage(&self, attack_info: &AttackInfo) -> bool {
        if attack_info.get_damage() <= 0 || self.layers.get() == 0 {
            return false;
        }
        let owner = self.game_object();
        if self.layers.get() == 1 {
            self.expire();
        } else {
            self.layers.set(self.layers.get() - 1);
            owner.apply_update();
        }
        self.game_context()
            .add_event(GameEventDto::bubble_pop(owner.get_id()));
        true
    }
}

impl BaseStatusEffect for BubbleStatusEffect {
    status_effect_accessors!(status);

    fn expire(&self) {
        if self.layers.replace(0) > 0 {
            self.expire_base();
        }
    }
}

impl GaugeComponent for BubbleStatusEffect {
    fn get_gauge(&self) -> GaugeDto {
        GaugeDto {
            category: GaugeCategory::BubbleLayers,
            value: self.layers.get() as f32,
            max_value: Self::MAX_LAYERS as f32,
        }
    }
}

impl Component for BubbleStatusEffect {
    fn start(&self) {
        self.game_object().apply_update();
    }

    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn update(&self) {
        self.update_base();
    }

    fn on_destroy(&self) {
        // Expiration already removed the visual. A new bubble may have arrived since.
        if self.layers.get() > 0 {
            self.on_destroy_base();
        }
    }

    component_interfaces!(BaseStatusEffect, DamageInterceptor, GaugeComponent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    #[test]
    fn caps_queued_layers_at_three_and_absorbs_only_three_hits_before_flush() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        for _ in 0..4 {
            BubbleStatusEffect::grant(&owner, 8.0);
        }
        assert!(BubbleStatusEffect::is_full(&owner));
        owner.flush_components();
        let bubble = owner.get_component::<BubbleStatusEffect>().unwrap();
        let layers = || {
            crate::game::util::gauge_extractor::extract_gauge_dto(&owner)
                .into_iter()
                .find(|g| g.category == GaugeCategory::BubbleLayers)
                .unwrap()
                .value
        };
        assert_eq!(layers(), 3.0);
        let hit = AttackInfo::new(1, ElementType::None);
        assert!(!bubble.before_damage(&AttackInfo::new(-5, ElementType::None)));
        assert!(context.drain_events::<GameEventDto>().is_empty());
        for remaining in (0..3).rev() {
            assert!(bubble.before_damage(&hit));
            assert_eq!(
                context.drain_events::<GameEventDto>(),
                vec![GameEventDto::bubble_pop(owner.get_id())]
            );
            assert_eq!(layers(), remaining as f32);
            assert_eq!(owner.has_effect(Effect::Bubble), remaining > 0);
        }
        assert!(!bubble.before_damage(&hit));
        assert!(context.drain_events::<GameEventDto>().is_empty());
        BubbleStatusEffect::grant(&owner, 8.0);
        owner.flush_components();
        assert!(owner.has_effect(Effect::Bubble));
        assert_eq!(owner.get_components::<dyn DamageInterceptor>().len(), 1);
    }

    #[test]
    fn adding_a_layer_refreshes_the_shared_duration() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        BubbleStatusEffect::grant(&owner, 8.0);
        owner.flush_components();
        let bubble = owner.get_component::<BubbleStatusEffect>().unwrap();
        context.set_delta_time(5.0);
        bubble.update();
        BubbleStatusEffect::grant(&owner, 8.0);
        bubble.update();
        assert!(owner.has_effect(Effect::Bubble));
        context.set_delta_time(3.0);
        bubble.update();
        assert!(!owner.has_effect(Effect::Bubble));
        assert!(!bubble.before_damage(&AttackInfo::new(1, ElementType::None)));
        assert!(context.drain_events::<GameEventDto>().is_empty());
    }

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
