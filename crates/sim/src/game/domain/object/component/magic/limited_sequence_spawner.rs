//! Port of `J/game/domain/object/component/magic/LimitedSequenceSpawner.java`.

use std::cell::Cell;
use std::rc::Rc;

use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::statuseffect::stun_status_effect::StunStatusEffect;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::util::interval_timer::IntervalTimer;

pub struct LimitedSequenceSpawner {
    base: ComponentBase,
    spawn_interval_sec: f32,
    max_spawn_count: i32,
    prefab_types: Vec<PrefabType>,
    elapsed: Cell<f32>,
    spawned_count: Cell<i32>,
}

impl LimitedSequenceSpawner {
    const SPAWN_OFFSET_STEP: f32 = 0.35;

    pub fn new(
        game_object: &GameObject,
        spawn_interval_sec: f32,
        max_spawn_count: i32,
        prefab_types: &[PrefabType],
    ) -> Rc<Self> {
        Self::with_immediate_start(
            game_object,
            spawn_interval_sec,
            max_spawn_count,
            false,
            prefab_types,
        )
    }

    pub fn with_immediate_start(
        game_object: &GameObject,
        spawn_interval_sec: f32,
        max_spawn_count: i32,
        spawns_immediately_on_start: bool,
        prefab_types: &[PrefabType],
    ) -> Rc<Self> {
        let spawn_interval_sec = spawn_interval_sec.max(0.1);
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            spawn_interval_sec,
            max_spawn_count,
            prefab_types: prefab_types.to_vec(),
            elapsed: Cell::new(if spawns_immediately_on_start {
                spawn_interval_sec
            } else {
                0.0
            }),
            spawned_count: Cell::new(0),
        })
    }

    fn next_spawn_position(&self) -> Vector3 {
        let slot = self.spawned_count.get() % 6;
        let offset_x = ((slot % 3) - 1) as f32 * Self::SPAWN_OFFSET_STEP;
        let offset_y = ((slot / 3) as f32 - 0.5) * Self::SPAWN_OFFSET_STEP;
        self.game_object()
            .get_position()
            .plus_xyz(offset_x, offset_y, 0.0)
    }
}

impl Component for LimitedSequenceSpawner {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        if (self.max_spawn_count > 0 && self.spawned_count.get() >= self.max_spawn_count)
            || self.prefab_types.is_empty()
            || self.game_object().has_component::<StunStatusEffect>()
        {
            return;
        }

        let delta_time = self.game_context().get_delta_time();
        self.elapsed.set(self.elapsed.get() + delta_time);
        if self.elapsed.get() < self.spawn_interval_sec {
            return;
        }
        self.elapsed.set(IntervalTimer::carry_over(
            self.elapsed.get(),
            self.spawn_interval_sec,
            delta_time,
        ));

        let prefab_type =
            self.prefab_types[self.spawned_count.get() as usize % self.prefab_types.len()];
        let spawn_position = self.next_spawn_position();
        GameObject::new(
            self.game_object().get_master(),
            prefab_type,
            spawn_position,
            &self.game_context(),
        );
        self.spawned_count.set(self.spawned_count.get() + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::dto::Master;

    // J/.../component/magic/LimitedSequenceSpawnerTest.java
    const SPAWN_INTERVAL_SEC: f32 = 2.0;
    const TICK_DELTA_SEC: f32 = 0.5;

    fn spawned(context: &crate::game::service::game_context::GameContext) -> usize {
        context.get_game_session_data().game_objects_to_add_len()
    }

    #[test]
    fn spawns_on_start_constructor_spawns_on_first_update_then_waits_a_full_interval_for_the_next()
    {
        let context = context();
        context.set_delta_time(TICK_DELTA_SEC);
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DimensionToad,
            Vector3::ZERO,
        );
        let spawner = LimitedSequenceSpawner::with_immediate_start(
            &owner,
            SPAWN_INTERVAL_SEC,
            0,
            true,
            &[PrefabType::FireTadpole],
        );

        spawner.update();
        assert_eq!(spawned(&context), 1);

        // Interval is 2s and ticks are 0.5s: three more ticks (1.5s) must not
        // trigger a second spawn yet.
        for _ in 0..3 {
            spawner.update();
        }
        assert_eq!(spawned(&context), 1);

        // The fourth tick after the first spawn completes the 2s cooldown.
        spawner.update();
        assert_eq!(spawned(&context), 2);
    }

    #[test]
    fn shock_delays_fire_lord_child_spawn_until_recovery() {
        use crate::game::domain::object::component::effect::status_effect_key::StatusEffectKey;
        use crate::game::dto::Effect;
        let context = context();
        context.set_delta_time(TICK_DELTA_SEC);
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireLordSpirit,
            Vector3::ZERO,
        );
        owner.add_component(LimitedSequenceSpawner::new(
            &owner,
            TICK_DELTA_SEC,
            1,
            &[PrefabType::FireChildSpirit],
        ));
        owner.add_component(StunStatusEffect::new(
            &owner,
            TICK_DELTA_SEC,
            StatusEffectKey::ShockReceive,
            Effect::Shock,
        ));
        owner.flush_components();
        owner.update();
        assert_eq!(spawned(&context), 0);
        owner.flush_components();
        owner.update();
        assert_eq!(spawned(&context), 1);
    }

    #[test]
    fn legacy_constructor_still_waits_a_full_interval_before_its_first_spawn() {
        let context = context();
        context.set_delta_time(TICK_DELTA_SEC);
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DimensionToad,
            Vector3::ZERO,
        );
        let spawner =
            LimitedSequenceSpawner::new(&owner, SPAWN_INTERVAL_SEC, 0, &[PrefabType::FireTadpole]);

        // 1.5s elapsed across three ticks: still short of the 2s interval.
        for _ in 0..3 {
            spawner.update();
        }
        assert_eq!(spawned(&context), 0);

        // The fourth tick reaches the 2s interval and produces the first spawn.
        spawner.update();
        assert_eq!(spawned(&context), 1);
    }

    #[test]
    fn stops_at_the_maximum_and_cycles_prefab_types_and_offsets() {
        let context = context();
        context.set_delta_time(1.0);
        let owner = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::DimensionToad,
            Vector3::new(5.0, 1.0, 5.0),
        );
        let spawner = LimitedSequenceSpawner::new(
            &owner,
            1.0,
            3,
            &[PrefabType::FireTadpole, PrefabType::FireSlime],
        );

        for _ in 0..5 {
            spawner.update();
        }

        let created = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        let types: Vec<PrefabType> = created.iter().map(|object| object.get_type()).collect();
        assert_eq!(
            types,
            vec![
                PrefabType::FireTadpole,
                PrefabType::FireSlime,
                PrefabType::FireTadpole
            ]
        );
        // slot 0: x -0.35, y -0.175; slot 1: x 0, y -0.175; slot 2: x +0.35, y -0.175
        let offsets: Vec<(f32, f32)> = created
            .iter()
            .map(|object| (object.get_position().x - 5.0, object.get_position().y - 1.0))
            .collect();
        assert!((offsets[0].0 + 0.35).abs() < 1e-6 && (offsets[0].1 + 0.175).abs() < 1e-6);
        assert!(offsets[1].0.abs() < 1e-6);
        assert!((offsets[2].0 - 0.35).abs() < 1e-6);
    }
}
