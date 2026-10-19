//! Port of `J/game/domain/AttackInfo.java`.

use std::collections::BTreeSet;

use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Effect;

/// One hit. Java keeps the elements in a `HashSet` of enums, whose order is the enum hash; the
/// port keeps them in enum order. `effect` is `None` where Java leaves the field null.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttackInfo {
    pub damage: i32,
    pub element: BTreeSet<ElementType>,
    pub effect: Option<Effect>,
    /// id of the GameObject that dealt this hit; 0 when the source is not a single object
    pub attacker_id: i32,
}

impl AttackInfo {
    pub fn new(damage: i32, element: ElementType) -> Self {
        Self {
            damage,
            element: BTreeSet::from([element]),
            effect: None,
            attacker_id: 0,
        }
    }

    pub fn with_elements(damage: i32, element_set: BTreeSet<ElementType>) -> Self {
        Self {
            damage,
            element: element_set,
            effect: None,
            attacker_id: 0,
        }
    }

    pub fn with_attacker(mut self, attacker: &GameObject) -> Self {
        self.attacker_id = attacker.get_id();
        self
    }

    pub fn get_damage(&self) -> i32 {
        self.damage
    }

    pub fn set_damage(&mut self, damage: i32) {
        self.damage = damage;
    }

    pub fn get_element(&self) -> &BTreeSet<ElementType> {
        &self.element
    }

    pub fn get_effect(&self) -> Option<Effect> {
        self.effect
    }

    pub fn set_effect(&mut self, effect: Option<Effect>) {
        self.effect = effect;
    }

    pub fn get_attacker_id(&self) -> i32 {
        self.attacker_id
    }
}
