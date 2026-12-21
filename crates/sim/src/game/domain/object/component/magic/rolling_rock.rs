//! Port of `J/game/domain/object/component/magic/RollingRock.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::shot::{Shot, ShotConfig, ShotTarget};
use crate::component_interfaces;
use crate::game::config::game_config;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob_status_hooks::DirectionalShot;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;
use crate::game::util::collision_checker;

struct BorderBounceResult {
    bounced: bool,
    direction: Vector3,
    position: Vector3,
}

pub struct RollingRock {
    shot: Shot,
    radius: f32,
    current_direction: Cell<Option<Vector3>>,
    bounce_count: Cell<i32>,
    collision_lock_target_id: Cell<Option<i32>>,
}

impl RollingRock {
    const MAX_BOUNCES: i32 = 2;
    const BOUNCE_SEPARATION: f32 = 0.05;

    pub fn new(game_object: &GameObject, config: ShotConfig, radius: f32) -> Rc<Self> {
        Rc::new(Self {
            shot: Shot::build(game_object, config),
            radius,
            current_direction: Cell::new(None),
            bounce_count: Cell::new(0),
            collision_lock_target_id: Cell::new(None),
        })
    }

    fn clear_collision_lock_if_separated(&self) {
        let Some(locked_id) = self.collision_lock_target_id.get() else {
            return;
        };
        let locked_target = self
            .game_context()
            .get_game_objects()
            .into_iter()
            .find(|game_object| game_object.get_id() == locked_id);
        let game_object = self.game_object();
        let separated = match locked_target {
            None => true,
            Some(target) => {
                target.is_destroyed() || !collision_checker::is_colliding(&game_object, &target)
            }
        };
        if separated {
            self.collision_lock_target_id.set(None);
        }
    }

    fn resolve_border_bounce(
        &self,
        current_direction: Vector3,
        next_position: Vector3,
    ) -> BorderBounceResult {
        let min_x = (game_config::X_MID - game_config::X_BOUND) as f32 + self.radius;
        let max_x = (game_config::X_MID + game_config::X_BOUND) as f32 - self.radius;
        let min_z = (game_config::Y_MID - game_config::Y_BOUND) as f32 + self.radius;
        let max_z = (game_config::Y_MID + game_config::Y_BOUND) as f32 - self.radius;

        let mut next_x = next_position.get_x();
        let mut next_z = next_position.get_z();
        let mut dir_x = current_direction.get_x();
        let mut dir_z = current_direction.get_z();
        let mut bounced = false;

        if next_x <= min_x || next_x >= max_x {
            dir_x *= -1.0;
            next_x = next_x.clamp(min_x, max_x);
            next_x += if dir_x > 0.0 {
                Self::BOUNCE_SEPARATION
            } else {
                -Self::BOUNCE_SEPARATION
            };
            bounced = true;
        }
        if next_z <= min_z || next_z >= max_z {
            dir_z *= -1.0;
            next_z = next_z.clamp(min_z, max_z);
            next_z += if dir_z > 0.0 {
                Self::BOUNCE_SEPARATION
            } else {
                -Self::BOUNCE_SEPARATION
            };
            bounced = true;
        }

        let clamped_x = next_x.clamp(min_x, max_x);
        let clamped_z = next_z.clamp(min_z, max_z);
        BorderBounceResult {
            bounced,
            direction: Vector3::new(dir_x, 0.0, dir_z),
            position: Vector3::new(clamped_x, 0.0, clamped_z),
        }
    }

    fn resolve_collision_normal(
        &self,
        current_direction: Vector3,
        other_object: &GameObject,
    ) -> Vector3 {
        let game_object = self.game_object();
        let mut normal = Some(
            game_object
                .get_position()
                .subtract(other_object.get_position()),
        );
        if normal.is_some_and(|normal| normal.get_x() == 0.0 && normal.get_z() == 0.0) {
            let self_collider = game_object.get_first_circle_collider();
            let other_collider = other_object.get_first_circle_collider();
            if let (Some(self_collider), Some(other_collider)) = (self_collider, other_collider) {
                normal = self_collider.get_displacement(other_collider.as_ref());
            }
        }

        match normal {
            Some(normal) if !(normal.get_x() == 0.0 && normal.get_z() == 0.0) => {
                Vector3::new(normal.get_x(), 0.0, normal.get_z()).normalize()
            }
            _ => current_direction.multiply(-1.0).normalize(),
        }
    }

