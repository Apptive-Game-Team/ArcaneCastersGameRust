//! Port of `J/game/domain/object/prefab/implement/explode/MagmaExplosionPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::explode::Explode;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::dto::effect::Effect;

#[derive(Debug, Default)]
pub struct MagmaExplosionPrefabInitializer;

impl PrefabInitializer for MagmaExplosionPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::MagmaExplosion
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context
            .get_parameters()
            .object(GameObjectKey::MagmaExplosion);
        game_object.add_collider(CircleCollider::new(
            game_object,
            parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component_immediately(EffectProvider::new(game_object, Effect::Burn));
        game_object.add_component_immediately(Explode::with_radius(
            game_object,
            parameters.int_value(ParameterKey::Damage),
            parameters.float_value(ParameterKey::Radius),
        ));
    }
}
