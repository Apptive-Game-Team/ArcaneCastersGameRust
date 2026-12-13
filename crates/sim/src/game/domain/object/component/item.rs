//! Port of `J/game/domain/object/component/Item.java`.

use std::cell::RefCell;
use std::rc::Rc;

use tracing::info;

use super::component::{Component, ComponentBase};
use super::mob::detector::target_relation::is_unit;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};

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

    fn can_carry(&self, target: &GameObject) -> bool {
        target.is_active()
            && !target.is_dying()
            && target.get_master() == self.game_object().get_master()
            && is_unit(target)
    }

    pub fn carrier_id(object: &GameObject) -> Option<i32> {
        if object.get_type()
            != crate::game::domain::object::prefab::prefab_type::PrefabType::HealingTotem
        {
            return None;
        }
        object
            .get_component::<Self>()?
            .get_parent()
            .map(|unit| unit.get_id())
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
            if self.can_carry(&parent) {
                game_object.set_position(parent.get_position());
                return;
            }
            self.parent.borrow_mut().take();
            game_object.apply_update();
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
            .find(|overlap| self.can_carry(overlap));
        if let Some(overlap) = picked_up {
            info!(
                "Item {} is picked up by {}",
                game_object.get_id(),
                overlap.get_id()
            );
            *self.parent.borrow_mut() = Some(overlap);
            game_object.apply_update();
        }
    }
}
