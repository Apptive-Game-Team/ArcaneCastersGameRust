//! Port of `J/game/domain/object/component/magic/Spawner.java`.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::mob_status_hooks::SpeedHolder;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::pve::pve_health_mob::PveHealthMob;
use crate::game::dto::frame::gauge_category::GaugeCategory;
use crate::game::dto::frame::gauge_dto::GaugeDto;
use crate::game::util::interval_timer::IntervalTimer;

pub struct Spawner {
    mob: MobBase,
    counter: Cell<f32>,
    is_running: Cell<bool>,
    prefab_type: PrefabType,
    spawn_interval_sec: f32,
    destructible: bool,
    spawn_count: i32,
}

impl Spawner {
    pub const DEFAULT_SPAWN_INTERVAL_SEC: f32 = 2.0;
    /// Shared with PveScriptSystem's SpawnWave action, which spreads its wave the same way.
    pub const DEFAULT_BURST_SPACING: f32 = 0.5;

    pub fn new(game_object: &GameObject, max_hp: i32, prefab_type: PrefabType) -> Rc<Self> {
        Self::with_options(
            game_object,
            max_hp,
            prefab_type,
            Self::DEFAULT_SPAWN_INTERVAL_SEC,
            true,
            1,
        )
    }

    pub fn with_options(
        game_object: &GameObject,
        max_hp: i32,
        prefab_type: PrefabType,
        spawn_interval_sec: f32,
        destructible: bool,
        spawn_count: i32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            mob: MobBase::new(game_object, this.clone(), max_hp, 0.0),
            counter: Cell::new(0.0),
            is_running: Cell::new(true),
            prefab_type,
            spawn_interval_sec: spawn_interval_sec.max(0.1),
            destructible,
            spawn_count: spawn_count.max(1),
        })
    }

    pub fn get_hp(&self) -> i32 {
        self.mob.hp()
    }

    pub fn get_max_hp(&self) -> i32 {
        self.mob.max_hp()
    }

    fn spawn_prefabs(&self) {
        let game_object = self.game_object();
        let context = self.game_context();
        let base_position = game_object.get_position();
        if self.spawn_count == 1 {
            GameObject::new_with_parent(&game_object, self.prefab_type);
            projection::summon_release(&context, &game_object, base_position);
            return;
        }

        let center_offset = (self.spawn_count - 1) as f32 / 2.0;
        for i in 0..self.spawn_count {
            let offset_x = (i as f32 - center_offset) * Self::DEFAULT_BURST_SPACING;
            let spawn_position = Vector3::new(
                base_position.get_x() + offset_x,
                base_position.get_y(),
                base_position.get_z(),
            );
            GameObject::new(
                game_object.get_master(),
                self.prefab_type,
                spawn_position,
                &context,
            );
            projection::summon_release(&context, &game_object, spawn_position);
        }
    }
}

impl Mob for Spawner {
    fn mob_base(&self) -> &MobBase {
        &self.mob
    }

    fn on_death(&self) {}
}

impl SpeedHolder for Spawner {
    fn get_speed(&self) -> &std::cell::RefCell<crate::game::domain::stat::Stat> {
        self.mob.speed()
    }
}

impl PveHealthMob for Spawner {
    fn get_hp(&self) -> i32 {
        Mob::get_hp(self)
    }

    fn get_max_hp(&self) -> i32 {
        Mob::get_max_hp(self)
    }

    fn override_max_hp(&self, new_max_hp: i32) {
        Mob::override_max_hp(self, new_max_hp);
    }

    fn is_objective_target(&self) -> bool {
        false
    }

    fn is_spawner(&self) -> bool {
        true
    }
}

impl Damageable for Spawner {
    fn on_damaged(&self, attack_info: AttackInfo) {
        if !self.destructible {
            return;
        }
        self.mob.set_hp(self.mob.hp() - attack_info.get_damage());
        let game_object = self.game_object();
        game_object.apply_update();
        if self.mob.hp() <= 0 {
            game_object.destroy();
        }
    }

    fn on_damaged_with_delay(&self, attack_info: AttackInfo, delay: f32) {
        self.mob.on_damaged_with_delay(attack_info, delay);
    }
}

impl GaugeComponent for Spawner {
    /// A spawner that cannot be damaged has no hp worth showing. Reporting its 0/0 gauge would
    /// replace the hp gauge of the mob it rides on (a PVE boss): GaugeExtractor keeps the last
    /// gauge per category, and a negative max makes it skip this one.
    fn get_gauge(&self) -> GaugeDto {
        if !self.destructible {
            return GaugeDto {
                value: 0.0,
                max_value: -1.0,
                category: GaugeCategory::Hp,
            };
        }
        self.mob.get_gauge()
    }
}

