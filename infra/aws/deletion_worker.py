"""Process pending wonderwilds.deletion_outbox rows and delete exported S3 objects."""

import json
import logging
import os
import time

LOGGER = logging.getLogger("wonderwilds.deletion_worker")
LOGGER.setLevel(logging.INFO)

EXPECTED_DB_USER = "ww_deletion_worker"
DEFAULT_BATCH_SIZE = 100
MAX_BATCH_SIZE = 1000
DEFAULT_TIME_BUDGET_SECONDS = 120
DEFAULT_MIN_REMAINING_MS = 15_000
DEFAULT_SSL_ROOT_CERT = "/etc/ssl/certs/rds-global-bundle.pem"


def parse_batch_size(raw_value):
    if raw_value is None or raw_value == "":
        return DEFAULT_BATCH_SIZE
    value = int(raw_value)
    if value < 1 or value > MAX_BATCH_SIZE:
        raise ValueError(f"BATCH_SIZE must be between 1 and {MAX_BATCH_SIZE}")
    return value


def parse_time_budget_seconds(raw_value):
    if raw_value is None or raw_value == "":
        return DEFAULT_TIME_BUDGET_SECONDS
    value = int(raw_value)
    if value < 1:
        raise ValueError("TIME_BUDGET_SECONDS must be at least 1")
    return value


class _DeadlineContext:
    def __init__(self, budget_seconds, *, clock=time.monotonic):
        self._clock = clock
        self._deadline = clock() + budget_seconds

    def get_remaining_time_in_millis(self):
        return max(0, int((self._deadline - self._clock()) * 1000))


def validate_db_secret(secret):
    if not isinstance(secret, dict):
        raise ValueError("Database secret must be a JSON object")
    if secret.get("engine") != "postgres":
        raise ValueError("Database secret engine must be postgres")
    if secret.get("username") != EXPECTED_DB_USER:
        raise ValueError("Database secret username must be ww_deletion_worker")
    for field in ("host", "dbname", "password"):
        value = secret.get(field)
        if not isinstance(value, str) or not value:
            raise ValueError(f"Database secret missing required field: {field}")
    port = secret.get("port")
    if not isinstance(port, int) or isinstance(port, bool) or not (1 <= port <= 65535):
        raise ValueError("Database secret port must be a valid TCP port")
    return secret


def load_db_secret(secrets_client, secret_arn):
    response = secrets_client.get_secret_value(SecretId=secret_arn)
    secret_string = response.get("SecretString")
    if not secret_string:
        raise ValueError("Database secret has no SecretString payload")
    return validate_db_secret(json.loads(secret_string))


def load_db_secret_from_ssm(ssm_client, parameter_name):
    response = ssm_client.get_parameter(Name=parameter_name, WithDecryption=True)
    parameter = response.get("Parameter") or {}
    secret_string = parameter.get("Value")
    if not secret_string:
        raise ValueError("Database SSM parameter has no Value payload")
    return validate_db_secret(json.loads(secret_string))


def _s3_error_code(exc):
    response = getattr(exc, "response", None)
    if isinstance(response, dict):
        error = response.get("Error")
        if isinstance(error, dict) and error.get("Code"):
            return str(error["Code"])
    return type(exc).__name__


