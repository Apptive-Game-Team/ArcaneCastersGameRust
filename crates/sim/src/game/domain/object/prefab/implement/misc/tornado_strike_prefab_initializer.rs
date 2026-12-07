//! Port of `J/game/domain/object/prefab/implement/misc/TornadoStrikePrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::tornado::Tornado;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::static_obstacle::StaticObstacle;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct TornadoStrikePrefabInitializer;

impl PrefabInitializer for TornadoStrikePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::TornadoStrike
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context
            .get_parameters()
            .object(GameObjectKey::TornadoStrike);
        game_object.add_collider(CircleCollider::new(
            game_object,
            p.float_value(ParameterKey::Radius),
            true,
        ));
        // 상대 오브젝트가 토네이도 트리거와의 접촉을 계속 감지해야 한다.
        game_object.add_component_immediately(StaticObstacle::new(game_object));
        game_object.set_elements([ElementType::Nature, ElementType::Wind]);
        game_object.add_component_immediately(Tornado::new(
            game_object,
            p.float_value(ParameterKey::Speed),
            p.int_value(ParameterKey::Damage),
            p.float_value(ParameterKey::Radius),
            p.float_value(ParameterKey::AttackInterval),
        ));
        game_object.add_component_immediately(TimedSelfDestroyer::new(
            game_object,
            p.float_value(ParameterKey::Duration),
        ));
    }
}
