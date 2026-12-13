FROM postgres:17-bookworm

RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl python3 \
 && curl -fsSL https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem -o /etc/ssl/certs/rds-global-bundle.pem \
 && apt-get purge -y curl \
 && apt-get autoremove -y \
 && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY scripts/migrate-postgres.sh scripts/migrate-postgres.sh
COPY backend/migrations backend/migrations
COPY infra/aws/migrate.py infra/aws/runtime-grants.sql infra/aws/
USER postgres
ENTRYPOINT ["python3", "/app/infra/aws/migrate.py"]
