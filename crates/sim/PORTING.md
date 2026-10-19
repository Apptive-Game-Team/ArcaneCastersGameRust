# Porting Java simulation code onto `ac-sim`

Read `AGENTS.md` first. This guide shows how the simulation core's API maps the Java idioms you
will meet in components, prefab initializers, magics, bot AI and PVE. Every example below is
compiled and run by `crates/sim/tests/porting_examples.rs`; when you change the API, change both.

## The object model in one table

| Java | Rust |
|---|---|
| `GameObject` | `GameObjectRef` = `Rc<GameObject>`; methods take `&self` |
| `extends Component` | a struct with a `base: ComponentBase` field and `impl Component` |
| component field `gameObject` | `self.game_object()` (an `Rc`, upgraded from a `Weak`) |
| `getGameContext()` | `self.game_context()` (an `Rc<GameContext>`) |
| mutable field | `Cell<T>` for `Copy` values, `RefCell<T>` otherwise |
| `implements Collidable` (or another interface, or `extends Mob`) | `impl Collidable for X` **and** `component_interfaces!(Collidable)` inside `impl Component for X` |
| `getComponent(Foo.class)` | `get_component::<Foo>()` → `Option<Rc<Foo>>` |
| `getComponent(Collidable.class)` | `get_component::<dyn Collidable>()` → `Option<Rc<dyn Collidable>>` |
| `getComponents(X.class)` | `get_components::<X>()` → `Vec<Rc<X>>` (a snapshot) |
| `hasComponent(X.class)` | `has_component::<X>()` |
| `getComponentsToAdd()` filtered by class | `get_components_to_add_of::<X>()` |
| `addComponent(c)` | `add_component(c)` (queued until the next flush) |
| `getComponents().add(c)` | `add_component_immediately(c)` (prefab initializers do this; keep the same call) |
| `removeComponent(this)` | `self.game_object().remove_component(self)` |
| `new GameObject(master, type, pos, ctx)` | `GameObject::new(master, type, pos, &ctx)` or `ctx.spawn(master, type, pos)` |
| `new GameObject(parent, type)` | `GameObject::new_with_parent(&parent, type)` |
| `new CircleCollider(go, r, trigger)` | `CircleCollider::new(&go, r, trigger)` → `Rc<CircleCollider>`, pass it to `add_collider` |
| `collider instanceof EdgeCollider` | `collider.as_edge()` / `collider.as_circle()` |
| `Vector3` (mutable, shared) | `Vector3` (`Copy`); `add` and `clear` take `&mut self` |
| `null` | `Option` |
| a thrown `RuntimeException` | `panic!` with the Java message; see "Failures" below |

Constructors return `Rc<Self>` so the caller can both keep the component and add it:
`let rb = RigidBody::new(&go, 2); go.add_component(rb.clone());`. `add_component` takes
`Rc<dyn Component>`; an `Rc<RigidBody>` coerces at the call site.

## 1. A component

`J/game/domain/object/component/TimedSelfDestroyer.java` (its `GaugeComponent` half waits for the
gauge DTO):

```rust
pub struct TimedSelfDestroyer {
    base: ComponentBase,
    time_to_live: f32,
    elapsed_time: Cell<f32>,
    frozen: Cell<bool>,
}

impl TimedSelfDestroyer {
    pub fn new(game_object: &GameObject, time_to_live: f32) -> Rc<Self> {
        Rc::new(Self {
            base: ComponentBase::new(game_object),
            time_to_live,
            elapsed_time: Cell::new(0.0),
            frozen: Cell::new(false),
        })
    }

    pub fn freeze(&self) {
        self.frozen.set(true);
    }
}

impl Component for TimedSelfDestroyer {
    fn base(&self) -> &ComponentBase {
        &self.base
    }

    fn update(&self) {
        if self.frozen.get() {
            self.frozen.set(false);
            return;
        }
        self.elapsed_time
            .set(self.elapsed_time.get() + self.game_context().get_delta_time());
        if self.elapsed_time.get() >= self.time_to_live {
            self.game_object().destroy();
        }
    }
}
```

- `start`, `update`, `on_destroy` default to empty bodies; write only the ones Java fills in.
  `is_active_while_dying` defaults to `false` as in Java.
- Name the file and type after the Java class (`timed_self_destroyer.rs`), in the same package
  path.
- An abstract Java base class with state (`Mob`, `BaseStatusEffect`, `MagicComponent`) becomes a
  trait for the methods plus a struct for the shared fields that each concrete component embeds.
  List the trait in `component_interfaces!` so `get_component::<dyn Mob>()` finds every subclass.
  `component/mob/mob.rs` holds a one-method skeleton of `Mob` that the mob track completes.

