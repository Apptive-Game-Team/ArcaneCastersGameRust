//! Port of `J/game/domain/magic/implement/spawn/FireLordSpiritMagic.java`, bean `fire_lord_spirit`.

use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const FIRE_LORD_SPIRIT_MAGIC: AbstractSpawnMagic = AbstractSpawnMagic::with_spawn_height(
    PrefabType::FireLordSpirit,
    GameObjectKey::FireLordSpirit,
    AERIAL_MOB_INIT_HEIGHT,
);
