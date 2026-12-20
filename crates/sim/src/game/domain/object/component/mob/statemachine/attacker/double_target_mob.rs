//! Port of `J/game/domain/object/component/mob/statemachine/attacker/DoubleTargetMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::detector::detector::Detector;
use crate::game::domain::object::component::mob::detector::multi_enemy_detector::MultiEnemyDetector;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::Status;

pub struct DoubleTargetMob {
    parent: BehaviorMob,
}

impl DoubleTargetMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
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
        projectile_type: &str,
        projectile_duration: f32,
    ) -> Self {
        let parent = BehaviorMob::build(
            game_object,
            this,
            max_hp,
            speed,
            target_mask,
            attack_interval,
            attack_range,
            None,
            false,
        );
        let multi_enemy_detector = Rc::new(MultiEnemyDetector::new(
            &game_object.get_game_context(),
            target_mask,
        ));
        parent.set_detector(multi_enemy_detector.clone() as Rc<dyn Detector>);

        let shooter = game_object.downgrade();
        let projectile_type = projectile_type.to_string();
        let behavior: Behavior = Rc::new(move |target: &GameObjectRef| {
            if target.get_component::<dyn Damageable>().is_none() {
                return false;
            }
            let Some(shooter) = shooter.upgrade() else {
                return false;
            };
            shoot(
                &shooter,
                target,
                damage,
                &projectile_type,
                projectile_duration,
            );
            let targets = multi_enemy_detector.detect_in_range(&shooter, 2, attack_range as f64);
            let second = targets
                .iter()
                .find(|candidate| !Rc::ptr_eq(candidate, target));
            match second {
                None => shoot(
                    &shooter,
                    target,
                    damage,
                    &projectile_type,
                    projectile_duration,
                ),
                Some(second) => shoot(
                    &shooter,
                    second,
                    damage,
                    &projectile_type,
                    projectile_duration,
                ),
            }
            true
        });
        parent.set_behavior(Some(behavior));
        Self { parent }
    }
}

fn shoot(
    shooter: &GameObject,
    target: &GameObject,
    damage: i32,
    projectile_type: &str,
    projectile_duration: f32,
) {
    projection::create_projection(
        &shooter.get_game_context(),
        shooter,
        target,
        projectile_type,
        projectile_duration,
    );
    if let Some(damageable) = target.get_component::<dyn Damageable>() {
        damageable.on_damaged_with_delay(
            AttackInfo::with_elements(damage, shooter.element_total()).with_attacker(shooter),
            projectile_duration,
        );
        shooter.set_status(Status::Attack);
    }
}

impl AsBehaviorMob for DoubleTargetMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

crate::impl_behavior_mob_component!(DoubleTargetMob);
