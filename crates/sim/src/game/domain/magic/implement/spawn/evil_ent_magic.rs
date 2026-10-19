//! Port of `J/game/domain/magic/implement/spawn/EvilEntMagic.java`, bean `evil_ent`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const EVIL_ENT_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::EvilEnt, GameObjectKey::EvilEnt);
