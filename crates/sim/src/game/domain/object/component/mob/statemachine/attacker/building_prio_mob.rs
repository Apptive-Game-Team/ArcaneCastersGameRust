//! Port of `J/game/domain/object/component/mob/statemachine/attacker/BuildingPrioMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use super::melee_attack_mob::MeleeAttackMob;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::detector::priority_enemy_detector::PriorityEnemyDetector;
use crate::game::domain::object::component::mob::detector::target_category::TargetCategory;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::game_object::GameObject;

const PRIORITY: [TargetCategory; 2] = [TargetCategory::Building, TargetCategory::Player];

pub struct BuildingPrioMob {
    parent: MeleeAttackMob,
    target_mask: i32,
}

impl BuildingPrioMob {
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
            target_mask,
        }
    }
}

impl AsBehaviorMob for BuildingPrioMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

impl Component for BuildingPrioMob {
    fn base(&self) -> &ComponentBase {
        self.parent.base()
    }

    fn start(&self) {
        self.parent.start();
        let detector = PriorityEnemyDetector::new(
            &self.game_context(),
            self.target_mask,
            f64::MAX,
            PRIORITY.to_vec(),
        );
        self.as_behavior_mob().set_detector(Rc::new(detector));
    }

    fn update(&self) {
        self.parent.update();
    }

    fn on_destroy(&self) {
        self.parent.on_destroy();
    }

    crate::behavior_mob_interfaces!();
}

impl Mob for BuildingPrioMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.parent.on_death();
    }
}

crate::impl_mob_damageable!(BuildingPrioMob);
crate::impl_mob_traits!(BuildingPrioMob);
crate::impl_behavior_mob_traits!(BuildingPrioMob);
