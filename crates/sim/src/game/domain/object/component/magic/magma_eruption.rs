use std::rc::Rc;

use super::explode::Explode;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob_status_hooks::AreaExplode;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::frame::gauge_category::GaugeCategory;
use crate::game::dto::frame::gauge_dto::GaugeDto;

pub struct MagmaEruption {
    explosion: Explode,
}

impl MagmaEruption {
    pub fn new(object: &GameObject, damage: i32, radius: f32, delay: f32) -> Rc<Self> {
        Rc::new(Self {
            explosion: Explode::build(object, damage, radius, delay),
        })
    }
}

impl GaugeComponent for MagmaEruption {
    fn get_gauge(&self) -> GaugeDto {
        GaugeDto {
            value: (self.explosion.delay - self.explosion.counter.get()).max(0.0),
            max_value: self.explosion.delay,
            category: GaugeCategory::Ttl,
        }
    }
}

impl AreaExplode for MagmaEruption {
    fn get_radius(&self) -> f32 {
        self.explosion.radius
    }
}

impl Component for MagmaEruption {
    fn base(&self) -> &ComponentBase {
        self.explosion.base()
    }
    fn start(&self) {
        self.explosion.start();
    }
    fn update(&self) {
        if !self.explosion.is_running.get() {
            return;
        }
        self.explosion.counter.set(
            (self.explosion.counter.get() + self.game_context().get_delta_time())
                .min(self.explosion.delay),
        );
        self.game_object().apply_update();
        if self.explosion.counter.get() + 0.00001 >= self.explosion.delay {
            self.explosion.counter.set(self.explosion.delay);
            self.explosion
                .update_with(|target| self.explosion.handle_game_object(target));
        }
    }
    component_interfaces!(GaugeComponent, AreaExplode);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        FixedPhysics, RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    #[test]
    fn waits_three_seconds_then_hits_once_and_exposes_remaining_time() {
        let context = context();
        context.set_delta_time(0.5);
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::MagmaExplosion,
            Vector3::ZERO,
        );
        let victim = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::RIGHT,
        );
        let damageable = RecordingDamageable::new(&victim);
        victim.add_component_immediately(damageable.clone());
        let physics = Rc::new(FixedPhysics::default());
        physics.objects.borrow_mut().push(victim);
        context.set_physics(physics);
        let eruption = MagmaEruption::new(&object, 350, 1.0, 3.0);
        for _ in 0..5 {
            eruption.update();
        }
        assert!(damageable.hits.borrow().is_empty());
        assert_eq!(eruption.get_gauge().value, 0.5);
        eruption.update();
        eruption.update();
        assert_eq!(damageable.hits.borrow().len(), 1);
        assert_eq!(damageable.hits.borrow()[0].0.damage, 350);
        assert!(object.is_destroyed());
    }
}
