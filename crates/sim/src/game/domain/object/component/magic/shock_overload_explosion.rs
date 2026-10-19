//! Port of `J/game/domain/object/component/magic/ShockOverloadExplosion.java`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::explode::Explode;
use super::{can_attack, create_projection_between_positions, java_round};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob_status_hooks::AreaExplode;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::{Effect, Status};
use crate::game::util::interval_timer::IntervalTimer;

pub struct ShockOverloadExplosion {
    explode: Explode,
    marked_targets: RefCell<Vec<GameObjectRef>>,
    primary_exploded: Cell<bool>,
}

impl ShockOverloadExplosion {
    pub(crate) const SECONDARY_DELAY: f32 = 1.0;
    pub(crate) const SECONDARY_RADIUS_MULTIPLIER: f32 = 0.5;
    pub(crate) const SECONDARY_DAMAGE_MULTIPLIER: f32 = 0.5;
    const SECONDARY_EFFECT_DURATION: f32 = 0.8;
    const SECONDARY_EFFECT_TYPE: &'static str = "ShockOverloadSecondary";

    pub fn new(game_object: &GameObject, damage: i32, radius: f32) -> Rc<Self> {
        Rc::new(Self {
            explode: Explode::build(game_object, damage, radius, Explode::EXPLODE_DELAY),
            marked_targets: RefCell::new(Vec::new()),
            primary_exploded: Cell::new(false),
        })
    }

    fn explode_primary(&self) {
        let game_object = self.game_object();
        let targets = self
            .game_context()
            .overlap_sphere_all_of(&game_object, self.explode.radius);
        for target in targets {
            if Rc::ptr_eq(&target, &game_object)
                || !can_attack(&game_object, &target)
                || target.get_components::<dyn Damageable>().is_empty()
            {
                continue;
            }
            self.explode.handle_game_object(&target);
            self.marked_targets.borrow_mut().push(target.clone());
            target.add_effect(Effect::Shock);
        }
    }

    fn explode_marked_targets(&self) {
        let game_object = self.game_object();
        let context = self.game_context();
        let secondary_damage = 1.max(java_round(
            self.explode.damage as f32 * Self::SECONDARY_DAMAGE_MULTIPLIER,
        ));
        let secondary_radius = self.explode.radius * Self::SECONDARY_RADIUS_MULTIPLIER;
        let secondary_attack =
            AttackInfo::with_elements(secondary_damage, game_object.element_total())
                .with_attacker(&game_object);

        let marked_targets = self.marked_targets.borrow().clone();
        for marked_target in marked_targets {
            marked_target.remove_effect(Effect::Shock);
            if marked_target.is_destroyed() {
                continue;
            }
            let center = marked_target.get_position();
            create_projection_between_positions(
                &context,
                center,
                center,
                Self::SECONDARY_EFFECT_TYPE,
                Self::SECONDARY_EFFECT_DURATION,
            );
            for affected in context
                .get_physics()
                .overlap_sphere_all(center, secondary_radius)
            {
                if !can_attack(&game_object, &affected) {
                    continue;
                }
                let damageables = affected.get_components::<dyn Damageable>();
                if damageables.is_empty() {
                    continue;
                }
                affected.set_status(Status::Damaged);
                for damageable in damageables {
                    damageable.on_damaged(secondary_attack.clone());
                }
            }
        }
    }
}

impl AreaExplode for ShockOverloadExplosion {
    fn get_radius(&self) -> f32 {
        self.explode.get_radius()
    }
}

impl Component for ShockOverloadExplosion {
    fn base(&self) -> &ComponentBase {
        Component::base(&self.explode)
    }

    fn start(&self) {
        self.explode.start();
    }

    fn update(&self) {
        if !self.explode.is_running.get() {
            return;
        }
        let delta_time = self.game_context().get_delta_time();
        self.explode
            .counter
            .set(self.explode.counter.get() + delta_time);

        if !self.primary_exploded.get() {
            if self.explode.counter.get() < self.explode.delay {
                return;
            }
            self.explode_primary();
            self.primary_exploded.set(true);
            self.explode.counter.set(IntervalTimer::carry_over(
                self.explode.counter.get(),
                self.explode.delay,
                delta_time,
            ));
            return;
        }

        if self.explode.counter.get() < Self::SECONDARY_DELAY {
            return;
        }
        self.explode_marked_targets();
        self.explode.is_running.set(false);
        self.game_object().destroy();
    }

