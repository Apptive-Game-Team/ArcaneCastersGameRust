//! Ports of `BehaviorMobTargetValidityTest`, `MovementDirectiveSelectionTest` and
//! `AerialEngagementTest`. Java mocks `GameContext`; here a real test context stands in, and
//! objects are built detached (not queued, not started) as a mock context gives them.

use std::cell::Cell;
use std::rc::Rc;

use ac_sim::component_interfaces;
use ac_sim::game::config::game_config;
use ac_sim::game::domain::object::component::mob::detector::target_mask::TargetMask;
use ac_sim::game::domain::object::component::mob::directive::movement_directive::MovementDirective;
use ac_sim::game::domain::object::component::mob::pve_shield_component::PveShieldComponent;
use ac_sim::game::domain::object::component::mob::simple::dummy_mob::DummyMob;
use ac_sim::game::domain::object::component::mob::statemachine::attacker::behavior_mob::{
    Behavior, BehaviorMob,
};
use ac_sim::game::domain::object::component::physic::circle_collider::CircleCollider;
use ac_sim::game::domain::object::component::physic::rigid_body::RigidBody;
use ac_sim::game::domain::object::component::{Component, ComponentBase};
use ac_sim::game::domain::object::prefab::PrefabType;
use ac_sim::game::domain::object::{GameObject, GameObjectRef, Vector3};
use ac_sim::game::dto::{Master, Status};
use ac_sim::game::service::game_context::GameContext;

fn always() -> Option<Behavior> {
    Some(Rc::new(|_| true))
}

fn object_in(
    context: &GameContext,
    master: Master,
    prefab_type: PrefabType,
    position: Vector3,
) -> GameObjectRef {
    GameObject::new_detached(master, prefab_type, position, context)
}

mod attack_timing {
    use super::*;

    struct Fixture {
        context: Rc<GameContext>,
        _self_object: GameObjectRef,
        target: GameObjectRef,
        mob: Rc<BehaviorMob>,
        attacks: Rc<Cell<usize>>,
    }

    impl Fixture {
        fn new() -> Self {
            let context = GameContext::for_test();
            context.set_delta_time(0.25);
            let self_object = object_in(
                &context,
                Master::LeftPlayer,
                PrefabType::RockSlime,
                Vector3::ZERO,
            );
            let target = object_in(
                &context,
                Master::RightPlayer,
                PrefabType::RockSlime,
                Vector3::new(0.5, 0.0, 0.0),
            );
            target.set_status(Status::Idle);
            target.add_collider(CircleCollider::new(&target, 0.25, false));
            let attacks = Rc::new(Cell::new(0));
            let counter = attacks.clone();
            let mob = BehaviorMob::new(
                &self_object,
                10,
                1.0,
                TargetMask::Any.bit(),
                1.0,
                1.0,
                Some(Rc::new(move |_| {
                    counter.set(counter.get() + 1);
                    true
                })),
            );
            mob.take_target(target.clone());
            mob.set_attack();
            Self {
                context,
                _self_object: self_object,
                target,
                mob,
                attacks,
            }
        }

        fn tick(&self, count: usize) {
            for _ in 0..count {
                self.mob.update();
            }
        }
    }

    #[test]
    fn first_attack_fires_immediately_and_next_attack_waits_one_interval() {
        let fixture = Fixture::new();
        fixture.tick(1);
        assert_eq!(fixture.attacks.get(), 1);
        fixture.tick(3);
        assert_eq!(fixture.attacks.get(), 1);
        fixture.tick(1);
        assert_eq!(fixture.attacks.get(), 2);
    }

    #[test]
    fn changing_target_does_not_reset_cooldown() {
        let fixture = Fixture::new();
        fixture.tick(1);
        let next_target = object_in(
            &fixture.context,
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::new(0.5, 0.0, 0.0),
        );
        next_target.set_status(Status::Idle);
        next_target.add_collider(CircleCollider::new(&next_target, 0.25, false));
        fixture.mob.take_target(next_target);
        fixture.mob.set_attack();
        fixture.tick(3);
        assert_eq!(fixture.attacks.get(), 1);
        fixture.tick(1);
        assert_eq!(fixture.attacks.get(), 2);
    }

