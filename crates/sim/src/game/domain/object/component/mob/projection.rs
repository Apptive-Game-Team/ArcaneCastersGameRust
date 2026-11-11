//! `ObjectsInfoDtoBuilder.createProjection` for the mob classes. No Java file maps here.
//!
//! Java adds a `ProjectileDto` to the frame builder; the port queues it as a context event that
//! the frame builder drains, as the effect components already do.

use crate::game::domain::object::game_object::GameObject;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::frame::projectile::position_projectile_target::PositionProjectileTarget;
use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;
use crate::game::service::game_context::GameContext;

/// `ObjectsInfoDtoBuilder.NO_WIDTH`.
pub const NO_WIDTH: f32 = 0.0;

fn reference(game_object: &GameObject) -> ProjectileTarget {
    ProjectileTarget::Reference(ReferenceProjectileTarget {
        id: game_object.get_id(),
    })
}

fn position(position: Vector3) -> ProjectileTarget {
    ProjectileTarget::Position(PositionProjectileTarget {
        x: position.x,
        y: position.y,
        z: position.z,
    })
}

/// `createProjection(start, destination, type, duration, width)`.
pub fn create_projection_targets(
    game_context: &GameContext,
    start: ProjectileTarget,
    end: ProjectileTarget,
    projectile_type: &str,
    duration: f32,
    width: f32,
) {
    game_context.add_event(ProjectileDto {
        r#type: projectile_type.to_string(),
        start,
        end,
        duration,
        width,
    });
}

/// `createProjection(GameObject start, GameObject end, type, duration)`.
pub fn create_projection(
    game_context: &GameContext,
    start: &GameObject,
    end: &GameObject,
    projectile_type: &str,
    duration: f32,
) {
    create_projection_targets(
        game_context,
        reference(start),
        reference(end),
        projectile_type,
        duration,
        NO_WIDTH,
    );
}

pub fn create_projection_from_object(
    game_context: &GameContext,
    source: &GameObject,
    destination: Vector3,
    projectile_type: &str,
    duration: f32,
) {
    create_projection_from_object_with_width(
        game_context,
        source,
        destination,
        projectile_type,
        duration,
        NO_WIDTH,
    );
}

pub fn create_projection_from_object_with_width(
    game_context: &GameContext,
    source: &GameObject,
    destination: Vector3,
    projectile_type: &str,
    duration: f32,
    width: f32,
) {
    create_projection_targets(
        game_context,
        reference(source),
        position(destination),
        projectile_type,
        duration,
        width,
    );
}

pub fn summon_release(game_context: &GameContext, source: &GameObject, destination: Vector3) {
    create_projection_from_object(game_context, source, destination, "SummonRelease", 0.5);
}

/// `createProjection(GameObject start, GameObject end, type, duration, width)`.
pub fn create_projection_with_width(
    game_context: &GameContext,
    start: &GameObject,
    end: &GameObject,
    projectile_type: &str,
    duration: f32,
    width: f32,
) {
    create_projection_targets(
        game_context,
        reference(start),
        reference(end),
        projectile_type,
        duration,
        width,
    );
}

/// `createProjection(Vector3 start, Vector3 end, type, duration)`.
pub fn create_projection_between_positions(
    game_context: &GameContext,
    start: Vector3,
    end: Vector3,
    projectile_type: &str,
    duration: f32,
) {
    create_projection_targets(
        game_context,
        position(start),
        position(end),
        projectile_type,
        duration,
        NO_WIDTH,
    );
}
