//! Port of `J/game/domain/object/component/mob/pathfinder/FlowFieldNavigation.java` (stub, pending).

use std::rc::Rc;

use super::path_finder::PathFinder;
use super::simple_path_finder::SimplePathFinder;
use crate::game::domain::object::vector3::Vector3;
use crate::game::service::game_context::GameContext;

pub struct FlowFieldNavigation {
    straight_line: SimplePathFinder,
}

impl FlowFieldNavigation {
    /// `gameContext.getNavigation()`: the session's navigation, created on first use and kept as
    /// a context service, one per session as Java keeps it as a context field.
    pub fn of(game_context: &GameContext) -> Rc<FlowFieldNavigation> {
        if let Some(navigation) = game_context.service::<FlowFieldNavigation>() {
            return navigation;
        }
        let navigation = Rc::new(FlowFieldNavigation {
            straight_line: SimplePathFinder,
        });
        game_context.insert_service(navigation.clone());
        navigation
    }
}

impl PathFinder for FlowFieldNavigation {
    fn find_path(&self, start_position: Vector3, end_position: Vector3) -> Vec<Vector3> {
        self.straight_line.find_path(start_position, end_position)
    }
}
