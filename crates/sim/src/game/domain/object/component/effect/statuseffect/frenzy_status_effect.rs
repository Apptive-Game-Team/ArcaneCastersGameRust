//! Port of `J/game/domain/object/component/effect/statuseffect/FrenzyStatusEffect.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::interval_attacker::IntervalAttacker;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob_status_hooks::{FrenzyImmune, PlayerHealth};
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;
use crate::game::dto::Master;
use crate::status_effect_accessors;

const ATTACK_SPEED_BONUS_PERCENT: f32 = 0.5;
const ATTACK_INTERVAL_MODIFIER: f32 =
    -ATTACK_SPEED_BONUS_PERCENT / (1.0 + ATTACK_SPEED_BONUS_PERCENT);

pub struct FrenzyStatusEffect {
    status: StatusEffectState,
    original_master: Cell<Option<Master>>,
}

impl FrenzyStatusEffect {
    pub fn new(owner: &GameObject, duration: f32, key: StatusEffectKey) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(owner, duration, key, Some(Effect::Frenzy)),
            original_master: Cell::new(None),
        })
    }

    pub fn is_active_on(game_object: &GameObject) -> bool {
        game_object
            .get_component::<FrenzyStatusEffect>()
            .is_some_and(|effect| effect.is_active())
    }

    pub fn is_active(&self) -> bool {
        self.original_master.get().is_some() && self.game_object().get_master() == Master::None
    }

    fn is_controllable_summon(&self) -> bool {
        let game_object = self.game_object();
        if game_object.get_master() == Master::None {
            return false;
        }
        if !game_object.has_component::<dyn Mob>() {
            return false;
        }
        // PlayerHealthComponent, Cannon, ManaWellMob, PVEBossMob, Totem and Turret
        !game_object.has_component::<dyn PlayerHealth>()
            && !game_object.has_component::<dyn FrenzyImmune>()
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

impl BaseStatusEffect for FrenzyStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}

    fn expire(&self) {
        let game_object = self.game_object();
        if let Some(original_master) = self.original_master.get() {
            if game_object.get_master() == Master::None {
                game_object.set_master(original_master);
            }
        }
        self.apply_attack_speed_modifier(0.0);
        self.expire_base();
    }
}

impl Component for FrenzyStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn start(&self) {
        if self.original_master.get().is_none() {
            if !self.is_controllable_summon() {
                self.game_object().remove_component(self);
                return;
            }
            let game_object = self.game_object();
            self.original_master.set(Some(game_object.get_master()));
            game_object.set_master(Master::None);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{TestMob, context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;

    // No Java test: frenzy takes a summon's master away and gives it back.
    #[test]
    fn takes_the_master_away_and_restores_it() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        owner.add_component_immediately(TestMob::new(&owner, 10, 1.0));
        let frenzy = FrenzyStatusEffect::new(&owner, 10.0, StatusEffectKey::FrenzyReceive);
        owner.add_component_immediately(frenzy.clone());

        frenzy.start();
        assert_eq!(owner.get_master(), Master::None);
        assert!(FrenzyStatusEffect::is_active_on(&owner));

        frenzy.expire();
        assert_eq!(owner.get_master(), Master::LeftPlayer);
        assert!(!frenzy.is_active());
    }

    #[test]
    fn an_object_that_is_not_a_controllable_summon_drops_the_effect() {
        let context = context();
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let frenzy = FrenzyStatusEffect::new(&owner, 10.0, StatusEffectKey::FrenzyReceive);
        owner.add_component_immediately(frenzy.clone());
        frenzy.start();
        owner.flush_components();
        assert_eq!(owner.get_master(), Master::LeftPlayer);
        assert!(!owner.has_component::<FrenzyStatusEffect>());
    }
}
