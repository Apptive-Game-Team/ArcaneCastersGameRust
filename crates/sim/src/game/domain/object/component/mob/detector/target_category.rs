//! Port of `J/game/domain/object/component/mob/detector/TargetCategory.java`.

use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob::simple::player_health_component::PlayerHealthComponent;
use crate::game::domain::object::game_object::GameObject;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetCategory {
    Unit,
    Building,
    Player,
    Unknown,
}

impl TargetCategory {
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
