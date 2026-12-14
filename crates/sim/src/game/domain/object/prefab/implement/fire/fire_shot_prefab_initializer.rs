//! Port of `J/game/domain/object/prefab/implement/fire/FireShotPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::shot::{Shot, ShotConfig};
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::dto::effect::Effect;

use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct FireShotPrefabInitializer;

impl PrefabInitializer for FireShotPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FireShot
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let shoot_parameters = context.get_parameters().object(GameObjectKey::FireShot);
        game_object.add_collider(CircleCollider::new(
            game_object,
            shoot_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Fire);
        game_object.add_component_immediately(EffectProvider::new(game_object, Effect::Burn));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::component::Component;
    use crate::game::domain::object::component::test_support::context_with_parameters;
    use crate::game::domain::object::game_object::GameObject;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    #[test]
    fn short_aim_sets_direction_and_missing_range_defaults_to_eighteen() {
        let ctx = context_with_parameters(&[
            ("fire_shot", "damage", 10.0),
            ("fire_shot", "speed", 13.0),
            ("fire_shot", "radius", 0.3),
        ]);
        ctx.set_delta_time(1.0);
        let object = GameObject::new(
            Master::LeftPlayer,
            PrefabType::FireShot,
            Vector3::ZERO,
            &ctx,
        );
        let shot = object.get_component::<Shot>().unwrap();
        shot.set_target(Vector3::RIGHT);
        shot.update();
        assert_eq!(object.get_position().x, 13.0);
        shot.update();
        assert_eq!(object.get_position().x, 18.0);
        assert!(!object.is_destroyed());
        shot.update();
        assert!(object.is_destroyed());
    }
}