    #[test]
    fn cooldown_continues_while_idle_without_banking_extra_attacks() {
        let fixture = Fixture::new();
        fixture.tick(1);
        fixture.mob.set_idle();
        fixture.tick(8);
        fixture.mob.take_target(fixture.target.clone());
        fixture.mob.set_attack();
        fixture.tick(1);
        assert_eq!(fixture.attacks.get(), 2);
        fixture.tick(1);
        assert_eq!(fixture.attacks.get(), 2);
    }

    #[test]
    fn attack_speed_change_uses_time_already_waited() {
        let fixture = Fixture::new();
        fixture.tick(2);
        fixture
            .mob
            .get_attack_interval()
            .borrow_mut()
            .add_percent(-0.5);
        fixture.tick(1);
        assert_eq!(fixture.attacks.get(), 2);
    }

    #[test]
    fn attack_stops_when_the_current_target_becomes_invincible() {
        let fixture = Fixture::new();
        let shield_up = Rc::new(Cell::new(false));
        let shield_state = shield_up.clone();
        fixture
            .target
            .add_component_immediately(PveShieldComponent::new(
                &fixture.target,
                Rc::new(move || shield_state.get()),
            ));
        fixture.tick(1);
        assert_eq!(fixture.attacks.get(), 1);

        shield_up.set(true);
        fixture.tick(1);
        assert!(fixture.mob.get_target().is_none());
        fixture.tick(8);
        assert_eq!(fixture.attacks.get(), 1);

        shield_up.set(false);
        fixture.mob.take_target(fixture.target.clone());
        fixture.mob.set_attack();
        fixture.tick(1);
        assert_eq!(fixture.attacks.get(), 2);
    }

    #[test]
    fn destroyed_target_cannot_receive_an_immediate_attack() {
        let fixture = Fixture::new();
        fixture.target.destroy();
        fixture.tick(1);
        assert_eq!(fixture.attacks.get(), 0);
    }
}

mod target_validity {
    use super::*;

    /// The mob and its object; the mob holds the object weakly, so the caller keeps both alive.
    fn mob_with_mask(context: &GameContext, target_mask: i32) -> (GameObjectRef, Rc<BehaviorMob>) {
        let this_object = object_in(
            context,
            Master::LeftPlayer,
            PrefabType::RockSlime,
            Vector3::ZERO,
        );
        let mob = BehaviorMob::new(&this_object, 10, 1.0, target_mask, 1.0, 1.0, always());
        (this_object, mob)
    }

    fn target_at(context: &GameContext, y: f32) -> GameObjectRef {
        let target = object_in(
            context,
            Master::RightPlayer,
            PrefabType::RockSlime,
            Vector3::new(0.0, y, 0.0),
        );
        target.set_status(Status::Idle);
        target
    }

    #[test]
    fn air_only_mob_releases_target_after_it_lands() {
        let context = GameContext::for_test();
        let target = target_at(&context, game_config::AERIAL_MOB_INIT_HEIGHT);
        let (_this_object, mob) = mob_with_mask(&context, TargetMask::Air.bit());

        assert!(mob.is_valid_target(Some(&target)));

        target.set_position(Vector3::ZERO);

        assert!(!mob.is_valid_target(Some(&target)));
    }

    #[test]
    fn ground_only_mob_releases_target_after_it_becomes_airborne() {
        let context = GameContext::for_test();
        let target = target_at(&context, 0.0);
        let (_this_object, mob) = mob_with_mask(&context, TargetMask::Ground.bit());

        assert!(mob.is_valid_target(Some(&target)));

        target.set_position(Vector3::new(0.0, game_config::AERIAL_STANDARD_HEIGHT, 0.0));

        assert!(!mob.is_valid_target(Some(&target)));
    }
}

