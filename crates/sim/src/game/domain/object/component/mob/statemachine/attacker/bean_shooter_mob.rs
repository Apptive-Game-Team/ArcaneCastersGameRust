//! Port of `J/game/domain/object/component/mob/statemachine/attacker/BeanShooterMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use crate::game::domain::object::component::magic::bean_projectile::BeanProjectile;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::dto::Status;

/// A bean that misses flies this many attack ranges before it is destroyed.
const BEAN_TRAVEL_RANGE_MULTIPLIER: f32 = 1.5;

pub struct BeanShooterMob {
    parent: BehaviorMob,
    damage: i32,
}

impl BeanShooterMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let parent = BehaviorMob::build(
                game_object,
                this,
                max_hp,
                speed,
                TargetMask::Ground.bit(),
                attack_interval,
                attack_range,
                None,
                false,
            );
            let owner = this.clone();
            parent.set_behavior(Some(Rc::new(move |target: &GameObjectRef| {
                owner
                    .upgrade()
                    .is_some_and(|owner| owner.shoot_bean(target))
            })));
            Self { parent, damage }
        })
    }

    fn shoot_bean(&self, target: &GameObjectRef) -> bool {
        if !target.is_active() {
            return false;
        }

        let game_object = self.parent.game_object();
        let bean = GameObject::new_with_parent(&game_object, PrefabType::Bean);
        bean.get_component::<BeanProjectile>()
            .expect("the bean prefab carries a BeanProjectile")
            .launch(
                target.get_position().grounded(),
                self.damage,
                self.parent.get_attack_range() * BEAN_TRAVEL_RANGE_MULTIPLIER,
            );
        game_object.set_status(Status::Attack);
        true
    }
}

impl AsBehaviorMob for BeanShooterMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

crate::impl_behavior_mob_component!(BeanShooterMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::component::Component;
    use crate::game::domain::object::component::test_support::{
        context, context_with_parameters, detached,
    };
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    // J/.../mob/statemachine/attacker/BeanShooterMobTest.java
    #[test]
    fn targets_ground_only() {
        let context = context();
        let shooter = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::BeanShooter,
            Vector3::ZERO,
        );

        let mob = BeanShooterMob::new(&shooter, 260, 0.6, 130, 2.2, 6.5);

        assert_eq!(mob.parent.get_target_mask(), TargetMask::Ground.bit());
    }

    #[test]
    fn fires_bean_at_grounded_target_with_shooter_damage_and_travel_limit() {
        // The real BeanPrefabInitializer gives the bean its BeanProjectile at speed 7.
        let context = context_with_parameters(&[("bean", "radius", 0.2), ("bean", "speed", 7.0)]);
        context.set_delta_time(1.0);
        let shooter = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::BeanShooter,
            Vector3::ZERO,
        );
        let target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(4.0, 0.0, 3.0),
        );
        target.set_status(Status::Idle);
        let mob = BeanShooterMob::new(&shooter, 260, 0.6, 130, 2.2, 2.0);

        let behavior = mob.parent.get_behavior().unwrap();
        assert!(behavior(&target));

        let beans: Vec<GameObjectRef> = context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .into_iter()
            .filter(|created| created.get_type() == PrefabType::Bean)
            .collect();
        assert_eq!(beans.len(), 1);
        let bean = &beans[0];
        assert_eq!(shooter.get_status(), Status::Attack);

        let projectile = bean.get_component::<BeanProjectile>().unwrap();
        projectile.update();
        assert!(bean.get_position().get_x() > 0.0);
        assert!(bean.get_position().get_z() > 0.0);
        // 7 units per tick against 1.5 * 2 = 3 units of travel: gone after the first tick
        assert!(bean.is_destroyed());
    }
}
