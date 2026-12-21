//! Port of `J/game/domain/object/component/mob/statemachine/attacker/EvilEntMob.java`.
//!
//! A ranged damage dealer that fights with three separate extending arms.
//!
//! The basic attack is a wooden arm punched out at range on the shared attack interval. On its
//! own longer cooldown the ent throws a second arm that hooks the victim and drags it inward, then
//! finishes with a third arm - a burning fist. All three arms are client-side visuals delivered as
//! projectiles; the server only owns the timing, the pull and the damage.
//!
//! The burning fist is the payout for a drag that worked, never a hit the ent can collect on its
//! own. Anything too heavy to drag is never grabbed in the first place, and a grab that loses its
//! drag part way through lets go instead of finishing.
//!
//! The states reach the mob through [`AsEvilEntMob`], so that `PveEvilEntMob`, which inherits
//! them, is still the outer instance they act on.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::mob::statemachine::state_machine_mob::State;
use crate::game::domain::object::component::physic::forced_movement;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::frame::{gauge_category::GaugeCategory, gauge_dto::GaugeDto};
use crate::game::dto::{Effect, Status};
use crate::game::util::combat_range;

const PUNCH_ARM_PROJECTILE: &str = "EvilEntPunchArm";
const GRAB_ARM_PROJECTILE: &str = "EvilEntGrabArm";
const FIRE_FIST_PROJECTILE: &str = "EvilEntFireFist";

/// Fraction of a projectile's duration at which each arm is fully extended and its hit lands.
/// The client shapes the three arms differently on purpose, so the fraction is per arm rather
/// than shared, and each one mirrors an entry in the motion table at the top of the client's
/// StretchProjectile: PunchMotion, GrabMotion and FireFistMotion respectively. That table is the
/// authority; a change there has to be made here too, or the hit stops landing as the tip
/// arrives.
const PUNCH_IMPACT_FRACTION: f32 = 0.55;
const GRAB_IMPACT_FRACTION: f32 = 0.22;
const FIRE_FIST_IMPACT_FRACTION: f32 = 0.45;

/// How long a hooked victim is held in place after being moved in front of the ent.
const PULL_DURATION: f32 = 0.8;

const MAX_PULL_CHARGES: i32 = 3;

/// Distance at which a dragged victim is close enough for the fire fist to land early.
const FIST_RANGE: f32 = 0.2;

/// Ceiling on one grab sequence stage, so a stalled projectile can never park the ent.
const STAGE_TIMEOUT: f32 = 3.0;

/// Wind-down after the fire fist connects, before the ent looks for a target again.
const FIST_RECOVERY: f32 = 0.4;

/// `EvilEntMob` and its subclasses, for the grab and fist states.
pub trait AsEvilEntMob: AsBehaviorMob {
    fn as_evil_ent_mob(&self) -> &EvilEntMob;
}

struct PullChargeGauge {
    base: ComponentBase,
    charges: Cell<i32>,
    recharge_fraction: Cell<f32>,
}

impl Component for PullChargeGauge {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    crate::component_interfaces!(GaugeComponent);
}

impl GaugeComponent for PullChargeGauge {
    fn get_gauge(&self) -> GaugeDto {
        GaugeDto {
            category: GaugeCategory::PullCharges,
            value: (self.charges.get() as f32 + self.recharge_fraction.get())
                .min(MAX_PULL_CHARGES as f32),
            max_value: MAX_PULL_CHARGES as f32,
        }
    }
}

pub struct EvilEntMob {
    parent: BehaviorMob,
    this: Weak<dyn AsEvilEntMob>,
    damage: i32,
    sub_damage: i32,
    projectile_speed: f32,
    sub_attack_range: f32,
    sub_attack_interval: f32,
    pull_mass_limit: f32,

    pull_charges: Rc<PullChargeGauge>,
    pull_recharge_timer: Cell<f32>,
}

