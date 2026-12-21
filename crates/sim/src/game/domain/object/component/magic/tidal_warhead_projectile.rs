//! Port of `J/game/domain/object/component/magic/TidalWarheadProjectile.java`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::shot::{ShotConfig, ShotFlight};
use super::{can_attack, java_round};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

pub struct TidalWarheadProjectile {
    base: ComponentBase,
    flight: ShotFlight,
    base_damage: i32,
    speed: f32,
    explosion_radius: f32,
    target: RefCell<Option<GameObjectRef>>,
    last_target_position: Cell<Option<Vector3>>,
    aerial_target: Cell<bool>,
    exploded: Cell<bool>,
}

impl TidalWarheadProjectile {
    const GROUND_DAMAGE_MULTIPLIER: f32 = 0.5;

    pub fn new(game_object: &GameObject, config: ShotConfig, explosion_radius: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            flight: ShotFlight::new(config.range),
            base_damage: config.damage,
            speed: config.speed,
            explosion_radius,
            target: RefCell::new(None),
            last_target_position: Cell::new(None),
            aerial_target: Cell::new(false),
            exploded: Cell::new(false),
        })
    }

    pub fn set_target(&self, target: &GameObjectRef, aerial_target: bool) {
        *self.target.borrow_mut() = Some(target.clone());
        self.last_target_position.set(Some(target.get_position()));
        self.aerial_target.set(aerial_target);
    }

    fn explode(&self) {
        if self.exploded.get() {
            return;
        }
        self.exploded.set(true);
        let game_object = self.game_object();
        let context = self.game_context();
        game_object.set_status(Status::Attack);
        GameObject::new(
            game_object.get_master(),
            PrefabType::TidalWarheadExplosion,
            game_object.get_position(),
            &context,
        );

        let damage = if self.aerial_target.get() {
            self.base_damage
        } else {
            java_round(self.base_damage as f32 * Self::GROUND_DAMAGE_MULTIPLIER)
        };
        let attack_info = AttackInfo::new(damage, ElementType::Water).with_attacker(&game_object);
        for nearby_object in context.overlap_sphere_all_of(&game_object, self.explosion_radius) {
            if !nearby_object.is_active() || !can_attack(&game_object, &nearby_object) {
                continue;
            }
            let damageables = nearby_object.get_components::<dyn Damageable>();
            if damageables.is_empty() {
                continue;
            }
            nearby_object.set_status(Status::Damaged);
            for damageable in damageables {
                damageable.on_damaged(attack_info.clone());
            }
        }
        game_object.destroy();
    }
}

impl Collidable for TidalWarheadProjectile {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        if self.exploded.get() || other_object.get_components::<dyn Damageable>().is_empty() {
            return;
        }
        self.explode();
    }
}

