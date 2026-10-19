//! Port of `J/game/domain/object/prefab/implement/fire/EmberSpiritPrefabInitializer.java`.

use super::fire_slime_prefab_initializer::FireSlimePrefabInitializer;
use crate::game::domain::parameter::game_object_key::GameObjectKey;

/// A fire slime built from the `ember_spirit` parameters. It keeps the fire slime's prefab type, so
/// `PrefabType::EmberSpirit` resolves to `fire_slime_prefab` and this bean is never looked up, as
/// in Java.
pub fn ember_spirit_prefab_initializer() -> FireSlimePrefabInitializer {
    FireSlimePrefabInitializer::new(GameObjectKey::EmberSpirit)
}
