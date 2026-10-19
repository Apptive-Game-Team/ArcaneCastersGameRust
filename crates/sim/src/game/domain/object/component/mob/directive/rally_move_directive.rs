//! Port of `J/game/domain/object/component/mob/directive/RallyMoveDirective.java`.

use std::rc::Rc;

use super::movement_directive::MovementDirective;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::magic::rallying_totem::{
    RallyDirective, RallyDirectiveFactory,
};
use crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::AsBehaviorMob;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;
use crate::game::service::game_context::GameContext;
use crate::game::util::combat_range;

const PRIORITY: i32 = 100;

pub struct RallyMoveDirective {
    base: ComponentBase,
    rally_target: Option<GameObjectRef>,
    zone_radius: f32,
}

impl RallyMoveDirective {
    pub fn new(
        game_object: &GameObject,
        rally_target: Option<GameObjectRef>,
        zone_radius: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            rally_target,
            zone_radius,
        })
    }

    fn live_rally_target(&self) -> Option<&GameObjectRef> {
        self.rally_target
            .as_ref()
            .filter(|target| target.get_status() != Status::Destroyed)
    }
}

impl RallyMoveDirective {
    /// The `RallyingTotem` hook for `new RallyMoveDirective(target, rallyTarget, zoneRadius)`.
    pub fn factory() -> RallyDirectiveFactory {
        RallyDirectiveFactory {
            create: |target, rally_target, zone_radius| {
                RallyMoveDirective::new(target, Some(rally_target.clone()), zone_radius)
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
        self.zone_radius
    }

    fn suppress_combat(&self) -> bool {
        true
    }

    fn allows_combat_target(&self, self_object: &GameObject, target: &GameObject) -> bool {
        let Some(rally_target) = self.live_rally_target() else {
            return false;
        };

        let Some(mob) = self_object.get_component::<dyn AsBehaviorMob>() else {
            return false;
        };

        let target_distance_from_totem = rally_target
            .get_position()
            .grounded()
            .distance(target.get_position().grounded());
        let reach_from_zone_edge = self.zone_radius
            + combat_range::reach_from(self_object, mob.as_behavior_mob().get_attack_range());
        target_distance_from_totem - combat_range::radius_of(target) as f64
            <= reach_from_zone_edge as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::mob::statemachine::attacker::melee_attack_mob::MeleeAttackMob;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;

    // J/.../mob/directive/RallyMoveDirectiveTest.java
    const ZONE_RADIUS: f32 = 3.0;
    const MELEE_RANGE: f32 = 0.5;
    const RANGED_RANGE: f32 = 5.0;

    fn totem(context: &GameContext) -> GameObjectRef {
        let rallying_totem = detached(
            context,
            Master::LeftPlayer,
            PrefabType::RallyingTotem,
            Vector3::ZERO,
        );
        rallying_totem.set_status(Status::Idle);
        rallying_totem
    }

    fn mob_with_attack_range(context: &GameContext, attack_range: f32) -> GameObjectRef {
        let mob = detached(
            context,
            Master::LeftPlayer,
            PrefabType::RockSlime,
            Vector3::ZERO,
        );
        let behavior_mob = MeleeAttackMob::new(&mob, 100, 1.0, 1, 1, 1.0);
        behavior_mob
            .as_behavior_mob()
            .set_attack_range(attack_range);
        mob.add_component_immediately(behavior_mob);
        mob
    }

    fn target_at(context: &GameContext, x: f32, radius: f32) -> GameObjectRef {
        let target = detached(
            context,
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::new(x, 0.0, 0.0),
        );
        if radius > 0.0 {
            target.add_collider(CircleCollider::new(&target, radius, false));
        }
        target
    }

    #[test]
    fn arrival_distance_is_the_zone_radius() {
        let context = context();
        let mob = mob_with_attack_range(&context, MELEE_RANGE);
        let directive = RallyMoveDirective::new(&mob, Some(totem(&context)), ZONE_RADIUS);

        assert_eq!(directive.get_arrival_distance(), ZONE_RADIUS);
    }

    #[test]
    fn melee_mob_fights_only_targets_it_reaches_from_the_zone_edge() {
        let context = context();
        let melee = mob_with_attack_range(&context, MELEE_RANGE);
        let directive = RallyMoveDirective::new(&melee, Some(totem(&context)), ZONE_RADIUS);

        assert!(
            directive
                .allows_combat_target(&melee, &target_at(&context, ZONE_RADIUS + MELEE_RANGE, 0.0))
        );
        assert!(!directive.allows_combat_target(
            &melee,
            &target_at(&context, ZONE_RADIUS + MELEE_RANGE + 0.01, 0.0)
        ));
    }

    #[test]
    fn ranged_mob_fights_the_same_target_that_a_melee_mob_is_refused() {
        let context = context();
        let melee = mob_with_attack_range(&context, MELEE_RANGE);
        let ranged = mob_with_attack_range(&context, RANGED_RANGE);
        let target = target_at(&context, ZONE_RADIUS + MELEE_RANGE + 1.0, 0.0);
        let directive = RallyMoveDirective::new(&melee, Some(totem(&context)), ZONE_RADIUS);

        assert!(!directive.allows_combat_target(&melee, &target));
        assert!(directive.allows_combat_target(&ranged, &target));
    }

    #[test]
    fn target_radius_extends_what_the_mob_can_hit_from_the_zone() {
        let context = context();
        let melee = mob_with_attack_range(&context, MELEE_RANGE);
        let directive = RallyMoveDirective::new(&melee, Some(totem(&context)), ZONE_RADIUS);

        assert!(directive.allows_combat_target(
            &melee,
            &target_at(&context, ZONE_RADIUS + MELEE_RANGE + 0.8, 1.0)
        ));
    }

    #[test]
    fn disallows_combat_when_the_rally_totem_is_destroyed() {
        let context = context();
        let mob = mob_with_attack_range(&context, RANGED_RANGE);
        let rallying_totem = totem(&context);
        rallying_totem.set_status(Status::Destroyed);

        let directive = RallyMoveDirective::new(&mob, Some(rallying_totem), ZONE_RADIUS);

        assert!(!directive.allows_combat_target(&mob, &target_at(&context, 0.0, 0.0)));
    }
}
