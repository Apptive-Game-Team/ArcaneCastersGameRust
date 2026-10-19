//! Shared by the `water`, `wind` and `nature` initializer tests.
//!
//! Java's tests mock `Parameters`; the port loads the Java fixtures
//! (`src/test/resources/sql/component_*.sql`) when the reference checkout exists and fills in the
//! rows the fixtures lack with the values the Java tests mock. A value read from the context is
//! what an assertion compares against, so a fixture row and a fallback row test the same thing.

use std::rc::Rc;
use std::sync::Arc;

use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameters::{MapParameterSource, Parameters};
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

const DEFAULT_JAVA_REFERENCE: &str =
    "/home/yunseong/dev/arcane-casters/.worktrees/game/java-reference";

/// The fixtures when the Java checkout exists, then `fallback` rows for whatever they lack.
pub(crate) fn context_with(fallback: &[(&str, &str, f64)]) -> Rc<GameContext> {
    use crate::game::domain::parameters::ParameterSource;

    let mut source = MapParameterSource::new();
    let root = std::env::var("AC_JAVA_REFERENCE").unwrap_or_else(|_| DEFAULT_JAVA_REFERENCE.into());
    let directory = std::path::Path::new(&root).join("src/test/resources/sql");
    for name in [
        "component_parameters.sql",
        "component_prefab_parameters.sql",
    ] {
        if let Ok(sql) = std::fs::read_to_string(directory.join(name)) {
            source.load_fixture_sql(&sql).expect("fixture parses");
        }
    }
    for (game_object, parameter, value) in fallback {
        if source.find_value(game_object, parameter).is_none() {
            source.insert(game_object, parameter, *value);
        }
    }
    GameContext::for_test_with(
        Parameters::new(Arc::new(source)),
        Arc::new(PrefabProvider::new()),
    )
}

pub(crate) fn value(context: &GameContext, game_object: &str, parameter: &str) -> f64 {
    context.get_parameters().get_value(game_object, parameter)
}

/// `new GameObject(.., mock(GameContext.class))` followed by `initializer.initialize(object)`.
pub(crate) fn initialized(
    context: &GameContext,
    initializer: &dyn PrefabInitializer,
    position: Vector3,
) -> GameObjectRef {
    let game_object = GameObject::new_detached(
        Master::LeftPlayer,
        initializer.prefab_type(),
        position,
        context,
    );
    initializer.initialize(&game_object);
    game_object
}
