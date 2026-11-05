# Agent Instructions for ArcaneCastersGameRust

This repository is the active Rust implementation of the ArcaneCasters in-game
server. The former Java 21 + Spring Boot server is archived. Keep the HTTP,
STOMP and database contracts compatible with the lobby, Unity client and admin
server unless the task explicitly requires a cross-module contract change.

The plan lives in the monorepo root at
`.plan/general/2026-10-19-rust-game-server-migration.md`.

## 1. Active implementation and archived reference

The Rust source in this repository is the source of truth for current gameplay.
Implement all in-game server changes, including bug fixes, here only. The Java
server in the monorepo's `game/` module is a read-only historical reference for
inherited behavior and contracts, not the specification for new gameplay. Do
not modify or mirror changes into Java unless the user explicitly requests it.

Java code lives under `src/main/java/com/wordonline/server/`, abbreviated `J/`
below. Java tests live under `src/test/java/com/wordonline/server/`.

## 2. Crates

| Crate | Path | Owns |
|---|---|---|
| `ac-sim` | `crates/sim` | The whole simulation: objects, components, systems, prefabs, magics, bot AI, PVE engine, game loop. No I/O, no async, no database, no network. |
| `ac-protocol` | `crates/protocol` | Every JSON DTO exchanged with the lobby, the client and the admin server, and the STOMP frame codec. |
| `ac-data` | `crates/data` | Every database read and write (`sqlx`, Postgres). |
| `ac-game-server` | `crates/server` | The binary `ac-game`: HTTP and WebSocket (`axum`), session threads, JWT, lobby client, heartbeat, watchdog, metrics, Discord alerts. |
| `ac-parity` | `tools/parity` | Compares Java and Rust outputs (magic previews, DTO JSON). |

`ac-sim` must not depend on `ac-data` or `ac-game-server`. It reads parameters,
scenarios and decks through plain structs or traits that `ac-data` fills in.

## 3. File mapping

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

## 4. Simulation object model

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

## 5. Numbers, vectors and randomness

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

## 6. Wire and database compatibility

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

A retained migration behavior: when a PVE match ends with the player
winning, write `user_scenarios` FINISHED as soon as the result is decided,
before the statistics save and the lobby notification. Java does it last, and
on a slow host that left the next stage locked when the client reloaded the
adventure list.

## 7. Code style

- `cargo fmt`, and `cargo clippy --all-targets -- -D warnings` clean.
- No `unwrap()` or `expect()` on data that comes from the network, the database
  or configuration. Inside the simulation, a broken invariant may panic; the
  session thread catches the panic and ends the match the way Java's
  `finalizeAfterFailure` does.
- Errors: `thiserror` in libraries, `anyhow` in the binary.
- Names reveal intent; avoid `Manager`, `Helper`, `Utils`, `Data` as suffixes
  unless the Java name already has them.

## 8. Tests

Port the Java test of a class together with the class when the test exercises
simulation behavior. Put it in a `#[cfg(test)] mod tests` in the same file, or
under `crates/<crate>/tests/` when it needs several modules. Test seed data for
parameters is in Java's `src/test/resources/sql/component_*.sql`; load it from
there instead of copying values by hand.

Before handing off: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`
and `cargo test` must pass for the whole workspace.

## 9. Git

- Default branch: `dev`. Deploy branch: `deploy`.
- Conventional Commits (`feat(sim): ...`, `fix(server): ...`).
- Open pull requests as drafts. An agent never marks one ready and never merges.
- Do not use `git stash`; parallel agents share the stash.

## Code Review Rules

- Write all code review titles, descriptions, comments, and summaries in Korean.
- Preserve code identifiers, file paths, commands, error messages, and technical terms in their original form.
- For each finding, concisely explain the cause, impact, and suggested fix.

## Writing Style

Follow [`.agents/docs/writing-style.md`](.agents/docs/writing-style.md) for chat
replies, reviews, plans, handoffs, issues, commit titles and bodies, pull
requests, release notes, source comments, and all frontend copy (including
localization, errors, labels, and accessibility text).
Its wording and title rules take precedence over older style examples;
preserve project-specific technical constraints and workflows.
