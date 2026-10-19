//! Port of `J/game/domain/object/component/magic/OnStartSeedSpiritEvolver.java`.

use std::rc::Rc;

use super::seed_spirit_evolver::SeedSpiritEvolver;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::prefab::prefab_type::PrefabType;

pub struct OnStartSeedSpiritEvolver {
    base: ComponentBase,
    radius: f32,
    evolved_prefab_type: PrefabType,
}

impl OnStartSeedSpiritEvolver {
    pub fn new(game_object: &GameObject, radius: f32, evolved_prefab_type: PrefabType) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            radius,
            evolved_prefab_type,
        })
    }
}

impl Component for OnStartSeedSpiritEvolver {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        SeedSpiritEvolver::evolve_allied_seed_spirits(
            &self.game_object(),
            self.radius,
            self.evolved_prefab_type,
        );
    }
}