impl EvilEntMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
        projectile_speed: f32,
        sub_damage: i32,
        sub_attack_range: f32,
        sub_attack_interval: f32,
        pull_mass_limit: f32,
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
                projectile_speed,
                sub_damage,
                sub_attack_range,
                sub_attack_interval,
                pull_mass_limit,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build<T: AsEvilEntMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
        projectile_speed: f32,
        sub_damage: i32,
        sub_attack_range: f32,
        sub_attack_interval: f32,
        pull_mass_limit: f32,
    ) -> Self {
        let this_ent: Weak<dyn AsEvilEntMob> = this.clone();
        let parent = BehaviorMob::build(
            game_object,
            this,
            max_hp,
            speed,
            target_mask,
            attack_interval,
            attack_range,
            None,
            false,
        );
        // setBehavior(this::punch)
        let punch_owner = this_ent.clone();
        let punch: Behavior = Rc::new(move |victim: &GameObjectRef| {
            punch_owner
                .upgrade()
                .is_some_and(|owner| owner.as_evil_ent_mob().punch(victim))
        });
        parent.set_behavior(Some(punch));
        let pull_charges = Rc::new(PullChargeGauge {
            base: ComponentBase::new(game_object),
            charges: Cell::new(0),
            recharge_fraction: Cell::new(0.0),
        });
        game_object.add_component(pull_charges.clone());
        Self {
            parent,
            this: this_ent,
            damage,
            sub_damage,
            projectile_speed,
            sub_attack_range,
            sub_attack_interval,
            pull_mass_limit,
            pull_charges,
            pull_recharge_timer: Cell::new(0.0),
        }
    }

    // ---- accessors (the Java tests reach these fields by reflection) ----

    pub fn get_pull_charges(&self) -> i32 {
        self.pull_charges.charges.get()
    }

    pub fn set_pull_charges(&self, charges: i32) {
        if self.pull_charges.charges.replace(charges) != charges {
            if charges == MAX_PULL_CHARGES {
                self.pull_charges.recharge_fraction.set(0.0);
            }
            self.game_object().apply_update();
        }
    }

    pub fn get_pull_recharge_timer(&self) -> f32 {
        self.pull_recharge_timer.get()
    }

    pub fn get_damage(&self) -> i32 {
        self.damage
    }

    pub fn get_sub_damage(&self) -> i32 {
        self.sub_damage
    }

    pub fn get_projectile_speed(&self) -> f32 {
        self.projectile_speed
    }

    pub fn get_sub_attack_range(&self) -> f32 {
        self.sub_attack_range
    }

    pub fn get_sub_attack_interval(&self) -> f32 {
        self.sub_attack_interval
    }

    pub fn get_pull_mass_limit(&self) -> f32 {
        self.pull_mass_limit
    }

    /// Whether the grab or the fire fist currently owns the state machine.
    pub fn is_in_grab_sequence(&self) -> bool {
        self.parent.is_in_state::<GrabState>() || self.parent.is_in_state::<FistState>()
    }

    fn game_object(&self) -> GameObjectRef {
        self.parent.game_object()
    }

    fn delta_time(&self) -> f32 {
        self.parent
            .mob_base()
            .component_base()
            .game_context()
            .get_delta_time()
    }

    // ---- Java methods ----

    /// `update()`.
    ///
    /// The grab runs on a cooldown of its own rather than through the attack state, so it can
    /// start from a longer range than the punch and hook a target the ent cannot yet reach.
    /// Charges keep recovering while the sequence owns the state machine, so saved grabs can be
    /// spent in consecutive sequences once the current fist has resolved.
    ///
    /// Whether the sequence is running is read off the state machine rather than latched in a
    /// field of our own, because we are not the only writer: the super call on the line above can
    /// take the state away from the sequence when the ent changes master or a movement directive
    /// such as a rallying totem claims it, and neither path gives the sequence a chance to clean
    /// up after itself. A latch would stay set through that and the special would never fire
    /// again. Derived this way the ent heals itself on the very next tick.
    pub fn update(&self) {
        self.parent.update();

        self.recharge_pull_charges();

        if self.parent.is_stunned() || self.is_in_grab_sequence() {
            return;
        }

        if self.get_pull_charges() == 0 {
            return;
        }
        let target = self.parent.get_target();
        let Some(target) = target.filter(|target| {
            self.parent.is_valid_target(Some(target))
                && combat_range::contains(&self.game_object(), target, self.sub_attack_range as f64)
        }) else {
            return;
        };
        // The fire fist is the payout for a successful drag, so a target that cannot be dragged
        // is not worth opening on: the ent just keeps punching, which is what it should be doing
        // to a tank anyway. Failing here leaves the cooldown full rather than spending it, so the
        // grab goes out the instant something draggable comes into range.
        if !Self::can_be_dragged(self.pull_mass_limit, &target) {
            return;
        }

        self.set_pull_charges(self.get_pull_charges() - 1);
        self.parent
            .set_state(Rc::new(GrabState::new(self.this.clone(), target)));
    }

    fn recharge_pull_charges(&self) {
        if self.get_pull_charges() == MAX_PULL_CHARGES {
            self.pull_recharge_timer.set(0.0);
            return;
        }

        self.pull_recharge_timer
            .set(self.pull_recharge_timer.get() + self.delta_time());
        while self.pull_recharge_timer.get() >= self.sub_attack_interval
            && self.get_pull_charges() < MAX_PULL_CHARGES
        {
            self.pull_recharge_timer
                .set(self.pull_recharge_timer.get() - self.sub_attack_interval);
            self.set_pull_charges(self.get_pull_charges() + 1);
        }
        if self.get_pull_charges() == MAX_PULL_CHARGES {
            self.pull_recharge_timer.set(0.0);
        }

        let fraction = (self.pull_recharge_timer.get() / self.sub_attack_interval).clamp(0.0, 1.0);
        if self.pull_charges.recharge_fraction.replace(fraction) != fraction {
            self.game_object().apply_update();
        }
    }

    fn punch(&self, victim: &GameObjectRef) -> bool {
        let game_object = self.game_object();
        let reach_time = self.reach_time(victim);
        projection::create_projection(
            &game_object.get_game_context(),
            &game_object,
            victim,
            PUNCH_ARM_PROJECTILE,
            reach_time / PUNCH_IMPACT_FRACTION,
        );
        game_object.set_status(Status::Attack);

        if let Some(damageable) = victim.get_component::<dyn Damageable>() {
            damageable.on_damaged_with_delay(self.attack_info(self.damage), reach_time);
        }
        true
    }

    /// How long an arm takes to cross the gap to the victim at `projectile_speed`.
    fn reach_time(&self, victim: &GameObject) -> f32 {
        (victim
            .get_position()
            .distance(self.game_object().get_position())
            / self.projectile_speed as f64) as f32
    }

    fn attack_info(&self, amount: i32) -> AttackInfo {
        let game_object = self.game_object();
        AttackInfo::with_elements(amount, game_object.element_total()).with_attacker(&game_object)
    }

    /// Whether the grab can actually move this victim, and so whether it is worth opening on.
    /// The mass limit keeps golems out, `ForcedMovement.massMultiplier(int)` keeps the immovables
    /// out, and the missing rigid body keeps out everything that is not simulated at all - the
    /// player among them, who has a collider and a health component but no body to shove.
    fn can_be_dragged(pull_mass_limit: f32, victim: &GameObject) -> bool {
        let Some(rigid_body) = victim.get_component::<RigidBody>() else {
            return false;
        };
        forced_movement::mass_multiplier(rigid_body.get_mass()) != 0.0
            && rigid_body.get_mass() as f32 <= pull_mass_limit
    }

    fn pull_destination(&self, victim: &GameObject) -> Vector3 {
        let game_object = self.game_object();
        let mut direction_to_victim = victim
            .get_position()
            .grounded()
            .subtract(game_object.get_position().grounded())
            .normalize();
        if direction_to_victim.x == 0.0 && direction_to_victim.z == 0.0 {
            direction_to_victim = Vector3::RIGHT;
        }
        let front_distance =
            combat_range::radius_of(&game_object) + combat_range::radius_of(victim);
        game_object
            .get_position()
            .grounded()
            .plus(direction_to_victim.multiply(front_distance))
    }

    fn abort_grab_sequence(&self) {
        self.parent.reset_target();
        self.parent.set_idle();
    }

    fn finish_grab_sequence(&self) {
        self.parent.set_idle();
    }

    fn strike(&self, victim: &GameObject) {
        if let Some(damageable) = victim.get_component::<dyn Damageable>() {
            damageable.on_damaged(self.attack_info(self.sub_damage));
        }
        if let Some(effect_receiver) = victim.get_component::<dyn EffectReceiver>() {
            effect_receiver.on_receive(Effect::Burn);
        }
    }
}

