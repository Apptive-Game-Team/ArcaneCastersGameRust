//! Port of `J/game/domain/object/GameObject.java`.

use std::cell::{Cell, Ref, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use crate::game::config::game_config;
use crate::game::domain::debug::{Gizmo, GizmoCategory};
use crate::game::domain::magic::element_type::ElementType;
use crate::game::domain::object::component::component::{
    Component, downcast_component, is_instance,
};
use crate::game::domain::object::component::physic::circle_collider::CircleCollider;
use crate::game::domain::object::component::physic::collider::ColliderRef;
use crate::game::domain::object::element::Element;
use crate::game::domain::object::prefab::prefab_type::PrefabType;
use crate::game::domain::object::vector3::Vector3;
use crate::game::dto::{Effect, Master, Status, StatusChangeEvent};
use crate::game::service::game_context::GameContext;
use crate::game::util::source_key::SourceKey;
use crate::game::util::synchronous_flow_publisher::{FlowSubscription, SynchronousFlowPublisher};

/// How the simulation shares a game object.
pub type GameObjectRef = Rc<GameObject>;

pub struct GameObject {
    self_ref: Weak<GameObject>,
    id: i32,
    master: Cell<Master>,

    prefab_type: PrefabType,
    status: Cell<Status>,
    combat_until_frame: Cell<i32>,

    effects: RefCell<Vec<Effect>>,
    element: RefCell<Element>,
    position: Cell<Vector3>,
    facing_x: Cell<Option<i8>>,

    game_context: Weak<GameContext>,
    colliders: RefCell<Vec<ColliderRef>>,
    components: RefCell<Vec<Rc<dyn Component>>>,
    components_to_add: RefCell<Vec<Rc<dyn Component>>>,
    components_to_remove: RefCell<Vec<Rc<dyn Component>>>,
    gizmos: RefCell<Vec<Gizmo>>,
    status_change_publisher: SynchronousFlowPublisher<StatusChangeEvent>,
}

impl std::fmt::Debug for GameObject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameObject")
            .field("id", &self.id)
            .field("type", &self.prefab_type)
            .field("master", &self.master.get())
            .field("status", &self.status.get())
            .field("position", &self.position.get())
            .finish_non_exhaustive()
    }
}

impl GameObject {
    /// `new GameObject(master, prefabType, position, gameContext)`. As in Java, the constructor
    /// hands the object to the context, which queues it for the next frame and runs
    /// [`start`](Self::start) (the prefab initializer and every component's `start`) right away.
    pub fn new(
        master: Master,
        prefab_type: PrefabType,
        position: Vector3,
        game_context: &GameContext,
    ) -> GameObjectRef {
        let object = Self::new_detached(master, prefab_type, position, game_context);
        game_context.create_game_object(&object);
        object
    }

    pub(crate) fn new_with_prefab_initializer(
        master: Master,
        prefab_type: PrefabType,
        position: Vector3,
        game_context: &GameContext,
        initialize_prefab: impl FnOnce(&GameObjectRef),
    ) -> GameObjectRef {
        let object = Self::new_detached(master, prefab_type, position, game_context);
        game_context.create_game_object_with_start(&object, |object| {
            object.start_with_prefab_initializer(initialize_prefab);
        });
        object
    }

    /// `new GameObject(parent, master, prefabType)`: at the parent's position, in its context.
    pub fn new_with_parent_and_master(
        parent: &GameObject,
        master: Master,
        prefab_type: PrefabType,
    ) -> GameObjectRef {
        Self::new(
            master,
            prefab_type,
            parent.get_position(),
            &parent.get_game_context(),
        )
    }

    /// `new GameObject(parent, prefabType)`: the parent's master, position and context.
    pub fn new_with_parent(parent: &GameObject, prefab_type: PrefabType) -> GameObjectRef {
        Self::new_with_parent_and_master(parent, parent.get_master(), prefab_type)
    }

