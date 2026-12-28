//! Port of `J/game/service/ObjectsInfoDtoBuilder.java`.
//!
//! The builder collects the object changes of one frame for the client. It is the context's
//! [`GameObjectObserver`]: `GameContext::create_game_object` queues and starts the object (the
//! first half of Java's `createGameObject`) and then reports it here, and
//! `GameContext::update_game_object` reports every change. Components that draw a projection
//! reach it through `GameContext::get_objects_info_dto_builder`.

use std::cell::RefCell;
use std::collections::HashMap;

use tracing::trace;

use super::game_context::GameObjectObserver;
use crate::game::domain::object::game_object::{GameObject, GameObjectRef};
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::frame::created_object_dto::CreatedObjectDto;
use crate::game::dto::frame::objects_info_dto::ObjectsInfoDto;
use crate::game::dto::frame::projectile::position_projectile_target::PositionProjectileTarget;
use crate::game::dto::frame::projectile::projectile_dto::ProjectileDto;
use crate::game::dto::frame::projectile::projectile_target::ProjectileTarget;
use crate::game::dto::frame::projectile::reference_projectile_target::ReferenceProjectileTarget;
use crate::game::dto::updated_object_dto::UpdatedObjectDto;

/// A projection with no width decided: the client draws it at its own default.
const NO_WIDTH: f32 = 0.0;

#[derive(Debug, Default)]
struct Frame {
    created_object_dtos: Vec<CreatedObjectDto>,
    updated_object_dtos: Vec<UpdatedObjectDto>,
    // index into updated_object_dtos: ids cannot repeat there, so a lookup here and the first
    // list match are the same entry. Reset together with the list every frame.
    updated_object_dtos_by_id: HashMap<i32, usize>,
    projectile_dtos: Vec<ProjectileDto>,
}

#[derive(Debug, Default)]
pub struct ObjectsInfoDtoBuilder {
    frame: RefCell<Frame>,
}