// ---- states ----

/// Throws the grab arm, then drags whatever it caught. The launch waits for the first update
/// instead of happening in `on_enter`, because a state is not allowed to replace itself while the
/// machine is still entering it.
pub struct GrabState {
    owner: Weak<dyn AsEvilEntMob>,
    victim: GameObjectRef,
    timer: Cell<f32>,
    launched: Cell<bool>,
    pulled: Cell<bool>,
    reach_time: Cell<f32>,
    pull_start_time: Cell<f32>,
    pull_end_time: Cell<f32>,
    pull_start_position: Cell<Vector3>,
    pull_target_position: Cell<Vector3>,
}

impl GrabState {
    pub fn new(owner: Weak<dyn AsEvilEntMob>, victim: GameObjectRef) -> Self {
        Self {
            owner,
            victim,
            timer: Cell::new(0.0),
            launched: Cell::new(false),
            pulled: Cell::new(false),
            reach_time: Cell::new(0.0),
            pull_start_time: Cell::new(0.0),
            pull_end_time: Cell::new(0.0),
            pull_start_position: Cell::new(Vector3::ZERO),
            pull_target_position: Cell::new(Vector3::ZERO),
        }
    }

    pub fn get_reach_time(&self) -> f32 {
        self.reach_time.get()
    }
}

