//! Port of `J/game/domain/object/prefab/implement/rock/EarthCallPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

const EFFECT_DURATION_SECONDS: f32 = 1.0;

#[derive(Debug, Default)]
pub struct EarthCallPrefabInitializer;

impl PrefabInitializer for EarthCallPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::EarthCall
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        game_object.add_component(TimedSelfDestroyer::new(
            game_object,
            EFFECT_DURATION_SECONDS,
        ));
        game_object.set_element(ElementType::Rock);
    }
}
