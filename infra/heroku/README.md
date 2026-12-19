# Wonderwilds on Heroku (Terraform)

This directory provisions and deploys Wonderwilds on **Heroku** (alongside the existing AWS target in `infra/aws/`).

## What Terraform provisions

- **`heroku_app.main`** — Container-stack app (`stack = "container"`) in `us` or `eu` with optional Heroku ACM (free Let's Encrypt TLS for custom domains).
- **`heroku_addon.postgres`** — Managed Heroku Postgres database (defaults to `heroku-postgresql:essential-0`; Heroku automatically sets and rotates `DATABASE_URL`).
- **`heroku_app_config_association.main`** — Sets `WONDERWILDS_ORIGIN`, `WONDERWILDS_PG_CA_CERT`, and optional WorkOS AuthKit config vars (`WORKOS_CLIENT_ID`, `WORKOS_API_KEY`, `WORKOS_REDIRECT_URI`).
- **`heroku_domain.custom`** (optional) — Custom hostname with CNAME/ALIAS target output.
- **`heroku_formation.web`** (optional, enabled via `manage_formation = true` after the first container release) — Web dyno size and count.

## How the Heroku container runs

Because Heroku routes all HTTPS traffic to a single `web` process on `$PORT`, `infra/heroku/Dockerfile` bundles:
1. **`web` target:** `nginx-light` listening on `$PORT` (serving the built Vite frontend from `/app/web`, enforcing HTTPS redirects, and reverse-proxying `/api/*`, WebSocket `/api/v1/club/presence`, `/healthz`, and `/readyz` to `wonderwilds-api` on `127.0.0.1:3001`).
2. **`release` target:** Runs `scripts/migrate-postgres.sh` against Heroku's `DATABASE_URL` during Heroku's release phase before the new `web` dyno receives traffic.

## Prerequisites

- [Terraform](https://developer.hashicorp.com/terraform/install) `>= 1.8.0`
- [Heroku CLI](https://devcenter.heroku.com/articles/heroku-cli) (`heroku login`)
- Docker with `buildx` (builds `linux/amd64` images required by Heroku Container Registry)

## Quick start

1. **Authenticate Terraform with Heroku:**
   ```sh
   heroku login
   export HEROKU_EMAIL="you@example.com"
   export HEROKU_API_KEY="$(heroku auth:token)"
   ```

2. **Configure variables:**
   ```sh
   cp infra/heroku/example.tfvars.example infra/heroku/terraform.tfvars
   # Edit infra/heroku/terraform.tfvars (choose a unique app_name, optional custom_domain, WorkOS client ID)
   ```
   If enabling WorkOS, pass the API key via environment variable rather than storing it in `terraform.tfvars`:
   ```sh
   export TF_VAR_workos_api_key="sk_..."
   ```

3. **Provision the Heroku app and Postgres database:**
   ```sh
   terraform -chdir=infra/heroku init
   terraform -chdir=infra/heroku plan
   terraform -chdir=infra/heroku apply
   ```

4. **Build, push, migrate, and release the app:**
   ```sh
   bash infra/heroku/release.sh
   ```

5. **(Optional) Manage dyno sizing in Terraform:**
   Once the first release succeeds, set `manage_formation = true` in `infra/heroku/terraform.tfvars` and re-run `terraform -chdir=infra/heroku apply` to manage `dyno_size` and `dyno_quantity` via Terraform.

6. **(Optional) Custom domain & WorkOS:**
   - Point your DNS CNAME/ALIAS record for `custom_domain` at `terraform -chdir=infra/heroku output -raw custom_domain_cname_target`.
   - If using WorkOS, register `terraform -chdir=infra/heroku output -raw workos_redirect_uri` as an allowed redirect URI in the WorkOS dashboard.

## Notes on Heroku Postgres TLS

`wonderwilds-api` requires verified TLS (`sslmode=require` with rustls certificate verification) on TCP PostgreSQL connections. `infra/heroku/Dockerfile` bundles `/etc/ssl/certs/rds-global-bundle.pem` and Terraform sets `WONDERWILDS_PG_CA_CERT=/etc/ssl/certs/rds-global-bundle.pem` by default. If your Heroku Postgres plan uses a certificate signed by a public WebPKI CA instead, set `pg_ca_cert_path = null` in `terraform.tfvars`.

## Typical monthly cost

| Resource | Default plan | Approx. cost / mo |
| --- | --- | --- |
| Web dyno | `basic` (always-on, ACM TLS included) | $7 |
| Heroku Postgres | `heroku-postgresql:essential-0` | $5 |
| **Total** | | **~$12 / mo** |
