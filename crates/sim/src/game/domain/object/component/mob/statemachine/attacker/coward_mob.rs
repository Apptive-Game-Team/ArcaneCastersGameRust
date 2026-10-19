//! Port of `J/game/domain/object/component/mob/statemachine/attacker/CowardMob.java`.
//!
//! The inner states reach the mob through [`AsCowardMob`], so that `NonAttackingCowardMob`, which
//! inherits them, is still the outer instance they act on.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use tracing::warn;

use super::attack_mob::AttackMob;
use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::effect::statuseffect::base_status_effect::BaseStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::panic_status_effect::PanicStatusEffect;
use crate::game::domain::object::component::mob::detector::detector::{
    DETECTING_INTERVAL, Detector,
};
use crate::game::domain::object::component::mob::detector::priority_enemy_detector::PriorityEnemyDetector;
use crate::game::domain::object::component::mob::detector::target_category::TargetCategory;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::pathfinder::path_finder::REACH_THRESHOLD;
use crate::game::domain::object::component::mob::statemachine::state_machine_mob::State;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::util::combat_range;
use crate::game::util::interval_timer::IntervalTimer;

const DEFAULT_ATTACK_RANGE: f32 = 0.5;
const PANIC_COOLDOWN: f32 = 10.0;
const DEFAULT_PANIC_SPEED_MULTIPLIER: f32 = 2.0;
const OBJECTIVE_PRIORITY: [TargetCategory; 2] = [TargetCategory::Building, TargetCategory::Player];
const THREAT_PRIORITY: [TargetCategory; 1] = [TargetCategory::Unit];

/// `CowardMob` and its subclasses, for the coward states.
pub trait AsCowardMob: AsBehaviorMob {
    fn as_coward_mob(&self) -> &CowardMob;
}

pub struct CowardMob {
    parent: AttackMob,
    this: Weak<dyn AsCowardMob>,
    target_mask: i32,
    detection_range: f32,
    panic_duration: f32,
    panic_speed_multiplier: f32,
    objective_detector: RefCell<Option<Rc<PriorityEnemyDetector>>>,
    threat_detector: RefCell<Option<Rc<PriorityEnemyDetector>>>,
    panic_cooldown_remaining: Cell<f32>,
}

