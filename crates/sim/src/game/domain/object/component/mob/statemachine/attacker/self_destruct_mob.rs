//! Port of `J/game/domain/object/component/mob/statemachine/attacker/SelfDestructMob.java`.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob::detector::target_relation;
use crate::game::domain::object::component::mob::mob::{Mob, MobBase};
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::mob::statemachine::state_machine_mob::State;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::util::source_key::SourceKey;

const ATTACK_THRESHOLD: f32 = 0.3;
const BURST_PROJECTION: &str = "WindSpiritBurst";
const BURST_DURATION: f32 = 0.5;

pub struct SelfDestructMob {
    parent: BehaviorMob,
    this: Weak<SelfDestructMob>,
    damage: i32,
    explosion_range: f32,
    explosion_altitude_threshold: f32,
    self_radius: Cell<f32>,
    is_exploded: Cell<bool>,
}

/// `getFirstCircleCollider().orElseThrow().getRadius()`.
fn first_circle_radius(game_object: &GameObject) -> f32 {
    game_object
        .get_first_circle_collider()
        .and_then(|collider| collider.as_circle().map(CircleCollider::get_radius))
        .expect("No value present")
}

impl SelfDestructMob {
    /// The eight-argument constructor: no explosion altitude (`Float.NaN`).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
        attack_range: f32,
        vertical_range_ignored: bool,
    ) -> Rc<Self> {
        Self::new_with_altitude_threshold(
            game_object,
            max_hp,
            speed,
            target_mask,
            damage,
            attack_interval,
            attack_range,
            vertical_range_ignored,
            f32::NAN,
        )
    }

    /// The nine-argument constructor. `attack_interval` is accepted and ignored, as in Java.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_altitude_threshold(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        _attack_interval: f32,
        attack_range: f32,
        vertical_range_ignored: bool,
        explosion_altitude_threshold: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            // Self-destruct mobs should commit as soon as they can collide, so they do not use
            // the shared attack interval or explosion radius as their attack-state trigger
            // distance.
            let parent = BehaviorMob::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                0.0,
                0.0,
                None,
                vertical_range_ignored,
            );
            parent.set_behavior(Some(Self::predicate(this.clone())));
            Self {
                parent,
                this: this.clone(),
                damage,
                explosion_range: attack_range,
                explosion_altitude_threshold,
                self_radius: Cell::new(0.0),
                is_exploded: Cell::new(false),
            }
        })
    }

    fn predicate(this: Weak<SelfDestructMob>) -> Behavior {
        Rc::new(move |target: &GameObjectRef| {
            let Some(mob) = target.get_component::<dyn Mob>() else {
                return false;
            };
            let Some(owner) = this.upgrade() else {
                return false;
            };

            // The target filtering based on ground/air is handled by the ClosestEnemyDetector
            // using targetMask; this predicate only checks that the target is a Mob and moves to
            // AttackingState.
            owner.parent.set_state(owner.attacking_state(mob));
            true
        })
    }

    /// `new AttackingState(target)`.
    pub fn attacking_state(&self, target: Rc<dyn Mob>) -> Rc<dyn State> {
        Rc::new(AttackingState::new(self.this.clone(), target))
    }

    /// `start()`.
    pub fn start(&self) {
        self.parent.start();
        let game_object = self.parent.game_object();
        self.self_radius.set(first_circle_radius(&game_object));
        self.parent
            .set_attack_range(self.self_radius.get() + ATTACK_THRESHOLD);
        game_object.draw_circle(
            Vector3::ZERO,
            self.explosion_range,
            GizmoCategory::AreaOfEffect,
        );
    }

    /// `update()`.
    pub fn update(&self) {
        self.parent.update();
        let game_object = self.parent.game_object();
        if !self.explosion_altitude_threshold.is_nan()
            && game_object.get_position().y <= self.explosion_altitude_threshold
        {
            self.explode();
            game_object.destroy();
        }
    }

    fn explode(&self) {
        if self.is_exploded.get() {
            return;
        }
        self.is_exploded.set(true);
        let game_object = self.parent.game_object();
        let position = game_object.get_position();
        projection::create_projection_from_object(
            &game_object.get_game_context(),
            &game_object,
            position,
            BURST_PROJECTION,
            BURST_DURATION,
        );
        let attack_info = AttackInfo::with_elements(self.damage, game_object.element_total())
            .with_attacker(&game_object);
        let targets = game_object
            .get_game_context()
            .get_physics()
            .overlap_sphere_all_of(&game_object, self.explosion_range);
        for target in targets {
            if Rc::ptr_eq(&target, &game_object)
                || !target.is_active()
                || !target_relation::can_attack(&game_object, &target)
            {
                continue;
            }
            if let Some(mob) = target.get_component::<dyn Mob>() {
                mob.on_damaged(attack_info.clone());
            }
        }
    }
}

