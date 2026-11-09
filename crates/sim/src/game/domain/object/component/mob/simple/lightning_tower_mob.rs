//! Port of `J/game/domain/object/component/mob/simple/LightningTowerMob.java`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::timed_behavior_mob::TimedBehaviorMob;
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::interval_attacker::IntervalAttacker;
use crate::game::domain::object::component::mob::detector::closest_enemy_detector::ClosestEnemyDetector;
use crate::game::domain::object::component::mob::detector::detector::Detector;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::Status;
use crate::game::util::combat_range;

const ATTACK_DURATION: f32 = 0.2;

pub struct LightningTowerMob {
    parent: TimedBehaviorMob,
    damage: i32,
    chain_damage: i32,
    chain_count: i32,
    attack_range: f32,
    chain_radius: f32,
    detector: RefCell<Option<Rc<dyn Detector>>>,
}

impl LightningTowerMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        damage: i32,
        chain_damage: i32,
        chain_count: i32,
        attack_interval: f32,
        attack_range: f32,
        chain_radius: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let parent =
                TimedBehaviorMob::build(game_object, this, max_hp, 0.0, attack_interval, None);
            parent.ready_attack();
            let weak = this.clone();
            parent.set_behavior(Some(Rc::new(move || {
                weak.upgrade().is_some_and(|tower| tower.attack())
            })));
            Self {
                parent,
                damage,
                chain_damage,
                chain_count,
                attack_range,
                chain_radius,
                detector: RefCell::new(None),
            }
        })
    }

    fn attack(&self) -> bool {
        let game_object = self.game_object();
        // Java: detector is null until start() and throws a NullPointerException.
        let detector = self
            .detector
            .borrow()
            .clone()
            .expect("lightning tower attacked before start");
        let Some(target) = detector.detect_with(&game_object, &|candidate| {
            combat_range::contains(&game_object, candidate, self.attack_range as f64)
        }) else {
            return false;
        };

        self.strike(&game_object, &target, self.damage);
        let mut hit_targets: Vec<GameObjectRef> = vec![target.clone()];

        let mut chain_source = target;
        for _ in 0..self.chain_count {
            let Some(next) = self.find_next_target(&chain_source, &hit_targets) else {
                break;
            };
            self.strike(&chain_source, &next, self.chain_damage);
            hit_targets.push(next.clone());
            chain_source = next;
        }

        game_object.set_status(Status::Attack);
        true
    }

    fn strike(&self, source: &GameObject, target: &GameObject, strike_damage: i32) {
        projection::create_projection(
            &self.game_context(),
            source,
            target,
            "ElectricShot",
            ATTACK_DURATION,
        );
        let attack_info = AttackInfo::new(strike_damage, ElementType::Lightning)
            .with_attacker(&self.game_object());
        for damageable in target.get_components::<dyn Damageable>() {
            damageable.on_damaged_with_delay(attack_info.clone(), ATTACK_DURATION);
        }
    }

    fn find_next_target(
        &self,
        source: &GameObjectRef,
        hit_targets: &[GameObjectRef],
    ) -> Option<GameObjectRef> {
        let game_object = self.game_object();
        let mut closest: Option<GameObjectRef> = None;
        let mut closest_distance = f64::MAX;
        for target in self
            .game_context()
            .overlap_sphere_all_of(source, self.chain_radius)
        {
            if !target_relation::can_attack(&game_object, &target)
                || hit_targets
                    .iter()
                    .any(|hit_target| Rc::ptr_eq(hit_target, &target))
                || target.get_components::<dyn Damageable>().is_empty()
            {
                continue;
            }
            let distance = target.get_position().distance(source.get_position());
            // Stream.min keeps the first of equal elements.
            if closest.is_none() || distance < closest_distance {
                closest_distance = distance;
                closest = Some(target);
            }
        }
        closest
    }
}

impl Component for LightningTowerMob {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        let game_object = self.game_object();
        *self.detector.borrow_mut() = Some(Rc::new(ClosestEnemyDetector::new(
            &self.game_context(),
            TargetMask::Any.bit(),
        )));
        game_object.draw_circle(
            Vector3::ZERO,
            combat_range::reach_from(&game_object, self.attack_range),
            GizmoCategory::AttackRange,
        );
        game_object.draw_circle(
            Vector3::ZERO,
            self.chain_radius,
            GizmoCategory::DetectionRange,
        );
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

impl Mob for LightningTowerMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

crate::impl_mob_damageable!(LightningTowerMob);
crate::impl_mob_traits!(LightningTowerMob);
crate::impl_timed_behavior_mob_traits!(LightningTowerMob, parent);
