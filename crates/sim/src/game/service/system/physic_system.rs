//! Port of `J/game/service/system/PhysicSystem.java`.
//!
//! **Deterministic pair order.** Java collects the colliding pairs in a `HashSet<Pair>` and
//! `Pair` orients its two objects by identity hash code, so both the order the pairs are
//! resolved in and which object is `a` change from run to run (the Java river test documents a
//! bank slide that comes out 1.43 or 1.55 depending on it). The port keeps the pairs in a `Vec`
//! in the order they are found: every candidate pair `(i, j)` with `i < j` in the order of
//! the active object list, then every `(water cell, ground body)` pair in the order of the water
//! cells and then the bodies. `a` is always the earlier object. The pairs are unique without a
//! set: the candidate loop forms each pair once and a water cell is never a candidate. Any one of
//! Java's orders is a valid Java run, so this changes no rule, only removes the randomness.

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use tracing::error;

use super::game_system::GameSystem;
use crate::game::config::game_config;
use crate::game::domain::map::terrain::Terrain;
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::mob::{Mob, complete_death};
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::component::physic::collider::ColliderRef;
use crate::game::domain::object::component::physic::rigid_body::RigidBody;
use crate::game::domain::object::component::physic::water_barrier::WaterBarrier;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;
use crate::game::util::collision_checker;
use crate::game::util::collision_system::CollisionSystem;
use crate::game::util::panics::panic_message;

const SAME_PLACE_THRESHOLD: f32 = 1e-6;

#[derive(Default)]
pub struct PhysicSystem {
    // Objects whose collision handling already failed once, by id.
    failed_collision_objects: HashSet<i32>,
    collided_pairs: Vec<(GameObjectRef, GameObjectRef)>,
    // Scratch list reused across frames: the broad phase fills it once per call with the objects
    // that can actually take part in a collision, so the pair loop never has to re-derive
    // per-object data.
    collision_candidates: Vec<GameObjectRef>,
    // The river cells found by the same broad phase, kept apart from the candidates: see
    // calculate_water_collisions.
    water_barriers: Vec<GameObjectRef>,
}

impl PhysicSystem {
    pub fn new() -> Self {
        Self::default()
    }

    /// Water is kept out of the pair loop below. A river cell is tested only against ground
    /// bodies, so the 8 cells never meet a flyer, a projectile, a drop, an explosion or a magic
    /// body, and the cell pairs with each other and with the map wall are never formed.
    fn calculate_water_collisions(&mut self) {
        for water in &self.water_barriers {
            for body in &self.collision_candidates {
                if Self::is_ground_body(body) && collision_checker::is_colliding(water, body) {
                    self.collided_pairs.push((water.clone(), body.clone()));
                }
            }
        }
    }

    /// A body that water stops: alive, not dying, with hp, and below the aerial height. A dying
    /// body is already falling to the ground and is left alone, as it is by every other
    /// collision.
    fn is_ground_body(game_object: &GameObject) -> bool {
        !game_object.is_destroyed()
            && !game_object.is_dying()
            && game_object.get_position().y < game_config::AERIAL_STANDARD_HEIGHT
            && game_object.has_component::<dyn Damageable>()
    }

    fn handle_collisions(&mut self, game_context: &GameContext, game_objects: &[GameObjectRef]) {
        self.calculate_collisions(game_objects);
        self.apply_collisions_responses(game_context);
    }

    fn calculate_collisions(&mut self, game_objects: &[GameObjectRef]) {
        self.collect_collision_candidates(game_objects);

        for (i, a) in self.collision_candidates.iter().enumerate() {
            for b in &self.collision_candidates[i + 1..] {
                if collision_checker::is_colliding(a, b) {
                    self.collided_pairs.push((a.clone(), b.clone()));
                }
            }
        }
        self.calculate_water_collisions();
    }

