//! Port of `J/game/domain/object/component/PulledToPoint.java`.
//!
//! Drags its object in a straight line to a point on the ground plane over [`PULL_SECONDS`], then
//! destroys it. Height is left to the object's own physics. It is added by the PVE
//! `PullPlayerUnits` action, which has already removed the object's mob components, so nothing
//! else moves, attacks, or takes damage while it is dragged.

use std::cell::Cell;
use std::rc::Rc;

use super::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;

pub const PULL_SECONDS: f32 = 1.5;

pub struct PulledToPoint {
    base: ComponentBase,
    destination: Vector3,
    duration_seconds: f32,
    start: Cell<Vector3>,
    elapsed_seconds: Cell<f32>,
}

impl PulledToPoint {
    pub fn new(game_object: &GameObject, destination: Vector3) -> Rc<Self> {
        Self::with_duration(game_object, destination, PULL_SECONDS)
    }

    pub fn with_duration(
        game_object: &GameObject,
        destination: Vector3,
        duration_seconds: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            destination,
            duration_seconds,
            start: Cell::new(Vector3::ZERO),
            elapsed_seconds: Cell::new(0.0),
        })
    }
}

impl Component for PulledToPoint {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.start.set(self.game_object().get_position());
    }

    fn update(&self) {
        let game_object = self.game_object();
        if game_object.is_destroyed() {
            return;
        }
        self.elapsed_seconds
            .set(self.elapsed_seconds.get() + self.game_context().get_delta_time());
        let progress = (self.elapsed_seconds.get() / self.duration_seconds).min(1.0);
        let start = self.start.get();
        let x = start.x + (self.destination.x - start.x) * progress;
        let z = start.z + (self.destination.z - start.z) * progress;
        game_object.set_position(Vector3::new(x, game_object.get_position().y, z));
        game_object.apply_update();
        if progress >= 1.0 {
            game_object.destroy();
        }
    }
}
