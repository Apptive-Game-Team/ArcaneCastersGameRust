//! Port of `J/game/domain/object/component/mob/statemachine/attacker/BehaviorMob.java`.
//!
//! `BehaviorMob` is both a concrete component and the parent class of most mobs. The struct holds
//! the fields and the inherited methods; a subclass embeds it (directly or through its own parent
//! struct) and implements [`AsBehaviorMob`] to hand it out. `get_component::<dyn AsBehaviorMob>()`
//! is Java's `getComponent(BehaviorMob.class)`, which finds every subclass.
//!
//! A subclass whose Java class only adds a constructor uses [`impl_behavior_mob_component!`],
//! which writes the `Component`, `Mob`, `Damageable` and interface impls that forward to the
//! embedded `BehaviorMob`. A subclass that overrides `start`, `update`, `onDeath` and so on writes
//! those impls by hand and calls the `BehaviorMob` methods below as `super`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use tracing::{trace, warn};

use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::mob::detector::closest_enemy_detector::ClosestEnemyDetector;
use crate::game::domain::object::component::mob::detector::detector::{
    DETECTING_INTERVAL, Detector,
};
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::component::mob::directive::movement_directive::MovementDirective;
use crate::game::domain::object::component::mob::directive::rally_move_directive::RallyMoveDirective;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::pathfinder::flow_field_navigation::FlowFieldNavigation;
use crate::game::domain::object::component::mob::pathfinder::path_finder::{
    PathFinder, REACH_THRESHOLD,
};
use crate::game::domain::object::component::mob::pathfinder::simple_path_finder::SimplePathFinder;
use crate::game::domain::object::component::mob::statemachine::state_machine_mob::{
    State, StateMachineMob,
};
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::stat::Stat;
use crate::game::dto::{Master, Status};
use crate::game::util::combat_range;
use crate::game::util::interval_timer::IntervalTimer;

const DIVE_ALTITUDE_EPSILON: f32 = 1e-4;

/// `Predicate<GameObject> behavior`: the attack, run when the attack interval comes round with a
/// target in range. A closure that needs its own object captures it weakly, so the object (which
/// owns the mob, which owns the closure) is not a reference cycle.
pub type Behavior = Rc<dyn Fn(&GameObjectRef) -> bool>;

/// Java's `getComponent(BehaviorMob.class)`: implemented by `BehaviorMob` and every subclass, and
/// listed in their `component_interfaces!`.
pub trait AsBehaviorMob: Mob {
    fn as_behavior_mob(&self) -> &BehaviorMob;

    /// `attackRangeFor(target)`: the range this mob attacks `target` from. A mob that carries one
    /// weapon uses the same range for every target; a mob with separate ground and air weapons
    /// overrides this so the move and attack states close in to the weapon the target calls for.
    fn attack_range_for(&self, _target: &GameObject) -> f32 {
        self.as_behavior_mob().get_attack_range()
    }

    fn try_attack_target(&self, target: &GameObjectRef) -> bool {
        self.as_behavior_mob().try_attack_target(target)
    }

    /// `isValidTarget(target)`, which a subclass may override. The default is
    /// [`BehaviorMob::super_is_valid_target`].
    fn is_valid_target(&self, target: Option<&GameObject>) -> bool {
        self.as_behavior_mob().super_is_valid_target(target)
    }

    /// `setState(next)`, which a subclass may override. The default is
    /// [`BehaviorMob::super_set_state`].
    fn set_state(&self, next: Rc<dyn State>) {
        self.as_behavior_mob().super_set_state(next);
    }

    /// `setIdle()`, which a subclass may override. The default is [`BehaviorMob::super_set_idle`].
    fn set_idle(&self) {
        self.as_behavior_mob().super_set_idle();
    }

    /// `setStun(duration)`, which a subclass may override. The default is
    /// [`BehaviorMob::super_set_stun`].
    fn set_stun(&self, duration: f32) {
        self.as_behavior_mob().super_set_stun(duration);
    }
}

