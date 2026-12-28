//! Port of `J/game/domain/object/component/mob/statemachine/attacker/StormStagMob.java`.
//!
//! `StormStagMob` extends `StateMachineMob` directly and has no subclass, so its states hold the
//! concrete type weakly.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use tracing::warn;

use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::effect::statuseffect::base_status_effect::BaseStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::panic_status_effect::PanicStatusEffect;
use crate::game::domain::object::component::effect::statuseffect::stun_status_effect::StunStatusEffect;
use crate::game::domain::object::component::mob::detector::detector::{
    DETECTING_INTERVAL, Detector,
};
use crate::game::domain::object::component::mob::detector::priority_enemy_detector::PriorityEnemyDetector;
use crate::game::domain::object::component::mob::detector::target_category::TargetCategory;
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::movement_speed_tracker::MovementSpeedTracker;
use crate::game::domain::object::component::mob::pathfinder::flow_field_navigation::FlowFieldNavigation;
use crate::game::domain::object::component::mob::pathfinder::path_finder::PathFinder;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::mob::statemachine::state_machine_mob::{
    State, StateMachineMob,
};
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::{Effect, Status};
use crate::game::util::combat_range;

const PANIC_COOLDOWN: f32 = 10.0;
const PANIC_SPEED_MULTIPLIER: f32 = 1.25;
const IMPACT_RANGE: f32 = 0.05;
const WAYPOINT_REACH_EPSILON: f64 = 1e-4_f32 as f64;
const ELECTRIC_HIT_DURATION: f32 = 0.2;
const ELECTRIC_HIT_PROJECTILE: &str = "ElectricShot";
const OBJECTIVE_PRIORITY: [TargetCategory; 3] = [
    TargetCategory::Unit,
    TargetCategory::Building,
    TargetCategory::Player,
];
const THREAT_PRIORITY: [TargetCategory; 2] = [TargetCategory::Unit, TargetCategory::Player];
const DAMAGE_MULTIPLIER: [f32; 5] = [0.0, 1.0, 1.25, 1.5, 2.0];

/// Java's `Math.round(float)`: the closest int, ties rounding up.
fn java_round(value: f32) -> i32 {
    (value + 0.5).floor() as i32
}

pub struct StormStagMob {
    state_machine: StateMachineMob,
    this: Weak<StormStagMob>,
    target_mask: i32,
    damage: i32,
    acceleration: f32,
    detection_range: f32,
    panic_duration: f32,

    objective_detector: RefCell<Option<Rc<PriorityEnemyDetector>>>,
    threat_detector: RefCell<Option<Rc<PriorityEnemyDetector>>>,
    rigid_body: RefCell<Option<Rc<RigidBody>>>,
    speed_tracker: RefCell<Option<Rc<MovementSpeedTracker>>>,
    target: RefCell<Option<GameObjectRef>>,
    panic_cooldown_remaining: Cell<f32>,
}

