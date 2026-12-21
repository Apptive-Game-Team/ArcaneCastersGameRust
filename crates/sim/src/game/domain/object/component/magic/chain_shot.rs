//! Port of `J/game/domain/object/component/magic/ChainShot.java`.
//!
//! Java's `ChainShot` shadows `Shot.direction` and `damage` with fields of its own, so
//! the inherited `getDirection()` stays null for the whole life of a chain shot. The port keeps
//! that: [`DirectionalShot::get_direction`] answers `None`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::shot::{Shot, ShotConfig, ShotTarget};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob_status_hooks::DirectionalShot;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

pub struct ChainShot {
    shot: Shot,
    damage: Cell<i32>,
    chain_radius: f32,
    min_damage: i32,
    direction: Cell<Option<Vector3>>,
    hit_list: RefCell<Vec<GameObjectRef>>,
    chain_count: Cell<i32>,
    is_active: Cell<bool>,
    active_timer: Cell<f32>,
}

impl ChainShot {
    const CHAIN_DELAY: f32 = 0.12;
    const CHAIN_DAMAGE_DIVISOR: i32 = 2;
    const CHAIN_COUNT_CAP: i32 = 5;

    pub fn new(
        game_object: &GameObject,
        config: ShotConfig,
        chain_radius: f32,
        min_damage: i32,
    ) -> Rc<Self> {
        Rc::new(Self {
            shot: Shot::build(game_object, config),
            damage: Cell::new(config.damage),
            chain_radius,
            min_damage,
            direction: Cell::new(None),
            hit_list: RefCell::new(Vec::new()),
            chain_count: Cell::new(0),
            is_active: Cell::new(true),
            active_timer: Cell::new(0.0),
        })
    }

    fn find_next_target(&self) -> Option<GameObjectRef> {
        let game_object = self.game_object();
        let around = self
            .game_context()
            .overlap_sphere_all_of(&game_object, self.chain_radius);
        around.into_iter().find(|go| {
            !Rc::ptr_eq(go, &game_object)
                && go.get_master() != game_object.get_master()
                && !self.hit_list.borrow().iter().any(|hit| Rc::ptr_eq(hit, go))
                && !go.get_components::<dyn Damageable>().is_empty()
        })
    }
}

impl ShotTarget for ChainShot {
    fn set_target(&self, target_position: Vector3) {
        self.direction.set(Some(
            target_position
                .subtract(self.game_object().get_position())
                .normalize(),
        ));
    }
}

// Shot.direction is never assigned for a chain shot; see the module comment.
impl DirectionalShot for ChainShot {
    fn get_direction(&self) -> Option<Vector3> {
        self.shot.get_direction()
    }
}

impl Collidable for ChainShot {
    fn on_collision_with_enemy(&self, other: &GameObjectRef) {
        if !self.is_active.get() {
            return;
        }
        let game_object = self.game_object();
        if other.get_master() == game_object.get_master() {
            return;
        }
        let parts = other.get_components::<dyn Damageable>();
        if parts.is_empty() {
            return;
        }
        if self
            .hit_list
            .borrow()
            .iter()
            .any(|hit| Rc::ptr_eq(hit, other))
        {
            return;
        }

        other.set_status(Status::Damaged);
        let info = AttackInfo::with_elements(self.damage.get(), game_object.element_total())
            .with_attacker(&game_object);
        for part in parts {
            part.on_damaged(info.clone());
        }
        self.damage
            .set((self.damage.get() / Self::CHAIN_DAMAGE_DIVISOR).max(self.min_damage));
        self.chain_count.set(self.chain_count.get() + 1);
        self.is_active.set(false);
        if self.chain_count.get() >= Self::CHAIN_COUNT_CAP {
            game_object.destroy();
        }
        self.hit_list.borrow_mut().push(other.clone());

        let Some(next) = self.find_next_target() else {
            game_object.destroy();
            return;
        };
        game_object.set_position(other.get_position());
        // 첫 타격 뒤에는 카드 사거리 대신 전이 반경으로 다음 대상을 추적한다.
        self.shot.flight.start_chain(self.chain_radius);
        ShotTarget::set_target(self, next.get_position());
    }
}

impl Component for ChainShot {
    fn base(&self) -> &ComponentBase {
        Component::base(&self.shot)
    }

    fn start(&self) {
        self.shot.start();
        self.game_object().draw_circle(
            Vector3::ZERO,
            self.chain_radius,
            GizmoCategory::DetectionRange,
        );
    }

    fn update(&self) {
        let delta_time = self.game_context().get_delta_time();
        if !self.is_active.get() {
            if self.active_timer.get() >= Self::CHAIN_DELAY {
                self.is_active.set(true);
                self.active_timer.set(0.0);
                return;
            }
            self.active_timer.set(self.active_timer.get() + delta_time);
            return;
        }
        let Some(direction) = self.direction.get() else {
            return;
        };
        self.shot.advance(direction);
    }

    component_interfaces!(Collidable, DirectionalShot, ShotTarget);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    fn target_at(
        context: &crate::game::service::game_context::GameContext,
        position: Vector3,
    ) -> (GameObjectRef, Rc<RecordingDamageable>) {
        let target = detached(
            context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            position,
        );
        let damageable = RecordingDamageable::new(&target);
        target.add_component_immediately(damageable.clone());
        (target, damageable)
    }

    #[test]
    fn chains_to_the_next_target_with_half_the_damage_after_a_delay() {
        let context = context();
        let shot_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::ChainLightning,
            Vector3::ZERO,
        );
        let chain = ChainShot::new(
            &shot_object,
            ShotConfig {
                damage: 10,
                speed: 5.0,
                range: 1.0,
            },
            3.0,
            2,
        );
        let (first, first_hits) = target_at(&context, Vector3::new(1.0, 0.0, 0.0));
        let (second, second_hits) = target_at(&context, Vector3::new(2.0, 0.0, 0.0));
        let physics = Rc::new(FixedPhysics::default());
        physics
            .objects
            .borrow_mut()
            .extend([first.clone(), second.clone()]);
        context.set_physics(physics);

        context.set_delta_time(1.0);
        chain.set_target(first.get_position());
        chain.update();
        assert_eq!(shot_object.get_position(), first.get_position());
        chain.on_collision_with_enemy(&first);
        assert_eq!(first_hits.hits.borrow()[0].0.damage, 10);
        assert_eq!(shot_object.get_position(), first.get_position());

        // inactive while the chain delay runs: a second collision is ignored
        chain.on_collision_with_enemy(&second);
        assert!(second_hits.hits.borrow().is_empty());

        context.set_delta_time(0.1);
        for _ in 0..3 {
            chain.update();
        }
        chain.update();
        assert!(shot_object.get_position().x > first.get_position().x);
        assert!(!shot_object.is_destroyed());
        chain.on_collision_with_enemy(&second);
        assert_eq!(second_hits.hits.borrow()[0].0.damage, 5);
    }

    #[test]
    fn without_a_next_target_the_shot_is_destroyed() {
        let context = context();
        let shot_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::ChainLightning,
            Vector3::ZERO,
        );
        let chain = ChainShot::new(
            &shot_object,
            ShotConfig {
                damage: 10,
                speed: 5.0,
                range: 18.0,
            },
            3.0,
            2,
        );
        let (first, _) = target_at(&context, Vector3::new(1.0, 0.0, 0.0));
        let physics = Rc::new(FixedPhysics::default());
        physics.objects.borrow_mut().push(first.clone());
        context.set_physics(physics);

        chain.on_collision_with_enemy(&first);

        assert!(shot_object.is_destroyed());
    }
}
