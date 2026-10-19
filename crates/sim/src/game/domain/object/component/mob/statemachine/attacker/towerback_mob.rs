//! Port of `J/game/domain/object/component/mob/statemachine/attacker/TowerbackMob.java`.
//!
//! A walking anti-air tower. It holds one target at a time, picks an air enemy over a ground one,
//! walks until the target sits inside the range of the weapon that target calls for, then stands
//! and fires. An air target that flies off is followed, but only while it stays within
//! [`AIR_CHASE_RANGE_MULTIPLIER`] times the air range, so a fast flyer cannot drag the tower
//! across the map.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, AttackState, BehaviorMob, MoveState};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::detector::closest_enemy_detector::ClosestEnemyDetector;
use crate::game::domain::object::component::mob::detector::detector::{
    DETECTING_INTERVAL, Detector, TargetFilter,
};
use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;
use crate::game::util::combat_range;

pub const AIR_CHASE_RANGE_MULTIPLIER: f32 = 1.5;
const AIR_SHOT_DURATION: f32 = 0.2;
const AIR_SHOT_SPLASH_RADIUS: f32 = 1.0;

pub struct TowerbackMob {
    parent: BehaviorMob,
    air_attack_range: f32,
    air_chase_range: f32,
    air_damage: i32,
    air_detector: Rc<dyn Detector>,
    air_check_timer: Cell<f32>,
}

impl TowerbackMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        ground_damage: i32,
        ground_attack_range: f32,
        air_damage: i32,
        air_attack_range: f32,
        attack_interval: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            let game_context = game_object.get_game_context();
            let parent = BehaviorMob::build(
                game_object,
                this,
                max_hp,
                speed,
                TargetMask::Any.bit(),
                attack_interval,
                ground_attack_range,
                None,
                false,
            );
            parent.set_detector(Rc::new(AirFirstDetector {
                owner: this.clone(),
                ground_detector: ClosestEnemyDetector::new(&game_context, TargetMask::Ground.bit()),
            }));
            let owner = this.clone();
            parent.set_behavior(Some(Rc::new(move |target: &GameObjectRef| {
                let Some(owner) = owner.upgrade() else {
                    return false;
                };
                if Self::is_air(target) {
                    owner.shoot_air(target)
                } else {
                    owner.strike_ground(target, ground_damage)
                }
            })));
            Self {
                parent,
                air_attack_range,
                air_chase_range: air_attack_range * AIR_CHASE_RANGE_MULTIPLIER,
                air_damage,
                air_detector: Rc::new(ClosestEnemyDetector::new(
                    &game_context,
                    TargetMask::Air.bit(),
                )),
                air_check_timer: Cell::new(0.0),
            }
        })
    }

    /// The attack state never re-detects, so a tower trading blows with a ground unit would ignore
    /// a flyer passing overhead. Check for one on the detection interval and break off to chase it.
    fn switch_to_air_target(&self) {
        let mob = &self.parent;
        let Some(target) = mob.get_target() else {
            return;
        };
        if !mob.is_in_state::<AttackState>() || Self::is_air(&target) {
            return;
        }
        let game_object = mob.game_object();
        let Some(air) = self.air_detector.detect_with(&game_object, &|candidate| {
            self.within_air_chase_range(candidate)
        }) else {
            return;
        };
        mob.set_target_radius(combat_range::radius_of(&air));
        mob.set_target(Some(air));
        mob.set_state(Rc::new(MoveState::new(mob.this_weak())));
    }

    fn is_air(target: &GameObject) -> bool {
        TargetMask::of(target) == TargetMask::Air.bit()
    }

    fn within_air_chase_range(&self, target: &GameObject) -> bool {
        combat_range::horizontal_edge_distance(&self.parent.game_object(), target)
            <= self.air_chase_range as f64
    }

    fn strike_ground(&self, target: &GameObjectRef, damage: i32) -> bool {
        let Some(damageable) = target.get_component::<dyn Damageable>() else {
            return false;
        };

        let game_object = self.parent.game_object();
        damageable.on_damaged(
            AttackInfo::with_elements(damage, game_object.element_total())
                .with_attacker(&game_object),
        );
        game_object.set_status(Status::Attack);
        true
    }

    fn shoot_air(&self, target: &GameObjectRef) -> bool {
        if target.get_component::<dyn Damageable>().is_none() {
            return false;
        }

        let game_object = self.parent.game_object();
        let game_context = game_object.get_game_context();
        let victims = game_context.overlap_sphere_all_of(target, AIR_SHOT_SPLASH_RADIUS);
        for victim in victims {
            if !target_relation::can_attack(&game_object, &victim) {
                continue;
            }
            if let Some(damageable) = victim.get_component::<dyn Damageable>() {
                damageable.on_damaged_with_delay(self.air_attack_info(), AIR_SHOT_DURATION);
            }
        }
        projection::create_projection(
            &game_context,
            &game_object,
            target,
            "RockShot",
            AIR_SHOT_DURATION,
        );
        game_object.set_status(Status::Attack);
        true
    }

    fn air_attack_info(&self) -> AttackInfo {
        let game_object = self.parent.game_object();
        AttackInfo::with_elements(self.air_damage, game_object.element_total())
            .with_attacker(&game_object)
    }
}