pub struct BehaviorMob {
    state_machine: StateMachineMob,
    this: Weak<dyn AsBehaviorMob>,
    path_finder: RefCell<Rc<dyn PathFinder>>,
    detector: RefCell<Rc<dyn Detector>>,
    target: RefCell<Option<GameObjectRef>>,
    target_radius: Cell<f32>,
    rigid_body: RefCell<Option<Rc<RigidBody>>>,
    attack_interval: RefCell<Stat>,
    // 대상을 바꾸거나 추격해도 직전 공격의 쿨다운을 유지한다.
    attack_timer: Cell<f32>,
    attack_ready: Cell<bool>,
    attack_range: Cell<f32>,
    target_mask: i32,
    /// Whether engagement ignores the vertical gap to the target. A mob that dives from a hover
    /// height cannot close that gap before it commits, so testing it against the attack range
    /// would leave it circling above ground targets forever. It stays false for ground mobs, where
    /// the full cylindrical check costs nothing because both sides sit at y = 0.
    vertical_range_ignored: bool,
    observed_master: Cell<Option<Master>>,
    behavior: RefCell<Option<Behavior>>,
}

impl BehaviorMob {
    /// `new BehaviorMob(gameObject, maxHp, speed, targetMask, attackInterval, attackRange, behavior)`
    /// as a standalone component.
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
        behavior: Option<Behavior>,
    ) -> Rc<Self> {
        Self::new_with_vertical_range(
            game_object,
            max_hp,
            speed,
            target_mask,
            attack_interval,
            attack_range,
            behavior,
            false,
        )
    }

    /// The eight-argument constructor.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_vertical_range(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
        behavior: Option<Behavior>,
        vertical_range_ignored: bool,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            Self::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                attack_range,
                behavior,
                vertical_range_ignored,
            )
        })
    }

    /// The constructor body, for a subclass's own constructor. `this` is the outermost component
    /// from `Rc::new_cyclic`.
    #[allow(clippy::too_many_arguments)]
    pub fn build<T: AsBehaviorMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
        behavior: Option<Behavior>,
        vertical_range_ignored: bool,
    ) -> Self {
        let game_context = game_object.get_game_context();
        // Aerial mobs fly over obstacles, so only ground mobs path around them.
        let path_finder: Rc<dyn PathFinder> = if vertical_range_ignored {
            Rc::new(SimplePathFinder)
        } else {
            FlowFieldNavigation::of(&game_context)
        };
        RallyMoveDirective::register_factory(&game_context);
        let this_mob: Weak<dyn Mob> = this.clone();
        let this_behavior: Weak<dyn AsBehaviorMob> = this.clone();
        Self {
            state_machine: StateMachineMob::new(game_object, this_mob, max_hp, speed),
            this: this_behavior,
            path_finder: RefCell::new(path_finder),
            detector: RefCell::new(Rc::new(ClosestEnemyDetector::new(
                &game_context,
                target_mask,
            ))),
            target: RefCell::new(None),
            target_radius: Cell::new(0.0),
            rigid_body: RefCell::new(None),
            attack_interval: RefCell::new(Stat::new(attack_interval)),
            attack_timer: Cell::new(0.0),
            attack_ready: Cell::new(true),
            attack_range: Cell::new(attack_range),
            target_mask,
            vertical_range_ignored,
            observed_master: Cell::new(None),
            behavior: RefCell::new(behavior),
        }
    }

    // ---- accessors for subclasses (Java's package-private and protected fields) ----

    pub fn mob_base(&self) -> &MobBase {
        self.state_machine.mob_base()
    }

    pub fn state_machine(&self) -> &StateMachineMob {
        &self.state_machine
    }

    pub fn game_object(&self) -> GameObjectRef {
        self.mob_base().game_object()
    }

    /// The outermost component.
    pub fn this(&self) -> Rc<dyn AsBehaviorMob> {
        self.this
            .upgrade()
            .expect("behavior mob called after its component was dropped")
    }

    pub fn this_weak(&self) -> Weak<dyn AsBehaviorMob> {
        self.this.clone()
    }

    pub fn get_target(&self) -> Option<GameObjectRef> {
        self.target.borrow().clone()
    }

    pub fn set_target(&self, target: Option<GameObjectRef>) {
        *self.target.borrow_mut() = target;
    }

    pub fn get_target_radius(&self) -> f32 {
        self.target_radius.get()
    }

    pub fn set_target_radius(&self, target_radius: f32) {
        self.target_radius.set(target_radius);
    }

    pub fn get_rigid_body(&self) -> Option<Rc<RigidBody>> {
        self.rigid_body.borrow().clone()
    }

    pub fn set_rigid_body(&self, rigid_body: Option<Rc<RigidBody>>) {
        *self.rigid_body.borrow_mut() = rigid_body;
    }

    pub fn get_attack_interval(&self) -> &RefCell<Stat> {
        &self.attack_interval
    }

    pub fn get_attack_range(&self) -> f32 {
        self.attack_range.get()
    }

    pub fn set_attack_range(&self, attack_range: f32) {
        self.attack_range.set(attack_range);
    }

    pub fn get_target_mask(&self) -> i32 {
        self.target_mask
    }

    pub fn is_vertical_range_ignored(&self) -> bool {
        self.vertical_range_ignored
    }

    pub fn get_detector(&self) -> Rc<dyn Detector> {
        self.detector.borrow().clone()
    }

    pub fn set_detector(&self, detector: Rc<dyn Detector>) {
        *self.detector.borrow_mut() = detector;
    }

    pub fn get_path_finder(&self) -> Rc<dyn PathFinder> {
        self.path_finder.borrow().clone()
    }

    pub fn set_path_finder(&self, path_finder: Rc<dyn PathFinder>) {
        *self.path_finder.borrow_mut() = path_finder;
    }

    /// `setBehavior`.
    pub fn set_behavior(&self, behavior: Option<Behavior>) {
        *self.behavior.borrow_mut() = behavior;
    }

    pub fn get_behavior(&self) -> Option<Behavior> {
        self.behavior.borrow().clone()
    }

    pub fn reset_attack_cooldown(&self) {
        self.attack_timer.set(0.0);
        self.attack_ready.set(false);
    }

    // 쿨다운 중에는 현재 공격 상태를 유지하도록 true를 반환한다.
    pub fn try_attack_target(&self, target: &GameObjectRef) -> bool {
        let actor = self.game_object();
        actor.face_x(target.get_position().x - actor.get_position().x);
        let attack_interval = self.attack_interval.borrow().total();
        if !self.attack_ready.get() && self.attack_timer.get() < attack_interval {
            return true;
        }
        self.attack_timer.set(if self.attack_ready.get() {
            0.0
        } else {
            IntervalTimer::carry_over(
                self.attack_timer.get(),
                attack_interval,
                delta_time_of(self),
            )
        });
        self.attack_ready.set(false);
        let behavior = self.get_behavior().expect("behavior mob has no behavior");
        behavior(target)
    }

    /// `setState(next)`, dispatched to the outermost component as Java's virtual call is.
    pub fn set_state(&self, new_state: Rc<dyn State>) {
        match self.this.upgrade() {
            Some(this) => AsBehaviorMob::set_state(&*this, new_state),
            None => self.super_set_state(new_state),
        }
    }

    /// `StateMachineMob.setState`, what `super.setState(next)` reaches.
    pub fn super_set_state(&self, new_state: Rc<dyn State>) {
        self.state_machine.set_state(new_state);
    }

    pub fn is_in_state<S: State>(&self) -> bool {
        self.state_machine.is_in_state::<S>()
    }

    pub fn is_stunned(&self) -> bool {
        self.is_in_state::<StunState>()
    }

    pub fn speed_total(&self) -> f32 {
        self.mob_base().speed().borrow().total()
    }

    /// `setIdle()`, dispatched to the outermost component as Java's virtual call is.
    pub fn set_idle(&self) {
        match self.this.upgrade() {
            Some(this) => AsBehaviorMob::set_idle(&*this),
            None => self.super_set_idle(),
        }
    }

    /// `BehaviorMob.setIdle`: `setState(new IdleState())`.
    pub fn super_set_idle(&self) {
        self.set_state(Rc::new(IdleState::new(self.this.clone())));
    }

    /// `setState(new MoveState())`.
    pub fn set_move(&self) {
        self.set_state(Rc::new(MoveState::new(self.this.clone())));
    }

    /// `setState(new AttackState())`.
    pub fn set_attack(&self) {
        self.set_state(Rc::new(AttackState::new(self.this.clone())));
    }

    /// `setStun(duration)`, dispatched to the outermost component as Java's virtual call is.
    pub fn set_stun(&self, duration: f32) {
        match self.this.upgrade() {
            Some(this) => AsBehaviorMob::set_stun(&*this, duration),
            None => self.super_set_stun(duration),
        }
    }

    /// `BehaviorMob.setStun`: `setState(new StunState(duration))`.
    pub fn super_set_stun(&self, duration: f32) {
        self.set_state(Rc::new(StunState::new(self.this.clone(), duration)));
    }

    // ---- Java methods ----

    /// `onDeath()`.
    pub fn on_death(&self) {
        self.game_object().destroy();
    }

    /// `start()`.
    pub fn start(&self) {
        let game_object = self.game_object();
        self.observed_master.set(Some(game_object.get_master()));
        self.set_idle();
        self.set_rigid_body(game_object.get_component::<RigidBody>());
        let attack_range = self.attack_range.get();
        if attack_range > 0.0 {
            game_object.draw_circle(
                Vector3::ZERO,
                combat_range::reach_from(&game_object, attack_range),
                GizmoCategory::AttackRange,
            );
        }
    }

    /// `onDestroy()`, inherited from `StateMachineMob`.
    pub fn on_destroy(&self) {
        self.state_machine.on_destroy();
    }

    pub fn reset_target(&self) {
        self.set_target(None);
        self.target_radius.set(0.0);
    }

    /// `isValidTarget(target)`, dispatched to the outermost component as Java's virtual call is.
    pub fn is_valid_target(&self, target: Option<&GameObject>) -> bool {
        match self.this.upgrade() {
            Some(this) => this.is_valid_target(target),
            None => self.super_is_valid_target(target),
        }
    }

    /// `BehaviorMob.isValidTarget`, what `super.isValidTarget(target)` reaches.
    pub fn super_is_valid_target(&self, target: Option<&GameObject>) -> bool {
        let Some(target) = target else {
            return false;
        };
        target.get_status() != Status::Destroyed
            && target_relation::can_attack(&self.game_object(), target)
            && (TargetMask::of(target) & self.target_mask) != 0
    }

    fn is_current_target_valid(&self) -> bool {
        let target = self.get_target();
        self.is_valid_target(target.as_deref())
    }

    /// The directive with the highest priority that currently has a move target, with ties going
    /// to the one added first. This runs every frame for every mob and the component list is
    /// usually empty, so it is a plain scan.
    ///
    /// The scan reaches getMoveTarget on a different set of directives than a sort would, which
    /// is safe because the implementations are pure reads - RallyMoveDirective only inspects its
    /// rally target's status and position. A candidate is only asked for a target once it beats
    /// the best priority seen so far, and an equal priority never displaces an earlier candidate.
    pub fn resolve_highest_priority_directive(&self) -> Option<Rc<dyn MovementDirective>> {
        let game_object = self.game_object();
        let directives = game_object.get_components::<dyn MovementDirective>();
        let mut best: Option<Rc<dyn MovementDirective>> = None;
        for candidate in directives {
            if let Some(best) = &best {
                if candidate.priority() <= best.priority() {
                    continue;
                }
            }
            if candidate.get_move_target(&game_object).is_none() {
                continue;
            }
            best = Some(candidate);
        }
        best
    }

    fn first_circle_radius_of(target: &GameObject) -> f32 {
        // Java: target.getFirstCircleCollider().get().getRadius(), which throws without one.
        target
            .get_first_circle_collider()
            .and_then(|collider| collider.as_circle().map(CircleCollider::get_radius))
            .expect("target has no circle collider")
    }

    /// Sets the target and its radius, as Java does in every place it picks one.
    pub fn take_target(&self, target: GameObjectRef) {
        self.target_radius
            .set(Self::first_circle_radius_of(&target));
        self.set_target(Some(target));
    }

    /// `update()`.
    pub fn update(&self) {
        self.attack_timer
            .set(self.attack_timer.get() + delta_time_of(self));
        let game_object = self.game_object();
        // 감전 중에는 집결 명령이 기절 상태를 이동으로 덮어쓰지 않도록 한다.
        if self.is_stunned() {
            self.state_machine.update();
            return;
        }
        match self.observed_master.get() {
            None => self.observed_master.set(Some(game_object.get_master())),
            Some(observed) if observed != game_object.get_master() => {
                self.observed_master.set(Some(game_object.get_master()));
                self.reset_target();
                self.set_idle();
            }
            Some(_) => {}
        }

        if let Some(active_directive) = self
            .resolve_highest_priority_directive()
            .filter(|directive| directive.suppress_combat())
        {
            let detector = self.get_detector();
            let directive_combat_target = detector.detect_with(&game_object, &|candidate| {
                active_directive.allows_combat_target(&game_object, candidate)
            });

            if let Some(directive_combat_target) = directive_combat_target {
                let same_target = self
                    .get_target()
                    .is_some_and(|target| Rc::ptr_eq(&target, &directive_combat_target));
                let should_enter_combat = !same_target
                    || !(self.is_in_state::<MoveState>() || self.is_in_state::<AttackState>());
                if should_enter_combat {
                    self.take_target(directive_combat_target);
                    self.set_move();
                }
            } else if !self.is_in_state::<DirectiveMoveState>() {
                self.reset_target();
                self.set_state(Rc::new(DirectiveMoveState::new(
                    self.this.clone(),
                    active_directive,
                )));
            }
        }

        self.state_machine.update();
    }

    /// Whether the current target sits within `range`. See `vertical_range_ignored` for why
    /// aerial mobs drop the vertical term of the check.
    pub fn within_attack_range(&self, range: f32) -> bool {
        let Some(target) = self.get_target() else {
            return false;
        };
        let game_object = self.game_object();
        if self.vertical_range_ignored {
            return combat_range::horizontal_edge_distance(&game_object, &target) <= range as f64;
        }
        combat_range::contains(&game_object, &target, range as f64)
    }

    /// Progress of a dive that started at `start_pos` and ends at `target_y`, in the range
    /// `Vector3::lerp` accepts. A target at the diver's own altitude leaves nothing to descend,
    /// and dividing by that zero gap yields NaN, which a clamp does not filter out.
    pub fn dive_progress(&self, start_pos: Vector3, target_y: f32) -> f32 {
        let altitude_gap = target_y - start_pos.y;
        if altitude_gap.abs() <= DIVE_ALTITUDE_EPSILON {
            return 1.0;
        }
        (self.game_object().get_position().y - start_pos.y) / altitude_gap
    }

    /// The path bookkeeping shared by the move and directive move states: drops the first point
    /// once it is reached and returns the point to walk toward, or `PathEnded` when the path is
    /// used up and the state must go back to idle.
    fn step_along(&self, path: &RefCell<Option<Vec<Vector3>>>) -> StepResult {
        let current_position = self.game_object().get_position().grounded();
        let mut path = path.borrow_mut();
        let Some(points) = path.as_mut() else {
            return StepResult::PathEnded;
        };
        if points.is_empty() {
            return StepResult::PathEnded;
        }
        if current_position.distance(points[0]) < REACH_THRESHOLD as f64 {
            points.remove(0);
            if points.is_empty() {
                return StepResult::PathEnded;
            }
        }
        StepResult::Next(points[0])
    }

    fn push_toward(&self, next_point: Vector3, skip_tag: &str) -> bool {
        let game_object = self.game_object();
        let current_position = game_object.get_position().grounded();
        let direction = next_point.subtract(current_position).grounded().normalize();
        let velocity = direction.multiply(self.speed_total());

        let Some(rigid_body) = self.get_rigid_body() else {
            warn!(
                "[{}] {:?} has no RigidBody; skipping {}",
                skip_tag,
                game_object.get_type(),
                if skip_tag == "MobMoveSkipped" {
                    "move update"
                } else {
                    "directive move"
                }
            );
            return false;
        };
        game_object.face_x(velocity.x);
        rigid_body.add_velocity(velocity);
        true
    }

    fn find_path_to(&self, destination: Vector3) -> Vec<Vector3> {
        let path_finder = self.get_path_finder();
        path_finder.find_path(
            self.game_object().get_position().grounded(),
            destination.grounded(),
        )
    }
}

