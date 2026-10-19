//! Port of `J/game/domain/object/component/magic/SequentialLineSpawner.java`.
//!
//! The host is usually the first object of the line, and it can die before the line is finished:
//! a vine lives 0.5s while nine vines 0.12s apart take 0.96s. So the spawner moves onto the object
//! it spawned last. Spawn times count from the cast frame, so a move does not delay the next spawn.

use std::cell::Cell;
use std::rc::Rc;

use super::vine_hit_tracker::VineHitTracker;
use super::vine_spawn_context;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;

pub struct SequentialLineSpawner {
    base: ComponentBase,
    master: Master,
    prefab_type: PrefabType,
    start_position: Vector3,
    direction: Vector3,
    spacing: f32,
    spawn_interval: f32,
    total_spawn_count: i32,
    hit_tracker: Rc<VineHitTracker>,
    start_frame: i32,
    next_spawn_index: Cell<i32>,
}

impl SequentialLineSpawner {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        master: Master,
        prefab_type: PrefabType,
        start_position: Vector3,
        direction: Vector3,
        spacing: f32,
        spawn_interval: f32,
        total_spawn_count: i32,
        hit_tracker: Rc<VineHitTracker>,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            master,
            prefab_type,
            start_position,
            direction: direction.normalize(),
            spacing,
            spawn_interval,
            total_spawn_count,
            hit_tracker,
            start_frame: game_object.get_game_context().get_frame_num(),
            next_spawn_index: Cell::new(1),
        })
    }

    /// The private copy constructor: the same line, continued from `previous` on `game_object`.
    fn moved_onto(game_object: &GameObject, previous: &SequentialLineSpawner) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            master: previous.master,
            prefab_type: previous.prefab_type,
            start_position: previous.start_position,
            direction: previous.direction,
            spacing: previous.spacing,
            spawn_interval: previous.spawn_interval,
            total_spawn_count: previous.total_spawn_count,
            hit_tracker: previous.hit_tracker.clone(),
            start_frame: previous.start_frame,
            next_spawn_index: Cell::new(previous.next_spawn_index.get()),
        })
    }
}

impl Component for SequentialLineSpawner {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let context = self.game_context();
        let elapsed =
            (context.get_frame_num() - self.start_frame) as f32 * context.get_delta_time();
        let mut last_spawned = None;
        while self.next_spawn_index.get() < self.total_spawn_count
            && elapsed >= self.spawn_interval * self.next_spawn_index.get() as f32
        {
            let spawn_position = self.start_position.plus(
                self.direction
                    .multiply(self.spacing * self.next_spawn_index.get() as f32),
            );
            last_spawned = Some(vine_spawn_context::run_with_tracker(
                &self.hit_tracker,
                || GameObject::new(self.master, self.prefab_type, spawn_position, &context),
            ));
            self.next_spawn_index.set(self.next_spawn_index.get() + 1);
        }

        let game_object = self.game_object();
        if self.next_spawn_index.get() >= self.total_spawn_count {
            game_object.remove_component(self);
            return;
        }

        if let Some(last_spawned) = last_spawned.filter(|spawned| !spawned.is_destroyed()) {
            last_spawned.add_component(Self::moved_onto(&last_spawned, self));
            game_object.remove_component(self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::config::game_tick_properties::DEFAULT_TICK_RATE;
    use crate::game::domain::object::component::test_support::context;
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::service::game_context::GameContext;

    // J/.../component/magic/SequentialLineSpawnerTest.java
    const VINE_COUNT: i32 = 9;
    const VINE_SPACING: f32 = 1.0;
    const VINE_SPAWN_INTERVAL: f32 = 0.12;
    const TICK_RATE: i32 = DEFAULT_TICK_RATE;
    // vine duration is 0.5s
    const VINE_LIFETIME_FRAMES: i32 = TICK_RATE / 2;

    /// The created vines in creation order, with the frame each one was created on.
    struct Harness {
        context: Rc<GameContext>,
        created: Vec<(GameObjectRef, i32)>,
    }

    impl Harness {
        fn new() -> Self {
            let context = context();
            context.set_delta_time(1.0 / TICK_RATE as f32);
            let first_vine = GameObject::new(
                Master::LeftPlayer,
                PrefabType::Vine,
                Vector3::ZERO,
                &context,
            );
            first_vine.add_component(SequentialLineSpawner::new(
                &first_vine,
                Master::LeftPlayer,
                PrefabType::Vine,
                Vector3::ZERO,
                Vector3::new(1.0, 0.0, 0.0),
                VINE_SPACING,
                VINE_SPAWN_INTERVAL,
                VINE_COUNT,
                Rc::new(VineHitTracker::new()),
            ));
            let mut harness = Self {
                context,
                created: Vec::new(),
            };
            harness.record_created();
            harness
        }

        fn record_created(&mut self) {
            let frame_num = self.context.get_frame_num();
            for object in self
                .context
                .get_game_session_data()
                .game_objects_to_add_snapshot()
            {
                if !self
                    .created
                    .iter()
                    .any(|(known, _)| Rc::ptr_eq(known, &object))
                {
                    self.created.push((object, frame_num));
                }
            }
        }

        // update, then flush added and removed components, then expire vines: the order the
        // loop runs
        fn run_frame(&mut self) {
            self.context.increment_frame_num();
            let frame_num = self.context.get_frame_num();
            let alive: Vec<(GameObjectRef, i32)> = self
                .created
                .iter()
                .filter(|(object, _)| !object.is_destroyed())
                .cloned()
                .collect();
            for (object, _) in &alive {
                for component in object.get_all_components() {
                    component.update();
                }
            }
            for (object, _) in &alive {
                object.flush_components();
            }
            for (object, created_frame) in &alive {
                if frame_num - created_frame >= VINE_LIFETIME_FRAMES {
                    object.destroy();
                }
            }
            self.record_created();
        }
    }

    #[test]
    fn finishes_the_line_after_the_first_vine_expires() {
        let mut harness = Harness::new();

        for _ in 0..TICK_RATE * 2 {
            harness.run_frame();
        }

        assert_eq!(harness.created.len(), VINE_COUNT as usize);
        assert_eq!(
            harness.created[VINE_COUNT as usize - 1]
                .0
                .get_position()
                .get_x(),
            VINE_SPACING * (VINE_COUNT - 1) as f32
        );
    }

    #[test]
    fn spawns_on_the_cast_schedule_even_though_the_spawner_moves_between_vines() {
        let mut harness = Harness::new();

        for _ in 0..TICK_RATE * 2 {
            harness.run_frame();
        }

        let frame_time = 1.0 / TICK_RATE as f32;
        for index in 1..VINE_COUNT {
            let spawn_time = harness.created[index as usize].1 as f32 * frame_time;
            let earliest = VINE_SPAWN_INTERVAL * index as f32;
            assert!(
                spawn_time >= earliest && spawn_time <= earliest + frame_time * 2.0,
                "vine {index} spawned at {spawn_time}"
            );
        }
    }
}
