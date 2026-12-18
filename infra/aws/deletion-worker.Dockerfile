FROM python:3.13-slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && curl -fsSL https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem \
        -o /etc/ssl/certs/rds-global-bundle.pem \
    && apt-get purge -y curl \
    && apt-get autoremove -y \
    && rm -rf /var/lib/apt/lists/* \
    && pip install --no-cache-dir "boto3>=1.35,<2" "psycopg[binary]==3.2.6"

WORKDIR /app
COPY infra/aws/deletion_worker.py /app/deletion_worker.py
RUN useradd --system --no-create-home --uid 10001 worker
USER worker
ENTRYPOINT ["python3", "/app/deletion_worker.py"]
