# Smoke test against a real database

`run.sh` runs `ac-game` end to end against a throwaway Postgres and prints the rows the two
matches wrote. Nothing touches a shared or production database: the database is a fresh
container filled by replaying the migrations of the ArcaneCastersDatabase repository.

What it does:

1. Starts `postgres:16-alpine` as `ac-rust-smoke-pg` on `127.0.0.1:55432` (replacing a previous
   container of that name) and replays every migration with Flyway.
2. Seeds two players (`900001`, `900002`) on the starter deck (deck `0`), gives them the deck's
   magics, adds an `ACTIVE` `user_scenarios` row for scenario `1`, shortens `game.duration` to
   15 seconds and turns scenario `1` into an 8 second Survive stage.
3. Builds `ac-game` and `ac-smoke` in release mode and starts `ac-smoke fakes`: the account
   server's JSON Web Key Set (the test key in `crates/server/tests/fixtures`) and a lobby that
   answers 200 and records each call.
4. Starts `ac-game` with `BOT_AUTO_MATCH_ENABLED=false`, then `ac-smoke play`:
   - `POST /api/server/game-sessions` with a service token for a PVP session, two STOMP
     clients that ping and cast the first card in hand every two seconds until the clock runs
     out (a draw), then the lobby's `ended` call;
   - the same for a PVE session of scenario `1` with one client, which wins by surviving.
5. Waits for the next heartbeat and prints `servers`, `statistic_game_sessions`,
   `statistic_games`, the per-game counts of `statistic_game_decks`, `statistic_game_magics`
   and `statistic_update_time`, `user_scenarios` and `users`, then every `WARN` and `ERROR`
   line `ac-game` logged.

Expected: PVP `DRAW` and PVE `COMPLETED` in `statistic_game_sessions`, PVE `WIN` for `900001`
in `statistic_games`, `user_scenarios` `FINISHED` for scenario `1`, `servers.session_count`
back at 0, and no `WARN` or `ERROR` except `[Magic:Loading] magic (...) bean is not available`
for the rows listed in `crates/server/tests/production_registries.rs`.

## Requirements

Docker, a Rust toolchain, `curl`, and a checkout of the database repository. The script looks for
`database/migration` in the parent directories of this repository; otherwise set
`DATABASE_REPO=/path/to/database`. It replays `DATABASE_REF` (default `origin/dev`), or the
directory in `MIGRATIONS_DIR` as it is.

## Running

```bash
tools/smoke/run.sh
```

| Variable | Default | Meaning |
|---|---|---|
| `KEEP` | `0` | `1` leaves the Postgres container running afterwards |
| `WORK_DIR` | a new temporary directory | logs (`ac-game.log`, `fakes.log`, `play.log`, `flyway.log`) |
| `PG_PORT`, `GAME_PORT`, `MANAGEMENT_PORT`, `JWKS_PORT`, `LOBBY_PORT` | `55432`, `17777`, `18081`, `17801`, `17802` | local ports |
| `PVE_SCENARIO_ID` | `1` | scenario of the PVE match; it needs at least one installer |
| `PVP_DURATION_MS`, `PVE_SURVIVE_SECONDS` | `15000`, `8` | how long the two matches run |
| `SMOKE_DUMP` | unset | set to print every message the clients receive |

`ac-smoke token` prints a service token for calling the server by hand while it runs.

## Registry fixtures

`refresh-registry-fixtures.sh` replays the migrations the same way and rewrites
`crates/server/tests/fixtures/database/`, the `magics` names and scenario prefab types that
`crates/server/tests/production_registries.rs` checks against `MagicRegistry::standard()` and
`PrefabProvider::standard()`. Run it after a database migration adds a magic or a scenario prefab.
