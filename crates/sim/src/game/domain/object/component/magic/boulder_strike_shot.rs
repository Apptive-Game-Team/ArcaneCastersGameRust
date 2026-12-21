//! Port of `J/game/domain/object/component/magic/BoulderStrikeShot.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::shot::{Shot, ShotConfig, ShotTarget};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob_status_hooks::DirectionalShot;
use crate::game::domain::object::component::physic::boulder_strike_knockback::BoulderStrikeKnockback;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

pub struct BoulderStrikeConfig {
    pub shot: ShotConfig,
    pub collision_damage: i32,
    pub knockback_speed: f32,
    pub knockback_duration: f32,
}

pub struct BoulderStrikeShot {
    shot: Shot,
    collision_damage: i32,
    knockback_speed: f32,
    knockback_duration: f32,
    hit: Cell<bool>,
}

impl BoulderStrikeShot {
    pub fn new(game_object: &GameObject, config: BoulderStrikeConfig) -> Rc<Self> {
        Rc::new(Self {
            shot: Shot::build(game_object, config.shot),
            collision_damage: config.collision_damage,
            knockback_speed: config.knockback_speed,
            knockback_duration: config.knockback_duration,
            hit: Cell::new(false),
        })
    }
}

impl ShotTarget for BoulderStrikeShot {
    fn set_target(&self, target_position: Vector3) {
        self.shot.set_target(target_position);
    }
}

impl DirectionalShot for BoulderStrikeShot {
    fn get_direction(&self) -> Option<Vector3> {
        self.shot.get_direction()
    }
}

impl Collidable for BoulderStrikeShot {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        let game_object = self.game_object();
        if self.hit.get() || Rc::ptr_eq(other_object, &game_object) {
            return;
        }
        let damageables = other_object.get_components::<dyn Damageable>();
        if damageables.is_empty() {
            return;
        }

        self.hit.set(true);
        let attack_info = AttackInfo::with_elements(self.shot.damage, game_object.element_total())
            .with_attacker(&game_object);
        other_object.set_status(Status::Damaged);
        for damageable in damageables {
            damageable.on_damaged(attack_info.clone());
        }

        if let Some(direction) = self.shot.get_direction() {
            BoulderStrikeKnockback::apply(
                other_object,
                &game_object,
                direction,
                self.knockback_speed,
                self.knockback_duration,
                self.collision_damage,
            );
        }
        game_object.set_status(Status::Attack);
        game_object.destroy();
    }
}

impl Component for BoulderStrikeShot {
    fn base(&self) -> &ComponentBase {
        Component::base(&self.shot)
    }

    fn start(&self) {
        self.shot.start();
    }

    fn update(&self) {
        self.shot.update();
    }

    component_interfaces!(Collidable, DirectionalShot, ShotTarget);
}
