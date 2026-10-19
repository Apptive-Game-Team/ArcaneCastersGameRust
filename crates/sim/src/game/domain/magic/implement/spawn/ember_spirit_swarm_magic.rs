//! Port of `J/game/domain/magic/implement/spawn/EmberSpiritSwarmMagic.java`, bean `ember_spirit_swarm`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const EMBER_SPIRIT_SWARM_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::EmberSpirit, GameObjectKey::EmberSpirit);
