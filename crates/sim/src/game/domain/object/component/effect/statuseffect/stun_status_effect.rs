//! Port of `J/game/domain/object/component/effect/statuseffect/StunStatusEffect.java`.
//!
//! `ShockStatusEffect` extends this class in Java and adds nothing but the visual effect, so it is
//! a constructor of this type (see `shock_status_effect.rs`); `instanceof StunStatusEffect` still
//! holds for a shock.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::mob_status_hooks::StunnableBehavior;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;
use crate::game::util::source_key::SourceKey;
use crate::status_effect_accessors;

pub struct StunStatusEffect {
    status: StatusEffectState,
    duration: f32,
    gravity_multiplier: f32,
    z_physics: RefCell<Option<Rc<ZPhysics>>>,
    original_gravity: Cell<f32>,
    gravity_applied: Cell<bool>,
}

impl StunStatusEffect {
    pub fn new(
        owner: &GameObject,
        duration: f32,
        key: StatusEffectKey,
        effect: Effect,
    ) -> Rc<Self> {
        Self::with_gravity_multiplier(owner, duration, key, effect, 1.0)
    }

    pub fn with_gravity_multiplier(
        owner: &GameObject,
        duration: f32,
        key: StatusEffectKey,
        effect: Effect,
        gravity_multiplier: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(owner, duration, key, Some(effect)),
            duration,
            gravity_multiplier,
            z_physics: RefCell::new(None),
            original_gravity: Cell::new(0.0),
            gravity_applied: Cell::new(false),
        })
    }

    fn apply_gravity_multiplier(&self, z_physics: &ZPhysics) {
        if self.gravity_applied.get() || self.gravity_multiplier == 1.0 {
            return;
        }
        self.original_gravity.set(z_physics.get_gravity());
        z_physics.set_gravity(self.original_gravity.get() * self.gravity_multiplier);
        self.gravity_applied.set(true);
    }
}

impl BaseStatusEffect for StunStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}

    fn expire(&self) {
        let z_physics = self.z_physics.borrow().clone();
        if let Some(z_physics) = &z_physics {
            if self.gravity_applied.get() {
                z_physics.set_gravity(self.original_gravity.get());
                self.gravity_applied.set(false);
            }
            z_physics.unlock_hover(SourceKey::of(self));
        }
        if let Some(behavior) = self.game_object().get_component::<dyn StunnableBehavior>() {
            behavior.set_idle();
        }
        self.expire_base();
    }
}

impl Component for StunStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn start(&self) {
        let game_object = self.game_object();
        let z_physics = game_object.get_component::<ZPhysics>();
        *self.z_physics.borrow_mut() = z_physics.clone();
        let behavior = game_object.get_component::<dyn StunnableBehavior>();
        if let Some(z_physics) = &z_physics {
            z_physics.lock_hover(SourceKey::of(self));
            self.apply_gravity_multiplier(z_physics);
        }
        if let Some(behavior) = behavior {
            behavior.set_stun(self.duration);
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
    use crate::game::domain::object::component::effect::statuseffect::shock_status_effect::ShockStatusEffect;
    use crate::game::domain::object::component::test_support::{TestBehavior, context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    // No Java test: pins the lock, stun and idle calls.
    #[test]
    fn shock_stuns_locks_hover_and_releases_on_expiry() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let behavior = TestBehavior::new(&owner);
        owner.add_component_immediately(behavior.clone());
        let z_physics = ZPhysics::with_hover(&owner, 3.0);
        owner.add_component_immediately(z_physics.clone());

        let shock = ShockStatusEffect::new(&owner, 2.0, StatusEffectKey::ShockReceive);
        owner.add_component_immediately(shock.clone());
        assert!(owner.has_effect(Effect::Shock));
        shock.start();
        assert_eq!(behavior.stuns.borrow().as_slice(), &[2.0]);
        assert!(!z_physics.can_hover());

        shock.expire();
        assert_eq!(behavior.idles.get(), 1);
        assert!(z_physics.can_hover());
        assert!(!owner.has_effect(Effect::Shock));
        owner.flush_components();
        assert!(!owner.has_component::<StunStatusEffect>());
    }

    #[test]
    fn gravity_multiplier_is_restored_on_expiry() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let z_physics = ZPhysics::with_hover(&owner, 3.0);
        owner.add_component_immediately(z_physics.clone());
        let original = z_physics.get_gravity();

        let stun = StunStatusEffect::with_gravity_multiplier(
            &owner,
            2.0,
            StatusEffectKey::TrapStunReceive,
            Effect::Shock,
            2.0,
        );
        stun.start();
        stun.start();
        assert_eq!(z_physics.get_gravity(), original * 2.0);
        stun.expire();
        assert_eq!(z_physics.get_gravity(), original);
    }
}