/// The closest air enemy inside the chase range, or the closest ground enemy when there is none.
/// The move state re-detects every interval, so this ordering is also what pulls the tower off a
/// ground target the moment a flyer comes within reach, and what keeps it on a flyer rather than
/// a nearer ground unit.
struct AirFirstDetector {
    owner: Weak<TowerbackMob>,
    ground_detector: ClosestEnemyDetector,
}

impl Detector for AirFirstDetector {
    fn detect_with(
        &self,
        self_object: &GameObject,
        filter: TargetFilter<'_>,
    ) -> Option<GameObjectRef> {
        let owner = self.owner.upgrade()?;
        let air = owner.air_detector.detect_with(self_object, &|candidate| {
            owner.within_air_chase_range(candidate) && filter(candidate)
        });
        if air.is_some() {
            return air;
        }
        self.ground_detector.detect_with(self_object, filter)
    }
}

impl AsBehaviorMob for TowerbackMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }

    fn attack_range_for(&self, target: &GameObject) -> f32 {
        if Self::is_air(target) {
            self.air_attack_range
        } else {
            self.parent.get_attack_range()
        }
    }

    /// An air target past the chase range stops being a target, which sends the move or attack
    /// state back to idle instead of walking after it.
    fn is_valid_target(&self, target: Option<&GameObject>) -> bool {
        if !self.parent.super_is_valid_target(target) {
            return false;
        }
        target.is_some_and(|target| !Self::is_air(target) || self.within_air_chase_range(target))
    }
}

impl Component for TowerbackMob {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        self.parent.start();
        let game_object = self.parent.game_object();
        game_object.draw_circle(
            Vector3::ZERO,
            combat_range::reach_from(&game_object, self.air_attack_range),
            GizmoCategory::AttackRange,
        );
    }

    fn update(&self) {
        let delta_time = self.game_context().get_delta_time();
        self.air_check_timer
            .set(self.air_check_timer.get() + delta_time);
        if self.air_check_timer.get() > DETECTING_INTERVAL as f32 {
            self.air_check_timer.set(0.0);
            self.switch_to_air_target();
        }
        self.parent.update();
    }

    fn on_destroy(&self) {
        self.parent.on_destroy();
    }

    crate::behavior_mob_interfaces!();
}

impl Mob for TowerbackMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.parent.on_death();
    }
}