enum StepResult {
    PathEnded,
    Next(Vector3),
}

fn delta_time_of(mob: &BehaviorMob) -> f32 {
    mob.mob_base()
        .component_base()
        .game_context()
        .get_delta_time()
}

// ---- states ----

pub struct StunState {
    owner: Weak<dyn AsBehaviorMob>,
    duration: f32,
    timer: Cell<f32>,
}

impl StunState {
    pub fn new(owner: Weak<dyn AsBehaviorMob>, duration: f32) -> Self {
        Self {
            owner,
            duration,
            timer: Cell::new(0.0),
        }
    }
}

impl State for StunState {
    fn on_enter(&self) {}

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let mob = owner.as_behavior_mob();
        self.timer.set(self.timer.get() + delta_time_of(mob));
        if self.timer.get() > self.duration {
            mob.set_idle();
        }
    }
}

pub struct IdleState {
    owner: Weak<dyn AsBehaviorMob>,
    timer: Cell<f32>,
}

impl IdleState {
    pub fn new(owner: Weak<dyn AsBehaviorMob>) -> Self {
        Self {
            owner,
            timer: Cell::new(0.0),
        }
    }
}

impl State for IdleState {
    fn on_enter(&self) {
        self.timer.set((DETECTING_INTERVAL + 1) as f32);
    }

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let mob = owner.as_behavior_mob();
        self.timer.set(self.timer.get() + delta_time_of(mob));
        if self.timer.get() > DETECTING_INTERVAL as f32 {
            let detector = mob.get_detector();
            let target = detector.detect(&mob.game_object());
            if let Some(target) = target {
                mob.take_target(target);
                mob.set_move();
                return;
            }
            mob.set_target(None);
            self.timer.set(0.0);
        }
    }
}

