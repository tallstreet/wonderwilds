#!/bin/sh
set -eu

if [ -z "${WONDERWILDS_DATABASE_URL:-}" ] && [ -n "${DATABASE_URL:-}" ]; then
  case "$DATABASE_URL" in
    *sslmode=*)
      WONDERWILDS_DATABASE_URL="$DATABASE_URL"
      ;;
    *\?*)
      WONDERWILDS_DATABASE_URL="${DATABASE_URL}&sslmode=require"
      ;;
    *)
      WONDERWILDS_DATABASE_URL="${DATABASE_URL}?sslmode=require"
      ;;
  esac
  export WONDERWILDS_DATABASE_URL
fi

if [ -z "${WONDERWILDS_DATABASE_URL:-}" ]; then
  echo "DATABASE_URL (or WONDERWILDS_DATABASE_URL) must be set to run migrations" >&2
  exit 1
fi

export WONDERWILDS_PG_BIN="/usr/bin"
export PGCONNECT_TIMEOUT="${PGCONNECT_TIMEOUT:-15}"
exec sh /app/scripts/migrate-postgres.sh
