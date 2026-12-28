//! Port of `J/game/domain/object/prefab/implement/misc/SandStormPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::damage_field::DamageField;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct SandStormPrefabInitializer;

impl PrefabInitializer for SandStormPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::SandStorm
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::SandStorm);
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_elements([ElementType::Rock, ElementType::Wind]);
        game_object.add_component(DamageField::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            context
                .get_parameters()
                .get_value_or_default(GameObjectKey::SandStorm, "damage", 35.0) as i32,
            1.0,
            p.float_value(ParameterKey::Duration),
            context.get_parameters().get_value_or_default(
                GameObjectKey::SandStorm,
                "slow_percent",
                0.5,
            ) as f32,
            false,
        ));
    }
}
