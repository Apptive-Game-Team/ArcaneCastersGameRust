//! Port of `J/game/domain/object/component/mob/statemachine/attacker/MeleeAttackMob.java`.

use std::rc::{Rc, Weak};

use super::attack_mob::AttackMob;
use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use crate::game::domain::object::game_object::GameObject;

const DEFAULT_ATTACK_RANGE: f32 = 0.5;

pub struct MeleeAttackMob {
    parent: AttackMob,
}

impl MeleeAttackMob {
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
            parent: AttackMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                damage,
                attack_interval,
                DEFAULT_ATTACK_RANGE,
            ),
        }
    }
}

impl AsBehaviorMob for MeleeAttackMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

crate::impl_behavior_mob_component!(MeleeAttackMob);
