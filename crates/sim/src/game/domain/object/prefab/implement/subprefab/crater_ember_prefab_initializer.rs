//! Port of `J/game/domain/object/prefab/implement/subprefab/CraterEmberPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::crater_ember::CraterEmber;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct CraterEmberPrefabInitializer;

impl PrefabInitializer for CraterEmberPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::CraterEmber
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters().object(GameObjectKey::CraterEmber);
        game_object.add_collider(CircleCollider::new(
            game_object,
            parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component(CraterEmber::new(
            game_object,
            parameters.int_value(ParameterKey::Damage),
            parameters.float_value(ParameterKey::AttackRange),
        ));
    }
}
