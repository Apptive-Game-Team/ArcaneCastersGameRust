//! Port of `J/game/domain/magic/implement/shoot/WillOWispMagic.java`.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::component::magic::mind_control_shot::MindControlShot;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

#[derive(Debug, Default)]
pub struct WillOWispMagic;

impl Magic for WillOWispMagic {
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
        position: Vector3,
    ) {
        let Some(cast_origin) = cast_origin else {
            return;
        };

        let game_object = GameObject::new(master, PrefabType::WillOWisp, cast_origin, game_context);
        game_object
            .get_component::<MindControlShot>()
            .expect("will_o_wisp has no MindControlShot")
            .set_target(position);
    }
}
