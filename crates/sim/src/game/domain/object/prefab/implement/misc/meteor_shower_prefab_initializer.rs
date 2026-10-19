//! Port of `J/game/domain/object/prefab/implement/misc/MeteorShowerPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::random_area_spawner::RandomAreaSpawner;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct MeteorShowerPrefabInitializer;

impl PrefabInitializer for MeteorShowerPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::MeteorShower
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::MeteorShower);
        game_object.set_elements([ElementType::Fire, ElementType::Rock]);
        game_object.add_component_immediately(RandomAreaSpawner::new(
            game_object,
            PrefabType::MeteorDrop,
            p.int_value(ParameterKey::Duration) as f32,
            p.float_value(ParameterKey::AttackInterval),
            p.int_value(ParameterKey::Radius) as f32,
        ));
    }
}
