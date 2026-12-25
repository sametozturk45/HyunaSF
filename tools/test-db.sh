#!/usr/bin/env bash
# Runs the db service's database-backed tests against a throw-away MariaDB container seeded with
# tools/docker/mariadb/init (the same data the compose stack imports).
#   tools/test-db.sh [extra cargo test args]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# Cargo is started from the repository root here, so the build directory of src/.cargo/config.toml is set explicitly.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/build}"
NAME="hyunasf-test-mariadb"
PORT="${HYUNASF_TEST_DB_PORT:-13306}"

cleanup() { docker rm -f "$NAME" >/dev/null 2>&1 || true; }
trap cleanup EXIT
cleanup

docker run -d --name "$NAME" -p "127.0.0.1:$PORT:3306" \
  -e MARIADB_ROOT_PASSWORD=test -e MARIADB_USER=mt2 -e MARIADB_PASSWORD=mt2 \
  -v "$ROOT/tools/docker/mariadb/init:/docker-entrypoint-initdb.d:ro" \
  -v "$ROOT/src/db/scripts/mariadb/log:/hyn_log:ro" mariadb:10.6 >/dev/null

# The image first runs a temporary server for the init scripts; wait for the real one with the seed data.
for _ in $(seq 1 90); do
  if docker exec "$NAME" mariadb -h127.0.0.1 -umt2 -pmt2 -e 'SELECT 1 FROM srv1_player.player_index LIMIT 1' >/dev/null 2>&1; then
    break
  fi
  sleep 1
done

# One test binary per file of tests/database (named database_<file>).
targets=()
for file in "$ROOT"/tests/database/*.rs; do
  targets+=(--test "database_$(basename "$file" .rs)")
done
HYUNASF_TEST_DB_PORT="$PORT" cargo test --manifest-path "$ROOT/src/Cargo.toml" -p hyunasf-tests "${targets[@]}" -- --include-ignored "$@"
