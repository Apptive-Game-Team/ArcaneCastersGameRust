//! Port of `J/game/domain/magic/implement/spawn/SeaSerpentMagic.java`, bean `sea_serpent`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const SEA_SERPENT_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::SeaSerpent, GameObjectKey::SeaSerpent);
