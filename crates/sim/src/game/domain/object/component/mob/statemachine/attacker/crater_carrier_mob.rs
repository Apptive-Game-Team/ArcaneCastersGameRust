//! Port of `J/game/domain/object/component/mob/statemachine/attacker/CraterCarrierMob.java`.
//!
//! A siege weapon must finish packing before shared movement AI can take over.
//!
//! Java's inner state classes extend `AttackState` and `StunState`; here `SiegeAttackState` and
//! `CarrierStunState` wrap them, so the `instanceof` checks of `setState` test both types.

use std::any::Any;
use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, AttackState, BehaviorMob, IdleState, StunState};
use crate::game::domain::object::component::magic::crater_shell::CraterShell;
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::statemachine::state_machine_mob::State;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

const MUZZLE_HEIGHT: f32 = 0.8;

pub struct CraterCarrierMob {
    parent: BehaviorMob,
    this: Weak<CraterCarrierMob>,
    damage: i32,
    setup_duration: f32,
    recovery_duration: f32,
    deployed: Cell<bool>,
    finishing_stun: Cell<bool>,
}

fn is<S: State>(state: &Rc<dyn State>) -> bool {
    (state.as_ref() as &dyn Any).is::<S>()
}

/// `state instanceof StunState`: the plain one or the carrier's subclass.
fn is_stun(state: &Rc<dyn State>) -> bool {
    is::<StunState>(state) || is::<CarrierStunState>(state)
}

/// Sets `flag` for the lifetime of the guard: Java's `try { .. } finally { flag = false; }`.
struct FlagGuard<'a>(&'a Cell<bool>);

impl<'a> FlagGuard<'a> {
    fn raise(flag: &'a Cell<bool>) -> Self {
        flag.set(true);
        Self(flag)
    }
}

impl Drop for FlagGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

impl CraterCarrierMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        hp: i32,
        speed: f32,
        damage: i32,
        interval: f32,
        range: f32,
        setup_duration: f32,
        recovery_duration: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let parent = BehaviorMob::build(
                game_object,
                this,
                hp,
                speed,
                TargetMask::Ground.bit(),
                interval,
                range,
                None,
                false,
            );
            let owner = this.clone();
            parent.set_behavior(Some(Rc::new(move |enemy: &GameObjectRef| {
                owner.upgrade().is_some_and(|owner| owner.fire(enemy))
            })));
            Self {
                parent,
                this: this.clone(),
                damage,
                setup_duration,
                recovery_duration,
                deployed: Cell::new(false),
                finishing_stun: Cell::new(false),
            }
        })
    }

    fn fire(&self, enemy: &GameObjectRef) -> bool {
        let mob = &self.parent;
        let game_object = mob.game_object();
        if !game_object.is_active()
            || game_object.is_dying()
            || !mob.is_valid_target(Some(enemy))
            || !mob.within_attack_range(mob.get_attack_range())
        {
            return false;
        }
        let position = game_object.get_position();
        let shell = GameObject::new(
            game_object.get_master(),
            PrefabType::CraterShell,
            Vector3::new(
                position.get_x(),
                position.get_y() + MUZZLE_HEIGHT,
                position.get_z(),
            ),
            &mob.mob_base().component_base().game_context(),
        );
        shell
            .get_component::<CraterShell>()
            .expect("the crater shell prefab carries a CraterShell")
            .launch(enemy.get_position(), self.damage, &game_object);
        game_object.set_status(Status::Attack);
        true
    }

    fn set_status(&self, status: Status) {
        self.parent.game_object().set_status(status);
    }

    fn delta_time(&self) -> f32 {
        self.parent
            .mob_base()
            .component_base()
            .game_context()
            .get_delta_time()
    }

    fn idle_state(&self) -> Rc<dyn State> {
        Rc::new(IdleState::new(self.parent.this_weak()))
    }
}

impl AsBehaviorMob for CraterCarrierMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }

    fn set_state(&self, next: Rc<dyn State>) {
        // BehaviorMob checks rally directives before advancing the current state. Those requests
        // must neither release a stun nor restart the packing timer every tick.
        let current = self.parent.state_machine().current_state();
        let current_is = |test: fn(&Rc<dyn State>) -> bool| current.as_ref().is_some_and(test);
        if current_is(is_stun) && !self.finishing_stun.get() && !is_stun(&next) {
            return;
        }
        if current_is(is::<RecoveryState>) && !is_stun(&next) {
            return;
        }
        let mut next = next;
        if is::<AttackState>(&next) {
            next = Rc::new(DeploymentState::new(self.this.clone()));
        }
        if self.deployed.get()
            && !(is::<DeploymentState>(&next)
                || is::<SiegeAttackState>(&next)
                || is::<RecoveryState>(&next)
                || is_stun(&next))
        {
            next = Rc::new(RecoveryState::new(self.this.clone()));
        }
        self.parent.super_set_state(next);
    }

    fn set_stun(&self, duration: f32) {
        self.parent
            .set_state(Rc::new(CarrierStunState::new(self.this.clone(), duration)));
    }

    fn set_idle(&self) {
        let _finishing = FlagGuard::raise(&self.finishing_stun);
        self.parent.super_set_idle();
    }
}

