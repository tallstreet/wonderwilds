#!/bin/sh
set -eu

PORT="${PORT:-8080}"
case "$PORT" in
  ''|*[!0-9]*)
    echo "Invalid PORT: $PORT" >&2
    exit 1
    ;;
esac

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

export WONDERWILDS_BIND_ADDR="127.0.0.1"
export WONDERWILDS_PORT="3001"

mkdir -p /tmp/nginx_client_body /tmp/nginx_proxy /tmp/nginx_fastcgi /tmp/nginx_uwsgi /tmp/nginx_scgi
sed "s/\${PORT}/${PORT}/g" /app/nginx.conf.template > /tmp/nginx.conf

/usr/local/bin/wonderwilds-api &
API_PID=$!

# Wait until the Rust API is listening before opening the public nginx port.
READY=0
for _ in $(seq 1 60); do
  if ! kill -0 "$API_PID" 2>/dev/null; then
    echo "wonderwilds-api exited during startup" >&2
    wait "$API_PID" || true
    exit 1
  fi
  if curl -fsS http://127.0.0.1:3001/healthz >/dev/null 2>&1; then
    READY=1
    break
  fi
  sleep 0.25
done

if [ "$READY" -ne 1 ]; then
  echo "Timed out waiting for wonderwilds-api /healthz" >&2
  kill "$API_PID" 2>/dev/null || true
  exit 1
fi

nginx -c /tmp/nginx.conf -g 'daemon off;' &
NGINX_PID=$!

shutdown() {
  kill "$NGINX_PID" "$API_PID" 2>/dev/null || true
  wait "$NGINX_PID" 2>/dev/null || true
  wait "$API_PID" 2>/dev/null || true
}

trap 'shutdown; exit 0' TERM INT

while kill -0 "$API_PID" 2>/dev/null && kill -0 "$NGINX_PID" 2>/dev/null; do
  sleep 1
done

shutdown
exit 1
