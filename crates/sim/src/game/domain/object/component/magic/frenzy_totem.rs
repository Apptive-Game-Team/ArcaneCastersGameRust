//! Port of `J/game/domain/object/component/magic/FrenzyTotem.java`.

use std::cell::Cell;
use std::rc::Rc;

use crate::component_interfaces;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::{Effect, Status};
use crate::game::util::combat_range;

pub struct FrenzyTotem {
    base: ComponentBase,
    speed: f32,
    attack_range: f32,
    buff_duration: f32,
    triggered: Cell<bool>,
}

impl FrenzyTotem {
    pub fn new(
        game_object: &GameObject,
        speed: f32,
        attack_range: f32,
        buff_duration: f32,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            speed,
            attack_range,
            buff_duration,
            triggered: Cell::new(false),
        })
    }

    fn trigger(&self) {
        if self.triggered.get() {
            return;
        }
        self.triggered.set(true);
        let game_object = self.game_object();
        game_object.set_status(Status::Attack);
        projection::create_projection_from_object_with_width(
            &self.game_context(),
            &game_object,
            game_object.get_position().grounded(),
            "FrenzyTotemBurst",
            0.42,
            self.attack_range * 2.0,
        );
        for target in self
            .game_context()
            .get_game_session_data()
            .game_objects_snapshot()
        {
            if !target.is_active()
                || !combat_range::contains(&game_object, &target, self.attack_range as f64)
            {
                continue;
            }
            if let Some(effect_receiver) = target.get_component::<dyn EffectReceiver>() {
                effect_receiver.on_receive_duration(Effect::Frenzy, self.buff_duration);
            }
        }
        game_object.destroy();
    }
}

impl Collidable for FrenzyTotem {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {
        self.trigger();
    }
}

impl Component for FrenzyTotem {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let game_object = self.game_object();
        game_object.set_position(game_object.get_position().plus_xyz(
            0.0,
            -self.speed * self.game_context().get_delta_time(),
            0.0,
        ));
        if game_object.get_position().get_y() < 0.0 {
            self.trigger();
        }
    }

    component_interfaces!(Collidable);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::effect::receiver::common_effect_receiver::CommonEffectReceiver;
    use crate::game::domain::object::component::test_support::{context_with_parameters, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    #[test]
    fn falls_and_frenzies_every_active_receiver_in_range_when_it_reaches_the_ground() {
        let context = context_with_parameters(&[]);
        context.set_delta_time(0.5);
        let totem_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FrenzyTotem,
            Vector3::new(5.0, 1.0, 5.0),
        );
        let totem = FrenzyTotem::new(&totem_object, 4.0, 3.0, 5.0);
        let near = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(6.0, 0.0, 5.0),
        );
        near.set_status(Status::Idle);
        near.add_component_immediately(CommonEffectReceiver::new(&near));
        let far = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(15.0, 0.0, 5.0),
        );
        far.set_status(Status::Idle);
        far.add_component_immediately(CommonEffectReceiver::new(&far));
        context
            .get_game_session_data()
            .push_game_object(near.clone());
        context
            .get_game_session_data()
            .push_game_object(far.clone());

        totem.update();
        assert_eq!(totem_object.get_position(), Vector3::new(5.0, -1.0, 5.0));
        assert!(totem_object.is_destroyed());
    }

    #[test]
    fn a_collision_triggers_it_once() {
        let context = context_with_parameters(&[]);
        let totem_object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FrenzyTotem,
            Vector3::new(5.0, 1.0, 5.0),
        );
        let totem = FrenzyTotem::new(&totem_object, 4.0, 3.0, 5.0);
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(5.0, 0.0, 5.0),
        );

        totem.on_collision_with_enemy(&enemy);

        assert!(totem_object.is_destroyed());
        assert!(totem.triggered.get());
    }
}
