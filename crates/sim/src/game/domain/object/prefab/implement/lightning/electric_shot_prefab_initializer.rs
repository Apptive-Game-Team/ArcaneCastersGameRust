//! Port of `J/game/domain/object/prefab/implement/lightning/ElectricShotPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::effect_provider::EffectProvider;
use crate::game::domain::object::component::magic::shot::{Shot, ShotConfig};
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::DEFAULT_SHOT_RANGE;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;
use crate::game::dto::effect::Effect;

#[derive(Debug, Default)]
pub struct ElectricShotPrefabInitializer;

impl PrefabInitializer for ElectricShotPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::ElectricShot
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let shoot_parameters = context.get_parameters().object(GameObjectKey::ElectricShot);
        game_object.add_collider(CircleCollider::new(
            game_object,
            shoot_parameters.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::Lightning);
        game_object.add_component_immediately(EffectProvider::new(game_object, Effect::Shock));
        game_object.add_component_immediately(Shot::new(
            game_object,
            ShotConfig {
                damage: shoot_parameters.int_value(ParameterKey::Damage),
                speed: shoot_parameters.float_value(ParameterKey::Speed),
                // 사거리는 조준에 쓰는 마법 이름으로 읽고 속도와 피해량은 투사체에서 읽는다.
                range: context.get_parameters().get_value_or_default(
                    "lightning_shot",
                    ParameterKey::Range,
                    DEFAULT_SHOT_RANGE,
                ) as f32,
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
    fn lightning_uses_card_range_in_three_dimensions() {
        let ctx = context_with_parameters(&[
            ("electric_shot", "damage", 10.0),
            ("electric_shot", "speed", 10.0),
            ("electric_shot", "radius", 0.3),
            ("lightning_shot", "range", 2.5),
            ("electric_shot", "range", 12.0),
        ]);
        ctx.set_delta_time(1.0);
        let object = GameObject::new(
            Master::LeftPlayer,
            PrefabType::ElectricShot,
            Vector3::ZERO,
            &ctx,
        );
        let shot = object.get_component::<Shot>().unwrap();
        shot.set_target(Vector3::new(3.0, 4.0, 0.0));
        shot.update();
        assert_eq!(object.get_position(), Vector3::new(1.5, 2.0, 0.0));
        shot.update();
        assert!(object.is_destroyed());
    }
}
