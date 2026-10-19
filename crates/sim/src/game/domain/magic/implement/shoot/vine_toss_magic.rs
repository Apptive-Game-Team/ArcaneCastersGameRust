//! Port of `J/game/domain/magic/implement/shoot/VineTossMagic.java`.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::component::magic::vine_line;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// Lays a line of vines from the caster toward the aim (`VineLine`, sized by the vine_toss
/// parameters).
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

        vine_line::spawn(game_context, master, cast_origin, direction);
    }
}
