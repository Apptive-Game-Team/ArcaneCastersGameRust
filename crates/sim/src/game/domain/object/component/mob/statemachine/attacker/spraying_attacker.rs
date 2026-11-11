//! Port of `J/game/domain/object/component/mob/statemachine/attacker/SprayingAttacker.java`.

use std::rc::{Rc, Weak};

use super::behavior_mob::{AsBehaviorMob, Behavior, BehaviorMob};
use crate::game::domain::attack_info::AttackInfo;
use crate::game::domain::object::component::effect::effect_application::EffectApplication;
use crate::game::domain::object::component::effect::receiver::effect_receiver::EffectReceiver;
use crate::game::domain::object::component::mob::mob::Mob;
use crate::game::domain::object::component::mob::projection;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::Effect;

pub struct SprayingAttacker {
    parent: BehaviorMob,
}

impl SprayingAttacker {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        game_object: &GameObject,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
        damage: i32,
        effect: Effect,
        projectile: &str,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this: &Weak<Self>| {
            Self::build(
                game_object,
                this,
                max_hp,
                speed,
                target_mask,
                attack_interval,
                attack_range,
                damage,
                effect,
                projectile,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build<T: AsBehaviorMob + 'static>(
        game_object: &GameObject,
        this: &Weak<T>,
        max_hp: i32,
        speed: f32,
        target_mask: i32,
        attack_interval: f32,
        attack_range: f32,
        damage: i32,
        effect: Effect,
        projectile: &str,
    ) -> Self {
        let parent = BehaviorMob::build(
            game_object,
            this,
            max_hp,
            speed,
            target_mask,
            attack_interval,
            attack_range,
            None,
            false,
        );
        let sprayer = game_object.downgrade();
        let projectile = projectile.to_string();
        // Java's lambda reads the `attackRange` field each time it runs.
        let mob = this.clone();
        let behavior: Behavior = Rc::new(move |target: &GameObjectRef| {
            let (Some(sprayer), Some(mob)) = (sprayer.upgrade(), mob.upgrade()) else {
                return false;
            };
            let attack_range = mob.as_behavior_mob().get_attack_range();
            spray(&sprayer, target, attack_range, damage, effect, &projectile)
        });
        parent.set_behavior(Some(behavior));
        Self { parent }
    }
}

fn spray(
    sprayer: &GameObjectRef,
    target: &GameObject,
    attack_range: f32,
    damage: i32,
    effect: Effect,
    projectile: &str,
) -> bool {
    let direction = target
        .get_position()
        .subtract(sprayer.get_position())
        .normalize();
    let radius = attack_range / 2.0;
    let projectile_start = sprayer
        .get_position()
        .plus(direction.normalize().multiply(radius * 2.0));
    projection::create_projection_between_positions(
        &sprayer.get_game_context(),
        projectile_start,
        projectile_start.plus(direction.normalize()),
        projectile,
        0.5,
    );
    projection::create_projection_from_object(
        &sprayer.get_game_context(),
        sprayer,
        projectile_start,
        "SprayRelease",
        0.5,
    );
    let attack_info =
        AttackInfo::with_elements(damage, sprayer.element_total()).with_attacker(sprayer);
    let mobs = collided_mobs(sprayer, radius, direction);
    if mobs.is_empty() {
        return false;
    }
    for collided_mob in &mobs {
        collided_mob.on_damaged(attack_info.clone());
    }
    for collided_mob in &mobs {
        let collided_object = collided_mob.game_object();
        if let Some(effect_receiver) = collided_object.get_component::<dyn EffectReceiver>() {
            effect_receiver
                .on_receive_application(&EffectApplication::new(effect, Some(sprayer.clone())));
        }
    }
    true
}

/// Java collects these into a `HashSet`, whose iteration order is arbitrary; the port keeps the
/// order they were found in.
fn collided_mobs(sprayer: &GameObject, radius: f32, direction: Vector3) -> Vec<Rc<dyn Mob>> {
    let mut collided_mobs: Vec<Rc<dyn Mob>> = Vec::new();
    for index in 0..2 {
        for mob in mono_collided_mobs(sprayer, radius, direction, index) {
            if !collided_mobs
                .iter()
                .any(|known| std::ptr::addr_eq(Rc::as_ptr(known), Rc::as_ptr(&mob)))
            {
                collided_mobs.push(mob);
            }
        }
    }
    collided_mobs
}

fn mono_collided_mobs(
    sprayer: &GameObject,
    radius: f32,
    direction: Vector3,
    index: i32,
) -> Vec<Rc<dyn Mob>> {
    sprayer
        .get_game_context()
        .get_physics()
        .overlap_sphere_all(collider_position(sprayer, radius, direction, index), radius)
        .iter()
        .filter_map(|game_object| game_object.get_component::<dyn Mob>())
        .collect()
}

fn collider_position(sprayer: &GameObject, radius: f32, direction: Vector3, index: i32) -> Vector3 {
    let distance = radius + (index * 2) as f32 * radius;
    sprayer
        .get_position()
        .plus(direction.normalize().multiply(distance))
}

impl AsBehaviorMob for SprayingAttacker {
    fn as_behavior_mob(&self) -> &BehaviorMob {
        &self.parent
    }
}

crate::impl_behavior_mob_component!(SprayingAttacker);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::test_support::{context, detached};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::Master;
    use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
    use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;

    #[test]
    fn emitted_spray_keeps_its_pose_when_no_mob_is_hit() {
        let context = context();
        let sprayer = detached(
            &context,
            Master::LeftPlayer,
            PrefabType::FireSpirit,
            Vector3::ZERO,
        );
        let target = detached(
            &context,
            Master::RightPlayer,
            PrefabType::Wall,
            Vector3::RIGHT,
        );

        assert!(!spray(
            &sprayer,
            &target,
            2.0,
            10,
            Effect::Burn,
            "SprayedFlame"
        ));
        let cues = context.drain_events::<ProjectileDto>();
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].r#type, "SprayedFlame");
        assert_eq!(cues[1].r#type, "SprayRelease");
        assert_eq!(cues[1].end, cues[0].start);
        assert_eq!(cues[1].duration, cues[0].duration);
        assert!(
            matches!(&cues[1].start, ProjectileTarget::Reference(source) if source.id == sprayer.get_id())
        );
    }
}
