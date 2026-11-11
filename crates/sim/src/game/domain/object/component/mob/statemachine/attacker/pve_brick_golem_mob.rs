//! Port of `J/game/domain/object/component/mob/statemachine/attacker/PveBrickGolemMob.java`.
//!
//! The fortress wall golem, a PVE boss that only shows its upper body above the ground. It never
//! moves, so it does not use the `BehaviorMob` state machine (idle, move, attack) at all: it keeps
//! two timers and fires two arm attacks against ground enemies.
//!
//! Slam: every attack_interval it picks the closest ground enemy inside attack_range and marks
//! that spot with a warning projection. SLAM_DELAY seconds later the arm lands there and every
//! enemy mob within effect_radius of the marked spot takes damage. The spot is fixed when the
//! warning starts, so a unit that walks away in that second is not hit.
//!
//! Sweep: every sub_attack_interval, if a ground enemy is inside sub_attack_range, the other arm
//! swings through an arc toward the closest one. Every enemy mob inside the arc takes sub_damage
//! and is knocked away from the golem.
//!
//! The projection type names and durations are a contract with the client, which loads a prefab
//! of the same name from Resources/Projectiles.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_objective_target::PveObjectiveTarget;
use crate::game::dto::frame::projectile::position_projectile_target::PositionProjectileTarget;
use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;
use crate::game::dto::{Effect, Status};
use crate::game::util::combat_range;
use crate::game::util::interval_timer::IntervalTimer;

const STATIONARY_SPEED: f32 = 0.0;

pub const SLAM_WARNING_PROJECTILE: &str = "BrickGolemSlamWarning";
pub const SLAM_PROJECTILE: &str = "BrickGolemSlam";
pub const SWEEP_PROJECTILE: &str = "BrickGolemSweep";
const SWEEP_POSE: &str = "BrickGolemSweepPose";

pub const SLAM_WARNING_DURATION: f32 = 1.0;
pub const SLAM_DURATION: f32 = 0.3;
pub const SWEEP_DURATION: f32 = 0.4;

/// Seconds between the warning and the damage; the warning projection lasts exactly this long.
pub const SLAM_DELAY: f32 = SLAM_WARNING_DURATION;

/// Half of the sweep arc, in degrees. The sweep covers 120 degrees in front of the golem.
pub const SWEEP_HALF_ANGLE_DEGREES: f32 = 60.0;

/// Knockback strength handed to the effect receiver, which scales a 2 unit push by it.
/// RockGolemMob uses 0.25 for a melee hit; a boss arm swinging through a crowd pushes three times
/// as far.
pub const SWEEP_KNOCKBACK_STRENGTH: f32 = 0.75;

struct PendingSlam {
    spot: Vector3,
    remaining: f32,
}

pub struct PveBrickGolemMob {
    parent: BehaviorMob,
    damage: i32,
    effect_radius: f32,
    sub_damage: i32,
    sub_attack_interval: f32,
    sub_attack_range: f32,
    pending_slams: RefCell<Vec<PendingSlam>>,
    slam_timer: Cell<f32>,
    sweep_timer: Cell<f32>,
}

