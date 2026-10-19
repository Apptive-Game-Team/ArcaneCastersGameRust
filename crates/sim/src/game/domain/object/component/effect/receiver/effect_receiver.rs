//! Port of `J/game/domain/object/component/effect/receiver/EffectReceiver.java`.

use super::super::effect_application::EffectApplication;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Effect;

/// Something that takes effects. Java's four `onReceive` overloads get four names:
/// `on_receive`, `on_receive_application`, `on_receive_duration` and `on_receive_directional`.
///
/// Java's interface also supplies an empty `onCollisionWithEnemy`; a Rust supertrait cannot, so
/// each implementer writes that empty `Collidable` method.
pub trait EffectReceiver: Collidable {
    fn on_receive(&self, effect: Effect);

    /// Receives an effect together with its source. Receivers that do not care who sent it
    /// fall through to [`on_receive`](Self::on_receive).
    fn on_receive_application(&self, application: &EffectApplication) {
        self.on_receive(application.effect);
    }

    fn on_receive_duration(&self, effect: Effect, _duration: f32) {
        self.on_receive(effect);
    }

    fn on_receive_directional(&self, effect: Effect, direction: Vector3, prox: f32);
}
