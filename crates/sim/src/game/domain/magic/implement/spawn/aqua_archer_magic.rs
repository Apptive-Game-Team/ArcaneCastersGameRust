//! Port of `J/game/domain/magic/implement/spawn/AquaArcherMagic.java`, bean `aqua_archer`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const AQUA_ARCHER_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::AquaArcher, GameObjectKey::AquaArcher);
