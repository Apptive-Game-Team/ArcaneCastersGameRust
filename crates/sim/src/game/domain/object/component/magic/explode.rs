//! Port of `J/game/domain/object/component/magic/Explode.java`.
//!
//! `WaterExplode` and `ShockOverloadExplosion` extend `Explode` in Java. They embed an `Explode`
//! here: [`Explode::update_with`] is the Java `update()` with `handleGameObject` supplied by the
//! caller, and `handle_game_object` / `handle_damageable` are the base implementations.

use std::cell::Cell;
use std::rc::Rc;

use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::debug::gizmo_category::GizmoCategory;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob_status_hooks::AreaExplode;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Status;

pub struct Explode {
    base: ComponentBase,
    pub(crate) damage: i32,
    pub(crate) radius: f32,
    pub(crate) delay: f32,
    pub(crate) is_running: Cell<bool>,
    pub(crate) counter: Cell<f32>,
    attack_info: AttackInfo,
}

impl Explode {
    pub const EXPLODE_DELAY: f32 = 0.5;
    pub const EXPLODE_RADIUS: f32 = 3.0;

    pub fn new(game_object: &GameObject, damage: i32) -> Rc<Self> {
        Self::with_radius_and_delay(
            game_object,
            damage,
            Self::EXPLODE_RADIUS,
            Self::EXPLODE_DELAY,
        )
    }

    pub fn with_radius(game_object: &GameObject, damage: i32, radius: f32) -> Rc<Self> {
        Self::with_radius_and_delay(game_object, damage, radius, Self::EXPLODE_DELAY)
    }

    pub fn with_radius_and_delay(
        game_object: &GameObject,
        damage: i32,
        radius: f32,
        delay: f32,
    ) -> Rc<Self> {
        Rc::new(Self::build(game_object, damage, radius, delay))
    }

    /// The value itself, for a subclass that embeds it.
    pub(crate) fn build(game_object: &GameObject, damage: i32, radius: f32, delay: f32) -> Self {
        Self {
            base: ComponentBase::new(game_object),
            damage,
            radius,
            delay,
            is_running: Cell::new(true),
            counter: Cell::new(0.0),
            attack_info: AttackInfo::with_elements(damage, game_object.element_total())
                .with_attacker(game_object),
        }
    }

    pub fn get_radius(&self) -> f32 {
        self.radius
    }

    /// `update()` with the subclass's `handleGameObject`.
    pub(crate) fn update_with(&self, handle_game_object: impl Fn(&GameObjectRef)) {
        if !self.is_running.get() {
            return;
        }
        if self.counter.get() < self.delay {
            self.counter
                .set(self.counter.get() + self.game_context().get_delta_time());
            return;
        }

        let game_object = self.game_object();
        let game_objects = self
            .game_context()
            .overlap_sphere_all_of(&game_object, self.radius);
        for other_object in game_objects {
            if Rc::ptr_eq(&other_object, &game_object) {
                continue;
            }
            handle_game_object(&other_object);
        }
        self.is_running.set(false);
        game_object.destroy();
    }

    pub fn handle_game_object(&self, target_object: &GameObjectRef) {
        let attackables = target_object.get_components::<dyn Damageable>();
        if attackables.is_empty() {
            return;
        }
        target_object.set_status(Status::Damaged);
        for damageable in attackables {
            self.handle_damageable(damageable.as_ref());
        }
    }

    pub fn handle_damageable(&self, damageable: &dyn Damageable) {
        damageable.on_damaged(self.attack_info.clone());
    }
}

impl AreaExplode for Explode {
    fn get_radius(&self) -> f32 {
        self.radius
    }
}

impl Component for Explode {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        self.game_object()
            .draw_circle(Vector3::ZERO, self.radius, GizmoCategory::AreaOfEffect);
    }

    fn update(&self) {
        self.update_with(|target| self.handle_game_object(target));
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
    use crate::game::dto::Master;

    #[test]
    fn waits_out_the_delay_then_damages_everything_damageable_in_range_and_destroys_itself() {
        let context = context();
        context.set_delta_time(0.25);
        let explosion_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockExplode,
            Vector3::ZERO,
        );
        explosion_object.set_element(ElementType::Rock);
        let explode = Explode::new(&explosion_object, 6);
        let victim = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        let damageable = RecordingDamageable::new(&victim);
        victim.add_component_immediately(damageable.clone());
        let bystander = detached(
            &context,
            Master::RightPlayer,
            PrefabType::Wall,
            Vector3::RIGHT,
        );
        let physics = Rc::new(FixedPhysics::default());
        physics.objects.borrow_mut().extend([
            explosion_object.clone(),
            victim.clone(),
            bystander.clone(),
        ]);
        context.set_physics(physics);

        explode.update();
        explode.update();
        assert!(damageable.hits.borrow().is_empty());
        assert!(!explosion_object.is_destroyed());

        explode.update();

        let hits = damageable.hits.borrow();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.damage, 6);
        assert_eq!(hits[0].0.attacker_id, explosion_object.get_id());
        assert!(hits[0].0.element.contains(&ElementType::Rock));
        assert!(explosion_object.is_destroyed());
        assert_eq!(victim.get_status(), Status::Damaged);
    }

    #[test]
    fn reports_its_radius_through_the_area_explode_trait() {
        let context = context();
        let explosion_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockExplode,
            Vector3::ZERO,
        );
        explosion_object.add_component_immediately(Explode::with_radius(&explosion_object, 1, 2.5));

        let found = explosion_object.get_component::<dyn AreaExplode>().unwrap();

        assert_eq!(found.get_radius(), 2.5);
    }
}
