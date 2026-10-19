//! Port of `J/game/domain/object/component/magic/WaterExplode.java`.

use std::rc::Rc;

use super::explode::Explode;
use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::mob_status_hooks::AreaExplode;
use crate::game::domain::object::component::physic::forced_movement;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};

pub struct WaterExplode {
    explode: Explode,
    z_force: f32,
}

impl WaterExplode {
    pub fn new(game_object: &GameObject, damage: i32, radius: f32, z_force: f32) -> Rc<Self> {
        Rc::new(Self {
            explode: Explode::build(game_object, damage, radius, Explode::EXPLODE_DELAY),
            z_force,
        })
    }

    pub fn handle_game_object(&self, target_object: &GameObjectRef) {
        self.explode.handle_game_object(target_object);
        if let Some(z_physics) = target_object.get_component::<ZPhysics>() {
            z_physics
                .add_impulse_z(self.z_force * forced_movement::mass_multiplier_of(target_object));
        }
    }
}

impl AreaExplode for WaterExplode {
    fn get_radius(&self) -> f32 {
        self.explode.get_radius()
    }
}

impl Component for WaterExplode {
    fn base(&self) -> &ComponentBase {
        Component::base(&self.explode)
    }

    fn start(&self) {
        self.explode.start();
    }

    fn update(&self) {
        self.explode
            .update_with(|target| self.handle_game_object(target));
    }

    component_interfaces!(AreaExplode);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::physic::rigid_body::RigidBody;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    // J/.../component/magic/WaterExplodeTest.java
    #[test]
    fn scales_vertical_impulse_by_inverse_square_root_of_mass() {
        let context = context();
        context.set_delta_time(0.1);
        let explosion = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::WaterExplode,
            Vector3::ZERO,
        );
        let target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        target.add_component_immediately(RigidBody::new(&target, 10));
        let z_physics = ZPhysics::new(&target);
        target.add_component_immediately(z_physics.clone());

        WaterExplode::new(&explosion, 3, 1.5, 10.0).handle_game_object(&target);

        // the impulse is consumed by the next z force step, which lifts the target
        z_physics.apply_z_force();
        let impulse = 10.0 / 10f32.sqrt();
        let expected = (impulse - z_physics.get_gravity() * 0.1) * 0.1;
        assert!((target.get_position().y - expected).abs() < 0.0001);
    }
}
