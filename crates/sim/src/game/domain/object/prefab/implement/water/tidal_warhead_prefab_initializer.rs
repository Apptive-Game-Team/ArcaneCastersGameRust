//! Port of `J/game/domain/object/prefab/implement/water/TidalWarheadPrefabInitializer.java`.

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::magic::shot::ShotConfig;
use crate::game::domain::object::component::magic::tidal_warhead_projectile::TidalWarheadProjectile;
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::game_object::GameObjectRef;
use crate::game::domain::object::prefab::prefab_initializer::PrefabInitializer;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};

const COLLIDER_RADIUS: f32 = 0.25;

#[derive(Debug, Default)]
pub struct TidalWarheadPrefabInitializer;

impl TidalWarheadPrefabInitializer {
    /// The body shared with `GroundTidalWarheadPrefabInitializer` (Java's protected constructor
    /// takes the prefab type; both read the `TIDAL_WARHEAD` parameters).
    pub fn initialize_warhead(game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let warhead_parameters = context.get_parameters().object(GameObjectKey::TidalWarhead);

        game_object.add_collider(CircleCollider::new(game_object, COLLIDER_RADIUS, true));
        game_object.set_element(ElementType::Water);
        game_object.add_component(TidalWarheadProjectile::new(
            game_object,
            ShotConfig {
                damage: warhead_parameters.int_value(ParameterKey::Damage),
                speed: warhead_parameters.float_value(ParameterKey::Speed),
                range: warhead_parameters.shot_range(),
            },
            warhead_parameters.float_value(ParameterKey::Radius),
        ));
    }
}

impl PrefabInitializer for TidalWarheadPrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::TidalWarhead
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        Self::initialize_warhead(game_object);
    }
}
