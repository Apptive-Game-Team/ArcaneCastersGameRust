//! Port of `J/game/domain/magic/implement/spawn/MiniRockSwarmMagic.java`, bean `mini_rock_swarm`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const MINI_ROCK_SWARM_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::MiniRock, GameObjectKey::MiniRock);
