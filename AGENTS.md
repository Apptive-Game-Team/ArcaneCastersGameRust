# Agent Instructions for ArcaneCastersGameRust

This repository is the Rust port of the ArcaneCasters game server
(`Apptive-Game-Team/ArcaneCastersGame`, Java 21 + Spring Boot). The goal is a
drop-in replacement: the lobby, the Unity client, the admin server and the
shared Postgres database must not notice which server they talk to.

The plan lives in the monorepo root at
`.plan/general/2026-10-19-rust-game-server-migration.md`.

Sections 1 to 6 are about the port: they apply while a Java file is being
translated, and stop mattering for a feature that has no Java counterpart.
Sections 7 to 17 are ongoing development rules for any change in this repository.

## 1. Source of truth (port)

The Java server on its `deploy` branch is the specification. Read it, do not
guess. A read-only checkout pinned to commit `2c191012` is at:

```
/home/yunseong/dev/arcane-casters/.worktrees/game/java-reference
```

Java code lives under `src/main/java/com/wordonline/server/`, abbreviated `J/`
below. Java tests live under `src/test/java/com/wordonline/server/`.

The Java server is frozen while the port runs: it only takes bug fixes. When a
Java bug fix lands, port it here too.

## 2. Crates (port)

| Crate | Path | Owns |
|---|---|---|
| `ac-sim` | `crates/sim` | The whole simulation: objects, components, systems, prefabs, magics, bot AI, PVE engine, game loop. No I/O, no async, no database, no network. |
| `ac-protocol` | `crates/protocol` | Every JSON DTO exchanged with the lobby, the client and the admin server, and the STOMP frame codec. |
| `ac-data` | `crates/data` | Every database read and write (`sqlx`, Postgres). |
| `ac-game-server` | `crates/server` | The binary `ac-game`: HTTP and WebSocket (`axum`), session threads, JWT, lobby client, heartbeat, watchdog, metrics, Discord alerts. |
| `ac-parity` | `tools/parity` | Compares Java and Rust outputs (magic previews, DTO JSON). |

`ac-sim` must not depend on `ac-data` or `ac-game-server`. It reads parameters,
scenarios and decks through plain structs or traits that `ac-data` fills in.

## 3. File mapping (port)

Port one Java file to one Rust file and keep the Java package path, converted to
snake case, so a reviewer can put the two side by side:

```
J/game/domain/object/component/mob/StateMachineMob.java
  -> crates/sim/src/game/domain/object/component/mob/state_machine_mob.rs
J/game/service/system/PhysicSystem.java
  -> crates/sim/src/game/service/system/physic_system.rs
```

Keep Java type and method names, in Rust casing (`getComponent` ->
`get_component`). Keep comments that explain a rule or a constraint, translated
faithfully; drop comments that only restate the code. Java infrastructure that
has no counterpart (Spring annotations, Lombok, AOP aspects) is not ported as
code; port what it does.

Infrastructure packages (`session`, `auth`, `lobby`, `server`, `statistic`,
`websocket`, `alert`, `bot` scheduling, `debug`, `playground`, `preview`
endpoints) go to `ac-game-server` or `ac-data`, not `ac-sim`, but keep the same
module names there.

## 4. Simulation object model (port)

A session lives on exactly one OS thread, so the simulation uses `Rc` and
interior mutability instead of `Arc` and locks. This keeps the Java aliasing
structure (a component holds its game object, an object finds another object's
component and calls it, a call re-enters the caller) without a rewrite.

- `GameObject` is shared as `Rc<GameObject>` (type alias `GameObjectRef`). Its
  mutable fields sit in `Cell` or `RefCell`.
- A component is `Rc<dyn Component>`. Component methods take `&self`; mutable
  component state sits in `Cell` or `RefCell` fields.
- Typed lookup (`getComponent(Foo.class)`) is `get_component::<Foo>()`, built on
  an `as_any()` downcast.
- A component holds its game object as `Weak<GameObject>` and the context as
  `Weak<GameContext>` to avoid reference cycles.
- **Never hold a `RefCell` borrow across a call into another component, another
  object or the context.** Copy the value out, or clone the `Vec` of `Rc`s, then
  release the borrow and call. Java iterates over snapshots or toAdd/toRemove
  buffers for the same reason; a held borrow turns Java re-entrancy into a
  runtime panic.
- Java `Flow` publishers and listeners become plain callback lists
  (`RefCell<Vec<Box<dyn Fn(..)>>>`) invoked after the borrow is released.