// ---- states ----

pub struct AttackingState {
    owner: Weak<SelfDestructMob>,
    target: Rc<dyn Mob>,
    target_radius: Cell<f32>,
    start_pos: Cell<Vector3>,
}

impl AttackingState {
    pub fn new(owner: Weak<SelfDestructMob>, target: Rc<dyn Mob>) -> Self {
        Self {
            owner,
            target,
            target_radius: Cell::new(0.0),
            start_pos: Cell::new(Vector3::ZERO),
        }
    }
}

impl State for AttackingState {
    fn on_enter(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let game_object = owner.parent.game_object();
        if let Some(z_physics) = game_object.get_component::<ZPhysics>() {
            z_physics.lock_hover(SourceKey::of(self));
        }
        self.start_pos.set(game_object.get_position());
        self.target_radius
            .set(first_circle_radius(&self.target.mob_base().game_object()));
    }

    fn on_exit(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if let Some(z_physics) = owner.parent.game_object().get_component::<ZPhysics>() {
            z_physics.unlock_hover(SourceKey::of(self));
        }
    }

    fn on_update(&self) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let game_object = owner.parent.game_object();
        let target_object = self.target.mob_base().game_object();
        if target_object.is_destroyed() {
            owner.parent.set_idle();
            return;
        }

        // Move towards target
        let last_y = game_object.get_position().y;
        let start_pos = self.start_pos.get();
        let t = owner
            .parent
            .dive_progress(start_pos, target_object.get_position().y);

        let mut next_pos = Vector3::lerp(start_pos, target_object.get_position(), t);
        next_pos.set_y(last_y);
        game_object.set_position(next_pos);

        // Close enough to explode (fallback in case the collision event does not fire at once)
        if game_object
            .get_position()
            .distance(target_object.get_position())
            - self.target_radius.get() as f64
            - owner.self_radius.get() as f64
            <= ATTACK_THRESHOLD as f64
        {
            owner.explode();
            game_object.destroy();
        }
    }
}

// ---- the component impls ----

impl Collidable for SelfDestructMob {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        let game_object = self.parent.game_object();
        if other_object.get_component::<dyn Mob>().is_some()
            && target_relation::can_attack(&game_object, other_object)
        {
            self.explode();
            game_object.destroy();
        }
    }
}

impl AsBehaviorMob for SelfDestructMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

impl Component for SelfDestructMob {
    fn base(&self) -> &ComponentBase {
        self.parent.mob_base().component_base()
    }

    fn start(&self) {
        SelfDestructMob::start(self);
    }

    fn update(&self) {
        SelfDestructMob::update(self);
    }

    fn on_destroy(&self) {
        self.parent.on_destroy();
    }

    crate::behavior_mob_interfaces!(Collidable);
}

impl Mob for SelfDestructMob {
    fn mob_base(&self) -> &MobBase {
        self.parent.mob_base()
    }

    fn on_death(&self) {
        self.explode();
        self.parent.on_death();
    }

    // The blast belongs at the point of self-destruction, so an aerial self-destruct mob dies
    // where it was hit instead of drifting down and exploding on the ground.
    fn falls_on_death(&self) -> bool {
        false
    }
}