/// Directive selection used to sort the component list every frame and filter afterwards. The
/// scan that replaced it asks `get_move_target` in a different order, so every case here is also
/// checked against the sort-then-filter it replaced, and the two must agree on the winner.
mod directive_selection {
    use super::*;

    struct TestDirective {
        base: ComponentBase,
        priority: i32,
        move_target: Option<Vector3>,
    }

    impl MovementDirective for TestDirective {
        fn priority(&self) -> i32 {
            self.priority
        }

        fn get_move_target(&self, _self_object: &GameObject) -> Option<Vector3> {
            self.move_target
        }

        fn get_arrival_distance(&self) -> f32 {
            0.5
        }

        fn suppress_combat(&self) -> bool {
            true
        }
    }

    impl Component for TestDirective {
        fn base(&self) -> &ComponentBase {
            &self.base
        }

        component_interfaces!(MovementDirective);
    }

    struct Fixture {
        mob_object: GameObjectRef,
        mob: Rc<BehaviorMob>,
        _context: Rc<GameContext>,
    }

    impl Fixture {
        fn new() -> Self {
            let context = GameContext::for_test();
            context.set_delta_time(0.05);
            let mob_object = object_in(
                &context,
                Master::LeftPlayer,
                PrefabType::RockSlime,
                Vector3::ZERO,
            );
            mob_object.set_status(Status::Idle);
            mob_object.add_collider(CircleCollider::new(&mob_object, 0.5, false));
            mob_object.add_component_immediately(RigidBody::new(&mob_object, 1));
            let mob = BehaviorMob::new(
                &mob_object,
                10,
                1.0,
                TargetMask::Any.bit(),
                0.0,
                1.0,
                always(),
            );
            mob_object.add_component_immediately(mob.clone());
            Self {
                mob_object,
                mob,
                _context: context,
            }
        }

        fn add_directive(&self, priority: i32, move_target: Option<Vector3>) -> Rc<TestDirective> {
            let directive = Rc::new(TestDirective {
                base: ComponentBase::new(&self.mob_object),
                priority,
                move_target,
            });
            self.mob_object.add_component_immediately(directive.clone());
            directive
        }

        /// The implementation this replaced, kept as the oracle for the selection rule.
        fn reference_resolve(&self) -> Option<Rc<dyn MovementDirective>> {
            let mut directives = self.mob_object.get_components::<dyn MovementDirective>();
            directives.sort_by_key(|directive| std::cmp::Reverse(directive.priority()));
            directives
                .into_iter()
                .find(|directive| directive.get_move_target(&self.mob_object).is_some())
        }

        fn assert_selects(&self, expected: &Rc<TestDirective>) {
            let expected = Rc::as_ptr(expected) as *const ();
            let resolved = self
                .mob
                .resolve_highest_priority_directive()
                .expect("a directive");
            assert_eq!(Rc::as_ptr(&resolved) as *const (), expected);
            let reference = self.reference_resolve().expect("a directive");
            assert_eq!(Rc::as_ptr(&reference) as *const (), expected);
        }
    }

    fn at(x: f32) -> Option<Vector3> {
        Some(Vector3::new(x, 0.0, 0.0))
    }

    #[test]
    fn no_directives_means_no_directive() {
        let fixture = Fixture::new();

        assert!(fixture.mob.resolve_highest_priority_directive().is_none());
        assert!(fixture.reference_resolve().is_none());
    }

    #[test]
    fn the_only_directive_with_a_target_wins() {
        let fixture = Fixture::new();
        let only = fixture.add_directive(10, at(1.0));

        fixture.assert_selects(&only);
    }

    #[test]
    fn a_tied_priority_goes_to_the_directive_added_first() {
        let fixture = Fixture::new();
        let first = fixture.add_directive(100, at(1.0));
        fixture.add_directive(100, at(2.0));

        fixture.assert_selects(&first);
    }

    #[test]
    fn a_higher_priority_added_later_still_wins() {
        let fixture = Fixture::new();
        fixture.add_directive(10, at(1.0));
        let stronger = fixture.add_directive(100, at(2.0));
        fixture.add_directive(50, at(3.0));

        fixture.assert_selects(&stronger);
    }