impl State for GrabState {
    fn on_enter(&self) {}

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let ent = owner.as_evil_ent_mob();
        let victim = &self.victim;
        if !ent.parent.is_valid_target(Some(victim)) {
            ent.abort_grab_sequence();
            return;
        }

        let game_object = ent.game_object();
        if !self.launched.get() {
            self.launched.set(true);
            // The grab arm has to still be out when the drag ends. The client extends it over
            // the first GRAB_IMPACT_FRACTION of the duration it is handed, then holds it at full
            // extension and re-aims every frame, so the arm visibly shortens as the victim is
            // reeled in. Whichever of the two needs longer sets the duration: the arm crossing
            // the gap, or the whole drag fitting into what is left afterwards.
            let arm_duration = (ent.reach_time(victim) / GRAB_IMPACT_FRACTION)
                .max(PULL_DURATION / (1.0 - GRAB_IMPACT_FRACTION));
            self.reach_time.set(arm_duration * GRAB_IMPACT_FRACTION);
            projection::create_projection(
                &game_object.get_game_context(),
                &game_object,
                victim,
                GRAB_ARM_PROJECTILE,
                arm_duration,
            );
            game_object.set_status(Status::Attack);
        }

        self.timer.set(self.timer.get() + ent.delta_time());
        let timer = self.timer.get();

        if !self.pulled.get() {
            if timer < self.reach_time.get() && timer < STAGE_TIMEOUT {
                return;
            }
            self.pulled.set(true);
            // No drag, no fire fist. Let go at once rather than holding the arm out for a pull
            // that is not happening and then cashing in the heavy hit for free.
            if !EvilEntMob::can_be_dragged(ent.pull_mass_limit, victim) {
                ent.abort_grab_sequence();
                return;
            }
            if let Some(victim_behavior) = victim.get_component::<dyn AsBehaviorMob>() {
                victim_behavior.as_behavior_mob().set_stun(PULL_DURATION);
            }
            self.pull_start_time.set(timer);
            self.pull_end_time.set(timer + PULL_DURATION);
            self.pull_start_position.set(victim.get_position());
            self.pull_target_position.set(ent.pull_destination(victim));
        }

        let pull_progress = (timer - self.pull_start_time.get()) / PULL_DURATION;
        victim.set_position(Vector3::lerp(
            self.pull_start_position.get(),
            self.pull_target_position.get(),
            pull_progress,
        ));