impl CowardMob {
    /// The eight-argument constructor: panic speed multiplier 2.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        detection_range: f32,
        panic_duration: f32,
    ) -> Rc<Self> {
        Self::new_with_panic_speed(
            game_object,
            max_hp,
            speed,
            target_mask,
            damage,
            attack_interval,
            detection_range,
            panic_duration,
            DEFAULT_PANIC_SPEED_MULTIPLIER,
        )
    }

    /// The nine-argument constructor.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_panic_speed(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        detection_range: f32,
        panic_duration: f32,
        panic_speed_multiplier: f32,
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
                detection_range,
                panic_duration,
                panic_speed_multiplier,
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
        damage: i32,
        attack_interval: f32,
        detection_range: f32,
        panic_duration: f32,
        panic_speed_multiplier: f32,
    ) -> Self {
        let this_coward: Weak<dyn AsCowardMob> = this.clone();
        Self {
            parent: AttackMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                damage,
                attack_interval,
                DEFAULT_ATTACK_RANGE,
            ),
            this: this_coward,
            target_mask,
            detection_range,
            panic_duration,
            panic_speed_multiplier,
            objective_detector: RefCell::new(None),
            threat_detector: RefCell::new(None),
            panic_cooldown_remaining: Cell::new(0.0),
        }
    }

    fn behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }

    fn objective_detector(&self) -> Rc<PriorityEnemyDetector> {
        // Java dereferences the field, which is null before start().
        self.objective_detector
            .borrow()
            .clone()
            .expect("CowardMob used before start()")
    }

    /// The objective detector (buildings first, then the player), set by `start`.
    pub fn get_objective_detector(&self) -> Option<Rc<PriorityEnemyDetector>> {
        self.objective_detector.borrow().clone()
    }

    /// The threat detector (units within the detection range), set by `start`.
    pub fn get_threat_detector(&self) -> Option<Rc<PriorityEnemyDetector>> {
        self.threat_detector.borrow().clone()
    }

    pub fn get_panic_cooldown_remaining(&self) -> f32 {
        self.panic_cooldown_remaining.get()
    }

    /// `setState(new CowardIdleState())`.
    pub fn set_coward_idle(&self) {
        self.behavior_mob()
            .set_state(Rc::new(CowardIdleState::new(self.this.clone())));
    }

    fn set_coward_move(&self) {
        self.behavior_mob()
            .set_state(Rc::new(CowardMoveState::new(self.this.clone())));
    }

    fn set_coward_attack(&self) {
        self.behavior_mob()
            .set_state(Rc::new(CowardAttackState::new(self.this.clone())));
    }

    /// `setState(new PanicState(threat))`.
    pub fn set_panic(&self, threat: GameObjectRef) {
        self.behavior_mob()
            .set_state(Rc::new(PanicState::new(self.this.clone(), threat)));
    }

    /// `start()`.
    pub fn start(&self) {
        let mob = self.behavior_mob();
        mob.start();
        let game_context = mob.mob_base().component_base().game_context();
        let objective_detector = Rc::new(PriorityEnemyDetector::new(
            &game_context,
            self.target_mask,
            f64::MAX,
            OBJECTIVE_PRIORITY.to_vec(),
        ));
        *self.objective_detector.borrow_mut() = Some(objective_detector.clone());
        *self.threat_detector.borrow_mut() = Some(Rc::new(PriorityEnemyDetector::new(
            &game_context,
            self.target_mask,
            self.detection_range as f64,
            THREAT_PRIORITY.to_vec(),
        )));
        mob.set_detector(objective_detector);
        self.set_coward_idle();
    }

    /// `update()`.
    pub fn update(&self) {
        if self.panic_cooldown_remaining.get() > 0.0 {
            let delta_time = self.delta_time();
            self.panic_cooldown_remaining
                .set((self.panic_cooldown_remaining.get() - delta_time).max(0.0));
        }
        self.behavior_mob().update();
    }

    fn delta_time(&self) -> f32 {
        self.behavior_mob()
            .mob_base()
            .component_base()
            .game_context()
            .get_delta_time()
    }

    fn detect_threat(&self) -> Option<GameObjectRef> {
        if self.panic_cooldown_remaining.get() > 0.0 {
            return None;
        }
        let threat_detector = self
            .threat_detector
            .borrow()
            .clone()
            .expect("CowardMob used before start()");
        threat_detector.detect(&self.behavior_mob().game_object())
    }

    fn move_to_target_or_attack(&self) {
        let mob = self.behavior_mob();
        let target = mob.get_target();
        let Some(target) = target.filter(|target| mob.is_valid_target(Some(target))) else {
            mob.reset_target();
            self.set_coward_idle();
            return;
        };

        mob.set_target_radius(first_circle_radius_or_zero(&target));

        if combat_range::contains(&mob.game_object(), &target, mob.get_attack_range() as f64) {
            self.set_coward_attack();
        } else {
            self.set_coward_move();
        }
    }

    fn add_panic_effect(&self) {
        let game_object = self.behavior_mob().game_object();
        if let Some(existing) = game_object.get_component::<PanicStatusEffect>() {
            existing.refresh(self.panic_duration);
            return;
        }

        let pending = game_object
            .get_components_to_add_of::<PanicStatusEffect>()
            .into_iter()
            .next();
        match pending {
            Some(effect) => effect.refresh(self.panic_duration),
            None => game_object.add_component(PanicStatusEffect::new(
                &game_object,
                self.panic_duration,
                StatusEffectKey::PanicReceive,
            )),
        }
    }

    fn current_target_valid(&self) -> Option<GameObjectRef> {
        let mob = self.behavior_mob();
        mob.get_target()
            .filter(|target| mob.is_valid_target(Some(target)))
    }
}

/// `target.getFirstCircleCollider().map(CircleCollider::getRadius).orElse(0f)`.
fn first_circle_radius_or_zero(target: &GameObject) -> f32 {
    target
        .get_first_circle_collider()
        .and_then(|collider| collider.as_circle().map(CircleCollider::get_radius))
        .unwrap_or(0.0)
}

fn find_path(mob: &BehaviorMob, target: &GameObject) -> Vec<Vector3> {
    let path_finder = mob.get_path_finder();
    path_finder.find_path(
        mob.game_object().get_position().grounded(),
        target.get_position().grounded(),
    )
}

// ---- states ----

pub struct CowardIdleState {
    owner: Weak<dyn AsCowardMob>,
    timer: Cell<f32>,
}

