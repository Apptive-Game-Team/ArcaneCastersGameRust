//! Port of `J/game/domain/object/component/magic/RallyingTotem.java`.
//!
//! The totem falls from the sky at `fall_speed` and counts `duration` only after it lands. Once
//! on the ground it pulls allied mobs within `detection_range` toward it and inspires allies
//! inside `zone_radius`, the rally zone.
//!
//! The totem hands every allied `BehaviorMob` a `RallyMoveDirective`, a class of the mob track.
//! Until that track lands, the totem reaches it through two hooks it defines:
//!
//! - [`RallyDirective`], a marker the mob track lists in `component_interfaces!` of
//!   `RallyMoveDirective`, so the totem can tell whether a mob already has one.
//! - [`RallyDirectiveFactory`], a service the mob track (or the session setup) registers with
//!   `ctx.insert_service(Rc::new(RallyDirectiveFactory { create: .. }))`; `create` is
//!   `RallyMoveDirective::new(target, rally_target, zone_radius)`.
//!
//! `BehaviorMob` is stood in for by `StunnableBehavior`, the slice of it the status effects use.

use std::cell::Cell;
use std::rc::Rc;

use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase, is_instance};
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob_status_hooks::StunnableBehavior;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::frame::gauge_category::GaugeCategory;
use crate::game::dto::frame::gauge_dto::GaugeDto;
use crate::game::dto::{Effect, Master};

/// Marker for `RallyMoveDirective`.
pub trait RallyDirective {}

/// `new RallyMoveDirective(target, rallyTarget, zoneRadius)`.
pub struct RallyDirectiveFactory {
    pub create: fn(&GameObjectRef, &GameObjectRef, f32) -> Rc<dyn Component>,
}

pub struct RallyingTotem {
    base: ComponentBase,
    fall_speed: f32,
    duration: f32,
    zone_radius: f32,
    detection_range: f32,
    buff_duration: f32,
    elapsed_time: Cell<f32>,
    landed: Cell<bool>,
}

