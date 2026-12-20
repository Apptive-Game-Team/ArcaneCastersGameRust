//! Port of `J/game/domain/object/component/magic/OvergrowthExplosion.java`.

use std::cell::Cell;
use std::rc::Rc;

use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::{Effect, Master, Status};

pub struct OvergrowthExplosion {
    base: ComponentBase,
    effect_radius: f32,
    summon_count: i32,
    damage: i32,
    counter: Cell<f32>,
    is_running: Cell<bool>,
}

impl OvergrowthExplosion {
    const EFFECT_DELAY: f32 = 0.5;
    const SUMMON_SPACING: f32 = 0.5;

    pub fn new(
        game_object: &GameObject,
        effect_radius: f32,
        summon_count: i32,
        damage: i32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            effect_radius,
            summon_count: summon_count.max(1),
            damage,
            counter: Cell::new(0.0),
            is_running: Cell::new(true),
        })
    }

    // 범위에 걸친 적을 속박하고 피해를 준다. 아군 SeedSpirit 진화와는 별개로 항상 일어난다.
    fn bind_enemies(&self, owner: Master) {
        if owner == Master::None {
            return;
        }
        let game_object = self.game_object();
        let attack_info = AttackInfo::with_elements(self.damage, game_object.element_total())
            .with_attacker(&game_object);
        for target in self
            .game_context()
            .overlap_sphere_all_of(&game_object, self.effect_radius)
        {
            if Rc::ptr_eq(&target, &game_object) || target.is_destroyed() {
                continue;
            }
            if target.get_master() == owner || target.get_master() == Master::None {
                continue;
            }
            let damageables = target.get_components::<dyn Damageable>();
            if damageables.is_empty() {
                continue;
            }
            target.set_status(Status::Damaged);
            for damageable in damageables {
                damageable.on_damaged(attack_info.clone());
            }
            if let Some(effect_receiver) = target.get_component::<dyn EffectReceiver>() {
                effect_receiver.on_receive(Effect::Snared);
            }
        }
    }

    fn summon_seed_spirits(&self, owner: Master) {
        let base_position = self.game_object().get_position();
        let center_offset = (self.summon_count - 1) as f32 / 2.0;
        for i in 0..self.summon_count {
            let offset_x = (i as f32 - center_offset) * Self::SUMMON_SPACING;
            let summon_position = base_position.plus_xyz(offset_x, 0.0, 0.0);
            GameObject::new(
                owner,
                PrefabType::SeedSpirit,
                summon_position,
                &self.game_context(),
            );
        }
    }
}

impl Component for OvergrowthExplosion {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object().draw_circle(
            Vector3::ZERO,
            self.effect_radius,
            GizmoCategory::AreaOfEffect,
        );
    }

    fn update(&self) {
        if !self.is_running.get() {
            return;
        }
        if self.counter.get() < Self::EFFECT_DELAY {
            self.counter
                .set(self.counter.get() + self.game_context().get_delta_time());
            return;
        }

        let game_object = self.game_object();
        let owner = game_object.get_master();
        self.bind_enemies(owner);
        let targets = self
            .game_context()
            .overlap_sphere_all_of(&game_object, self.effect_radius);
        let mut transformed_count = 0;
        for target in targets {
            if target.is_destroyed() || (owner != Master::None && target.get_master() != owner) {
                continue;
            }
            let evolved = match target.get_type() {
                PrefabType::SeedSpirit => PrefabType::SaplingGolem,
                PrefabType::SaplingGolem => PrefabType::TreeGolem,
                _ => continue,
            };
            let position = target.get_position();
            let master = target.get_master();
            target.destroy();
            GameObject::new(master, evolved, position, &self.game_context());
            transformed_count += 1;
        }
        if transformed_count == 0 {
            self.summon_seed_spirits(owner);
        }
        self.is_running.set(false);
        game_object.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, RecordingDamageable, context, detached,
    };

    #[test]
    fn with_no_seed_spirit_to_evolve_it_summons_a_centered_row_and_binds_enemies() {
        let context = context();
        context.set_delta_time(0.5);
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Overgrowth,
            Vector3::new(5.0, 0.0, 5.0),
        );
        let explosion = OvergrowthExplosion::new(&object, 3.0, 3, 6);
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(6.0, 0.0, 5.0),
        );
        let damageable = RecordingDamageable::new(&enemy);
        enemy.add_component_immediately(damageable.clone());
        let physics = Rc::new(FixedPhysics::default());
        physics.objects.borrow_mut().push(enemy.clone());
        context.set_physics(physics);

        explosion.update();
        assert!(!object.is_destroyed());
        explosion.update();

        assert_eq!(damageable.hits.borrow()[0].0.damage, 6);
        let summoned = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        let xs: Vec<f32> = summoned
            .iter()
            .map(|spirit| spirit.get_position().x)
            .collect();
        assert_eq!(xs, vec![4.5, 5.0, 5.5]);
        assert!(
            summoned
                .iter()
                .all(|spirit| spirit.get_type() == PrefabType::SeedSpirit
                    && spirit.get_master() == Master::LeftPlayer)
        );
        assert!(object.is_destroyed());
    }

    #[test]
    fn with_an_allied_seed_spirit_in_range_it_evolves_instead_of_summoning() {
        let context = context();
        context.set_delta_time(0.5);
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Overgrowth,
            Vector3::new(5.0, 0.0, 5.0),
        );
        let explosion = OvergrowthExplosion::new(&object, 3.0, 3, 6);
        let spirit = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::SeedSpirit,
            Vector3::new(6.0, 0.0, 5.0),
        );
        let sapling = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::SaplingGolem,
            Vector3::new(6.5, 0.0, 5.0),
        );
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::SeedSpirit,
            Vector3::new(4.0, 0.0, 5.0),
        );
        let physics = Rc::new(FixedPhysics::default());
        physics
            .objects
            .borrow_mut()
            .extend([spirit.clone(), sapling.clone(), enemy.clone()]);
        context.set_physics(physics);

        explosion.update();
        explosion.update();

        let created = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(created.len(), 2);
        assert_eq!(created[0].get_type(), PrefabType::SaplingGolem);
        assert_eq!(created[1].get_type(), PrefabType::TreeGolem);
        assert!(spirit.is_destroyed());
        assert!(sapling.is_destroyed());
        assert!(!enemy.is_destroyed());
    }
}
