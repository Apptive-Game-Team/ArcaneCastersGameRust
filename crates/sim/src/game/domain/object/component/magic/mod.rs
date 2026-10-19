//! Ported from J/game/domain/object/component/magic.
//!
//! The components a cast leaves on the objects it spawns: shots, explosions, drops, totems,
//! spawners and the channelled beam.

use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::frame::projectile::position_projectile_target::PositionProjectileTarget;
use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;
use crate::game::service::game_context::GameContext;

pub mod bomb_sprite_bomb;
pub mod boulder_strike_shot;
pub mod chain_shot;
pub mod crater_ember;
pub mod crater_spawner;
pub mod drop;
pub mod explode;
pub mod firework_launcher;
pub mod flame_launcher;
pub mod frenzy_totem;
pub mod grass_spread;
pub mod leafair;
pub mod lightning_cloud;
pub mod limited_sequence_spawner;
pub mod magic_component;
pub mod mind_control_shot;
pub mod on_start_seed_spirit_evolver;
pub mod overgrowth_explosion;
pub mod push_shot;
pub mod rallying_totem;
pub mod razor_gale;
pub mod rolling_rock;
pub mod rune;
pub mod seed_spirit_evolver;
pub mod sequential_line_spawner;
pub mod shock_overload_explosion;
pub mod shock_trap_detector;
pub mod shot;
pub mod spawner;
pub mod spirit_bomb_channel;
pub mod tidal_warhead_projectile;
pub mod tornado;
pub mod vine_hit_tracker;
pub mod vine_spawn_context;
pub mod vine_toss;
pub mod vine_world_growth;
pub mod water_explode;
pub mod wind_blade_shot;

/// `TargetRelation.canAttack(self, target)` (J/.../mob/detector/TargetRelation.java), kept here
/// until the mob track ports that class: the same three rules, in the same order.
pub(crate) fn can_attack(source: &GameObject, target: &GameObject) -> bool {
    use crate::game::domain::object::component::effect::statuseffect::frenzy_status_effect::FrenzyStatusEffect;
    if std::ptr::eq(source, target) {
        return false;
    }
    // a dying object is already lost, so nobody wastes attacks on it
    if target.is_dying() {
        return false;
    }
    FrenzyStatusEffect::is_active_on(source) || target.get_master() != source.get_master()
}

/// `ObjectsInfoDtoBuilder.createProjection(Vector3, Vector3, type, duration)`.
pub(crate) fn create_projection_between_positions(
    context: &GameContext,
    start: Vector3,
    end: Vector3,
    projectile_type: &str,
    duration: f32,
) {
    context.add_event(ProjectileDto {
        r#type: projectile_type.to_string(),
        start: ProjectileTarget::Position(position_target(start)),
        end: ProjectileTarget::Position(position_target(end)),
        duration,
        width: 0.0,
    });
}

/// `ObjectsInfoDtoBuilder.createProjection(GameObject, GameObject, type, duration, width)`.
pub(crate) fn create_projection_between_objects(
    context: &GameContext,
    start: &GameObject,
    end: &GameObject,
    projectile_type: &str,
    duration: f32,
    width: f32,
) {
    context.add_event(ProjectileDto {
        r#type: projectile_type.to_string(),
        start: ProjectileTarget::Reference(ReferenceProjectileTarget { id: start.get_id() }),
        end: ProjectileTarget::Reference(ReferenceProjectileTarget { id: end.get_id() }),
        duration,
        width,
    });
}

fn position_target(position: Vector3) -> PositionProjectileTarget {
    PositionProjectileTarget {
        x: position.x,
        y: position.y,
        z: position.z,
    }
}

/// Java's `Left` side shoots to the right and `Right` to the left; `Master.None` has no forward
/// side (the same convention `WindPushComponent` uses, since a GameObject carries no facing).
pub(crate) fn forward_direction(master: crate::game::dto::Master) -> Option<Vector3> {
    match master {
        crate::game::dto::Master::LeftPlayer => Some(Vector3::RIGHT),
        crate::game::dto::Master::RightPlayer => Some(Vector3::LEFT),
        crate::game::dto::Master::None => None,
    }
}

/// `Math.round(float)`: half rounds up.
pub(crate) fn java_round(value: f32) -> i32 {
    (value as f64 + 0.5).floor() as i32
}

/// `target.getComponents(Mob.class)` cast to `Damageable`, which `Mob` implements in Java.
pub(crate) fn mob_damageables(
    target: &GameObject,
) -> Vec<std::rc::Rc<dyn crate::game::domain::object::component::damageable::Damageable>> {
    use crate::game::domain::object::component::component::{downcast_component, is_instance};
    use crate::game::domain::object::component::damageable::Damageable;
    use crate::game::domain::object::component::mob::mob::Mob;
    target
        .get_all_components()
        .iter()
        .filter(|component| is_instance::<dyn Mob>(component.as_ref()))
        .filter_map(downcast_component::<dyn Damageable>)
        .collect()
}
