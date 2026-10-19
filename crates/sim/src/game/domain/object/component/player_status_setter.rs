//! Port of `J/game/domain/object/component/PlayerStatusSetter.java`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use super::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Status;
use crate::game::dto::input::input_handle_event::InputHandleEvent;
use crate::game::dto::input::input_result_code::InputResultCode;
use crate::game::util::synchronous_flow_publisher::{FlowSubscription, SynchronousFlowPublisher};

/// What `MagicInputHandler` publishes to. Java's `getMagicInputHandler().subscribe(..)` is
/// `ctx.service::<InputEventPublisher>()` here: whoever builds the `MagicInputHandler` keeps its
/// publisher in an `Rc` and registers a clone of that `Rc` with `ctx.insert_service`.
pub type InputEventPublisher = SynchronousFlowPublisher<InputHandleEvent>;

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
        let publisher = self
            .game_context()
            .service::<InputEventPublisher>()
            .expect("MagicInputHandler is not registered with the game context");
        let weak = self.self_ref.clone();
        let subscription = publisher.subscribe(move |event| {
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
