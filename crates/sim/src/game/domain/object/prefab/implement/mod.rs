// Ported from J/game/domain/object/prefab/implement.
//
// One module per Java package. Each family exposes `register(&mut PrefabProvider)`, and
// `register_all` below calls every family; `PrefabProvider::standard()` uses it.
pub mod misc;
pub mod terrain;

use super::prefab_provider::PrefabProvider;

pub fn register_all(provider: &mut PrefabProvider) {
    misc::register(provider);
    terrain::register(provider);
}
