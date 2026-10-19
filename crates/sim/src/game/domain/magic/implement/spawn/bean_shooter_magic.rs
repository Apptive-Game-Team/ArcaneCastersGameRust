//! Port of `J/game/domain/magic/implement/spawn/BeanShooterMagic.java`, bean `bean_shooter`.

use crate::game::domain::magic::implement::spawn::abstract_spawn_magic::AbstractSpawnMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::parameter::GameObjectKey;

pub const BEAN_SHOOTER_MAGIC: AbstractSpawnMagic =
    AbstractSpawnMagic::new(PrefabType::BeanShooter, GameObjectKey::BeanShooter);
