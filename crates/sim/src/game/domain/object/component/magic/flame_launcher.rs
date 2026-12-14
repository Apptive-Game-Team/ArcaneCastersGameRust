//! Port of `J/game/domain/object/component/magic/FlameLauncher.java`.
//!
//! Launches a `PrefabType::DragonFlame` straight forward every attack interval and never looks for
//! a target. The flame leaves whether or not anything stands in front of it, explodes on the first
//! enemy it touches, and is destroyed once it has flown `attack_range` if it touches nothing.
//!
//! The range lives here rather than on the flame so that one number, `dragon_tower.attack_range`,
//! is both what the server flies and what the client indicator draws.
//!
//! Forward comes from the owner's side, the same left and right convention `WindPushComponent`
//! uses, since a `GameObject` carries no facing vector.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::forward_direction;
use super::shot::ShotTarget;
use crate::component_interfaces;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::distance_self_destroyer::DistanceSelfDestroyer;
use crate::game::domain::object::component::interval_attacker::IntervalAttacker;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::stat::Stat;
use crate::game::dto::Status;
use crate::game::util::interval_timer::IntervalTimer;

pub struct FlameLauncher {
    base: ComponentBase,
    attack_interval: RefCell<Stat>,
    attack_range: f32,
    timer: Cell<f32>,
}

impl FlameLauncher {
    const MUZZLE_FORWARD: f32 = 0.45;
    pub const MUZZLE_HEIGHT: f32 = 2.9;

    pub fn new(game_object: &GameObject, attack_interval: f32, attack_range: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            attack_interval: RefCell::new(Stat::new(attack_interval)),
            attack_range,
            timer: Cell::new(0.0),
        })
    }

    fn launch_flame(&self) {
        let game_object = self.game_object();
        let Some(forward) = forward_direction(game_object.get_master()) else {
            // Master.None has no forward side to aim at, so there is nothing to launch
            return;
        };

        let origin = game_object
            .get_position()
            .plus(forward.multiply(Self::MUZZLE_FORWARD))
            .plus_xyz(0.0, Self::MUZZLE_HEIGHT, 0.0);
        let flight_range = (self.attack_range - Self::MUZZLE_FORWARD).max(0.0);
        let flame = GameObject::new(
            game_object.get_master(),
            PrefabType::DragonFlame,
            origin,
            &self.game_context(),
        );
        flame
            .get_component::<dyn ShotTarget>()
            .expect("NullPointerException: the DragonFlame prefab has no Shot")
            .set_target(origin.plus(forward.multiply(flight_range)));
        flame.add_component(DistanceSelfDestroyer::new(&flame, origin, flight_range));
        game_object.set_status(Status::Attack);
    }
}

impl IntervalAttacker for FlameLauncher {
    fn get_attack_interval(&self) -> &RefCell<Stat> {
        &self.attack_interval
    }
}