        if combat_range::contains(&game_object, victim, FIST_RANGE as f64)
            || timer >= self.pull_end_time.get()
            || timer >= STAGE_TIMEOUT
        {
            ent.parent
                .set_state(Rc::new(FistState::new(self.owner.clone(), victim.clone())));
        }
    }
}

/// Lands the burning fist on the dragged victim, then hands the ent back to the idle loop.
pub struct FistState {
    owner: Weak<dyn AsEvilEntMob>,
    victim: GameObjectRef,
    timer: Cell<f32>,
    launched: Cell<bool>,
    landed: Cell<bool>,
    impact_time: Cell<f32>,
}

impl FistState {
    pub fn new(owner: Weak<dyn AsEvilEntMob>, victim: GameObjectRef) -> Self {
        Self {
            owner,
            victim,
            timer: Cell::new(0.0),
            launched: Cell::new(false),
            landed: Cell::new(false),
            impact_time: Cell::new(0.0),
        }
    }
}

impl State for FistState {
    fn on_enter(&self) {}

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let ent = owner.as_evil_ent_mob();
        let victim = &self.victim;
        if !self.landed.get() && !ent.parent.is_valid_target(Some(victim)) {
            ent.abort_grab_sequence();
            return;
        }

        if !self.launched.get() {
            self.launched.set(true);
            self.impact_time.set(ent.reach_time(victim));
            let game_object = ent.game_object();
            projection::create_projection(
                &game_object.get_game_context(),
                &game_object,
                victim,
                FIRE_FIST_PROJECTILE,
                self.impact_time.get() / FIRE_FIST_IMPACT_FRACTION,
            );
            game_object.set_status(Status::Attack);
        }

        self.timer.set(self.timer.get() + ent.delta_time());
        let timer = self.timer.get();
        let impact_time = self.impact_time.get();

        if !self.landed.get() {
            if timer < impact_time && timer < STAGE_TIMEOUT {
                return;
            }
            self.landed.set(true);
            ent.strike(victim);
        }

        if timer >= impact_time + FIST_RECOVERY || timer >= STAGE_TIMEOUT {
            ent.finish_grab_sequence();
        }
    }
}

// ---- the component impls ----

impl AsBehaviorMob for EvilEntMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

impl AsEvilEntMob for EvilEntMob {
    fn as_evil_ent_mob(&self) -> &EvilEntMob {
        self
    }
}

impl Component for EvilEntMob {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        self.parent.start();
    }

    fn update(&self) {
        EvilEntMob::update(self);
    }

    fn on_destroy(&self) {
        self.parent.on_destroy();
    }

    crate::behavior_mob_interfaces!();
}

impl Mob for EvilEntMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.parent.on_death();
    }
}

