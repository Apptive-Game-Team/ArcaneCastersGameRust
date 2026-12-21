//! Port of `J/game/domain/magic/implement/spawn/AbstractSpawnMagic.java`.

use crate::game::config::game_config::AERIAL_STANDARD_HEIGHT;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::magic::object_summoning_magic::ObjectSummoningMagic;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::domain::parameter::{GameObjectKey, ParameterKey};
use crate::game::domain::parameters::Parameters;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

const DEFAULT_QUANTITY: i32 = 1;
const SPAWN_RANGE: f32 = 1.0;

/// Spawns `quantity` bodies (a parameter of the magic's own game object, default 1) around the
/// cast position. Java injects `parameters.object(GameObjectKey.X)`; the port keeps the key and
/// reads the parameters of the casting session.
#[derive(Debug, Clone, Copy)]
pub struct AbstractSpawnMagic {
    prefab_type: PrefabType,
    game_object_key: GameObjectKey,
    spawn_height: f32,
    get_master: fn(Master) -> Master,
}

impl AbstractSpawnMagic {
    pub const fn new(prefab_type: PrefabType, game_object_key: GameObjectKey) -> Self {
        Self::with_spawn_height(prefab_type, game_object_key, 0.0)
    }

    pub const fn with_spawn_height(
        prefab_type: PrefabType,
        game_object_key: GameObjectKey,
        spawn_height: f32,
    ) -> Self {
        Self {
            prefab_type,
            game_object_key,
            spawn_height,
            get_master: identity_master,
        }
    }

    /// A subclass that overrides `getMaster(Master)`.
    pub const fn with_master(self, get_master: fn(Master) -> Master) -> Self {
        Self { get_master, ..self }
    }

    pub fn get_master(&self, master: Master) -> Master {
        (self.get_master)(master)
    }

    fn quantity(&self, parameters: &Parameters) -> i32 {
        parameters
            .object(self.game_object_key)
            .int_value_or_default(ParameterKey::Quantity, DEFAULT_QUANTITY)
    }

    fn height(&self, parameters: &Parameters) -> f32 {
        if self.spawn_height == 0.0 {
            return 0.0;
        }
        parameters
            .object(self.game_object_key)
            .spawn_height_or(self.spawn_height)
    }

    fn spawn_position(
        &self,
        game_context: &GameContext,
        position: Vector3,
        quantity: i32,
        height: f32,
    ) -> Vector3 {
        if quantity == 1 {
            return Vector3::new(position.get_x(), height, position.get_z());
        }

        let random_x = game_context
            .rng()
            .next_float_range(-SPAWN_RANGE, SPAWN_RANGE);
        let random_z = game_context
            .rng()
            .next_float_range(-SPAWN_RANGE, SPAWN_RANGE);
        Vector3::new(
            position.get_x() + random_x,
            height,
            position.get_z() + random_z,
        )
    }
}

fn identity_master(master: Master) -> Master {
    master
}

impl Magic for AbstractSpawnMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        let quantity = self.quantity(game_context.get_parameters());
        let height = self.height(game_context.get_parameters());
        let current_master = self.get_master(master);

        for _ in 0..quantity {
            let spawn_position = self.spawn_position(game_context, position, quantity, height);
            GameObject::new(
                current_master,
                self.prefab_type,
                spawn_position,
                game_context,
            );
        }
    }

    fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
        Some(self)
    }

    fn is_spawn_magic(&self) -> bool {
        true
    }
}

impl ObjectSummoningMagic for AbstractSpawnMagic {
    fn summoned_prefab(&self) -> PrefabType {
        self.prefab_type
    }

    fn summoned_quantity(&self, parameters: &Parameters) -> i32 {
        self.quantity(parameters)
    }

    fn summons_airborne(&self, parameters: &Parameters) -> bool {
        self.height(parameters) >= AERIAL_STANDARD_HEIGHT
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
    use crate::game::domain::parameters::MapParameterSource;

    #[test]
    fn one_body_lands_on_the_aim_at_the_spawn_height() {
        let source = MapParameterSource::new().with("aqua_archer", "spawn_height", 4.5);
        let context = GameContext::for_test_with(
            Parameters::new(Arc::new(source)),
            Arc::new(PrefabProvider::standard()),
        );
        let magic = AbstractSpawnMagic::with_spawn_height(
            PrefabType::AquaArcher,
            GameObjectKey::AquaArcher,
            3.0,
        );

        magic.run(&context, Master::LeftPlayer, Vector3::new(4.0, 0.0, 5.0));

        let spawned = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(spawned.len(), 1);
        assert_eq!(spawned[0].get_position(), Vector3::new(4.0, 4.5, 5.0));
        assert!(magic.summons_airborne(context.get_parameters()));
        assert_eq!(magic.summoned_quantity(context.get_parameters()), 1);
    }

    #[test]
    fn a_swarm_scatters_within_one_unit() {
        let source = MapParameterSource::new().with("aqua_archer", "quantity", 3.0);
        let context = GameContext::for_test_with(
            Parameters::new(Arc::new(source)),
            Arc::new(PrefabProvider::standard()),
        );
        let magic = AbstractSpawnMagic::new(PrefabType::AquaArcher, GameObjectKey::AquaArcher);

        magic.run(&context, Master::LeftPlayer, Vector3::new(4.0, 0.0, 5.0));

        let spawned = context
            .get_game_session_data()
            .game_objects_to_add_snapshot();
        assert_eq!(spawned.len(), 3);
        for object in spawned {
            let position = object.get_position();
            assert!((position.x - 4.0).abs() <= 1.0 && (position.z - 5.0).abs() <= 1.0);
            assert_eq!(position.y, 0.0);
        }
        assert_eq!(magic.summoned_quantity(context.get_parameters()), 3);
        assert!(!magic.summons_airborne(context.get_parameters()));
    }
}
