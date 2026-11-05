use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, AttackState, BehaviorMob, MoveState};
use super::effect_provide_projectile_range_attack_mob::EffectProvideProjectileRangeAttackMob;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::detector::closest_enemy_detector::ClosestEnemyDetector;
use crate::game::domain::object::component::mob::detector::detector::{
    DETECTING_INTERVAL, Detector, TargetFilter,
};
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::Effect;
use crate::game::util::combat_range;

pub struct VineSpiritMob {
    parent: EffectProvideProjectileRangeAttackMob,
    air_check_timer: Cell<f32>,
}

impl VineSpiritMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let parent = EffectProvideProjectileRangeAttackMob::build(
                game_object,
                this,
                max_hp,
                speed,
                TargetMask::Any.bit(),
                damage,
                attack_interval,
                attack_range,
                Effect::Snared,
                "NatureShot",
                0.5,
            );
            let context = game_object.get_game_context();
            parent
                .as_behavior_mob()
                .set_detector(Rc::new(AirFirstDetector {
                    air: ClosestEnemyDetector::new(&context, TargetMask::Air.bit()),
                    ground: ClosestEnemyDetector::new(&context, TargetMask::Ground.bit()),
                }));
            Self {
                parent,
                air_check_timer: Cell::new(0.0),
            }
        })
    }

    fn switch_to_air_target(&self) {
        let parent = self.as_behavior_mob();
        if !parent.is_in_state::<AttackState>()
            || !parent
                .get_target()
                .is_some_and(|target| TargetMask::of(&target) == TargetMask::Ground.bit())
        {
            return;
        }
        let game_object = self.game_object();
        if let Some(candidate) = parent.get_detector().detect(&game_object)
            && TargetMask::of(&candidate) == TargetMask::Air.bit()
        {
            parent.set_target_radius(combat_range::radius_of(&candidate));
            parent.set_target(Some(candidate));
            parent.set_state(Rc::new(MoveState::new(parent.this_weak())));
        }
    }
}

struct AirFirstDetector {
    air: ClosestEnemyDetector,
    ground: ClosestEnemyDetector,
}

impl Detector for AirFirstDetector {
    fn detect_with(
        &self,
        self_object: &GameObject,
        filter: TargetFilter<'_>,
    ) -> Option<GameObjectRef> {
        self.air
            .detect_with(self_object, filter)
            .or_else(|| self.ground.detect_with(self_object, filter))
    }
}

impl AsBehaviorMob for VineSpiritMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

impl Component for VineSpiritMob {
    fn base(&self) -> &ComponentBase {
        self.parent.base()
    }

    fn start(&self) {
        self.parent.start();
    }

    fn update(&self) {
        self.air_check_timer
            .set(self.air_check_timer.get() + self.game_context().get_delta_time());
        if self.air_check_timer.get() > DETECTING_INTERVAL as f32 {
            self.air_check_timer.set(0.0);
            // AttackState는 재탐색하지 않으므로 지상 적과 싸우는 중에도 공중 적을 확인합니다.
            self.switch_to_air_target();
        }
        self.parent.update();
    }

    fn on_destroy(&self) {
        self.parent.on_destroy();
    }

    crate::behavior_mob_interfaces!();
}

impl Mob for VineSpiritMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.parent.on_death();
    }
}

