//! Port of `J/game/domain/object/component/effect/KnockbackEffectProvider.java`.
//!
//! Java subclasses `EffectProvider`. The Rust `EffectProvider` carries a `knockback` flag
//! instead, so `get_components::<EffectProvider>()` still finds both, as
//! `getComponents(EffectProvider.class)` does in Java.

use std::rc::Rc;

use super::effect_provider::EffectProvider;
use super::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::component::Component;
use crate::game::domain::object::component::mob_status_hooks::{AreaExplode, DirectionalShot};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Effect;

/// Constructor of the knockback variant.
pub struct KnockbackEffectProvider;

impl KnockbackEffectProvider {
    // mirrors the Java constructor of a subclass that is folded into its parent type
    #[allow(clippy::new_ret_no_self)]
    pub fn new(game_object: &GameObject, effect: Effect) -> Rc<EffectProvider> {
        EffectProvider::new_knockback(game_object, effect)
    }
}

impl EffectProvider {
    fn get_direction(&self, other_object: &GameObject) -> Vector3 {
        let game_object = self.game_object();
        if let Some(shot) = game_object.get_component::<dyn DirectionalShot>() {
            // Java passes the field on; a null one fails later in the knockback effect
            return shot
                .get_direction()
                .expect("NullPointerException: Shot direction is not set");
        } else if game_object.has_component::<dyn AreaExplode>() {
            return other_object
                .get_position()
                .subtract(game_object.get_position())
                .normalize();
        }
        Vector3::ZERO
    }

    fn get_proximity(&self, other_object: &GameObject) -> f32 {
        let game_object = self.game_object();
        if game_object.has_component::<dyn DirectionalShot>() {
            let radius = game_object
                .get_first_circle_collider()
                .and_then(|collider| {
                    collider
                        .as_circle()
                        .map(|circle| circle.get_radius() as f64)
                })
                .unwrap_or(1.0);
            return (game_object
                .get_position()
                .distance(other_object.get_position())
                / radius) as f32;
        } else if let Some(explode) = game_object.get_component::<dyn AreaExplode>() {
            return (game_object
                .get_position()
                .distance(other_object.get_position())
                / explode.get_radius() as f64) as f32;
        }
        0.0
    }

    pub(crate) fn knockback_on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        if let Some(effect_receiver) = other_object.get_component::<dyn EffectReceiver>() {
            effect_receiver.on_receive_directional(
                self.effect,
                self.get_direction(other_object),
                self.get_proximity(other_object),
            );
        }
    }
}