impl StormStagMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        max_speed: f32,
        target_mask: i32,
        damage: i32,
        acceleration: f32,
        detection_range: f32,
        panic_duration: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let this_mob: Weak<dyn Mob> = this.clone();
            Self {
                state_machine: StateMachineMob::new(game_object, this_mob, max_hp, max_speed),
                this: this.clone(),
                target_mask,
                damage,
                acceleration,
                detection_range,
                panic_duration,
                objective_detector: RefCell::new(None),
                threat_detector: RefCell::new(None),
                rigid_body: RefCell::new(None),
                speed_tracker: RefCell::new(None),
                target: RefCell::new(None),
                panic_cooldown_remaining: Cell::new(0.0),
            }
        })
    }

    // ---- accessors (the Java tests reach these fields by reflection) ----

    pub fn state_machine(&self) -> &StateMachineMob {
        &self.state_machine
    }

    pub fn get_objective_detector(&self) -> Option<Rc<PriorityEnemyDetector>> {
        self.objective_detector.borrow().clone()
    }

    pub fn get_threat_detector(&self) -> Option<Rc<PriorityEnemyDetector>> {
        self.threat_detector.borrow().clone()
    }

    pub fn get_target(&self) -> Option<GameObjectRef> {
        self.target.borrow().clone()
    }

    pub fn set_target(&self, target: Option<GameObjectRef>) {
        *self.target.borrow_mut() = target;
    }

    pub fn get_panic_cooldown_remaining(&self) -> f32 {
        self.panic_cooldown_remaining.get()
    }

    pub fn set_panic_cooldown_remaining(&self, remaining: f32) {
        self.panic_cooldown_remaining.set(remaining);
    }

    pub fn set_state(&self, state: Rc<dyn State>) {
        self.state_machine.set_state(state);
    }

    /// `new TargetSearchState()`.
    pub fn target_search_state(&self) -> Rc<dyn State> {
        Rc::new(TargetSearchState::new(self.this.clone()))
    }

    /// `new ChargeState()`.
    pub fn charge_state(&self) -> Rc<dyn State> {
        Rc::new(ChargeState::new(self.this.clone()))
    }

    /// `new PanicState(threat)`.
    pub fn panic_state(&self, threat: GameObjectRef) -> Rc<dyn State> {
        Rc::new(PanicState::new(self.this.clone(), threat))
    }

    fn game_object(&self) -> GameObjectRef {
        self.state_machine.mob_base().game_object()
    }

    fn delta_time(&self) -> f32 {
        self.state_machine
            .mob_base()
            .component_base()
            .game_context()
            .get_delta_time()
    }

    fn speed_total(&self) -> f32 {
        self.state_machine.mob_base().speed().borrow().total()
    }

    fn speed_tracker(&self) -> Rc<MovementSpeedTracker> {
        // Java dereferences the field and throws when the object has no tracker.
        self.speed_tracker
            .borrow()
            .clone()
            .expect("StormStagMob has no MovementSpeedTracker")
    }

    fn get_rigid_body(&self) -> Option<Rc<RigidBody>> {
        self.rigid_body.borrow().clone()
    }

    // ---- Java methods ----

    /// `start()`.
    pub fn start(&self) {
        let game_object = self.game_object();
        *self.rigid_body.borrow_mut() = game_object.get_component::<RigidBody>();
        *self.speed_tracker.borrow_mut() = game_object.get_component::<MovementSpeedTracker>();
        let game_context = game_object.get_game_context();
        *self.objective_detector.borrow_mut() = Some(Rc::new(PriorityEnemyDetector::new(
            &game_context,
            self.target_mask,
            f64::MAX,
            OBJECTIVE_PRIORITY.to_vec(),
        )));
        *self.threat_detector.borrow_mut() = Some(Rc::new(PriorityEnemyDetector::new(
            &game_context,
            self.target_mask,
            self.detection_range as f64,
            THREAT_PRIORITY.to_vec(),
        )));
        self.set_state(self.target_search_state());
    }

    /// `update()`.
    pub fn update(&self) {
        if self.game_object().has_component::<StunStatusEffect>() {
            self.mob_base().update();
            return;
        }
        if self.panic_cooldown_remaining.get() > 0.0 {
            self.panic_cooldown_remaining
                .set((self.panic_cooldown_remaining.get() - self.delta_time()).max(0.0));
        }
        self.state_machine.update();
    }

    fn is_valid_target(&self, candidate: Option<&GameObject>) -> bool {
        let Some(candidate) = candidate else {
            return false;
        };
        candidate.get_status() != Status::Destroyed
            && target_relation::can_attack(&self.game_object(), candidate)
    }

    fn detect_threat(&self) -> Option<GameObjectRef> {
        if self.panic_cooldown_remaining.get() > 0.0 {
            return None;
        }
        let threat_detector = self
            .threat_detector
            .borrow()
            .clone()
            .expect("StormStagMob used before start()");
        threat_detector.detect(&self.game_object())
    }

    fn detect_objective(&self) -> Option<GameObjectRef> {
        let objective_detector = self
            .objective_detector
            .borrow()
            .clone()
            .expect("StormStagMob used before start()");
        objective_detector.detect(&self.game_object())
    }

    fn add_panic_effect(&self) {
        let game_object = self.game_object();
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

    fn remove_panic_effect(&self) {
        let game_object = self.game_object();
        if let Some(panic) = game_object.get_component::<PanicStatusEffect>() {
            game_object.remove_component(panic.as_ref());
        }
        // Java: getComponentsToAdd().removeIf(PanicStatusEffect.class::isInstance). GameObject
        // has no way to drop a pending component, so the pending effect is queued for removal
        // instead: the next flush starts it, runs its onDestroy and drops it in the same call.
        for pending in game_object.get_components_to_add_of::<PanicStatusEffect>() {
            game_object.remove_component(pending.as_ref());
        }
        game_object.remove_effect(Effect::Panic);
    }

    fn impact_current_target(&self) {
        let target = self.get_target();
        self.impact_target(target);
    }

    fn impact_target(&self, impact_target: Option<GameObjectRef>) {
        let Some(impact_target) = impact_target.filter(|target| self.is_valid_target(Some(target)))
        else {
            self.set_state(self.target_search_state());
            return;
        };

        let Some(damageable) = impact_target.get_component::<dyn Damageable>() else {
            self.set_state(self.target_search_state());
            return;
        };

        let game_object = self.game_object();
        let tier = self.speed_tracker().get_tier();
        let impact_damage = java_round(self.damage as f32 * DAMAGE_MULTIPLIER[tier as usize]);
        if tier >= 3 {
            // Java aims the projection at the charge target, not at the object it hit.
            let target = self
                .get_target()
                .expect("StormStagMob projection without a target");
            projection::create_projection(
                &game_object.get_game_context(),
                &game_object,
                &target,
                ELECTRIC_HIT_PROJECTILE,
                ELECTRIC_HIT_DURATION,
            );
        }
        damageable.on_damaged(
            AttackInfo::with_elements(impact_damage, game_object.element_total())
                .with_attacker(&game_object),
        );
        game_object.set_status(Status::Attack);
        self.set_target(Some(impact_target.clone()));
        self.set_state(self.panic_state(impact_target));
    }
}