impl PveBrickGolemMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
        effect_radius: f32,
        sub_damage: i32,
        sub_attack_interval: f32,
        sub_attack_range: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let parent = BehaviorMob::build(
                game_object,
                this,
                max_hp,
                STATIONARY_SPEED,
                TargetMask::Ground.bit(),
                attack_interval,
                attack_range,
                None,
                false,
            );
            // Java overrides setState with an empty body: a boss is not stunned, knocked back or
            // ordered around, and every state of the base class ends in a move toward the target.
            parent.state_machine().lock_state();
            Self {
                parent,
                damage,
                effect_radius,
                sub_damage,
                sub_attack_interval,
                sub_attack_range,
                pending_slams: RefCell::new(Vec::new()),
                slam_timer: Cell::new(0.0),
                sweep_timer: Cell::new(0.0),
            }
        })
    }

    fn behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }

    fn game_object(&self) -> GameObjectRef {
        self.parent.game_object()
    }

    /// No state is entered: `BehaviorMob.start` would put the golem into the idle state, which
    /// walks toward a target.
    fn start(&self) {
        let attack_range = self.parent.get_attack_range();
        if attack_range > 0.0 {
            self.game_object()
                .draw_circle(Vector3::ZERO, attack_range, GizmoCategory::AttackRange);
        }
    }

    fn update(&self) {
        self.parent.update();
        if self.is_terminal() {
            return;
        }

        let delta_time = self
            .parent
            .mob_base()
            .component_base()
            .game_context()
            .get_delta_time();
        self.land_pending_slams(delta_time);

        let attack_interval = self.parent.get_attack_interval().borrow().total();
        self.slam_timer.set(self.slam_timer.get() + delta_time);
        if self.slam_timer.get() >= attack_interval
            && let Some(slam_target) =
                self.closest_ground_enemy_within(self.parent.get_attack_range())
        {
            self.slam_timer.set(IntervalTimer::carry_over(
                self.slam_timer.get(),
                attack_interval,
                delta_time,
            ));
            self.start_slam(&slam_target);
        }

        self.sweep_timer.set(self.sweep_timer.get() + delta_time);
        if self.sweep_timer.get() >= self.sub_attack_interval
            && let Some(sweep_target) = self.closest_ground_enemy_within(self.sub_attack_range)
        {
            self.sweep_timer.set(IntervalTimer::carry_over(
                self.sweep_timer.get(),
                self.sub_attack_interval,
                delta_time,
            ));
            self.sweep(&sweep_target);
        }
    }

    fn closest_ground_enemy_within(&self, range: f32) -> Option<GameObjectRef> {
        let game_object = self.game_object();
        self.parent
            .get_detector()
            .detect_with(&game_object, &|candidate| {
                combat_range::contains(&game_object, candidate, range as f64)
            })
    }

    fn start_slam(&self, slam_target: &GameObject) {
        let spot = slam_target.get_position().grounded();
        projection::create_projection_targets(
            &self.game_context_rc(),
            ProjectileTarget::Reference(ReferenceProjectileTarget {
                id: self.game_object().get_id(),
            }),
            ProjectileTarget::Position(PositionProjectileTarget {
                x: spot.x,
                y: spot.y,
                z: spot.z,
            }),
            SLAM_WARNING_PROJECTILE,
            SLAM_WARNING_DURATION,
            projection::NO_WIDTH,
        );
        self.game_object().set_status(Status::Attack);
        self.pending_slams.borrow_mut().push(PendingSlam {
            spot,
            remaining: SLAM_DELAY,
        });
    }

    fn game_context_rc(&self) -> Rc<crate::game::service::game_context::GameContext> {
        self.parent.mob_base().component_base().game_context()
    }

    fn land_pending_slams(&self, delta_time: f32) {
        // Lands are collected first so no borrow is held while damage runs component code.
        let mut landed = Vec::new();
        self.pending_slams.borrow_mut().retain_mut(|slam| {
            slam.remaining -= delta_time;
            if slam.remaining > 0.0 {
                return true;
            }
            landed.push(slam.spot);
            false
        });
        for spot in landed {
            self.land(spot);
        }
    }

    fn land(&self, spot: Vector3) {
        let game_object = self.game_object();
        projection::create_projection_between_positions(
            &self.game_context_rc(),
            game_object.get_position(),
            spot,
            SLAM_PROJECTILE,
            SLAM_DURATION,
        );
        game_object.set_status(Status::Attack);

        let attack_info = self.attack_info(self.damage);
        for mob in self.enemy_mobs_around(spot, self.effect_radius) {
            mob.on_damaged(attack_info.clone());
        }
    }

    fn sweep(&self, sweep_target: &GameObject) {
        let game_object = self.game_object();
        let mut direction = sweep_target
            .get_position()
            .grounded()
            .subtract(game_object.get_position().grounded())
            .normalize();
        if direction.x == 0.0 && direction.z == 0.0 {
            direction = Vector3::RIGHT;
        }

        let end = game_object
            .get_position()
            .grounded()
            .plus(direction.multiply(self.sub_attack_range));
        projection::create_projection_between_positions(
            &self.game_context_rc(),
            game_object.get_position(),
            end,
            SWEEP_PROJECTILE,
            SWEEP_DURATION,
        );
        projection::create_projection_from_object(
            &self.game_context_rc(),
            &game_object,
            end,
            SWEEP_POSE,
            SWEEP_DURATION,
        );
        game_object.set_status(Status::Attack);

        let minimum_cosine = f64::from(SWEEP_HALF_ANGLE_DEGREES).to_radians().cos() as f32;
        let attack_info = self.attack_info(self.sub_damage);
        for mob in self.enemy_mobs_around(game_object.get_position(), self.sub_attack_range) {
            let victim = mob.game_object();
            let to_victim = victim
                .get_position()
                .grounded()
                .subtract(game_object.get_position().grounded())
                .normalize();
            // A victim standing on the golem's centre has no direction; the sweep catches it.
            let on_centre = to_victim.x == 0.0 && to_victim.z == 0.0;
            if !on_centre && to_victim.dot(direction) < minimum_cosine {
                continue;
            }

            mob.on_damaged(attack_info.clone());
            let push = if on_centre { direction } else { to_victim };
            if let Some(receiver) = victim.get_component::<dyn EffectReceiver>() {
                receiver.on_receive_directional(Effect::Knockback, push, SWEEP_KNOCKBACK_STRENGTH);
            }
        }
    }

    fn enemy_mobs_around(&self, centre: Vector3, radius: f32) -> Vec<Rc<dyn Mob>> {
        let game_object = self.game_object();
        self.game_context_rc()
            .overlap_sphere_all(centre, radius)
            .into_iter()
            .filter(|other| target_relation::can_attack(&game_object, other))
            .filter_map(|other| other.get_component::<dyn Mob>())
            .collect()
    }

    fn attack_info(&self, amount: i32) -> AttackInfo {
        let game_object = self.game_object();
        AttackInfo::with_elements(amount, game_object.element_total()).with_attacker(&game_object)
    }
}