    fn reflect(incoming_direction: Vector3, normal: Vector3) -> Vector3 {
        incoming_direction.subtract(normal.multiply(2.0 * incoming_direction.dot(normal)))
    }

    fn consume_bounce(&self) -> bool {
        if self.bounce_count.get() >= Self::MAX_BOUNCES {
            return false;
        }
        self.bounce_count.set(self.bounce_count.get() + 1);
        true
    }
}

impl ShotTarget for RollingRock {
    fn set_target(&self, target_position: Vector3) {
        let flat_target = Vector3::new(target_position.get_x(), 0.0, target_position.get_z());
        let position = self.game_object().get_position();
        let flat_origin = Vector3::new(position.get_x(), 0.0, position.get_z());
        self.current_direction
            .set(Some(flat_target.subtract(flat_origin).normalize()));
    }
}

impl DirectionalShot for RollingRock {
    fn get_direction(&self) -> Option<Vector3> {
        self.current_direction.get()
    }
}

impl Collidable for RollingRock {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        let game_object = self.game_object();
        if Rc::ptr_eq(other_object, &game_object)
            || other_object.get_master() == game_object.get_master()
        {
            return;
        }
        if self.collision_lock_target_id.get() == Some(other_object.get_id()) {
            return;
        }
        let damageables = other_object.get_components::<dyn Damageable>();
        if damageables.is_empty() {
            return;
        }

        let attack_info = AttackInfo::with_elements(self.shot.damage, game_object.element_total())
            .with_attacker(&game_object);
        other_object.set_status(Status::Damaged);
        for damageable in damageables {
            damageable.on_damaged(attack_info.clone());
        }
        self.collision_lock_target_id
            .set(Some(other_object.get_id()));

        if !self.consume_bounce() {
            game_object.destroy();
            return;
        }

        // a rock that was never aimed has no direction to reflect: Java's null dereference
        let current_direction = self
            .current_direction
            .get()
            .expect("NullPointerException: RollingRock direction is not set");
        let normal = self.resolve_collision_normal(current_direction, other_object);
        let mut reflected = Self::reflect(current_direction, normal).normalize();
        if reflected == Vector3::ZERO {
            reflected = current_direction.multiply(-1.0);
        }
        let current_direction = Vector3::new(reflected.get_x(), 0.0, reflected.get_z()).normalize();
        self.current_direction.set(Some(current_direction));
        game_object.set_status(Status::Attack);
        game_object.set_position(
            game_object.get_position().plus(
                current_direction.multiply(self.shot.flight.consume(Self::BOUNCE_SEPARATION)),
            ),
        );
    }
}

impl Component for RollingRock {
    fn base(&self) -> &ComponentBase {
        Component::base(&self.shot)
    }

    fn start(&self) {
        self.shot.start();
    }

    fn update(&self) {
        let Some(current_direction) = self.current_direction.get() else {
            return;
        };
        let game_object = self.game_object();
        let distance = self.shot.speed * self.game_context().get_delta_time();
        let Some(step) = self
            .shot
            .flight
            .limit_step(&game_object, current_direction, distance)
        else {
            return;
        };
        self.clear_collision_lock_if_separated();
        let mut next_position = game_object
            .get_position()
            .plus(current_direction.multiply(step));
        next_position = Vector3::new(next_position.get_x(), 0.0, next_position.get_z());

        let border_bounce_result = self.resolve_border_bounce(current_direction, next_position);
        if border_bounce_result.bounced {
            if !self.consume_bounce() {
                game_object.destroy();
                return;
            }
            self.current_direction
                .set(Some(border_bounce_result.direction.normalize()));
            next_position = border_bounce_result.position;
            // 벽에서 잘린 이동분은 남겨 두고 반사 뒤에도 같은 사거리를 쓴다.
            self.shot
                .flight
                .consume(game_object.get_position().distance(next_position) as f32);
        } else {
            self.shot.flight.consume(step);
        }
        game_object.set_position(next_position);
    }