    // Both predicates are pure and nothing in the pair loop changes an object's status or
    // components, so testing each object once is equivalent to testing it again for every pair
    // it appears in. The candidate list keeps the source order.
    fn collect_collision_candidates(&mut self, game_objects: &[GameObjectRef]) {
        self.collision_candidates.clear();
        self.water_barriers.clear();
        for game_object in game_objects {
            if !Self::is_collidable(game_object) {
                continue;
            }
            if !game_object.has_component::<dyn Collidable>() {
                continue;
            }
            if game_object.has_component::<WaterBarrier>() {
                self.water_barriers.push(game_object.clone());
                continue;
            }
            self.collision_candidates.push(game_object.clone());
        }
    }

    // a dying object only falls down, it neither pushes nor gets hit by anything
    fn is_collidable(game_object: &GameObject) -> bool {
        !game_object.is_destroyed() && !game_object.is_dying()
    }

    // Two passes. Bodies push each other first, and the immovable edges (map wall, river banks)
    // answer last, so an edge sees the velocity the crowd has added this frame and cancels all of
    // the part that points into it. With one pass, a push added after the edge had answered
    // would leak through, and a crowd leaning on a bank could carry a body over it.
    fn apply_collisions_responses(&self, game_context: &GameContext) {
        self.apply_collisions_responses_pass(game_context, false);
        self.apply_collisions_responses_pass(game_context, true);
    }

    fn apply_collisions_responses_pass(&self, game_context: &GameContext, edge_pass: bool) {
        for (a, b) in &self.collided_pairs {
            let rigid_body_a = a.get_component::<RigidBody>();
            let rigid_body_b = b.get_component::<RigidBody>();

            let colliders_a: Vec<ColliderRef> = a
                .get_colliders()
                .into_iter()
                .filter(|collider| collider.is_not_trigger())
                .collect();
            let colliders_b: Vec<ColliderRef> = b
                .get_colliders()
                .into_iter()
                .filter(|collider| collider.is_not_trigger())
                .collect();

            for collider_a in &colliders_a {
                for collider_b in &colliders_b {
                    let involves_edge =
                        collider_a.as_edge().is_some() || collider_b.as_edge().is_some();
                    if involves_edge != edge_pass {
                        continue;
                    }

                    if !collider_a.is_colliding_wish(collider_b.as_colliderable()) {
                        continue;
                    }

                    let inv_mass_a = collider_a.get_inv_mass();
                    let inv_mass_b = collider_b.get_inv_mass();

                    let Some(normal) =
                        Self::get_normalized_displacement(game_context, collider_a, collider_b)
                    else {
                        continue;
                    };

                    let relative_velocity = collider_a
                        .get_velocity()
                        .subtract(collider_b.get_velocity());
                    let separating_velocity = relative_velocity.dot(normal);

                    // already moving apart
                    if separating_velocity > 0.0 {
                        continue;
                    }

                    // the reflected amount
                    let restitution = 1.0_f32; // coefficient of restitution
                    let total_inv_mass = inv_mass_a + inv_mass_b;
                    if total_inv_mass == 0.0 {
                        continue;
                    }

                    let mut impulse_mag =
                        -(1.0 + restitution) * separating_velocity / total_inv_mass;
                    // Dynamic bodies keep the existing capped response so crowds do not explode
                    // apart. Map edges are immovable walls, however, and need the full impulse to
                    // cancel fast movement such as a coward's panic flee.
                    if !involves_edge {
                        impulse_mag = impulse_mag.clamp(-1.0, 1.0);
                    }

                    let impulse = normal.multiply(impulse_mag);
                    if inv_mass_a > 0.0 {
                        if let Some(rigid_body_a) = &rigid_body_a {
                            rigid_body_a.add_velocity(impulse.multiply(inv_mass_a));
                        }
                    }
                    if inv_mass_b > 0.0 {
                        if let Some(rigid_body_b) = &rigid_body_b {
                            rigid_body_b.add_velocity(impulse.multiply(-inv_mass_b));
                        }
                    }
                }
            }
        }
    }

