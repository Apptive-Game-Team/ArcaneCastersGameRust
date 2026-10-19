// Ported from J/game/domain/object/prefab/implement/field.
pub mod abstract_field_prefab_initializer;

use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;

/// `AbstractFieldPrefabInitializer` has no concrete subclass in this package; the field
/// prefabs of each element register themselves from their own package.
pub fn register(_provider: &mut PrefabProvider) {}
