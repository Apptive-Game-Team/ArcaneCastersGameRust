# Shared by run.sh and refresh-registry-fixtures.sh: a throwaway Postgres container and a replay
# of every ArcaneCastersDatabase migration into it. Nothing here touches a shared database.

SMOKE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SMOKE_DIR/../.." && pwd)"

PG_CONTAINER="${PG_CONTAINER:-ac-rust-smoke-pg}"
PG_IMAGE="${PG_IMAGE:-postgres:16-alpine}"
PG_PORT="${PG_PORT:-55432}"
PG_DB=wordonline
PG_USER=wordonline
PG_PASSWORD=smoke
FLYWAY_IMAGE="${FLYWAY_IMAGE:-flyway/flyway:10.10.0-alpine}"
# The database repository and the ref whose migrations are replayed. MIGRATIONS_DIR, when set,
# is used as is instead.
find_database_repo() {
  local dir="$REPO_ROOT"
  while [[ "$dir" != "/" ]]; do
    if [[ -d "$dir/database/migration" ]]; then
      printf '%s\n' "$dir/database"
      return
    fi
    dir="$(dirname "$dir")"
  done
}
# The monorepo's database submodule sits next to game-rust, or above a worktree of it.
DATABASE_REPO="${DATABASE_REPO:-$(find_database_repo)}"
DATABASE_REF="${DATABASE_REF:-origin/dev}"

WORK_DIR="${WORK_DIR:-$(mktemp -d -t ac-smoke-XXXXXX)}"

log() { printf '[smoke] %s\n' "$*" >&2; }

psql_query() {
  docker exec -i "$PG_CONTAINER" psql -U "$PG_USER" -d "$PG_DB" -v ON_ERROR_STOP=1 -At -c "$1"
}

psql_table() {
  docker exec -i "$PG_CONTAINER" psql -U "$PG_USER" -d "$PG_DB" -v ON_ERROR_STOP=1 -c "$1"
}

start_postgres() {
  if docker ps -a --format '{{.Names}}' | grep -qx "$PG_CONTAINER"; then
    log "removing the previous $PG_CONTAINER"
    docker rm -f "$PG_CONTAINER" >/dev/null
  fi
  log "starting $PG_IMAGE as $PG_CONTAINER on 127.0.0.1:$PG_PORT"
  docker run -d --name "$PG_CONTAINER" \
    -e POSTGRES_USER="$PG_USER" -e POSTGRES_PASSWORD="$PG_PASSWORD" -e POSTGRES_DB="$PG_DB" \
    -p "127.0.0.1:$PG_PORT:5432" "$PG_IMAGE" >/dev/null
  for _ in $(seq 60); do
    if docker exec "$PG_CONTAINER" pg_isready -U "$PG_USER" -d "$PG_DB" >/dev/null 2>&1 \
      && psql_query 'select 1' >/dev/null 2>&1; then
      return 0
    fi
    sleep 1
  done
  log "Postgres did not become ready"
  return 1
}

stop_postgres() {
  docker rm -f "$PG_CONTAINER" >/dev/null 2>&1 || true
}

migrations_dir() {
  if [[ -n "${MIGRATIONS_DIR:-}" ]]; then
    printf '%s\n' "$MIGRATIONS_DIR"
    return
  fi
  local out="$WORK_DIR/migrations"
  mkdir -p "$out"
  git -C "$DATABASE_REPO" archive "$DATABASE_REF" migration | tar -x -C "$out"
  printf '%s\n' "$out/migration"
}

replay_migrations() {
  local dir
  dir="$(migrations_dir)"
  log "replaying $(ls "$dir" | wc -l) migrations from $dir"
  docker run --rm --network host -v "$dir:/flyway/sql:ro" "$FLYWAY_IMAGE" \
    -url="jdbc:postgresql://127.0.0.1:$PG_PORT/$PG_DB" -user="$PG_USER" -password="$PG_PASSWORD" \
    migrate >"$WORK_DIR/flyway.log" 2>&1 || { tail -30 "$WORK_DIR/flyway.log" >&2; return 1; }
  tail -1 "$WORK_DIR/flyway.log" >&2
}
