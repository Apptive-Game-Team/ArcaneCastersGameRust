//! Port of `J/game/domain/object/component/RandomAreaSpawner.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::component::{Component, ComponentBase};
use super::gauge_component::GaugeComponent;
use super::timed_self_destroyer::{TimedLifetime, TimedSelfDestroyer};
use crate::component_interfaces;
use crate::game::config::game_config;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::frame::gauge_dto::GaugeDto;

/// A `TimedSelfDestroyer` that also spawns `prefab_type` at a random point of a circle. It embeds
/// the lifetime and delegates to it (`super.start()`, `super.update()`); look it up as a lifetime
/// with `get_component::<dyn TimedLifetime>()`.
pub struct RandomAreaSpawner {
    lifetime: TimedSelfDestroyer,
    spawn_interval: f32,
    elapsed: Cell<f32>,
    area_radius: f32,
    prefab_type: PrefabType,
}

impl RandomAreaSpawner {
    pub fn new(
        game_object: &GameObject,
        spawn_prefab_type: PrefabType,
        time_to_live: f32,
        spawn_interval: f32,
        area_radius: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            lifetime: TimedSelfDestroyer::build(game_object, time_to_live),
            spawn_interval,
            elapsed: Cell::new(0.0),
            area_radius,
            prefab_type: spawn_prefab_type,
        })
    }

    fn get_random_vector_in_circle(&self, radius: f32) -> Vector3 {
        let center = self.game_object().get_position();
        let context = self.game_context();
        let angle = context.rng().next_double_range(0.0, std::f64::consts::PI);
        // uniform in disk
        let dist = context.rng().next_double().sqrt() * radius as f64;
        let x = (center.get_x() as f64 + dist * angle.cos()) as f32;
        let z = (center.get_z() as f64 + dist * angle.sin()) as f32;
        Vector3::new(x, 0.0, z)
    }
}

impl TimedLifetime for RandomAreaSpawner {
    fn timed_self_destroyer(&self) -> &TimedSelfDestroyer {
        &self.lifetime
    }
}

impl GaugeComponent for RandomAreaSpawner {
    fn get_gauge(&self) -> GaugeDto {
        self.lifetime.get_gauge()
    }
}

impl Component for RandomAreaSpawner {
    fn base(&self) -> &ComponentBase {
        self.lifetime.base()
    }

    fn start(&self) {
        self.lifetime.start();
        self.game_object()
            .draw_circle(Vector3::ZERO, self.area_radius, GizmoCategory::SpawnArea);
    }

    fn update(&self) {
        self.lifetime.update();
        self.elapsed
            .set(self.elapsed.get() + self.game_context().get_delta_time());
        if self.elapsed.get() >= self.spawn_interval {
            self.elapsed.set(self.elapsed.get() - self.spawn_interval);
            let position = self
                .get_random_vector_in_circle(self.area_radius)
                .with_y(game_config::DROP_MAGIC_INITIAL_HEIGHT);
            let game_object = self.game_object();
            GameObject::new(
                game_object.get_master(),
                self.prefab_type,
                position,
                &self.game_context(),
            );
        }
    }

    component_interfaces!(TimedLifetime, GaugeComponent);
}
