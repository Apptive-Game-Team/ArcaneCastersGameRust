#!/usr/bin/env bash
# End-to-end smoke test of ac-game against a real, throwaway Postgres. See README.md.
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

GAME_PORT="${GAME_PORT:-17777}"
MANAGEMENT_PORT="${MANAGEMENT_PORT:-18081}"
JWKS_PORT="${JWKS_PORT:-17801}"
LOBBY_PORT="${LOBBY_PORT:-17802}"
LEFT_UID="${LEFT_UID:-900001}"
RIGHT_UID="${RIGHT_UID:-900002}"
# Scenario 1 (forest stage 1, one slime nest). The seed turns it into a short Survive stage so
# the player wins without casting. A scenario with no installer is unknown to this port, as it is
# to Java deploy 2c191012.
PVE_SCENARIO_ID="${PVE_SCENARIO_ID:-1}"
PVP_DURATION_MS="${PVP_DURATION_MS:-15000}"
PVE_SURVIVE_SECONDS="${PVE_SURVIVE_SECONDS:-8}"
KEEP="${KEEP:-0}"

PIDS=()
cleanup() {
  for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null || true; done
  wait 2>/dev/null || true
  if [[ "$KEEP" != 1 ]]; then stop_postgres; fi
  log "logs are in $WORK_DIR"
}
trap cleanup EXIT

start_postgres
replay_migrations

log "seeding two players on the starter deck and shortening the matches"
psql_query "
  INSERT INTO users (id, selected_deck_id) VALUES ($LEFT_UID, 0), ($RIGHT_UID, 0)
    ON CONFLICT (id) DO NOTHING;
  -- casts are checked against ownership (MagicCatalog.exist_user_magic)
  INSERT INTO user_magics (user_id, magic_id)
    SELECT u.id, c.magic_id FROM (VALUES ($LEFT_UID), ($RIGHT_UID)) AS u(id)
    CROSS JOIN deck_cards c WHERE c.deck_id = 0;
  -- the server only updates this row (UserScenarioService.markFinished), as the lobby creates it
  INSERT INTO user_scenarios (user_id, scenario_id, state)
    SELECT $LEFT_UID, $PVE_SCENARIO_ID, 'ACTIVE'
    WHERE NOT EXISTS (SELECT 1 FROM user_scenarios
                      WHERE user_id = $LEFT_UID AND scenario_id = $PVE_SCENARIO_ID);
  UPDATE parameter_values SET value = $PVP_DURATION_MS
    WHERE game_object_id = (SELECT id FROM game_objects WHERE name = 'game')
      AND parameter_id = (SELECT id FROM parameters WHERE name = 'duration');
  INSERT INTO pve_scenario_rules (scenario_id, win_condition, survive_seconds)
    VALUES ($PVE_SCENARIO_ID, 'Survive', $PVE_SURVIVE_SECONDS)
    ON CONFLICT (scenario_id) DO UPDATE SET win_condition = 'Survive',
      survive_seconds = EXCLUDED.survive_seconds;
" >/dev/null

log "building ac-game and ac-smoke (release)"
cargo build --release --quiet --manifest-path "$REPO_ROOT/Cargo.toml" \
  -p ac-game-server -p ac-smoke
BIN="$REPO_ROOT/target/release"

"$BIN/ac-smoke" fakes "$JWKS_PORT" "$LOBBY_PORT" >"$WORK_DIR/fakes.log" 2>&1 &
PIDS+=($!)
echo "service-token" >"$WORK_DIR/lobby.token"

log "starting ac-game on $GAME_PORT"
env -i PATH="$PATH" RUST_LOG="${RUST_LOG:-info}" \
  DATABASE_URL="jdbc:postgresql://127.0.0.1:$PG_PORT/$PG_DB" \
  DATABASE_USER="$PG_USER" DATABASE_PW="$PG_PASSWORD" \
  PORT="$GAME_PORT" MANAGEMENT_PORT="$MANAGEMENT_PORT" \
  PROTOCOL=http DOMAIN=127.0.0.1 EXTERNAL_PORT="$GAME_PORT" \
  ACCOUNT_SERVER_URL="http://127.0.0.1:$JWKS_PORT" \
  LOBBY_BASE_URL="http://127.0.0.1:$LOBBY_PORT" JWT_FILE_PATH="$WORK_DIR/lobby.token" \
  BOT_AUTO_MATCH_ENABLED=false \
  "$BIN/ac-game" >"$WORK_DIR/ac-game.log" 2>&1 &
PIDS+=($!)

for _ in $(seq 60); do
  curl -sf "http://127.0.0.1:$GAME_PORT/healthcheck" >/dev/null && break
  sleep 0.5
done
curl -sf "http://127.0.0.1:$MANAGEMENT_PORT/actuator/health" >&2 && echo >&2

"$BIN/ac-smoke" play "http://127.0.0.1:$GAME_PORT" "http://127.0.0.1:$LOBBY_PORT" \
  "$LEFT_UID" "$RIGHT_UID" "$PVE_SCENARIO_ID" | tee "$WORK_DIR/play.log"
read -r _ PVP_ID PVE_ID < <(grep '^SESSIONS ' "$WORK_DIR/play.log")

# The statistics save runs after the result is broadcast, and the servers row catches up on the
# next heartbeat.
for _ in $(seq 60); do
  [[ "$(psql_query "SELECT session_count FROM servers WHERE port = $GAME_PORT")" == 0 ]] && break
  sleep 1
done

echo "== servers"
psql_table "SELECT id, protocol, domain, port, type, state, session_count, max_sessions,
                   last_heartbeat_at IS NOT NULL AS heartbeat, instance_id IS NOT NULL AS has_instance
            FROM servers ORDER BY id"
echo "== statistic_game_sessions"
psql_table "SELECT session_id, game_type, status, end_reason, left_user_id, right_user_id,
                   statistic_game_id, ended_at IS NOT NULL AS ended
            FROM statistic_game_sessions WHERE session_id IN ('$PVP_ID', '$PVE_ID') ORDER BY id"
GAME_IDS="SELECT statistic_game_id FROM statistic_game_sessions
          WHERE session_id IN ('$PVP_ID', '$PVE_ID') AND statistic_game_id IS NOT NULL"
echo "== statistic_games"
psql_table "SELECT id, win_user_id, loss_user_id, duration, game_type, outcome, server_version,
                   event_schema_version, hosted_locally
            FROM statistic_games WHERE id IN ($GAME_IDS) ORDER BY id"
echo "== statistic_game_decks, statistic_game_magics, statistic_update_time per game"
psql_table "SELECT g.id,
                   (SELECT count(*) FROM statistic_game_decks d WHERE d.statistic_game_id = g.id) AS deck_rows,
                   (SELECT count(*) FROM statistic_game_magics m WHERE m.statistic_game_id = g.id) AS magic_rows,
                   (SELECT count(*) FROM statistic_update_time u WHERE u.statistic_game_id = g.id) AS update_time_rows
            FROM statistic_games g WHERE g.id IN ($GAME_IDS) ORDER BY g.id"
echo "== user_scenarios"
psql_table "SELECT user_id, scenario_id, state FROM user_scenarios WHERE user_id = $LEFT_UID"
echo "== users"
psql_table "SELECT id, mmr, status, total_wins FROM users WHERE id IN ($LEFT_UID, $RIGHT_UID)"

if sed 's/\x1b\[[0-9;]*m//g' "$WORK_DIR/ac-game.log" | grep -E ' (ERROR|WARN) ' | head -30 | grep . >&2; then
  log "ac-game logged the warnings and errors above"
fi
log "done"
