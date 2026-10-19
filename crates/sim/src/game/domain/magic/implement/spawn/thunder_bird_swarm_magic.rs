//! Port of `J/game/domain/magic/implement/spawn/thunderBirdSwarmMagic.java`, bean `thunder_bird_swarm`.

use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const THUNDER_BIRD_SWARM_MAGIC: AbstractSpawnMagic = AbstractSpawnMagic::with_spawn_height(
    PrefabType::ThunderBird,
    GameObjectKey::ThunderBird,
    AERIAL_MOB_INIT_HEIGHT,
);