// ---- states ----

pub struct TargetSearchState {
    owner: Weak<StormStagMob>,
    timer: Cell<f32>,
}

impl TargetSearchState {
    pub fn new(owner: Weak<StormStagMob>) -> Self {
        Self {
            owner,
            timer: Cell::new(0.0),
        }
    }
}

impl State for TargetSearchState {
    fn on_enter(&self) {
        let Some(mob) = self.owner.upgrade() else {
            return;
        };
        mob.set_target(None);
        mob.speed_tracker().reset();
        mob.game_object().set_status(Status::Idle);
        self.timer.set(DETECTING_INTERVAL as f32);
    }

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(mob) = self.owner.upgrade() else {
            return;
        };
        self.timer.set(self.timer.get() + mob.delta_time());
        if self.timer.get() < DETECTING_INTERVAL as f32 {
            return;
        }

        if let Some(threat) = mob.detect_threat() {
            mob.set_state(mob.panic_state(threat));
            return;
        }

        let target = mob.detect_objective();
        let found = target.is_some();
        mob.set_target(target);
        if found {
            mob.set_state(mob.charge_state());
            return;
        }
        self.timer.set(0.0);
    }
}

pub struct ChargeState {
    owner: Weak<StormStagMob>,
    current_speed: Cell<f32>,
    threat_timer: Cell<f32>,
    path_timer: Cell<f32>,
    path: RefCell<Vec<Vector3>>,
}

impl ChargeState {
    pub fn new(owner: Weak<StormStagMob>) -> Self {
        Self {
            owner,
            current_speed: Cell::new(0.0),
            threat_timer: Cell::new(0.0),
            path_timer: Cell::new(0.0),
            path: RefCell::new(Vec::new()),
        }
    }
}

impl State for ChargeState {
    fn on_enter(&self) {
        let Some(mob) = self.owner.upgrade() else {
            return;
        };
        self.current_speed.set(0.0);
        self.threat_timer.set(DETECTING_INTERVAL as f32);
        self.path_timer.set(0.0);
        self.path.borrow_mut().clear();
        mob.speed_tracker().begin();
        mob.game_object().set_status(Status::Move);
    }