## 5. Numbers, vectors and randomness (port)

- Use `f32` where Java uses `float` and `f64` where it uses `double`, and cast
  at the same places Java casts. Keep the operation order; parity tests compare
  positions.
- Java `Vector3` is mutable and some code mutates a shared instance in place
  (`add`, `clear`, setters). The Rust `Vector3` is `Copy`. When Java relies on
  two holders seeing the same mutated instance, store it once (for example in a
  `Cell<Vector3>` on the owner) and read it from there. Check every in-place
  mutation you port for this.
- Every random draw goes through the context RNG (`ctx.rng()`), never
  `rand::thread_rng()` directly, so tests can seed it. Java `Math.random`,
  `ThreadLocalRandom` and `new Random()` all map to it.
- The deck shuffle must match Java bit for bit: it uses `java.util.Random` and
  `Collections.shuffle`, which `ac-sim` reimplements exactly.
- `deltaTime` is injected by the loop. The production loop measures it like
  Java does; tests pass a fixed value.

## 6. Wire and database compatibility (port)

- JSON field names, enum spellings (`LeftPlayer`, `Win`, `Practice`), `type`
  discriminators and null handling must match Java's Jackson output exactly.
  Check the Unity client (`/home/yunseong/dev/arcane-casters/client`) when a
  field's use is unclear.
- SQL must read and write the same rows and columns as Java, in the same order
  where the order is observable, and with the same transaction boundaries. The
  schema source of truth is
  `/home/yunseong/dev/arcane-casters/database/migration`. Never write
  `servers.target_bot_sessions`.
- Environment variable names are the Java ones (`DATABASE_URL`, `DOMAIN`,
  `EXTERNAL_PORT`, `LOBBY_BASE_URL`, ...). `DATABASE_URL` arrives in JDBC form
  (`jdbc:postgresql://host:port/db`); accept it.
- Log lines that operators grep for keep their Java wording, for example
  `[Game Result]`, `[Session] Session created; sessionId: ...`,
  `[Watchdog] Loop stalled`.

The one intended behavior difference: when a PVE match ends with the player
winning, write `user_scenarios` FINISHED as soon as the result is decided,
before the statistics save and the lobby notification. Java does it last, and
on a slow host that left the next stage locked when the client reloaded the
adventure list.

## 7. Commands

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p ac-game-server --bin ac-game      # the server, configured by environment variables
```

`cargo test -p ac-sim` runs the simulation alone, which is the quick loop for a
magic or a prefab. `tools/smoke/run.sh` runs `ac-game` against a throwaway
Postgres (Docker) and the migrations of the database repository; see
`tools/smoke/README.md`. CI (`.github/workflows/ci.yml`) runs the first three
commands, so a pull request must pass all of them.

## 8. Code style

- `cargo fmt`, and `cargo clippy --workspace --all-targets -- -D warnings` clean.
- Edition 2024, `rust-toolchain.toml` pins the toolchain. 4 spaces, snake_case
  files and functions, `PascalCase` types, `UPPER_SNAKE_CASE` constants.
- Follow the existing suffixes: `*PrefabInitializer`, `*Magic`, `*System`,
  `*Properties`, `*Repository`. Names reveal intent; avoid `Manager`, `Helper`,
  `Utils`, `Data` as suffixes unless the Java name already has them.
- Use the helper methods on `GameObject` (`add_component`,
  `add_component_immediately`, `add_collider`) instead of reaching into its
  internal lists.
- No `unwrap()` or `expect()` on data that comes from the network, the database
  or configuration. Inside the simulation, a broken invariant may panic; the
  session thread catches the panic and ends the match the way Java's
  `finalizeAfterFailure` does.
- Errors: `thiserror` in libraries, `anyhow` in the binary.
- A new simulation file starts with a `//!` line naming what it is. A file that
  ports Java says `Port of J/<path>.java.`.

### Configuration values

Every setting is read once at startup into one typed struct, `AppConfig`
(`crates/server/src/config/application_properties.rs`). Do not call
`std::env::var` elsewhere.

- Group related settings into a `*Properties` struct next to the feature, with
  `from_source(&PropertySource) -> Result<Self, ConfigError>`, and add it as a
  field of `AppConfig`. Example:
  `crates/server/src/server/config/server_identity_properties.rs`.
- Read values through `PropertySource` (`string`, `parsed`, `optional_parsed`),
  which reads the process environment and `./.env`. The key is the Java
  environment variable name; give the default in the same call, in one place.
