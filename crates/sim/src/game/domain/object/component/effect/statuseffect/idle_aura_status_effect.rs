//! Port of `J/game/domain/object/component/effect/statuseffect/IdleAuraStatusEffect.java`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::attack_aura_status_effect::AttackAuraStatusEffect;
use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::{Effect, Status};
use crate::game::service::card_select_visualizer::IdleAuraEffect;
use crate::game::util::synchronous_flow_publisher::FlowSubscription;
use crate::status_effect_accessors;

const ATTACK_AURA_DURATION: f32 = 0.3;

pub struct IdleAuraStatusEffect {
    status: StatusEffectState,
    element: ElementType,
    subscription: RefCell<Option<FlowSubscription>>,
    expired: Cell<bool>,
}

impl IdleAuraStatusEffect {
    pub fn new(owner: &GameObject, element: ElementType) -> Rc<Self> {
        let effect = Rc::new(Self {
            status: StatusEffectState::new(
                owner,
                f32::INFINITY,
                StatusEffectKey::Default,
                Some(Self::to_idle_aura(element)),
            ),
            element,
            subscription: RefCell::new(None),
            expired: Cell::new(false),
        });
        let weak = Rc::downgrade(&effect);
        let subscription = owner.subscribe_status_change(move |event| {
            if let Some(effect) = weak.upgrade() {
                effect.on_next(event.current);
            }
        });
        *effect.subscription.borrow_mut() = Some(subscription);
        effect
    }

    pub fn get_element(&self) -> ElementType {
        self.element
    }

    pub fn cancel(&self) {
        self.expire();
    }

    fn on_next(&self, current: Status) {
        if current == Status::Attack {
            self.add_attack_aura();
            self.expire();
            return;
        }
        if current == Status::Hindered {
            self.expire();
        }
    }

    fn cancel_subscription(&self) {
        let subscription = self.subscription.borrow_mut().take();
        if let Some(subscription) = subscription {
            subscription.cancel();
        }
    }

    fn add_attack_aura(&self) {
        let game_object = self.game_object();
        let already_present = game_object
            .get_components::<AttackAuraStatusEffect>()
            .into_iter()
            .chain(game_object.get_components_to_add_of::<AttackAuraStatusEffect>())
            .any(|effect| effect.get_element() == self.element);
        if !already_present {
            game_object.add_component(AttackAuraStatusEffect::new(
                &game_object,
                self.element,
                ATTACK_AURA_DURATION,
            ));
        }
    }

    fn to_idle_aura(element: ElementType) -> Effect {
        match element {
            ElementType::Fire => Effect::FireIdleAura,
            ElementType::Water => Effect::WaterIdleAura,
            ElementType::Nature => Effect::NatureIdleAura,
            ElementType::Lightning => Effect::LightningIdleAura,
            ElementType::Rock => Effect::RockIdleAura,
            ElementType::Wind => Effect::WindIdleAura,
            ElementType::None => Effect::None,
        }
    }
}

impl BaseStatusEffect for IdleAuraStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}

    fn expire(&self) {
        self.expired.set(true);
        self.cancel_subscription();
        self.expire_base();
    }
}

impl Component for IdleAuraStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn update(&self) {}

    fn on_destroy(&self) {
        self.cancel_subscription();
        self.on_destroy_base();
    }

    component_interfaces!(BaseStatusEffect, IdleAuraEffect);
}

impl IdleAuraEffect for IdleAuraStatusEffect {
    fn get_element(&self) -> ElementType {
        IdleAuraStatusEffect::get_element(self)
    }

    fn cancel(&self) {
        IdleAuraStatusEffect::cancel(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    // No Java test: the idle aura turns into a short attack aura when the player casts.
    #[test]
    fn an_attack_turns_the_idle_aura_into_an_attack_aura() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::ZERO,
        );
        owner.set_status(Status::Idle);
        let aura = IdleAuraStatusEffect::new(&owner, ElementType::Fire);
        owner.add_component_immediately(aura.clone());
        assert!(owner.has_effect(Effect::FireIdleAura));

        owner.set_status(Status::Attack);

        assert!(!owner.has_effect(Effect::FireIdleAura));
        assert!(owner.has_effect(Effect::FireAttackAura));
        let pending = owner.get_components_to_add_of::<AttackAuraStatusEffect>();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].get_element(), ElementType::Fire);
    }

    #[test]
    fn a_canceled_aura_stops_listening() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::ZERO,
        );
        owner.set_status(Status::Idle);
        let aura = IdleAuraStatusEffect::new(&owner, ElementType::Water);
        owner.add_component_immediately(aura.clone());
        aura.cancel();
        owner.set_status(Status::Attack);
        assert!(
            owner
                .get_components_to_add_of::<AttackAuraStatusEffect>()
                .is_empty()
        );
    }
}
