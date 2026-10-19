// Ported from J/game/domain/object/prefab/implement.
//
// One module per Java package. Each family exposes `register(&mut PrefabProvider)`, and
// `register_all` below calls every family; `PrefabProvider::standard()` uses it.
pub mod build;
pub mod drop;
pub mod explode;
pub mod field;
pub mod fire;
pub mod lightning;
pub mod misc;
pub mod nature;
pub mod pve;
pub mod rock;
pub mod rune;
pub mod subprefab;
pub mod terrain;
pub mod water;
pub mod wind;

use super::prefab_provider::PrefabProvider;

pub fn register_all(provider: &mut PrefabProvider) {
    build::register(provider);
    drop::register(provider);
    explode::register(provider);
    field::register(provider);
    fire::register(provider);
    lightning::register(provider);
    misc::register(provider);
    nature::register(provider);
    pve::register(provider);
    rock::register(provider);
    rune::register(provider);
    subprefab::register(provider);
    terrain::register(provider);
    water::register(provider);
    wind::register(provider);
}
