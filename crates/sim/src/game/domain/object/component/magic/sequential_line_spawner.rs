//! Port of `J/game/domain/object/component/magic/SequentialLineSpawner.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::vine_hit_tracker::VineHitTracker;
use super::vine_spawn_context;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

pub struct SequentialLineSpawner {
    base: ComponentBase,
    master: Master,
    prefab_type: PrefabType,
    start_position: Vector3,
    direction: Vector3,
    spacing: f32,
    spawn_interval: f32,
    hit_tracker: Rc<VineHitTracker>,
    remaining_spawn_count: Cell<i32>,
    next_spawn_index: Cell<i32>,
    elapsed: Cell<f32>,
}

impl SequentialLineSpawner {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        master: Master,
        prefab_type: PrefabType,
        start_position: Vector3,
        direction: Vector3,
        spacing: f32,
        spawn_interval: f32,
        total_spawn_count: i32,
        hit_tracker: Rc<VineHitTracker>,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            master,
            prefab_type,
            start_position,
            direction: direction.normalize(),
            spacing,
            spawn_interval,
            hit_tracker,
            remaining_spawn_count: Cell::new((total_spawn_count - 1).max(0)),
            next_spawn_index: Cell::new(1),
            elapsed: Cell::new(0.0),
        })
    }
}

impl Component for SequentialLineSpawner {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let game_object = self.game_object();
        if self.remaining_spawn_count.get() <= 0 {
            game_object.remove_component(self);
            return;
        }

        self.elapsed
            .set(self.elapsed.get() + self.game_context().get_delta_time());
        while self.elapsed.get() >= self.spawn_interval && self.remaining_spawn_count.get() > 0 {
            self.elapsed.set(self.elapsed.get() - self.spawn_interval);
            let spawn_position = self.start_position.plus(
                self.direction
                    .multiply(self.spacing * self.next_spawn_index.get() as f32),
            );
            let context = self.game_context();
            vine_spawn_context::run_with_tracker(&self.hit_tracker, || {
                GameObject::new(self.master, self.prefab_type, spawn_position, &context)
            });
            self.next_spawn_index.set(self.next_spawn_index.get() + 1);
            self.remaining_spawn_count
                .set(self.remaining_spawn_count.get() - 1);
        }

        if self.remaining_spawn_count.get() <= 0 {
            game_object.remove_component(self);
        }
    }
}
