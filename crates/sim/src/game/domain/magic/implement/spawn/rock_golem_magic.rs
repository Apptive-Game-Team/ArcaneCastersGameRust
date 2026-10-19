//! Port of `J/game/domain/magic/implement/spawn/RockGolemMagic.java`, bean `rock_golem`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const ROCK_GOLEM_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::RockGolem, GameObjectKey::RockGolem);