pub struct MoveState {
    owner: Weak<dyn AsBehaviorMob>,
    timer: Cell<f32>,
    path: RefCell<Option<Vec<Vector3>>>,
}

impl MoveState {
    pub fn new(owner: Weak<dyn AsBehaviorMob>) -> Self {
        Self {
            owner,
            timer: Cell::new(0.0),
            path: RefCell::new(None),
        }
    }
}

impl State for MoveState {
    fn on_enter(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let mob = owner.as_behavior_mob();
        if !mob.is_current_target_valid() {
            mob.reset_target();
            mob.set_idle();
            return;
        }
        let Some(target) = mob.get_target() else {
            return;
        };
        let path = mob.find_path_to(target.get_position());
        *self.path.borrow_mut() = Some(path);
    }

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let mob = owner.as_behavior_mob();
        let path_missing = self.path.borrow().as_ref().is_none_or(Vec::is_empty);
        if !mob.is_current_target_valid() || path_missing {
            mob.reset_target();
            mob.set_idle();
            return;
        }

        // Range is checked before the path bookkeeping: a mob that walks onto the last path point
        // would otherwise drop back to idle without ever testing whether it can attack.
        let attack_range = mob.get_target().map_or_else(
            || mob.get_attack_range(),
            |target| owner.attack_range_for(&target),
        );
        if mob.within_attack_range((attack_range - 0.1).max(0.0)) {
            mob.set_attack();
            return;
        }