    fn on_exit(&self) {
        if let Some(mob) = self.owner.upgrade() {
            mob.speed_tracker().reset();
        }
    }

    fn on_update(&self) {
        let Some(mob) = self.owner.upgrade() else {
            return;
        };
        let target = mob.get_target();
        let Some(target) = target.filter(|target| mob.is_valid_target(Some(target))) else {
            mob.set_state(mob.target_search_state());
            return;
        };

        self.threat_timer
            .set(self.threat_timer.get() + mob.delta_time());
        if self.threat_timer.get() >= DETECTING_INTERVAL as f32 {
            if let Some(threat) = mob.detect_threat() {
                mob.set_state(mob.panic_state(threat));
                return;
            }
            self.threat_timer.set(0.0);
        }

        let game_object = mob.game_object();
        if combat_range::contains(&game_object, &target, IMPACT_RANGE as f64) {
            mob.impact_current_target();
            return;
        }

        let Some(rigid_body) = mob.get_rigid_body() else {
            warn!(
                "[StormStagChargeSkipped] {:?} has no RigidBody",
                game_object.get_type()
            );
            mob.set_state(mob.target_search_state());
            return;
        };

        let delta_time = mob.delta_time();
        let current_position = game_object.get_position().grounded();
        self.path_timer.set(self.path_timer.get() + delta_time);
        if self.path.borrow().is_empty() || self.path_timer.get() >= DETECTING_INTERVAL as f32 {
            let path = FlowFieldNavigation::of(&game_object.get_game_context())
                .find_path(current_position, target.get_position().grounded());
            *self.path.borrow_mut() = path;
            self.path_timer.set(0.0);
        }
        if self.path.borrow().is_empty() {
            mob.set_state(mob.target_search_state());
            return;
        }
        self.current_speed.set(
            mob.speed_total()
                .min(self.current_speed.get() + mob.acceleration * delta_time),
        );
        follow_path(
            &self.path,
            current_position,
            &rigid_body,
            self.current_speed.get(),
            delta_time,
        );
    }
}

fn follow_path(
    path: &RefCell<Vec<Vector3>>,
    position: Vector3,
    body: &RigidBody,
    speed: f32,
    delta: f32,
) {
    if delta <= 0.0 {
        return;
    }
    let mut path = path.borrow_mut();
    // 경유점을 일찍 넘기면 장애물 모서리를 가로지른다.
    while path.len() > 1 && position.distance(path[0]) <= WAYPOINT_REACH_EPSILON {
        path.remove(0);
    }
    let waypoint = path.first().copied();
    drop(path);
    if let Some(waypoint) = waypoint {
        let offset = waypoint.subtract(position);
        let step_speed = speed.min(position.distance(waypoint) as f32 / delta);
        body.game_object().face_x(offset.x);
        body.add_velocity(offset.normalize().multiply(step_speed));
    }
}

pub struct PanicState {
    owner: Weak<StormStagMob>,
    threat: GameObjectRef,
    path: RefCell<Vec<Vector3>>,
    path_timer: Cell<f32>,
    timer: Cell<f32>,
}

impl PanicState {
    pub fn new(owner: Weak<StormStagMob>, threat: GameObjectRef) -> Self {
        Self {
            owner,
            threat,
            path: RefCell::new(Vec::new()),
            path_timer: Cell::new(DETECTING_INTERVAL as f32),
            timer: Cell::new(0.0),
        }
    }
}

impl State for PanicState {
    fn on_enter(&self) {
        let Some(mob) = self.owner.upgrade() else {
            return;
        };
        mob.speed_tracker().reset();
        self.timer.set(0.0);
        let game_object = mob.game_object();
        mob.add_panic_effect();
        game_object.set_status(Status::Hindered);
    }

    fn on_exit(&self) {
        if let Some(mob) = self.owner.upgrade() {
            mob.remove_panic_effect();
        }
    }