impl Component for TidalWarheadProjectile {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object().draw_circle(
            Vector3::ZERO,
            self.explosion_radius,
            GizmoCategory::AreaOfEffect,
        );
    }

    fn update(&self) {
        let Some(mut last_target_position) = self.last_target_position.get() else {
            return;
        };
        if self.exploded.get() {
            return;
        }

        let target = self.target.borrow().clone();
        if let Some(target) = target {
            if target.is_active() {
                last_target_position = target.get_position();
                self.last_target_position.set(Some(last_target_position));
            }
        }

        let game_object = self.game_object();
        let position = game_object.get_position();
        let to_target = last_target_position.subtract(position);
        let distance = self.speed * self.game_context().get_delta_time();
        if position == last_target_position {
            self.explode();
            return;
        }
        let Some(travel_distance) = self.flight.limit_step(&game_object, to_target, distance)
        else {
            return;
        };
        if position.distance(last_target_position) <= travel_distance as f64 {
            game_object.set_position(last_target_position);
            self.explode();
            return;
        }
        self.flight.consume(travel_distance);
        game_object.set_position(position.plus(to_target.normalize().multiply(travel_distance)));
    }

    component_interfaces!(Collidable);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
    use crate::game::domain::object::component::test_support::{FixedPhysics, context};
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    fn object(
        context: &GameContext,
        master: Master,
        prefab_type: PrefabType,
        position: Vector3,
    ) -> GameObjectRef {
        let object = GameObject::new(master, prefab_type, position, context);
        object.set_status(Status::Idle);
        object
    }

    fn add_mob(object: &GameObjectRef) -> Rc<DummyMob> {
        let mob = DummyMob::new(object, 100);
        object.add_component_immediately(mob.clone());
        mob
    }

    // J/.../component/magic/TidalWarheadProjectileTest.java
    #[test]
    fn ground_lock_halves_area_damage_and_does_not_hit_allies() {
        let context = context();
        let missile = object(
            &context,
            Master::LeftPlayer,
            PrefabType::GroundTidalWarhead,
            Vector3::ZERO,
        );
        let enemy = object(
            &context,
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(1.0, 0.0, 0.0),
        );
        let enemy_mob = add_mob(&enemy);
        let ally = object(
            &context,
            Master::LeftPlayer,
            PrefabType::MiniRock,
            Vector3::new(1.0, 0.0, 1.0),
        );
        let ally_mob = add_mob(&ally);
        let physics = Rc::new(FixedPhysics::default());
        physics
            .objects
            .borrow_mut()
            .extend([missile.clone(), enemy.clone(), ally.clone()]);
        context.set_physics(physics);
        let projectile = TidalWarheadProjectile::new(
            &missile,
            ShotConfig {
                damage: 100,
                speed: 8.0,
                range: 18.0,
            },
            3.0,
        );
        projectile.set_target(&enemy, false);
        let before = context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .len();

        projectile.on_collision_with_enemy(&enemy);

        assert_eq!(enemy_mob.get_hp(), 50);
        assert_eq!(ally_mob.get_hp(), 100);
        assert!(missile.is_destroyed());
        let created = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(created.len(), before + 1);
        assert_eq!(
            created.last().unwrap().get_type(),
            PrefabType::TidalWarheadExplosion
        );
    }

    #[test]
    fn pursuing_a_moving_target_cannot_extend_ground_warhead_range() {
        let ctx = context();
        ctx.set_delta_time(1.0);
        let missile = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::GroundTidalWarhead,
            Vector3::ZERO,
            &ctx,
        );
        let enemy = GameObject::new_detached(
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(3.0, 0.0, 0.0),
            &ctx,
        );
        missile.set_status(Status::Idle);
        enemy.set_status(Status::Idle);
        assert!(enemy.is_active());
        let shot = TidalWarheadProjectile::new(
            &missile,
            ShotConfig {
                damage: 100,
                speed: 2.0,
                range: 3.0,
            },
            1.0,
        );
        shot.set_target(&enemy, false);
        shot.update();
        enemy.set_position(Vector3::new(2.0, 0.0, 3.0));
        shot.update();
        assert_eq!(missile.get_position(), Vector3::new(2.0, 0.0, 1.0));
        shot.update();
        assert!(missile.is_destroyed());
        assert!(!shot.exploded.get());
    }

    #[test]
    fn aerial_lock_deals_full_area_damage() {
        let context = context();
        let missile = object(
            &context,
            Master::LeftPlayer,
            PrefabType::TidalWarhead,
            Vector3::ZERO,
        );
        let enemy = object(
            &context,
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(1.0, 3.0, 0.0),
        );
        let enemy_mob = add_mob(&enemy);
        let physics = Rc::new(FixedPhysics::default());
        physics
            .objects
            .borrow_mut()
            .extend([missile.clone(), enemy.clone()]);
        context.set_physics(physics);
        let projectile = TidalWarheadProjectile::new(
            &missile,
            ShotConfig {
                damage: 100,
                speed: 8.0,
                range: 18.0,
            },
            3.0,
        );
        projectile.set_target(&enemy, true);

        projectile.on_collision_with_enemy(&enemy);

        assert_eq!(enemy_mob.get_hp(), 0);
    }

    #[test]
    fn flies_toward_the_target_and_explodes_when_it_arrives() {
        let context = context();
        context.set_delta_time(0.25);
        let missile = object(
            &context,
            Master::LeftPlayer,
            PrefabType::TidalWarhead,
            Vector3::ZERO,
        );
        let enemy = object(
            &context,
            Master::RightPlayer,
            PrefabType::MiniRock,
            Vector3::new(3.0, 0.0, 0.0),
        );
        let projectile = TidalWarheadProjectile::new(
            &missile,
            ShotConfig {
                damage: 100,
                speed: 8.0,
                range: 18.0,
            },
            3.0,
        );
        projectile.set_target(&enemy, true);

        projectile.update();
        assert_eq!(missile.get_position(), Vector3::new(2.0, 0.0, 0.0));
        assert!(!missile.is_destroyed());

        projectile.update();
        assert!(missile.is_destroyed());
        assert_eq!(missile.get_position(), Vector3::new(3.0, 0.0, 0.0));
    }
}
