//! Port of `J/game/domain/object/component/magic/Leafair.java`.

use std::rc::Rc;

use super::drop::Drop;
use super::provisional_mob::{FallingMagic, mob_damageables};
use crate::component_interfaces;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::gauge_component::GaugeComponent;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::physic::collidable::Collidable;
use crate::game::domain::object::component::timed_self_destroyer::TimedSelfDestroyer;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::frame::gauge_dto::GaugeDto;
use crate::game::dto::{Effect, Master, Status};

pub struct Leafair {
    drop: Drop,
    heal_amount: i32,
    radius: f32,
}

impl Leafair {
    pub fn new(game_object: &GameObject, damage: i32, heal_amount: i32, radius: f32) -> Rc<Self> {
        Rc::new(Self {
            drop: Drop::build(game_object, damage),
            heal_amount,
            radius,
        })
    }

    fn handle_ally(&self, target: &GameObjectRef) -> bool {
        let mut handled = false;
        let mobs = mob_damageables(target);
        if !mobs.is_empty() {
            let heal = AttackInfo::new(-self.heal_amount, ElementType::None);
            for mob in mobs {
                mob.on_damaged(heal.clone());
            }
            handled = true;
        }
        if let Some(timed_self_destroyer) = target.get_component::<TimedSelfDestroyer>() {
            timed_self_destroyer.recover();
            handled = true;
        }
        handled
    }

    fn handle_enemy(&self, target: &GameObjectRef) -> bool {
        let damageables = target.get_components::<dyn Damageable>();
        if damageables.is_empty() {
            return false;
        }
        let game_object = self.game_object();
        target.set_status(Status::Damaged);
        let attack_info =
            AttackInfo::with_elements(self.drop.get_damage(), game_object.element_total())
                .with_attacker(&game_object);
        for damageable in damageables {
            damageable.on_damaged(attack_info.clone());
        }
        if let Some(effect_receiver) = target.get_component::<dyn EffectReceiver>() {
            effect_receiver.on_receive(Effect::Snared);
        }
        game_object.set_status(Status::Attack);
        true
    }
}

impl Mob for Leafair {
    fn apply_damage(&self, attack_info: AttackInfo) {
        Mob::apply_damage(&self.drop, attack_info);
    }
}

impl Damageable for Leafair {
    fn on_damaged(&self, attack_info: AttackInfo) {
        self.drop.on_damaged(attack_info);
    }

    fn on_damaged_with_delay(&self, attack_info: AttackInfo, delay: f32) {
        self.drop.on_damaged_with_delay(attack_info, delay);
    }
}

impl GaugeComponent for Leafair {
    fn get_gauge(&self) -> GaugeDto {
        self.drop.mob.get_gauge()
    }
}

impl FallingMagic for Leafair {}

impl Collidable for Leafair {
    fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {
        // Leafair uses overlapSphereAll in update because same-owner collisions are filtered out.
    }
}

impl Component for Leafair {
    fn base(&self) -> &ComponentBase {
        Component::base(&self.drop)
    }

    fn update(&self) {
        self.drop.update_drop();
        let game_object = self.game_object();
        if game_object.is_destroyed() {
            return;
        }
        for target in self
            .game_context()
            .overlap_sphere_all_of(&game_object, self.radius)
        {
            if Rc::ptr_eq(&target, &game_object) || target.is_destroyed() {
                continue;
            }
            let owner = game_object.get_master();
            if owner != Master::None && target.get_master() == owner {
                if self.handle_ally(&target) {
                    game_object.set_status(Status::Attack);
                    game_object.destroy();
                    return;
                }
                continue;
            }
            if self.handle_enemy(&target) {
                game_object.destroy();
                return;
            }
        }
    }

    component_interfaces!(Mob, Damageable, GaugeComponent, Collidable, FallingMagic);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, TestMob, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;
    use crate::game::util::physics::Physics;

    use crate::game::domain::object::component::test_support::FixedPhysics;

    fn leafair(
        context: &crate::game::service::game_context::GameContext,
    ) -> (GameObjectRef, Rc<Leafair>) {
        let object = detached(
            context,
            Master::LeftPlayer,
            PrefabType::Leafair,
            Vector3::new(3.0, 3.0, 3.0),
        );
        let leafair = Leafair::new(&object, 6, 4, 2.0);
        object.add_component_immediately(leafair.clone());
        (object, leafair)
    }

    #[test]
    fn heals_an_allied_mob_in_range_and_is_spent() {
        let context = context();
        context.set_delta_time(0.0);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone() as Rc<dyn Physics>);
        let (object, leafair) = leafair(&context);
        let ally = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::new(3.0, 3.0, 3.0),
        );
        let ally_mob = TestMob::new(&ally, 10, 1.0);
        ally.add_component_immediately(ally_mob);
        physics.objects.borrow_mut().push(ally.clone());

        leafair.update();

        assert!(object.is_destroyed());
        assert_eq!(object.get_status(), Status::Destroyed);
    }

    #[test]
    fn damages_and_snares_an_enemy_in_range() {
        let context = context();
        context.set_delta_time(0.0);
        let physics = Rc::new(FixedPhysics::default());
        context.set_physics(physics.clone() as Rc<dyn Physics>);
        let (object, leafair) = leafair(&context);
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(3.0, 3.0, 3.0),
        );
        let damageable = RecordingDamageable::new(&enemy);
        enemy.add_component_immediately(damageable.clone());
        physics.objects.borrow_mut().push(enemy.clone());

        leafair.update();

        assert_eq!(damageable.hits.borrow().len(), 1);
        assert_eq!(damageable.hits.borrow()[0].0.damage, 6);
        assert!(object.is_destroyed());
    }

    #[test]
    fn ignores_collisions_because_it_works_by_area() {
        let context = context();
        let (object, leafair) = leafair(&context);
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::ZERO,
        );
        let damageable = RecordingDamageable::new(&enemy);
        enemy.add_component_immediately(damageable.clone());

        leafair.on_collision_with_enemy(&enemy);

        assert!(damageable.hits.borrow().is_empty());
        assert!(!object.is_destroyed());
    }
}
