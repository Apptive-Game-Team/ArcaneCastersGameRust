//! Port of `J/game/domain/magic/implement/spawn/SeedSpiritSwarmMagic.java`, bean `seed_spirit_swarm`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const SEED_SPIRIT_SWARM_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::SeedSpirit, GameObjectKey::SeedSpirit);
