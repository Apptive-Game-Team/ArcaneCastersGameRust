//! Port of `J/game/domain/object/component/physic/RigidBody.java`.

use std::cell::Cell;
use std::rc::Rc;

use tracing::trace;

use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;

/// Collects the velocity added during a frame; `PhysicSystem` applies it once at the end of the
/// frame and clears it. Java hands out the live velocity instance; here it lives in a `Cell` and
/// every reader goes through [`get_velocity`](Self::get_velocity).
#[derive(Debug)]
pub struct RigidBody {
    base: ComponentBase,
    velocity: Cell<Vector3>,
    mass: i32,
}

impl RigidBody {
    pub fn new(game_object: &GameObject, mass: i32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            velocity: Cell::new(Vector3::new(0.0, 0.0, 0.0)),
            mass,
        })
    }

    pub fn get_mass(&self) -> i32 {
        self.mass
    }

    pub fn get_velocity(&self) -> Vector3 {
        self.velocity.get()
    }

    pub fn get_inv_mass(&self) -> f32 {
        if self.mass == -1 {
            return 0.0;
        }
        1.0 / self.mass as f32
    }

    pub fn add_velocity(&self, velocity: Vector3) {
        trace!("added velocity: {:?}", velocity);

        if velocity.has_nan() {
            return;
        }

        let mut current = self.velocity.get();
        current.add(velocity);
        self.velocity.set(current);
    }

    pub fn apply_velocity(&self) {
        let game_object = self.game_object();
        let delta_time = game_object.get_game_context().get_delta_time();
        let velocity = self.velocity.get();
        let delta_position = velocity.multiply(delta_time);
        let next_position = game_object.get_position().plus(delta_position);

        trace!(
            ?velocity,
            delta_time,
            ?delta_position,
            ?next_position,
            "applying velocity"
        );

        game_object.set_position(next_position);

        trace!("position: {:?}", game_object.get_position());

        let mut cleared = self.velocity.get();
        cleared.clear();
        self.velocity.set(cleared);
    }
}

impl Component for RigidBody {
    fn base(&self) -> &ComponentBase {
        &self.base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::physic::collider::Collider;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // ColliderRigidBodyResolutionTest

    fn new_game_object(context: &GameContext) -> Rc<GameObject> {
        GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::FireSpirit,
            Vector3::ZERO,
            context,
        )
    }

    #[test]
    fn resolves_rigid_body_registered_through_deferred_add_component_queue() {
        let context = GameContext::for_test();
        let game_object = new_game_object(&context);
        let collider = CircleCollider::new(&game_object, 0.5, false);
        game_object.add_collider(collider.clone());

        // prefab idiom: collider exists before the deferred component queue is flushed
        game_object.add_component(RigidBody::new(&game_object, 4));
        assert_eq!(collider.get_inv_mass(), 0.0);

        game_object.flush_components();

        assert_eq!(collider.get_inv_mass(), 0.25);
        let rigid_body = game_object.get_component::<RigidBody>().unwrap();
        rigid_body.add_velocity(Vector3::new(1.0, 0.0, 2.0));
        assert_eq!(collider.get_velocity(), rigid_body.get_velocity());
    }

    #[test]
    fn reports_zero_inv_mass_when_no_rigid_body_exists() {
        let context = GameContext::for_test();
        let game_object = new_game_object(&context);
        let collider = CircleCollider::new(&game_object, 0.5, false);

        assert_eq!(collider.get_inv_mass(), 0.0);
        assert_eq!(collider.get_velocity(), Vector3::ZERO);
    }

    #[test]
    fn apply_velocity_moves_by_delta_time_and_clears() {
        let context = GameContext::for_test();
        context.set_delta_time(0.1);
        let game_object = new_game_object(&context);
        game_object.set_position(Vector3::new(5.0, 0.0, 5.0));
        let rigid_body = RigidBody::new(&game_object, 1);

        rigid_body.add_velocity(Vector3::new(2.0, 0.0, 0.0));
        rigid_body.add_velocity(Vector3::new(f32::NAN, 0.0, 0.0));
        rigid_body.apply_velocity();

        assert_eq!(game_object.get_position(), Vector3::new(5.2, 0.0, 5.0));
        assert_eq!(rigid_body.get_velocity(), Vector3::ZERO);
    }
}