def process_outbox(
    conn,
    s3_client,
    bucket,
    *,
    batch_size=DEFAULT_BATCH_SIZE,
    remaining_ms=None,
    min_remaining_ms=DEFAULT_MIN_REMAINING_MS,
):
    """Drain up to batch_size pending deletion_outbox rows.

    Each job runs in its own short transaction with FOR UPDATE SKIP LOCKED.
    Only after S3 confirms DeleteObject is completed_at recorded. Failed jobs
    are rolled back so they remain pending for the next scheduled run and are
    not retried in a loop during the same invocation.
    """
    if not isinstance(bucket, str) or not bucket:
        raise ValueError("EXPORTS_BUCKET must be a non-empty bucket name")
    if batch_size < 1 or batch_size > MAX_BATCH_SIZE:
        raise ValueError(f"batch_size must be between 1 and {MAX_BATCH_SIZE}")

    completed = 0
    failed = 0
    stopped_for_time_budget = False
    attempted_ids = []

    for _ in range(batch_size):
        if remaining_ms is not None and remaining_ms() < min_remaining_ms:
            stopped_for_time_budget = True
            break

        with conn.cursor() as cur:
            cur.execute(
                """
                SELECT id, object_key
                FROM wonderwilds.deletion_outbox
                WHERE completed_at IS NULL
                  AND NOT (id = ANY(%s::uuid[]))
                ORDER BY id
                LIMIT 1
                FOR UPDATE SKIP LOCKED
                """,
                (attempted_ids,),
            )
            row = cur.fetchone()
            if row is None:
                conn.rollback()
                break

            job_id, object_key = str(row[0]), row[1]
            attempted_ids.append(job_id)

            if not isinstance(object_key, str) or not object_key.strip():
                conn.rollback()
                failed += 1
                LOGGER.warning("Skipping invalid empty object_key for deletion job %s", job_id)
                continue

            try:
                s3_client.delete_object(Bucket=bucket, Key=object_key)
            except Exception as exc:  # noqa: BLE001 - leave row pending on any S3 failure
                conn.rollback()
                failed += 1
                LOGGER.warning(
                    "S3 delete failed for deletion job %s (%s); leaving pending",
                    job_id,
                    _s3_error_code(exc),
                )
                continue

            cur.execute(
                """
                UPDATE wonderwilds.deletion_outbox
                SET completed_at = now()
                WHERE id = %s::uuid
                  AND completed_at IS NULL
                """,
                (job_id,),
            )
        conn.commit()
        completed += 1

    return {
        "completed": completed,
        "failed": failed,
        "stopped_for_time_budget": stopped_for_time_budget,
    }


def handler(event, context):
    del event
    import boto3
    import psycopg

    ssm_parameter = os.environ.get("DELETION_DB_SSM_PARAMETER")
    secret_arn = os.environ.get("DELETION_DB_SECRET_ARN")
    if bool(ssm_parameter) == bool(secret_arn):
        raise ValueError("Set exactly one of DELETION_DB_SSM_PARAMETER or DELETION_DB_SECRET_ARN")

    bucket = os.environ["EXPORTS_BUCKET"]
    batch_size = parse_batch_size(os.environ.get("BATCH_SIZE"))
    ssl_root_cert = os.environ.get("PGSSLROOTCERT", DEFAULT_SSL_ROOT_CERT)

    s3_client = boto3.client("s3")
    if ssm_parameter:
        ssm_client = boto3.client("ssm")
        secret = load_db_secret_from_ssm(ssm_client, ssm_parameter)
    else:
        secrets_client = boto3.client("secretsmanager")
        secret = load_db_secret(secrets_client, secret_arn)

    remaining_ms = getattr(context, "get_remaining_time_in_millis", None)
    with psycopg.connect(
        host=secret["host"],
        port=secret["port"],
        dbname=secret["dbname"],
        user=secret["username"],
        password=secret["password"],
        sslmode="verify-full",
        sslrootcert=ssl_root_cert,
        connect_timeout=60,
        autocommit=False,
    ) as conn:
        result = process_outbox(
            conn,
            s3_client,
            bucket,
            batch_size=batch_size,
            remaining_ms=remaining_ms,
        )

    LOGGER.info("Deletion outbox run finished: %s", json.dumps(result, sort_keys=True))
    return result


def main():
    logging.basicConfig(level=logging.INFO)
    budget_seconds = parse_time_budget_seconds(os.environ.get("TIME_BUDGET_SECONDS"))
    handler({}, _DeadlineContext(budget_seconds))


if __name__ == "__main__":
    main()