        trace!("State : MoveState");
        let StepResult::Next(_) = mob.step_along(&self.path) else {
            mob.set_idle();
            return;
        };

        self.timer.set(self.timer.get() + delta_time_of(mob));
        if self.timer.get() > DETECTING_INTERVAL as f32 {
            let game_object = mob.game_object();
            let new_target = mob.get_detector().detect(&game_object);
            if let Some(new_target) = new_target {
                let same = mob
                    .get_target()
                    .is_some_and(|target| Rc::ptr_eq(&target, &new_target));
                if !same {
                    let position = new_target.get_position();
                    mob.take_target(new_target);
                    let path = mob.find_path_to(position);
                    let empty = path.is_empty();
                    *self.path.borrow_mut() = Some(path);
                    if empty {
                        return;
                    }
                }
            }
            self.timer.set(0.0);
        }

        let Some(next_point) = self
            .path
            .borrow()
            .as_ref()
            .and_then(|points| points.first().copied())
        else {
            return;
        };
        if !mob.push_toward(next_point, "MobMoveSkipped") {
            mob.set_idle();
        }
    }
}

pub struct DirectiveMoveState {
    owner: Weak<dyn AsBehaviorMob>,
    directive: RefCell<Rc<dyn MovementDirective>>,
    destination: Cell<Option<Vector3>>,
    path: RefCell<Option<Vec<Vector3>>>,
    timer: Cell<f32>,
}

