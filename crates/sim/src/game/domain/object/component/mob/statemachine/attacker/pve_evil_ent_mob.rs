//! Port of `J/game/domain/object/component/mob/statemachine/attacker/PveEvilEntMob.java`.
//!
//! The PVE boss version of the card's EvilEnt. The three arm attacks, the grab and the fire fist
//! are inherited unchanged; this class pins the ent in place, ends it as an objective, and keeps
//! its aggro on the closest enemy. It never walks, so everything it can hit has to be inside
//! attack_range and sub_attack_range measured from where the scenario installed it. Unlike a unit
//! it leaves no element field where it dies.
//!
//! Aggro follows distance. A mob keeps the target it picked until that target dies or leaves its
//! range, and this boss picks its first target when the match starts, when the player is the only
//! enemy on the field. With attack_range covering the whole arena it then punched the player
//! until the player died, while every unit the player summoned stood closer. Every second it now
//! looks for the closest enemy again, so units draw the punches and the grab, and the player is
//! only hit when nothing else is left.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, BehaviorMob};
use super::evil_ent_mob::{AsEvilEntMob, EvilEntMob};
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::detector::detector::DETECTING_INTERVAL;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::pve::pve_objective_target::PveObjectiveTarget;

const STATIONARY_SPEED: f32 = 0.0;

pub struct PveEvilEntMob {
    parent: EvilEntMob,
    retarget_timer: Cell<f32>,
}

impl PveEvilEntMob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
        projectile_speed: f32,
        sub_damage: i32,
        sub_attack_range: f32,
        sub_attack_interval: f32,
        pull_mass_limit: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| Self {
            parent: EvilEntMob::build(
                game_object,
                this,
                max_hp,
                STATIONARY_SPEED,
                target_mask,
                damage,
                attack_interval,
                attack_range,
                projectile_speed,
                sub_damage,
                sub_attack_range,
                sub_attack_interval,
                pull_mass_limit,
            ),
            retarget_timer: Cell::new(0.0),
        })
    }

    fn behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }

    /// `update()`.
    pub fn update(&self) {
        self.retarget_closest_enemy();
        self.parent.update();
    }

    // Skipped while the grab arm or the fire fist is out: both hold the victim they started on.
    fn retarget_closest_enemy(&self) {
        let mob = self.behavior_mob();
        let Some(target) = mob.get_target() else {
            return;
        };
        if self.parent.is_in_grab_sequence() {
            return;
        }

        let delta_time = mob
            .mob_base()
            .component_base()
            .game_context()
            .get_delta_time();
        self.retarget_timer
            .set(self.retarget_timer.get() + delta_time);
        if self.retarget_timer.get() < DETECTING_INTERVAL as f32 {
            return;
        }
        self.retarget_timer.set(0.0);

        let detector = mob.get_detector();
        let Some(closest) = detector.detect(&mob.game_object()) else {
            return;
        };
        if Rc::ptr_eq(&closest, &target) || !mob.is_valid_target(Some(&closest)) {
            return;
        }
        mob.set_target_radius(
            closest
                .get_first_circle_collider()
                .and_then(|collider| collider.as_circle().map(CircleCollider::get_radius))
                .unwrap_or(0.0),
        );
        mob.set_target(Some(closest));
    }
}

impl PveObjectiveTarget for PveEvilEntMob {
    fn is_terminal(&self) -> bool {
        self.behavior_mob().game_object().is_destroyed() || Mob::get_hp(self) <= 0
    }
}

// ---- the component impls ----

impl AsBehaviorMob for PveEvilEntMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

impl AsEvilEntMob for PveEvilEntMob {
    fn as_evil_ent_mob(&self) -> &EvilEntMob {
        &self.parent
    }
}

impl Component for PveEvilEntMob {
    fn base(&self) -> &ComponentBase {
        self.behavior_mob().mob_base().component_base()
    }

    fn start(&self) {
        self.behavior_mob().start();
    }

    fn update(&self) {
        PveEvilEntMob::update(self);
    }

