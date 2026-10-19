//! Port of `J/game/domain/object/prefab/implement/water/TidalWarheadExplosionPrefabInitializer.java`.

use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

const PRESENTATION_DURATION: f32 = 0.6;

#[derive(Debug, Default)]
pub struct TidalWarheadExplosionPrefabInitializer;

impl PrefabInitializer for TidalWarheadExplosionPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::TidalWarheadExplosion
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        game_object.add_component(TimedSelfDestroyer::new(game_object, PRESENTATION_DURATION));
    }
}