impl DirectiveMoveState {
    pub fn new(owner: Weak<dyn AsBehaviorMob>, directive: Rc<dyn MovementDirective>) -> Self {
        Self {
            owner,
            directive: RefCell::new(directive),
            destination: Cell::new(None),
            path: RefCell::new(None),
            timer: Cell::new(0.0),
        }
    }

    fn update_destination(&self, mob: &BehaviorMob) {
        let directive = self.directive.borrow().clone();
        let Some(move_target) = directive.get_move_target(&mob.game_object()) else {
            self.destination.set(None);
            *self.path.borrow_mut() = None;
            return;
        };
        self.destination.set(Some(move_target));
        let path = mob.find_path_to(move_target);
        *self.path.borrow_mut() = Some(path);
    }
}

impl State for DirectiveMoveState {
    fn on_enter(&self) {
        if let Some(owner) = self.owner.upgrade() {
            self.update_destination(owner.as_behavior_mob());
        }
    }

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let mob = owner.as_behavior_mob();
        self.timer.set(self.timer.get() + delta_time_of(mob));
        if self.timer.get() > DETECTING_INTERVAL as f32 {
            let latest_directive = mob
                .resolve_highest_priority_directive()
                .filter(|directive| directive.suppress_combat());
            let Some(latest_directive) = latest_directive else {
                mob.set_idle();
                return;
            };
            *self.directive.borrow_mut() = latest_directive;
            self.update_destination(mob);
            self.timer.set(0.0);
        }

