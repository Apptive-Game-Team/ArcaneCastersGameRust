//! Port of `J/game/domain/magic/implement/spawn/TornadoStrikeMagic.java`, bean `tornado_strike`.
//! It sits in the `spawn` package but extends `AbstractExplosionMagic`.

use crate::game::domain::magic::implement::explode::abstract_explosion_magic::AbstractExplosionMagic;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

pub const TORNADO_STRIKE_MAGIC: AbstractExplosionMagic =
    AbstractExplosionMagic::new(PrefabType::TornadoStrike);
