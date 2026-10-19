//! Port of `J/game/domain/magic/implement/spawn/TreeGolemMagic.java`, bean `tree_golem`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const TREE_GOLEM_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::TreeGolem, GameObjectKey::TreeGolem);