impl CowardIdleState {
    pub fn new(owner: Weak<dyn AsCowardMob>) -> Self {
        Self {
            owner,
            timer: Cell::new(0.0),
        }
    }
}

impl State for CowardIdleState {
    fn on_enter(&self) {
        self.timer.set((DETECTING_INTERVAL + 1) as f32);
    }

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let coward = owner.as_coward_mob();
        self.timer.set(self.timer.get() + coward.delta_time());
        if self.timer.get() <= DETECTING_INTERVAL as f32 {
            return;
        }

        if let Some(threat) = coward.detect_threat() {
            coward.set_panic(threat);
            return;
        }

        let mob = coward.behavior_mob();
        let target = coward.objective_detector().detect(&mob.game_object());
        let found = target.is_some();
        mob.set_target(target);
        if found {
            coward.move_to_target_or_attack();
            return;
        }

        self.timer.set(0.0);
    }
}

pub struct CowardMoveState {
    owner: Weak<dyn AsCowardMob>,
    timer: Cell<f32>,
    path: RefCell<Option<Vec<Vector3>>>,
}

impl CowardMoveState {
    pub fn new(owner: Weak<dyn AsCowardMob>) -> Self {
        Self {
            owner,
            timer: Cell::new(0.0),
            path: RefCell::new(None),
        }
    }
}

impl State for CowardMoveState {
    fn on_enter(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let coward = owner.as_coward_mob();
        let mob = coward.behavior_mob();
        let Some(target) = coward.current_target_valid() else {
            mob.reset_target();
            coward.set_coward_idle();
            return;
        };
        let path = find_path(mob, &target);
        *self.path.borrow_mut() = Some(path);
    }

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let coward = owner.as_coward_mob();
        let mob = coward.behavior_mob();

        if let Some(threat) = coward.detect_threat() {
            coward.set_panic(threat);
            return;
        }

        let path_missing = self.path.borrow().as_ref().is_none_or(Vec::is_empty);
        let target = coward.current_target_valid();
        let Some(target) = target.filter(|_| !path_missing) else {
            mob.reset_target();
            coward.set_coward_idle();
            return;
        };

        let game_object = mob.game_object();
        let current_position = game_object.get_position().grounded();
        let path_ended = {
            let mut path = self.path.borrow_mut();
            let points = path.as_mut().expect("path checked above");
            if current_position.distance(points[0]) < REACH_THRESHOLD as f64 {
                points.remove(0);
                points.is_empty()
            } else {
                false
            }
        };
        if path_ended {
            coward.set_coward_idle();
            return;
        }

        if combat_range::contains(
            &game_object,
            &target,
            (mob.get_attack_range() - 0.1).max(0.0) as f64,
        ) {
            coward.set_coward_attack();
            return;
        }

        self.timer.set(self.timer.get() + coward.delta_time());
        if self.timer.get() > DETECTING_INTERVAL as f32 {
            let new_target = coward.objective_detector().detect(&game_object);
            if let Some(new_target) = new_target {
                if !Rc::ptr_eq(&new_target, &target) {
                    mob.set_target_radius(first_circle_radius_or_zero(&new_target));
                    mob.set_target(Some(new_target.clone()));
                    let path = find_path(mob, &new_target);
                    let empty = path.is_empty();
                    *self.path.borrow_mut() = Some(path);
                    if empty {
                        return;
                    }
                }
            }
            self.timer.set(0.0);
        }

        let next_point = self
            .path
            .borrow()
            .as_ref()
            .and_then(|points| points.first().copied())
            .expect("path is not empty here");
        let direction = next_point.subtract(current_position).grounded().normalize();
        let velocity = direction.multiply(mob.speed_total());

        let Some(rigid_body) = mob.get_rigid_body() else {
            warn!(
                "[MobMoveSkipped] {:?} has no RigidBody; skipping move update",
                game_object.get_type()
            );
            coward.set_coward_idle();
            return;
        };

        rigid_body.add_velocity(velocity);
    }
}

pub struct CowardAttackState {
    owner: Weak<dyn AsCowardMob>,
    timer: Cell<f32>,
}

impl CowardAttackState {
    pub fn new(owner: Weak<dyn AsCowardMob>) -> Self {
        Self {
            owner,
            timer: Cell::new(0.0),
        }
    }
}

