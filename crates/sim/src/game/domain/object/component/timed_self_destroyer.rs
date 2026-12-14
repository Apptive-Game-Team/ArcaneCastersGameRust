//! Port of `J/game/domain/object/component/TimedSelfDestroyer.java`.

use std::cell::Cell;
use std::rc::Rc;

use super::component::{Component, ComponentBase};
use super::gauge_component::GaugeComponent;
use crate::component_interfaces;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::frame::gauge_category::GaugeCategory;
use crate::game::dto::frame::gauge_dto::GaugeDto;

/// 수명 컴포넌트는 `get_component::<dyn TimedLifetime>()`으로 조회한다.
pub trait TimedLifetime {
    fn timed_self_destroyer(&self) -> &TimedSelfDestroyer;
}

pub struct TimedSelfDestroyer {
    base: ComponentBase,
    pub(crate) time_to_live: f32,
    pub(crate) elapsed_time: Cell<f32>,
    waits_for_ground: bool,

    // Set by freeze(), consumed by the next update(). While it is set, that update() skips the
    // tick entirely: elapsedTime does not advance and the object is not destroyed. It holds for
    // one update only, so a source that wants the lifetime stopped has to call freeze() every
    // tick, and several sources freezing the same frame still cost exactly one skipped tick.
    pub(crate) frozen: Cell<bool>,
}

impl TimedSelfDestroyer {
    pub fn new(game_object: &GameObject, time_to_live: f32) -> Rc<Self> {
        Rc::new(Self::build(game_object, time_to_live))
    }

    pub fn starting_on_ground(game_object: &GameObject, time_to_live: f32) -> Rc<Self> {
        let mut timer = Self::build(game_object, time_to_live);
        timer.waits_for_ground = true;
        Rc::new(timer)
    }

    pub(crate) fn build(game_object: &GameObject, time_to_live: f32) -> Self {
        Self {
            base: ComponentBase::new(game_object),
            time_to_live,
            elapsed_time: Cell::new(0.0),
            waits_for_ground: false,
            frozen: Cell::new(false),
        }
    }

    /// `update()`: the body of the Java method, shared with the subclass.
    pub(crate) fn tick(&self) {
        if self.frozen.replace(false)
            || (self.waits_for_ground && self.game_object().get_position().y > 0.0)
        {
            return;
        }

        self.elapsed_time
            .set(self.elapsed_time.get() + self.game_context().get_delta_time());
        if self.elapsed_time.get() >= self.time_to_live {
            self.game_object().destroy();
        }
    }

    /// Stops the lifetime for the next [`update`](Component::update): that tick does not age the
    /// object and cannot destroy it. The elapsed time is not rewound. Call this every tick to
    /// keep the lifetime stopped.
    pub fn freeze(&self) {
        self.frozen.set(true);
    }

    pub fn remaining_time(&self) -> f32 {
        self.time_to_live - self.elapsed_time.get()
    }

    pub fn recover(&self) {
        self.elapsed_time.set(0.0);
        self.game_object().apply_update();
    }

    pub fn recover_by(&self, amount: f32) {
        if amount <= 0.0 {
            return;
        }

        self.elapsed_time
            .set(f32::max(0.0, self.elapsed_time.get() - amount));
        self.game_object().apply_update();
    }
}

impl TimedLifetime for TimedSelfDestroyer {
    fn timed_self_destroyer(&self) -> &TimedSelfDestroyer {
        self
    }
}

impl GaugeComponent for TimedSelfDestroyer {
    fn get_gauge(&self) -> GaugeDto {
        GaugeDto {
            value: self.remaining_time(),
            max_value: self.time_to_live,
            category: GaugeCategory::Ttl,
        }
    }
}

