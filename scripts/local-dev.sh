#!/bin/sh
# Local full-stack development launcher using a loopback-only mock WorkOS server
# and an isolated private PostgreSQL cluster under .local-dev/.
#
# Optional environment variables:
#   MOCK_WORKOS_AUTO_USER  Set to a WorkOS user ID (e.g. user_local_alice) for zero-click auto-login
#   MOCK_WORKOS_USERS      Comma-separated preset user IDs for the account picker
#   MOCK_WORKOS_PORT       Mock WorkOS port (default: 4100)
#   WONDERWILDS_PORT       API port (default: 3001)
#   WONDERWILDS_VITE_PORT  Vite port (default: 5173)
#   WONDERWILDS_PG_BIN     Override PostgreSQL binary directory
#   WONDERWILDS_SKIP_BUILD Set to 1 to skip `cargo build -p wonderwilds-api`
set -eu
umask 077

task_api_port=${WONDERWILDS_PORT:-3001}
task_workos_port=${MOCK_WORKOS_PORT:-4100}
task_vite_port=${WONDERWILDS_VITE_PORT:-5173}

python3 - "$task_api_port" "$task_workos_port" "$task_vite_port" <<'CHECK_PORTS'
import socket, sys
for raw in sys.argv[1:]:
    port = int(raw)
    with socket.socket() as probe:
        probe.settimeout(0.5)
        if probe.connect_ex(('127.0.0.1', port)) == 0:
            raise SystemExit(f'Port {port} is busy. Stop the existing server or override the port env var.')
CHECK_PORTS

task_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$task_root"
task_dir="$task_root/.local-dev"

if [ -z "${WONDERWILDS_PG_BIN:-}" ]; then
  for task_candidate in \
    /usr/lib/postgresql/17/bin \
    /opt/homebrew/opt/postgresql@17/bin \
    /usr/local/opt/postgresql@17/bin \
    /workspace/setup-tools/postgres/usr/lib/postgresql/17/bin; do
    if [ -x "$task_candidate/initdb" ]; then
      WONDERWILDS_PG_BIN=$task_candidate
      break
    fi
  done
fi
if [ -z "${WONDERWILDS_PG_BIN:-}" ] && command -v pg_config >/dev/null 2>&1; then
  WONDERWILDS_PG_BIN=$(pg_config --bindir)
fi
if [ -z "${WONDERWILDS_PG_BIN:-}" ] || [ ! -x "$WONDERWILDS_PG_BIN/initdb" ]; then
  echo 'Install PostgreSQL 17 or set WONDERWILDS_PG_BIN to its bin directory.' >&2
  exit 1
fi
export WONDERWILDS_PG_BIN
task_bin=$WONDERWILDS_PG_BIN

task_workos=''
task_api=''
task_vite=''
task_pg_started=0
task_socket=''
cleanup() {
  kill "$task_vite" "$task_api" "$task_workos" 2>/dev/null || true
  wait "$task_vite" "$task_api" "$task_workos" 2>/dev/null || true
  if [ "$task_pg_started" = '1' ]; then
    "$task_bin/pg_ctl" -D "$task_dir/data" -m fast -w stop >/dev/null 2>&1 || true
  fi
  if [ -n "$task_socket" ] && [ -d "$task_socket" ]; then
    rmdir "$task_socket" 2>/dev/null || rm -rf "$task_socket"
  fi
}
trap cleanup EXIT
trap 'exit 0' INT TERM

mkdir -p "$task_dir"
chmod 700 "$task_dir"
if [ ! -f "$task_dir/data/PG_VERSION" ]; then
  "$task_bin/initdb" -D "$task_dir/data" --auth-local=trust --auth-host=reject --encoding=UTF8 --no-locale >/dev/null
fi
if "$task_bin/pg_ctl" -D "$task_dir/data" status >/dev/null 2>&1; then
  echo "An existing PostgreSQL server is already running for $task_dir/data. Stop it before starting local-dev.sh." >&2
  exit 1
