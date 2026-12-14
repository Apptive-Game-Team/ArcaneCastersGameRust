//! Port of `J/game/domain/object/component/magic/VineToss.java`.

use std::rc::Rc;

use super::shot::{Shot, ShotConfig, ShotTarget};
use super::vine_line;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob_status_hooks::DirectionalShot;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;

pub struct VineToss {
    shot: Shot,
}

impl VineToss {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            shot: Shot::build(
                game_object,
                ShotConfig {
                    damage: 0,
                    speed: 0.0,
                    range: 0.0,
                },
            ),
        })
    }
}

impl ShotTarget for VineToss {
    fn set_target(&self, target_position: Vector3) {
        let game_object = self.game_object();
        let direction = target_position
            .subtract(game_object.get_position())
            .normalize();
        if direction == Vector3::ZERO {
            game_object.destroy();
            return;
        }

        vine_line::spawn(
            &self.game_context(),
            game_object.get_master(),
            game_object.get_position(),
            direction,
        );

        game_object.destroy();
    }
}

impl DirectionalShot for VineToss {
    fn get_direction(&self) -> Option<Vector3> {
        self.shot.get_direction()
    }
}

impl Collidable for VineToss {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        self.shot.on_collision_with_enemy(other_object);
    }
}

impl Component for VineToss {
    fn base(&self) -> &ComponentBase {
        Component::base(&self.shot)
    }

    fn start(&self) {
        self.shot.start();
    }

    fn update(&self) {
        self.shot.update();
    }

    component_interfaces!(Collidable, DirectionalShot, ShotTarget);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::magic::sequential_line_spawner::SequentialLineSpawner;
    use crate::game::domain::object::component::test_support::{context_with_parameters, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    fn vine_toss_parameters() -> std::rc::Rc<crate::game::service::game_context::GameContext> {
        context_with_parameters(&[
            ("vine_toss", "vine_count", 3.0),
            ("vine_toss", "vine_spacing", 2.0),
            ("vine_toss", "vine_spawn_interval", 0.5),
        ])
    }

    #[test]
    fn plants_the_first_vine_one_spacing_ahead_and_destroys_the_toss() {
        let context = vine_toss_parameters();
        let toss_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::VineToss,
            Vector3::new(1.0, 0.0, 5.0),
        );
        let toss = VineToss::new(&toss_object);
        toss_object.add_component_immediately(toss.clone());

        toss.set_target(Vector3::new(9.0, 0.0, 5.0));

        assert!(toss_object.is_destroyed());
        let created = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].get_type(), PrefabType::Vine);
        assert_eq!(created[0].get_position(), Vector3::new(3.0, 0.0, 5.0));
        assert_eq!(
            created[0]
                .get_components_to_add_of::<SequentialLineSpawner>()
                .len(),
            1
        );
    }

    #[test]
    fn a_target_on_top_of_the_toss_only_destroys_it() {
        let context = vine_toss_parameters();
        let toss_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::VineToss,
            Vector3::new(1.0, 0.0, 5.0),
        );
        let toss = VineToss::new(&toss_object);

        toss.set_target(Vector3::new(1.0, 0.0, 5.0));

        assert!(
            context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
                .is_empty()
        );
    }
}