crate::impl_mob_damageable!(SelfDestructMob);
crate::impl_mob_traits!(SelfDestructMob);
crate::impl_behavior_mob_traits!(SelfDestructMob);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::config::game_config;
    use crate::game::domain::object::component::mob::detector::target_mask::TargetMask;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, TestMob, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::{Master, Status};
    use crate::game::service::game_context::GameContext;

    fn context_with_physics() -> (Rc<GameContext>, Rc<FixedPhysics>) {
        let context = context();
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        (context, physics)
    }

    fn object_with_mob(context: &GameContext, master: Master) -> GameObjectRef {
        let game_object = detached(context, master, PrefabType::WindSpirit, Vector3::ZERO);
        game_object.set_status(Status::Idle);
        game_object.add_component_immediately(TestMob::new(&game_object, 100, 1.0));
        game_object
    }

    fn damage_of(game_object: &GameObject) -> i32 {
        let mob = game_object.get_component::<TestMob>().unwrap();
        100 - mob.get_hp()
    }

    #[test]
    fn explosion_only_damages_active_enemies() {
        let (context, physics) = context_with_physics();
        let wind_spirit = object_with_mob(&context, Master::LeftPlayer);
        let ally = object_with_mob(&context, Master::LeftPlayer);
        let enemy = object_with_mob(&context, Master::RightPlayer);
        let destroyed_enemy = object_with_mob(&context, Master::RightPlayer);
        destroyed_enemy.set_status(Status::Destroyed);
        *physics.objects.borrow_mut() = vec![
            wind_spirit.clone(),
            ally.clone(),
            enemy.clone(),
            destroyed_enemy.clone(),
        ];

        let mob = SelfDestructMob::new(
            &wind_spirit,
            10,
            1.0,
            TargetMask::Any.bit(),
            7,
            1.0,
            2.0,
            true,
        );
        wind_spirit.add_component_immediately(mob.clone());
        Mob::on_death(mob.as_ref());

        assert_eq!(damage_of(&enemy), 7);
        assert_eq!(damage_of(&ally), 0);
        assert_eq!(damage_of(&destroyed_enemy), 0);
        assert_eq!(damage_of(&wind_spirit), 0);
    }

    #[test]
    fn same_altitude_target_is_intercepted_instead_of_producing_nan_position() {
        let (context, physics) = context_with_physics();

        let wind_spirit = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::WindSpirit,
            Vector3::new(4.0, game_config::AERIAL_MOB_INIT_HEIGHT, 4.0),
        );
        wind_spirit.add_collider(CircleCollider::new(&wind_spirit, 0.5, false));
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::BubbleSpirit,
            Vector3::new(6.0, game_config::AERIAL_MOB_INIT_HEIGHT, 4.0),
        );
        enemy.add_collider(CircleCollider::new(&enemy, 0.5, false));
        enemy.set_status(Status::Idle);

        let enemy_mob =
            SelfDestructMob::new(&enemy, 10, 1.0, TargetMask::Air.bit(), 0, 1.0, 1.0, true);
        enemy.add_component_immediately(enemy_mob.clone());
        *physics.objects.borrow_mut() = vec![enemy.clone()];

        let wind_spirit_mob = SelfDestructMob::new(
            &wind_spirit,
            10,
            1.0,
            TargetMask::Air.bit(),
            7,
            1.0,
            2.0,
            true,
        );
        wind_spirit.add_component_immediately(wind_spirit_mob.clone());
        wind_spirit_mob.start();
        wind_spirit_mob
            .parent
            .set_state(wind_spirit_mob.attacking_state(enemy_mob.clone()));

        wind_spirit_mob.update();

        assert!(!wind_spirit.get_position().has_nan());
        assert_eq!(wind_spirit.get_position().x, 6.0);
        assert!(enemy_mob.get_hp() < 10);
        assert!(wind_spirit.is_destroyed());
    }

    #[test]
    fn explodes_when_altitude_drops_to_configured_threshold() {
        use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
        use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;

        let (context, physics) = context_with_physics();

        let wind_spirit = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::WindSpirit,
            Vector3::new(0.0, 1.1, 0.0),
        );
        wind_spirit.set_status(Status::Idle);
        wind_spirit.add_collider(CircleCollider::new(&wind_spirit, 0.3, false));
        let enemy = object_with_mob(&context, Master::RightPlayer);
        *physics.objects.borrow_mut() = vec![wind_spirit.clone(), enemy.clone()];

        let wind_spirit_mob = SelfDestructMob::new_with_altitude_threshold(
            &wind_spirit,
            10,
            1.0,
            TargetMask::Air.bit(),
            7,
            1.0,
            2.0,
            true,
            1.0,
        );
        wind_spirit.add_component_immediately(wind_spirit_mob.clone());
        wind_spirit_mob.start();

        wind_spirit_mob.update();

        assert!(!wind_spirit.is_destroyed());
        assert_eq!(damage_of(&enemy), 0);
        assert!(context.drain_events::<ProjectileDto>().is_empty());

        wind_spirit.set_position(Vector3::new(0.0, 1.0, 0.0));
        wind_spirit_mob.update();

        assert!(wind_spirit.is_destroyed());
        assert_eq!(damage_of(&enemy), 7);
        let bursts = context.drain_events::<ProjectileDto>();
        assert_eq!(bursts.len(), 1);
        assert_eq!(bursts[0].r#type, BURST_PROJECTION);
        assert_eq!(bursts[0].duration, BURST_DURATION);
        assert!(matches!(
            &bursts[0].start,
            ProjectileTarget::Reference(source) if source.id == wind_spirit.get_id()
        ));
        assert!(matches!(
            &bursts[0].end,
            ProjectileTarget::Position(position) if position.y == 1.0
        ));
    }
}