crate::impl_mob_damageable!(TowerbackMob);
crate::impl_mob_traits!(TowerbackMob);
crate::impl_behavior_mob_traits!(TowerbackMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
    use crate::game::domain::object::component::mob::statemachine::attacker::behavior_mob::IdleState;
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::test_support::{TestMob, context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::service::game_context::GameContext;

    // J/.../mob/statemachine/attacker/TowerbackMobTest.java
    const GROUND_RANGE: f32 = 0.6;
    const AIR_RANGE: f32 = 5.0;
    const TOWER_RADIUS: f32 = 0.5;
    const TARGET_RADIUS: f32 = 0.3;
    const DELTA_TIME: f32 = 0.05;

    /// Enough frames for the idle state's first detection and one re-detection interval.
    fn frames_past_one_detection() -> i32 {
        ((DETECTING_INTERVAL as f32 + 0.2) / DELTA_TIME).round() as i32
    }

    struct Fixture {
        context: Rc<GameContext>,
        _tower: GameObjectRef,
        mob: Rc<TowerbackMob>,
    }

    fn set_up() -> Fixture {
        let context = context();
        context.set_delta_time(DELTA_TIME);
        let tower = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::Towerback,
            Vector3::ZERO,
        );
        tower.set_status(Status::Idle);
        tower.add_collider(CircleCollider::new(&tower, TOWER_RADIUS, false));
        tower.add_component_immediately(RigidBody::new(&tower, 1));
        let mob = TowerbackMob::new(&tower, 100, 1.0, 10, GROUND_RANGE, 20, AIR_RANGE, 1.0);
        tower.add_component_immediately(mob.clone());
        context
            .get_game_session_data()
            .push_game_object(tower.clone());
        Fixture {
            context,
            _tower: tower,
            mob,
        }
    }

    impl Fixture {
        fn run_frames(&self, frames: i32) {
            for _ in 0..frames {
                self.mob.update();
            }
        }

        fn enemy_in_air(&self, x: f32) -> GameObjectRef {
            self.enemy(
                PrefabType::WindSpirit,
                Vector3::new(x, AERIAL_MOB_INIT_HEIGHT, 0.0),
            )
        }

        fn enemy_on_ground(&self, x: f32) -> GameObjectRef {
            self.enemy(PrefabType::RockSlime, Vector3::new(x, 0.0, 0.0))
        }

        fn enemy(&self, prefab_type: PrefabType, position: Vector3) -> GameObjectRef {
            let enemy = detached(&self.context, Master::RightPlayer, prefab_type, position);
            enemy.set_status(Status::Idle);
            enemy.add_collider(CircleCollider::new(&enemy, TARGET_RADIUS, false));
            enemy.add_component_immediately(TestMob::new(&enemy, 100, 1.0));
            self.context
                .get_game_session_data()
                .push_game_object(enemy.clone());
            enemy
        }

        fn target_is(&self, expected: &GameObjectRef) -> bool {
            self.mob
                .parent
                .get_target()
                .is_some_and(|target| Rc::ptr_eq(&target, expected))
        }
    }

    #[test]
    fn picks_an_air_enemy_over_a_closer_ground_enemy() {
        let fixture = set_up();
        fixture.enemy_on_ground(1.0);
        let flyer = fixture.enemy_in_air(4.0);

        fixture.mob.start();
        fixture.run_frames(1);

        assert!(fixture.target_is(&flyer));
    }

    #[test]
    fn stands_and_fires_at_an_air_enemy_inside_the_air_range() {
        let fixture = set_up();
        let flyer = fixture.enemy_in_air(4.0);

        fixture.mob.start();
        fixture.run_frames(3);

        assert!(fixture.target_is(&flyer));
        assert!(fixture.mob.parent.is_in_state::<AttackState>());
    }

    #[test]
    fn follows_an_air_enemy_just_outside_the_air_range() {
        let fixture = set_up();
        let flyer = fixture.enemy_in_air(AIR_RANGE + 1.5);

        fixture.mob.start();
        fixture.run_frames(3);

        assert!(fixture.target_is(&flyer));
        assert!(fixture.mob.parent.is_in_state::<MoveState>());
    }

    #[test]
    fn ignores_an_air_enemy_beyond_the_chase_range() {
        let fixture = set_up();
        let walker = fixture.enemy_on_ground(12.0);
        fixture.enemy_in_air(AIR_RANGE * AIR_CHASE_RANGE_MULTIPLIER + 2.0);

        fixture.mob.start();
        fixture.run_frames(1);

        assert!(fixture.target_is(&walker));
    }

    #[test]
    fn gives_up_on_an_air_enemy_that_flies_out_of_the_chase_range() {
        let fixture = set_up();
        let flyer = fixture.enemy_in_air(AIR_RANGE + 1.5);
        fixture.mob.start();
        fixture.run_frames(3);
        assert!(fixture.target_is(&flyer));

        flyer.set_position(Vector3::new(
            AIR_RANGE * AIR_CHASE_RANGE_MULTIPLIER + 3.0,
            AERIAL_MOB_INIT_HEIGHT,
            0.0,
        ));
        fixture.run_frames(1);

        assert!(fixture.mob.parent.is_in_state::<IdleState>());
    }

    #[test]
    fn leaves_a_ground_fight_when_an_air_enemy_arrives() {
        let fixture = set_up();
        fixture.enemy_on_ground(TOWER_RADIUS + TARGET_RADIUS + 0.2);
        fixture.mob.start();
        fixture.run_frames(3);
        assert!(fixture.mob.parent.is_in_state::<AttackState>());

        let flyer = fixture.enemy_in_air(4.0);
        fixture.run_frames(frames_past_one_detection());

        assert!(fixture.target_is(&flyer));
    }
}