impl Component for Spawner {
    fn base(&self) -> &ComponentBase {
        self.mob.component_base()
    }

    fn update(&self) {
        let context = self.game_context();
        let delta_time = context.get_delta_time();
        self.mob.update();
        if !self.is_running.get() {
            return;
        }

        self.counter.set(self.counter.get() + delta_time);
        if self.counter.get() >= self.spawn_interval_sec {
            self.counter.set(IntervalTimer::carry_over(
                self.counter.get(),
                self.spawn_interval_sec,
                delta_time,
            ));
            self.spawn_prefabs();
        }
    }

    component_interfaces!(Mob, Damageable, SpeedHolder, GaugeComponent, PveHealthMob);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::game_object::GameObject;
    use crate::game::dto::Master;

    // J/.../component/magic/SpawnerTest.java
    #[test]
    fn spawning_does_not_consume_spawner_hp() {
        let context = context();
        context.set_delta_time(0.1);
        let game_object = GameObject::new(
            Master::LeftPlayer,
            PrefabType::SeedNest,
            Vector3::ZERO,
            &context,
        );
        let before = context.get_game_session_data().game_objects_to_add_len();

        let spawner = Spawner::with_options(&game_object, 20, PrefabType::SeedSpirit, 0.1, true, 1);
        spawner.update();

        assert_eq!(
            context.get_game_session_data().game_objects_to_add_len(),
            before + 1
        );
        assert_eq!(spawner.get_hp(), 20);
    }

    // J/.../component/magic/SpawnerTickRateTest.java
    // An interval that is not a whole number of frames at either rate. Resetting the timer to zero
    // on each spawn used to stretch every period to the next whole frame, plus the spawn frame.
    #[test]
    fn spawns_as_often_over_thirty_seconds_at_any_tick_rate() {
        for tick_rate in [20, 60] {
            let context = context();
            context.set_delta_time(1.0 / tick_rate as f32);
            let nest = GameObject::new(
                Master::LeftPlayer,
                PrefabType::SeedNest,
                Vector3::ZERO,
                &context,
            );
            let spawner = Spawner::with_options(&nest, 20, PrefabType::SeedSpirit, 0.7, true, 1);
            let before = context.get_game_session_data().game_objects_to_add_len();

            for _ in 0..30 * tick_rate {
                spawner.update();
            }

            let spawned = context.get_game_session_data().game_objects_to_add_len() - before;
            // 30 / 0.7 = 42.9
            assert_eq!(spawned, 42, "tick rate {tick_rate}");
        }
    }

    #[test]
    fn an_indestructible_spawner_ignores_damage_and_reports_no_gauge() {
        let context = context();
        let object = detached(
            &context,
            Master::RightPlayer,
            PrefabType::SeedNest,
            Vector3::ZERO,
        );
        let spawner = Spawner::with_options(&object, 20, PrefabType::SeedSpirit, 1.0, false, 1);

        spawner.on_damaged(AttackInfo::new(
            100,
            crate::game::domain::magic::element_type::ElementType::None,
        ));

        assert_eq!(spawner.get_hp(), 20);
        assert_eq!(spawner.get_gauge().max_value, -1.0);
    }

    #[test]
    fn a_burst_spreads_around_the_nest_in_half_unit_steps() {
        use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
        use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;

        let context = context();
        context.set_delta_time(1.0);
        let nest = detached(
            &context,
            Master::RightPlayer,
            PrefabType::SeedNest,
            Vector3::new(5.0, 0.0, 5.0),
        );
        let spawner = Spawner::with_options(&nest, 20, PrefabType::SeedSpirit, 1.0, true, 3);

        spawner.update();

        let xs: Vec<f32> = context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .iter()
            .map(|spawned| spawned.get_position().x)
            .collect();
        assert_eq!(xs, vec![4.5, 5.0, 5.5]);
        let cues = context.drain_events::<ProjectileDto>();
        assert_eq!(cues.len(), xs.len());
        for (cue, x) in cues.iter().zip(xs) {
            assert_eq!(cue.r#type, "SummonRelease");
            assert!(
                matches!(&cue.start, ProjectileTarget::Reference(source) if source.id == nest.get_id())
            );
            assert!(matches!(
                &cue.end,
                ProjectileTarget::Position(position) if position.x == x && position.y == 0.0 && position.z == 5.0
            ));
        }
    }
}
