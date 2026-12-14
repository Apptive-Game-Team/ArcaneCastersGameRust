//! Port of `J/game/domain/object/component/mob/detector/TargetCategory.java`.

use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob::simple::player_health_component::PlayerHealthComponent;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetCategory {
    Unit,
    Building,
    Player,
    Unknown,
}

impl TargetCategory {
    pub fn is_large_unit(target: &GameObject) -> bool {
        matches!(
            target.get_type(),
            PrefabType::EvilEnt
                | PrefabType::SeaSerpent
                | PrefabType::WallGolem
                | PrefabType::MagmaSpirit
                | PrefabType::TreeGolem
                | PrefabType::FireLordSpirit
                | PrefabType::DimensionToad
                | PrefabType::PveEvilEnt
                | PrefabType::PveBrickGolem
                | PrefabType::PveDimensionToad
        )
    }

    pub fn of(target: &GameObject) -> TargetCategory {
        if target.has_component::<PlayerHealthComponent>() {
            return TargetCategory::Player;
        }

        if let Some(mob) = target.get_component::<dyn Mob>() {
            return if mob.get_speed().borrow().total() > 0.0 {
                TargetCategory::Unit
            } else {
                TargetCategory::Building
            };
        }

        if target.has_component::<dyn Damageable>() {
            return TargetCategory::Building;
        }

        TargetCategory::Unknown
    }
}
