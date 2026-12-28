//! Port of `J/game/domain/object/prefab/implement/fire/EmberSpiritPrefabInitializer.java`.

use super::fire_slime_prefab_initializer::FireSlimePrefabInitializer;
use crate::game::domain::parameter::game_object_key::GameObjectKey;

/// in Java.
pub fn ember_spirit_prefab_initializer() -> FireSlimePrefabInitializer {
    FireSlimePrefabInitializer::new(GameObjectKey::EmberSpirit)
}