    fn get_normalized_displacement(
        game_context: &GameContext,
        a: &ColliderRef,
        b: &ColliderRef,
    ) -> Option<Vector3> {
        let displacement = a.get_displacement(b.as_ref())?;

        if displacement.z.abs() <= SAME_PLACE_THRESHOLD
            && displacement.x.abs() <= SAME_PLACE_THRESHOLD
        {
            return Some(Vector3::random_unit_vector(&mut **game_context.rng()));
        }

        Some(displacement.normalize())
    }

    fn handle_collision(a: &GameObjectRef, b: &GameObjectRef) {
        for collidable in a.get_components::<dyn Collidable>() {
            collidable.on_collision(b);
        }
        for collidable in b.get_components::<dyn Collidable>() {
            collidable.on_collision(a);
        }

        // Map walls still receive the general collision above, but they are
        // boundaries rather than enemies that can be attacked.
        if Self::is_same_side(a, b)
            || a.get_type() == PrefabType::Wall
            || b.get_type() == PrefabType::Wall
        {
            return;
        }

        // a friendly reaction above may have destroyed one of the two objects
        if a.is_destroyed() || b.is_destroyed() {
            return;
        }

        for collidable in a.get_components::<dyn Collidable>() {
            collidable.on_collision_with_enemy(b);
        }
        for collidable in b.get_components::<dyn Collidable>() {
            collidable.on_collision_with_enemy(a);
        }
    }

    fn is_same_side(a: &GameObject, b: &GameObject) -> bool {
        a.get_master() == b.get_master() && b.get_master() != Master::None
    }

    // apply rigidbody velocity and clear velocity
    fn on_update_end(&mut self, game_objects: &[GameObjectRef], terrain: &Terrain) {
        let has_water = !terrain.is_empty();
        for game_object in game_objects {
            Self::handle_applying_rigid_body(game_object);
            Self::handle_applying_z_physics(game_object);
            if has_water {
                Self::handle_drowning(game_object, terrain);
            }
        }
        self.collided_pairs.clear();
    }

    fn handle_drowning(game_object: &GameObject, terrain: &Terrain) {
        let position = game_object.get_position();
        if position.y > 0.0 || !terrain.is_water_at(position) || !Self::is_collidable(game_object) {
            return;
        }
        if !game_object
            .get_component::<RigidBody>()
            .is_some_and(|body| body.get_mass() >= 0)
        {
            return;
        }
        if let Some(mob) = game_object.get_component::<dyn Mob>() {
            // 익사는 피해 판정 없이 일반 사망 효과를 실행한다.
            mob.mob_base().set_hp(0);
            game_object.apply_update();
            complete_death(mob.as_ref());
        }
    }

    fn handle_applying_rigid_body(game_object: &GameObject) {
        if let Some(rigid_body) = game_object.get_component::<RigidBody>() {
            rigid_body.apply_velocity();
        }
    }

    fn handle_applying_z_physics(game_object: &GameObject) {
        let Some(z_physics) = game_object.get_component::<ZPhysics>() else {
            return;
        };
        if z_physics.can_hover() {
            z_physics.apply_hover();
        } else {
            z_physics.apply_z_force();
        }
    }
}

impl CollisionSystem for PhysicSystem {
    fn check_and_handle_collisions(&mut self, _game_objects: &[GameObjectRef]) {
        for (a, b) in &self.collided_pairs {
            if a.is_destroyed() || b.is_destroyed() {
                continue;
            }

            // Water only pushes. Neither side hears about it, so no handler can react to a bank.
            if a.has_component::<WaterBarrier>() || b.has_component::<WaterBarrier>() {
                continue;
            }

            // A collision handler that panics skips this pair instead of ending the match;
            // reported once per object so a pair that keeps failing does not flood the log.
            let result = catch_unwind(AssertUnwindSafe(|| Self::handle_collision(a, b)));
            let Err(payload) = result else {
                continue;
            };
            if self.failed_collision_objects.insert(a.get_id()) {
                error!(
                    "[Physic] collision handling failed, pair skipped; a: {} {:?}, b: {} {:?}: {}",
                    a.get_id(),
                    a.get_type(),
                    b.get_id(),
                    b.get_type(),
                    panic_message(payload.as_ref())
                );
            }
        }
    }
}

