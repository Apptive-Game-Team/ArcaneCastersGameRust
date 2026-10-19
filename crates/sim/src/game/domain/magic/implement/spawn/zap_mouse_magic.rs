//! Port of `J/game/domain/magic/implement/spawn/ZapMouseMagic.java`, bean `zap_mouse`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const ZAP_MOUSE_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::ZapMouse, GameObjectKey::ZapMouse);
