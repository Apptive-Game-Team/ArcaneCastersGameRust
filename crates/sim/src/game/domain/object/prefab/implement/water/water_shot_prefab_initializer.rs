//! Port of `J/game/domain/object/prefab/implement/water/WaterShotPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::shot::{Shot, ShotConfig};
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::dto::Effect;

#[derive(Debug, Default)]
pub struct WaterShotPrefabInitializer;

impl PrefabInitializer for WaterShotPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::WaterShot
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let shoot_parameters = context.get_parameters().object(GameObjectKey::WaterShot);
        game_object.add_collider(CircleCollider::new(
            game_object,
            shoot_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Water);
        game_object.add_component_immediately(EffectProvider::new(game_object, Effect::Wet));
        game_object.add_component_immediately(Shot::new(
            game_object,
            ShotConfig {
                damage: shoot_parameters.int_value(ParameterKey::Damage),
                speed: shoot_parameters.float_value(ParameterKey::Speed),
                range: shoot_parameters.shot_range(),
            },
        ));
    }
}
