//! Port of `J/game/domain/object/component/mob/statemachine/attacker/RockGolemMob.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob, DirectiveMoveState, MoveState};
use super::melee_attack_mob::MeleeAttackMob;
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::component::{Component, ComponentBase};
use crate::game::domain::object::component::damageable::Damageable;
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::mob::mob::{self, Mob, MobBase};
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::dto::{Effect, Status};

const KNOCKBACK_STRENGTH: f32 = 0.25;

pub struct RockGolemMob {
    parent: MeleeAttackMob,
}

impl RockGolemMob {
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            Self::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                damage,
                attack_interval,
            )
        })
    }

    pub fn build<T: AsBehaviorMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        damage: i32,
        attack_interval: f32,
    ) -> Self {
        let parent = MeleeAttackMob::build(
            game_object,
            this,
            max_hp,
            speed,
            target_mask,
            damage,
            attack_interval,
        );
        let attacker = game_object.downgrade();
        let behavior: Behavior = Rc::new(move |target: &GameObjectRef| {
            let Some(damageable) = target.get_component::<dyn Damageable>() else {
                return false;
            };
            let Some(attacker) = attacker.upgrade() else {
                return false;
            };
            damageable.on_damaged(AttackInfo::with_elements(damage, attacker.element_total()));
            if let Some(effect_receiver) = target.get_component::<dyn EffectReceiver>() {
                let direction = target
                    .get_position()
                    .subtract(attacker.get_position())
                    .grounded()
                    .normalize();
                effect_receiver.on_receive_directional(
                    Effect::Knockback,
                    direction,
                    KNOCKBACK_STRENGTH,
                );
            }
            attacker.set_status(Status::Attack);
            true
        });
        parent.as_behavior_mob().set_behavior(Some(behavior));
        Self { parent }
    }
}

impl AsBehaviorMob for RockGolemMob {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        self.parent.as_behavior_mob()
    }
}

impl Component for RockGolemMob {
    fn base(&self) -> &ComponentBase {
        self.mob_base().component_base()
    }

    fn start(&self) {
        self.as_behavior_mob().start();
    }

    fn update(&self) {
        self.as_behavior_mob().update();
    }

    fn on_destroy(&self) {
        self.as_behavior_mob().on_destroy();
    }

    crate::behavior_mob_interfaces!();
}

impl Mob for RockGolemMob {
    fn mob_base(&self) -> &MobBase {
        self.as_behavior_mob().mob_base()
    }

    fn on_death(&self) {
        self.as_behavior_mob().on_death();
    }

    fn apply_damage(&self, mut attack_info: AttackInfo) {
        let behavior = self.as_behavior_mob();
        if attack_info.damage > 0
            && (behavior.is_in_state::<MoveState>() || behavior.is_in_state::<DirectiveMoveState>())
        {
            attack_info.damage = attack_info.damage / 2 + attack_info.damage % 2;
        }
        mob::apply_damage(self.mob_base(), attack_info);
    }
}

crate::impl_mob_damageable!(RockGolemMob);
crate::impl_mob_traits!(RockGolemMob);
crate::impl_behavior_mob_traits!(RockGolemMob);

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::component_interfaces;
    use crate::game::domain::magic::element_type::ElementType;
    use crate::game::domain::object::component::physic::collidable::Collidable;
    use crate::game::domain::object::component::test_support::{
        RecordingDamageable, context, detached,
    };
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::domain::object::vector3::Vector3;
    use crate::game::dto::Master;

    struct RecordingReceiver {
        base: ComponentBase,
        knockbacks: RefCell<Vec<(Effect, Vector3, f32)>>,
    }

    impl Collidable for RecordingReceiver {
        fn on_collision_with_enemy(&self, _other_object: &GameObjectRef) {}
    }

    impl EffectReceiver for RecordingReceiver {
        fn on_receive(&self, _effect: Effect) {}

        fn on_receive_directional(&self, effect: Effect, direction: Vector3, prox: f32) {
            self.knockbacks.borrow_mut().push((effect, direction, prox));
        }
    }

    impl Component for RecordingReceiver {
        fn base(&self) -> &ComponentBase {
            &self.base
        }

        component_interfaces!(Collidable, EffectReceiver);
    }

    #[test]
    fn guard_halves_damage_only_while_moving_and_preserves_healing() {
        let context = context();
        let object = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockGolem,
            Vector3::ZERO,
        );
        let enemy = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(5.0, 0.0, 0.0),
        );
        enemy.set_status(Status::Idle);
        enemy.add_collider(
            crate::game::domain::object::component::physic::circle_collider::CircleCollider::new(
                &enemy, 0.3, false,
            ),
        );
        let mob = RockGolemMob::new(&object, 100, 1.0, 1, 7, 1.0);
        mob.as_behavior_mob().take_target(enemy);
        mob.as_behavior_mob().set_move();
        assert!(mob.as_behavior_mob().is_in_state::<MoveState>());
        mob.on_damaged(AttackInfo::new(20, ElementType::Rock));
        assert_eq!(mob.get_hp(), 90);
        mob.apply_damage(AttackInfo::new(5, ElementType::Fire));
        assert_eq!(mob.get_hp(), 87);
        mob.on_damaged(AttackInfo::new(-10, ElementType::Nature));
        assert_eq!(mob.get_hp(), 97);
        mob.as_behavior_mob().set_attack();
        mob.on_damaged(AttackInfo::new(20, ElementType::Rock));
        assert_eq!(mob.get_hp(), 77);
        mob.as_behavior_mob().set_idle();
        mob.on_damaged(AttackInfo::new(20, ElementType::Rock));
        assert_eq!(mob.get_hp(), 57);
    }

    #[test]
    fn melee_attack_damages_and_lightly_knocks_target_away() {
        let context = context();
        let rock_golem = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::RockGolem,
            Vector3::new(1.0, 0.0, 1.0),
        );
        rock_golem.set_element(ElementType::Rock);
        let target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::FireSlime,
            Vector3::new(1.18, 0.0, 1.24),
        );
        let damageable = RecordingDamageable::new(&target);
        target.add_component_immediately(damageable.clone());
        let receiver = Rc::new(RecordingReceiver {
            base: ComponentBase::new(&target),
            knockbacks: RefCell::new(Vec::new()),
        });
        target.add_component_immediately(receiver.clone());
        context.set_delta_time(1.1);

        let mob = RockGolemMob::new(&rock_golem, 20, 1.0, 1, 7, 1.0);
        mob.as_behavior_mob().set_target(Some(target.clone()));
        mob.as_behavior_mob().set_attack();

        mob.update();

        let hits = damageable.hits.borrow();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, AttackInfo::new(7, ElementType::Rock));
        let knockbacks = receiver.knockbacks.borrow();
        assert_eq!(knockbacks.len(), 1);
        let (effect, direction, strength) = knockbacks[0];
        assert_eq!(effect, Effect::Knockback);
        assert_eq!(strength, 0.25);
        assert!((direction.x - 0.6).abs() < 0.0001);
        assert_eq!(direction.y, 0.0);
        assert!((direction.z - 0.8).abs() < 0.0001);
        assert_eq!(rock_golem.get_status(), Status::Attack);
    }
}
