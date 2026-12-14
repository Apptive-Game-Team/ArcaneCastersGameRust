//! Port of `J/game/domain/object/prefab/implement/wind/WindBladePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::shot::ShotConfig;
use crate::game::domain::object::component::magic::wind_blade_shot::WindBladeShot;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

#[derive(Debug, Default)]
pub struct WindBladePrefabInitializer;

impl PrefabInitializer for WindBladePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::WindBlade
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let shoot_parameters = context.get_parameters().object(GameObjectKey::WindBlade);
        let radius = shoot_parameters.float_value(ParameterKey::Radius);
        game_object.add_collider(CircleCollider::new(game_object, radius, true));
        game_object.set_element(ElementType::Wind);
        game_object.add_component_immediately(WindBladeShot::new(
            game_object,
            ShotConfig {
                damage: shoot_parameters.int_value(ParameterKey::Damage),
                speed: shoot_parameters.float_value(ParameterKey::Speed),
                range: shoot_parameters.shot_range(),
            },
        ));
    }
}