impl Component for TimedSelfDestroyer {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        self.tick();
    }

    component_interfaces!(TimedLifetime, GaugeComponent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../component/TimedSelfDestroyerTest.java
    fn destroyer(
        time_to_live: f32,
        delta_time: f32,
    ) -> (
        Rc<GameContext>,
        crate::game::domain::object::game_object::GameObjectRef,
        Rc<TimedSelfDestroyer>,
    ) {
        let context = context();
        context.set_delta_time(delta_time);
        let game_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DragonFlame,
            Vector3::ZERO,
        );
        let destroyer = TimedSelfDestroyer::new(&game_object, time_to_live);
        (context, game_object, destroyer)
    }

    #[test]
    fn does_not_destroy_before_its_time_to_live_elapses() {
        let (_context, game_object, destroyer) = destroyer(3.0, 1.0);
        destroyer.update();
        destroyer.update();
        assert!(!game_object.is_destroyed());
    }

    #[test]
    fn destroys_once_elapsed_time_reaches_time_to_live() {
        let (_context, game_object, destroyer) = destroyer(3.0, 1.0);
        destroyer.update();
        destroyer.update();
        destroyer.update();
        assert!(game_object.is_destroyed());
    }

    #[test]
    fn recover_with_no_arguments_resets_elapsed_time_to_zero() {
        let (_context, _game_object, destroyer) = destroyer(3.0, 1.0);
        destroyer.update();
        destroyer.update();
        destroyer.recover();
        assert_eq!(destroyer.get_gauge().value, 3.0);
    }

    #[test]
    fn recover_by_never_goes_below_zero() {
        let (_context, _game_object, destroyer) = destroyer(3.0, 1.0);
        destroyer.update();
        destroyer.recover_by(5.0);
        assert_eq!(destroyer.get_gauge().value, 3.0);
        destroyer.recover_by(-1.0);
        assert_eq!(destroyer.get_gauge().value, 3.0);
    }

    #[test]
    fn gauge_reports_remaining_time_against_time_to_live_as_ttl_category() {
        let (_context, _game_object, destroyer) = destroyer(5.0, 2.0);
        destroyer.update();
        let gauge = destroyer.get_gauge();
        assert_eq!(gauge.value, 3.0);
        assert_eq!(gauge.max_value, 5.0);
        assert_eq!(gauge.category, GaugeCategory::Ttl);
    }

    // --- freeze() stops the next tick instead of rewinding elapsed time ---

    #[test]
    fn freeze_skips_the_next_tick_without_advancing_elapsed_time() {
        let (_context, _game_object, destroyer) = destroyer(10.0, 1.0);
        destroyer.update(); // elapsed time = 1
        destroyer.freeze();
        destroyer.update(); // frozen: elapsed time stays at 1
        assert_eq!(destroyer.get_gauge().value, 9.0);
    }

    #[test]
    fn freeze_never_rewinds_elapsed_time_even_when_several_sources_freeze_the_same_frame() {
        let (_context, _game_object, destroyer) = destroyer(10.0, 1.0);
        destroyer.update(); // elapsed time = 1
        // three overlapping repair auras freeze the same object in one frame
        destroyer.freeze();
        destroyer.freeze();
        destroyer.freeze();
        destroyer.update();
        // one skipped tick, not three: elapsed time is held at 1, never pushed below it
        assert_eq!(destroyer.get_gauge().value, 9.0);
    }

    #[test]
    fn freeze_holds_for_one_tick_only_so_decay_resumes_without_it() {
        let (_context, _game_object, destroyer) = destroyer(10.0, 1.0);
        destroyer.update(); // elapsed time = 1
        destroyer.freeze();
        destroyer.update(); // frozen: elapsed time = 1
        destroyer.update(); // not frozen any more: elapsed time = 2
        assert_eq!(destroyer.get_gauge().value, 8.0);
    }

    #[test]
    fn freeze_every_tick_keeps_the_object_alive_indefinitely() {
        let (_context, game_object, destroyer) = destroyer(3.0, 1.0);
        destroyer.update();
        destroyer.update(); // elapsed time = 2, one tick short of destruction
        for _ in 0..100 {
            destroyer.freeze();
            destroyer.update();
        }
        assert!(!game_object.is_destroyed());
        assert_eq!(destroyer.get_gauge().value, 1.0);
    }

    #[test]
    fn a_frozen_tick_cannot_destroy_the_object() {
        let (_context, game_object, destroyer) = destroyer(3.0, 1.0);
        destroyer.update();
        destroyer.update(); // elapsed time = 2
        destroyer.freeze();
        destroyer.update(); // the tick that would have destroyed it is skipped
        assert!(!game_object.is_destroyed());
    }
}