    component_interfaces!(Collidable, DirectionalShot, ShotTarget);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    fn rock(
        context: &crate::game::service::game_context::GameContext,
        position: Vector3,
        range: f32,
    ) -> (GameObjectRef, Rc<RollingRock>) {
        let object = detached(
            context,
            Master::LeftPlayer,
            PrefabType::RockRolling,
            position,
        );
        let rolling_rock = RollingRock::new(
            &object,
            ShotConfig {
                damage: 7,
                speed: 4.0,
                range,
            },
            0.5,
        );
        object.add_component_immediately(rolling_rock.clone());
        (object, rolling_rock)
    }

    #[test]
    fn the_direction_is_flattened_onto_the_ground() {
        let context = context();
        let (_object, rolling_rock) = rock(&context, Vector3::new(5.0, 3.0, 5.0), 18.0);

        rolling_rock.set_target(Vector3::new(9.0, 8.0, 5.0));

        assert_eq!(rolling_rock.get_direction(), Some(Vector3::RIGHT));
    }

    #[test]
    fn moves_along_the_direction_on_the_ground() {
        let context = context();
        context.set_delta_time(0.5);
        let (object, rolling_rock) = rock(&context, Vector3::new(5.0, 3.0, 5.0), 18.0);
        rolling_rock.set_target(Vector3::new(9.0, 3.0, 5.0));

        rolling_rock.update();

        assert_eq!(object.get_position(), Vector3::new(7.0, 0.0, 5.0));
    }

    #[test]
    fn wall_bounce_uses_the_remaining_distance() {
        let ctx = context();
        ctx.set_delta_time(1.0);
        let (object, shot) = rock(&ctx, Vector3::new(16.0, 0.0, 5.0), 3.0);
        shot.set_target(Vector3::new(17.0, 0.0, 5.0));
        shot.update();
        let wall = object.get_position().x;
        shot.update();
        let traveled = wall - 16.0 + (wall - object.get_position().x);
        assert!((traveled - 3.0).abs() < 0.0001);
        shot.update();
        assert!(object.is_destroyed());
    }

    #[test]
    fn bounces_off_the_border_twice_and_is_destroyed_on_the_third() {
        let context = context();
        context.set_delta_time(1.0);
        // x bound: 0 + 0.5 .. 18 - 0.5
        let (object, rolling_rock) = rock(&context, Vector3::new(16.0, 0.0, 5.0), 18.0);
        rolling_rock.set_target(Vector3::new(18.0, 0.0, 5.0));

        rolling_rock.update();
        assert_eq!(rolling_rock.get_direction(), Some(Vector3::LEFT));
        assert!(!object.is_destroyed());

        // from the wall, flying back to the other wall, then bouncing a second time
        object.set_position(Vector3::new(2.0, 0.0, 5.0));
        rolling_rock.update();
        assert_eq!(rolling_rock.get_direction(), Some(Vector3::RIGHT));
        assert!(!object.is_destroyed());

        object.set_position(Vector3::new(16.0, 0.0, 5.0));
        rolling_rock.update();
        assert!(object.is_destroyed());
    }

    #[test]
    fn reflects_off_an_enemy_and_ignores_it_while_still_touching() {
        let context = context();
        let (object, rolling_rock) = rock(&context, Vector3::new(5.0, 0.0, 5.0), 18.0);
        object.add_collider(CircleCollider::new(&object, 0.5, false));
        rolling_rock.set_target(Vector3::new(9.0, 0.0, 5.0));
        let target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(5.5, 0.0, 5.0),
        );
        let damageable = RecordingDamageable::new(&target);
        target.add_component_immediately(damageable.clone());

        rolling_rock.on_collision_with_enemy(&target);
        rolling_rock.on_collision_with_enemy(&target);

        assert_eq!(damageable.hits.borrow().len(), 1);
        let direction = rolling_rock.get_direction().unwrap();
        assert!(direction.x < 0.0);
    }
}
