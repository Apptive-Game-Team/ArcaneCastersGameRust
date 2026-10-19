//! Port of `J/game/domain/magic/implement/spawn/BombSpriteMagic.java`, bean `bomb_sprite`.

use crate::game::config::game_config::AERIAL_MOB_INIT_HEIGHT;
use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const BOMB_SPRITE_MAGIC: AbstractSpawnMagic = AbstractSpawnMagic::with_spawn_height(
    PrefabType::BombSprite,
    GameObjectKey::BombSprite,
    AERIAL_MOB_INIT_HEIGHT,
);
