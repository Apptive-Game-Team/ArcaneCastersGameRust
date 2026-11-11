//! Port of `J/game/domain/object/component/magic/CraterSpawner.java`.

use std::cell::Cell;
use std::rc::Rc;

use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

pub struct CraterSpawner {
    base: ComponentBase,
    attack_interval: f32,
    elapsed: Cell<f32>,
}

impl CraterSpawner {
    pub fn new(game_object: &GameObject, attack_interval: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            attack_interval: attack_interval.max(0.05),
            elapsed: Cell::new(0.0),
        })
    }

    fn spawn_ember(&self) {
        let game_object = self.game_object();
        GameObject::new(
            game_object.get_master(),
            PrefabType::CraterEmber,
            game_object.get_position(),
            &self.game_context(),
        );
        projection::create_projection_from_object(
            &self.game_context(),
            &game_object,
            game_object.get_position(),
            "CraterEruption",
            0.5,
        );
    }
}

impl Component for CraterSpawner {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        self.elapsed
            .set(self.elapsed.get() + self.game_context().get_delta_time());
        while self.elapsed.get() >= self.attack_interval {
            self.elapsed.set(self.elapsed.get() - self.attack_interval);
            self.spawn_ember();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    #[test]
    fn spawns_one_ember_per_interval_and_catches_up_after_a_long_frame() {
        let context = context();
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::CraterEmber,
            Vector3::new(2.0, 0.0, 2.0),
        );
        let spawner = CraterSpawner::new(&object, 0.5);

        context.set_delta_time(0.4);
        spawner.update();
        assert_eq!(context.get_game_session_data().game_objects_to_add_len(), 0);

        context.set_delta_time(1.2);
        spawner.update();
        let embers = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(embers.len(), 3);
        assert!(
            embers
                .iter()
                .all(|ember| ember.get_type() == PrefabType::CraterEmber
                    && ember.get_master() == Master::LeftPlayer
                    && ember.get_position() == Vector3::new(2.0, 0.0, 2.0))
        );
    }

    #[test]
    fn the_interval_never_drops_below_one_twentieth_of_a_second() {
        let context = context();
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::CraterEmber,
            Vector3::ZERO,
        );
        let spawner = CraterSpawner::new(&object, 0.0);

        context.set_delta_time(0.1);
        spawner.update();

        assert_eq!(context.get_game_session_data().game_objects_to_add_len(), 2);
    }
}