impl RallyingTotem {
    pub fn new(
        game_object: &GameObject,
        fall_speed: f32,
        duration: f32,
        zone_radius: f32,
        detection_range: f32,
        buff_duration: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            fall_speed,
            duration,
            zone_radius,
            detection_range,
            buff_duration,
            elapsed_time: Cell::new(0.0),
            landed: Cell::new(false),
        })
    }

    pub fn zone_radius(&self) -> f32 {
        self.zone_radius
    }

    fn fall(&self) {
        let game_object = self.game_object();
        let delta_time = self.game_context().get_delta_time();
        game_object.set_position(game_object.get_position().plus_xyz(
            0.0,
            -self.fall_speed * delta_time,
            0.0,
        ));
        if game_object.get_position().get_y() < 0.0 {
            game_object.set_position(game_object.get_position().grounded());
            self.landed.set(true);
        }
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
        if !target.has_component::<dyn StunnableBehavior>() {
            return false;
        }
        game_object
            .get_position()
            .grounded()
            .distance(target.get_position().grounded())
            <= self.detection_range as f64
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
                self.zone_radius,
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

impl GaugeComponent for RallyingTotem {
    fn get_gauge(&self) -> GaugeDto {
        GaugeDto {
            value: 0f32.max(self.duration - self.elapsed_time.get()),
            max_value: self.duration,
            category: GaugeCategory::Ttl,
        }
    }
}

impl Component for RallyingTotem {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    component_interfaces!(GaugeComponent);

    fn update(&self) {
        if !self.landed.get() {
            self.fall();
            return;
        }

        let context = self.game_context();
        self.elapsed_time
            .set(self.elapsed_time.get() + context.get_delta_time());
        let game_object = self.game_object();
        if self.elapsed_time.get() >= self.duration {
            game_object.destroy();
            return;
        }
        // A totem lying on the ground changes neither position nor status, so nothing else
        // sends an update for it and its TTL gauge would never move on the client.
        game_object.apply_update();

        for target in context.get_game_session_data().game_objects_snapshot() {
            if self.can_rally(&target) {
                self.apply_rally(&target);
            }
        }
        for target in context.overlap_sphere_all_of(&game_object, self.zone_radius) {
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
    use std::cell::RefCell;

    use super::*;
    use crate::game::domain::object::component::physic::collidable::Collidable;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, TestBehavior, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::service::game_context::GameContext;

    // J/.../component/magic/RallyingTotemTest.java
    const FALL_SPEED: f32 = 5.0;
    const DURATION: f32 = 10.0;
    const ZONE_RADIUS: f32 = 3.0;
    const DETECTION_RANGE: f32 = 8.0;
    const BUFF_DURATION: f32 = 2.0;
    const TICK: f32 = 0.5;
    const DROP_HEIGHT: f32 = 4.0;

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

    /// An `EffectReceiver` that records what it receives.
    struct RecordingReceiver {
        base: ComponentBase,
        received: RefCell<Vec<(Effect, f32)>>,
    }

    impl Collidable for RecordingReceiver {
        fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
    }

    impl EffectReceiver for RecordingReceiver {
        fn on_receive(&self, effect: Effect) {
            self.received.borrow_mut().push((effect, 0.0));
        }

        fn on_receive_duration(&self, effect: Effect, duration: f32) {
            self.received.borrow_mut().push((effect, duration));
        }

        fn on_receive_directional(&self, effect: Effect, _direction: Vector3, _prox: f32) {
            self.on_receive(effect);
        }
    }

    impl Component for RecordingReceiver {
        fn base(&self) -> &ComponentBase {
            &self.base
        }

        component_interfaces!(EffectReceiver);
    }

    struct Fixture {
        context: Rc<GameContext>,
        physics: Rc<FixedPhysics>,
        totem: GameObjectRef,
        rallying_totem: Rc<RallyingTotem>,
    }

    fn set_up() -> Fixture {
        let context = context();
        context.set_delta_time(TICK);
        context.insert_service(Rc::new(RallyDirectiveFactory {
            create: create_directive,
        }));
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let totem = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RallyingTotem,
            Vector3::new(0.0, DROP_HEIGHT, 0.0),
        );
        let rallying_totem = RallyingTotem::new(
            &totem,
            FALL_SPEED,
            DURATION,
            ZONE_RADIUS,
            DETECTION_RANGE,
            BUFF_DURATION,
        );
        Fixture {
            context,
            physics,
            totem,
            rallying_totem,
        }
    }

    impl Fixture {
        fn allied_mob_at(&self, x: f32) -> GameObjectRef {
            let mob = detached(
                &self.context,
                Master::LeftPlayer,
                PrefabType::FireSlime,
                Vector3::new(x, 0.0, 0.0),
            );
            mob.add_component_immediately(TestBehavior::new(&mob));
            self.context
                .get_game_session_data()
                .push_game_object(mob.clone());
            mob
        }

        fn allied_receiver_in_zone(&self) -> (GameObjectRef, Rc<RecordingReceiver>) {
            let ally = detached(
                &self.context,
                Master::LeftPlayer,
                PrefabType::FireSlime,
                Vector3::RIGHT,
            );
            let receiver = Rc::new(RecordingReceiver {
                base: ComponentBase::new(&ally),
                received: RefCell::new(Vec::new()),
            });
            ally.add_component_immediately(receiver.clone());
            self.physics.objects.borrow_mut().push(ally.clone());
            (ally, receiver)
        }
    }

    fn rallied(mob: &GameObject) -> bool {
        !mob.get_components_to_add_of::<dyn RallyDirective>()
            .is_empty()
    }

    #[test]
    fn rallys_nobody_and_buffs_nobody_while_falling() {
        let fixture = set_up();
        let mob = fixture.allied_mob_at(1.0);
        let (_ally, receiver) = fixture.allied_receiver_in_zone();

        fixture.rallying_totem.update();

        assert_eq!(
            fixture.totem.get_position().get_y(),
            DROP_HEIGHT - FALL_SPEED * TICK
        );
        assert!(mob.get_components_to_add().is_empty());
        assert!(receiver.received.borrow().is_empty());
    }

    #[test]
    fn landing_snaps_to_ground_and_starts_rallying_on_the_next_tick() {
        let fixture = set_up();
        let mob = fixture.allied_mob_at(1.0);
        let (_ally, receiver) = fixture.allied_receiver_in_zone();

        fixture.rallying_totem.update();
        fixture.rallying_totem.update();
        assert_eq!(fixture.totem.get_position().get_y(), 0.0);
        assert!(mob.get_components_to_add().is_empty());

        fixture.rallying_totem.update();
        assert!(rallied(&mob));
        assert_eq!(
            *receiver.received.borrow(),
            vec![(Effect::Inspired, BUFF_DURATION)]
        );
    }

    #[test]
    fn duration_starts_counting_at_landing() {
        let fixture = set_up();
        fixture.rallying_totem.update();
        fixture.rallying_totem.update();
        for _ in 0..(DURATION / TICK) as i32 - 1 {
            fixture.rallying_totem.update();
        }
        assert!(!fixture.totem.is_destroyed());

        fixture.rallying_totem.update();
        assert!(fixture.totem.is_destroyed());
    }

    #[test]
    fn recruits_only_allied_mobs_within_detection_range() {
        let fixture = set_up();
        let near = fixture.allied_mob_at(DETECTION_RANGE);
        let far = fixture.allied_mob_at(DETECTION_RANGE + 0.5);

        fixture.rallying_totem.update();
        fixture.rallying_totem.update();
        fixture.rallying_totem.update();

        assert!(rallied(&near));
        assert!(far.get_components_to_add().is_empty());
    }

    #[test]
    fn does_not_rally_an_enemy_behavior_mob() {
        let fixture = set_up();
        let enemy = detached(
            &fixture.context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        enemy.add_component_immediately(TestBehavior::new(&enemy));
        fixture
            .context
            .get_game_session_data()
            .push_game_object(enemy.clone());

        for _ in 0..3 {
            fixture.rallying_totem.update();
        }

        assert!(enemy.get_components_to_add().is_empty());
    }

    #[test]
    fn reports_the_time_left_after_landing_as_a_ttl_gauge() {
        let fixture = set_up();
        fixture.rallying_totem.update();
        fixture.rallying_totem.update();
        assert_eq!(fixture.rallying_totem.get_gauge().value, DURATION);

        fixture.rallying_totem.update();

        let gauge = fixture.rallying_totem.get_gauge();
        assert_eq!(gauge.value, DURATION - TICK);
        assert_eq!(gauge.max_value, DURATION);
        assert_eq!(gauge.category, GaugeCategory::Ttl);
    }
}
