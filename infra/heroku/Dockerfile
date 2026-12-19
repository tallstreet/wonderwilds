# syntax=docker/dockerfile:1.7

FROM node:24-bookworm-slim AS frontend-builder
WORKDIR /app

COPY contracts/generated ./contracts/generated
COPY frontend/package.json frontend/package-lock.json ./frontend/
RUN cd frontend && npm ci
COPY frontend ./frontend
RUN cd frontend && npm run build

FROM rust:1.99-bookworm AS api-builder
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY contracts ./contracts
COPY backend ./backend
COPY content ./content

RUN cargo build --release -p wonderwilds-api --locked

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates \
      curl \
      nginx-light \
      postgresql-client \
      python3 \
    && curl -fsSL https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem \
         -o /etc/ssl/certs/rds-global-bundle.pem \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --home-dir /app --uid 10001 wonderwilds

WORKDIR /app
COPY --from=api-builder /app/target/release/wonderwilds-api /usr/local/bin/wonderwilds-api
COPY --from=frontend-builder /app/frontend/dist /app/web
COPY backend/migrations /app/backend/migrations
COPY scripts/migrate-postgres.sh /app/scripts/migrate-postgres.sh
COPY infra/heroku/nginx.conf.template /app/nginx.conf.template
COPY infra/heroku/entrypoint.sh /app/entrypoint.sh
COPY infra/heroku/release-migrate.sh /app/release-migrate.sh

RUN chmod +x /app/entrypoint.sh /app/release-migrate.sh /app/scripts/migrate-postgres.sh \
    && mkdir -p /var/log/nginx /var/lib/nginx \
    && chmod -R a+rwX /var/log/nginx /var/lib/nginx /tmp

USER wonderwilds

FROM runtime AS web
CMD ["/app/entrypoint.sh"]

FROM runtime AS release
CMD ["/app/release-migrate.sh"]
