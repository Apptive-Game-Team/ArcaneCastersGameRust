//! Helpers for the tests of the initializers in this package. Java builds the object against a
//! mocked `GameContext` and a mocked `Parameters`; the port builds a detached object against
//! `GameContext::for_test_with` and a [`MapParameterSource`].

use std::rc::Rc;
use std::sync::Arc;

use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::domain::parameters::{MapParameterSource, Parameters};
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// A context whose parameter table holds `source`.
pub fn context_with(source: MapParameterSource) -> Rc<GameContext> {
    GameContext::for_test_with(
        Parameters::new(Arc::new(source)),
        Arc::new(PrefabProvider::standard()),
    )
}

/// A source that answers 1.0 for every parameter of `object`. Java's mocked `Parameters` answers
/// 0 for anything not stubbed; a real table throws for a missing row, so the allowlist tests,
/// which do not care about values, fill every row.
pub fn every_parameter(object: GameObjectKey) -> MapParameterSource {
    let mut source = MapParameterSource::new();
    for parameter in ParameterKey::VALUES {
        source.insert(object.db_name(), parameter.db_name(), 1.0);
    }
    source
}

/// `new GameObject(Master.LeftPlayer, type, Vector3.ZERO, context)` followed by
/// `initializer.initialize(object)`.
pub fn initialized(context: &GameContext, initializer: &dyn PrefabInitializer) -> GameObjectRef {
    let game_object = GameObject::new_detached(
        Master::LeftPlayer,
        initializer.prefab_type(),
        Vector3::ZERO,
        context,
    );
    initializer.initialize(&game_object);
    game_object
}

/// The first component of type `T`, among the active ones and the ones queued by
/// `addComponent`.
pub fn first_component<T: 'static>(game_object: &GameObject) -> Option<Rc<T>> {
    game_object.get_component::<T>().or_else(|| {
        game_object
            .get_components_to_add_of::<T>()
            .into_iter()
            .next()
    })
}

pub fn has_component<T: 'static>(game_object: &GameObject) -> bool {
    first_component::<T>(game_object).is_some()
}
