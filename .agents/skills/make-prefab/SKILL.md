---
name: make-prefab
description: Scaffold a new game prefab in this repository when the user asks to create or add a prefab or when a new magic needs its own prefab. Use for requests like "make prefab", "add a prefab initializer", or "wire a new magic prefab" that need a PrefabType entry, a PrefabInitializer, its registration, and optional prefab-specific runtime components. Use make-parameter for database-backed stats and parameter SQL.
---

# Make Prefab

Use this skill when adding a new prefab to `ArcaneCastersGameRust`.

## Scope

- add the `PrefabType` entry in `crates/sim/src/game/domain/object/prefab/prefab_type.rs`
- create the `PrefabInitializer` under `crates/sim/src/game/domain/object/prefab/implement/<family>/<name>_prefab_initializer.rs`
- register it in that family's `register` function
- add supporting component structs under `crates/sim/src/game/domain/object/component/` when existing shared components do not provide the behavior
- add a test for the initializer
- prepare prefab tags through a versioned migration in the database repository when adding a database-backed prefab object

For prefab parameters and idempotent parameter SQL, use `make-parameter`.
Use `make-magic` alongside this skill when the prefab is introduced by a new magic.

## Workflow

1. Inspect a nearby prefab of the same family first. Families are the
   directories under `prefab/implement/`: `build`, `drop`, `explode`, `field`,
   `fire`, `lightning`, `misc`, `nature`, `pve`, `rock`, `rune`, `subprefab`,
   `terrain`, `water`, `wind`.
2. Add the `PrefabType` variant. In `prefab_type.rs` edit **four** places and the
   test:
   - the enum;
   - the `VALUES` array and its length in `pub const VALUES: [PrefabType; N]`
     (currently 136);
   - `get_bean_name()`: the initializer's registry key, `"<snake_name>_prefab"`
     (`PrefabType::Leafair => "leafair_prefab"`). Two variants may share one bean
     (`EmberSpirit` uses `fire_slime_prefab`); give a variant its own bean unless
     it must build exactly the same object;
   - `name()`: the variant name as a string. This is the wire name (`type` in the
     object DTOs), which the Unity client enum also has to contain;
   - the length asserted in `has_every_java_entry` at the bottom of the file.
3. Create the initializer. It is a stateless unit struct (shared by every
   session, `Send + Sync`); parameters come from the object's context:

   ```rust
   #[derive(Debug, Default)]
   pub struct BeanShooterPrefabInitializer;

   impl PrefabInitializer for BeanShooterPrefabInitializer {
       fn prefab_type(&self) -> PrefabType { PrefabType::BeanShooter }

       fn initialize(&self, game_object: &GameObjectRef) {
           let context = game_object.get_game_context();
           let parameters = context.get_parameters().object(GameObjectKey::BeanShooter);
           game_object.add_collider(CircleCollider::new(
               game_object,
               parameters.float_value(ParameterKey::Radius),
               false,
           ));
           game_object.set_element(ElementType::Nature);
           // add_component(..) queues; add_component_immediately(..) is what the
           // existing initializers use for mobs, RigidBody and effect receivers.
       }
   }
   ```

   Full example:
   `prefab/implement/nature/bean_shooter_prefab_initializer.rs`; a drop:
   `prefab/implement/drop/leafair_prefab_initializer.rs`. Use the helpers on
   `GameObject` (`add_collider`, `add_component`, `add_component_immediately`,
   `set_element`) and copy the call order of the nearest prefab. Read every number
   through `ParameterKey` (see `make-parameter`); do not hard-code a tunable value.
4. Register it. In the family's `mod.rs` add `pub mod <name>_prefab_initializer;`
   (alphabetical) and in `register`:
   `provider.register("<bean name>", Arc::new(<name>_prefab_initializer::NamePrefabInitializer));`.
   The family `register` is already called by `implement::register_all`
   (`prefab/implement/mod.rs`). A new family needs `pub mod`, a `register`
   function, and one line in `register_all`.
5. If the behavior is custom, create a component. See `crates/sim/PORTING.md`
   ("A component") for the shape: a struct with a `base: ComponentBase`,
   `impl Component`, constructor returning `Rc<Self>`, mutable state in `Cell` or
   `RefCell`, never a `RefCell` borrow held across a call into another object.
   Magic-specific components go in `component/magic/<name>.rs` with
   `pub mod <name>;` added to `component/magic/mod.rs`.
6. Add prefab tag SQL for every new `game_objects` row in the database
   repository. Read `references/prefab-tags.md` and update that file when
   introducing a new reusable tag.
7. Commit and push the database migration before game-server code that depends on it.
8. Tests (below), then `cargo fmt --all --check`,
   `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Tests

- Initializer test: in the family's `mod.rs` `#[cfg(test)] mod tests` (see
  `implement/nature/mod.rs`). Build the context with
  `context_with(&[("bean_shooter", "radius", 1.0), ...])` and the object with
  `initialized(&context, &initializer, Vector3::ZERO)`, both from
  `prefab/implement/water/test_support.rs`; assert on components
  (`has_component::<X>()`, `get_components_to_add_of::<X>()` for queued ones),
  `get_first_circle_collider()` and `element_total()`. Extend the family's
  "registers the Java beans" test with the new `PrefabType`.
- `crates/server/tests/production_registries.rs`
  (`every_prefab_type_has_an_initializer`) fails for a variant with no
  registered initializer. `PREFAB_TYPES_AWAITING_INITIALIZERS` there is for a
  variant whose initializer lands in a later pull request; keep it empty
  otherwise.
- A summon or building that is Rock and medium or larger must be added to the
  remnant lists in `prefab/allowlist_tests.rs` (`AGENTS.md` section 13). A
  lightning creature belongs to the electric-death-energy lists in the same file.
- A prefab a PVE scenario places must exist in the enum under the database
  spelling (`every_scenario_prefab_type_has_an_initializer`; the list is
  `tests/fixtures/database/pve_prefab_types.txt`, regenerated by
  `tools/smoke/refresh-registry-fixtures.sh`).

## Constraints

- Match naming exactly: `LeafairPrefabInitializer`, `PrefabType::Leafair`,
  bean `leafair_prefab`.
- Prefer extending existing shared components over copying large blocks of logic.
- When this prefab is part of a new magic, keep the magic registration in
  `make-magic`; this skill only owns the prefab side.
- Do not encode text tags as numeric `parameter_values`. Tags belong in `tags`
  and `game_object_tags`.
- Elements the object carries are set in the initializer (`set_element`) and also
  stored in the database `prefab_elements` table (`make-magic`,
  `references/magic-sql.md`); keep the two in step.
- Do not add production SQL to this repository.
