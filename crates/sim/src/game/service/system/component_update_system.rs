//! Port of `J/game/service/system/ComponentUpdateSystem.java`.

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use tracing::error;

use super::game_system::GameSystem;
use crate::game::dto::Status;
use crate::game::service::game_context::GameContext;
use crate::game::util::panics::panic_message;

#[derive(Debug, Default)]
pub struct ComponentUpdateSystem {
    // The objects already reported, by id. Java keys a process-wide set by instance because its
    // system is a singleton shared by every session; this system belongs to one session.
    failed_objects: HashSet<i32>,
}

impl ComponentUpdateSystem {
    pub fn new() -> Self {
        Self::default()
    }
}

impl GameSystem for ComponentUpdateSystem {
    fn update(&mut self, game_context: &GameContext) {
        for game_object in game_context.get_game_objects() {
            if game_object.get_status() == Status::Destroyed {
                continue;
            }
            if let Err(payload) = catch_unwind(AssertUnwindSafe(|| game_object.update())) {
                // A bug in one object's components skips that object for this frame instead of
                // ending the match. Logged once per object so a failure that repeats every frame
                // does not flood the log.
                if self.failed_objects.insert(game_object.get_id()) {
                    error!(
                        "[GameObject] update failed, skipped; id: {}, type: {:?}: {}",
                        game_object.get_id(),
                        game_object.get_type(),
                        panic_message(payload.as_ref())
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::component::{Component, ComponentBase};
    use crate::game::domain::object::game_object::GameObject;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use std::cell::Cell;
    use std::rc::Rc;

    struct CountingComponent {
        base: ComponentBase,
        updates: Cell<i32>,
        fails: bool,
    }

    impl Component for CountingComponent {
        fn base(&self) -> &ComponentBase {
            &self.base
        }

        fn update(&self) {
            self.updates.set(self.updates.get() + 1);
            if self.fails {
                panic!("broken component");
            }
        }
    }

    fn counting(game_object: &GameObject, fails: bool) -> Rc<CountingComponent> {
        Rc::new(CountingComponent {
            base: ComponentBase::new(game_object),
            updates: Cell::new(0),
            fails,
        })
    }

    // One object's broken component must not end the match or starve the objects after it.
    #[test]
    fn an_object_that_panics_is_skipped_and_the_others_still_update() {
        let context = GameContext::for_test();
        let broken = context.spawn(Master::RightPlayer, PrefabType::ZapMouse, Vector3::ZERO);
        let healthy = context.spawn(Master::LeftPlayer, PrefabType::ZapMouse, Vector3::ZERO);
        let broken_component = counting(&broken, true);
        let healthy_component = counting(&healthy, false);
        broken.add_component_immediately(broken_component.clone());
        healthy.add_component_immediately(healthy_component.clone());
        let session_data = context.get_game_session_data();
        session_data.push_game_object(broken.clone());
        session_data.push_game_object(healthy.clone());

        let mut system = ComponentUpdateSystem::new();
        system.update(&context);
        system.update(&context);

        assert_eq!(broken_component.updates.get(), 2);
        assert_eq!(healthy_component.updates.get(), 2);
    }
}