impl Component for FlameLauncher {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        let game_object = self.game_object();
        let Some(forward) = forward_direction(game_object.get_master()) else {
            return;
        };
        game_object.draw_box(
            forward.multiply(self.attack_range / 2.0),
            Vector3::new(self.attack_range, 0.0, 0.0),
            GizmoCategory::AttackRange,
        );
    }

    fn update(&self) {
        let delta_time = self.game_context().get_delta_time();
        self.timer.set(self.timer.get() + delta_time);
        let interval = self.attack_interval.borrow().total();
        if self.timer.get() < interval {
            return;
        }
        self.timer.set(IntervalTimer::carry_over(
            self.timer.get(),
            interval,
            delta_time,
        ));
        self.launch_flame();
    }

    component_interfaces!(IntervalAttacker);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::magic::shot::{Shot, ShotConfig};
    use crate::game::domain::object::component::mob_status_hooks::DirectionalShot;
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
    use crate::game::domain::parameters::{MapParameterSource, Parameters};
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;
    use std::sync::Arc;

    // J/.../component/magic/FlameLauncherTest.java
    const ATTACK_INTERVAL: f32 = 1.5;
    const ATTACK_RANGE: f32 = 8.0;
    const FLAME_SPEED: f32 = 8.0;
    const FLAME_DAMAGE: i32 = 30;

    /// What `DragonFlamePrefabInitializer` gives the flame that this test depends on: a `Shot`.
    struct FlameInitializer;

    impl PrefabInitializer for FlameInitializer {
        fn prefab_type(&self) -> PrefabType {
            PrefabType::DragonFlame
        }

        fn initialize(&self, game_object: &GameObjectRef) {
            game_object.add_component_immediately(Shot::new(
                game_object,
                ShotConfig {
                    damage: FLAME_DAMAGE,
                    speed: FLAME_SPEED,
                    range: 18.0,
                },
            ));
        }
    }

    fn context() -> Rc<GameContext> {
        let mut provider = PrefabProvider::new();
        provider.register("dragon_flame_prefab", Arc::new(FlameInitializer));
        GameContext::for_test_with(
            Parameters::new(Arc::new(MapParameterSource::new())),
            Arc::new(provider),
        )
    }

    fn launcher_on(
        context: &GameContext,
        position: Vector3,
        master: Master,
    ) -> (GameObjectRef, Rc<FlameLauncher>) {
        context.set_delta_time(ATTACK_INTERVAL);
        let tower = GameObject::new_detached(master, PrefabType::DragonTower, position, context);
        let launcher = FlameLauncher::new(&tower, ATTACK_INTERVAL, ATTACK_RANGE);
        (tower, launcher)
    }

    fn flames(context: &GameContext) -> Vec<GameObjectRef> {
        context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
    }

    #[test]
    fn launches_a_flame_with_nothing_in_front_of_it() {
        let context = context();
        let (_tower, launcher) =
            launcher_on(&context, Vector3::new(4.0, 0.0, 5.0), Master::LeftPlayer);

        launcher.update();

        let created = flames(&context);
        assert_eq!(created.len(), 1);
        let flame = &created[0];
        assert_eq!(flame.get_type(), PrefabType::DragonFlame);
        assert_eq!(flame.get_master(), Master::LeftPlayer);
        assert_eq!(flame.get_position(), Vector3::new(4.45, 2.9, 5.0));
        let shot = flame.get_component::<dyn DirectionalShot>().unwrap();
        assert_eq!(shot.get_direction(), Some(Vector3::RIGHT));
    }

    // the flame stops at the range rather than at the field edge, and the range is the tower's
    // own attack_range, so one number is both what the server flies and what the client draws
    #[test]
    fn gives_the_flame_the_towers_range_to_fly() {
        let context = context();
        let (_tower, launcher) =
            launcher_on(&context, Vector3::new(4.0, 0.0, 5.0), Master::LeftPlayer);

        launcher.update();

        let flame = flames(&context).remove(0);
        let self_destroyers = flame.get_components_to_add_of::<DistanceSelfDestroyer>();
        assert_eq!(self_destroyers.len(), 1);
        flame.set_position(Vector3::new(4.0 + ATTACK_RANGE - 0.01, 2.9, 5.0));
        self_destroyers[0].update();
        assert!(!flame.is_destroyed());
        flame.set_position(Vector3::new(4.0 + ATTACK_RANGE + 0.001, 2.9, 5.0));
        self_destroyers[0].update();
        assert!(flame.is_destroyed());
    }

    #[test]
    fn aims_the_other_way_for_the_right_player() {
        let context = context();
        let (_tower, launcher) =
            launcher_on(&context, Vector3::new(14.0, 0.0, 5.0), Master::RightPlayer);

        launcher.update();

        let created = flames(&context);
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].get_position(), Vector3::new(13.55, 2.9, 5.0));
        let shot = created[0].get_component::<dyn DirectionalShot>().unwrap();
        assert_eq!(shot.get_direction(), Some(Vector3::LEFT));
    }

    #[test]
    fn holds_its_fire_until_the_attack_interval_has_passed() {
        let context = context();
        let (_tower, launcher) =
            launcher_on(&context, Vector3::new(4.0, 0.0, 5.0), Master::LeftPlayer);
        context.set_delta_time(1.0);

        launcher.update();
        assert!(flames(&context).is_empty());

        launcher.update();
        assert_eq!(flames(&context).len(), 1);
    }

    // an unowned tower has no side to face, so it must not guess one
    #[test]
    fn launches_nothing_without_an_owner() {
        let context = context();
        let (_tower, launcher) = launcher_on(&context, Vector3::new(9.0, 0.0, 5.0), Master::None);

        launcher.update();

        assert!(flames(&context).is_empty());
    }

    #[test]
    fn an_attack_speed_effect_reaches_the_launcher_through_interval_attacker() {
        let context = context();
        let (_tower, launcher) =
            launcher_on(&context, Vector3::new(4.0, 0.0, 5.0), Master::LeftPlayer);
        let tower = _tower.clone();
        tower.add_component_immediately(launcher.clone());
        tower
            .get_component::<dyn IntervalAttacker>()
            .unwrap()
            .get_attack_interval()
            .borrow_mut()
            .set_modifier_percent(-0.5);
        context.set_delta_time(0.75);

        launcher.update();

        assert_eq!(flames(&context).len(), 1);
    }
}
