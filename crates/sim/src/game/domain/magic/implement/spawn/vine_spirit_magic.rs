//! Port of `J/game/domain/magic/implement/spawn/VineSpiritMagic.java`, bean `vine_spirit`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const VINE_SPIRIT_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::VineSpirit, GameObjectKey::VineSpirit);
