//! Port of `J/game/domain/object/component/mob/statemachine/attacker/ChickenCommandoMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use super::melee_attack_mob::MeleeAttackMob;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::game_object::GameObject;

const GROUNDED_THRESHOLD: f32 = 0.05;

pub struct ChickenCommandoMob {
    parent: MeleeAttackMob,
}

impl ChickenCommandoMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            Self::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                damage,
                attack_interval,
            )
        })
    }

    pub fn build<T: AsBehaviorMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
    ) -> Self {
        Self {
            parent: MeleeAttackMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                damage,
                attack_interval,
            ),
        }
    }
}

impl AsBehaviorMob for ChickenCommandoMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

impl Component for ChickenCommandoMob {
    fn base(&self) -> &ComponentBase {
        self.parent.base()
    }

    fn start(&self) {
        self.parent.start();
    }

    /// Does nothing while the chicken is still in the air.
    fn update(&self) {
        if self.game_object().get_position().y > GROUNDED_THRESHOLD {
            return;
        }
        self.parent.update();
    }

    fn on_destroy(&self) {
        self.parent.on_destroy();
    }

    crate::behavior_mob_interfaces!();
}

impl Mob for ChickenCommandoMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.parent.on_death();
    }
}

crate::impl_mob_damageable!(ChickenCommandoMob);
crate::impl_mob_traits!(ChickenCommandoMob);
crate::impl_behavior_mob_traits!(ChickenCommandoMob);
