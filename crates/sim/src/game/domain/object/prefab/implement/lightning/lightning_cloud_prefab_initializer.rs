//! Port of `J/game/domain/object/prefab/implement/lightning/LightningCloudPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::lightning_cloud::LightningCloud;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::game_object_key::GameObjectKey;
use crate::game::domain::parameter::parameter_key::ParameterKey;

#[derive(Debug, Default)]
pub struct LightningCloudPrefabInitializer;

impl PrefabInitializer for LightningCloudPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::LightningCloud
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let parameters = context.get_parameters();
        let cloud_parameters = parameters.object(GameObjectKey::LightningCloud);
        // the strike itself is still tuned under the lightning_drop object, from when each
        // strike was a spawned drop
        let strike_parameters = parameters.object(GameObjectKey::LightningDrop);
        game_object.set_element(ElementType::Lightning);
        game_object.add_component(LightningCloud::new(
            game_object,
            cloud_parameters.float_value(ParameterKey::AttackInterval),
            cloud_parameters.int_value(ParameterKey::Quantity),
            strike_parameters.int_value(ParameterKey::Damage),
            strike_parameters.float_value(ParameterKey::Radius),
        ));
    }
}
