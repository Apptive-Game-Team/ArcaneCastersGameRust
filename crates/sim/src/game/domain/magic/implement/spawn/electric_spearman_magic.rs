//! 전기 창병 한 개체를 소환한다.
use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const ELECTRIC_SPEARMAN_MAGIC: AbstractSpawnMagic = AbstractSpawnMagic::new(
    PrefabType::ElectricSpearman,
    GameObjectKey::ElectricSpearman,
);
