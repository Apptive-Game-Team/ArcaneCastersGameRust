//! Port of `J/game/domain/object/component/physic/TimedMassPush.java`.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::forced_movement;
use super::rigid_body::RigidBody;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;

/// Pushes the target at a speed scaled by its mass for a while; one push per source, a second
/// push from the same source refreshes the first.
#[derive(Debug)]
pub struct TimedMassPush {
    base: ComponentBase,
    source: Weak<GameObject>,
    direction: Cell<Vector3>,
    speed: Cell<f32>,
    remaining: Cell<f32>,
}

impl TimedMassPush {
    fn new(
        target: &GameObject,
        source: &GameObject,
        direction: Vector3,
        speed: f32,
        duration: f32,
    ) -> Rc<Self> {
        let push = Rc::new(Self {
            base: ComponentBase::new(target),
            source: source.downgrade(),
            direction: Cell::new(Vector3::ZERO),
            speed: Cell::new(0.0),
            remaining: Cell::new(0.0),
        });
        push.refresh(direction, speed, duration);
        push
    }

    pub fn apply(
        target: Option<&GameObject>,
        source: Option<&GameObject>,
        direction: Option<Vector3>,
        speed: f32,
        duration: f32,
    ) {
        let (Some(target), Some(source), Some(direction)) = (target, source, direction) else {
            return;
        };
        if speed <= 0.0 || duration <= 0.0 {
            return;
        }

        let Some(rigid_body) = target.get_component::<RigidBody>() else {
            return;
        };
        if forced_movement::mass_multiplier(rigid_body.get_mass()) == 0.0 {
            return;
        }

        let existing = target
            .get_components::<TimedMassPush>()
            .into_iter()
            .find(|push| push.is_from(source))
            .or_else(|| {
                target
                    .get_components_to_add_of::<TimedMassPush>()
                    .into_iter()
                    .find(|push| push.is_from(source))
            });

        if let Some(existing) = existing {
            existing.refresh(direction, speed, duration);
            return;
        }

        target.add_component(TimedMassPush::new(
            target, source, direction, speed, duration,
        ));
    }

    fn is_from(&self, source: &GameObject) -> bool {
        std::ptr::eq(self.source.as_ptr(), source)
    }

    fn refresh(&self, direction: Vector3, speed: f32, duration: f32) {
        self.direction.set(direction.normalize());
        self.speed.set(speed);
        self.remaining.set(duration);
    }

    fn expire(&self) {
        self.game_object().remove_component(self);
    }
}

impl Component for TimedMassPush {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let dt = self.game_context().get_delta_time();
        let remaining = self.remaining.get();
        if dt <= 0.0 || remaining <= 0.0 {
            self.expire();
            return;
        }

        let Some(rigid_body) = self.game_object().get_component::<RigidBody>() else {
            self.expire();
            return;
        };

        let active_fraction = (remaining / dt).min(1.0);
        let velocity = self.speed.get()
            * forced_movement::mass_multiplier(rigid_body.get_mass())
            * active_fraction;
        rigid_body.add_velocity(self.direction.get().multiply(velocity));

        let remaining = remaining - dt;
        self.remaining.set(remaining);
        if remaining <= 0.0 {
            self.expire();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    fn body(context: &GameContext, mass: i32) -> Rc<GameObject> {
        let object = GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::new(5.0, 0.0, 5.0),
            context,
        );
        object.add_component(RigidBody::new(&object, mass));
        object.flush_components();
        object
    }

    #[test]
    fn scales_push_speed_by_inverse_square_root_of_mass() {
        let context = GameContext::for_test();
        context.set_delta_time(0.1);
        let source = body(&context, 1);
        let target = body(&context, 10);

        TimedMassPush::apply(Some(&target), Some(&source), Some(Vector3::RIGHT), 3.0, 0.5);

        let pending = target.get_components_to_add_of::<TimedMassPush>();
        assert_eq!(pending.len(), 1);
        pending[0].update();

        let velocity = target.get_component::<RigidBody>().unwrap().get_velocity();
        assert!((velocity.x - 3.0 / 10f32.sqrt()).abs() < 0.0001);
    }

    #[test]
    fn immovable_mass_rejects_push() {
        let context = GameContext::for_test();
        let source = body(&context, 1);
        let target = body(&context, -1);

        TimedMassPush::apply(Some(&target), Some(&source), Some(Vector3::RIGHT), 3.0, 0.5);

        assert!(target.get_components_to_add().is_empty());
    }

    #[test]
    fn a_second_push_from_the_same_source_refreshes_the_first() {
        let context = GameContext::for_test();
        let source = body(&context, 1);
        let target = body(&context, 1);

        TimedMassPush::apply(Some(&target), Some(&source), Some(Vector3::RIGHT), 3.0, 0.5);
        TimedMassPush::apply(Some(&target), Some(&source), Some(Vector3::LEFT), 2.0, 0.5);

        let pending = target.get_components_to_add_of::<TimedMassPush>();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].direction.get(), Vector3::LEFT);
    }

    #[test]
    fn expires_after_its_duration() {
        let context = GameContext::for_test();
        context.set_delta_time(0.1);
        let source = body(&context, 1);
        let target = body(&context, 1);
        TimedMassPush::apply(
            Some(&target),
            Some(&source),
            Some(Vector3::RIGHT),
            3.0,
            0.15,
        );
        target.flush_components();

        target.update();
        target.update();
        target.flush_components();

        assert!(!target.has_component::<TimedMassPush>());
    }
}