    fn on_update(&self) {
        let Some(mob) = self.owner.upgrade() else {
            return;
        };
        let delta = mob.delta_time();
        let speed = mob.speed_total() * PANIC_SPEED_MULTIPLIER;
        let object = mob.game_object();
        let position = object.get_position().grounded();
        self.path_timer.set(self.path_timer.get() + delta);
        if self.path_timer.get() >= DETECTING_INTERVAL as f32 {
            let route = FlowFieldNavigation::of(&object.get_game_context()).escape_path(
                position,
                self.threat.get_position().grounded(),
                speed * (mob.panic_duration - self.timer.get()),
                combat_range::radius_of(&object),
            );
            *self.path.borrow_mut() = route;
            self.path_timer.set(0.0);
        }
        if let Some(body) = mob.get_rigid_body() {
            follow_path(&self.path, position, &body, speed, delta);
        }
        self.timer.set(self.timer.get() + delta);
        if self.timer.get() < mob.panic_duration {
            return;
        }

        mob.panic_cooldown_remaining.set(PANIC_COOLDOWN);
        mob.set_state(mob.target_search_state());
    }
}

// ---- the component impls ----

impl Collidable for StormStagMob {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        if self.game_object().has_component::<StunStatusEffect>()
            || !self.state_machine.is_in_state::<ChargeState>()
            || !self.is_valid_target(Some(other_object))
            || other_object.get_component::<dyn Damageable>().is_none()
        {
            return;
        }

        self.impact_target(Some(other_object.clone()));
    }
}

impl Component for StormStagMob {
    fn base(&self) -> &ComponentBase {
        self.state_machine.mob_base().component_base()
    }

    fn start(&self) {
        StormStagMob::start(self);
    }

    fn update(&self) {
        StormStagMob::update(self);
    }

    fn on_destroy(&self) {
        self.state_machine.on_destroy();
    }

    crate::component_interfaces!(
        Mob,
        Damageable,
        crate::game::domain::object::component::mob_status_hooks::SpeedHolder,
        crate::game::domain::object::component::gauge_component::GaugeComponent,
        crate::game::domain::pve::pve_health_mob::PveHealthMob,
        Collidable
    );
}

impl Mob for StormStagMob {
    fn mob_base(&self) -> &MobBase {
        self.state_machine.mob_base()
    }

    fn on_death(&self) {
        self.game_object().destroy();
    }
}