    #[test]
    fn a_highest_priority_directive_with_no_target_is_skipped() {
        let fixture = Fixture::new();
        fixture.add_directive(100, None);
        let usable = fixture.add_directive(50, at(1.0));

        fixture.assert_selects(&usable);
    }

    #[test]
    fn a_tie_is_broken_by_the_first_directive_that_actually_has_a_target() {
        let fixture = Fixture::new();
        fixture.add_directive(100, None);
        let usable = fixture.add_directive(100, at(1.0));
        fixture.add_directive(100, at(2.0));

        fixture.assert_selects(&usable);
    }

    #[test]
    fn no_directive_with_a_target_means_no_directive() {
        let fixture = Fixture::new();
        fixture.add_directive(100, None);
        fixture.add_directive(50, None);

        assert!(fixture.mob.resolve_highest_priority_directive().is_none());
        assert!(fixture.reference_resolve().is_none());
    }

    #[test]
    fn selection_only_reads_the_directives_and_leaves_them_unchanged() {
        let fixture = Fixture::new();
        let stale = fixture.add_directive(100, None);
        let usable = fixture.add_directive(50, at(1.0));

        fixture.mob.resolve_highest_priority_directive();
        fixture.mob.resolve_highest_priority_directive();

        // get_move_target is a pure read on every implementation, which is what lets the scan
        // call it in list order instead of priority order.
        assert_eq!(stale.move_target, None);
        assert_eq!(usable.move_target, at(1.0));
        assert_eq!(fixture.mob_object.get_all_components().len(), 4);
    }
}

/// Attack range is a cylinder by default: horizontal edge distance and vertical center distance
/// must each be within the configured range. A mob constructed with `vertical_range_ignored`
/// holds a hover height it only leaves once it commits, so it engages on horizontal distance
/// alone.
mod aerial_engagement {
    use super::*;

    const HOVER_HEIGHT: f32 = game_config::AERIAL_MOB_INIT_HEIGHT;
    const ATTACK_RANGE: f32 = 1.5;

    struct Fixture {
        context: Rc<GameContext>,
        attacked: Rc<Cell<bool>>,
    }

    impl Fixture {
        fn new() -> Self {
            let context = GameContext::for_test();
            context.set_delta_time(0.05);
            Self {
                context,
                attacked: Rc::new(Cell::new(false)),
            }
        }

        fn with_body(
            &self,
            master: Master,
            prefab_type: PrefabType,
            position: Vector3,
            radius: f32,
        ) -> GameObjectRef {
            let object = object_in(&self.context, master, prefab_type, position);
            object.set_status(Status::Idle);
            object.add_collider(CircleCollider::new(&object, radius, false));
            object
        }

        fn hovering_object(&self) -> GameObjectRef {
            let flyer = self.with_body(
                Master::LeftPlayer,
                PrefabType::WindSpirit,
                Vector3::new(0.0, HOVER_HEIGHT, 0.0),
                0.3,
            );
            flyer.add_component_immediately(RigidBody::new(&flyer, 1));
            self.context
                .get_game_session_data()
                .push_game_object(flyer.clone());
            flyer
        }

        fn ground_target(&self) -> GameObjectRef {
            let target =
                self.with_body(Master::RightPlayer, PrefabType::Player, Vector3::ZERO, 1.0);
            target.add_component_immediately(DummyMob::new(&target, 100));
            self.context
                .get_game_session_data()
                .push_game_object(target.clone());
            target
        }