crate::impl_behavior_mob_component!(CraterCarrierMob);

struct DeploymentState {
    owner: Weak<CraterCarrierMob>,
    elapsed: Cell<f32>,
}

impl DeploymentState {
    fn new(owner: Weak<CraterCarrierMob>) -> Self {
        Self {
            owner,
            elapsed: Cell::new(0.0),
        }
    }
}

impl State for DeploymentState {
    fn on_enter(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        owner.deployed.set(true);
        owner.set_status(Status::Deploying);
    }

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        owner.set_status(Status::Deploying);
        let mob = &owner.parent;
        let target = mob.get_target();
        if !mob.is_valid_target(target.as_deref())
            || !mob.within_attack_range(mob.get_attack_range())
        {
            mob.set_state(owner.idle_state());
            return;
        }
        self.elapsed.set(self.elapsed.get() + owner.delta_time());
        if self.elapsed.get() >= owner.setup_duration {
            mob.super_set_state(Rc::new(SiegeAttackState::new(owner.this.clone())));
            if let Some(target) = target {
                owner.fire(&target);
            }
        }
    }

    fn on_exit(&self) {}
}

struct SiegeAttackState {
    owner: Weak<CraterCarrierMob>,
    attack: AttackState,
}

impl SiegeAttackState {
    fn new(owner: Weak<CraterCarrierMob>) -> Self {
        let behavior_owner = owner
            .upgrade()
            .map(|owner| owner.parent.this_weak())
            .unwrap_or_else(|| {
                let dropped: Weak<dyn AsBehaviorMob> = Weak::<CraterCarrierMob>::new();
                dropped
            });
        Self {
            owner,
            attack: AttackState::new(behavior_owner),
        }
    }
}

impl State for SiegeAttackState {
    fn on_enter(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.set_status(Status::Deployed);
        }
    }

    fn on_update(&self) {
        // Restore the persistent pose after transient Attack/Damaged, but keep a new Attack
        // emitted by the attack state's update visible in this frame.
        if let Some(owner) = self.owner.upgrade() {
            owner.set_status(Status::Deployed);
        }
        self.attack.on_update();
    }

    fn on_exit(&self) {
        self.attack.on_exit();
    }
}

struct RecoveryState {
    owner: Weak<CraterCarrierMob>,
    elapsed: Cell<f32>,
}

impl RecoveryState {
    fn new(owner: Weak<CraterCarrierMob>) -> Self {
        Self {
            owner,
            elapsed: Cell::new(0.0),
        }
    }
}

impl State for RecoveryState {
    fn on_enter(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.set_status(Status::Recovering);
        }
    }

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        owner.set_status(Status::Recovering);
        self.elapsed.set(self.elapsed.get() + owner.delta_time());
        if self.elapsed.get() >= owner.recovery_duration {
            owner.deployed.set(false);
            owner.set_status(Status::Idle);
            owner.parent.super_set_state(owner.idle_state());
        }
    }

    fn on_exit(&self) {}
}

struct CarrierStunState {
    owner: Weak<CraterCarrierMob>,
    stun: StunState,
}

impl CarrierStunState {
    fn new(owner: Weak<CraterCarrierMob>, duration: f32) -> Self {
        let behavior_owner = owner
            .upgrade()
            .map(|owner| owner.parent.this_weak())
            .unwrap_or_else(|| {
                let dropped: Weak<dyn AsBehaviorMob> = Weak::<CraterCarrierMob>::new();
                dropped
            });
        Self {
            owner,
            stun: StunState::new(behavior_owner, duration),
        }
    }

    fn pose(owner: &CraterCarrierMob) -> Status {
        if owner.deployed.get() {
            Status::Recovering
        } else {
            Status::Idle
        }
    }
}

