//! Port of `J/game/domain/object/component/magic/GrassSpread.java`.
//!
//! Spreads `PrefabType::LeafField` around the building it rides on, one field per
//! `attack_interval`, into a fixed table of `ring_count * quantity_per_ring` slots. Slots fill
//! innermost ring first, then in slot order within a ring; a field destroyed at any slot frees
//! exactly that slot, so the next spread refills it instead of moving outward. Each position is
//! picked with `VineWorldGrowth.spawnRing()`'s `cos/sin(angle) * radius` polar placement.
//!
//! A leaf field carries its own `TimedSelfDestroyer(leaf_field.duration)`, 3 seconds, from
//! `AbstractFieldPrefabInitializer`. While this building is alive, [`update`](Component::update)
//! calls `TimedSelfDestroyer::freeze` on every planted field's timer, every tick, so none of them
//! expire on their own and the carpet only shrinks when a field is destroyed some other way (e.g.
//! burned). Once this building is destroyed, `ComponentUpdateSystem` stops calling this class's
//! `update()`: the `freeze()` calls stop and each surviving field's own 3-second timer resumes from
//! wherever it had reached. No cleanup happens here for that; the wilting is the absence of
//! freezing.
//!
//! The timer for these two events is cached at plant time rather than looked up every tick,
//! because `GameObject.getComponent()` scans the component list and freezing runs on up to
//! `ring_count * quantity_per_ring` fields every tick. `GameObject`'s constructor calls
//! `gameContext.createGameObject()`, which runs `gameObject.start()` synchronously, so the planted
//! field's `TimedSelfDestroyer` already exists by the time the constructor returns; if a field
//! somehow has none, the cached reference is `None` and is simply not frozen.
//!
//! `LeafFieldEffectReceiver` destroys a leaf field on `Effect.Burn` and leaves a `fire_field`
//! (3-second duration) at the same spot. `attack_interval` is 1 second, so refilling that slot
//! before the fire field burns out would plant a new leaf field inside it, which burns immediately
//! and drops another fire field: a self-sustaining loop that renews a 3-second fire field every
//! second and also damages this building's own side, since the fire field belongs to
//! `Master.None`. `spread_one` avoids this by testing the candidate position with
//! `overlap_sphere_all(position, leaf_field_radius)` before planting: a position covered by
//! anything with an `EffectProvider` supplying `Effect.Burn` is skipped for this tick, and the slot
//! is retried on the next spread once the fire field there has expired.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Effect;

struct Slot {
    field: GameObjectRef,
    self_destroyer: Option<Rc<TimedSelfDestroyer>>,
}

pub struct GrassSpread {
    base: ComponentBase,
    attack_interval: f32,
    radius: f32,
    leaf_field_radius: f32,
    quantity_per_ring: i32,
    ring_count: i32,
    slots: RefCell<Vec<Option<Slot>>>,
    elapsed: Cell<f32>,
}

impl GrassSpread {
    // Matches the spacing VineWorldGrowth already uses between its inner and outer vine rings
    // (4f - 2.25f = 1.75f), so a grass generator's rings sit at roughly the same density as
    // ground effects players already see from other buildings.
    const RING_SPACING: f32 = 1.75;

    pub fn new(
        game_object: &GameObject,
        attack_interval: f32,
        radius: f32,
        quantity_per_ring: i32,
        leaf_field_radius: f32,
    ) -> Rc<Self> {
        let radius = radius.max(0.0);
        let quantity_per_ring = quantity_per_ring.max(1);
        let ring_count = 1.max(((radius / Self::RING_SPACING) as f64).ceil() as i32);
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            attack_interval: attack_interval.max(0.05),
            radius,
            leaf_field_radius: leaf_field_radius.max(0.0),
            quantity_per_ring,
            ring_count,
            slots: RefCell::new((0..ring_count * quantity_per_ring).map(|_| None).collect()),
            elapsed: Cell::new(0.0),
        })
    }

    fn spread_one(&self) {
        let slot_count = self.slots.borrow().len();
        for index in 0..slot_count {
            if self.slots.borrow()[index].is_some() {
                continue;
            }
            let position = self.position_for_slot(index as i32);
            if self.is_burning(position) {
                continue;
            }
            let game_object = self.game_object();
            let field = GameObject::new(
                game_object.get_master(),
                PrefabType::LeafField,
                position,
                &self.game_context(),
            );
            let self_destroyer = field.get_component::<TimedSelfDestroyer>();
            self.slots.borrow_mut()[index] = Some(Slot {
                field,
                self_destroyer,
            });
            projection::create_projection_from_object(
                &self.game_context(),
                &game_object,
                position,
                "GrassGeneratorBloom",
                0.5,
            );
            return;
        }
    }

    fn position_for_slot(&self, index: i32) -> Vector3 {
        let ring_index = index / self.quantity_per_ring;
        let slot_index = index % self.quantity_per_ring;
        let ring_radius = if ring_index == self.ring_count - 1 {
            self.radius
        } else {
            Self::RING_SPACING * (ring_index + 1) as f32
        };
        let angle_offset = if ring_index % 2 == 0 {
            0.0
        } else {
            std::f32::consts::PI / self.quantity_per_ring as f32
        };
        let angle = angle_offset as f64
            + std::f64::consts::PI * 2.0 * slot_index as f64 / self.quantity_per_ring as f64;
        let center = self.game_object().get_position();
        center.plus_xyz(
            angle.cos() as f32 * ring_radius,
            0.0,
            angle.sin() as f32 * ring_radius,
        )
    }

    fn is_burning(&self, position: Vector3) -> bool {
        self.game_context()
            .overlap_sphere_all(position, self.leaf_field_radius)
            .iter()
            .any(|object| Self::supplies_burn(object))
    }

    fn supplies_burn(object: &GameObject) -> bool {
        object
            .get_components::<EffectProvider>()
            .iter()
            .any(|provider| provider.get_effect() == Effect::Burn)
    }
}

