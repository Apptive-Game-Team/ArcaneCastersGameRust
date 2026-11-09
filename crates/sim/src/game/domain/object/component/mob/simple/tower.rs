//! Port of `J/game/domain/object/component/mob/simple/Tower.java`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::interval_attacker::IntervalAttacker;
use crate::game::domain::object::component::mob::detector::closest_enemy_detector::ClosestEnemyDetector;
use crate::game::domain::object::component::mob::detector::detector::Detector;
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::stat::Stat;
use crate::game::dto::Status;
use crate::game::util::combat_range;
use crate::game::util::interval_timer::IntervalTimer;

const DEFAULT_ATTACK_DURATION: f32 = 0.2;
const SPLASH_RADIUS: f32 = 1.0;

/// A plain component, not a `Mob`: a tower has no hp of its own.
pub struct Tower {
    base: ComponentBase,
    attack_interval: RefCell<Stat>,
    attack_info: AttackInfo,
    target_mask: i32,
    attack_duration: f32,
    attack_range: f32,
    detector: RefCell<Option<Rc<dyn Detector>>>,
    timer: Cell<f32>,
    attack_ready: Cell<bool>,
}

impl Tower {
    /// `Tower(gameObject, damage, targetMask, attackInterval, attackRange)`.
    pub fn new(
        game_object: &GameObject,
        damage: i32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Self::new_with_duration(
            game_object,
            damage,
            target_mask,
            DEFAULT_ATTACK_DURATION,
            attack_interval,
            attack_range,
        )
    }

    /// `Tower(gameObject, maxHp, damage, targetMask, attackInterval, attackRange)`; `max_hp` is
    /// ignored, as in Java.
    pub fn new_with_max_hp(
        game_object: &GameObject,
        _max_hp: i32,
        damage: i32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Self::new(
            game_object,
            damage,
            target_mask,
            attack_interval,
            attack_range,
        )
    }

    /// `Tower(gameObject, maxHp, damage, targetMask, attackDuration, attackInterval,
    /// attackRange)`; `max_hp` is ignored, as in Java.
    pub fn new_with_max_hp_and_duration(
        game_object: &GameObject,
        _max_hp: i32,
        damage: i32,
        target_mask: i32,
        attack_duration: f32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Self::new_with_duration(
            game_object,
            damage,
            target_mask,
            attack_duration,
            attack_interval,
            attack_range,
        )
    }

    /// `Tower(gameObject, damage, targetMask, attackDuration, attackInterval, attackRange)`.
    pub fn new_with_duration(
        game_object: &GameObject,
        damage: i32,
        target_mask: i32,
        attack_duration: f32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            attack_interval: RefCell::new(Stat::new(attack_interval)),
            attack_info: AttackInfo::new(damage, ElementType::Rock).with_attacker(game_object),
            target_mask,
            attack_duration,
            attack_range,
            detector: RefCell::new(None),
            timer: Cell::new(0.0),
            attack_ready: Cell::new(true),
        })
    }

    fn attack(&self) -> bool {
        let game_object = self.game_object();
        // Java: detector is null until start() and throws a NullPointerException.
        let detector = self
            .detector
            .borrow()
            .clone()
            .expect("tower attacked before start");
        let Some(target) = detector.detect_with(&game_object, &|candidate| {
            combat_range::contains(&game_object, candidate, self.attack_range as f64)
        }) else {
            return false;
        };

        if !target.has_component::<dyn Damageable>() {
            return false;
        }

        self.apply_splash_damage(&target);
        projection::create_projection(
            &self.game_context(),
            &game_object,
            &target,
            "RockShot",
            self.attack_duration,
        );
        game_object.set_status(Status::Attack);
        true
    }

    fn apply_splash_damage(&self, center_target: &GameObjectRef) {
        let game_object = self.game_object();
        let victims = self
            .game_context()
            .overlap_sphere_all_of(center_target, SPLASH_RADIUS);
        for candidate in victims {
            if !target_relation::can_attack(&game_object, &candidate) {
                continue;
            }

            let Some(damageable) = candidate.get_component::<dyn Damageable>() else {
                continue;
            };

            damageable.on_damaged_with_delay(self.attack_info.clone(), self.attack_duration);
        }
    }
}

impl Component for Tower {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        let game_object = self.game_object();
        *self.detector.borrow_mut() = Some(Rc::new(ClosestEnemyDetector::new(
            &self.game_context(),
            self.target_mask,
        )));
        game_object.draw_circle(
            Vector3::ZERO,
            combat_range::reach_from(&game_object, self.attack_range),
            GizmoCategory::AttackRange,
        );
    }

    fn update(&self) {
        let delta_time = self.game_context().get_delta_time();
        self.timer.set(self.timer.get() + delta_time);
        let attack_interval = self.attack_interval.borrow().total();
        if !self.attack_ready.get() && self.timer.get() < attack_interval {
            return;
        }

        if self.attack() {
            self.timer.set(if self.attack_ready.get() {
                0.0
            } else {
                IntervalTimer::carry_over(self.timer.get(), attack_interval, delta_time)
            });
            self.attack_ready.set(false);
        }
    }

    component_interfaces!(IntervalAttacker);
}

impl IntervalAttacker for Tower {
    fn get_attack_interval(&self) -> &RefCell<Stat> {
        &self.attack_interval
    }
}
