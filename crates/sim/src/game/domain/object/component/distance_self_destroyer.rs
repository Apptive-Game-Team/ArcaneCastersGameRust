//! Port of `J/game/domain/object/component/DistanceSelfDestroyer.java`.

use std::rc::Rc;

use super::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;

/// Destroys the object once it has travelled a set distance from where it was launched, the way
/// [`TimedSelfDestroyer`](super::timed_self_destroyer::TimedSelfDestroyer) destroys it once a set
/// time has passed.
///
/// The origin is handed in rather than read in `start()`: a component attached to an object that
/// is already alive starts on the next tick, by which time the object has moved.
pub struct DistanceSelfDestroyer {
    base: ComponentBase,
    origin: Vector3,
    max_distance: f32,
}

impl DistanceSelfDestroyer {
    pub fn new(game_object: &GameObject, origin: Vector3, max_distance: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            origin,
            max_distance,
        })
    }
}

impl Component for DistanceSelfDestroyer {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let game_object = self.game_object();
        if game_object.get_position().distance(self.origin) >= self.max_distance as f64 {
            game_object.destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../component/DistanceSelfDestroyerTest.java
    fn moving_object(context: &GameContext, position: Vector3) -> GameObjectRef {
        detached(
            context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            position,
        )
    }

    #[test]
    fn survives_until_it_has_travelled_the_whole_distance() {
        let context = context();
        let moving = moving_object(&context, Vector3::new(4.0, 0.0, 5.0));
        let self_destroyer = DistanceSelfDestroyer::new(&moving, moving.get_position(), 8.0);
        moving.set_position(Vector3::new(11.0, 0.0, 5.0));
        self_destroyer.update();
        assert!(!moving.is_destroyed());
    }

    #[test]
    fn destroys_the_object_once_it_reaches_the_distance() {
        let context = context();
        let moving = moving_object(&context, Vector3::new(4.0, 0.0, 5.0));
        let self_destroyer = DistanceSelfDestroyer::new(&moving, moving.get_position(), 8.0);
        moving.set_position(Vector3::new(12.0, 0.0, 5.0));
        self_destroyer.update();
        assert!(moving.is_destroyed());
    }

    // Java copies the origin because Vector3 is mutable; the Rust Vector3 is Copy, so the copy is
    // the type's own behavior. The test keeps the Java scenario.
    #[test]
    fn keeps_its_origin_when_the_vector_it_was_given_is_mutated() {
        let context = context();
        let mut start = Vector3::new(4.0, 0.0, 5.0);
        let moving = moving_object(&context, start);
        let self_destroyer = DistanceSelfDestroyer::new(&moving, start, 8.0);
        start.add(Vector3::new(8.0, 0.0, 0.0));
        moving.set_position(Vector3::new(12.0, 0.0, 5.0));
        self_destroyer.update();
        assert!(moving.is_destroyed());
    }
}