impl State for CarrierStunState {
    fn on_enter(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.set_status(Self::pose(&owner));
        }
    }

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        owner.set_status(Self::pose(&owner));
        let _finishing = FlagGuard::raise(&owner.finishing_stun);
        self.stun.on_update();
    }

    fn on_exit(&self) {
        self.stun.on_exit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::component::Component;
    use crate::game::domain::object::component::mob::detector::detector::{Detector, TargetFilter};
    use crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::MoveState;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::test_support::{context_with_parameters, detached};
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../mob/statemachine/attacker/CraterCarrierMobTest.java

    /// Java mocks the detector; this one never finds anything.
    struct NoDetector;

    impl Detector for NoDetector {
        fn detect_with(
            &self,
            _self_object: &GameObject,
            _filter: TargetFilter<'_>,
        ) -> Option<GameObjectRef> {
            None
        }
    }

    struct Fixture {
        context: Rc<GameContext>,
        self_object: GameObjectRef,
        enemy: GameObjectRef,
        mob: Rc<CraterCarrierMob>,
    }

    fn object(
        context: &GameContext,
        master: Master,
        prefab_type: PrefabType,
        x: f32,
    ) -> GameObjectRef {
        let object = detached(context, master, prefab_type, Vector3::new(x, 0.0, 5.0));
        object.add_collider(CircleCollider::new(&object, 0.35, false));
        object.set_status(Status::Idle);
        object
    }

    fn prepare() -> Fixture {
        // The real CraterShellPrefabInitializer gives each shell its CraterShell.
        let context = context_with_parameters(&[
            ("crater_shell", "speed", 6.0),
            ("crater_shell", "radius", 1.4),
        ]);
        context.set_delta_time(0.1);
        let self_object = object(&context, Master::LeftPlayer, PrefabType::CraterCarrier, 1.0);
        let enemy = object(&context, Master::RightPlayer, PrefabType::MiniRock, 5.0);
        let mob = CraterCarrierMob::new(&self_object, 440, 0.65, 150, 2.6, 7.0, 1.2, 0.9);
        self_object.add_component_immediately(mob.clone());
        mob.parent.set_detector(Rc::new(NoDetector));
        self_object.add_component_immediately(RigidBody::new(&self_object, 4));
        mob.parent.set_target(Some(enemy.clone()));
        mob.parent.set_target_radius(0.35);
        mob.parent
            .set_state(Rc::new(AttackState::new(mob.parent.this_weak())));
        Fixture {
            context,
            self_object,
            enemy,
            mob,
        }
    }

    impl Fixture {
        fn tick(&self, count: i32) {
            for _ in 0..count {
                self.mob
                    .parent
                    .state_machine()
                    .current_state()
                    .expect("a current state")
                    .on_update();
            }
        }

        fn shells(&self) -> usize {
            self.context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
                .iter()
                .filter(|created| created.get_type() == PrefabType::CraterShell)
                .count()
        }

        fn created(&self) -> usize {
            self.context
                .get_game_session_data()
                .game_objects_to_add_len()
        }

        fn move_state(&self) -> Rc<dyn State> {
            Rc::new(MoveState::new(self.mob.parent.this_weak()))
        }
    }

    #[test]
    fn deploys_before_first_shot_then_keeps_the_normal_attack_cadence_and_restores_phase() {
        let fixture = prepare();
        fixture.tick(11);
        assert_eq!(fixture.created(), 0);
        assert_eq!(fixture.self_object.get_status(), Status::Deploying);
        fixture.tick(2);
        assert_eq!(fixture.shells(), 1);
        assert_eq!(fixture.self_object.get_status(), Status::Deployed);
        fixture.self_object.set_status(Status::Damaged);
        fixture.tick(1);
        assert_eq!(fixture.self_object.get_status(), Status::Deployed);
        fixture.tick(27);
        assert_eq!(fixture.shells(), 2);
    }

    #[test]
    fn target_loss_during_setup_cancels_shot_and_repeated_move_requests_cannot_skip_or_reset_packing()
     {
        let fixture = prepare();
        fixture.tick(3);
        fixture.enemy.destroy();
        fixture.tick(1);
        assert_eq!(fixture.self_object.get_status(), Status::Recovering);
        for _ in 0..8 {
            fixture.mob.parent.set_state(fixture.move_state());
            fixture.tick(1);
            assert_eq!(fixture.self_object.get_status(), Status::Recovering);
        }
        fixture.tick(2);
        assert_eq!(fixture.self_object.get_status(), Status::Idle);
        assert_eq!(fixture.created(), 0);
    }

    #[test]
    fn leaving_attack_range_requires_packing_before_walking() {
        let fixture = prepare();
        fixture.tick(13);
        fixture.enemy.set_position(Vector3::new(17.0, 0.0, 0.0));
        fixture.tick(1);
        assert_eq!(fixture.self_object.get_status(), Status::Recovering);
        assert_eq!(
            fixture
                .self_object
                .get_component::<RigidBody>()
                .unwrap()
                .get_velocity()
                .distance(Vector3::ZERO),
            0.0
        );
    }

    #[test]
    fn stun_blocks_directive_requests_and_still_requires_packing_on_expiry() {
        let fixture = prepare();
        fixture.tick(3);
        fixture.mob.parent.set_stun(0.5);
        for _ in 0..4 {
            fixture.mob.parent.set_state(fixture.move_state());
            fixture.tick(1);
            assert!(fixture.mob.parent.is_in_state::<CarrierStunState>());
        }
        fixture.tick(3);
        assert_eq!(fixture.self_object.get_status(), Status::Recovering);
        fixture.tick(10);
        assert_eq!(fixture.self_object.get_status(), Status::Idle);
        assert_eq!(fixture.created(), 0);
    }

    #[test]
    fn ownership_reset_also_packs_instead_of_resuming_an_old_target() {
        let fixture = prepare();
        fixture.tick(3);
        fixture.mob.start(); // GameObject.setMaster restarts components
        assert_eq!(fixture.self_object.get_status(), Status::Recovering);
        fixture.tick(10);
        assert_eq!(fixture.created(), 0);
    }

    #[test]
    fn lethal_delayed_damage_cannot_launch_a_shot_on_the_same_update() {
        let fixture = prepare();
        fixture.tick(11);
        fixture.self_object.destroy();
        fixture.tick(2);
        assert_eq!(fixture.created(), 0);
    }
}
