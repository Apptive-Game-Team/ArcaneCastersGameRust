//! Port of `J/game/domain/object/component/magic/VineWorldGrowth.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::vine_hit_tracker::VineHitTracker;
use super::vine_spawn_context;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

pub struct VineWorldGrowth {
    base: ComponentBase,
    giant_vine_hit_tracker: Rc<VineHitTracker>,
    small_vine_hit_tracker: Rc<VineHitTracker>,
    elapsed: Cell<f32>,
    has_grown: Cell<bool>,
}

impl VineWorldGrowth {
    const GROWTH_DELAY: f32 = 0.75;
    const INNER_RING_RADIUS: f32 = 2.25;
    const OUTER_RING_RADIUS: f32 = 4.0;
    const INNER_RING_VINE_COUNT: i32 = 10;
    const OUTER_RING_VINE_COUNT: i32 = 16;
    const SEED_SPIRIT_SPACING: f32 = 0.65;
    const GOLDEN_ANGLE: f32 = 2.3999632;

    pub fn new(game_object: &GameObject, giant_vine_hit_tracker: Rc<VineHitTracker>) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            giant_vine_hit_tracker,
            small_vine_hit_tracker: Rc::new(VineHitTracker::new()),
            elapsed: Cell::new(0.0),
            has_grown: Cell::new(false),
        })
    }

    fn spawn_ring(&self, radius: f32, vine_count: i32, angle_offset: f32) {
        let game_object = self.game_object();
        let center = game_object.get_position();
        let master = game_object.get_master();
        let context = self.game_context();
        for index in 0..vine_count {
            let angle =
                angle_offset as f64 + std::f64::consts::PI * 2.0 * index as f64 / vine_count as f64;
            let position = center.plus_xyz(
                angle.cos() as f32 * radius,
                0.0,
                angle.sin() as f32 * radius,
            );
            vine_spawn_context::run_with_tracker(&self.small_vine_hit_tracker, || {
                GameObject::new(master, PrefabType::Vine, position, &context)
            });
        }
    }

    fn summon_seed_spirits(&self, summon_count: i32) {
        let game_object = self.game_object();
        let center = game_object.get_position();
        let master = game_object.get_master();
        for index in 0..summon_count {
            let radius = Self::SEED_SPIRIT_SPACING * ((index + 1) as f64).sqrt() as f32;
            let angle = index as f32 * Self::GOLDEN_ANGLE;
            let position = center.plus_xyz(
                (angle as f64).cos() as f32 * radius,
                0.0,
                (angle as f64).sin() as f32 * radius,
            );
            GameObject::new(
                master,
                PrefabType::SeedSpirit,
                position,
                &self.game_context(),
            );
        }
    }
}

impl Component for VineWorldGrowth {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        if self.has_grown.get() {
            return;
        }
        self.elapsed
            .set(self.elapsed.get() + self.game_context().get_delta_time());
        if self.elapsed.get() < Self::GROWTH_DELAY {
            return;
        }

        self.spawn_ring(Self::INNER_RING_RADIUS, Self::INNER_RING_VINE_COUNT, 0.0);
        self.spawn_ring(
            Self::OUTER_RING_RADIUS,
            Self::OUTER_RING_VINE_COUNT,
            std::f32::consts::PI / Self::OUTER_RING_VINE_COUNT as f32,
        );
        self.summon_seed_spirits(
            (self
                .giant_vine_hit_tracker
                .unique_hit_count_with(&self.small_vine_hit_tracker)
                * 2) as i32,
        );
        self.has_grown.set(true);
        self.game_object().remove_component(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    #[test]
    fn grows_two_rings_of_vines_after_the_delay_and_summons_a_seed_spirit_per_hit_weight() {
        let context = context();
        context.set_delta_time(0.5);
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::GiantVine,
            Vector3::new(9.0, 0.0, 5.0),
        );
        let giant = Rc::new(VineHitTracker::new());
        giant.mark_if_first_hit(1);
        let growth = VineWorldGrowth::new(&object, giant);

        growth.update();
        assert_eq!(context.get_game_session_data().game_objects_to_add_len(), 0);
        growth.update();

        let created = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        let vines = created
            .iter()
            .filter(|created| created.get_type() == PrefabType::Vine)
            .count();
        let spirits = created
            .iter()
            .filter(|created| created.get_type() == PrefabType::SeedSpirit)
            .count();
        assert_eq!(vines, 26);
        assert_eq!(spirits, 2);

        growth.update();
        assert_eq!(
            context.get_game_session_data().game_objects_to_add_len(),
            28
        );
    }
}