    component_interfaces!(AreaExplode);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::service::game_context::GameContext;

    // J/.../component/magic/ShockOverloadExplosionTest.java
    struct Fixture {
        context: Rc<GameContext>,
        physics: Rc<FixedPhysics>,
        source: GameObjectRef,
        marked_target: GameObjectRef,
        marked_damageable: Rc<RecordingDamageable>,
        explosion: Rc<ShockOverloadExplosion>,
    }

    fn set_up() -> Fixture {
        let context = context();
        context.set_delta_time(0.5);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone());
        let source = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::ShockOverload,
            Vector3::ZERO,
        );
        source.set_element(ElementType::Lightning);
        let marked_target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        let marked_damageable = RecordingDamageable::new(&marked_target);
        marked_target.add_component_immediately(marked_damageable.clone());
        physics.objects.borrow_mut().push(marked_target.clone());
        let explosion = ShockOverloadExplosion::new(&source, 10, 4.0);
        Fixture {
            context,
            physics,
            source,
            marked_target,
            marked_damageable,
            explosion,
        }
    }

    #[test]
    fn primary_explosion_marks_exactly_the_enemies_it_damages_instead_of_stunning_them() {
        let fixture = set_up();

        fixture.explosion.update();

        let hits = fixture.marked_damageable.hits.borrow();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.damage, 10);
        assert_eq!(hits[0].0.attacker_id, fixture.source.get_id());
        assert!(fixture.marked_target.has_effect(Effect::Shock));
        assert!(!fixture.source.is_destroyed());
    }

    #[test]
    fn primary_explosion_skips_allies() {
        let fixture = set_up();
        let ally = detached(
            &fixture.context,
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        let ally_damageable = RecordingDamageable::new(&ally);
        ally.add_component_immediately(ally_damageable.clone());
        fixture.physics.objects.borrow_mut().insert(0, ally.clone());

        fixture.explosion.update();

        assert!(ally_damageable.hits.borrow().is_empty());
        assert!(!ally.has_effect(Effect::Shock));
        assert_eq!(fixture.marked_damageable.hits.borrow().len(), 1);
    }

    #[test]
    fn secondary_explosion_uses_current_target_position_and_reduced_damage_and_radius() {
        let fixture = set_up();
        let moved_position = Vector3::new(7.0, 0.0, 3.0);
        fixture.marked_target.set_position(moved_position);
        let nearby_enemy = detached(
            &fixture.context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            moved_position,
        );
        let nearby_damageable = RecordingDamageable::new(&nearby_enemy);
        nearby_enemy.add_component_immediately(nearby_damageable.clone());

        fixture.explosion.update();
        fixture.explosion.update();
        // the secondary pass asks the physics for the objects around the moved target
        *fixture.physics.objects.borrow_mut() = vec![nearby_enemy.clone()];
        fixture.explosion.update();

        assert!(!fixture.marked_target.has_effect(Effect::Shock));
        let projectiles = fixture.context.drain_events::<ProjectileDto>();
        assert_eq!(projectiles.len(), 1);
        assert_eq!(projectiles[0].r#type, "ShockOverloadSecondary");
        assert_eq!(projectiles[0].duration, 0.8);
        let hits = nearby_damageable.hits.borrow();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.damage, 5);
        assert_eq!(hits[0].0.element, [ElementType::Lightning].into());
        assert_eq!(hits[0].0.attacker_id, fixture.source.get_id());
        assert_eq!(fixture.physics.sphere_queries.get(), 2);
        assert!(fixture.source.is_destroyed());
    }

    #[test]
    fn destroyed_marked_target_does_not_create_a_secondary_explosion() {
        let fixture = set_up();
        fixture.explosion.update();
        fixture.marked_target.destroy();
        let queries_before = fixture.physics.sphere_queries.get();
        fixture.explosion.update();
        fixture.explosion.update();

        assert!(!fixture.marked_target.has_effect(Effect::Shock));
        assert_eq!(fixture.physics.sphere_queries.get(), queries_before);
        assert!(fixture.context.drain_events::<ProjectileDto>().is_empty());
        assert!(fixture.source.is_destroyed());
    }
}