## 2. A prefab initializer

The shape of `FireSlimePrefabInitializer.java`:

```rust
pub struct SlimePrefabInitializer {
    game_object_key: GameObjectKey,
}

impl PrefabInitializer for SlimePrefabInitializer {
    fn prefab_type(&self) -> PrefabType {
        PrefabType::FireSlime
    }

    fn initialize(&self, game_object: &GameObjectRef) {
        let context = game_object.get_game_context();
        let slime_parameters = context.get_parameters().object(self.game_object_key);
        // Java: gameObject.getComponents().add(...)
        game_object.add_component_immediately(RigidBody::new(
            game_object,
            slime_parameters.int_value(ParameterKey::Mass),
        ));
        game_object.add_component_immediately(ZPhysics::new(game_object));
        game_object.add_collider(CircleCollider::new(
            game_object,
            slime_parameters.float_value(ParameterKey::Radius),
            false,
        ));
        game_object.set_element(ElementType::Fire);
    }
}
```

- Initializers are stateless and shared by every session (`Send + Sync`). Java injects
  `Parameters`; read them from the object's context instead.
- Register each initializer under its Java bean name, in the family module's `register`
  (`prefab/implement/<family>/mod.rs`), and call the family from `implement::register_all`:

  ```rust
  pub fn register(provider: &mut PrefabProvider) {
      provider.register("fire_slime_prefab", Arc::new(FireSlimePrefabInitializer));
  }
  ```

  The lookup follows `PrefabType::get_bean_name()` exactly as Spring does, so `EmberSpirit` uses
  `fire_slime_prefab` and the `ember_spirit_prefab` bean is never looked up, as in Java.
- An abstract initializer (`AbstractFieldPrefabInitializer`) becomes one struct with the
  differing values as fields, registered once per subclass bean.
- `prefab/implement/misc/wall_prefab_initializer.rs` and the two `terrain` initializers are
  ported already and are real examples.

## 3. Everyday idioms

**Another object's component** (`other.getComponent(RigidBody.class)`):

```rust
if let Some(rigid_body) = other_object.get_component::<RigidBody>() {
    rigid_body.add_velocity(Vector3::new(1.0, 0.0, 0.0));
}
if let Some(damageable) = other_object.get_component::<dyn Damageable>() {
    damageable.on_damaged(AttackInfo::new(1, ElementType::Fire).with_attacker(&self.game_object()));
}
```

**Being found by an interface.** Implement the trait and list it:

```rust
impl Component for Spiky {
    fn base(&self) -> &ComponentBase { &self.base }
    component_interfaces!(Collidable, Damageable);
}
```

Forgetting the macro line compiles but makes the component invisible to
`get_components::<dyn Collidable>()`, so `PhysicSystem` never pairs it.

**Parameters** (`parameters.object(GameObjectKey.X).floatValue(ParameterKey.Y)`):

```rust
let p = self.game_context().get_parameters().object(GameObjectKey::FireSlime);
let radius = p.float_value(ParameterKey::Radius);
let quantity = p.int_value_or_default(ParameterKey::Quantity, 1);
let raw = self.game_context().get_parameters().get_value("fire_slime", "hp"); // by name
```

Key enums use Rust casing (`GameObjectKey::FireSlime` for `FIRE_SLIME`); `db_name()` is the row
name. `get_value` panics on a missing row like Java throws; `try_get_value` returns a `Result`.

**Spawning** (`new GameObject(gameObject.getMaster(), PrefabType.FireField, gameObject.getPosition(), getGameContext())`):

```rust
let game_object = self.game_object();
GameObject::new(game_object.get_master(), PrefabType::FireField, game_object.get_position(), &self.game_context());
```

As in Java, the new object is queued for the next frame and its prefab initializer and
components start immediately, inside this call.

**Status changes** (`gameObject.subscribeStatusChange(this)`): the subscriber is a closure. Hold
the component weakly inside it and keep the `FlowSubscription` to cancel it, as Java's
`subscription.cancel()`:

```rust
let weak = Rc::downgrade(&component);
let subscription = game_object.subscribe_status_change(move |event| {
    if let Some(component) = weak.upgrade() {
        if event.current == Status::Attack { /* ... */ }
    }
});
```

Java's `request(n)` demand is not ported: every subscriber in the server asks for one more item on
each `onNext`, which is unlimited demand.

