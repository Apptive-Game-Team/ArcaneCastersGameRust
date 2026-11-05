//! `PVEBossMob` obligation: the bound magic is the boss's `Magic`.
//!
//! The mob track cannot see `BoundMagic`, so it casts through its own `BossMagic` trait; this is
//! the implementation for the bound magic (`Magic.id`, `instanceof AbstractSpawnMagic`, and
//! `getMagicInputHandler().handleBotMagicInput(..).valid()`).

use crate::game::domain::magic::magic::BoundMagic;
use crate::game::domain::object::component::mob::statemachine::attacker::pve_boss_mob::BossMagic;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Master;
use crate::game::service::game_context::GameContext;

impl BossMagic for BoundMagic {
    fn get_id(&self) -> i64 {
        self.id
    }

    fn is_spawn(&self) -> bool {
        self.is_spawn_magic()
    }

    fn cast(
        &self,
        context: &GameContext,
        master: Master,
        target: Vector3,
        origin: Vector3,
    ) -> bool {
        context
            .get_magic_input_handler()
            .expect("PVEBossMob casts only in a session with a magic input handler")
            .handle_bot_magic_input(context, master, Some(self), target, Some(origin))
            .valid
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::magic::implement::spawn::zap_mouse_magic::ZAP_MOUSE_MAGIC;
    use crate::game::domain::magic::implement::spawn::{register, tornado_strike_magic};
    use crate::game::domain::magic::magic_registry::MagicRegistry;

    #[test]
    fn only_spawn_magics_report_is_spawn() {
        let spawn = BoundMagic::new(7, "zap_mouse", ElementType::None, Arc::new(ZAP_MOUSE_MAGIC));
        let explosion = BoundMagic::new(
            8,
            "tornado_strike",
            ElementType::None,
            Arc::new(tornado_strike_magic::TORNADO_STRIKE_MAGIC),
        );

        assert_eq!(BossMagic::get_id(&spawn), 7);
        assert!(spawn.is_spawn());
        assert!(!explosion.is_spawn());
    }

    #[test]
    fn registers_spawn_and_legacy_magic_beans() {
        let mut registry = MagicRegistry::new();
        register(&mut registry);

        assert_eq!(registry.bean_names().count(), 32);
        for bean in [
            "aqua_archer",
            "electric_spearman",
            "thunder_bird_swarm",
            "stone_gargoyle",
            "earth_call",
            "tornado_strike",
        ] {
            assert!(registry.contains_bean(bean), "{bean}");
        }
        for bean in registry.bean_names() {
            let magic = registry.get_bean(bean).unwrap();
            let summons = magic.as_object_summoning().is_some();
            assert_eq!(
                summons,
                !matches!(bean, "earth_call" | "tornado_strike"),
                "{bean}"
            );
            assert_eq!(magic.is_spawn_magic(), summons, "{bean}");
        }
    }
}
