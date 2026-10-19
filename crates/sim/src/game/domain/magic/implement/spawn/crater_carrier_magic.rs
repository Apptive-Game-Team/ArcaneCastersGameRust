//! Port of `J/game/domain/magic/implement/spawn/CraterCarrierMagic.java`, bean `crater_carrier`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const CRATER_CARRIER_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::CraterCarrier, GameObjectKey::CraterCarrier);