impl GameSystem for PhysicSystem {
    fn update(&mut self, game_context: &GameContext) {
        let game_objects = game_context.get_active_game_objects();
        self.handle_collisions(game_context, &game_objects);
        self.check_and_handle_collisions(&game_objects);
        // deliberately re-read: collision handlers, and the out-of-bounds destroy inside
        // set_position, can remove objects mid-frame, so the velocity pass wants the fresher list
        // rather than the one the broad phase started from
        self.on_update_end(
            &game_context.get_active_game_objects(),
            game_context.get_terrain(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component_interfaces;
    use crate::game::domain::object::component::component::{Component, ComponentBase};
    use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
    use std::cell::RefCell;
    use std::rc::Rc;

    // PhysicSystemFriendlyCollisionTest

    struct CollisionRecorder {
        base: ComponentBase,
        every_collision: RefCell<Vec<i32>>,
        enemy_collisions: RefCell<Vec<i32>>,
    }

    impl Collidable for CollisionRecorder {
        fn on_collision(&self, other_object: &GameObjectRef) {
            self.every_collision
                .borrow_mut()
                .push(other_object.get_id());
        }

        fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
            self.enemy_collisions
                .borrow_mut()
                .push(other_object.get_id());
        }
    }

    impl Component for CollisionRecorder {
        fn base(&self) -> &ComponentBase {
            &self.base
        }

        component_interfaces!(Collidable);
    }

    fn overlapping_object(
        context: &GameContext,
        master: Master,
    ) -> (GameObjectRef, Rc<CollisionRecorder>) {
        let game_object = context.spawn(master, PrefabType::ElectricSlime, Vector3::ZERO);
        let recorder = Rc::new(CollisionRecorder {
            base: ComponentBase::new(&game_object),
            every_collision: RefCell::new(Vec::new()),
            enemy_collisions: RefCell::new(Vec::new()),
        });
        game_object.add_component(recorder.clone());
        game_object.add_collider(CircleCollider::new(&game_object, 1.0, true));
        game_object.flush_components();
        context
            .get_game_session_data()
            .push_game_object(game_object.clone());
        (game_object, recorder)
    }

    #[test]
    fn friendly_pair_only_receives_the_all_collision_callback() {
        let context = GameContext::for_test();
        let (a_object, a) = overlapping_object(&context, Master::LeftPlayer);
        let (b_object, b) = overlapping_object(&context, Master::LeftPlayer);

        PhysicSystem::new().update(&context);

        assert_eq!(*a.every_collision.borrow(), [b_object.get_id()]);
        assert_eq!(*b.every_collision.borrow(), [a_object.get_id()]);
        assert!(a.enemy_collisions.borrow().is_empty());
        assert!(b.enemy_collisions.borrow().is_empty());
    }

    #[test]
    fn enemy_pair_receives_both_callbacks() {
        let context = GameContext::for_test();
        let (a_object, a) = overlapping_object(&context, Master::LeftPlayer);
        let (b_object, b) = overlapping_object(&context, Master::RightPlayer);

        PhysicSystem::new().update(&context);

        assert_eq!(*a.every_collision.borrow(), [b_object.get_id()]);
        assert_eq!(*a.enemy_collisions.borrow(), [b_object.get_id()]);
        assert_eq!(*b.every_collision.borrow(), [a_object.get_id()]);
        assert_eq!(*b.enemy_collisions.borrow(), [a_object.get_id()]);
    }
}
