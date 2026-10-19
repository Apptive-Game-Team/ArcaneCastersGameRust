//! Port of `J/game/domain/object/component/magic/Drop.java`.
//!
//! `Drop` extends `Mob` in Java (hp 1, speed 0), so a falling magic can be hit and killed like a
//! unit. `Leafair` extends `Drop` and embeds one here; the pieces it overrides are the
//! `Collidable` hook and `update`.

use std::cell::Cell;
use std::rc::Rc;

use super::provisional_mob::{FallingMagic, ProvisionalMob};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::Status;
use crate::game::dto::frame::gauge_dto::GaugeDto;

pub struct Drop {
    base: ComponentBase,
    pub(crate) mob: ProvisionalMob,
    pub(crate) direction: Cell<i32>,
    damage: i32,
}

impl Drop {
    pub const SPEED: i32 = 5;

    pub fn new(game_object: &GameObject, damage: i32) -> Rc<Self> {
        Rc::new(Self::build(game_object, damage))
    }

    /// The value itself, for a subclass that embeds it.
    pub(crate) fn build(game_object: &GameObject, damage: i32) -> Self {
        Self {
            base: ComponentBase::new(game_object),
            mob: ProvisionalMob::new(1, 0.0),
            direction: Cell::new(-1),
            damage,
        }
    }

    pub(crate) fn get_damage(&self) -> i32 {
        self.damage
    }

    pub fn get_hp(&self) -> i32 {
        self.mob.get_hp()
    }

    pub(crate) fn on_death(&self) {
        self.direction.set(0);
        self.game_object().destroy();
    }

    /// `Drop.update()` including `Mob.update()`.
    pub(crate) fn update_drop(&self) {
        let context = self.game_context();
        self.mob
            .handle_delayed_attack_info(context.get_delta_time(), |attack_info| {
                Damageable::on_damaged(self, attack_info)
            });
        let game_object = self.game_object();
        game_object.set_position(game_object.get_position().plus_xyz(
            0.0,
            self.direction.get() as f32 * Self::SPEED as f32 * context.get_delta_time(),
            0.0,
        ));
        if game_object.get_position().get_y() < 0.0 {
            game_object.destroy();
        }
    }
}

impl Mob for Drop {
    fn apply_damage(&self, attack_info: AttackInfo) {
        self.mob
            .apply_damage(&self.game_object(), attack_info, || self.on_death());
    }
}

impl Damageable for Drop {
    fn on_damaged(&self, attack_info: AttackInfo) {
        self.mob
            .on_damaged(&self.game_object(), attack_info, || self.on_death());
    }

    fn on_damaged_with_delay(&self, attack_info: AttackInfo, delay: f32) {
        self.mob.on_damaged_with_delay(attack_info, delay);
    }
}

impl GaugeComponent for Drop {
    fn get_gauge(&self) -> GaugeDto {
        self.mob.get_gauge()
    }
}

impl FallingMagic for Drop {}

impl Collidable for Drop {
    fn on_collision_with_enemy(&self, other_object: &GameObjectRef) {
        let damageables = other_object.get_components::<dyn Damageable>();
        if damageables.is_empty() {
            return;
        }
        self.direction.set(0);
        let game_object = self.game_object();
        game_object.set_status(Status::Attack);
        other_object.set_status(Status::Damaged);
        for damageable in damageables {
            damageable.on_damaged(
                AttackInfo::with_elements(self.damage, game_object.element_total())
                    .with_attacker(&game_object),
            );
        }
        game_object.destroy();
    }
}

impl Component for Drop {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        self.update_drop();
    }

    component_interfaces!(Mob, Damageable, GaugeComponent, Collidable, FallingMagic);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    #[test]
    fn falls_at_five_units_per_second_and_is_destroyed_below_the_ground() {
        let context = context();
        context.set_delta_time(0.5);
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockDrop,
            Vector3::new(3.0, 3.0, 3.0),
        );
        let drop = Drop::new(&object, 4);

        drop.update();
        assert_eq!(object.get_position(), Vector3::new(3.0, 0.5, 3.0));
        assert!(!object.is_destroyed());

        drop.update();
        assert!(object.is_destroyed());
    }

    #[test]
    fn hits_the_first_enemy_it_touches_with_its_element_and_vanishes() {
        let context = context();
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockDrop,
            Vector3::new(3.0, 3.0, 3.0),
        );
        object.set_element(ElementType::Rock);
        let drop = Drop::new(&object, 4);
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        let damageable = RecordingDamageable::new(&enemy);
        enemy.add_component_immediately(damageable.clone());

        drop.on_collision_with_enemy(&enemy);

        let hits = damageable.hits.borrow();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.damage, 4);
        assert_eq!(hits[0].0.element, [ElementType::Rock].into());
        assert!(object.is_destroyed());
        assert_eq!(drop.direction.get(), 0);
    }

    #[test]
    fn one_point_of_damage_destroys_it() {
        let context = context();
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockDrop,
            Vector3::new(3.0, 3.0, 3.0),
        );
        let drop = Drop::new(&object, 4);
        object.add_component_immediately(drop.clone());

        drop.on_damaged(AttackInfo::new(1, ElementType::None));

        assert_eq!(drop.get_hp(), 0);
        assert!(object.is_destroyed());
    }
}
