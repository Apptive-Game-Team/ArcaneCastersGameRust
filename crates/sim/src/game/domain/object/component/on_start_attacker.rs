//! Port of `J/game/domain/object/component/OnStartAttacker.java`.

use std::rc::Rc;

use super::component::{Component, ComponentBase, downcast_component, is_instance};
use super::damageable::Damageable;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::game_object::GameObject;
use crate::game::dto::Master;
use crate::game::util::combat_range;

/// The slice of `VineHitTracker` (magic track) this component calls.
pub trait HitTracker {
    /// True the first time `id` is marked.
    fn mark_if_first_hit(&self, id: i32) -> bool;
}

pub struct OnStartAttacker {
    base: ComponentBase,
    attack_range: f32,
    damage: i32,
    hit_tracker: Option<Rc<dyn HitTracker>>,
}

impl OnStartAttacker {
    pub fn new(game_object: &GameObject, attack_range: f32, damage: i32) -> Rc<Self> {
        Self::with_hit_tracker(game_object, attack_range, damage, None)
    }

    pub fn with_hit_tracker(
        game_object: &GameObject,
        attack_range: f32,
        damage: i32,
        hit_tracker: Option<Rc<dyn HitTracker>>,
    ) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            attack_range,
            damage,
            hit_tracker,
        })
    }
}

impl Component for OnStartAttacker {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn start(&self) {
        let game_object = self.game_object();
        let attack_info = AttackInfo::with_elements(self.damage, game_object.element_total())
            .with_attacker(&game_object);
        let owner = game_object.get_master();

        for target in self.game_context().get_game_objects() {
            if Rc::ptr_eq(&target, &game_object)
                || !target.is_active()
                || !combat_range::contains(&game_object, &target, self.attack_range as f64)
                || !target.has_component::<dyn Mob>()
                || !(owner == Master::None || target.get_master() != owner)
            {
                continue;
            }
            if let Some(hit_tracker) = &self.hit_tracker {
                if !hit_tracker.mark_if_first_hit(target.get_id()) {
                    continue;
                }
            }
            // getComponent(Mob.class).onDamaged(attackInfo): the first component that is a Mob.
            // Mob implements Damageable in Java; the mob track lists both.
            let mob = target
                .get_all_components()
                .iter()
                .find(|component| is_instance::<dyn Mob>(component.as_ref()))
                .and_then(downcast_component::<dyn Damageable>);
            if let Some(mob) = mob {
                mob.on_damaged(attack_info.clone());
            }
        }
    }
}
