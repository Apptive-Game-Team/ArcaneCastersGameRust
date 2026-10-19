//! Port of `J/game/domain/magic/implement/spawn/RockMageMagic.java`, bean `rock_mage`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const ROCK_MAGE_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::RockMage, GameObjectKey::RockMage);