        let Some(destination) = self.destination.get() else {
            mob.set_idle();
            return;
        };

        let arrival_distance = self.directive.borrow().get_arrival_distance();
        if mob.game_object().get_position().distance(destination) <= arrival_distance as f64 {
            return;
        }

        let path_missing = self.path.borrow().as_ref().is_none_or(Vec::is_empty);
        if path_missing {
            mob.set_idle();
            return;
        }

        let StepResult::Next(next_point) = mob.step_along(&self.path) else {
            mob.set_idle();
            return;
        };
        if !mob.push_toward(next_point, "MobDirectiveMoveSkipped") {
            mob.set_idle();
        }
    }
}

pub struct AttackState {
    owner: Weak<dyn AsBehaviorMob>,
}

impl AttackState {
    pub fn new(owner: Weak<dyn AsBehaviorMob>) -> Self {
        Self { owner }
    }
}

impl State for AttackState {
    fn on_enter(&self) {}

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let mob = owner.as_behavior_mob();
        if !mob.is_current_target_valid() {
            mob.reset_target();
            mob.set_idle();
            return;
        }
        let attack_range = mob.get_target().map_or_else(
            || mob.get_attack_range(),
            |target| owner.attack_range_for(&target),
        );
        if !mob.within_attack_range(attack_range) {
            mob.set_move();
        } else {
            let Some(target) = mob.get_target() else {
                return;
            };
            if !owner.try_attack_target(&target) {
                mob.set_idle();
            }
        }
    }
}

