//! Port of `J/game/domain/magic/implement/spawn/ArcaneInfantryMagic.java`, bean `arcane_infantry`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const ARCANE_INFANTRY_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::ArcaneInfantry, GameObjectKey::ArcaneInfantry);