    fn on_destroy(&self) {
        self.behavior_mob().on_destroy();
    }

    crate::behavior_mob_interfaces!(PveObjectiveTarget);
}

impl Mob for PveEvilEntMob {
    fn mob_base(&self) -> &MobBase {
        self.behavior_mob().mob_base()
    }

    fn on_death(&self) {
        self.behavior_mob().on_death();
    }
}

crate::impl_mob_damageable!(PveEvilEntMob);
crate::impl_mob_traits!(PveEvilEntMob, objective_target);
crate::impl_behavior_mob_traits!(PveEvilEntMob);

/// The parts of `PveEvilEntPrefabInitializerTest` that exercise the mob. The prefab initializers
/// are not in this branch, so the boss and the card ent are built by hand with the components
/// `PveEvilEntPrefabInitializer` and `EvilEntPrefabInitializer` add.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::attack_info::AttackInfo;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
    use crate::game::domain::object::component::physic::collidable::Collidable;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::physic::z_physics::ZPhysics;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::game_object::GameObjectRef;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::pve::pve_objective_target;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

    const TICK_SEC: f32 = 0.05;
    const PLAYER_RADIUS: f32 = 1.0;
    // The arena is x 0..18; the boss stands at x = 14 and the player at x = 1.
    const BOSS_POSITION: Vector3 = Vector3::new(14.0, 0.0, 5.0);
    const PLAYER_POSITION: Vector3 = Vector3::new(1.0, 0.0, 5.0);

    struct EntParameters {
        hp: i32,
        attack_range: f32,
        sub_attack_range: f32,
    }

    const PVE_ENT: EntParameters = EntParameters {
        hp: 3000,
        attack_range: 20.0,
        sub_attack_range: 20.0,
    };

    const CARD_RANGES: EntParameters = EntParameters {
        hp: 3000,
        attack_range: 5.0,
        sub_attack_range: 6.0,
    };

    fn set_up() -> Rc<GameContext> {
        let context = context();
        context.set_delta_time(TICK_SEC);
        context
    }

    /// What `PveEvilEntPrefabInitializer.initialize` adds, followed by the flush.
    fn new_boss(context: &Rc<GameContext>, parameters: &EntParameters) -> GameObjectRef {
        let boss = detached(
            context,
            Master::RightPlayer,
            PrefabType::PveEvilEnt,
            BOSS_POSITION,
        );
        boss.set_status(Status::Idle);
        boss.add_component(RigidBody::new(&boss, 10));
        boss.add_component(ZPhysics::new(&boss));
        // A trigger collider, like the other PVE bosses: nothing can push the boss off its spot.
        boss.add_collider(CircleCollider::new(&boss, 1.2, true));
        boss.set_elements([ElementType::Nature, ElementType::Fire]);
        boss.add_component(CommonEffectReceiver::new(&boss));
        boss.add_component(PveEvilEntMob::new(
            &boss,
            parameters.hp,
            TargetMask::Any.bit(),
            9,
            1.8,
            parameters.attack_range,
            14.0,
            28,
            parameters.sub_attack_range,
            12.0,
            5.0,
        ));
        boss.flush_components();
        context
            .get_game_session_data()
            .push_game_object(boss.clone());
        boss
    }

    /// Java's TargetDummy: a BehaviorMob that is never started.
    fn new_target(
        context: &Rc<GameContext>,
        prefab_type: PrefabType,
        position: Vector3,
        with_body: bool,
    ) -> GameObjectRef {
        let target = detached(context, Master::LeftPlayer, prefab_type, position);
        target.set_status(Status::Idle);
        target.add_collider(CircleCollider::new(&target, PLAYER_RADIUS, false));
        if with_body {
            target.add_component_immediately(RigidBody::new(&target, 1));
        }
        target.add_component_immediately(BehaviorMob::new(
            &target,
            1000,
            0.0,
            TargetMask::Any.bit(),
            0.0,
            0.0,
            None,
        ));
        target.flush_components();
        context
            .get_game_session_data()
            .push_game_object(target.clone());
        target
    }

    /// Ticks the boss and every other object in the session, like the game loop does.
    fn tick(context: &GameContext, frames: usize) {
        for _ in 0..frames {
            for object in context.get_game_session_data().game_objects_snapshot() {
                for component in object.get_all_components() {
                    component.update();
                }
            }
        }
    }

    fn health_mob(game_object: &GameObject) -> Rc<dyn Mob> {
        game_object.get_component::<dyn Mob>().unwrap()
    }

    fn spawned_death_field(context: &GameContext) -> bool {
        context
            .get_game_session_data()
            .game_objects_to_add_snapshot()
            .iter()
            .any(|object| {
                matches!(
                    object.get_type(),
                    PrefabType::FireField | PrefabType::LeafField
                )
            })
    }

    #[test]
    fn is_stationary_and_is_the_health_mob_the_installer_finds() {
        let context = set_up();
        let boss = new_boss(&context, &PVE_ENT);
        new_target(&context, PrefabType::Player, PLAYER_POSITION, false);

        tick(&context, 20 * 30);

        assert_eq!(boss.get_position().x, BOSS_POSITION.x);
        assert_eq!(boss.get_position().z, BOSS_POSITION.z);
        let mob = health_mob(&boss);
        assert!(boss.get_component::<PveEvilEntMob>().is_some());
        assert_eq!(mob.get_speed().borrow().total(), 0.0);
        assert_eq!(mob.get_max_hp(), 3000);
        assert!(!boss.get_components::<dyn Collidable>().is_empty());
        assert!(boss.get_element().native_has(ElementType::Nature));
        assert!(boss.get_element().native_has(ElementType::Fire));
    }

    #[test]
    fn max_hp_override_applies() {
        let context = set_up();
        let mob = health_mob(&new_boss(&context, &PVE_ENT));

        mob.override_max_hp(400);

        assert_eq!(mob.get_max_hp(), 400);
        assert_eq!(mob.get_hp(), 400);
    }

    #[test]
    fn destroyed_boss_is_terminal_and_leaves_no_death_field() {
        let context = set_up();
        let boss = new_boss(&context, &PVE_ENT);
        assert!(!pve_objective_target::is_terminal(Some(&boss)));

        health_mob(&boss).apply_damage(AttackInfo::new(5000, ElementType::None));

        assert!(boss.is_destroyed());
        assert!(pve_objective_target::is_terminal(Some(&boss)));
        assert!(!spawned_death_field(&context));
    }

    #[test]
    fn hp_percent_trigger_reads_the_boss_hp() {
        let context = set_up();
        let mob = health_mob(&new_boss(&context, &PVE_ENT));

        mob.apply_damage(AttackInfo::new(1500, ElementType::None));

        assert_eq!(mob.get_hp(), 1500);
        assert_eq!(mob.get_hp() as f32 / mob.get_max_hp() as f32, 0.5);
    }

    #[test]
    fn punches_the_player_from_x14_when_the_range_covers_the_arena() {
        let context = set_up();
        let boss = new_boss(&context, &PVE_ENT);
        let player = new_target(&context, PrefabType::Player, PLAYER_POSITION, false);
        let player_mob = health_mob(&player);

        tick(&context, 20 * 10);

        assert!(player_mob.get_hp() < player_mob.get_max_hp());
        assert_eq!(boss.get_position().x, BOSS_POSITION.x);
    }

    #[test]
    fn the_card_unit_ranges_do_not_reach_across_the_arena() {
        // evil_ent attack_range 5 and sub_attack_range 6: 13 apart minus the 1.0 player radius
        // is 12 of open ground, so a stationary boss with those values never fires.
        let context = set_up();
        new_boss(&context, &CARD_RANGES);
        let player = new_target(&context, PrefabType::Player, PLAYER_POSITION, false);
        let player_mob = health_mob(&player);

        tick(&context, 20 * 30);

        assert_eq!(player_mob.get_hp(), player_mob.get_max_hp());
    }

    #[test]
    fn drags_a_player_unit_across_the_arena_and_hits_it_with_the_fire_fist() {
        let context = set_up();
        new_boss(&context, &PVE_ENT);
        let unit = new_target(
            &context,
            PrefabType::RockSlime,
            Vector3::new(2.0, 0.0, 5.0),
            true,
        );
        let unit_mob = health_mob(&unit);

        tick(&context, 20 * 16); // the first grab charge arrives after sub_attack_interval (12 s)

        assert!(unit.get_position().x > 10.0, "{:?}", unit.get_position());
        assert!(unit_mob.get_hp() < unit_mob.get_max_hp() - 9);
    }

    #[test]
    fn switches_its_punches_to_a_unit_that_appears_closer_than_the_player() {
        let context = set_up();
        new_boss(&context, &PVE_ENT);
        let player = new_target(&context, PrefabType::Player, PLAYER_POSITION, false);
        let player_mob = health_mob(&player);

        tick(&context, 20 * 4); // alone on the field, the boss locks on the player
        let player_hp_when_the_unit_appears = player_mob.get_hp();
        assert!(player_hp_when_the_unit_appears < player_mob.get_max_hp());

        let unit = new_target(
            &context,
            PrefabType::RockSlime,
            Vector3::new(10.0, 0.0, 5.0),
            false,
        );
        let unit_mob = health_mob(&unit);
        tick(&context, 20 * 12);

        assert!(unit_mob.get_hp() < unit_mob.get_max_hp());
        // One more punch can land before the next once-a-second look for a closer enemy, no more.
        assert!(player_mob.get_hp() >= player_hp_when_the_unit_appears - 9);
    }

    #[test]
    fn returns_to_the_player_when_the_units_are_gone() {
        let context = set_up();
        new_boss(&context, &PVE_ENT);
        let player = new_target(&context, PrefabType::Player, PLAYER_POSITION, false);
        let player_mob = health_mob(&player);
        let unit = new_target(
            &context,
            PrefabType::RockSlime,
            Vector3::new(10.0, 0.0, 5.0),
            false,
        );

        tick(&context, 20 * 3);
        assert_eq!(player_mob.get_hp(), player_mob.get_max_hp());

        unit.set_status(Status::Destroyed);
        context.get_game_session_data().remove_game_object(&unit);
        tick(&context, 20 * 6);

        assert!(player_mob.get_hp() < player_mob.get_max_hp());
    }

    #[test]
    fn card_evil_ent_keeps_its_combat_component_without_a_death_field() {
        let context = set_up();
        // What EvilEntPrefabInitializer.initialize adds, followed by the flush.
        let ent = detached(
            &context,
            Master::RightPlayer,
            PrefabType::EvilEnt,
            BOSS_POSITION,
        );
        ent.add_component(RigidBody::new(&ent, 10));
        ent.add_component(ZPhysics::new(&ent));
        ent.add_collider(CircleCollider::new(&ent, 1.2, false));
        ent.add_component(EvilEntMob::new(
            &ent,
            180,
            0.45,
            TargetMask::Any.bit(),
            9,
            1.8,
            5.0,
            14.0,
            28,
            6.0,
            12.0,
            5.0,
        ));
        ent.set_elements([ElementType::Nature, ElementType::Fire]);
        ent.add_component(CommonEffectReceiver::new(&ent));
        ent.flush_components();

        let mob = health_mob(&ent);
        assert!(ent.get_component::<EvilEntMob>().is_some());
        assert!(ent.get_component::<PveEvilEntMob>().is_none());
        assert_eq!(mob.get_speed().borrow().total(), 0.45);
        assert!(ent.get_component::<dyn PveObjectiveTarget>().is_none());
        mob.apply_damage(AttackInfo::new(5000, ElementType::None));
        assert!(ent.is_destroyed());
        assert!(!spawned_death_field(&context));
    }
}
