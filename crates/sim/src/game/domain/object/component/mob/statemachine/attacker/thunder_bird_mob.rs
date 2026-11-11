//! Port of `J/game/domain/object/component/mob/statemachine/attacker/ThunderBirdMob.java`.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::statemachine::state_machine_mob::State;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;
use crate::game::util::source_key::SourceKey;

const ATTACKABLE_HEIGHT: i32 = 3;
const ATTACK_THRESHOLD: f32 = 0.5;

pub struct ThunderBirdMob {
    parent: BehaviorMob,
    this: Weak<ThunderBirdMob>,
    damage: i32,
    self_radius: Cell<f32>,
}

/// `getFirstCircleCollider().orElseThrow().getRadius()`.
fn first_circle_radius(game_object: &GameObject) -> f32 {
    game_object
        .get_first_circle_collider()
        .and_then(|collider| collider.as_circle().map(CircleCollider::get_radius))
        .expect("No value present")
}

impl ThunderBirdMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            // The bird engages from its hover height and only then dives, so the vertical gap to
            // a ground target must not gate the engagement.
            let parent = BehaviorMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                attack_range,
                None,
                true,
            );
            parent.set_behavior(Some(Self::predicate(this.clone())));
            Self {
                parent,
                this: this.clone(),
                damage,
                self_radius: Cell::new(0.0),
            }
        })
    }

    fn predicate(this: Weak<ThunderBirdMob>) -> Behavior {
        Rc::new(move |target: &GameObjectRef| {
            let Some(mob) = target.get_component::<dyn Mob>() else {
                return false;
            };
            let Some(bird) = this.upgrade() else {
                return false;
            };

            if bird.parent.game_object().get_position().y < ATTACKABLE_HEIGHT as f32 {
                bird.parent.set_state(bird.floating_state());
                return true;
            }

            bird.parent.set_state(bird.attacking_state(mob));
            true
        })
    }

    /// `new AttackingState(target)`.
    pub fn attacking_state(&self, target: Rc<dyn Mob>) -> Rc<dyn State> {
        Rc::new(AttackingState::new(self.this.clone(), target))
    }

    /// `new FloatingState()`.
    pub fn floating_state(&self) -> Rc<dyn State> {
        Rc::new(FloatingState::new(self.this.clone()))
    }

    /// `start()`.
    pub fn start(&self) {
        self.parent.start();
        self.self_radius
            .set(first_circle_radius(&self.parent.game_object()));
    }

    fn calculate_damage(&self, start_pos: Vector3) -> i32 {
        (self.damage as f32 * (start_pos.y - self.parent.game_object().get_position().y)
            / (ATTACKABLE_HEIGHT as f32 - ATTACK_THRESHOLD)) as i32
    }
}

// ---- states ----

pub struct AttackingState {
    owner: Weak<ThunderBirdMob>,
    target: Rc<dyn Mob>,
    target_radius: Cell<f32>,
    start_pos: Cell<Vector3>,
}

impl AttackingState {
    pub fn new(owner: Weak<ThunderBirdMob>, target: Rc<dyn Mob>) -> Self {
        Self {
            owner,
            target,
            target_radius: Cell::new(0.0),
            start_pos: Cell::new(Vector3::ZERO),
        }
    }
}

impl State for AttackingState {
    fn on_enter(&self) {
        let Some(bird) = self.owner.upgrade() else {
            return;
        };
        let game_object = bird.parent.game_object();
        if let Some(z_physics) = game_object.get_component::<ZPhysics>() {
            z_physics.lock_hover(SourceKey::of(self));
        }
        self.start_pos.set(game_object.get_position());
        self.target_radius
            .set(first_circle_radius(&self.target.mob_base().game_object()));
        game_object.set_status(Status::Attack);
    }

    fn on_exit(&self) {
        let Some(bird) = self.owner.upgrade() else {
            return;
        };
        if let Some(z_physics) = bird.parent.game_object().get_component::<ZPhysics>() {
            z_physics.unlock_hover(SourceKey::of(self));
        }
    }