- A new setting gets a case in the `defaults_match_application_yml` test in
  `application_properties.rs`.
- Never commit `.env`; `.gitignore` already excludes `.env` and `*.env`.

## 9. Tests

- Simulation behavior: a `#[cfg(test)] mod tests` in the same file, or
  `crates/<crate>/tests/` when it needs several modules. Prefab initializer
  tests use `context_with` and `initialized` from
  `crates/sim/src/game/domain/object/prefab/implement/water/test_support.rs`.
- During the port, port the Java test of a class together with the class. Test
  seed data for parameters is in Java's `src/test/resources/sql/component_*.sql`;
  load it from there instead of copying values by hand.
- Server behavior: `crates/server/tests/`, with fakes in `tests/support/`.
- `crates/server/tests/production_registries.rs` checks every `magics` row has
  a registered magic and every `PrefabType` has an initializer. The row lists
  it reads are in `crates/server/tests/fixtures/database/` and come from
  `tools/smoke/refresh-registry-fixtures.sh` (needs Docker and the database
  repository); do not edit them by hand.
- Before handing off: `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --workspace` pass for the whole workspace.

## 10. Git, issues and pull requests

- Default branch: `dev`. Deploy branch: `deploy`. Pull requests target `dev`
  unless they stack on another open branch.
- Conventional Commits, short subject with a scope (`feat(sim): ...`,
  `fix(server): ...`, `docs: ...`). Keep a commit to one concern. Write the
  accurate type: the release level is derived from it (section 11).
- Name issue branches `<issue-label>/<issue-number>`, for example `feature/253`.
  When no issue covers the work, create the issue first; the branch name's
  prefix and number both come from it. Never name a branch after the change
  instead of the issue.
- Every issue and pull request sets an assignee and a label, and no project.
  Assignee: `--assignee @me`. Label: the branch prefix. This repository has
  `feature`, `fix`, `documentation` and `bug` (check with `gh label list`); do
  not invent labels, ask when none fits.

```bash
gh issue create --title "..." --body "..." --assignee @me --label feature
gh pr create --draft --base <base> --head <branch> --title "..." --body "..." --assignee @me --label feature
```

  Confirm both landed with `gh issue view <n> --json assignees,labels`.
- Open pull requests as drafts. An agent never marks one ready and never merges.
  Always pass `--head`; without it `gh` uses the current directory's branch.
- Pull request body: summary, linked issue, test notes, and any wire or gameplay
  impact. For protocol or DTO changes include a sample payload.
- Do not use `git stash`; parallel agents share the stash.
- Keep generated files and local artifacts (`target/`, `.DS_Store`) out of git.

## 11. Versioning

`version` under `[workspace.package]` in the root `Cargo.toml` is the single
version source. `ac-game` reports it as `server_version` (`CARGO_PKG_VERSION` in
`crates/server/src/main.rs`) and game statistics persist it.

Do not bump it in a pull request. The monorepo `deploy` skill bumps it once per
promotion with `chore(release): <repository> vX.Y.Z` on `dev`, merges `dev` into
`deploy`, then tags and releases `vX.Y.Z` on the merge commit. The level comes
from the Conventional Commit messages promoted in that release: MAJOR for a `!`
marker or a `BREAKING CHANGE` trailer, MINOR for `feat:`, PATCH otherwise.
Never add a second version value, and keep `Cargo.lock` in step when the
version changes.

## 12. Summoning Magics

A magic that leaves a lasting body on the field implements
`ObjectSummoningMagic` (`crates/sim/src/game/domain/magic/object_summoning_magic.rs`):
`summoned_prefab()` returns the prefab it puts down, `summoned_quantity()` how
many of it one cast produces, `summons_airborne()` whether they appear in the
air. The magic exposes it by overriding `Magic::as_object_summoning`.
`AbstractSpawnMagic` and `AbstractSummonMagic` implement the trait, so a magic
that is one of them inherits it, and one that wraps one and overrides `run`
returns the wrapped value (`tower_magic.rs`). A new family that spawns objects
on its own has to declare it.

This is what lets the bot price a board it did not build. The hospitality bot
may only summon while its own board stays under a share of the player's, and
mana spent is how that share is measured. The share is the player's own
`users.novice_progress`, read per session: the same bot faces players at
different points in the tutorial and must not treat them alike.

Do not reintroduce the link as data. Matching game objects to magics by name
does not work (`ember_spirit_swarm` summons `ember_spirit`, and most of what
stands on the field has no magic of its own name), and a column listing it
would be one more thing to forget when a unit is added. The magic that creates
the object is the only place that reliably knows it does.

