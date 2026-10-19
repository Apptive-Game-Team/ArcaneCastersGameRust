//! Port of `J/game/domain/object/component/mob/statemachine/attacker/EffectProvideProjectileRangeAttackMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::effect_application::EffectApplication;
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::{Effect, Status};

pub struct EffectProvideProjectileRangeAttackMob {
    parent: BehaviorMob,
}

impl EffectProvideProjectileRangeAttackMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
        effect: Effect,
        projectile_type: &str,
        projectile_duration: f32,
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
                effect,
                projectile_type,
                projectile_duration,
            )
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
        effect: Effect,
        projectile_type: &str,
        projectile_duration: f32,
    ) -> Self {
        let attacker = game_object.downgrade();
        let projectile_type = projectile_type.to_string();
        let behavior: Behavior = Rc::new(move |target: &GameObjectRef| {
            let Some(attacker) = attacker.upgrade() else {
                return false;
            };
            projection::create_projection(
                &attacker.get_game_context(),
                &attacker,
                target,
                &projectile_type,
                projectile_duration,
            );
            if let Some(damageable) = target.get_component::<dyn Damageable>() {
                damageable.on_damaged(
                    AttackInfo::with_elements(damage, attacker.element_total())
                        .with_attacker(&attacker),
                );
                attacker.set_status(Status::Attack);
            }
            if let Some(effect_receiver) = target.get_component::<dyn EffectReceiver>() {
                effect_receiver
                    .on_receive_application(&EffectApplication::new(effect, Some(attacker)));
            }
            true
        });
        Self {
            parent: BehaviorMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                attack_range,
                Some(behavior),
                false,
            ),
        }
    }
}

impl AsBehaviorMob for EffectProvideProjectileRangeAttackMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

crate::impl_behavior_mob_component!(EffectProvideProjectileRangeAttackMob);
