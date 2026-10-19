//! Port of `J/game/domain/object/component/effect/RockRemnantSize.java`.

use crate::game::domain::object::prefab::prefab_type::PrefabType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RockRemnantSize {
    Small,
    Medium,
}

impl RockRemnantSize {
    pub const VALUES: [RockRemnantSize; 2] = [RockRemnantSize::Small, RockRemnantSize::Medium];

    pub fn remnant_prefab(self) -> PrefabType {
        match self {
            Self::Small => PrefabType::RockRemnant,
            Self::Medium => PrefabType::MediumRockRemnant,
        }
    }

    pub fn summoned_prefab(self) -> PrefabType {
        match self {
            Self::Small => PrefabType::MiniRock,
            Self::Medium => PrefabType::RockGolem,
        }
    }

    pub fn blast_remainder_prefab(self) -> Option<PrefabType> {
        match self {
            Self::Small => None,
            Self::Medium => Some(PrefabType::RockRemnant),
        }
    }

    pub fn from_prefab(prefab_type: PrefabType) -> Option<RockRemnantSize> {
        Self::VALUES
            .into_iter()
            .find(|size| size.remnant_prefab() == prefab_type)
    }
}
