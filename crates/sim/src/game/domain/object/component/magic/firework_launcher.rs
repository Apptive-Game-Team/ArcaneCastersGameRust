//! Port of `J/game/domain/object/component/magic/FireworkLauncher.java`.
//!
//! Fires `PrefabType::FireworkShell` at a fixed point in front of the tower every
//! `attack_interval` seconds. Unlike `CraterEmber`, there is no target search and no randomness:
//! the impact point is always `position + forward * attack_offset`, where "forward" comes from the
//! same left/right convention `WindPushComponent` uses (there is no facing vector on
//! `GameObject`).
//!
//! A launch tick sends the tower's `Attack` status and a `ProjectileDto` for the flight.
//! The `FireworkShell` object, and the explosion its `OnStartAttacker` fires
//! on start, are created only once that flight duration has passed, so the shot lands instead of
//! teleporting. A shot still in flight is dropped without creating a shell if the tower is
//! destroyed first, since this component is destroyed along with it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{create_projection_between_positions, forward_direction};
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

struct InFlightShot {
    impact_position: Vector3,
    remaining_time: f32,
}

pub struct FireworkLauncher {
    base: ComponentBase,
    attack_interval: f32,
    attack_offset: f32,
    elapsed: Cell<f32>,
    in_flight_shots: RefCell<Vec<InFlightShot>>,
}

impl FireworkLauncher {
    const PROJECTILE_TYPE: &'static str = "FireworkShell";
    const HORIZONTAL_SPEED: f32 = 6.0;
    const MIN_FLIGHT_DURATION: f32 = 0.05;

    pub fn new(game_object: &GameObject, attack_interval: f32, attack_offset: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            attack_interval: attack_interval.max(0.05),
            attack_offset,
            elapsed: Cell::new(0.0),
            in_flight_shots: RefCell::new(Vec::new()),
        })
    }

    fn advance_in_flight_shots(&self, delta_time: f32) {
        let landed: Vec<Vector3> = {
            let mut shots = self.in_flight_shots.borrow_mut();
            for shot in shots.iter_mut() {
                shot.remaining_time -= delta_time;
            }
            let mut landed = Vec::new();
            shots.retain(|shot| {
                if shot.remaining_time <= 0.0 {
                    landed.push(shot.impact_position);
                    false
                } else {
                    true
                }
            });
            landed
        };
        let game_object = self.game_object();
        for impact_position in landed {
            GameObject::new(
                game_object.get_master(),
                PrefabType::FireworkShell,
                impact_position,
                &self.game_context(),
            );
        }
    }

    fn launch_shell(&self) {
        let game_object = self.game_object();
        let Some(direction) = forward_direction(game_object.get_master()) else {
            // Master.None has no forward side to aim at: skip this tick's shot
            // rather than guess a direction.
            return;
        };
        let launch_position = game_object.get_position();
        let impact_position = launch_position.plus(direction.multiply(self.attack_offset));
        let flight_duration =
            Self::MIN_FLIGHT_DURATION.max(self.attack_offset / Self::HORIZONTAL_SPEED);
        create_projection_between_positions(
            &self.game_context(),
            launch_position,
            impact_position,
            Self::PROJECTILE_TYPE,
            flight_duration,
        );
        game_object.set_status(Status::Attack);
        self.in_flight_shots.borrow_mut().push(InFlightShot {
            impact_position,
            remaining_time: flight_duration,
        });
    }
}

impl Component for FireworkLauncher {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let delta_time = self.game_context().get_delta_time();
        // Shots already in flight advance before this tick launches new ones, so a
        // shot launched this tick is never advanced by this same deltaTime too.
        self.advance_in_flight_shots(delta_time);

