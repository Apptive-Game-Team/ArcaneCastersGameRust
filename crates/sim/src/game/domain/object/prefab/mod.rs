// Ported from J/game/domain/object/prefab.
pub mod implement;
pub mod prefab_initializer;
pub mod prefab_provider;
pub mod prefab_type;

#[cfg(test)]
mod allowlist_tests;

pub use prefab_initializer::PrefabInitializer;
pub use prefab_provider::PrefabProvider;
pub use prefab_type::PrefabType;
