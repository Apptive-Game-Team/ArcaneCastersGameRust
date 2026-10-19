//! Port of `J/game/domain/magic/implement/explode/VineWorldMagic.java`.

use std::rc::Rc;

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::component::magic::vine_hit_tracker::VineHitTracker;
use crate::game::domain::object::component::magic::vine_spawn_context;
use crate::game::domain::object::component::magic::vine_world_growth::VineWorldGrowth;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

#[derive(Debug, Default)]
pub struct VineWorldMagic;

impl Magic for VineWorldMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        let giant_vine_hit_tracker = Rc::new(VineHitTracker::new());
        let giant_vine = vine_spawn_context::run_with_tracker(&giant_vine_hit_tracker, || {
            GameObject::new(master, PrefabType::GiantVine, position, game_context)
        });
        giant_vine.add_component(VineWorldGrowth::new(&giant_vine, giant_vine_hit_tracker));
    }
}
