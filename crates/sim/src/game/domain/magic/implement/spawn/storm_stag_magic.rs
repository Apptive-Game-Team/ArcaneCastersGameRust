//! Port of `J/game/domain/magic/implement/spawn/StormStagMagic.java`, bean `storm_stag`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const STORM_STAG_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::StormStag, GameObjectKey::StormStag);
