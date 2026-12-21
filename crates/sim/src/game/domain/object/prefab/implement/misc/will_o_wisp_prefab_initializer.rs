//! Port of `J/game/domain/object/prefab/implement/misc/WillOWispPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::mind_control_shot::MindControlShot;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct WillOWispPrefabInitializer;

impl PrefabInitializer for WillOWispPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::WillOWisp
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::WillOWisp);
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            true,
        ));
        game_object.set_element(ElementType::None);
        game_object.add_component_immediately(MindControlShot::new(
            game_object,
            p.float_value(ParameterKey::Speed),
            p.shot_range(),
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
    fn uses_the_wisp_range_instead_of_the_default() {
        let ctx = context_with_parameters(&[
            ("will_o_wisp", "speed", 10.0),
            ("will_o_wisp", "radius", 0.5),
            ("will_o_wisp", "range", 6.0),
        ]);
        ctx.set_delta_time(1.0);
        let object = GameObject::new(
            Master::LeftPlayer,
            PrefabType::WillOWisp,
            Vector3::ZERO,
            &ctx,
        );
        let shot = object.get_component::<MindControlShot>().unwrap();
        shot.set_target(Vector3::RIGHT);
        shot.update();
        assert_eq!(object.get_position().x, 6.0);
    }
}