    /// Builds the object without handing it to the context: no `start`, no queueing, status
    /// stays `Initializing`. This is what a Java test gets from a mocked `GameContext`; the
    /// simulation itself always goes through [`new`](Self::new).
    pub fn new_detached(
        master: Master,
        prefab_type: PrefabType,
        position: Vector3,
        game_context: &GameContext,
    ) -> GameObjectRef {
        let id = game_context.next_object_id();
        Rc::new_cyclic(|self_ref| GameObject {
            self_ref: self_ref.clone(),
            id,
            master: Cell::new(master),
            prefab_type,
            status: Cell::new(Status::Initializing),
            combat_until_frame: Cell::new(0),
            effects: RefCell::new(Vec::new()),
            element: RefCell::new(Element::new()),
            position: Cell::new(position),
            facing_x: Cell::new(None),
            game_context: game_context.downgrade(),
            colliders: RefCell::new(Vec::new()),
            components: RefCell::new(Vec::new()),
            components_to_add: RefCell::new(Vec::new()),
            components_to_remove: RefCell::new(Vec::new()),
            gizmos: RefCell::new(Vec::new()),
            status_change_publisher: SynchronousFlowPublisher::new(),
        })
    }

    /// This object as an `Rc` (Java's `this`).
    pub fn rc(&self) -> GameObjectRef {
        self.self_ref
            .upgrade()
            .expect("a game object is only reachable through its Rc")
    }

    pub fn downgrade(&self) -> Weak<GameObject> {
        self.self_ref.clone()
    }

    // ---- plain getters ----

    pub fn get_id(&self) -> i32 {
        self.id
    }

    pub fn get_master(&self) -> Master {
        self.master.get()
    }

    pub fn get_type(&self) -> PrefabType {
        self.prefab_type
    }

    pub(crate) fn enter_combat(&self) {
        let context = self.get_game_context();
        self.combat_until_frame
            .set(context.get_frame_num() + context.get_tick_rate());
    }

    pub(crate) fn in_combat(&self) -> bool {
        self.get_game_context().get_frame_num() < self.combat_until_frame.get()
    }

    pub fn get_status(&self) -> Status {
        self.status.get()
    }

    pub fn facing_x(&self) -> Option<i8> {
        self.facing_x.get()
    }

    pub fn face_x(&self, dx: f32) {
        if dx.abs() < 0.001 {
            return;
        }
        let facing = Some(if dx < 0.0 { -1 } else { 1 });
        if self.facing_x.replace(facing) != facing {
            self.apply_update();
        }
    }

    pub fn get_position(&self) -> Vector3 {
        self.position.get()
    }

    /// A copy of the effect list.
    pub fn get_effects(&self) -> Vec<Effect> {
        self.effects.borrow().clone()
    }

    pub fn has_effect(&self, effect: Effect) -> bool {
        self.effects.borrow().contains(&effect)
    }

