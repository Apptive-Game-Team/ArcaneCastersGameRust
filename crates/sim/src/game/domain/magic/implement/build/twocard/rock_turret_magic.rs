//! Port of `J/game/domain/magic/implement/build/twocard/RockTurretMagic.java`.

use crate::game::config::game_config::DROP_MAGIC_INITIAL_HEIGHT;
use crate::game::domain::magic::implement::build::abstract_summon_magic::AbstractSummonMagic;
use crate::game::domain::magic::magic::Magic;
use crate::game::domain::magic::object_summoning_magic::ObjectSummoningMagic;
use crate::game::domain::object::component::physic::z_physics::ZPhysics;
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

/// `@Component("rock_turret")`: summons `PrefabType::RockTurret`.
#[derive(Debug, Clone, Copy)]
pub struct RockTurretMagic {
    inner: AbstractSummonMagic,
}

impl RockTurretMagic {
    pub const fn new() -> Self {
        Self {
            inner: AbstractSummonMagic::new(PrefabType::RockTurret),
        }
    }
}

impl Default for RockTurretMagic {
    fn default() -> Self {
        Self::new()
    }
}

impl Magic for RockTurretMagic {
    fn run(&self, game_context: &GameContext, master: Master, position: Vector3) {
        let tower = GameObject::new(
            master,
            PrefabType::RockTurret,
            Vector3::new(position.x, DROP_MAGIC_INITIAL_HEIGHT, position.z),
            game_context,
        );
        let fall = ZPhysics::new(&tower);
        fall.set_fall_threshold(f32::INFINITY);
        tower.add_component_immediately(fall);
    }

    fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic> {
        Some(&self.inner)
    }
}
