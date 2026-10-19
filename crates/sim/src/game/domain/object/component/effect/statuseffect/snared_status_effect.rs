//! Port of `J/game/domain/object/component/effect/statuseffect/SnaredStatusEffect.java`.

use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob_status_hooks::{SpeedHolder, StunnableBehavior};
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;
use crate::game::util::source_key::SourceKey;
use crate::status_effect_accessors;

pub struct SnaredStatusEffect {
    status: StatusEffectState,
    removal_damage: i32,
    slow_percent: f32,
}

impl SnaredStatusEffect {
    pub fn new(
        owner: &GameObject,
        duration: f32,
        removal_damage: i32,
        slow_percent: f32,
        key: StatusEffectKey,
    ) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(owner, duration, key, Some(Effect::Snared)),
            removal_damage,
            slow_percent,
        })
    }
}

impl BaseStatusEffect for SnaredStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, attack_type: ElementType) {
        if attack_type == ElementType::Fire {
            if let Some(mob) = self.game_object().get_component::<dyn Mob>() {
                mob.apply_damage(AttackInfo::new(self.removal_damage, ElementType::Fire));
            }
            self.expire();
        }
    }

    fn expire(&self) {
        let game_object = self.game_object();
        // every Mob lists SpeedHolder
        if let Some(mob) = game_object.get_component::<dyn SpeedHolder>() {
            mob.get_speed().borrow_mut().set_modifier_percent(0.0);
        }
        if let Some(z_physics) = game_object.get_component::<ZPhysics>() {
            z_physics.unlock_hover(SourceKey::of(self));
        }
        if let Some(behavior) = game_object.get_component::<dyn StunnableBehavior>() {
            behavior
                .get_attack_interval()
                .borrow_mut()
                .set_modifier_percent(0.0);
        }
        self.expire_base();
    }
}

impl Component for SnaredStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn start(&self) {
        let game_object = self.game_object();
        if let Some(mob) = game_object.get_component::<dyn SpeedHolder>() {
            mob.get_speed()
                .borrow_mut()
                .set_modifier_percent(-self.slow_percent);
        }
        if let Some(z_physics) = game_object.get_component::<ZPhysics>() {
            z_physics.lock_hover(SourceKey::of(self));
        }
        if let Some(behavior) = game_object.get_component::<dyn StunnableBehavior>() {
            behavior
                .get_attack_interval()
                .borrow_mut()
                .set_modifier_percent(self.slow_percent);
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
