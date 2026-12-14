//! Port of `J/game/domain/object/component/mob/simple/SummonMob.java`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::timed_behavior_mob::TimedBehaviorMob;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::interval_attacker::IntervalAttacker;
use crate::game::domain::object::component::magic::vine_spawn_context;
use crate::game::domain::object::component::mob::detector::closest_enemy_detector::ClosestEnemyDetector;
use crate::game::domain::object::component::mob::detector::detector::Detector;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::util::combat_range;

pub struct SummonMob {
    parent: TimedBehaviorMob,
    target_mask: i32,
    attack_range: f32,
    prefab_type: PrefabType,
    spawned_damage: i32,
    detector: RefCell<Option<Rc<dyn Detector>>>,
}

impl SummonMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        interval: f32,
        attack_range: f32,
        prefab_type: PrefabType,
        spawned_damage: i32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let parent = TimedBehaviorMob::build(game_object, this, max_hp, speed, interval, None);
            let weak = this.clone();
            parent.set_behavior(Some(Rc::new(move || {
                weak.upgrade().is_some_and(|mob| mob.summon())
            })));
            Self {
                parent,
                target_mask: TargetMask::Ground.bit(),
                attack_range,
                prefab_type,
                spawned_damage,
                detector: RefCell::new(None),
            }
        })
    }

    /// The `behavior` lambda.
    fn summon(&self) -> bool {
        let game_object = self.game_object();
        // Java: detector is null until start() and throws a NullPointerException.
        let detector = self
            .detector
            .borrow()
            .clone()
            .expect("summon mob acted before start");
        let Some(target) = detector.detect_with(&game_object, &|candidate| {
            combat_range::contains(&game_object, candidate, self.attack_range as f64)
        }) else {
            return false;
        };

        let position = target.get_position();
        vine_spawn_context::run_with_damage(self.spawned_damage, || {
            GameObject::new(
                game_object.get_master(),
                self.prefab_type,
                position,
                &self.game_context(),
            );
        });
        true
    }
}

impl Component for SummonMob {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        *self.detector.borrow_mut() = Some(Rc::new(ClosestEnemyDetector::new(
            &self.game_context(),
            self.target_mask,
        )));
    }

    fn update(&self) {
        self.parent.update();
    }

    component_interfaces!(
        Mob,
        Damageable,
        SpeedHolder,
        GaugeComponent,
        PveHealthMob,
        IntervalAttacker
    );
}

impl Mob for SummonMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

crate::impl_mob_damageable!(SummonMob);
crate::impl_mob_traits!(SummonMob);
crate::impl_timed_behavior_mob_traits!(SummonMob, parent);