crate::impl_mob_damageable!(StormStagMob);
crate::impl_mob_traits!(StormStagMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
    use crate::game::domain::object::component::mob::simple::player_health_component::PlayerHealthComponent;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, TestMob, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    struct Fixture {
        context: Rc<GameContext>,
        stag: GameObjectRef,
        mob: Rc<StormStagMob>,
    }

    // Java mocks the stag; here it is a detached object with a rigid body and a speed tracker.
    fn set_up() -> Fixture {
        let context = context();
        context.set_delta_time(0.05);
        let stag = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::StormStag,
            Vector3::ZERO,
        );
        stag.with_element_mut(|element| element.add_native(ElementType::Lightning));
        stag.add_component_immediately(RigidBody::new(&stag, 3));
        stag.add_component_immediately(MovementSpeedTracker::new(&stag, 4.0));
        let mob = StormStagMob::new(&stag, 100, 4.0, TargetMask::Ground.bit(), 10, 2.0, 2.0, 1.0);
        stag.add_component_immediately(mob.clone());
        mob.start();
        Fixture { context, stag, mob }
    }

    /// A target of the given category: a player has a `PlayerHealthComponent`, a unit a moving
    /// mob and a building a mob with speed 0.
    fn target(fixture: &Fixture, category: TargetCategory, position: Vector3) -> GameObjectRef {
        let prefab_type = match category {
            TargetCategory::Player => PrefabType::Player,
            _ => PrefabType::RockSlime,
        };
        let target = detached(&fixture.context, Master::RightPlayer, prefab_type, position);
        match category {
            TargetCategory::Player => {
                target.add_component_immediately(PlayerHealthComponent::new(&target, 100));
            }
            _ => {
                let speed = if category == TargetCategory::Unit {
                    1.0
                } else {
                    0.0
                };
                target.add_component_immediately(TestMob::new(&target, 100, speed));
            }
        }
        fixture
            .context
            .get_game_session_data()
            .push_game_object(target.clone());
        target
    }

    fn damage_taken(target: &GameObject) -> i32 {
        let mob = target.get_component::<dyn Mob>().unwrap();
        mob.get_max_hp() - mob.get_hp()
    }

    #[test]
    fn prioritizes_units_before_buildings_and_players_for_charge() {
        let fixture = set_up();
        target(
            &fixture,
            TargetCategory::Player,
            Vector3::new(0.5, 0.0, 0.0),
        );
        target(
            &fixture,
            TargetCategory::Building,
            Vector3::new(1.0, 0.0, 0.0),
        );
        let unit = target(&fixture, TargetCategory::Unit, Vector3::new(5.0, 0.0, 0.0));

        let detector = fixture.mob.get_objective_detector().unwrap();

        assert!(Rc::ptr_eq(&detector.detect(&fixture.stag).unwrap(), &unit));
    }

    #[test]
    fn treats_enemy_player_as_panic_threat_but_not_building() {
        let fixture = set_up();
        target(
            &fixture,
            TargetCategory::Building,
            Vector3::new(0.25, 0.0, 0.0),
        );
        let player = target(
            &fixture,
            TargetCategory::Player,
            Vector3::new(1.0, 0.0, 0.0),
        );

        let detector = fixture.mob.get_threat_detector().unwrap();

        assert!(Rc::ptr_eq(
            &detector.detect(&fixture.stag).unwrap(),
            &player
        ));
    }

    #[test]
    fn shock_pauses_charge_and_blocks_contact_damage_until_expiry() {
        let fixture = set_up();
        let target = begin_charge(&fixture, Vector3::new(5.0, 0.0, 0.0));
        fixture.stag.add_component(StunStatusEffect::new(
            &fixture.stag,
            0.1,
            StatusEffectKey::ShockReceive,
            Effect::Shock,
        ));
        fixture.stag.flush_components();
        for _ in 0..2 {
            fixture.stag.update();
            fixture.mob.on_collision_with_enemy(&target);
            fixture
                .stag
                .get_component::<RigidBody>()
                .unwrap()
                .apply_velocity();
            fixture.stag.flush_components();
        }
        assert_eq!(fixture.stag.get_position(), Vector3::ZERO);
        assert_eq!(damage_taken(&target), 0);
        advance_charge(&fixture);
        assert!(fixture.stag.get_position().x > 0.0);
        fixture.mob.on_collision_with_enemy(&target);
        assert!(damage_taken(&target) > 0);
    }

    #[test]
    fn escape_avoids_a_blocked_corridor_and_stays_inside_the_arena() {
        let fixture = set_up();
        let start = Vector3::new(11.5, 0.0, 5.5);
        let threat = Vector3::new(12.5, 0.0, 5.5);
        fixture.stag.set_position(start);
        let rock = obstacle(&fixture);
        rock.set_position(Vector3::new(9.5, 0.0, 5.5));
        let target = target(&fixture, TargetCategory::Unit, threat);
        fixture.mob.set_state(fixture.mob.panic_state(target));
        for _ in 0..20 {
            advance_charge(&fixture);
            let position = fixture.stag.get_position();
            assert!(position.distance(rock.get_position()) > 1.5);
            assert!((0.0..=18.0).contains(&position.x));
            assert!((0.0..=10.0).contains(&position.z));
        }
        assert!(fixture.stag.get_position().distance(threat) > 4.0);
    }

    #[test]
    fn enters_panic_immediately_after_charge_impact() {
        let fixture = set_up();
        let target = target(&fixture, TargetCategory::Unit, Vector3::ZERO);
        fixture.mob.set_target(Some(target.clone()));
        fixture.mob.set_panic_cooldown_remaining(10.0);
        fixture.mob.set_state(fixture.mob.charge_state());

        fixture.mob.update();

        assert!(fixture.mob.state_machine().is_in_state::<PanicState>());
        // tier 1: damage 10 * 1
        assert_eq!(damage_taken(&target), 10);
    }

    #[test]
    fn damages_an_enemy_when_colliding_during_charge_and_does_not_hit_again() {
        let fixture = set_up();
        let target = target(&fixture, TargetCategory::Unit, Vector3::new(5.0, 0.0, 0.0));
        let collided_enemy = target_with_recording_damageable(&fixture, 0.25);
        fixture.mob.set_target(Some(target));
        fixture.mob.set_state(fixture.mob.charge_state());

        fixture.mob.on_collision_with_enemy(&collided_enemy);
        fixture.mob.update();
        fixture.mob.on_collision_with_enemy(&collided_enemy);

        let recorder = collided_enemy
            .get_component::<RecordingDamageable>()
            .unwrap();
        assert_eq!(recorder.hits.borrow().len(), 1);
        assert!(fixture.mob.state_machine().is_in_state::<PanicState>());
    }

    #[test]
    fn ignores_enemy_collision_outside_charge() {
        let fixture = set_up();
        let collided_enemy = target_with_recording_damageable(&fixture, 0.25);

        fixture.mob.on_collision_with_enemy(&collided_enemy);

        let recorder = collided_enemy
            .get_component::<RecordingDamageable>()
            .unwrap();
        assert!(recorder.hits.borrow().is_empty());
    }

    #[test]
    fn wall_contact_cannot_end_panic_early() {
        let fixture = set_up();
        let target = target(&fixture, TargetCategory::Unit, Vector3::new(5.0, 0.0, 0.0));
        let wall = detached(
            &fixture.context,
            Master::None,
            PrefabType::Wall,
            Vector3::ZERO,
        );
        fixture.mob.set_target(Some(target.clone()));
        fixture.mob.set_state(fixture.mob.panic_state(target));
        assert_eq!(fixture.stag.get_status(), Status::Hindered);

        Collidable::on_collision(fixture.mob.as_ref(), &wall);

        assert!(fixture.mob.state_machine().is_in_state::<PanicState>());
        for _ in 0..19 {
            fixture.mob.update();
            assert!(fixture.mob.state_machine().is_in_state::<PanicState>());
        }
        fixture.mob.update();
        assert!(
            fixture
                .mob
                .state_machine()
                .is_in_state::<TargetSearchState>()
        );
        assert_eq!(fixture.mob.get_panic_cooldown_remaining(), 10.0);
    }

    #[test]
    fn rounds_the_impact_damage_like_java() {
        assert_eq!(java_round(12.5), 13);
        assert_eq!(java_round(-12.5), -12);
        assert_eq!(java_round(12.4), 12);
    }

    fn begin_charge(fixture: &Fixture, position: Vector3) -> GameObjectRef {
        let target = target(fixture, TargetCategory::Unit, position);
        fixture.mob.set_target(Some(target.clone()));
        fixture.mob.set_panic_cooldown_remaining(100.0);
        fixture.mob.set_state(fixture.mob.charge_state());
        target
    }

    fn advance_charge(fixture: &Fixture) {
        fixture.context.increment_frame_num();
        fixture.mob.update();
        fixture
            .stag
            .get_component::<RigidBody>()
            .unwrap()
            .apply_velocity();
    }

    fn obstacle(fixture: &Fixture) -> GameObjectRef {
        use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
        use crate::game::domain::object::component::physic::static_obstacle::StaticObstacle;
        let rock = detached(
            &fixture.context,
            Master::None,
            PrefabType::RockRemnant,
            Vector3::new(9.0, 0.0, 5.0),
        );
        rock.add_component_immediately(StaticObstacle::new(&rock));
        rock.add_collider(CircleCollider::new(&rock, 1.0, false));
        rock.set_status(Status::Idle);
        fixture
            .context
            .get_game_session_data()
            .push_game_object(rock.clone());
        rock
    }

    #[test]
    fn charges_around_obstacle_with_physical_collision_resolution() {
        use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
        use crate::game::service::system::game_system::GameSystem;
        use crate::game::service::system::physic_system::PhysicSystem;
        let fixture = set_up();
        fixture.stag.set_position(Vector3::new(3.0, 0.0, 5.0));
        fixture
            .stag
            .add_collider(CircleCollider::new(&fixture.stag, 0.8, false));
        fixture
            .context
            .get_game_session_data()
            .push_game_object(fixture.stag.clone());
        obstacle(&fixture);
        let target = begin_charge(&fixture, Vector3::new(15.0, 0.0, 5.0));
        let mut physics = PhysicSystem::new();
        for _ in 0..300 {
            fixture.context.increment_frame_num();
            fixture.mob.update();
            physics.update(&fixture.context);
            if fixture.mob.state_machine().is_in_state::<PanicState>() {
                break;
            }
        }
        assert!(damage_taken(&target) > 0);
        assert!(fixture.stag.get_position().x > 14.0);
    }

    #[test]
    fn ignores_non_damageable_obstacles_during_charge() {
        let fixture = set_up();
        begin_charge(&fixture, Vector3::new(15.0, 0.0, 5.0));
        fixture.mob.on_collision_with_enemy(&obstacle(&fixture));
        assert!(fixture.mob.state_machine().is_in_state::<ChargeState>());
    }

    #[test]
    fn charges_around_obstacle_without_crossing_it() {
        let fixture = set_up();
        fixture.stag.set_position(Vector3::new(3.0, 0.0, 5.5));
        let rock = obstacle(&fixture);
        rock.set_position(Vector3::new(9.5, 0.0, 5.5));
        let target = begin_charge(&fixture, Vector3::new(15.0, 0.0, 5.5));
        let mut detoured = false;
        for _ in 0..200 {
            advance_charge(&fixture);
            let position = fixture.stag.get_position();
            assert!(position.distance(rock.get_position()) > 1.5);
            detoured |= (position.z - 5.5).abs() > 1.5;
            if fixture.mob.state_machine().is_in_state::<PanicState>() {
                break;
            }
        }
        assert!(detoured);
        assert!(damage_taken(&target) > 0);
    }

    #[test]
    fn refreshes_path_when_obstacle_appears_and_disappears() {
        let fixture = set_up();
        fixture.stag.set_position(Vector3::new(3.0, 0.0, 5.0));
        begin_charge(&fixture, Vector3::new(15.0, 0.0, 5.0));
        advance_charge(&fixture);
        let rock = obstacle(&fixture);
        for _ in 0..21 {
            fixture.stag.set_position(Vector3::new(3.0, 0.0, 5.0));
            advance_charge(&fixture);
        }
        assert_ne!(fixture.stag.get_position().z, 5.0);
        rock.set_status(Status::Destroyed);
        for _ in 0..21 {
            fixture.stag.set_position(Vector3::new(3.0, 0.0, 5.0));
            advance_charge(&fixture);
        }
        assert_eq!(fixture.stag.get_position().z, 5.0);
    }

    #[test]
    fn closes_final_waypoint_without_overshooting() {
        let fixture = set_up();
        begin_charge(&fixture, Vector3::new(0.1, 0.0, 0.0));
        let state = Rc::new(ChargeState::new(Rc::downgrade(&fixture.mob)));
        fixture.mob.set_state(state.clone());
        state.current_speed.set(4.0);
        advance_charge(&fixture);
        assert_eq!(fixture.stag.get_position().x, 0.1);
    }

    #[test]
    fn refreshes_path_to_moving_target() {
        let fixture = set_up();
        let target = begin_charge(&fixture, Vector3::new(10.0, 0.0, 0.0));
        advance_charge(&fixture);
        target.set_position(Vector3::new(10.0, 0.0, 5.0));
        for _ in 0..21 {
            advance_charge(&fixture);
        }
        assert!(fixture.stag.get_position().z > 0.0);
    }

    #[test]
    fn stops_charging_when_target_destroyed() {
        let fixture = set_up();
        let target = begin_charge(&fixture, Vector3::new(10.0, 0.0, 0.0));
        target.set_status(Status::Destroyed);
        advance_charge(&fixture);
        assert_eq!(fixture.stag.get_position(), Vector3::ZERO);
        assert!(
            fixture
                .mob
                .state_machine()
                .is_in_state::<TargetSearchState>()
        );
    }

    // Java mocks a Damageable on the collided enemy; a recording one stands in.
    fn target_with_recording_damageable(fixture: &Fixture, x: f32) -> GameObjectRef {
        let enemy = detached(
            &fixture.context,
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::new(x, 0.0, 0.0),
        );
        enemy.add_component_immediately(RecordingDamageable::new(&enemy));
        enemy
    }
}
