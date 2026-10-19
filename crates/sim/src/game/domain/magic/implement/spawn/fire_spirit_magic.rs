//! Port of `J/game/domain/magic/implement/spawn/FireSpiritMagic.java`, bean `fire_spirit`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const FIRE_SPIRIT_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::FireSpirit, GameObjectKey::FireSpirit);
