//! Port of `J/game/domain/magic/implement/shoot/AbstractShotMagic.java`.

use crate::game::domain::magic::magic::Magic;
use crate::game::domain::object::component::magic::shot::ShotTarget;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// Launches the shot prefab from the caster and aims it at the cast position. Registered once per
/// subclass bean; a subclass that overrides `getMaster` uses [`with_master`](Self::with_master).
#[derive(Debug, Clone, Copy)]
pub struct AbstractShotMagic {
    prefab_type: PrefabType,
    get_master: fn(Master) -> Master,
}

impl AbstractShotMagic {
    pub const fn new(prefab_type: PrefabType) -> Self {
        Self::with_master(prefab_type, identity_master)
    }

    pub const fn with_master(prefab_type: PrefabType, get_master: fn(Master) -> Master) -> Self {
        Self {
            prefab_type,
            get_master,
        }
    }

    pub fn get_master(&self, master: Master) -> Master {
        (self.get_master)(master)
    }
}

fn identity_master(master: Master) -> Master {
    master
}

impl Magic for AbstractShotMagic {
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

        let game_object = GameObject::new(
            self.get_master(master),
            self.prefab_type,
            cast_origin,
            game_context,
        );
        // Java's getComponent(Shot.class) is null for a prefab without a shot and throws here
        game_object
            .get_component::<dyn ShotTarget>()
            .unwrap_or_else(|| panic!("{:?} has no Shot component", self.prefab_type))
            .set_target(position);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::implement::shoot::fire_shot_magic::FireShotMagic;
    use crate::game::domain::object::component::magic::shot::Shot;
    use crate::game::domain::object::component::test_support::{context_with_parameters, detached};
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
    use crate::game::domain::parameters::{MapParameterSource, Parameters};
    use crate::game::dto::Status;
    use std::sync::Arc;

    fn fire_shot_context() -> std::rc::Rc<GameContext> {
        let source = MapParameterSource::new()
            .with("fire_shot", "radius", 0.3)
            .with("fire_shot", "damage", 5.0)
            .with("fire_shot", "speed", 4.0);
        GameContext::for_test_with(
            Parameters::new(Arc::new(source)),
            Arc::new(PrefabProvider::standard()),
        )
    }

    #[test]
    fn launches_the_shot_from_the_caster_toward_the_aim() {
        let context = fire_shot_context();
        let player = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Player,
            Vector3::new(2.0, 0.0, 3.0),
        );
        player.set_status(Status::Idle);
        context.get_game_session_data().push_game_object(player);

        FireShotMagic.run(&context, Master::LeftPlayer, Vector3::new(12.0, 0.0, 3.0));

        let spawned = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(spawned.len(), 1);
        assert_eq!(spawned[0].get_type(), PrefabType::FireShot);
        assert_eq!(spawned[0].get_position(), Vector3::new(2.0, 0.0, 3.0));
        let shot = spawned[0].get_component::<Shot>().expect("shot");
        assert_eq!(shot.get_direction(), Some(Vector3::new(1.0, 0.0, 0.0)));
    }

    #[test]
    fn does_nothing_without_a_caster() {
        let context = context_with_parameters(&[]);

        FireShotMagic.run(&context, Master::LeftPlayer, Vector3::new(12.0, 0.0, 3.0));

        assert!(
            context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
                .is_empty()
        );
    }
}
