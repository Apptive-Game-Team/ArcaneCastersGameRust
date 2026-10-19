//! Port of `J/game/domain/object/component/magic/VineLine.java`.
//!
//! The line of vines that vine_toss lays from the caster toward the target. Its count, spacing and
//! spawn interval are the vine_toss parameters.

use std::rc::Rc;

use super::sequential_line_spawner::SequentialLineSpawner;
use super::vine_hit_tracker::VineHitTracker;
use super::vine_spawn_context;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

pub fn spawn(game_context: &GameContext, master: Master, cast_origin: Vector3, direction: Vector3) {
    let (vine_count, vine_spacing, vine_spawn_interval) = {
        let vine_toss_parameters = game_context
            .get_parameters()
            .object(GameObjectKey::VineToss);
        (
            vine_toss_parameters.int_value(ParameterKey::VineCount),
            vine_toss_parameters.float_value(ParameterKey::VineSpacing),
            vine_toss_parameters.float_value(ParameterKey::VineSpawnInterval),
        )
    };

    let hit_tracker = Rc::new(VineHitTracker::new());
    let first_position = cast_origin.plus(direction.multiply(vine_spacing));
    let first_vine = vine_spawn_context::run_with_tracker(&hit_tracker, || {
        GameObject::new(master, PrefabType::Vine, first_position, game_context)
    });
    first_vine.add_component(SequentialLineSpawner::new(
        &first_vine,
        master,
        PrefabType::Vine,
        first_position,
        direction,
        vine_spacing,
        vine_spawn_interval,
        vine_count,
        hit_tracker,
    ));
}