crate::impl_mob_damageable!(VineSpiritMob);
crate::impl_mob_traits!(VineSpiritMob);
crate::impl_behavior_mob_traits!(VineSpiritMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::test_support::{
        TestMob, context_with_parameters, detached,
    };
    use crate::game::domain::object::prefab::implement::misc::third::vine_spirit_prefab_initializer::VineSpiritPrefabInitializer;
    use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

    const DELTA_TIME: f32 = 0.05;

    struct Fixture {
        context: Rc<GameContext>,
        vine: GameObjectRef,
        mob: Rc<VineSpiritMob>,
    }

    impl Fixture {
        fn new() -> Self {
            let context = context_with_parameters(&[
                ("vine_spirit", "hp", 1000.0),
                ("vine_spirit", "mass", 10.0),
                ("vine_spirit", "damage", 100.0),
                ("vine_spirit", "speed", 2.0),
                ("vine_spirit", "attack_interval", 0.8),
                ("vine_spirit", "attack_range", 3.0),
                ("vine_spirit", "radius", 0.4),
            ]);
            context.set_delta_time(DELTA_TIME);
            let vine = detached(
                &context,
                Master::LeftPlayer,
                PrefabType::VineSpirit,
                Vector3::ZERO,
            );
            VineSpiritPrefabInitializer.initialize(&vine);
            vine.set_status(Status::Idle);
            context
                .get_game_session_data()
                .push_game_object(vine.clone());
            let mob = vine.get_component::<VineSpiritMob>().unwrap();
            mob.start();
            Self { context, vine, mob }
        }

        fn enemy(&self, x: f32, y: f32) -> GameObjectRef {
            let enemy = detached(
                &self.context,
                Master::RightPlayer,
                PrefabType::RockSlime,
                Vector3::new(x, y, 0.0),
            );
            enemy.set_status(Status::Idle);
            enemy.add_collider(CircleCollider::new(&enemy, 0.3, false));
            enemy.add_component_immediately(TestMob::new(&enemy, 1000, 1.0));
            self.context
                .get_game_session_data()
                .push_game_object(enemy.clone());
            enemy
        }

        fn run_frames(&self, frames: i32) {
            for _ in 0..frames {
                self.mob.update();
            }
        }

        fn assert_target(&self, expected: &GameObjectRef) {
            assert!(
                self.mob
                    .as_behavior_mob()
                    .get_target()
                    .is_some_and(|target| Rc::ptr_eq(&target, expected))
            );
        }
    }

    #[test]
    fn picks_an_air_enemy_over_a_closer_ground_enemy() {
        let fixture = Fixture::new();
        fixture.enemy(1.0, 0.0);
        let flyer = fixture.enemy(4.0, AERIAL_MOB_INIT_HEIGHT);

        fixture.run_frames(1);

        fixture.assert_target(&flyer);
    }

    #[test]
    fn picks_the_closest_air_enemy() {
        let fixture = Fixture::new();
        fixture.enemy(1.0, 0.0);
        fixture.enemy(8.0, AERIAL_MOB_INIT_HEIGHT);
        let flyer = fixture.enemy(4.0, AERIAL_MOB_INIT_HEIGHT);

        fixture.run_frames(1);

        fixture.assert_target(&flyer);
    }

    #[test]
    fn picks_the_closest_ground_enemy_when_there_is_no_air_enemy() {
        let fixture = Fixture::new();
        fixture.enemy(8.0, 0.0);
        let walker = fixture.enemy(1.0, 0.0);

        fixture.run_frames(1);

        fixture.assert_target(&walker);
    }

    #[test]
    fn ignores_allied_and_destroyed_air_units() {
        let fixture = Fixture::new();
        fixture
            .enemy(2.0, AERIAL_MOB_INIT_HEIGHT)
            .set_master(Master::LeftPlayer);
        fixture
            .enemy(3.0, AERIAL_MOB_INIT_HEIGHT)
            .set_status(Status::Destroyed);
        let walker = fixture.enemy(1.0, 0.0);

        fixture.run_frames(1);

        fixture.assert_target(&walker);
    }

    #[test]
    fn preserves_the_target_filter_for_both_air_and_ground() {
        let fixture = Fixture::new();
        let excluded_ground = fixture.enemy(1.0, 0.0);
        let walker = fixture.enemy(2.0, 0.0);
        let flyer = fixture.enemy(4.0, AERIAL_MOB_INIT_HEIGHT);

        let target =
            fixture
                .mob
                .as_behavior_mob()
                .get_detector()
                .detect_with(&fixture.vine, &|candidate| {
                    !std::ptr::eq(candidate, flyer.as_ref())
                        && !std::ptr::eq(candidate, excluded_ground.as_ref())
                });

        assert!(target.is_some_and(|target| Rc::ptr_eq(&target, &walker)));
    }

    #[test]
    fn switches_from_a_ground_fight_when_an_air_enemy_appears() {
        let fixture = Fixture::new();
        fixture.enemy(1.0, 0.0);
        fixture.run_frames(3);
        assert!(fixture.mob.as_behavior_mob().is_in_state::<AttackState>());
        let flyer = fixture.enemy(4.0, AERIAL_MOB_INIT_HEIGHT);

        fixture.run_frames(((DETECTING_INTERVAL as f32 + 0.2) / DELTA_TIME).round() as i32);

        fixture.assert_target(&flyer);
    }
}
