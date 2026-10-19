//! Port of `J/game/domain/magic/implement/spawn/MagmaSpiritMagic.java`, bean `magma_spirit`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const MAGMA_SPIRIT_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::MagmaSpirit, GameObjectKey::MagmaSpirit);
