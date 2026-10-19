//! Port of `J/game/domain/magic/implement/shoot/VineTossMagic.java`.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::component::magic::sequential_line_spawner::SequentialLineSpawner;
use crate::game::domain::object::component::magic::vine_hit_tracker::VineHitTracker;
use crate::game::domain::object::component::magic::vine_spawn_context;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

const VINE_COUNT: i32 = 6;
const VINE_SPACING: f32 = 1.0;
const VINE_SPAWN_INTERVAL: f32 = 0.12;

/// Lays a line of six vines from the caster toward the aim, one every 0.12 seconds.
#[derive(Debug, Default)]
pub struct VineTossMagic;

impl Magic for VineTossMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        let cast_origin = game_context
            .find_player_game_object(master)
            .map(|game_object| game_object.get_position());
        self.run_with_origin(game_context, master, cast_origin, position);
    }

    fn run_with_origin(
        &self,
        game_context: &GameContext,
        master: Master,
        cast_origin: Option<Vector3>,
        target_position: Vector3,
    ) {
        let Some(cast_origin) = cast_origin else {
            return;
        };

        let direction = target_position.subtract(cast_origin).normalize();
        if direction == Vector3::ZERO {
            return;
        }

        let hit_tracker = std::rc::Rc::new(VineHitTracker::new());
        let first_position = cast_origin.plus(direction.multiply(VINE_SPACING));
        let first_vine = vine_spawn_context::run_with_tracker(&hit_tracker, || {
            GameObject::new(master, PrefabType::Vine, first_position, game_context)
        });
        first_vine.add_component(SequentialLineSpawner::new(
            &first_vine,
            master,
            PrefabType::Vine,
            first_position,
            direction,
            VINE_SPACING,
            VINE_SPAWN_INTERVAL,
            VINE_COUNT,
            hit_tracker,
        ));
    }
}