        /// `TestAerialMob`: a mob with no attack interval whose attack only records itself and
        /// whose target is forced up front.
        fn aerial_mob(
            &self,
            game_object: &GameObjectRef,
            forced_target: &GameObjectRef,
            vertical_range_ignored: bool,
        ) -> Rc<BehaviorMob> {
            let attacked = self.attacked.clone();
            let behavior: Behavior = Rc::new(move |_| {
                attacked.set(true);
                true
            });
            let mob = BehaviorMob::new_with_vertical_range(
                game_object,
                10,
                1.0,
                TargetMask::Any.bit(),
                0.0,
                ATTACK_RANGE,
                Some(behavior),
                vertical_range_ignored,
            );
            mob.set_target(Some(forced_target.clone()));
            mob.set_target_radius(
                forced_target
                    .first_circle_radius(false)
                    .expect("forced target has a circle collider"),
            );
            game_object.add_component_immediately(mob.clone());
            mob
        }

        fn run_frames(&self, mob: &BehaviorMob, frames: usize) {
            for _ in 0..frames {
                if self.attacked.get() {
                    break;
                }
                mob.update();
            }
        }
    }

    #[test]
    fn hovering_mob_attacks_a_ground_target_it_is_standing_over() {
        let fixture = Fixture::new();
        let ground_target = fixture.ground_target();
        let flyer = fixture.hovering_object();
        let mob = fixture.aerial_mob(&flyer, &ground_target, true);
        mob.start();

        fixture.run_frames(&mob, 40);

        assert!(
            fixture.attacked.get(),
            "aerial mob hovering directly over its target must engage"
        );
    }

    #[test]
    fn hovering_mob_still_waits_while_the_horizontal_gap_exceeds_range() {
        let fixture = Fixture::new();
        let ground_target = fixture.ground_target();
        let flyer = fixture.hovering_object();
        flyer.set_position(Vector3::new(ATTACK_RANGE + 5.0, HOVER_HEIGHT, 0.0));
        let mob = fixture.aerial_mob(&flyer, &ground_target, true);
        mob.start();

        fixture.run_frames(&mob, 3);

        assert!(
            !fixture.attacked.get(),
            "dropping the vertical term must not widen the horizontal reach"
        );
    }

    #[test]
    fn ground_mob_keeps_the_vertical_term_of_the_range_check() {
        let fixture = Fixture::new();
        let ground_target = fixture.ground_target();
        let walker = fixture.with_body(
            Master::LeftPlayer,
            PrefabType::RockSlime,
            Vector3::new(0.0, HOVER_HEIGHT, 0.0),
            0.5,
        );
        walker.add_component_immediately(RigidBody::new(&walker, 1));
        let mob = fixture.aerial_mob(&walker, &ground_target, false);
        mob.start();

        fixture.run_frames(&mob, 40);

        assert!(
            !fixture.attacked.get(),
            "a mob with no hover keeps the cylindrical check, so the vertical gap blocks it"
        );
    }

    #[test]
    fn ground_mob_keeps_its_existing_engagement_distance() {
        let fixture = Fixture::new();
        let ground_target = fixture.ground_target();
        let walker = fixture.with_body(
            Master::LeftPlayer,
            PrefabType::RockSlime,
            Vector3::new(ATTACK_RANGE + 2.0, 0.0, 0.0),
            0.5,
        );
        walker.add_component_immediately(RigidBody::new(&walker, 1));
        let mob = fixture.aerial_mob(&walker, &ground_target, false);
        mob.start();

        fixture.run_frames(&mob, 3);

        assert!(
            !fixture.attacked.get(),
            "a ground mob still out of range must not attack yet"
        );
    }

    #[test]
    fn dive_progress_completes_instead_of_producing_nan_at_equal_altitude() {
        let fixture = Fixture::new();
        let flyer = fixture.hovering_object();
        let ground_target = fixture.ground_target();
        let mob = fixture.aerial_mob(&flyer, &ground_target, true);

        let same_altitude = mob.dive_progress(Vector3::new(0.0, HOVER_HEIGHT, 0.0), HOVER_HEIGHT);
        let half_way_down = mob.dive_progress(Vector3::new(0.0, HOVER_HEIGHT * 2.0, 0.0), 0.0);

        assert!(!same_altitude.is_nan());
        assert_eq!(same_altitude, 1.0);
        assert_eq!(half_way_down, 0.5);
    }
}
