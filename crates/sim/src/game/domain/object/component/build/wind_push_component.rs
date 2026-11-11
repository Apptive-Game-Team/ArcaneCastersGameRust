//! Port of `J/game/domain/object/component/build/WindPushComponent.java`.

use std::cell::Cell;
use std::rc::Rc;

use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::physic::timed_mass_push::TimedMassPush;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

const PUSH_INTERVAL: f32 = 0.5;

pub struct WindPushComponent {
    base: ComponentBase,
    push_force: f32,
    box_size: Vector3,
    push_timer: Cell<f32>,
}

impl WindPushComponent {
    // boxSize.y (push_range_y) stays at 1, well under AERIAL_STANDARD_HEIGHT (2): the box's y
    // range is [0, boxSize.y], so it only ever reaches ground mobs (y=0). Aerial mobs hover at
    // AERIAL_MOB_INIT_HEIGHT (3) via ZPhysics and are never inside that range. Raising
    // push_range_y towards or past AERIAL_STANDARD_HEIGHT would start pulling aerial mobs in.
    pub fn new(game_object: &GameObject, push_force: f32, box_size: Vector3) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            push_force,
            box_size,
            push_timer: Cell::new(0.0),
        })
    }

    fn direction(&self) -> Vector3 {
        if self.game_object().get_master() == Master::LeftPlayer {
            Vector3::RIGHT
        } else {
            Vector3::LEFT
        }
    }

    // Shared by start()'s gizmo and update()'s overlap check so they can never drift apart:
    // the box sits ground-up (y in [0, boxSize.getY()]) and extends forward from the totem.
    fn center_offset(&self, direction: Vector3) -> Vector3 {
        direction
            .multiply(self.box_size.get_x() / 2.0)
            .with_y(self.box_size.get_y() / 2.0)
    }
}

impl Component for WindPushComponent {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object().draw_box(
            self.center_offset(self.direction()),
            self.box_size,
            GizmoCategory::AreaOfEffect,
        );
    }

    fn update(&self) {
        let game_object = self.game_object();
        let context = self.game_context();
        self.push_timer
            .set(self.push_timer.get() - context.get_delta_time());
        if self.push_timer.get() > 0.0 {
            return;
        }
        self.push_timer.set(PUSH_INTERVAL);

        let master = game_object.get_master();
        if master == Master::None {
            return;
        }

        let direction = self.direction();
        let center = game_object
            .get_position()
            .grounded()
            .plus(self.center_offset(direction));
        projection::create_projection_from_object(
            &context,
            &game_object,
            center,
            "WindTotemPulse",
            PUSH_INTERVAL,
        );
        let targets = context.get_physics().overlap_box_all(center, self.box_size);
        for target in targets {
            if Rc::ptr_eq(&target, &game_object) {
                continue;
            }
            if target.is_destroyed() || target.get_master() == master {
                continue;
            }
            if !target.has_component::<dyn Mob>() {
                continue;
            }
            // Keep the push alive through the tick in which the next 0.5-second refresh occurs.
            let push_duration = PUSH_INTERVAL + context.get_delta_time();
            TimedMassPush::apply(
                Some(&target),
                Some(&game_object),
                Some(direction),
                self.push_force,
                push_duration,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, TestMob, context, detached,
    };
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::service::game_context::GameContext;

    // J/.../component/build/WindPushComponentTest.java
    fn pushable_mob(context: &GameContext, master: Master) -> GameObjectRef {
        let target = detached(context, master, PrefabType::DragonFlame, Vector3::ZERO);
        target.add_component_immediately(TestMob::new(&target, 10, 1.0));
        target.add_component_immediately(RigidBody::new(&target, 1));
        target
    }

    #[test]
    fn applies_push_every_half_second_to_enemies_only() {
        let context = context();
        context.set_delta_time(0.25);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let totem = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let enemy = pushable_mob(&context, Master::RightPlayer);
        let ally = pushable_mob(&context, Master::LeftPlayer);
        physics
            .objects
            .borrow_mut()
            .extend([enemy.clone(), ally.clone()]);

        let wind_push = WindPushComponent::new(&totem, 10.0, Vector3::new(6.0, 1.0, 3.0));
        wind_push.update();
        wind_push.update();
        wind_push.update();

        // pushes at t=0 and t=0.5: the same push is refreshed, so one pending component is added
        // per push call and the second call refreshes the first
        assert_eq!(enemy.get_components_to_add_of::<TimedMassPush>().len(), 1);
        assert_eq!(physics.box_queries.borrow().len(), 2);
        assert!(ally.get_components_to_add().is_empty());
    }

    #[test]
    fn push_box_covers_ground_range_on_x_and_z_without_swapping_axes() {
        let context = context();
        context.set_delta_time(0.25);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let totem = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::new(4.0, 0.0, 5.0),
        );

        // push_range_x=6 (X), push_range_y=1 (Y, height), push_range_z=3 (Z, ground depth) ->
        // a 6-wide, 3-deep ground box, not 6 x 1.
        let wind_push = WindPushComponent::new(&totem, 10.0, Vector3::new(6.0, 1.0, 3.0));
        wind_push.update();

        let queries = physics.box_queries.borrow();
        assert_eq!(queries.len(), 1);
        let (center, size) = queries[0];
        assert_eq!(size.get_x(), 6.0);
        assert_eq!(size.get_y(), 1.0);
        assert_eq!(size.get_z(), 3.0);
        // LeftPlayer's totem pushes towards +X (RIGHT); the box sits ground-up, so its center
        // y is half the box height rather than the totem's own y.
        assert_eq!(center.get_x(), 4.0 + 6.0 / 2.0);
        assert_eq!(center.get_y(), 1.0 / 2.0);
        assert_eq!(center.get_z(), 5.0);
    }
}
