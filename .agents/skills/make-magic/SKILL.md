---
name: make-magic
description: Scaffold a new game magic in this repository when the user asks to create or add a magic. Use for requests like "make magic", "add a new magic", or "scaffold a drop/build/shoot/spawn magic" that need a Rust magic struct, its registration, tests, and the database migration. Pair it with `make-prefab` when the magic also needs a new prefab or prefab-specific runtime components, and with `make-parameter` for its stats.
---

# Make Magic

Use this skill when adding a new magic to `ArcaneCastersGameRust`.

## Scope

- create the magic under `crates/sim/src/game/domain/magic/implement/<family>/<name>_magic.rs`
- register it under its bean name in that family's `register` function
- update the tests and fixtures that list magics
- prepare a versioned Flyway migration in the database repository
  (`/home/yunseong/dev/arcane-casters/database/migration/`) for the `magics` row
- use an existing prefab or coordinate with `make-prefab` when a new prefab is required

A magic is stateless behavior shared by every session (`Magic: Send + Sync`).
It keeps no per-session state: parameters are read from the `GameContext`
passed to `run`.

## Workflow

1. Inspect a nearby magic of the same family first. Families are the
   directories under `implement/`: `drop`, `shoot`, `explode`, `spawn`, `build`.
2. Choose the base before writing code. The abstract families are plain structs
   that hold the prefab type; a concrete magic either is one (a `const`) or wraps
   one and forwards `run`:
   - `AbstractDropMagic::new(PrefabType::X)` (`drop/abstract_drop_magic.rs`):
     drops the prefab from a fixed height. Example `drop/leafair_magic.rs`.
   - `AbstractShotMagic::new(PrefabType::X)` (`shoot/abstract_shot_magic.rs`):
     launches from the caster toward the cast position; forward both `run` and
     `run_with_origin`. Example `shoot/fire_shot_magic.rs`.
   - `AbstractExplosionMagic::new(PrefabType::X)` or `::with_master(..)`
     (`explode/abstract_explosion_magic.rs`): example
     `explode/wind_explosion_magic.rs`.
   - `AbstractSpawnMagic::new(PrefabType::X, GameObjectKey::Y)`
     (`spawn/abstract_spawn_magic.rs`): reads `quantity` from the object's
     parameters. A simple one is one `pub const`, example
     `spawn/fire_spirit_magic.rs`.
   - `AbstractSummonMagic::new(PrefabType::X)` (`build/abstract_summon_magic.rs`):
     one body where the cast lands. Example `build/tower_magic.rs` (wraps it and
     overrides `run`).
   - A direct `impl Magic for X` when none fits (`fn run(&self, game_context:
     &GameContext, master: Master, position: Vector3)`).
3. Point the magic at an existing `PrefabType` when possible. If it needs a new
   prefab, use `make-prefab` alongside this skill.
4. If the magic leaves a lasting body on the field (spawn and build families),
   it must be an `ObjectSummoningMagic`. See `AGENTS.md` section 12. A wrapper
   forwards `fn as_object_summoning(&self) -> Option<&dyn ObjectSummoningMagic>`
   to the wrapped abstract magic. Shots, drops and explosions do not.
5. Register it. In the family's `mod.rs`, add `pub mod <name>_magic;` (keep
   alphabetical order) and one line in `register`:
   `registry.register("magic_name", Arc::new(<name>_magic::NameMagic::new()));`.
   The bean name is `magics.name`. The family `register` is already called from
   `implement::register_all` (`implement/mod.rs`), so a new magic in an existing
   family needs nothing else there. A new family module needs `pub mod`, a
   `register` function, and one line in `register_all`.
6. Update the lists that name every magic (see Tests and fixtures below).
7. Write the migration in the database repository. SQL examples and templates:
   `references/magic-sql.md`. Commit and push it before game-server code that
   depends on it.
8. Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
   and `cargo test --workspace`.

## Tests and fixtures

- Unit test in the same file or the family's `mod.rs`: the registration test at
  the bottom of `drop/mod.rs` lists every bean name of the family; add the new
  one. `build/tests.rs` pins each summoning magic to its prefab (the
  `SUMMONING_MAGICS` array; bump its length); add the new `("bean", PrefabType::X)`
  there for a build magic.
- `crates/server/tests/fixtures/database/magic_names.txt` and `parameters.tsv`
  are the row lists `crates/server/tests/production_registries.rs` and
  `standard_session.rs` read. Do not edit them by hand: after the migration is
  on the database repository's `dev`, run `tools/smoke/refresh-registry-fixtures.sh`
  (needs Docker). `every_magic_row_has_a_registered_bean` fails until the bean
  exists.
- Server-generated previews: `tools/parity/fixtures/preview-magics.txt` lists the
  magics the preview recorder test runs (`all_production_magic_scenarios_run`
  in `crates/server/tests/preview_recorder.rs` asserts the count, bump it), and
  `tools/parity/fixtures/preview-inputs.json` holds the `object.parameter`
  values it uses. A scenario for the magic goes in
  `crates/server/src/preview/remaining_preview_scenarios.rs` (the name lists in
  `capture_all`) or `representative_preview_scenarios.rs`. Read
  `docs/server-magic-previews.md` of the Java repository first (`AGENTS.md`
  section 16).
- Bot: a summon needs a role in `BY_MAGIC_ENTRIES` in
  `crates/sim/src/game/domain/bot/card_role.rs` (bump the array length) or the
  bot treats it as roleless and logs one WARN. The bot's card text lives in
  `crates/server/resources/bot/magic-descriptions.properties`, copied from the
  client's English magic book by `scripts/sync-magic-descriptions.py` of the Java repository; do not
  edit it by hand.

## Constraints

- Match existing naming exactly: bean `leafair`, file `leafair_magic.rs`,
  struct `LeafairMagic`, prefab `PrefabType::Leafair`.
- `magics.name` equals the bean name, equals the `game_objects.name` the cast
  reads `mana_cost` and `range` under.
- Reuse nearby parameter keys. Do not introduce new database-backed parameter
  names unless the task includes data changes (`make-parameter`).
- Every random draw goes through `game_context.rng()`.
- Do not add production SQL to this repository. Keep test-only data under
  `crates/server/tests/fixtures/`.
- Prefer wrapping an existing abstract magic over copying its logic.
- If a new prefab, prefab component, or prefab parameter block is needed, hand
  that part to `make-prefab` or `make-parameter`.
