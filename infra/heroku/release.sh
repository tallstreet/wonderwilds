#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TF_DIR="${ROOT_DIR}/infra/heroku"

require_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "Missing required command: $1" >&2
    exit 1
  fi
}

require_cmd docker
require_cmd heroku
require_cmd curl

if [ -n "${HEROKU_APP:-}" ]; then
  APP_NAME="${HEROKU_APP}"
  ORIGIN="${WONDERWILDS_ORIGIN:-https://${APP_NAME}.herokuapp.com}"
else
  require_cmd terraform
  if ! APP_NAME="$(terraform -chdir="${TF_DIR}" output -raw app_name 2>/dev/null)" || [ -z "${APP_NAME}" ]; then
    echo "Could not read app_name from Terraform state in ${TF_DIR}." >&2
    echo "Run 'terraform -chdir=infra/heroku apply' first, or set HEROKU_APP=<app-name>." >&2
    exit 1
  fi
  ORIGIN="$(terraform -chdir="${TF_DIR}" output -raw origin)"
fi

WEB_IMAGE="registry.heroku.com/${APP_NAME}/web"
RELEASE_IMAGE="registry.heroku.com/${APP_NAME}/release"

echo "Logging into Heroku Container Registry..."
heroku container:login

echo "Building linux/amd64 Heroku images for ${APP_NAME}..."
docker buildx build \
  --platform linux/amd64 \
  --target web \
  --load \
  -f "${TF_DIR}/Dockerfile" \
  -t "${WEB_IMAGE}" \
  "${ROOT_DIR}"

docker buildx build \
  --platform linux/amd64 \
  --target release \
  --load \
  -f "${TF_DIR}/Dockerfile" \
  -t "${RELEASE_IMAGE}" \
  "${ROOT_DIR}"

echo "Pushing release and web images to registry.heroku.com..."
docker push "${RELEASE_IMAGE}"
docker push "${WEB_IMAGE}"

echo "Releasing to Heroku (runs database migrations in the release phase before routing traffic)..."
heroku container:release release web -a "${APP_NAME}"

echo "Verifying ${ORIGIN}/healthz and ${ORIGIN}/readyz..."
curl -fsS "${ORIGIN}/healthz" >/dev/null
curl -fsS "${ORIGIN}/readyz" >/dev/null
echo "Deploy complete: ${ORIGIN}"
