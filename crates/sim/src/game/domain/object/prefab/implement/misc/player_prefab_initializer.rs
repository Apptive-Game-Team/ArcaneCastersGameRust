//! Port of `J/game/domain/object/prefab/implement/misc/PlayerPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
use crate::game::domain::object::component::mob::simple::player_health_component::PlayerHealthComponent;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::player_status_setter::PlayerStatusSetter;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;
use crate::game::domain::parameter::ParameterKey;

#[derive(Debug, Default)]
pub struct PlayerPrefabInitializer;

impl PrefabInitializer for PlayerPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::Player
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let p = context.get_parameters().object(GameObjectKey::Player);
        game_object.add_collider(CircleCollider::new(game_object, 1.0, false));
        game_object.set_element(ElementType::None);
        game_object.add_component(PlayerHealthComponent::new(
            game_object,
            p.int_value(ParameterKey::Hp),
        ));
        game_object.add_component(PlayerStatusSetter::new(game_object));
        game_object.add_component(CommonEffectReceiver::new(game_object));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::mob::mob::Mob;
    use crate::game::domain::object::component::mob::simple::player_health_component::PlayerHealthComponent;
    use crate::game::domain::object::prefab::implement::misc::test_support::{
        context_with, first_component, initialized,
    };
    use crate::game::domain::parameters::MapParameterSource;
    use crate::game::dto::Master;

    #[test]
    fn initializes_player_health_from_database_parameters() {
        let mut source = MapParameterSource::new();
        source.insert("player", "hp", 250.0);
        let context = context_with(source);

        let player = initialized(&context, &PlayerPrefabInitializer);

        let health =
            first_component::<PlayerHealthComponent>(&player).expect("has a health component");
        assert_eq!(health.get_hp(), 250);
        assert_eq!(health.get_max_hp(), 250);
        let left_player_hp = context
            .get_game_session_data()
            .get_player_data(Master::LeftPlayer)
            .expect("left player data")
            .borrow()
            .hp;
        assert_eq!(left_player_hp, 250);
    }
}
