//! Port of `J/game/domain/object/component/PlayerStatusSetter.java`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Status;
use crate::game::dto::input::input_handle_event::InputHandleEvent;
use crate::game::dto::input::input_result_code::InputResultCode;
use crate::game::util::synchronous_flow_publisher::FlowSubscription;

pub struct PlayerStatusSetter {
    base: ComponentBase,
    self_ref: Weak<PlayerStatusSetter>,
    subscription: RefCell<Option<FlowSubscription>>,
}

impl PlayerStatusSetter {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new_cyclic(|self_ref| Self {
            base: ComponentBase::new(game_object),
            self_ref: self_ref.clone(),
            subscription: RefCell::new(None),
        })
    }

    fn handle_input_event(&self, event: &InputHandleEvent) {
        let game_object = self.game_object();
        if event.master != game_object.get_master() {
            return;
        }

        match event.result_code {
            InputResultCode::Success => game_object.set_status(Status::Attack),
            InputResultCode::FailInvalidMagic => game_object.set_status(Status::Hindered),
            _ => {}
        }
    }
}

impl Component for PlayerStatusSetter {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        // `getMagicInputHandler().subscribe(this)`: the context builds the handler when the
        // session's magic parser is set, before any object starts.
        let magic_input_handler = self
            .game_context()
            .get_magic_input_handler()
            .expect("the game context has no MagicInputHandler (no magic parser set)");
        let weak = self.self_ref.clone();
        let subscription = magic_input_handler.subscribe(move |event| {
            if let Some(setter) = weak.upgrade() {
                setter.handle_input_event(event);
            }
        });
        *self.subscription.borrow_mut() = Some(subscription);
    }

    fn on_destroy(&self) {
        if let Some(subscription) = self.subscription.borrow().as_ref() {
            subscription.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::game::domain::magic::magic::BoundMagic;
    use crate::game::domain::object::prefab::prefab_provider::PrefabProvider;
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::domain::parameters::MapParameterSource;
    use crate::game::domain::parameters::Parameters;
    use crate::game::domain::session_object::test_support::RecordingSink;
    use crate::game::domain::session_object::{SessionConfig, SessionObject};
    use crate::game::dto::Master;
    use crate::game::dto::input::magic_use_request_dto::MagicUseRequestDto;
    use crate::game::service::game_context::GameContext;
    use crate::game::service::magic_input_handler::MagicLookup;

    struct NoMagic;

    impl MagicLookup for NoMagic {
        fn parse_magic(
            &self,
            _: i64,
            _: i64,
            _: &std::collections::HashSet<i64>,
        ) -> Option<Arc<BoundMagic>> {
            None
        }
        fn get_magic(&self, _: i64) -> Option<Arc<BoundMagic>> {
            None
        }
    }

    // No Java test. A player object started in a session subscribes to the session's own
    // MagicInputHandler, so a rejected cast shows as Hindered.
    #[test]
    fn a_rejected_cast_hinders_the_caster() {
        let context = GameContext::for_test_with(
            Parameters::new(Arc::new(MapParameterSource::new())),
            Arc::new(PrefabProvider::new()),
        );
        context.init(SessionObject::new(
            SessionConfig::new("s", 1, 2),
            Arc::new(RecordingSink::default()),
        ));
        context.set_magic_parser(Arc::new(NoMagic));
        let player = context.spawn(Master::LeftPlayer, PrefabType::Player, Vector3::ZERO);
        player.set_status(Status::Idle);
        let setter = PlayerStatusSetter::new(&player);
        player.add_component_immediately(setter.clone());
        setter.start();

        let handler = context.get_magic_input_handler().expect("a handler");
        handler.handle_input(
            &context,
            1,
            &MagicUseRequestDto {
                r#type: None,
                magic_id: 0,
                id: 1,
                position: Some(Vector3::ZERO),
            },
        );

        assert_eq!(player.get_status(), Status::Hindered);
    }
}
