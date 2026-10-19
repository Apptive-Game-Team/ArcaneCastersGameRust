//! Port of `J/game/domain/object/component/mob/directive/RallyMoveDirective.java`.

use std::rc::Rc;

use super::movement_directive::MovementDirective;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::magic::rallying_totem::{
    RallyDirective, RallyDirectiveFactory,
};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;
use crate::game::service::game_context::GameContext;

const PRIORITY: i32 = 100;
const ARRIVAL_DISTANCE: f32 = 0.8;

pub struct RallyMoveDirective {
    base: ComponentBase,
    rally_target: Option<GameObjectRef>,
    combat_range: f32,
}

impl RallyMoveDirective {
    pub fn new(
        game_object: &GameObject,
        rally_target: Option<GameObjectRef>,
        combat_range: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            rally_target,
            combat_range,
        })
    }

    fn live_rally_target(&self) -> Option<&GameObjectRef> {
        self.rally_target
            .as_ref()
            .filter(|target| target.get_status() != Status::Destroyed)
    }
}

impl RallyMoveDirective {
    /// The `RallyingTotem` hook for `new RallyMoveDirective(target, rallyTarget, combatRange)`.
    pub fn factory() -> RallyDirectiveFactory {
        RallyDirectiveFactory {
            create: |target, rally_target, combat_range| {
                RallyMoveDirective::new(target, Some(rally_target.clone()), combat_range)
            },
        }
    }

    /// Registers [`factory`](Self::factory) on the context unless it is already there.
    /// `BehaviorMob` calls it, so any mob a `RallyingTotem` can rally finds the factory.
    pub fn register_factory(game_context: &GameContext) {
        if game_context.service::<RallyDirectiveFactory>().is_none() {
            game_context.insert_service(Rc::new(Self::factory()));
        }
    }
}

impl RallyDirective for RallyMoveDirective {}

impl Component for RallyMoveDirective {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(MovementDirective, RallyDirective);

    fn update(&self) {
        if self.live_rally_target().is_none() {
            self.game_object().remove_component(self);
        }
    }
}

impl MovementDirective for RallyMoveDirective {
    fn priority(&self) -> i32 {
        PRIORITY
    }

    fn get_move_target(&self, _self_object: &GameObject) -> Option<Vector3> {
        self.live_rally_target().map(|target| target.get_position())
    }

    fn get_arrival_distance(&self) -> f32 {
        ARRIVAL_DISTANCE
    }

    fn suppress_combat(&self) -> bool {
        true
    }

    fn allows_combat_target(&self, _self_object: &GameObject, target: &GameObject) -> bool {
        self.live_rally_target().is_some_and(|rally_target| {
            rally_target.get_position().distance(target.get_position()) <= self.combat_range as f64
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    #[test]
    fn allows_combat_only_for_targets_inside_the_rally_totem_range() {
        let context = context();
        let rallied_mob = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockSlime,
            Vector3::ZERO,
        );
        let rallying_totem = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockSlime,
            Vector3::ZERO,
        );
        rallying_totem.set_status(Status::Idle);
        let inside_target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::new(2.0, 0.0, 0.0),
        );
        let outside_target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::new(2.01, 0.0, 0.0),
        );

        let directive = RallyMoveDirective::new(&rallied_mob, Some(rallying_totem), 2.0);

        assert!(directive.allows_combat_target(&rallied_mob, &inside_target));
        assert!(!directive.allows_combat_target(&rallied_mob, &outside_target));
    }

    #[test]
    fn disallows_combat_when_the_rally_totem_is_destroyed() {
        let context = context();
        let rallied_mob = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockSlime,
            Vector3::ZERO,
        );
        let rallying_totem = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockSlime,
            Vector3::ZERO,
        );
        rallying_totem.set_status(Status::Destroyed);
        let target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::ZERO,
        );

        let directive = RallyMoveDirective::new(&rallied_mob, Some(rallying_totem), 2.0);

        assert!(!directive.allows_combat_target(&rallied_mob, &target));
    }
}
