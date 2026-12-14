//! Port of `J/game/domain/object/component/magic/Shot.java`.
//!
//! `Shot` has subclasses that Java code finds with `getComponent(Shot.class)` (`PushShot`,
//! `WindBladeShot`, `BoulderStrikeShot`, `VineToss`, `ChainShot`, `RollingRock`). Each subclass
//! here embeds a `Shot` and forwards what it does not override. The two things callers ask of a
//! `Shot` are traits, so `get_component::<dyn ShotTarget>()` finds every subclass:
//! [`ShotTarget`] for `setTarget` and `DirectionalShot` for `getDirection`.

use std::cell::Cell;
use std::rc::Rc;

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::detector::target_category::TargetCategory;
use crate::game::domain::object::component::mob_status_hooks::DirectionalShot;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

/// `Shot.setTarget(Vector3)`, overridable by a subclass.
pub trait ShotTarget {
    fn set_target(&self, target_position: Vector3);
}

pub struct Shot {
    base: ComponentBase,
    pub(crate) speed: f32,
    direction: Cell<Option<Vector3>>,
    pub(crate) damage: i32,
    explosion_triggered: Cell<bool>,
}

impl Shot {
    const IMPACT_EXPLOSION_RADIUS: f32 = 1.0;

    pub fn new(game_object: &GameObject, damage: i32, speed: f32) -> Rc<Self> {
        Rc::new(Self::build(game_object, damage, speed))
    }

    /// The value itself, for a subclass that embeds it.
    pub(crate) fn build(game_object: &GameObject, damage: i32, speed: f32) -> Self {
        Self {
            base: ComponentBase::new(game_object),
            speed,
            direction: Cell::new(None),
            damage,
            explosion_triggered: Cell::new(false),
        }
    }

    /// `Shot.getDirection()`; `None` while Java's field is still null.
    pub fn get_direction(&self) -> Option<Vector3> {
        self.direction.get()
    }

    pub fn set_target(&self, target_position: Vector3) {
        self.direction.set(Some(
            target_position
                .subtract(self.game_object().get_position())
                .normalize(),
        ));
    }
}

impl ShotTarget for Shot {
    fn set_target(&self, target_position: Vector3) {
        Shot::set_target(self, target_position);
    }
}

impl DirectionalShot for Shot {
    fn get_direction(&self) -> Option<Vector3> {
        self.direction.get()
    }
}

impl Collidable for Shot {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        // 이미 폭발 시도했다면 무시(다중 충돌 방지)
        if self.explosion_triggered.get() {
            return;
        }
        if other_object.get_components::<dyn Damageable>().is_empty() {
            return;
        }
        self.explosion_triggered.set(true);
        self.direction.set(Some(Vector3::ZERO));
        let game_object = self.game_object();
        game_object.set_status(Status::Attack);

        let center = game_object.get_first_circle_collider().map_or_else(
            || game_object.get_position(),
            |collider| collider.get_position(),
        );
        let game_objects = self
            .game_context()
            .overlap_sphere_all(center, Self::IMPACT_EXPLOSION_RADIUS);
        for go in game_objects {
            if Rc::ptr_eq(&go, &game_object) || go.get_master() == game_object.get_master() {
                continue;
            }
            let attackable = go.get_components::<dyn Damageable>();
            if attackable.is_empty() {
                continue;
            }
            go.set_status(Status::Damaged);
            let damage = if game_object.get_type() == PrefabType::DragonFlame
                && TargetCategory::is_large_unit(&go)
            {
                self.damage.saturating_mul(2)
            } else {
                self.damage
            };
            let info = AttackInfo::with_elements(damage, game_object.element_total())
                .with_attacker(&game_object);
            for damageable in attackable {
                damageable.on_damaged(info.clone());
            }
        }
        game_object.destroy();
    }
}

impl Component for Shot {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object().draw_circle(
            Vector3::ZERO,
            Self::IMPACT_EXPLOSION_RADIUS,
            GizmoCategory::AreaOfEffect,
        );
    }

    fn update(&self) {
        let Some(direction) = self.direction.get() else {
            return;
        };
        let game_object = self.game_object();
        game_object.set_position(
            game_object
                .get_position()
                .plus(direction.multiply(self.speed * self.game_context().get_delta_time())),
        );
    }

    component_interfaces!(Collidable, DirectionalShot, ShotTarget);
}