**Game events** (`getGameContext().addEvent(GameEventDto.hit(a, b))`):
`self.game_context().add_event(GameEventDto::hit(a, b))`. The context keeps one list per event
type; the frame builder drains it with `drain_events::<GameEventDto>()`.

**Random draws.** Every `Math.random()`, `ThreadLocalRandom.current()` and `new Random()` goes
through the session RNG, which tests seed:

| Java | Rust |
|---|---|
| `Math.random()` | `ctx.rng().next_double()` |
| `ThreadLocalRandom.current().nextFloat(a, b)` | `ctx.rng().next_float_range(a, b)` |
| `random.nextInt(n)` | `ctx.rng().next_int_bound(n)` |
| `random.nextInt(a, b)` | `ctx.rng().next_int_range(a, b)` |
| `random.nextBoolean()` | `ctx.rng().next_boolean()` |
| `Vector3.randomUnitVector()` | `Vector3::random_unit_vector(&mut **ctx.rng())` |
| `Collections.shuffle(list, rnd)` | `util::collections::shuffle(&mut list, &mut rnd)` |

`ctx.rng()` returns a `RefMut`; use it within one expression and never hold it across a call into
an object, a component or the context. `JavaRandom` matches `java.util.Random` bit for bit.

**Element sources and stat multipliers** keyed by object identity in Java take a `SourceKey`:
`go.add_temp_element(ElementType::Fire, SourceKey::of(self))`. Remove it before the source goes
away, as the Java callers already do.

**Mutable shared vectors.** When Java mutates a `Vector3` that another holder also reads (a
velocity, a cached direction), keep it in one `Cell<Vector3>` on the owner and read it through the
owner. Every other use is a plain copy.

## 4. Borrow rules (AGENTS.md section 4, applied)

- Never hold a `RefCell` borrow across a call into another component, object or the context.
  `get_components`, `get_all_components`, `get_colliders` and `get_game_objects` return snapshots
  for this reason; iterate those.
- `colliders_ref()` and `game_objects_ref()` lend the live list without copying. Use them only
  around pure reads (positions, collider tests), never around a call that can spawn, destroy or
  run component code.
- A component that removes itself or another component goes through `remove_component`; the
  removal happens at the next flush, after `on_destroy`.

## 5. Failures

Java isolates a `RuntimeException` at four boundaries, and the port catches a panic at the same
four: object creation (`GameContext::create_game_object` drops the object), one object's update
(`ComponentUpdateSystem`), one collision pair (`PhysicSystem`), one queued action
(`GameActionQueue::drain`). So port a Java `throw` as a `panic!` with the same message, and do not
catch it yourself unless the Java code catches it.

## 6. The context

`GameContext` is per session and `!Send`. What later tracks add to it:

- Session services that Java keeps as context fields have typed getters on `GameContext`:
  `get_session_object`, `get_result_checker` (and `try_get_result_checker`), `get_magic_parser`,
  `get_magic_input_handler`, `get_card_select_visualizer`, `get_objects_info_dto_builder`,
  `session_hooks` and `get_bot_control`, each with a matching `set_*` or `init` at setup. The
  getters that can be unset return `Option`. Services without a typed getter (`FlowFieldNavigation`,
  the loop) go through `ctx.insert_service(Rc::new(x))` and `ctx.service::<X>()`.
- The client-facing `ObjectsInfoDtoBuilder` implements `GameObjectObserver` and is set with
  `set_observer`.
- Context subclasses (preview and capture contexts) implement `GameContextHooks`.
- Other threads submit work with `ctx.action_sender().submit(name, |ctx| ...)`; the loop runs it
  at the top of the next frame (`GameActionSystem`).

## 7. Tests

- `GameContext::for_test()` gives empty parameters, ids from 0, a seeded RNG (0) and a prefab
  provider that registers only the terrain and wall initializers, with `LenientPrefabHooks`: any
  other prefab starts bare, so a test can build the object by hand as Java tests do against a mocked
  context. A test that needs a real initializer builds its own `PrefabProvider`, registers it, and
  supplies the parameter rows it reads (`GameContext::for_test_with`). Examples: the tests in
  `rock_blast_magic.rs` and `crates/sim/tests/session_loop.rs`.
- `GameObject::new_detached` builds an object without queueing or starting it (what a mocked
  context gives a Java test). Keep the returned `Rc` alive; nothing else owns a detached object.
- Load parameters from the Java fixtures with `MapParameterSource::load_fixture_sql` (see
  `tests/parameter_fixture.rs`), not by copying values.
- `PhysicSystem` resolves pairs in a fixed order (see the module comment), so physics tests are
  reproducible; Java's are not.
