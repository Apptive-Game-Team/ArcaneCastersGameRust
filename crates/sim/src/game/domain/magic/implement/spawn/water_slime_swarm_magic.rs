//! Port of `J/game/domain/magic/implement/spawn/WaterSlimeSwarmMagic.java`, bean `water_slime_swarm`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const WATER_SLIME_SWARM_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::WaterSlime, GameObjectKey::WaterSlime);