impl ObjectsInfoDtoBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Hands over this frame's changes and starts the next frame empty.
    pub fn get_objects_info_dto(&self) -> ObjectsInfoDto {
        let frame = std::mem::take(&mut *self.frame.borrow_mut());
        let result = ObjectsInfoDto {
            create: frame.created_object_dtos,
            update: frame.updated_object_dtos,
            projectile: frame.projectile_dtos,
        };
        if !result.create.is_empty() || !result.update.is_empty() {
            trace!("ObjectsInfoDto: {:?}", result);
        }
        result
    }

    /// A projection between two live objects.
    pub fn create_projection_between(
        &self,
        start: &GameObject,
        end: &GameObject,
        r#type: &str,
        duration: f32,
    ) {
        self.create_projection_between_with_width(start, end, r#type, duration, NO_WIDTH);
    }

    /// A projection between two live objects, with its width.
    pub fn create_projection_between_with_width(
        &self,
        start: &GameObject,
        end: &GameObject,
        r#type: &str,
        duration: f32,
        width: f32,
    ) {
        self.create_projection_with_width(
            ProjectileTarget::Reference(ReferenceProjectileTarget { id: start.get_id() }),
            ProjectileTarget::Reference(ReferenceProjectileTarget { id: end.get_id() }),
            r#type,
            duration,
            width,
        );
    }

    /// A projection between two positions.
    pub fn create_projection_at(&self, start: Vector3, end: Vector3, r#type: &str, duration: f32) {
        self.create_projection(
            ProjectileTarget::Position(PositionProjectileTarget::from_position(start)),
            ProjectileTarget::Position(PositionProjectileTarget::from_position(end)),
            r#type,
            duration,
        );
    }

    pub fn create_projection(
        &self,
        start: ProjectileTarget,
        destination: ProjectileTarget,
        r#type: &str,
        duration: f32,
    ) {
        self.create_projection_with_width(start, destination, r#type, duration, NO_WIDTH);
    }

    /// A projection that carries its width. A magic whose hit strength differs from cast to cast
    /// uses it - the spirit_bomb beam does. Projections of a fixed width use the overloads above.
    pub fn create_projection_with_width(
        &self,
        start: ProjectileTarget,
        destination: ProjectileTarget,
        r#type: &str,
        duration: f32,
        width: f32,
    ) {
        self.frame.borrow_mut().projectile_dtos.push(ProjectileDto {
            r#type: r#type.to_string(),
            start,
            end: destination,
            duration,
            width,
        });
    }

    /// The DTO half of Java's `createGameObject`: called once the object started successfully.
    pub fn create_game_object(&self, game_object: &GameObject) {
        let created_object_dto = CreatedObjectDto::new(
            game_object.get_id(),
            game_object.get_type(),
            game_object.get_position(),
            game_object.get_master(),
            game_object.get_gizmos(),
        );
        trace!("CreatedObjectDto: {:?}", created_object_dto);
        self.frame
            .borrow_mut()
            .created_object_dtos
            .push(created_object_dto);
    }

    pub fn update_game_object(&self, game_object: &GameObject) {
        // Read everything from the object before borrowing the frame: the gauge components run
        // component code.
        let frame = self.frame.borrow_mut();
        let index = frame
            .updated_object_dtos_by_id
            .get(&game_object.get_id())
            .copied();
        match index {
            Some(index) => {
                // already in the update list: update it
                let mut updated_object_dto = frame.updated_object_dtos[index].clone();
                drop(frame);
                updated_object_dto.position = game_object.get_position();
                updated_object_dto.facing_x = game_object.facing_x();
                updated_object_dto.status = game_object.get_status();
                updated_object_dto.effects = game_object.get_effects();
                updated_object_dto.master = game_object.get_master();
                updated_object_dto.carrier_id =
                    crate::game::domain::object::component::item::Item::carrier_id(game_object);
                updated_object_dto.update_gauges(game_object);
                trace!("UpdatedObjectDto: {:?}", updated_object_dto);
                self.frame.borrow_mut().updated_object_dtos[index] = updated_object_dto;
            }
            None => {
                drop(frame);
                let mut updated_object_dto = UpdatedObjectDto::from_game_object(game_object);
                updated_object_dto.position = game_object.get_position();
                trace!("UpdatedObjectDto: {:?}", updated_object_dto);
                let mut frame = self.frame.borrow_mut();
                let index = frame.updated_object_dtos.len();
                frame.updated_object_dtos.push(updated_object_dto);
                frame
                    .updated_object_dtos_by_id
                    .insert(game_object.get_id(), index);
            }
        }
    }
}

impl GameObjectObserver for ObjectsInfoDtoBuilder {
    fn create_game_object(&self, game_object: &GameObjectRef) {
        ObjectsInfoDtoBuilder::create_game_object(self, game_object);
    }

    fn update_game_object(&self, game_object: &GameObjectRef) {
        ObjectsInfoDtoBuilder::update_game_object(self, game_object);
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::game::domain::debug::{Gizmo, GizmoCategory};
    use crate::game::domain::object::prefab::prefab_type::PrefabType;
    use crate::game::dto::{Effect, Master, Status};
    use crate::game::service::game_context::GameContext;

    fn context_with_builder() -> (Rc<GameContext>, Rc<ObjectsInfoDtoBuilder>) {
        let context = GameContext::for_test();
        let builder = Rc::new(ObjectsInfoDtoBuilder::new());
        context.set_observer(Some(builder.clone()));
        (context, builder)
    }

    fn detached(context: &GameContext) -> GameObjectRef {
        GameObject::new_detached(
            Master::LeftPlayer,
            PrefabType::FireShot,
            Vector3::ZERO,
            context,
        )
    }

    #[test]
    fn repeated_updates_in_one_frame_collapse_into_one_dto_carrying_the_last_state() {
        let (context, builder) = context_with_builder();
        let object = detached(&context);

        builder.update_game_object(&object);
        object.set_position(Vector3::new(1.0, 0.0, 2.0));
        builder.update_game_object(&object);
        object.set_status(Status::Move);
        object.set_master(Master::RightPlayer);
        object.add_effect(Effect::Burn);
        object.set_position(Vector3::new(3.0, 0.0, 4.0));
        builder.update_game_object(&object);

        let updates = builder.get_objects_info_dto().update;
        assert_eq!(updates.len(), 1);
        let dto = &updates[0];
        assert_eq!(dto.id, object.get_id());
        assert_eq!(dto.position, Vector3::new(3.0, 0.0, 4.0));
        assert_eq!(dto.status, Status::Move);
        assert_eq!(dto.master, Master::RightPlayer);
        assert_eq!(dto.effects, [Effect::Burn]);
    }

    #[test]
    fn update_list_keeps_first_update_order_when_objects_are_updated_again() {
        let (context, builder) = context_with_builder();
        let first = detached(&context);
        let second = detached(&context);
        let third = detached(&context);

        for object in [&first, &second, &third, &first, &second] {
            builder.update_game_object(object);
        }

        let ids: Vec<i32> = builder
            .get_objects_info_dto()
            .update
            .iter()
            .map(|dto| dto.id)
            .collect();
        assert_eq!(ids, [first.get_id(), second.get_id(), third.get_id()]);
    }

    #[test]
    fn get_objects_info_dto_resets_list_and_index_together_so_the_next_frame_starts_empty() {
        let (context, builder) = context_with_builder();
        let object = detached(&context);

        builder.update_game_object(&object);
        let first_frame = builder.get_objects_info_dto();

        assert!(builder.get_objects_info_dto().update.is_empty());

        object.set_position(Vector3::new(5.0, 0.0, 6.0));
        builder.update_game_object(&object);
        let third_frame = builder.get_objects_info_dto();

        assert_eq!(first_frame.update.len(), 1);
        assert_eq!(third_frame.update.len(), 1);
        // the previous frame's DTO must not change once handed over
        assert_eq!(first_frame.update[0].position, Vector3::ZERO);
        assert_eq!(third_frame.update[0].position, Vector3::new(5.0, 0.0, 6.0));
    }

    #[test]
    fn object_created_and_updated_in_the_same_frame_appears_once_in_each_list() {
        let (context, builder) = context_with_builder();

        // GameObject::new goes through GameContext::create_game_object, which queues, starts and
        // reports the object to the builder.
        let object = context.spawn(Master::LeftPlayer, PrefabType::FireShot, Vector3::ZERO);
        builder.update_game_object(&object);
        object.set_status(Status::Attack);
        builder.update_game_object(&object);

        let frame = builder.get_objects_info_dto();

        assert_eq!(context.get_game_session_data().game_objects_to_add_len(), 1);
        assert!(object.is_initialized());
        assert_eq!(frame.create.len(), 1);
        assert_eq!(frame.create[0].id, object.get_id());
        // starting the object reported its first status change too, so the update is there once
        assert_eq!(frame.update.len(), 1);
        assert_eq!(frame.update[0].id, object.get_id());
        assert_eq!(frame.update[0].status, Status::Attack);
    }

    #[test]
    fn effects_and_gizmos_are_snapshotted() {
        let (context, builder) = context_with_builder();
        let object = detached(&context);
        object.draw_circle(Vector3::ZERO, 1.0, GizmoCategory::Collider);
        object.add_effect(Effect::Wet);

        builder.create_game_object(&object);
        builder.update_game_object(&object);
        let frame = builder.get_objects_info_dto();
        object.clear_effects();

        assert_eq!(
            frame.create[0].gizmos,
            [Gizmo::circle(Vector3::ZERO, 1.0, GizmoCategory::Collider)]
        );
        assert_eq!(frame.update[0].effects, [Effect::Wet]);
    }

    #[test]
    fn projections_carry_their_targets_and_width() {
        let builder = ObjectsInfoDtoBuilder::new();
        builder.create_projection_at(Vector3::ZERO, Vector3::new(1.0, 0.0, 2.0), "Beam", 0.25);
        let frame = builder.get_objects_info_dto();
        assert_eq!(frame.projectile.len(), 1);
        assert_eq!(frame.projectile[0].width, 0.0);
        assert!(builder.get_objects_info_dto().projectile.is_empty());
    }
}
