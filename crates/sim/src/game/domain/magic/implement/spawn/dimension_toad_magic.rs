//! Port of `J/game/domain/magic/implement/spawn/DimensionToadMagic.java`, bean `dimension_toad`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const DIMENSION_TOAD_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::DimensionToad, GameObjectKey::DimensionToad);
