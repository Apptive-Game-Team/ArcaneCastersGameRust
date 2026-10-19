//! Port of `J/game/domain/object/component/effect/statuseffect/KnockbackStatusEffect.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::base_status_effect::{BaseStatusEffect, StatusEffectState};
use crate::component_interfaces;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
use crate::game::domain::object::component::mob_status_hooks::StunnableBehavior;
use crate::game::domain::object::component::physic::forced_movement;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Effect;
use crate::status_effect_accessors;

const KNOCKBACK_DURATION: f32 = 0.5;
const KNOCKBACK_POWER: f32 = 2.0;
const KNOCKBACK_POWER_Z: f32 = 10.0;
const PROX_MIN: f32 = 0.2;

pub struct KnockbackStatusEffect {
    status: StatusEffectState,
    knockback_dir: Vector3,
    proximity: f32,
    mass_multiplier: f32,
    // 누적 이동 거리
    moved: Cell<f32>,
}

impl KnockbackStatusEffect {
    pub fn new(owner: &GameObject, dir: Vector3, prox: f32, key: StatusEffectKey) -> Rc<Self> {
        Rc::new(Self {
            status: StatusEffectState::new(owner, KNOCKBACK_DURATION, key, Some(Effect::Knockback)),
            knockback_dir: dir,
            proximity: f32::max(prox, PROX_MIN),
            mass_multiplier: forced_movement::mass_multiplier_of(owner),
            moved: Cell::new(0.0),
        })
    }
}

impl BaseStatusEffect for KnockbackStatusEffect {
    status_effect_accessors!(status);

    fn on_attacked(&self, _attack_type: ElementType) {}

    fn expire(&self) {
        if let Some(z_physics) = self.game_object().get_component::<ZPhysics>() {
            z_physics.add_impulse_z(-KNOCKBACK_POWER_Z * self.proximity * self.mass_multiplier);
        }
        self.expire_base();
    }
}

impl Component for KnockbackStatusEffect {
    fn base(&self) -> &ComponentBase {
        self.status.base()
    }

    fn start(&self) {
        let game_object = self.game_object();
        if let Some(z_physics) = game_object.get_component::<ZPhysics>() {
            z_physics.add_impulse_z(KNOCKBACK_POWER_Z * self.proximity * self.mass_multiplier);
        }
        if let Some(behavior) = game_object.get_component::<dyn StunnableBehavior>() {
            behavior.set_stun(KNOCKBACK_DURATION);
        }
    }

    fn update(&self) {
        let dt = self.game_context().get_delta_time();
        let speed = KNOCKBACK_POWER / KNOCKBACK_DURATION;
        let mut step = speed * dt;
        let remain = KNOCKBACK_POWER - self.moved.get();
        if step > remain {
            step = remain;
        }
        if step <= 0.0 {
            self.expire();
            return;
        }
        if let Some(rigid_body) = self.game_object().get_component::<RigidBody>() {
            let velocity = step / dt;
            rigid_body.add_velocity(
                self.knockback_dir
                    .multiply(velocity * self.proximity * self.mass_multiplier),
            );
        }
        self.moved.set(self.moved.get() + step);
    }

    fn on_destroy(&self) {
        self.on_destroy_base();
    }

    component_interfaces!(BaseStatusEffect);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::statuseffect::snared_status_effect::SnaredStatusEffect;
    use crate::game::domain::object::component::test_support::{TestMob, context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    // J/.../component/effect/statuseffect/KnockbackStatusEffectTest.java
    #[test]
    fn moves_and_lifts_by_inverse_square_root_of_mass() {
        let context = context();
        context.set_delta_time(0.1);
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let rigid_body = RigidBody::new(&owner, 10);
        owner.add_component_immediately(rigid_body.clone());
        owner.add_component_immediately(ZPhysics::new(&owner));

        let knockback = KnockbackStatusEffect::new(
            &owner,
            Vector3::RIGHT,
            1.0,
            StatusEffectKey::KnockbackReceive,
        );
        owner.add_component_immediately(knockback.clone());
        knockback.start();
        for _ in 0..6 {
            knockback.update();
        }

        // five steps of 0.4 reach the full power of 2; the sixth update has nothing left and expires
        let moved_distance = rigid_body.get_velocity().get_x() * 0.1;
        assert!((moved_distance - 2.0 / 10f32.sqrt()).abs() < 0.0001);
        owner.flush_components();
        assert!(!owner.has_component::<KnockbackStatusEffect>());
        assert!(!owner.has_effect(Effect::Knockback));
    }

    #[test]
    fn a_light_target_moves_further_than_a_heavy_one() {
        let context = context();
        context.set_delta_time(0.1);
        let travel = |mass: i32| {
            let owner = detached(
                &context,
                Master::LeftPlayer,
                PrefabType::DragonFlame,
                Vector3::ZERO,
            );
            let rigid_body = RigidBody::new(&owner, mass);
            owner.add_component_immediately(rigid_body.clone());
            let knockback = KnockbackStatusEffect::new(
                &owner,
                Vector3::RIGHT,
                1.0,
                StatusEffectKey::KnockbackReceive,
            );
            knockback.update();
            rigid_body.get_velocity().get_x()
        };
        assert!(travel(1) > travel(4));
    }

    #[test]
    fn expiration_keeps_speed_modifier_owned_by_another_status_effect() {
        let context = context();
        context.set_delta_time(1.0);
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let mob = TestMob::new(&owner, 10, 10.0);
        owner.add_component_immediately(mob.clone());

        let snare = SnaredStatusEffect::new(&owner, 3.0, 0, 0.5, StatusEffectKey::SnaredReceive);
        owner.add_component_immediately(snare.clone());
        snare.start();
        assert_eq!(mob.get_speed().borrow().total(), 5.0);

        let knockback = KnockbackStatusEffect::new(
            &owner,
            Vector3::new(1.0, 0.0, 0.0),
            1.0,
            StatusEffectKey::KnockbackReceive,
        );
        owner.add_component_immediately(knockback.clone());
        knockback.start();
        knockback.update();
        knockback.update();
        owner.flush_components();

        assert!(!owner.has_component::<KnockbackStatusEffect>());
        assert!(owner.has_component::<SnaredStatusEffect>());
        assert_eq!(mob.get_speed().borrow().total(), 5.0);
    }

    use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
}