crate::impl_mob_damageable!(EvilEntMob);
crate::impl_mob_traits!(EvilEntMob);
crate::impl_behavior_mob_traits!(EvilEntMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
    use crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::{
        IdleState, StunState,
    };
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::service::game_context::GameContext;
    use std::cell::RefCell;

    const DELTA_TIME: f32 = 0.1;
    const SUB_ATTACK_INTERVAL: f32 = 0.1;
    const PULL_MASS_LIMIT: f32 = 5.0;
    const UPDATE_LIMIT: usize = 60;

    struct Fixture {
        context: Rc<GameContext>,
        sent_projectiles: RefCell<Vec<ProjectileDto>>,
        // keeps the detached objects alive
        objects: RefCell<Vec<GameObjectRef>>,
    }

    impl Fixture {
        fn new() -> Self {
            let context = context();
            context.set_delta_time(DELTA_TIME);
            Self {
                context,
                sent_projectiles: RefCell::new(Vec::new()),
                objects: RefCell::new(Vec::new()),
            }
        }

        fn register(&self, game_object: &GameObjectRef) {
            self.context
                .get_game_session_data()
                .push_game_object(game_object.clone());
            self.objects.borrow_mut().push(game_object.clone());
        }

        /// The frame builder hands out and clears its frame's projectiles, so drain them into
        /// one running list.
        fn sent_projectile_types(&self) -> Vec<String> {
            self.drain();
            self.sent_projectiles
                .borrow()
                .iter()
                .map(|projectile| projectile.r#type.clone())
                .collect()
        }

        fn drain(&self) {
            let drained = self.context.drain_events::<ProjectileDto>();
            self.sent_projectiles.borrow_mut().extend(drained);
        }

        fn evil_ent_targeting(
            &self,
            victim: &GameObjectRef,
            sub_attack_interval: f32,
        ) -> Rc<EvilEntMob> {
            let ent_object = detached(
                &self.context,
                Master::LeftPlayer,
                PrefabType::EvilEnt,
                Vector3::ZERO,
            );
            ent_object.set_status(Status::Idle);
            ent_object.add_collider(CircleCollider::new(&ent_object, 1.2, false));
            ent_object.add_component_immediately(RigidBody::new(&ent_object, 10));
            self.register(&ent_object);
            let mob = EvilEntMob::new(
                &ent_object,
                180,
                0.45,
                // EvilEntPrefabInitializer builds the real ent with ANY, and BehaviorMob rejects a
                // target whose mask is not in this one, so GROUND here would drop every aerial
                // victim.
                TargetMask::Any.bit(),
                9,
                1.8,
                5.0,
                14.0,
                28,
                6.0,
                sub_attack_interval,
                PULL_MASS_LIMIT,
            );
            ent_object.add_component_immediately(mob.clone());
            mob.parent.set_target(Some(victim.clone()));
            mob
        }

        fn victim(&self, x: f32, mass: i32) -> GameObjectRef {
            self.victim_at(x, 0.0, mass)
        }

        fn victim_at(&self, x: f32, y: f32, mass: i32) -> GameObjectRef {
            let victim = self.target(PrefabType::RockSlime, x, y);
            victim.add_component_immediately(RigidBody::new(&victim, mass));
            victim
        }

        /// A target with no RigidBody at all, the way the player object is actually built.
        fn player_shaped_victim(&self, x: f32) -> GameObjectRef {
            self.target(PrefabType::Player, x, 0.0)
        }

        /// Java's TargetDummy: a BehaviorMob that is never started, just enough of a mob for the
        /// ent's detector to see the victim and for damage to land.
        fn target(&self, prefab_type: PrefabType, x: f32, y: f32) -> GameObjectRef {
            let target = detached(
                &self.context,
                Master::RightPlayer,
                prefab_type,
                Vector3::new(x, y, 0.0),
            );
            target.set_status(Status::Idle);
            target.add_collider(CircleCollider::new(&target, 0.5, false));
            target.add_component_immediately(BehaviorMob::new(
                &target,
                1000,
                0.0,
                TargetMask::Any.bit(),
                0.0,
                0.0,
                None,
            ));
            self.register(&target);
            target
        }
    }

    fn update_until(mob: &EvilEntMob, reached: impl Fn() -> bool) -> bool {
        for _ in 0..UPDATE_LIMIT {
            mob.update();
            if reached() {
                return true;
            }
        }
        false
    }

    fn victim_stunned(victim: &GameObject) -> bool {
        victim
            .get_component::<BehaviorMob>()
            .unwrap()
            .is_in_state::<StunState>()
    }

    fn victim_hp(victim: &GameObject) -> i32 {
        victim.get_component::<BehaviorMob>().unwrap().get_hp()
    }

    #[test]
    fn stun_prevents_a_ready_grab_from_interrupting_it() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, SUB_ATTACK_INTERVAL);
        mob.parent.set_stun(2.0);
        mob.update();
        assert!(mob.parent.is_stunned());
        assert!(!mob.is_in_grab_sequence());
    }

    #[test]
    fn grab_arm_stuns_and_smoothly_moves_a_light_victim_to_the_ent_front_before_the_fire_fist() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, SUB_ATTACK_INTERVAL);

        assert!(update_until(&mob, || victim_stunned(&victim)));
        assert_eq!(victim.get_position().x, 5.0);

        mob.update();
        let x = victim.get_position().x;
        assert!((1.7..=5.0).contains(&x), "{x}");

        assert!(update_until(&mob, || mob.parent.is_in_state::<FistState>()));
        assert!((victim.get_position().x - 1.7).abs() <= 0.0001);
        assert_eq!(victim.get_position().y, 0.0);
        assert_eq!(victim.get_position().z, 0.0);
        assert!(victim_stunned(&victim));
        mob.update();
        let types = fixture.sent_projectile_types();
        assert!(types.contains(&GRAB_ARM_PROJECTILE.to_string()));
        assert!(types.contains(&FIRE_FIST_PROJECTILE.to_string()));
    }

    #[test]
    fn grab_arm_moves_an_aerial_victim_to_the_ent_front() {
        let fixture = Fixture::new();
        let victim = fixture.victim_at(5.0, 2.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, SUB_ATTACK_INTERVAL);

        assert!(update_until(&mob, || mob.parent.is_in_state::<FistState>()));

        assert!((victim.get_position().x - 1.7).abs() <= 0.0001);
        assert_eq!(victim.get_position().y, 0.0);
        assert!(victim_stunned(&victim));
    }

    #[test]
    fn charge_gauge_reports_fractional_recharge() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, 10.0);
        mob.recharge_pull_charges();
        let gauge = mob.pull_charges.get_gauge();
        assert!(gauge.value > 0.0 && gauge.value < 1.0);
        assert_eq!(gauge.max_value, 3.0);
    }

    #[test]
    fn pull_charges_recover_one_per_interval_and_cap_at_three() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, SUB_ATTACK_INTERVAL);
        victim.destroy();

        for _ in 0..40 {
            mob.update();
        }

        assert_eq!(mob.get_pull_charges(), 3);
        let gauge = mob.pull_charges.get_gauge();
        assert_eq!(gauge.category, GaugeCategory::PullCharges);
        assert_eq!(gauge.value, 3.0);
        assert_eq!(gauge.max_value, 3.0);
    }

    #[test]
    fn saved_pull_charges_can_start_consecutive_grab_sequences() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, 10.0);
        mob.set_pull_charges(3);

        mob.update();
        assert_eq!(mob.get_pull_charges(), 2);
        assert_eq!(mob.pull_charges.get_gauge().value, 2.0);

        mob.parent.set_idle();
        mob.update();

        assert!(mob.parent.is_in_state::<GrabState>());
        assert_eq!(mob.get_pull_charges(), 1);
    }

    #[test]
    fn fire_fist_deals_the_configured_sub_damage() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, SUB_ATTACK_INTERVAL);

        assert!(update_until(&mob, || victim_hp(&victim) < 1000));

        assert_eq!(victim_hp(&victim), 972);
    }

    #[test]
    fn arm_impact_fractions_mirror_the_client_motion_table() {
        // The authority is the PunchMotion / GrabMotion / FireFistMotion table at the top of
        // StretchProjectile.cs in the client repository. These three literals are its extend
        // fractions; if this fails, one side moved without the other and the arms no longer
        // connect on the frame the server applies the hit.
        assert_eq!(PUNCH_IMPACT_FRACTION, 0.55);
        assert_eq!(GRAB_IMPACT_FRACTION, 0.22);
        assert_eq!(FIRE_FIST_IMPACT_FRACTION, 0.45);
    }

    #[test]
    fn grab_arm_projectile_stays_out_for_the_whole_drag() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, SUB_ATTACK_INTERVAL);

        mob.update();
        mob.update();

        let grab_state = mob
            .parent
            .state_machine()
            .current_state_as::<GrabState>()
            .expect("grab state");
        let reach_time = grab_state.get_reach_time();
        fixture.drain();
        let arm_duration = fixture
            .sent_projectiles
            .borrow()
            .iter()
            .find(|projectile| projectile.r#type == GRAB_ARM_PROJECTILE)
            .expect("grab arm projectile")
            .duration;

        // The client spends this fraction of the duration extending the arm, so the pull has to
        // start at exactly that point rather than once the arm is already coming back in.
        assert!((reach_time - arm_duration * GRAB_IMPACT_FRACTION).abs() <= 0.0001);
        // What is left after the arm arrives has to outlast the drag, because the client holds
        // the arm at full extension and re-aims it while the victim is reeled in.
        assert!(arm_duration >= reach_time + PULL_DURATION);
    }

    fn assert_punches_without_ever_grabbing(fixture: &Fixture, victim: &GameObjectRef) {
        let mob = fixture.evil_ent_targeting(victim, SUB_ATTACK_INTERVAL);
        mob.parent.start();

        assert!(update_until(&mob, || fixture
            .sent_projectile_types()
            .contains(&PUNCH_ARM_PROJECTILE.to_string())));
        let types = fixture.sent_projectile_types();
        assert!(!types.contains(&GRAB_ARM_PROJECTILE.to_string()));
        assert!(!types.contains(&FIRE_FIST_PROJECTILE.to_string()));
    }

    #[test]
    fn golem_mass_victim_never_opens_a_grab_and_is_punched_instead() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 10);
        assert_punches_without_ever_grabbing(&fixture, &victim);
    }

    #[test]
    fn immovable_victim_never_opens_a_grab() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, -1);
        assert_punches_without_ever_grabbing(&fixture, &victim);
    }

    #[test]
    fn victim_without_a_rigid_body_never_opens_a_grab() {
        // The player is exactly this shape: PlayerPrefabInitializer gives it a collider, a health
        // component, a status setter and an effect receiver, and no RigidBody at all. The null
        // check inside canBeDragged is the only thing keeping the grab off it, so it gets a test
        // of its own rather than riding on the mass checks.
        let fixture = Fixture::new();
        let victim = fixture.player_shaped_victim(5.0);
        assert_punches_without_ever_grabbing(&fixture, &victim);
    }

    #[test]
    fn grab_that_loses_its_drag_aborts_without_a_fire_fist() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, 30.0);
        mob.set_pull_charges(1);

        mob.update();
        mob.update();
        assert!(mob.parent.is_in_state::<GrabState>());

        // Draggable when the grab opened, not draggable by the time the arm lands.
        let rigid_body = victim.get_component::<RigidBody>().unwrap();
        victim.remove_component(rigid_body.as_ref());
        victim.flush_components();

        assert!(update_until(&mob, || mob.parent.is_in_state::<IdleState>()));
        let types = fixture.sent_projectile_types();
        assert!(types.contains(&GRAB_ARM_PROJECTILE.to_string()));
        assert!(!types.contains(&FIRE_FIST_PROJECTILE.to_string()));
        assert_eq!(mob.get_pull_charges(), 0);
    }

    #[test]
    fn destroyed_victim_aborts_the_grab_sequence_without_a_fire_fist() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, SUB_ATTACK_INTERVAL);

        mob.update();
        mob.update();
        victim.destroy();
        mob.update();

        assert!(mob.parent.is_in_state::<IdleState>());
        assert!(
            !fixture
                .sent_projectile_types()
                .contains(&FIRE_FIST_PROJECTILE.to_string())
        );
    }

    #[test]
    fn state_stolen_mid_sequence_lets_the_special_recover() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, 1.0);
        mob.set_pull_charges(1);

        mob.update();
        assert!(mob.parent.is_in_state::<GrabState>());

        // A sequence keeps recovering charges while it owns the state machine.
        mob.update();
        assert!((mob.get_pull_recharge_timer() - 0.2).abs() <= 0.0001);

        // What BehaviorMob.update does to us when the ent changes master, or when a movement
        // directive such as a rallying totem claims the state machine: the sequence is dropped
        // where it stands and never gets to clean up after itself.
        mob.parent.set_idle();

        mob.update();
        assert!((mob.get_pull_recharge_timer() - 0.3).abs() <= 0.0001);
        assert!(update_until(&mob, || mob.parent.is_in_state::<GrabState>()));
    }

    #[test]
    fn aborted_grab_consumes_only_the_charge_it_started_with() {
        let fixture = Fixture::new();
        let victim = fixture.victim(5.0, 1);
        let mob = fixture.evil_ent_targeting(&victim, 30.0);
        mob.set_pull_charges(1);

        mob.update();
        victim.destroy();
        mob.update();

        assert_eq!(mob.get_pull_charges(), 0);
    }
}
