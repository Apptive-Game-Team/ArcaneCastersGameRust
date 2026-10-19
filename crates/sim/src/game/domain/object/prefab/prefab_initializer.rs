//! Port of `J/game/domain/object/prefab/PrefabInitializer.java`.

use super::prefab_type::PrefabType;
use crate::game::domain::object::game_object::GameObjectRef;

/// Builds one prefab: adds its colliders and components and sets its element. Called once from
/// `GameObject::start`, before the object's components start.
///
/// Java initializers are Spring singletons with injected beans (mostly `Parameters`). The port
/// keeps them stateless and shared by every session (`Send + Sync`); an initializer reads the
/// parameters from the object's context (`game_object.get_game_context().get_parameters()`).
pub trait PrefabInitializer: Send + Sync {
    /// Java's `prefabType` field.
    fn prefab_type(&self) -> PrefabType;

    fn initialize(&self, game_object: &GameObjectRef);
}
