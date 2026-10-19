//! Port of `J/game/domain/object/component/mob/statemachine/attacker/BombSpriteMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

/// The slice of Java's `BombSpriteBomb` (`J/game/domain/object/component/magic/BombSpriteBomb.java`,
/// the magic track) that `BombSpriteMob` calls: `setTarget(Vector3)`. `BombSpriteBomb` must
/// implement it and list it in `component_interfaces!`.
pub trait BombSpriteBombTarget {
    fn set_target(&self, target: Vector3);
}

pub struct BombSpriteMob {
    parent: BehaviorMob,
}

impl BombSpriteMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            Self::build(
                game_object,
                this,
                max_hp,
                speed,
                attack_interval,
                attack_range,
            )
        })
    }

    pub fn build<T: AsBehaviorMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Self {
        let parent = BehaviorMob::build(
            game_object,
            this,
            max_hp,
            speed,
            TargetMask::Ground.bit(),
            attack_interval,
            attack_range,
            None,
            true,
        );
        let bomber = game_object.downgrade();
        let drop_bomb: Behavior = Rc::new(move |target: &GameObjectRef| {
            if !target.is_active() {
                return false;
            }
            let Some(bomber) = bomber.upgrade() else {
                return false;
            };
            let bomb = GameObject::new_with_parent(&bomber, PrefabType::BombSpriteBomb);
            bomb.get_component::<dyn BombSpriteBombTarget>()
                .expect("BombSpriteBomb prefab has no BombSpriteBomb component")
                .set_target(target.get_position().grounded());
            bomber.set_status(Status::Attack);
            true
        });
        parent.set_behavior(Some(drop_bomb));
        Self { parent }
    }
}

impl AsBehaviorMob for BombSpriteMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

crate::impl_behavior_mob_component!(BombSpriteMob);