        self.elapsed.set(self.elapsed.get() + delta_time);
        while self.elapsed.get() >= self.attack_interval {
            self.elapsed.set(self.elapsed.get() - self.attack_interval);
            self.launch_shell();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::dto::Master;
    use crate::game::dto::frame::projectile::position_projectile_target::PositionProjectileTarget;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
    use crate::game::service::game_context::GameContext;

    // J/.../component/magic/FireworkLauncherTest.java
    const ATTACK_INTERVAL_SEC: f32 = 2.0;
    const ATTACK_OFFSET: f32 = 3.0;
    const TICK_DELTA_SEC: f32 = 0.5;
    // Mirrors FireworkLauncher.HORIZONTAL_SPEED (6.0f): attackOffset / horizontalSpeed.
    const FLIGHT_DURATION_SEC: f32 = 0.5;
    const HALF_FLIGHT_DURATION_SEC: f32 = FLIGHT_DURATION_SEC / 2.0;
    const TOWER_POSITION: Vector3 = Vector3::new(1.0, 0.0, 2.0);
    const LEFT_IMPACT_POSITION: Vector3 = Vector3::new(4.0, 0.0, 2.0);
    const RIGHT_IMPACT_POSITION: Vector3 = Vector3::new(-2.0, 0.0, 2.0);

    fn tower_for(context: &GameContext, master: Master) -> (GameObjectRef, Rc<FireworkLauncher>) {
        let tower = detached(context, master, PrefabType::FireworkTower, TOWER_POSITION);
        let launcher = FireworkLauncher::new(&tower, ATTACK_INTERVAL_SEC, ATTACK_OFFSET);
        (tower, launcher)
    }

    fn position(target: &ProjectileTarget) -> Vector3 {
        match target {
            ProjectileTarget::Position(PositionProjectileTarget { x, y, z }) => {
                Vector3::new(*x, *y, *z)
            }
            ProjectileTarget::Reference(_) => panic!("expected a position target"),
        }
    }

    fn shells(
        context: &GameContext,
    ) -> Vec<crate::game::domain::object::game_object::GameObjectRef> {
        context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
    }

    fn launch_tick_sends_a_projectile_but_no_shell_yet(master: Master, impact: Vector3) {
        let context = context();
        context.set_delta_time(ATTACK_INTERVAL_SEC);
        let (tower, launcher) = tower_for(&context, master);

        launcher.update();

        assert_eq!(tower.get_status(), Status::Attack);
        let projectiles = context.drain_events::<ProjectileDto>();
        assert_eq!(projectiles.len(), 1);
        assert_eq!(position(&projectiles[0].start), TOWER_POSITION);
        assert_eq!(position(&projectiles[0].end), impact);
        assert_eq!(projectiles[0].r#type, "FireworkShell");
        assert_eq!(projectiles[0].duration, FLIGHT_DURATION_SEC);
        assert!(shells(&context).is_empty());
    }

    #[test]
    fn launch_tick_sends_a_projectile_but_no_shell_yet_for_left_player() {
        launch_tick_sends_a_projectile_but_no_shell_yet(Master::LeftPlayer, LEFT_IMPACT_POSITION);
    }

    #[test]
    fn launch_tick_sends_a_projectile_but_no_shell_yet_for_right_player() {
        launch_tick_sends_a_projectile_but_no_shell_yet(Master::RightPlayer, RIGHT_IMPACT_POSITION);
    }

    fn shell_appears_at_impact_point_only_after_flight_duration(master: Master, impact: Vector3) {
        let context = context();
        let (_tower, launcher) = tower_for(&context, master);

        context.set_delta_time(ATTACK_INTERVAL_SEC);
        launcher.update(); // launch tick: shot is in flight, no shell yet
        assert!(shells(&context).is_empty());
        context.set_delta_time(HALF_FLIGHT_DURATION_SEC);
        launcher.update(); // half the flight duration has passed: still in flight
        assert!(shells(&context).is_empty());
        launcher.update(); // the flight duration elapses: the shell lands at the impact point

        let spawned = shells(&context);
        assert_eq!(spawned.len(), 1);
        assert_eq!(spawned[0].get_type(), PrefabType::FireworkShell);
        assert_eq!(spawned[0].get_master(), master);
        assert_eq!(spawned[0].get_position(), impact);
    }

    #[test]
    fn shell_appears_at_impact_point_only_after_flight_duration_for_left_player() {
        shell_appears_at_impact_point_only_after_flight_duration(
            Master::LeftPlayer,
            LEFT_IMPACT_POSITION,
        );
    }

    #[test]
    fn shell_appears_at_impact_point_only_after_flight_duration_for_right_player() {
        shell_appears_at_impact_point_only_after_flight_duration(
            Master::RightPlayer,
            RIGHT_IMPACT_POSITION,
        );
    }

    #[test]
    fn master_none_produces_neither_a_projectile_nor_a_shell() {
        let context = context();
        context.set_delta_time(ATTACK_INTERVAL_SEC);
        let (_tower, launcher) = tower_for(&context, Master::None);

        launcher.update();

        assert!(context.drain_events::<ProjectileDto>().is_empty());
        assert!(shells(&context).is_empty());
    }

    #[test]
    fn launches_exactly_one_shot_per_attack_interval() {
        let context = context();
        context.set_delta_time(TICK_DELTA_SEC);
        let (_tower, launcher) = tower_for(&context, Master::LeftPlayer);
        let launched = |context: &GameContext| context.drain_events::<ProjectileDto>().len();

        // Interval is 2s and ticks are 0.5s: three ticks (1.5s) must not launch yet.
        for _ in 0..3 {
            launcher.update();
        }
        assert_eq!(launched(&context), 0);

        // The fourth tick completes the 2s cooldown: exactly one shot launched.
        launcher.update();
        assert_eq!(launched(&context), 1);

        // Another 1.5s must not launch a second shot yet.
        for _ in 0..3 {
            launcher.update();
        }
        assert_eq!(launched(&context), 0);

        // Completing the next 2s window launches exactly one more shot.
        launcher.update();
        assert_eq!(launched(&context), 1);
    }
}
