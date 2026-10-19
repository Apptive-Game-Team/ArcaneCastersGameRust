//! Port of `J/game/domain/object/prefab/implement/nature/BeanPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::bean_projectile::BeanProjectile;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct BeanPrefabInitializer;

impl PrefabInitializer for BeanPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::Bean
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let bean_parameters = context.get_parameters().object(GameObjectKey::Bean);
        game_object.add_collider(CircleCollider::new(
            game_object,
            bean_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Nature);
        game_object.add_component(BeanProjectile::new(
            game_object,
            bean_parameters.float_value(ParameterKey::Speed),
        ));
    }
}
