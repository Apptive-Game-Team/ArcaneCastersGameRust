//! Port of `J/game/domain/object/component/physic/BoulderStrikeKnockback.java`.
//!
//! Not part of the magic components in Java's package layout, but `BoulderStrikeShot` needs it and
//! no other track ports it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use super::collidable::Collidable;
use super::forced_movement;
use super::rigid_body::RigidBody;
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::magic::{
    can_attack, create_projection_between_positions,
};
use crate::game::domain::object::component::mob_status_hooks::StunnableBehavior;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

pub const IMPACT_PROJECTILE: &str = "BoulderStrikeImpact";

pub struct BoulderStrikeKnockback {
    base: ComponentBase,
    source: RefCell<Option<GameObjectRef>>,
    direction: Cell<Vector3>,
    speed: Cell<f32>,
    remaining: Cell<f32>,
    collision_damage: Cell<i32>,
    resolved: Cell<bool>,
}

impl BoulderStrikeKnockback {
    fn new(
        target: &GameObject,
        source: &GameObjectRef,
        direction: Vector3,
        speed: f32,
        duration: f32,
        collision_damage: i32,
    ) -> Rc<Self> {
        let knockback = Rc::new(Self {
            base: ComponentBase::new(target),
            source: RefCell::new(None),
            direction: Cell::new(Vector3::ZERO),
            speed: Cell::new(0.0),
            remaining: Cell::new(0.0),
            collision_damage: Cell::new(0),
            resolved: Cell::new(false),
        });
        knockback.refresh(source, direction, speed, duration, collision_damage);
        knockback
    }

    /// False when the target cannot be moved (no rigid body, or an immovable mass).
    pub fn apply(
        target: &GameObjectRef,
        source: &GameObjectRef,
        direction: Vector3,
        speed: f32,
        duration: f32,
        collision_damage: i32,
    ) -> bool {
        let Some(rigid_body) = target.get_component::<RigidBody>() else {
            return false;
        };
        if forced_movement::mass_multiplier(rigid_body.get_mass()) == 0.0 {
            return false;
        }

        let existing = target
            .get_components::<BoulderStrikeKnockback>()
            .into_iter()
            .next()
            .or_else(|| {
                target
                    .get_components_to_add_of::<BoulderStrikeKnockback>()
                    .into_iter()
                    .next()
            });
        match existing {
            Some(existing) => {
                existing.refresh(source, direction, speed, duration, collision_damage)
            }
            None => target.add_component(BoulderStrikeKnockback::new(
                target,
                source,
                direction,
                speed,
                duration,
                collision_damage,
            )),
        }
        true
    }

    fn refresh(
        &self,
        source: &GameObjectRef,
        direction: Vector3,
        speed: f32,
        duration: f32,
        collision_damage: i32,
    ) {
        *self.source.borrow_mut() = Some(source.clone());
        self.direction.set(direction.grounded().normalize());
        self.speed.set(speed);
        self.remaining.set(duration);
        self.collision_damage.set(collision_damage);
        self.resolved.set(false);
    }

    fn is_collision_damage_target(&self, other_object: &GameObjectRef) -> bool {
        if std::ptr::eq(other_object.as_ref(), self.game_object().as_ref()) {
            return false;
        }
        other_object.get_type() == PrefabType::Wall
            || other_object.get_type() == PrefabType::RockRemnant
            || self.is_enemy_unit(other_object)
    }

    fn is_enemy_unit(&self, other_object: &GameObjectRef) -> bool {
        let Some(source) = self.source.borrow().clone() else {
            return false;
        };
        other_object.is_active()
            && can_attack(&source, other_object)
            && !other_object.get_components::<dyn Damageable>().is_empty()
    }

    fn apply_damage(target: &GameObject, attack_info: &AttackInfo) {
        let damageables = target.get_components::<dyn Damageable>();
        if damageables.is_empty() {
            return;
        }
        target.set_status(Status::Damaged);
        for damageable in damageables {
            damageable.on_damaged(attack_info.clone());
        }
    }

    fn expire(&self) {
        self.game_object().remove_component(self);
    }
}

impl Collidable for BoulderStrikeKnockback {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}

    fn on_collision(&self, other_object: &GameObjectRef) {
        if self.resolved.get() || !self.is_collision_damage_target(other_object) {
            return;
        }
        self.resolved.set(true);
        let game_object = self.game_object();
        let source = self.source.borrow().clone();
        let mut attack_info = AttackInfo::with_elements(
            self.collision_damage.get(),
            BTreeSet::from([ElementType::Rock, ElementType::Wind]),
        );
        if let Some(source) = &source {
            attack_info = attack_info.with_attacker(source);
        }
        Self::apply_damage(&game_object, &attack_info);
        if self.is_enemy_unit(other_object) {
            Self::apply_damage(other_object, &attack_info);
        }

        let impact_position =
            Vector3::lerp(game_object.get_position(), other_object.get_position(), 0.5);
        create_projection_between_positions(
            &self.game_context(),
            impact_position,
            impact_position,
            IMPACT_PROJECTILE,
            0.35,
        );
        self.expire();
    }
}

impl Component for BoulderStrikeKnockback {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        if let Some(behavior_mob) = self.game_object().get_component::<dyn StunnableBehavior>() {
            behavior_mob.set_stun(self.remaining.get());
        }
    }

    fn update(&self) {
        let delta_time = self.game_context().get_delta_time();
        if self.resolved.get() || delta_time <= 0.0 || self.remaining.get() <= 0.0 {
            self.expire();
            return;
        }

        let Some(rigid_body) = self.game_object().get_component::<RigidBody>() else {
            self.expire();
            return;
        };

        let active_fraction = (self.remaining.get() / delta_time).min(1.0);
        let velocity = self.speed.get()
            * forced_movement::mass_multiplier(rigid_body.get_mass())
            * active_fraction;
        rigid_body.add_velocity(self.direction.get().multiply(velocity));

        self.remaining.set(self.remaining.get() - delta_time);
        if self.remaining.get() <= 0.0 {
            self.expire();
        }
    }

    component_interfaces!(Collidable);
}
