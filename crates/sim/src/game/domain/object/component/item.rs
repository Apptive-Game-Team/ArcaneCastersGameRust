//! Port of `J/game/domain/object/component/Item.java`.

use std::cell::RefCell;
use std::rc::Rc;

use tracing::info;

use super::component::{Component, ComponentBase};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::Master;

pub struct Item {
    base: ComponentBase,
    parent: RefCell<Option<GameObjectRef>>,
}

impl Item {
    pub fn new(game_object: &GameObject) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            parent: RefCell::new(None),
        })
    }

    pub fn get_parent(&self) -> Option<GameObjectRef> {
        self.parent.borrow().clone()
    }
}

impl Component for Item {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        let game_object = self.game_object();
        if let Some(parent) = self.get_parent() {
            game_object.set_position(parent.get_position());
            return;
        }

        let Some(radius) = game_object
            .get_first_circle_collider()
            .and_then(|collider| collider.as_circle().map(|circle| circle.get_radius()))
        else {
            return;
        };
        let picked_up = self
            .game_context()
            .overlap_sphere_all_of(&game_object, radius)
            .into_iter()
            .filter(|overlap| {
                overlap.get_master() == Master::None
                    || overlap.get_master() == game_object.get_master()
            })
            .find(|overlap| overlap.get_id() != game_object.get_id());
        if let Some(overlap) = picked_up {
            info!(
                "Item {} is picked up by {}",
                game_object.get_id(),
                overlap.get_id()
            );
            *self.parent.borrow_mut() = Some(overlap);
        }
    }
}
