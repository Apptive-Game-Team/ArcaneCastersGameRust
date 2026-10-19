//! Port of `J/game/domain/object/prefab/implement/terrain/RiverWaterPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::map::terrain::Cell;
use crate::game::domain::object::component::physic::edge_collider::EdgeCollider;
use crate::game::domain::object::component::physic::water_barrier::WaterBarrier;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

/// One 1 by 1 cell of the river map. It has no hp, so nothing can target or damage it, and it
/// never expires. Its position is the cell center. It carries one `EdgeCollider` on each side
/// that faces land or a bridge cell (see `Terrain::exposed_sides`), which is what stops ground
/// bodies, and a `WaterBarrier` so that only ground bodies are tested against them. The client
/// draws the cell from the object itself.
#[derive(Debug, Default)]
pub struct RiverWaterPrefabInitializer;

impl PrefabInitializer for RiverWaterPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::RiverWater
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        game_object.set_element(ElementType::None);

        // Java returns early on a null terrain; the context always holds one here
        let terrain = game_object.get_game_context().get_terrain();
        let position = game_object.get_position();
        let cell = Cell::new(position.x.floor() as i32, position.z.floor() as i32);
        for side in terrain.exposed_sides(cell) {
            game_object.add_collider(EdgeCollider::new(game_object, side.start, side.end, false));
        }
        game_object.add_component(WaterBarrier::new(game_object));
    }
}