    fn on_update(&self) {
        let Some(bird) = self.owner.upgrade() else {
            return;
        };
        let game_object = bird.parent.game_object();
        let target_object = self.target.mob_base().game_object();
        if game_object.get_status() == Status::Attack {
            game_object.set_status(Status::Move);
        }
        if !bird.parent.is_valid_target(Some(&target_object)) {
            bird.parent.set_state(bird.floating_state());
            return;
        }

        if target_object
            .get_position()
            .distance(game_object.get_position())
            - self.target_radius.get() as f64
            - bird.self_radius.get() as f64
            > ATTACK_THRESHOLD as f64
        {
            let last_y = game_object.get_position().y;
            let start_pos = self.start_pos.get();
            let t = bird
                .parent
                .dive_progress(start_pos, target_object.get_position().y);

            let mut next_pos = Vector3::lerp(start_pos, target_object.get_position(), t);
            next_pos.set_y(last_y);
            game_object.set_position(next_pos);
            return;
        }

        self.target.on_damaged(
            AttackInfo::with_elements(
                bird.calculate_damage(self.start_pos.get()),
                game_object.element_total(),
            )
            .with_attacker(&game_object),
        );
        bird.parent.set_state(bird.floating_state());
    }
}

pub struct FloatingState {
    owner: Weak<ThunderBirdMob>,
}

impl FloatingState {
    pub fn new(owner: Weak<ThunderBirdMob>) -> Self {
        Self { owner }
    }
}

impl State for FloatingState {
    fn on_enter(&self) {}

    fn on_exit(&self) {}

    fn on_update(&self) {
        let Some(bird) = self.owner.upgrade() else {
            return;
        };
        if bird.parent.game_object().get_position().y < ATTACKABLE_HEIGHT as f32 {
            return;
        }

        bird.parent.set_idle();
    }
}

// ---- the component impls ----

impl AsBehaviorMob for ThunderBirdMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

impl Component for ThunderBirdMob {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        ThunderBirdMob::start(self);
    }

    fn update(&self) {
        self.parent.update();
    }

    fn on_destroy(&self) {
        self.parent.on_destroy();
    }

    crate::behavior_mob_interfaces!();
}

impl Mob for ThunderBirdMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.parent.on_death();
    }
}

crate::impl_mob_damageable!(ThunderBirdMob);
crate::impl_mob_traits!(ThunderBirdMob);
crate::impl_behavior_mob_traits!(ThunderBirdMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::config::game_config;
    use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::test_support::{TestMob, context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::{Master, Status};

    #[test]
    fn stops_diving_at_an_already_destroyed_target() {
        let context = context();
        context.set_delta_time(0.05);

        let target_object = detached(
            &context,
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::new(1.0, 0.0, 0.0),
        );
        target_object.set_status(Status::Idle);
        target_object.add_collider(CircleCollider::new(&target_object, 0.5, false));
        context
            .get_game_session_data()
            .push_game_object(target_object.clone());
        let target_mob = TestMob::new(&target_object, 100, 0.0);
        target_object.add_component_immediately(target_mob.clone());

        let bird = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::ThunderBird,
            Vector3::new(0.0, game_config::AERIAL_MOB_INIT_HEIGHT, 0.0),
        );
        bird.set_status(Status::Idle);
        bird.add_collider(CircleCollider::new(&bird, 0.3, false));
        bird.add_component_immediately(RigidBody::new(&bird, 1));
        context
            .get_game_session_data()
            .push_game_object(bird.clone());
        let mob = ThunderBirdMob::new(&bird, 10, 1.5, TargetMask::Ground.bit(), 5, 3.0, 4.0);
        bird.add_component_immediately(mob.clone());
        mob.start();
        mob.as_behavior_mob()
            .set_state(mob.attacking_state(target_mob.clone()));
        assert_eq!(bird.get_status(), Status::Attack);
        let position_before_update = bird.get_position();
        target_object.destroy();

        Component::update(mob.as_ref());

        assert_eq!(target_mob.get_hp(), 100);
        assert_eq!(bird.get_position(), position_before_update);
        assert_ne!(bird.get_status(), Status::Attack);
    }
}
