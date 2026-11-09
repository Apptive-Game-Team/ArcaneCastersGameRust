use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const STONE_GARGOYLE_MAGIC: AbstractSpawnMagic = AbstractSpawnMagic::with_spawn_height(
    PrefabType::StoneGargoyle,
    GameObjectKey::StoneGargoyle,
    AERIAL_MOB_INIT_HEIGHT,
);
