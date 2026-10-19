//! Port of `J/game/domain/object/prefab/implement/misc/WallPrefabInitializer.java`.

use crate::game::config::game_config::{HEIGHT, WIDTH};
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::physic::edge_collider::EdgeCollider;
use crate::game::domain::object::component::physic::wall_collision::WallCollision;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;

/// The four map edges as one object. Java injects `Parameters` but never reads it.
#[derive(Debug, Default)]
pub struct WallPrefabInitializer;

impl PrefabInitializer for WallPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::Wall
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let (width, height) = (WIDTH as f32, HEIGHT as f32);
        let edge = |from: Vector3, to: Vector3| EdgeCollider::new(game_object, from, to, false);
        game_object.add_collider(edge(
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(0.0, 0.0, height),
        ));
        game_object.add_collider(edge(
            Vector3::new(width, 0.0, height),
            Vector3::new(0.0, 0.0, height),
        ));
        game_object.add_collider(edge(
            Vector3::new(width, 0.0, height),
            Vector3::new(width, 0.0, 0.0),
        ));
        game_object.add_collider(edge(
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(width, 0.0, 0.0),
        ));
        game_object.add_component(WallCollision::new(game_object));
        game_object.set_element(ElementType::None);
    }
}