// ---- the component impls ----

/// Implements `StunnableBehavior` and `IntervalAttacker` for a `BehaviorMob` class through its
/// [`AsBehaviorMob`] impl.
#[macro_export]
macro_rules! impl_behavior_mob_traits {
    ($ty:ty) => {
        impl $crate::game::domain::object::component::mob_status_hooks::StunnableBehavior for $ty {
            fn set_stun(&self, duration: f32) {
                $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob::as_behavior_mob(self)
                    .set_stun(duration);
            }

            fn set_idle(&self) {
                $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob::as_behavior_mob(self)
                    .set_idle();
            }

            fn get_attack_interval(
                &self,
            ) -> &::std::cell::RefCell<$crate::game::domain::stat::Stat> {
                $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob::as_behavior_mob(self)
                    .get_attack_interval()
            }
        }

        impl $crate::game::domain::object::component::interval_attacker::IntervalAttacker for $ty {
            fn get_attack_interval(
                &self,
            ) -> &::std::cell::RefCell<$crate::game::domain::stat::Stat> {
                $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob::as_behavior_mob(self)
                    .get_attack_interval()
            }
        }
    };
}

/// The interface list of a `BehaviorMob` class, for `component_interfaces!`. Extra traits (for
/// example `FrenzyImmune`, `PveObjectiveTarget`, `Collidable`) follow the type name.
#[macro_export]
macro_rules! behavior_mob_interfaces {
    ($($extra:path),* $(,)?) => {
        $crate::component_interfaces!(
            $crate::game::domain::object::component::mob::mob::Mob,
            $crate::game::domain::object::component::damageable::Damageable,
            $crate::game::domain::object::component::mob_status_hooks::SpeedHolder,
            $crate::game::domain::object::component::gauge_component::GaugeComponent,
            $crate::game::domain::pve::pve_health_mob::PveHealthMob,
            $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob,
            $crate::game::domain::object::component::mob_status_hooks::StunnableBehavior,
            $crate::game::domain::object::component::interval_attacker::IntervalAttacker
            $(, $extra)*
        );
    };
}

/// Everything a `BehaviorMob` subclass that adds nothing but a constructor needs: `Component`
/// (start, update and onDestroy of `BehaviorMob`), `Mob` (`onDeath` destroys the object),
/// `Damageable`, the common mob interfaces, `StunnableBehavior` and `IntervalAttacker`. The type
/// must implement [`AsBehaviorMob`] itself.
#[macro_export]
macro_rules! impl_behavior_mob_component {
    ($ty:ty) => {
        impl $crate::game::domain::object::component::component::Component for $ty {
            fn base(&self) -> &$crate::game::domain::object::component::component::ComponentBase {
                $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob::as_behavior_mob(self)
                    .mob_base()
                    .component_base()
            }

            fn start(&self) {
                $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob::as_behavior_mob(self)
                    .start();
            }

            fn update(&self) {
                $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob::as_behavior_mob(self)
                    .update();
            }

            fn on_destroy(&self) {
                $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob::as_behavior_mob(self)
                    .on_destroy();
            }

            $crate::behavior_mob_interfaces!();
        }

        impl $crate::game::domain::object::component::mob::mob::Mob for $ty {
            fn mob_base(&self) -> &$crate::game::domain::object::component::mob::mob::MobBase {
                $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob::as_behavior_mob(self)
                    .mob_base()
            }

            fn on_death(&self) {
                $crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob::as_behavior_mob(self)
                    .on_death();
            }
        }

        $crate::impl_mob_damageable!($ty);
        $crate::impl_mob_traits!($ty);
        $crate::impl_behavior_mob_traits!($ty);
    };
}

impl AsBehaviorMob for BehaviorMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self
    }
}

crate::impl_behavior_mob_component!(BehaviorMob);
