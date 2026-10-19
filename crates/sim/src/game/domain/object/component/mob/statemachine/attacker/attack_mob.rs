//! Port of `J/game/domain/object/component/mob/statemachine/attacker/AttackMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::Status;

pub struct AttackMob {
    parent: BehaviorMob,
}

impl AttackMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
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
                attack_range,
            )
        })
    }

    /// The melee hit every `AttackMob` lands: damage with the attacker's elements, then the
    /// attack animation.
    pub fn attack_behavior(game_object: &GameObject, damage: i32) -> Behavior {
        let attacker = game_object.downgrade();
        Rc::new(move |target: &GameObjectRef| {
            let Some(attackable) = target.get_component::<dyn Damageable>() else {
                return false;
            };
            let Some(game_object) = attacker.upgrade() else {
                return false;
            };
            attackable.on_damaged(
                AttackInfo::with_elements(damage, game_object.element_total())
                    .with_attacker(&game_object),
            );
            game_object.set_status(Status::Attack);
            true
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build<T: AsBehaviorMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Self {
        Self {
            parent: BehaviorMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                attack_range,
                Some(Self::attack_behavior(game_object, damage)),
                false,
            ),
        }
    }
}

impl AsBehaviorMob for AttackMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

crate::impl_behavior_mob_component!(AttackMob);