impl Component for GrassSpread {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        if self.game_object().is_destroyed() {
            return;
        }
        let self_destroyers: Vec<Rc<TimedSelfDestroyer>> = {
            let mut slots = self.slots.borrow_mut();
            for slot in slots.iter_mut() {
                if slot.as_ref().is_some_and(|slot| slot.field.is_destroyed()) {
                    *slot = None;
                }
            }
            slots
                .iter()
                .flatten()
                .filter_map(|slot| slot.self_destroyer.clone())
                .collect()
        };
        for self_destroyer in self_destroyers {
            self_destroyer.freeze();
        }

        self.elapsed
            .set(self.elapsed.get() + self.game_context().get_delta_time());
        while self.elapsed.get() >= self.attack_interval {
            self.elapsed.set(self.elapsed.get() - self.attack_interval);
            self.spread_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;
    use crate::game::util::physics::Physics;

    // J/.../component/magic/GrassSpreadTest.java
    const ATTACK_INTERVAL_SEC: f32 = 2.0;
    const RADIUS: f32 = 5.0;
    const QUANTITY_PER_RING: i32 = 4;
    const TICK_DELTA_SEC: f32 = 0.5;
    const LEAF_FIELD_RADIUS: f32 = 0.5;
    // leaf_field.duration, mirrored here so the freeze tests can drive a real TimedSelfDestroyer.
    const LEAF_FIELD_DURATION_SEC: f32 = 3.0;
    // Mirrors GrassSpread's private RING_SPACING so this test can compute the exact position of a
    // given (ring, slot) independently, without duplicating GrassSpread's internals.
    const RING_SPACING: f32 = 1.75;

    fn building_at(context: &GameContext, position: Vector3) -> GameObjectRef {
        detached(
            context,
            Master::LeftPlayer,
            PrefabType::GrassGenerator,
            position,
        )
    }

    fn spread(building: &GameObject, radius: f32) -> Rc<GrassSpread> {
        GrassSpread::new(
            building,
            ATTACK_INTERVAL_SEC,
            radius,
            QUANTITY_PER_RING,
            LEAF_FIELD_RADIUS,
        )
    }

    fn fields(context: &GameContext) -> Vec<GameObjectRef> {
        context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
    }

    fn ring_count(radius: f32) -> i32 {
        1.max(((radius / RING_SPACING) as f64).ceil() as i32)
    }

    fn ring_slot_position(
        center: Vector3,
        ring_count: i32,
        ring_index: i32,
        slot_index: i32,
    ) -> Vector3 {
        let ring_radius = if ring_index == ring_count - 1 {
            RADIUS
        } else {
            RING_SPACING * (ring_index + 1) as f32
        };
        let angle_offset = if ring_index % 2 == 0 {
            0.0
        } else {
            std::f32::consts::PI / QUANTITY_PER_RING as f32
        };
        let angle = angle_offset as f64
            + std::f64::consts::PI * 2.0 * slot_index as f64 / QUANTITY_PER_RING as f64;
        center.plus_xyz(
            angle.cos() as f32 * ring_radius,
            0.0,
            angle.sin() as f32 * ring_radius,
        )
    }

    /// What `AbstractFieldPrefabInitializer` gives a leaf field: a timer that destroys it.
    fn give_leaf_fields_a_timer(context: &GameContext) {
        context.set_object_initializer(Some(Rc::new(|field: &GameObjectRef| {
            field
                .add_component_immediately(TimedSelfDestroyer::new(field, LEAF_FIELD_DURATION_SEC));
        })));
    }

    #[test]
    fn spreads_exactly_one_leaf_field_per_attack_interval() {
        let context = context();
        context.set_delta_time(TICK_DELTA_SEC);
        let building = building_at(&context, Vector3::ZERO);
        let grass_spread = spread(&building, RADIUS);

        // 1.5s across three ticks: short of the 2s interval, nothing spreads yet.
        for _ in 0..3 {
            grass_spread.update();
        }
        assert_eq!(fields(&context).len(), 0);

        // The fourth tick reaches the 2s interval: exactly one field appears.
        grass_spread.update();
        assert_eq!(fields(&context).len(), 1);

        // Three more ticks (1.5s) must not add a second field yet.
        for _ in 0..3 {
            grass_spread.update();
        }
        assert_eq!(fields(&context).len(), 1);

        // The next tick completes the second interval.
        grass_spread.update();
        assert_eq!(fields(&context).len(), 2);
    }

    #[test]
    fn a_stalled_frame_catches_up_instead_of_dropping_spreads() {
        let context = context();
        // one frame that took 3.5 intervals worth of time to complete
        context.set_delta_time(ATTACK_INTERVAL_SEC * 3.5);
        let building = building_at(&context, Vector3::ZERO);
        let grass_spread = spread(&building, RADIUS);

        grass_spread.update();

        assert_eq!(fields(&context).len(), 3);
    }

    #[test]
    fn every_spread_position_stays_within_radius_of_the_building_as_leaf_field() {
        let context = context();
        context.set_delta_time(ATTACK_INTERVAL_SEC);
        let center = Vector3::new(10.0, 0.0, -3.0);
        let building = building_at(&context, center);
        let grass_spread = spread(&building, RADIUS);

        for _ in 0..12 {
            grass_spread.update();
        }

        let created = fields(&context);
        assert_eq!(created.len(), 12);
        for field in created {
            assert_eq!(field.get_type(), PrefabType::LeafField);
            let position = field.get_position();
            let dx = position.get_x() - center.get_x();
            let dz = position.get_z() - center.get_z();
            let distance = ((dx * dx + dz * dz) as f64).sqrt();
            assert!(distance <= RADIUS as f64 + 0.01);
        }
    }

    #[test]
    fn stops_spreading_once_the_building_is_destroyed() {
        let context = context();
        context.set_delta_time(ATTACK_INTERVAL_SEC);
        let building = building_at(&context, Vector3::ZERO);
        let grass_spread = spread(&building, RADIUS);
        grass_spread.update();
        assert_eq!(fields(&context).len(), 1);

        building.destroy();
        grass_spread.update();
        grass_spread.update();

        assert_eq!(fields(&context).len(), 1);
    }

    #[test]
    fn fills_innermost_ring_first_in_slot_order() {
        let context = context();
        context.set_delta_time(ATTACK_INTERVAL_SEC);
        let building = building_at(&context, Vector3::ZERO);
        let grass_spread = spread(&building, RADIUS);
        let ring_count = ring_count(RADIUS);

        for _ in 0..QUANTITY_PER_RING + 1 {
            grass_spread.update();
        }

        let created = fields(&context);
        assert_eq!(created.len(), QUANTITY_PER_RING as usize + 1);
        // Ring 0's four slots come first, in slot order...
        for slot_index in 0..QUANTITY_PER_RING {
            let expected = ring_slot_position(Vector3::ZERO, ring_count, 0, slot_index);
            assert_eq!(created[slot_index as usize].get_position(), expected);
        }
        // ...and only then does ring 1 start.
        let first_ring1_position = ring_slot_position(Vector3::ZERO, ring_count, 1, 0);
        assert_eq!(
            created[QUANTITY_PER_RING as usize].get_position(),
            first_ring1_position
        );
    }

    #[test]
    fn planted_fields_survive_far_past_leaf_field_duration_while_the_generator_lives() {
        let context = context();
        give_leaf_fields_a_timer(&context);
        context.set_delta_time(ATTACK_INTERVAL_SEC);
        let building = building_at(&context, Vector3::ZERO);
        let grass_spread = spread(&building, RADIUS);

        grass_spread.update(); // plants the field this tick, too late in the tick to be frozen yet
        let field = fields(&context).remove(0);
        let self_destroyer = field.get_component::<TimedSelfDestroyer>().unwrap();
        self_destroyer.update(); // this tick's own advance: elapsedTime becomes 2s, short of the 3s duration

        // 30 more ticks of 2s apiece: 60s of simulated time, twenty times the 3s duration.
        for _ in 0..30 {
            grass_spread.update(); // freezes the field's timer for this tick
            self_destroyer.update(); // consumes the freeze: elapsedTime does not move
        }

        assert!(!field.is_destroyed());
    }

    #[test]
    fn fields_own_timer_resumes_and_destroys_after_the_generator_is_destroyed() {
        let context = context();
        give_leaf_fields_a_timer(&context);
        context.set_delta_time(ATTACK_INTERVAL_SEC);
        let building = building_at(&context, Vector3::ZERO);
        let grass_spread = spread(&building, RADIUS);
        grass_spread.update();
        let field = fields(&context).remove(0);
        let self_destroyer = field.get_component::<TimedSelfDestroyer>().unwrap();
        self_destroyer.update(); // elapsedTime = 2s, short of the 3s duration

        building.destroy();
        // ComponentUpdateSystem stops calling GrassSpread.update() once the building is
        // destroyed: no more freeze() calls reach this field, so its own timer resumes.
        self_destroyer.update(); // elapsedTime = 4s, past the 3s duration

        assert!(field.is_destroyed());
    }

    #[test]
    fn destroyed_field_frees_exactly_its_slot_and_the_next_spread_refills_it() {
        let context = context();
        context.set_delta_time(ATTACK_INTERVAL_SEC);
        let building = building_at(&context, Vector3::ZERO);
        // radius == RING_SPACING keeps ringCount at 1, so every slot lives on one ring.
        let grass_spread = spread(&building, RING_SPACING);
        for _ in 0..QUANTITY_PER_RING {
            grass_spread.update();
        }
        let created = fields(&context);
        assert_eq!(created.len(), QUANTITY_PER_RING as usize);
        let slot2_position = created[2].get_position();
        created[2].destroy();

        grass_spread.update();

        let all = fields(&context);
        assert_eq!(all.len(), QUANTITY_PER_RING as usize + 1);
        assert_eq!(all.last().unwrap().get_position(), slot2_position);
    }

    /// Answers a sphere query at one position with a fixed list, and every other with nothing.
    struct PositionPhysics {
        at: Vector3,
        found: std::cell::RefCell<Vec<GameObjectRef>>,
    }

    impl Physics for PositionPhysics {
        fn overlap_sphere_all(&self, position: Vector3, radius: f32) -> Vec<GameObjectRef> {
            if position == self.at && radius == LEAF_FIELD_RADIUS {
                return self.found.borrow().clone();
            }
            Vec::new()
        }

        fn raycast_all(
            &self,
            _origin: Vector3,
            _direction: Vector3,
            _max_distance: f32,
        ) -> Vec<crate::game::util::raycast_hit::RaycastHit> {
            Vec::new()
        }

        fn overlap_box_all(&self, _center: Vector3, _size: Vector3) -> Vec<GameObjectRef> {
            Vec::new()
        }

        fn raycast(
            &self,
            _object: &GameObject,
            _direction: Vector3,
            _distance: f32,
        ) -> Option<GameObjectRef> {
            None
        }
    }

    #[test]
    fn skips_a_slot_covered_by_a_burn_effect_provider_and_plants_it_once_it_is_gone() {
        let context = context();
        context.set_delta_time(ATTACK_INTERVAL_SEC);
        let building = building_at(&context, Vector3::ZERO);
        let ring_count = ring_count(RADIUS);
        let slot0_position = ring_slot_position(Vector3::ZERO, ring_count, 0, 0);
        let slot1_position = ring_slot_position(Vector3::ZERO, ring_count, 0, 1);
        let fire_field = detached(
            &context,
            Master::None,
            PrefabType::FireField,
            slot0_position,
        );
        fire_field.add_component_immediately(EffectProvider::new(&fire_field, Effect::Burn));
        let physics = Rc::new(PositionPhysics {
            at: slot0_position,
            found: std::cell::RefCell::new(vec![fire_field]),
        });
        context.set_physics(physics.clone());
        let grass_spread = spread(&building, RADIUS);

        grass_spread.update(); // slot 0 is burning: skipped in favor of slot 1
        let created = fields(&context);
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].get_position(), slot1_position);

        // The fire field is gone: the next spread refills slot 0 instead of moving further out.
        physics.found.borrow_mut().clear();
        grass_spread.update();
        let created = fields(&context);
        assert_eq!(created.len(), 2);
        assert_eq!(created[1].get_position(), slot0_position);
    }
}