fi
# Short /tmp socket path avoids OS Unix-socket length limits in deeply nested checkouts.
task_socket=$(mktemp -d /tmp/ww-dev-sock.XXXXXX)
chmod 700 "$task_socket"
"$task_bin/pg_ctl" -D "$task_dir/data" -l "$task_dir/postgres.log" -o "-k '$task_socket' -h '' -p 55433" -w start >/dev/null
task_pg_started=1

task_admin_db="host='$task_socket' port=55433 dbname=wonderwilds_local"
if [ "$("$task_bin/psql" -h "$task_socket" -p 55433 -d postgres -Atqc "SELECT count(*) FROM pg_database WHERE datname='wonderwilds_local'")" = 0 ]; then
  "$task_bin/createdb" -h "$task_socket" -p 55433 wonderwilds_local
fi

WONDERWILDS_DATABASE_URL=$task_admin_db sh scripts/migrate-postgres.sh > "$task_dir/migrations.log"
"$task_bin/psql" --dbname="$task_admin_db" -X -q -v ON_ERROR_STOP=1 <<'SQL'
DO $$ BEGIN
  IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'ww_demo_runtime') THEN
    CREATE ROLE ww_demo_runtime LOGIN NOSUPERUSER NOBYPASSRLS;
  END IF;
END $$;
GRANT USAGE ON SCHEMA wonderwilds TO ww_demo_runtime;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA wonderwilds TO ww_demo_runtime;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA wonderwilds TO ww_demo_runtime;
SQL

if [ "${WONDERWILDS_SKIP_BUILD:-0}" != '1' ]; then
  cargo build -p wonderwilds-api --locked
fi

task_client_id=${WORKOS_CLIENT_ID:-client_local_dev}
task_api_key=${WORKOS_API_KEY:-sk_local_dev}
task_origin="http://127.0.0.1:$task_vite_port"

WORKOS_CLIENT_ID="$task_client_id" \
WORKOS_API_KEY="$task_api_key" \
python3 scripts/mock-workos.py \
  --host 127.0.0.1 \
  --port "$task_workos_port" \
  > "$task_dir/mock-workos.log" 2>&1 &
task_workos=$!

task_attempt=0
until curl -fsS "http://127.0.0.1:$task_workos_port/healthz" >/dev/null 2>&1; do
  task_attempt=$((task_attempt + 1))
  if [ "$task_attempt" -ge 30 ] || ! kill -0 "$task_workos" 2>/dev/null; then
    cat "$task_dir/mock-workos.log" >&2
    exit 1
  fi
  sleep 0.2
done

WONDERWILDS_DATABASE_URL="$task_admin_db user=ww_demo_runtime" \
WONDERWILDS_ORIGIN="$task_origin" \
WONDERWILDS_PORT="$task_api_port" \
WORKOS_API_BASE="http://127.0.0.1:$task_workos_port" \
WORKOS_CLIENT_ID="$task_client_id" \
WORKOS_API_KEY="$task_api_key" \
WORKOS_REDIRECT_URI="$task_origin/api/v1/auth/callback" \
WONDERWILDS_MISSION_LOG="${WONDERWILDS_MISSION_LOG:-$task_dir/missions.jsonl}" \
  ./target/debug/wonderwilds-api > "$task_dir/api.log" 2>&1 &
task_api=$!

task_attempt=0
until curl -fsS "http://127.0.0.1:$task_api_port/readyz" >/dev/null 2>&1; do
  task_attempt=$((task_attempt + 1))
  if [ "$task_attempt" -ge 50 ] || ! kill -0 "$task_api" 2>/dev/null; then
    cat "$task_dir/api.log" >&2
    exit 1
  fi
  sleep 0.2
done

WONDERWILDS_API_PORT="$task_api_port" \
  node frontend/node_modules/vite/bin/vite.js frontend --host 127.0.0.1 --port "$task_vite_port" --strictPort &
task_vite=$!

echo "Wonderwilds local dev: $task_origin/"
echo "Mock WorkOS AuthKit:   http://127.0.0.1:$task_workos_port (set MOCK_WORKOS_AUTO_USER=<id> for zero-click login)"
wait "$task_vite"
