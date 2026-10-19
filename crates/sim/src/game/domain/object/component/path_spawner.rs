//! Port of `J/game/domain/object/component/PathSpawner.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

pub struct PathSpawner {
    base: ComponentBase,
    prefab_type: PrefabType,
    interval: f32,
    last_spawn_position: Cell<Vector3>,
}

impl PathSpawner {
    pub fn new(game_object: &GameObject, prefab_type: PrefabType, interval: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            prefab_type,
            interval,
            last_spawn_position: Cell::new(game_object.get_position()),
        })
    }

    /// Java keeps the object's own position vector here until the first spawn, so code that
    /// mutates that vector in place (the magic preview's `stageSwarm`) moves this position too.
    pub fn move_with_unmoved_object(&self, previous: Vector3, position: Vector3) {
        if self.last_spawn_position.get() == previous {
            self.last_spawn_position.set(position);
        }
    }
}

impl Component for PathSpawner {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let game_object = self.game_object();
        let distance = game_object
            .get_position()
            .distance(self.last_spawn_position.get());
        if distance >= self.interval as f64 {
            self.last_spawn_position.set(game_object.get_position());
            GameObject::new_with_parent_and_master(&game_object, Master::None, self.prefab_type);
        }
    }
}
