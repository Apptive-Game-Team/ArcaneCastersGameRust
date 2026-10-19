//! Port of `J/game/domain/object/component/mob/statemachine/attacker/NonAttackingCowardMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use super::coward_mob::{AsCowardMob, CowardMob};
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};

const COWARD_PANIC_SPEED_MULTIPLIER: f32 = 2.0;

pub struct NonAttackingCowardMob {
    parent: CowardMob,
    preferred_range: f32,
}

impl NonAttackingCowardMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        detection_range: f32,
        panic_duration: f32,
        preferred_range: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            Self::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                detection_range,
                panic_duration,
                preferred_range,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build<T: AsCowardMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        detection_range: f32,
        panic_duration: f32,
        preferred_range: f32,
    ) -> Self {
        // super(gameObject, maxHp, speed, targetMask, 0, attackInterval, detectionRange,
        // panicDuration): the eight-argument CowardMob constructor.
        let parent = CowardMob::build(
            game_object,
            this,
            max_hp,
            speed,
            target_mask,
            0,
            attack_interval,
            detection_range,
            panic_duration,
            COWARD_PANIC_SPEED_MULTIPLIER,
        );
        let behavior: Behavior = Rc::new(|_target: &GameObjectRef| true);
        parent.as_behavior_mob().set_behavior(Some(behavior));
        Self {
            parent,
            preferred_range,
        }
    }

    /// `start()`.
    pub fn start(&self) {
        self.parent.start();
        self.as_behavior_mob()
            .set_attack_range(self.preferred_range);
    }
}

impl AsBehaviorMob for NonAttackingCowardMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

impl AsCowardMob for NonAttackingCowardMob {
    fn as_coward_mob(&self) -> &CowardMob {
        &self.parent
    }
}

impl Component for NonAttackingCowardMob {
    fn base(&self) -> &ComponentBase {
        self.as_behavior_mob().mob_base().component_base()
    }

    fn start(&self) {
        NonAttackingCowardMob::start(self);
    }

    fn update(&self) {
        self.parent.update();
    }

    fn on_destroy(&self) {
        self.as_behavior_mob().on_destroy();
    }

    crate::behavior_mob_interfaces!();
}

impl Mob for NonAttackingCowardMob {
    fn mob_base(&self) -> &MobBase {
        self.as_behavior_mob().mob_base()
    }

    fn on_death(&self) {
        self.as_behavior_mob().on_death();
    }
}

crate::impl_mob_damageable!(NonAttackingCowardMob);
crate::impl_mob_traits!(NonAttackingCowardMob);
crate::impl_behavior_mob_traits!(NonAttackingCowardMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    #[test]
    fn start_replaces_the_attack_range_with_the_preferred_range() {
        let context = context();
        let game_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::ZapMouse,
            Vector3::new(1.0, 0.0, 1.0),
        );
        let mob = NonAttackingCowardMob::new(
            &game_object,
            10,
            1.0,
            TargetMask::Ground.bit(),
            1.0,
            3.0,
            1.0,
            4.0,
        );
        assert_eq!(mob.as_behavior_mob().get_attack_range(), 0.5);

        mob.start();

        assert_eq!(mob.as_behavior_mob().get_attack_range(), 4.0);
        let behavior = mob.as_behavior_mob().get_behavior().unwrap();
        assert!(behavior(&game_object));
    }
}
