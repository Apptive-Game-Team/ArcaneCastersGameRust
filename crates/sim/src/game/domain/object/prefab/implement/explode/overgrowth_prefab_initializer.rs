//! Port of `J/game/domain/object/prefab/implement/explode/OvergrowthPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::overgrowth_explosion::OvergrowthExplosion;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct OvergrowthPrefabInitializer;

impl PrefabInitializer for OvergrowthPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::Overgrowth
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters().object(GameObjectKey::Overgrowth);
        let radius = parameters.float_value(ParameterKey::Radius);
        let summon_count = parameters.int_value(ParameterKey::Quantity);
        let damage = parameters.int_value(ParameterKey::Damage);
        game_object.add_collider(CircleCollider::new(game_object, radius, true));
        game_object.set_element(ElementType::Nature);
        game_object.add_component(OvergrowthExplosion::new(
            game_object,
            radius,
            summon_count,
            damage,
        ));
    }
}
