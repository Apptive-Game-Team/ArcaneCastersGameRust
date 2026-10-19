//! Port of `J/game/domain/magic/implement/spawn/StormRiderMagic.java`, bean `storm_rider`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const STORM_RIDER_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::StormRider, GameObjectKey::StormRider);