    /// `getElement()`: read access to the element set. Do not hold the borrow across a call.
    pub fn get_element(&self) -> Ref<'_, Element> {
        self.element.borrow()
    }

    /// `getElement().total()`.
    pub fn element_total(&self) -> BTreeSet<ElementType> {
        self.element.borrow().total()
    }

    /// Mutable access to the element set, for `getElement().removeNative(...)` and the like.
    pub fn with_element_mut<R>(&self, f: impl FnOnce(&mut Element) -> R) -> R {
        f(&mut self.element.borrow_mut())
    }

    /// `getGameContext()`. Panics when the context is gone (the session has ended).
    pub fn get_game_context(&self) -> Rc<GameContext> {
        self.game_context
            .upgrade()
            .expect("game object outlived its game context")
    }

    pub fn game_context_weak(&self) -> Weak<GameContext> {
        self.game_context.clone()
    }

    /// A snapshot of the colliders.
    pub fn get_colliders(&self) -> Vec<ColliderRef> {
        self.colliders.borrow().clone()
    }

    /// Read access to the colliders without copying the list. Collider methods never mutate an
    /// object, so they may be called while this borrow is held; nothing else may.
    pub fn colliders_ref(&self) -> Ref<'_, Vec<ColliderRef>> {
        self.colliders.borrow()
    }

    /// A snapshot of the gizmos.
    pub fn get_gizmos(&self) -> Vec<Gizmo> {
        self.gizmos.borrow().clone()
    }

    pub fn is_active(&self) -> bool {
        !self.is_destroyed() && self.is_initialized()
    }

    pub fn is_destroyed(&self) -> bool {
        self.status.get() == Status::Destroyed
    }

    /// lethally damaged but still simulated: aerial mobs keep falling until they reach the ground
    pub fn is_dying(&self) -> bool {
        self.status.get() == Status::Dying
    }

    pub fn is_initialized(&self) -> bool {
        self.status.get() != Status::Initializing
    }

    // ---- colliders ----

    pub fn get_first_circle_collider_trigger(&self, is_trigger: bool) -> Option<ColliderRef> {
        self.colliders
            .borrow()
            .iter()
            .find(|collider| collider.as_circle().is_some() && collider.is_trigger() == is_trigger)
            .cloned()
    }

    pub fn get_first_circle_collider(&self) -> Option<ColliderRef> {
        self.colliders
            .borrow()
            .iter()
            .find(|collider| collider.as_circle().is_some())
            .cloned()
    }

    /// The radius of [`get_first_circle_collider_trigger`](Self::get_first_circle_collider_trigger).
    pub fn first_circle_radius(&self, is_trigger: bool) -> Option<f32> {
        self.get_first_circle_collider_trigger(is_trigger)
            .and_then(|collider| collider.as_circle().map(CircleCollider::get_radius))
    }

    pub fn first_body_collider(&self) -> Option<ColliderRef> {
        self.colliders
            .borrow()
            .iter()
            .find(|collider| !collider.is_trigger() && collider.horizontal_radius().is_some())
            .cloned()
    }

    pub fn add_collider(&self, collider: ColliderRef) {
        let radius = collider.horizontal_radius();
        self.colliders.borrow_mut().push(collider);
        if let Some(radius) = radius {
            self.gizmos.borrow_mut().push(Gizmo::circle(
                Vector3::ZERO,
                radius,
                GizmoCategory::Collider,
            ));
        }
    }

    // ---- components ----

    /// `hasComponent(T.class)`: `T` is a concrete component type or a `dyn Trait`.
    pub fn has_component<T: ?Sized + 'static>(&self) -> bool {
        self.components
            .borrow()
            .iter()
            .any(|component| is_instance::<T>(component.as_ref()))
    }

    /// `getComponent(T.class)`: the first component that is a `T`.
    pub fn get_component<T: ?Sized + 'static>(&self) -> Option<Rc<T>> {
        let components = self.components.borrow();
        components.iter().find_map(downcast_component::<T>)
    }

    /// `getComponents(T.class)`: every component that is a `T`, in list order, as a snapshot.
    pub fn get_components<T: ?Sized + 'static>(&self) -> Vec<Rc<T>> {
        let components = self.components.borrow();
        components
            .iter()
            .filter_map(downcast_component::<T>)
            .collect()
    }

    /// `getComponents()`: a snapshot of every active component.
    pub fn get_all_components(&self) -> Vec<Rc<dyn Component>> {
        self.components.borrow().clone()
    }

    /// `getComponentsToAdd()`: a snapshot of the components added since the last flush.
    pub fn get_components_to_add(&self) -> Vec<Rc<dyn Component>> {
        self.components_to_add.borrow().clone()
    }

    /// `getComponentsToAdd().stream().filter(T.class::isInstance)`.
    pub fn get_components_to_add_of<T: ?Sized + 'static>(&self) -> Vec<Rc<T>> {
        let pending = self.components_to_add.borrow();
        pending.iter().filter_map(downcast_component::<T>).collect()
    }

    /// `addComponent`: queued, takes effect at the next flush (or at `start` for a new object).
    pub fn add_component(&self, component: Rc<dyn Component>) {
        self.components_to_add.borrow_mut().push(component);
    }

    /// `removeComponent`: queued, the component's `on_destroy` runs at the next flush.
    ///
    /// Java queues the reference it is given. A component removing itself only has `&self`, so
    /// the port finds the `Rc` by address among the active and the pending components; a
    /// component found in neither (already removed) is ignored.
    pub fn remove_component(&self, component: &dyn Component) {
        let target = component as *const dyn Component as *const ();
        let found = self
            .components
            .borrow()
            .iter()
            .chain(self.components_to_add.borrow().iter())
            .find(|candidate| Rc::as_ptr(candidate) as *const () == target)
            .cloned();
        if let Some(found) = found {
            self.components_to_remove.borrow_mut().push(found);
        }
    }

    /// `getComponents().add(component)`: appends straight to the active list, bypassing the
    /// queue. Prefab initializers do this in Java; `start` then starts these components first,
    /// before the ones queued with [`add_component`](Self::add_component). Port each Java call
    /// with the method it uses, so the start and update order stays the same.
    pub fn add_component_immediately(&self, component: Rc<dyn Component>) {
        self.components.borrow_mut().push(component);
    }

    /// `getComponents().remove(component)`: takes the component straight out of the active list,
    /// with no `on_destroy`. True when it was there.
    pub fn remove_component_immediately(&self, component: &dyn Component) -> bool {
        let target = component as *const dyn Component as *const ();
        let mut components = self.components.borrow_mut();
        match components
            .iter()
            .position(|candidate| Rc::as_ptr(candidate) as *const () == target)
        {
            Some(index) => {
                let removed = components.remove(index);
                drop(components);
                // dropped after the borrow is released: a drop may re-enter this object
                drop(removed);
                true
            }
            None => false,
        }
    }

    // ---- lifecycle ----

    pub fn destroy(&self) {
        self.set_status(Status::Destroyed);
        self.apply_update();
        self.on_destroy();
    }

    /// Explicit administrative removal, with no death/status/destruction effects or spawning.
    /// Only call on the owning loop thread.
    pub fn discard(&self) {
        self.status.set(Status::Destroyed);
        self.status_change_publisher.close();
        self.apply_update();
        let components = std::mem::take(&mut *self.components.borrow_mut());
        let to_add = std::mem::take(&mut *self.components_to_add.borrow_mut());
        let to_remove = std::mem::take(&mut *self.components_to_remove.borrow_mut());
        let colliders = std::mem::take(&mut *self.colliders.borrow_mut());
        // dropped after the borrows are released: a drop may re-enter this object
        drop((components, to_add, to_remove, colliders));
    }

    /// Java code that mutates `getPosition()` in place (`setX`, `setZ`): the position changes
    /// with no bounds check and no update report.
    pub fn set_position_in_place(&self, position: Vector3) {
        self.position.set(position);
    }

    /// Moves the object; leaving the arena bounds destroys it instead.
    pub fn set_position(&self, position: Vector3) {
        self.position.set(position);
        if (position.x - game_config::X_MID as f32).abs() > game_config::X_BOUND as f32
            || (position.z - game_config::Y_MID as f32).abs() > game_config::Y_BOUND as f32
        {
            self.destroy();
            return;
        }
        self.apply_update();
    }

    pub fn set_status(&self, status: Status) {
        let previous = self.status.get();
        if previous == Status::Destroyed {
            return;
        }
        // a dying object keeps its status until it is actually removed
        if previous == Status::Dying && status != Status::Destroyed {
            return;
        }
        if previous == status && !Self::is_repeatable_status(status) {
            return;
        }
        if status == Status::Attack {
            self.enter_combat();
        }
        self.status.set(status);
        self.publish_status_change(previous, status);
        self.apply_update();
    }

    fn is_repeatable_status(status: Status) -> bool {
        status == Status::Attack || status == Status::Hindered
    }

    /// `subscribeStatusChange`. The callback runs synchronously inside `set_status`, after the
    /// new status is stored. Keep only a `Weak` to the subscribing component inside the
    /// callback, or the component lives as long as the subscription.
    pub fn subscribe_status_change(
        &self,
        subscriber: impl Fn(&StatusChangeEvent) + 'static,
    ) -> FlowSubscription {
        self.status_change_publisher.subscribe(subscriber)
    }

    fn publish_status_change(&self, previous: Status, current: Status) {
        self.status_change_publisher
            .publish(&StatusChangeEvent { previous, current });
    }

    pub fn set_master(&self, master: Master) {
        if self.master.get() == master {
            return;
        }
        self.master.set(master);
        self.apply_update();
    }

    pub fn add_effect(&self, effect: Effect) {
        {
            let mut effects = self.effects.borrow_mut();
            if effect == Effect::None || effects.contains(&effect) {
                return;
            }
            effects.push(effect);
        }
        self.apply_update();
    }

    pub fn remove_effect(&self, effect: Effect) {
        let removed = {
            let mut effects = self.effects.borrow_mut();
            match effects.iter().position(|candidate| *candidate == effect) {
                Some(index) => {
                    effects.remove(index);
                    true
                }
                None => false,
            }
        };
        if removed {
            self.apply_update();
        }
    }

    pub fn remove_effects(&self, mut predicate: impl FnMut(Effect) -> bool) {
        let removed = {
            let mut effects = self.effects.borrow_mut();
            let before = effects.len();
            effects.retain(|effect| !predicate(*effect));
            effects.len() != before
        };
        if removed {
            self.apply_update();
        }
    }

    pub fn clear_effects(&self) {
        {
            let mut effects = self.effects.borrow_mut();
            if effects.is_empty() {
                return;
            }
            effects.clear();
        }
        self.apply_update();
    }

    pub fn set_element(&self, element: ElementType) {
        self.element.borrow_mut().add_native(element);
    }

    pub fn set_elements(&self, element_set: impl IntoIterator<Item = ElementType>) {
        for element in element_set {
            self.set_element(element);
        }
    }

    pub fn add_temp_element(&self, element: ElementType, source: SourceKey) {
        self.element.borrow_mut().add_bonus(element, source);
    }

    pub fn remove_temp_element(&self, element: ElementType, source: SourceKey) {
        self.element.borrow_mut().remove_bonus(element, source);
    }

    /// Runs the prefab initializer, activates the queued components, starts every component and
    /// turns the object `Idle`. The context calls it from [`new`](Self::new).
    pub fn start(&self) {
        self.start_with_prefab_initializer(|object| {
            let game_context = object.get_game_context();
            if !game_context.initialize_prefab(object) {
                game_context.prefab_provider().initialize(object);
            }
        });
    }

    fn start_with_prefab_initializer(&self, initialize_prefab: impl FnOnce(&GameObjectRef)) {
        initialize_prefab(&self.rc());
        let to_add = std::mem::take(&mut *self.components_to_add.borrow_mut());
        self.components.borrow_mut().extend(to_add);
        for component in self.get_all_components() {
            component.start();
        }
        self.set_status(Status::Idle);
    }

    pub fn update(&self) {
        let dying = self.is_dying();
        for component in self.get_all_components() {
            if dying && !component.is_active_while_dying() {
                continue;
            }
            component.update();
        }
    }

    pub fn on_destroy(&self) {
        for component in self.get_all_components() {
            component.on_destroy();
        }
        self.status_change_publisher.close();
    }

    pub fn draw_circle(&self, relative_position: Vector3, radius: f32, category: GizmoCategory) {
        self.gizmos
            .borrow_mut()
            .push(Gizmo::circle(relative_position, radius, category));
    }

    pub fn draw_box(&self, relative_position: Vector3, box_size: Vector3, category: GizmoCategory) {
        self.gizmos
            .borrow_mut()
            .push(Gizmo::box_(relative_position, box_size, category));
    }

    /// Reports a change to the context (the client-facing update list).
    pub fn apply_update(&self) {
        if let (Some(game_context), Some(me)) =
            (self.game_context.upgrade(), self.self_ref.upgrade())
        {
            game_context.update_game_object(&me);
        }
    }

    /// Activates the queued components (starting them) and removes the queued removals (after
    /// their `on_destroy`). `GameObjectAddRemoteSystem` calls it once per frame for every object.
    pub fn flush_components(&self) {
        let to_add = std::mem::take(&mut *self.components_to_add.borrow_mut());
        if !to_add.is_empty() {
            self.components.borrow_mut().extend(to_add.iter().cloned());
            for component in &to_add {
                component.start();
            }
        }

        let to_remove = std::mem::take(&mut *self.components_to_remove.borrow_mut());
        if !to_remove.is_empty() {
            for component in &to_remove {
                component.on_destroy();
            }
            // List.removeAll: every occurrence of every removed component
            self.components.borrow_mut().retain(|component| {
                !to_remove
                    .iter()
                    .any(|removed| Rc::ptr_eq(removed, component))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::domain::object::component::component::ComponentBase;
    use crate::game::service::game_context::GameContext;
    use std::cell::Cell;

    struct Counter {
        base: ComponentBase,
        starts: Cell<i32>,
        updates: Cell<i32>,
        destroys: Cell<i32>,
    }

    impl Counter {
        fn new(game_object: &GameObject) -> Rc<Self> {
            Rc::new(Self {
                base: ComponentBase::new(game_object),
                starts: Cell::new(0),
                updates: Cell::new(0),
                destroys: Cell::new(0),
            })
        }
    }

    impl Component for Counter {
        fn base(&self) -> &ComponentBase {
            &self.base
        }
        fn start(&self) {
            self.starts.set(self.starts.get() + 1);
        }
        fn update(&self) {
            self.updates.set(self.updates.get() + 1);
        }
        fn on_destroy(&self) {
            self.destroys.set(self.destroys.get() + 1);
        }
    }

    fn object(context: &GameContext) -> GameObjectRef {
        GameObject::new(
            Master::LeftPlayer,
            PrefabType::FireSlime,
            Vector3::new(5.0, 0.0, 5.0),
            context,
        )
    }

    #[test]
    fn frame_merges_facing_and_omits_unknown_direction() {
        use crate::game::service::objects_info_dto_builder::ObjectsInfoDtoBuilder;

        let context = GameContext::for_test();
        let unit = object(&context);
        let builder = ObjectsInfoDtoBuilder::new();
        builder.update_game_object(&unit);
        let initial = serde_json::to_value(builder.get_objects_info_dto()).unwrap();
        assert!(initial["update"][0].get("facingX").is_none());

        unit.face_x(1.0);
        builder.update_game_object(&unit);
        unit.face_x(-1.0);
        builder.update_game_object(&unit);
        let frame = builder.get_objects_info_dto();
        assert_eq!(frame.update.len(), 1);
        assert_eq!(
            serde_json::to_value(frame).unwrap()["update"][0]["facingX"],
            -1
        );
    }

    #[test]
    fn facing_survives_displacement_and_vertical_movement() {
        let context = GameContext::for_test();
        let unit = object(&context);
        assert_eq!(unit.facing_x(), None);
        unit.face_x(-1.0);
        unit.set_position(Vector3::new(6.0, 0.0, 5.0));
        unit.face_x(0.0001);
        assert_eq!(
            crate::game::util::snapshot_mapper::to_dto(&unit).facing_x,
            Some(-1)
        );
        unit.face_x(1.0);
        assert_eq!(unit.facing_x(), Some(1));
    }

    #[test]
    fn a_new_object_starts_and_queues_itself() {
        let context = GameContext::for_test();
        let game_object = object(&context);

        assert_eq!(game_object.get_status(), Status::Idle);
        assert!(game_object.is_active());
        assert_eq!(context.get_game_session_data().game_objects_to_add_len(), 1);
    }

    #[test]
    fn components_are_added_and_removed_at_the_flush() {
        let context = GameContext::for_test();
        let game_object = object(&context);
        let counter = Counter::new(&game_object);
        game_object.add_component(counter.clone());

        assert!(!game_object.has_component::<Counter>());
        game_object.flush_components();
        assert!(game_object.has_component::<Counter>());
        assert_eq!(counter.starts.get(), 1);

        game_object.update();
        assert_eq!(counter.updates.get(), 1);

        game_object.remove_component(counter.as_ref());
        assert!(game_object.has_component::<Counter>());
        game_object.flush_components();
        assert!(!game_object.has_component::<Counter>());
        assert_eq!(counter.destroys.get(), 1);
    }

    #[test]
    fn status_rules_and_listeners() {
        let context = GameContext::for_test();
        let game_object = object(&context);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = seen.clone();
        game_object.subscribe_status_change(move |event| sink.borrow_mut().push(*event));

        game_object.set_status(Status::Idle); // same status, not repeatable: ignored
        game_object.set_status(Status::Attack);
        game_object.set_status(Status::Attack); // repeatable
        game_object.set_status(Status::Dying);
        game_object.set_status(Status::Idle); // a dying object keeps its status
        game_object.set_status(Status::Destroyed);
        game_object.set_status(Status::Idle); // destroyed is final

        let currents: Vec<Status> = seen.borrow().iter().map(|event| event.current).collect();
        assert_eq!(
            currents,
            [
                Status::Attack,
                Status::Attack,
                Status::Dying,
                Status::Destroyed
            ]
        );
        assert_eq!(game_object.get_status(), Status::Destroyed);
    }

    #[test]
    fn leaving_the_arena_destroys_the_object() {
        let context = GameContext::for_test();
        let game_object = object(&context);
        let counter = Counter::new(&game_object);
        game_object.add_component(counter.clone());
        game_object.flush_components();

        game_object.set_position(Vector3::new(18.5, 0.0, 5.0));

        assert!(game_object.is_destroyed());
        assert_eq!(counter.destroys.get(), 1);
    }

    #[test]
    fn effects_ignore_none_and_duplicates() {
        let context = GameContext::for_test();
        let game_object = object(&context);
        game_object.add_effect(Effect::None);
        game_object.add_effect(Effect::Burn);
        game_object.add_effect(Effect::Burn);
        game_object.add_effect(Effect::Wet);
        assert_eq!(game_object.get_effects(), [Effect::Burn, Effect::Wet]);

        game_object.remove_effects(|effect| effect == Effect::Burn);
        assert_eq!(game_object.get_effects(), [Effect::Wet]);
        game_object.clear_effects();
        assert!(game_object.get_effects().is_empty());
    }

    #[test]
    fn a_dying_object_only_updates_components_that_opt_in() {
        let context = GameContext::for_test();
        let game_object = object(&context);
        let counter = Counter::new(&game_object);
        game_object.add_component(counter.clone());
        game_object.flush_components();
        game_object.set_status(Status::Dying);

        game_object.update();

        assert_eq!(counter.updates.get(), 0);
    }
}