impl State for CowardAttackState {
    fn on_enter(&self) {}

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let coward = owner.as_coward_mob();
        let mob = coward.behavior_mob();

        if let Some(threat) = coward.detect_threat() {
            coward.set_panic(threat);
            return;
        }

        let Some(target) = coward.current_target_valid() else {
            mob.reset_target();
            coward.set_coward_idle();
            return;
        };

        let delta_time = coward.delta_time();
        self.timer.set(self.timer.get() + delta_time);
        let attack_interval = mob.get_attack_interval().borrow().total();
        if !combat_range::contains(&mob.game_object(), &target, mob.get_attack_range() as f64) {
            coward.set_coward_move();
        } else if self.timer.get() > attack_interval {
            self.timer.set(IntervalTimer::carry_over(
                self.timer.get(),
                attack_interval,
                delta_time,
            ));

            // Java calls behavior.test(target) and throws when the behavior is still null.
            let behavior = mob.get_behavior().expect("coward mob has no behavior");
            if !behavior(&target) {
                coward.set_coward_idle();
            }
        }
    }
}

pub struct PanicState {
    owner: Weak<dyn AsCowardMob>,
    threat: GameObjectRef,
    flee_direction: Cell<Vector3>,
    timer: Cell<f32>,
}

impl PanicState {
    pub fn new(owner: Weak<dyn AsCowardMob>, threat: GameObjectRef) -> Self {
        Self {
            owner,
            threat,
            flee_direction: Cell::new(Vector3::ZERO),
            timer: Cell::new(0.0),
        }
    }
}

impl State for PanicState {
    fn on_enter(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let coward = owner.as_coward_mob();
        let game_object = coward.behavior_mob().game_object();
        self.timer.set(0.0);
        let mut flee_direction = game_object
            .get_position()
            .subtract(self.threat.get_position())
            .grounded()
            .normalize();
        if flee_direction.distance(Vector3::ZERO) == 0.0 {
            let game_context = game_object.get_game_context();
            flee_direction = Vector3::random_unit_vector(&mut **game_context.rng());
        }
        self.flee_direction.set(flee_direction);
        coward.add_panic_effect();
    }

    fn on_exit(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let game_object = owner.as_coward_mob().behavior_mob().game_object();
        if let Some(panic) = game_object.get_component::<PanicStatusEffect>() {
            game_object.remove_component(panic.as_ref());
        }
    }

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let coward = owner.as_coward_mob();
        let mob = coward.behavior_mob();
        let game_object = mob.game_object();
        self.timer.set(self.timer.get() + coward.delta_time());
        if let Some(rigid_body) = game_object.get_component::<RigidBody>() {
            let velocity = self
                .flee_direction
                .get()
                .multiply(mob.speed_total() * coward.panic_speed_multiplier);
            rigid_body.add_velocity(velocity);
        } else {
            warn!(
                "[CowardPanicMoveSkipped] {:?} has no RigidBody; skipping panic move",
                game_object.get_type()
            );
        }

        if self.timer.get() < coward.panic_duration {
            return;
        }

        coward.panic_cooldown_remaining.set(PANIC_COOLDOWN);
        let target = coward.objective_detector().detect(&game_object);
        let found = target.is_some();
        mob.set_target(target);
        if !found {
            mob.reset_target();
            coward.set_coward_idle();
            return;
        }

        coward.move_to_target_or_attack();
    }
}

// ---- the component impls ----

impl AsBehaviorMob for CowardMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

impl AsCowardMob for CowardMob {
    fn as_coward_mob(&self) -> &CowardMob {
        self
    }
}

impl Component for CowardMob {
    fn base(&self) -> &ComponentBase {
        self.behavior_mob().mob_base().component_base()
    }

    fn start(&self) {
        CowardMob::start(self);
    }

    fn update(&self) {
        CowardMob::update(self);
    }

    fn on_destroy(&self) {
        self.behavior_mob().on_destroy();
    }

    crate::behavior_mob_interfaces!();
}

impl Mob for CowardMob {
    fn mob_base(&self) -> &MobBase {
        self.behavior_mob().mob_base()
    }

    fn on_death(&self) {
        self.behavior_mob().on_death();
    }
}

crate::impl_mob_damageable!(CowardMob);
crate::impl_mob_traits!(CowardMob);
crate::impl_behavior_mob_traits!(CowardMob);
