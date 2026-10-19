//! Port of `J/game/domain/object/component/mob/statemachine/attacker/CloudDragonMob.java`.

use std::cell::Cell;
#[cfg(test)]
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use super::projectile_range_attack_mob::ProjectileRangeAttackMob;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;
use crate::game::util::interval_timer::IntervalTimer;

const PROJECTILE_TYPE: &str = "WaterShot";
const PROJECTILE_DURATION: f32 = 0.5;

/// The slice of Java's `Shot` (`J/game/domain/object/component/magic/Shot.java`, the magic track)
/// that `CloudDragonMob` calls on the chain lightning it spawns: `setTarget(Vector3)`. `Shot`
/// must implement it and list it in `component_interfaces!`.
pub trait TargetedShot {
    fn set_target(&self, target: Vector3);
}

#[cfg(test)]
type FireHook = Box<dyn Fn(&GameObjectRef)>;

pub struct CloudDragonMob {
    parent: ProjectileRangeAttackMob,
    chain_lightning_cooldown: f32,
    chain_lightning_timer: Cell<f32>,
    /// Java's test subclass overrides `fireChainLightning`; a test sets this instead.
    #[cfg(test)]
    fire_hook: RefCell<Option<FireHook>>,
}

impl CloudDragonMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
        chain_lightning_cooldown: f32,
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
                chain_lightning_cooldown,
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
        chain_lightning_cooldown: f32,
    ) -> Self {
        Self {
            parent: ProjectileRangeAttackMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                damage,
                attack_interval,
                attack_range,
                PROJECTILE_TYPE,
                PROJECTILE_DURATION,
            ),
            chain_lightning_cooldown,
            chain_lightning_timer: Cell::new(0.0),
            #[cfg(test)]
            fire_hook: RefCell::new(None),
        }
    }

    fn fire_chain_lightning(&self, target: &GameObjectRef) {
        #[cfg(test)]
        if let Some(hook) = self.fire_hook.borrow().as_ref() {
            hook(target);
            return;
        }
        let game_object = self.game_object();
        let chain_lightning = GameObject::new(
            game_object.get_master(),
            PrefabType::ChainLightning,
            game_object.get_position(),
            &self.game_context(),
        );
        chain_lightning
            .get_component::<dyn TargetedShot>()
            .expect("ChainLightning prefab has no Shot component")
            .set_target(target.get_position());
        game_object.set_status(Status::Attack);
    }
}

impl AsBehaviorMob for CloudDragonMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

impl Component for CloudDragonMob {
    fn base(&self) -> &ComponentBase {
        self.parent.base()
    }

    fn start(&self) {
        self.parent.start();
    }

    fn update(&self) {
        self.parent.update();

        let delta_time = self.game_context().get_delta_time();
        self.chain_lightning_timer.set(
            (self.chain_lightning_cooldown + delta_time)
                .min(self.chain_lightning_timer.get() + delta_time),
        );
        let mob = self.as_behavior_mob();
        let target = mob.get_target();
        if self.chain_lightning_timer.get() < self.chain_lightning_cooldown
            || !mob.is_valid_target(target.as_deref())
        {
            return;
        }
        let Some(target) = target else {
            return;
        };
        self.fire_chain_lightning(&target);
        self.chain_lightning_timer.set(IntervalTimer::carry_over(
            self.chain_lightning_timer.get(),
            self.chain_lightning_cooldown,
            delta_time,
        ));
    }

    fn on_destroy(&self) {
        self.parent.on_destroy();
    }

    crate::behavior_mob_interfaces!();
}

impl Mob for CloudDragonMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.parent.on_death();
    }
}

crate::impl_mob_damageable!(CloudDragonMob);
crate::impl_mob_traits!(CloudDragonMob);
crate::impl_behavior_mob_traits!(CloudDragonMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::dto::Master;

    #[test]
    fn fires_chain_lightning_once_per_cooldown_at_current_target() {
        let context = context();
        let cloud_dragon = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::CloudDragon,
            Vector3::ZERO,
        );
        let target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(3.0, 0.0, 0.0),
        );
        let mob = CloudDragonMob::new(&cloud_dragon, 30, 0.6, 3, 5, 1.0, 5.0, 15.0);
        mob.as_behavior_mob().set_target(Some(target.clone()));
        let shots: Rc<std::cell::RefCell<Vec<GameObjectRef>>> = Rc::default();
        let recorded = shots.clone();
        *mob.fire_hook.borrow_mut() = Some(Box::new(move |target| {
            recorded.borrow_mut().push(target.clone());
        }));

        context.set_delta_time(14.9);
        mob.update();
        assert_eq!(shots.borrow().len(), 0);

        context.set_delta_time(0.1);
        mob.update();
        assert_eq!(shots.borrow().len(), 1);
        assert!(Rc::ptr_eq(&shots.borrow()[0], &target));

        context.set_delta_time(14.9);
        mob.update();
        assert_eq!(shots.borrow().len(), 1);

        context.set_delta_time(0.1);
        mob.update();
        assert_eq!(shots.borrow().len(), 2);
    }
}
