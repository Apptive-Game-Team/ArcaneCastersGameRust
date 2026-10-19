//! Port of `J/game/domain/object/component/magic/RallyingTotem.java`.
//!
//! The totem hands every allied `BehaviorMob` a `RallyMoveDirective`, a class of the mob track.
//! Until that track lands, the totem reaches it through two hooks it defines:
//!
//! - [`RallyDirective`], a marker the mob track lists in `component_interfaces!` of
//!   `RallyMoveDirective`, so the totem can tell whether a mob already has one.
//! - [`RallyDirectiveFactory`], a service the mob track (or the session setup) registers with
//!   `ctx.insert_service(Rc::new(RallyDirectiveFactory { create: .. }))`; `create` is
//!   `RallyMoveDirective::new(target, rally_target, combat_range)`.
//!
//! `BehaviorMob` is stood in for by `StunnableBehavior`, the slice of it the status effects use.

use std::cell::Cell;
use std::rc::Rc;

use crate::game::domain::object::component::component::{Component, ComponentBase, is_instance};
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::item::Item;
use crate::game::domain::object::component::mob_status_hooks::StunnableBehavior;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::{Effect, Master};

/// Marker for `RallyMoveDirective`.
pub trait RallyDirective {}

/// `new RallyMoveDirective(target, rallyTarget, combatRange)`.
pub struct RallyDirectiveFactory {
    pub create: fn(&GameObjectRef, &GameObjectRef, f32) -> Rc<dyn Component>,
}

pub struct RallyingTotem {
    base: ComponentBase,
    duration: f32,
    buff_radius: f32,
    buff_duration: f32,
    rally_combat_range: f32,
    elapsed_time: Cell<f32>,
}

impl RallyingTotem {
    pub fn new(
        game_object: &GameObject,
        duration: f32,
        buff_radius: f32,
        buff_duration: f32,
        rally_combat_range: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            duration,
            buff_radius,
            buff_duration,
            rally_combat_range,
            elapsed_time: Cell::new(0.0),
        })
    }

    fn can_rally(&self, target: &GameObjectRef) -> bool {
        let game_object = self.game_object();
        if Rc::ptr_eq(target, &game_object) {
            return false;
        }
        if game_object.get_master() == Master::None {
            return false;
        }
        if target.get_master() != game_object.get_master() {
            return false;
        }
        if let Some(item) = game_object.get_component::<Item>() {
            if item
                .get_parent()
                .is_some_and(|parent| Rc::ptr_eq(&parent, target))
            {
                return false;
            }
        }
        target.has_component::<dyn StunnableBehavior>()
    }

    fn apply_rally(&self, target: &GameObjectRef) {
        if target.has_component::<dyn RallyDirective>() {
            return;
        }
        let pending = target
            .get_components_to_add()
            .iter()
            .any(|component| is_instance::<dyn RallyDirective>(component.as_ref()));
        if !pending {
            let factory = self
                .game_context()
                .service::<RallyDirectiveFactory>()
                .expect("RallyDirectiveFactory service is not registered");
            target.add_component((factory.create)(
                target,
                &self.game_object(),
                self.rally_combat_range,
            ));
        }
    }

    fn can_inspire(&self, target: &GameObjectRef) -> bool {
        let game_object = self.game_object();
        if Rc::ptr_eq(target, &game_object) {
            return false;
        }
        if game_object.get_master() == Master::None {
            return false;
        }
        if target.get_master() != game_object.get_master() {
            return false;
        }
        target.has_component::<dyn EffectReceiver>()
    }
}

impl Component for RallyingTotem {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let context = self.game_context();
        self.elapsed_time
            .set(self.elapsed_time.get() + context.get_delta_time());
        let game_object = self.game_object();
        if self.elapsed_time.get() >= self.duration {
            game_object.destroy();
            return;
        }

        for target in context.get_game_session_data().game_objects_snapshot() {
            if self.can_rally(&target) {
                self.apply_rally(&target);
            }
        }
        for target in context.overlap_sphere_all_of(&game_object, self.buff_radius) {
            if self.can_inspire(&target) {
                if let Some(receiver) = target.get_component::<dyn EffectReceiver>() {
                    receiver.on_receive_duration(Effect::Inspired, self.buff_duration);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component_interfaces;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, TestBehavior, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;

    struct TestDirective {
        base: ComponentBase,
    }

    impl RallyDirective for TestDirective {}

    impl Component for TestDirective {
        fn base(&self) -> &ComponentBase {
            &self.base
        }

        component_interfaces!(RallyDirective);
    }

    fn create_directive(
        target: &GameObjectRef,
        _rally_target: &GameObjectRef,
        _range: f32,
    ) -> Rc<dyn Component> {
        Rc::new(TestDirective {
            base: ComponentBase::new(target),
        })
    }

    #[test]
    fn rallies_each_allied_behavior_mob_once_and_inspires_allied_receivers_in_range() {
        let context = context();
        context.set_delta_time(0.1);
        context.insert_service(Rc::new(RallyDirectiveFactory {
            create: create_directive,
        }));
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let totem_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RallyingTotem,
            Vector3::ZERO,
        );
        let totem = RallyingTotem::new(&totem_object, 5.0, 3.0, 2.0, 4.0);
        let ally = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        ally.add_component_immediately(TestBehavior::new(&ally));
        ally.add_component_immediately(CommonEffectReceiver::new(&ally));
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        enemy.add_component_immediately(TestBehavior::new(&enemy));
        for object in [&ally, &enemy] {
            context
                .get_game_session_data()
                .push_game_object(object.clone());
        }
        physics
            .objects
            .borrow_mut()
            .extend([ally.clone(), enemy.clone()]);

        totem.update();
        totem.update();

        assert_eq!(
            ally.get_components_to_add_of::<dyn RallyDirective>().len(),
            1
        );
        assert!(enemy.get_components_to_add().is_empty());
    }

    #[test]
    fn disappears_when_its_duration_is_over() {
        let context = context();
        context.set_delta_time(1.0);
        let totem_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RallyingTotem,
            Vector3::ZERO,
        );
        let totem = RallyingTotem::new(&totem_object, 2.0, 3.0, 2.0, 4.0);

        totem.update();
        assert!(!totem_object.is_destroyed());
        totem.update();

        assert!(totem_object.is_destroyed());
    }
}
