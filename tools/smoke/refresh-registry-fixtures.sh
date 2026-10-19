#!/usr/bin/env bash
# Regenerates crates/server/tests/fixtures/database/ from a replay of every database migration,
# for tests/production_registries.rs and tests/standard_session.rs. See README.md.
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

KEEP="${KEEP:-0}"
cleanup() { if [[ "$KEEP" != 1 ]]; then stop_postgres; fi; }
trap cleanup EXIT

start_postgres
replay_migrations

FIXTURES="$REPO_ROOT/crates/server/tests/fixtures/database"
mkdir -p "$FIXTURES"
VERSION="$(psql_query "SELECT version FROM flyway_schema_history WHERE success
                       ORDER BY installed_rank DESC LIMIT 1")"
{
  echo "# magics.name after replaying ArcaneCastersDatabase migrations up to V$VERSION (tools/smoke/refresh-registry-fixtures.sh)"
  psql_query "SELECT name FROM magics ORDER BY name"
} >"$FIXTURES/magic_names.txt"
{
  echo "# prefab types in pve_scenario_installers and pve_scenario_event_actions after V$VERSION (tools/smoke/refresh-registry-fixtures.sh)"
  psql_query "SELECT prefab_type FROM pve_scenario_installers
              UNION SELECT prefab_type FROM pve_scenario_event_actions WHERE prefab_type IS NOT NULL
              ORDER BY 1"
} >"$FIXTURES/pve_prefab_types.txt"
{
  echo "# game_objects.name, parameters.name, parameter_values.value after V$VERSION (tools/smoke/refresh-registry-fixtures.sh)"
  psql_query "SELECT g.name || E'\\t' || p.name || E'\\t' || v.value
              FROM parameter_values v
              JOIN game_objects g ON g.id = v.game_object_id
              JOIN parameters p ON p.id = v.parameter_id
              ORDER BY g.name, p.name"
} >"$FIXTURES/parameters.tsv"
log "wrote $FIXTURES; run cargo test -p ac-game-server --test production_registries"
