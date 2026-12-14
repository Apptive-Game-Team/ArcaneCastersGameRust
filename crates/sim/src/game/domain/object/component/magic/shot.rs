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

pub(crate) const DEFAULT_SHOT_RANGE: f64 = 18.0;

// 번개탄은 마법과 투사체의 이름이 다르므로 조준과 비행 모두 마법의 range를 읽는다.
const SHOT_MAGICS: &[(PrefabType, &str)] = &[
    (PrefabType::ElectricShot, "lightning_shot"),
    (PrefabType::FireShot, "fire_shot"),
    (PrefabType::WaterShot, "water_shot"),
    (PrefabType::BoulderStrike, "boulder_strike"),
    (PrefabType::ChainLightning, "chain_lightning"),
    (PrefabType::RockRolling, "rock_rolling"),
    (PrefabType::TideCall, "tide_call"),
    (PrefabType::TidalWarhead, "tidal_warhead"),
    (PrefabType::GroundTidalWarhead, "tidal_warhead"),
    (PrefabType::WindBlade, "wind_blade"),
    (PrefabType::WillOWisp, "will_o_wisp"),
];

pub(crate) fn is_ranged_shot(name: &str) -> bool {
    name == "spirit_bomb" || SHOT_MAGICS.iter().any(|&(_, magic)| magic == name)
}

pub(super) struct ShotFlight {
    remaining: Cell<f32>,
}

impl ShotFlight {
    pub(super) fn new(object: &GameObject) -> Self {
        let range = SHOT_MAGICS
            .iter()
            .find(|&&(prefab, _)| prefab == object.get_type())
            .map_or(DEFAULT_SHOT_RANGE, |&(_, name)| {
                object
                    .get_game_context()
                    .get_parameters()
                    .get_value_or_default(name, "range", DEFAULT_SHOT_RANGE)
            });
        Self {
            remaining: Cell::new(range as f32),
        }
    }

    pub(super) fn start_chain(&self, radius: f32) {
        self.remaining.set(radius);
    }

    pub(super) fn consume(&self, distance: f32) -> f32 {
        let step = distance.min(self.remaining.get()).max(0.0);
        self.remaining.set(self.remaining.get() - step);
        step
    }

    pub(super) fn advance(&self, object: &GameObject, direction: Vector3, distance: f32) {
        if let Some(step) = self.limit_step(object, direction, distance) {
            object.set_position(
                object
                    .get_position()
                    .plus(direction.multiply(self.consume(step))),
            );
        }
    }

    pub(super) fn limit_step(
        &self,
        object: &GameObject,
        direction: Vector3,
        distance: f32,
    ) -> Option<f32> {
        // 마지막 위치에서도 충돌 판정을 받도록 다음 이동 직전에 소멸시킨다.
        if self.remaining.get() <= 0.0 || direction == Vector3::ZERO {
            object.destroy();
            return None;
        }
        Some(distance.min(self.remaining.get()).max(0.0))
    }
}

pub struct Shot {
    base: ComponentBase,
    pub(super) flight: ShotFlight,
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
            flight: ShotFlight::new(game_object),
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

    pub(super) fn advance(&self, direction: Vector3) {
        let object = self.game_object();
        let distance = self.speed * self.game_context().get_delta_time();
        self.flight.advance(&object, direction, distance);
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
        self.advance(direction);
    }

    component_interfaces!(Collidable, DirectionalShot, ShotTarget);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        context, context_with_parameters, detached,
    };
    use crate::game::dto::Master;

    #[test]
    fn short_aim_sets_direction_and_missing_range_defaults_to_eighteen() {
        let ctx = context();
        ctx.set_delta_time(1.0);
        let object = detached(
            &ctx,
            Master::LeftPlayer,
            PrefabType::FireShot,
            Vector3::ZERO,
        );
        let shot = Shot::new(&object, 10, 13.0);
        shot.set_target(Vector3::RIGHT);
        shot.update();
        assert_eq!(object.get_position().x, 13.0);
        shot.update();
        assert_eq!(object.get_position().x, 18.0);
        assert!(!object.is_destroyed());
        shot.update();
        assert!(object.is_destroyed());
    }

    #[test]
    fn lightning_uses_card_range_in_three_dimensions() {
        let ctx = context_with_parameters(&[
            ("lightning_shot", "range", 2.5),
            ("electric_shot", "range", 12.0),
        ]);
        ctx.set_delta_time(1.0);
        let object = detached(
            &ctx,
            Master::LeftPlayer,
            PrefabType::ElectricShot,
            Vector3::ZERO,
        );
        let shot = Shot::new(&object, 10, 10.0);
        shot.set_target(Vector3::new(3.0, 4.0, 0.0));
        shot.update();
        assert_eq!(object.get_position(), Vector3::new(1.5, 2.0, 0.0));
        shot.update();
        assert!(object.is_destroyed());
    }
}
