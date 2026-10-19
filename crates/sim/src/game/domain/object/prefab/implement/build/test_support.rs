//! Shared by the `build` and `pve` initializer tests. Java mocks `Parameters`, `GameObjectParameters`
//! and `GameContext`; here a real test context carries the same values as parameter rows, and the
//! object is built detached (not queued, not started) as a mocked context gives it.

use std::rc::Rc;
use std::sync::Arc;

use crate::game::domain::object::component::Component;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameters::{MapParameterSource, Parameters};
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

pub fn context_with(rows: &[(&str, &str, f64)]) -> Rc<GameContext> {
    let mut source = MapParameterSource::new();
    for (game_object, parameter, value) in rows {
        source.insert(game_object, parameter, *value);
    }
    GameContext::for_test_with(
        Parameters::new(Arc::new(source)),
        Arc::new(PrefabProvider::standard()),
    )
}

/// The object and its context; the object holds the context weakly, so the caller keeps both.
pub struct Initialized {
    pub context: Rc<GameContext>,
    pub game_object: GameObjectRef,
}

pub fn initialize(
    initializer: &dyn PrefabInitializer,
    master: Master,
    position: Vector3,
    rows: &[(&str, &str, f64)],
) -> Initialized {
    let context = context_with(rows);
    let game_object =
        GameObject::new_detached(master, initializer.prefab_type(), position, &context);
    initializer.initialize(&game_object);
    Initialized {
        context,
        game_object,
    }
}

/// Every component of type `T`, whether `addComponent` queued it or `getComponents().add` put it
/// in the live list: tests look in both, as the Java tests do.
pub fn components_of<T: ?Sized + 'static>(game_object: &GameObject) -> Vec<Rc<T>> {
    let mut all = game_object.get_components::<T>();
    all.extend(game_object.get_components_to_add_of::<T>());
    all
}

pub fn component<T: ?Sized + 'static>(game_object: &GameObject) -> Option<Rc<T>> {
    components_of::<T>(game_object).into_iter().next()
}

pub fn all_components(game_object: &GameObject) -> Vec<Rc<dyn Component>> {
    let mut all = game_object.get_all_components();
    all.extend(game_object.get_components_to_add());
    all
}

pub fn prefab_types_spawned(context: &GameContext) -> Vec<PrefabType> {
    context
        .get_game_session_data()
        .game_objects_to_add_snapshot()
        .iter()
        .map(|spawned| spawned.get_type())
        .collect()
}