A missing declaration has no loud symptom: those units price as free, and the
hospitality bot plays weaker than intended. Shots, drops and explosions
deliberately do not implement it; they are in flight rather than standing on
the field.

A battlefield-resource conversion that can produce more than one prefab must
not implement `ObjectSummoningMagic` just to make the bot call it a summon. The
trait declares one prefab, and `BoardValue` merges duplicate prefab prices with
`min`; declaring the cheapest possible result would silently reprice every
normally summoned copy of that prefab. Earth Call (`earth_call_magic.rs`) is
the concrete case: it consumes an already-paid remnant and may produce either
`MiniRock` or `RockGolem`. Give such a mechanic a dedicated bot contract if
bots need to cast it.

## 13. Rock Remnants

Only summons and buildings that both contain the Rock element and are
medium-sized or larger leave a `RockDeathRemnant`. Large objects leave
`MediumRockRemnant`; medium objects leave the existing small `RockRemnant`.
`RockGolem` is the explicit exception: although large, it leaves the small
`RockRemnant`. `TitanRemnant` is the inverse exception: it leaves
`MediumRockRemnant`. Projectiles, spell effects, temporary spawn markers,
non-Rock objects, and small summons and buildings never leave rubble. Keep the
allowlists in `crates/sim/src/game/domain/object/prefab/allowlist_tests.rs`
(`rock_death_remnant_attaches_configured_sizes_only_to_eligible_rock_summons_and_buildings`)
synchronized with this rule when adding prefabs.

## 14. Database changes

The `database` repository (`/home/yunseong/dev/arcane-casters/database/migration`)
is the source of truth for the shared game database. This repository holds no
production schema, seed, backfill or gameplay data SQL. Add a new versioned
Flyway migration there and publish that commit before publishing game-server
code that depends on it. Database pull requests always stack; number the
migration against the top of the stack.

Test-only data lives in this repository: the registry fixtures under
`crates/server/tests/fixtures/database/` (regenerated, never hand-edited) and
inline `MapParameterSource` rows in unit tests. `crates/data` reads and writes
rows only; it never creates tables.

## 15. Project skills

This repository keeps its own skills under `.agents/skills/`. Read the one that
covers the task before starting. An agent that only auto-loads skills from its
own home directory does not see these, so open the file by path.

- `.agents/skills/make-magic/SKILL.md` - add a magic: the Rust magic, its
  registration, the tests and fixtures, and the database migration.
- `.agents/skills/make-parameter/SKILL.md` - decide whether a prefab value
  belongs in `parameters` or stays a code constant, add the `GameObjectKey` and
  `ParameterKey` entries, and write the idempotent SQL for it.
- `.agents/skills/make-prefab/SKILL.md` - add a prefab: the `PrefabType` entry,
  the `PrefabInitializer`, its registration and tests, and the prefab tags.

## 16. Architecture reference

This repository has no `docs/` directory yet. The Java server's developer
documentation describes the same systems and is the reference until the port
gets its own; read it from the `game` checkout without switching branches:

```bash
git -C /home/yunseong/dev/arcane-casters/game show origin/dev:docs/<name>.md
```

- System overview and protocols: `system-overview.md`
- Thread and session management: `session-management.md`
- Game loop tick and system order: `game-loop.md`
- GameObjects and component lifecycle: `objects-components.md`, `component-structure.md`
- Prefab initialization: `prefab-system.md`
- Physics, collisions and movement: `physics-system.md`
- Magic recipes and input flow: `magic-system.md`
- Database schema and parameters: `database-schema.md`
- Bot skills: `bot-skills.md`

Before modifying session creation, failure or teardown, read
`developer-playground.md`. Playground sessions use the normal simulation but
must never enter match statistics, MMR, user-status or quest paths; skipping only
the start record does not prevent the end record's side effects.

Before extending offline magic recordings or server-generated previews, read
`fire-shot-preview.md` and `server-magic-previews.md`. The first records
queued-create `Vector3` aliasing and collision first-contact ties that make a
staged fixture nondeterministic even when sorted DTOs look stable. Keep capture
policies opt-in and false by default; a true default silently disabled ordinary
death-field regression tests. The Windows JDK startup failure that
`fire-shot-preview.md` also covers does not apply here.

The Rust-specific guide to the simulation API is `crates/sim/PORTING.md`.

## 17. Agent files

`CLAUDE.md` is a symlink to this file; edit `AGENTS.md` only.
