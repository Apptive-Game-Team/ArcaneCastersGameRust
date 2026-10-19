//! Port of `J/game/domain/object/component/effect/statuseffect/CardSelectedStatusEffect.java`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::{Effect, Status};
use crate::game::service::card_select_visualizer::CardSelectedEffect;
use crate::game::util::synchronous_flow_publisher::FlowSubscription;
use crate::status_effect_accessors;

/// Marks that the owner has at least one card selected, whatever the card type. The client raises
/// the staff while `Effect::CardSelected` is on a player object, and it sees both players'
/// objects.
pub struct CardSelectedStatusEffect {
    status: StatusEffectState,
    // the same card type can be selected more than once, so this counts cards rather than types
    selected_count: Cell<i32>,
    subscription: RefCell<Option<FlowSubscription>>,
    expired: Cell<bool>,
}

impl CardSelectedStatusEffect {
    pub fn new(owner: &GameObject) -> Rc<Self> {
        let effect = Rc::new(Self {
            status: StatusEffectState::new(
                owner,
                f32::INFINITY,
                StatusEffectKey::Default,
                Some(Effect::CardSelected),
            ),
            selected_count: Cell::new(1),
            subscription: RefCell::new(None),
            expired: Cell::new(false),
        });
        // onNext, with the demand bookkeeping dropped (see PORTING.md)
        let weak = Rc::downgrade(&effect);
        let subscription = owner.subscribe_status_change(move |event| {
            if let Some(effect) = weak.upgrade() {
                effect.on_next(event.current);
            }
        });
        *effect.subscription.borrow_mut() = Some(subscription);
        effect
    }

    pub fn is_expired(&self) -> bool {
        self.expired.get()
    }

    pub fn select(&self) {
        self.selected_count.set(self.selected_count.get() + 1);
    }

    pub fn unselect(&self) {
        self.selected_count.set(self.selected_count.get() - 1);
        if self.selected_count.get() <= 0 {
            self.expire();
        }
    }

    pub fn cancel(&self) {
        self.expire();
    }

    // No input message tells the server that a cast consumed the selected cards, so the player's
    // own status is what ends the selection: PlayerStatusSetter sets Attack on a successful cast
    // and Hindered when the cards parsed to no magic, and MagicInputHandler has already spent the
    // cards in both cases. Without this the raised staff would never come back down.
    fn on_next(&self, current: Status) {
        if current == Status::Attack || current == Status::Hindered {
            self.expire();
        }
    }

    fn cancel_subscription(&self) {
        let subscription = self.subscription.borrow_mut().take();
        if let Some(subscription) = subscription {
            subscription.cancel();
        }
    }
}

impl BaseStatusEffect for CardSelectedStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}

    fn expire(&self) {
        if self.expired.get() {
            return;
        }
        self.expired.set(true);
        self.selected_count.set(0);
        self.cancel_subscription();
        self.expire_base();
    }
}

impl Component for CardSelectedStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn update(&self) {}

    fn on_destroy(&self) {
        self.cancel_subscription();
        self.on_destroy_base();
    }

    component_interfaces!(BaseStatusEffect, CardSelectedEffect);
}

impl CardSelectedEffect for CardSelectedStatusEffect {
    fn select(&self) {
        CardSelectedStatusEffect::select(self);
    }

    fn unselect(&self) {
        CardSelectedStatusEffect::unselect(self);
    }

    fn is_expired(&self) -> bool {
        CardSelectedStatusEffect::is_expired(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    // No Java test: the effect counts selected cards and ends with the player's cast status.
    #[test]
    fn unselecting_the_last_card_ends_the_effect() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::ZERO,
        );
        let selected = CardSelectedStatusEffect::new(&owner);
        owner.add_component_immediately(selected.clone());
        assert!(owner.has_effect(Effect::CardSelected));

        selected.select();
        selected.unselect();
        assert!(!selected.is_expired());
        selected.unselect();
        assert!(selected.is_expired());
        assert!(!owner.has_effect(Effect::CardSelected));
    }

    #[test]
    fn a_cast_ends_the_effect() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::ZERO,
        );
        owner.set_status(Status::Idle);
        let selected = CardSelectedStatusEffect::new(&owner);
        owner.add_component_immediately(selected.clone());
        owner.set_status(Status::Attack);
        assert!(selected.is_expired());
        owner.flush_components();
        assert!(!owner.has_component::<CardSelectedStatusEffect>());
    }

    #[test]
    fn it_never_runs_out_by_time() {
        let context = context();
        context.set_delta_time(1000.0);
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::ZERO,
        );
        let selected = CardSelectedStatusEffect::new(&owner);
        selected.update();
        assert!(!selected.is_expired());
    }
}