impl PveObjectiveTarget for PveBrickGolemMob {
    fn is_terminal(&self) -> bool {
        self.game_object().is_destroyed() || Mob::get_hp(self) <= 0
    }
}

// ---- the component impls ----

impl AsBehaviorMob for PveBrickGolemMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.behavior_mob()
    }
}

impl Component for PveBrickGolemMob {
    fn base(&self) -> &ComponentBase {
        self.behavior_mob().mob_base().component_base()
    }

    fn start(&self) {
        PveBrickGolemMob::start(self);
    }

    fn update(&self) {
        PveBrickGolemMob::update(self);
    }

    fn on_destroy(&self) {
        self.behavior_mob().on_destroy();
    }

    crate::behavior_mob_interfaces!(PveObjectiveTarget);
}

impl Mob for PveBrickGolemMob {
    fn mob_base(&self) -> &MobBase {
        self.behavior_mob().mob_base()
    }

    fn on_death(&self) {
        self.behavior_mob().on_death();
    }

    fn leaves_death_field(&self) -> bool {
        false
    }
}

crate::impl_mob_damageable!(PveBrickGolemMob);
crate::impl_mob_traits!(PveBrickGolemMob, objective_target);
crate::impl_behavior_mob_traits!(PveBrickGolemMob);

/// `PveBrickGolemMobTest`. Java drives the golem and a `TargetDummy` per victim by hand over a
/// `SimplePhysics`; here the same objects sit in a real test context, whose physics is the same
/// `SimplePhysics` over the session's object list.
#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::component_interfaces;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
    use crate::game::domain::object::component::mob_status_hooks::StunnableBehavior;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::physic::collidable::Collidable;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::pve::pve_objective_target;
    use crate::game::dto::Master;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
    use crate::game::service::game_context::GameContext;

    const DELTA_TIME: f32 = 0.1;
    const DAMAGE: i32 = 30;
    const ATTACK_INTERVAL: f32 = 4.0;
    const ATTACK_RANGE: f32 = 12.0;
    const EFFECT_RADIUS: f32 = 2.0;
    const SUB_DAMAGE: i32 = 12;
    const SUB_ATTACK_INTERVAL: f32 = 100.0;
    const SUB_ATTACK_RANGE: f32 = 4.0;
    const GOLEM_POSITION: Vector3 = Vector3::new(10.0, 0.0, 5.0);

    struct Fixture {
        context: Rc<GameContext>,
        sent_projectiles: RefCell<Vec<ProjectileDto>>,
    }

    fn set_up() -> Fixture {
        let context = context();
        context.set_delta_time(DELTA_TIME);
        Fixture {
            context,
            sent_projectiles: RefCell::new(Vec::new()),
        }
    }

    fn x_of(target: &ProjectileTarget) -> f32 {
        match target {
            ProjectileTarget::Position(position) => position.x,
            other => panic!("not a position target: {other:?}"),
        }
    }

    fn z_of(target: &ProjectileTarget) -> f32 {
        match target {
            ProjectileTarget::Position(position) => position.z,
            other => panic!("not a position target: {other:?}"),
        }
    }

    struct RecordingReceiver {
        base: ComponentBase,
        effect: RefCell<Option<Effect>>,
        direction: Cell<Vector3>,
        strength: Cell<f32>,
    }

    impl Collidable for RecordingReceiver {
        fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
    }

    impl EffectReceiver for RecordingReceiver {
        fn on_receive(&self, _effect: Effect) {}

        fn on_receive_directional(&self, effect: Effect, direction: Vector3, prox: f32) {
            *self.effect.borrow_mut() = Some(effect);
            self.direction.set(direction);
            self.strength.set(prox);
        }
    }

    impl Component for RecordingReceiver {
        fn base(&self) -> &ComponentBase {
            &self.base
        }

        component_interfaces!(Collidable, EffectReceiver);
    }

    impl Fixture {
        fn tick(&self, frames: usize) {
            for _ in 0..frames {
                for object in self.context.get_game_session_data().game_objects_snapshot() {
                    for component in object.get_all_components() {
                        component.update();
                    }
                }
            }
        }

        fn tick_until(&self, reached: impl Fn(&Fixture) -> bool) {
            for _ in 0..400 {
                if reached(self) {
                    break;
                }
                self.tick(1);
            }
            assert!(reached(self));
        }

        fn golem(&self, sub_attack_interval: f32) -> (GameObjectRef, Rc<PveBrickGolemMob>) {
            let object = detached(
                &self.context,
                Master::RightPlayer,
                PrefabType::PveBrickGolem,
                GOLEM_POSITION,
            );
            object.set_status(Status::Idle);
            object.add_collider(CircleCollider::new(&object, 2.0, true));
            let mob = PveBrickGolemMob::new(
                &object,
                3000,
                DAMAGE,
                ATTACK_INTERVAL,
                ATTACK_RANGE,
                EFFECT_RADIUS,
                SUB_DAMAGE,
                sub_attack_interval,
                SUB_ATTACK_RANGE,
            );
            object.add_component_immediately(mob.clone());
            object.flush_components();
            self.context
                .get_game_session_data()
                .push_game_object(object.clone());
            (object, mob)
        }

        fn victim(&self, master: Master, position: Vector3) -> GameObjectRef {
            let victim = detached(&self.context, master, PrefabType::RockSlime, position);
            victim.set_status(Status::Idle);
            victim.add_collider(CircleCollider::new(&victim, 0.5, false));
            // Java's TargetDummy: a BehaviorMob that is never started.
            victim.add_component_immediately(BehaviorMob::new(
                &victim,
                1000,
                0.0,
                TargetMask::Any.bit(),
                0.0,
                0.0,
                None,
            ));
            victim.flush_components();
            self.context
                .get_game_session_data()
                .push_game_object(victim.clone());
            victim
        }

        fn receiver_on(&self, victim: &GameObjectRef) -> Rc<RecordingReceiver> {
            let receiver = Rc::new(RecordingReceiver {
                base: ComponentBase::new(victim),
                effect: RefCell::new(None),
                direction: Cell::new(Vector3::ZERO),
                strength: Cell::new(0.0),
            });
            victim.add_component_immediately(receiver.clone());
            receiver
        }

        fn sent(&self) -> Vec<ProjectileDto> {
            let mut sent = self.sent_projectiles.borrow_mut();
            sent.extend(self.context.drain_events::<ProjectileDto>());
            sent.clone()
        }

        fn sent_types(&self) -> Vec<String> {
            self.sent().into_iter().map(|dto| dto.r#type).collect()
        }

        fn sent_contains(&self, projectile_type: &str) -> bool {
            self.sent_types().iter().any(|sent| sent == projectile_type)
        }

        fn projectile(&self, projectile_type: &str) -> ProjectileDto {
            self.sent()
                .into_iter()
                .find(|dto| dto.r#type == projectile_type)
                .expect("projectile sent")
        }
    }

    fn hp(victim: &GameObjectRef) -> i32 {
        victim.get_component::<dyn Mob>().unwrap().get_hp()
    }

    #[test]
    fn slam_warns_at_once_pins_the_spot_and_damages_only_inside_the_radius_after_one_second() {
        let f = set_up();
        let (_, golem) = f.golem(SUB_ATTACK_INTERVAL);
        // The target walks off after the warning; the second unit stands next to the marked spot.
        let target = f.victim(Master::LeftPlayer, Vector3::new(4.0, 0.0, 5.0));
        let neighbour = f.victim(Master::LeftPlayer, Vector3::new(4.0, 0.0, 6.5));
        let faraway = f.victim(Master::LeftPlayer, Vector3::new(4.0, 0.0, 9.0));

        f.tick_until(|f| f.sent_contains("BrickGolemSlamWarning"));

        let warning = f.projectile("BrickGolemSlamWarning");
        assert_eq!(warning.duration, 1.0);
        assert!(
            matches!(&warning.start, ProjectileTarget::Reference(source) if source.id == golem.game_object().get_id())
        );
        assert_eq!(x_of(&warning.end), 4.0);
        assert_eq!(z_of(&warning.end), 5.0);
        assert_eq!(golem.game_object().get_status(), Status::Attack);
        assert_eq!(hp(&target), 1000);

        target.set_position(Vector3::new(8.0, 0.0, 5.0));
        f.tick(5);
        assert_eq!(hp(&neighbour), 1000);

        f.tick(6);

        assert_eq!(hp(&target), 1000);
        assert_eq!(hp(&neighbour), 1000 - DAMAGE);
        assert_eq!(hp(&faraway), 1000);
        let slam = f.projectile("BrickGolemSlam");
        assert_eq!(slam.duration, 0.3);
        assert_eq!(x_of(&slam.start), GOLEM_POSITION.x);
        assert_eq!(x_of(&slam.end), 4.0);
    }

    #[test]
    fn slam_does_not_hurt_its_own_side() {
        let f = set_up();
        f.golem(SUB_ATTACK_INTERVAL);
        f.victim(Master::LeftPlayer, Vector3::new(4.0, 0.0, 5.0));
        let ally = f.victim(Master::RightPlayer, Vector3::new(4.0, 0.0, 5.5));

        f.tick(60);

        assert_eq!(hp(&ally), 1000);
    }

    #[test]
    fn sweep_hits_a_near_enemy_and_knocks_it_away_from_the_golem() {
        let f = set_up();
        let (_, golem) = f.golem(0.1);
        let near = f.victim(Master::LeftPlayer, Vector3::new(7.0, 0.0, 5.0));
        let receiver = f.receiver_on(&near);

        f.tick_until(|f| f.sent_contains("BrickGolemSweep"));

        let sweep = f.projectile("BrickGolemSweep");
        assert_eq!(sweep.duration, 0.4);
        assert_eq!(x_of(&sweep.end), GOLEM_POSITION.x - SUB_ATTACK_RANGE);
        let pose = f.projectile(SWEEP_POSE);
        assert!(matches!(
            pose.start,
            ProjectileTarget::Reference(source) if source.id == golem.game_object().get_id()
        ));
        assert_eq!(pose.duration, sweep.duration);
        assert_eq!(x_of(&pose.end), x_of(&sweep.end));
        assert_eq!(hp(&near), 1000 - SUB_DAMAGE);
        assert_eq!(*receiver.effect.borrow(), Some(Effect::Knockback));
        assert!(receiver.direction.get().x < 0.0);
        assert_eq!(receiver.direction.get().z, 0.0);
        assert_eq!(receiver.strength.get(), SWEEP_KNOCKBACK_STRENGTH);
        assert_eq!(golem.game_object().get_status(), Status::Attack);
    }

    #[test]
    fn sweep_misses_an_enemy_behind_the_golem() {
        let f = set_up();
        f.golem(0.1);
        let near = f.victim(Master::LeftPlayer, Vector3::new(7.0, 0.0, 5.0));
        let behind = f.victim(Master::LeftPlayer, Vector3::new(13.0, 0.0, 5.0));
        let behind_receiver = f.receiver_on(&behind);

        f.tick_until(|_| hp(&near) < 1000);

        assert_eq!(hp(&near), 1000 - SUB_DAMAGE);
        assert_eq!(hp(&behind), 1000);
        assert_eq!(*behind_receiver.effect.borrow(), None);
    }

    #[test]
    fn sweep_waits_while_no_enemy_is_within_its_range() {
        let f = set_up();
        f.golem(0.1);
        let far = f.victim(Master::LeftPlayer, Vector3::new(4.0, 0.0, 5.0));

        f.tick(10);

        assert!(!f.sent_contains("BrickGolemSweep"));
        assert_eq!(hp(&far), 1000);
    }

    #[test]
    fn does_not_move_and_ignores_stun_and_knockback_state() {
        let f = set_up();
        let (object, golem) = f.golem(0.1);
        let enemy = f.victim(Master::LeftPlayer, Vector3::new(7.0, 0.0, 5.0));
        object.add_component_immediately(RigidBody::new(&object, 10));

        // Status effects stun through StunnableBehavior, so the test does too.
        StunnableBehavior::set_stun(&*golem, 5.0);
        f.tick(100);

        assert_eq!(object.get_position().x, GOLEM_POSITION.x);
        assert_eq!(object.get_position().z, GOLEM_POSITION.z);
        assert_eq!(golem.get_speed().borrow().total(), 0.0);
        assert!(hp(&enemy) < 1000);
    }

    #[test]
    fn air_units_are_never_targeted() {
        let f = set_up();
        f.golem(0.1);
        let flyer = f.victim(Master::LeftPlayer, Vector3::new(7.0, 3.0, 5.0));
        assert_eq!(TargetMask::of(&flyer), TargetMask::Air.bit());

        f.tick(100);

        assert!(f.sent_types().is_empty());
        assert_eq!(hp(&flyer), 1000);
    }

    #[test]
    fn is_an_objective_that_ends_when_destroyed_and_leaves_no_death_field() {
        let f = set_up();
        let (object, golem) = f.golem(SUB_ATTACK_INTERVAL);
        assert!(!pve_objective_target::is_terminal(Some(&object)));

        golem.apply_damage(AttackInfo::new(5000, ElementType::None));

        assert!(object.is_destroyed());
        assert!(pve_objective_target::is_terminal(Some(&object)));
        assert!(
            !f.context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
                .iter()
                .any(|spawned| matches!(
                    spawned.get_type(),
                    PrefabType::FireField | PrefabType::LeafField
                ))
        );
    }
}
