//! Port of `J/game/domain/object/component/mob/statemachine/attacker/BubbleSpiritMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::Status;

const PROJECTILE_TYPE: &str = "BubbleShot";
const SPLASH_RADIUS: f32 = 1.0;

pub struct BubbleSpiritMob {
    parent: BehaviorMob,
}

impl BubbleSpiritMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
        projectile_speed: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            Self::build(
                game_object,
                this,
                max_hp,
                speed,
                damage,
                attack_interval,
                attack_range,
                projectile_speed,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build<T: AsBehaviorMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
        projectile_speed: f32,
    ) -> Self {
        let parent = BehaviorMob::build(
            game_object,
            this,
            max_hp,
            speed,
            TargetMask::Air.bit(),
            attack_interval,
            attack_range,
            None,
            false,
        );
        let shooter = game_object.downgrade();
        let shoot_bubble: Behavior = Rc::new(move |target: &GameObjectRef| {
            let Some(shooter) = shooter.upgrade() else {
                return false;
            };
            shoot(&shooter, target, damage, projectile_speed)
        });
        parent.set_behavior(Some(shoot_bubble));
        Self { parent }
    }
}

fn shoot(shooter: &GameObject, target: &GameObject, damage: i32, projectile_speed: f32) -> bool {
    let projectile_duration =
        (target.get_position().distance(shooter.get_position()) / projectile_speed as f64) as f32;
    projection::create_projection(
        &shooter.get_game_context(),
        shooter,
        target,
        PROJECTILE_TYPE,
        projectile_duration,
    );
    apply_splash_damage(shooter, target, damage, projectile_duration);
    shooter.set_status(Status::Attack);
    true
}

fn apply_splash_damage(shooter: &GameObject, center_target: &GameObject, damage: i32, delay: f32) {
    let attack_info =
        AttackInfo::with_elements(damage, shooter.element_total()).with_attacker(shooter);
    let victims = shooter
        .get_game_context()
        .overlap_sphere_all_of(center_target, SPLASH_RADIUS);
    for candidate in victims {
        if !target_relation::can_attack(shooter, &candidate) {
            continue;
        }
        if (TargetMask::of(&candidate) & TargetMask::Air.bit()) == 0 {
            continue;
        }
        let Some(damageable) = candidate.get_component::<dyn Damageable>() else {
            continue;
        };
        damageable.on_damaged_with_delay(attack_info.clone(), delay);
    }
}

impl AsBehaviorMob for BubbleSpiritMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

crate::impl_behavior_mob_component!(BubbleSpiritMob);
