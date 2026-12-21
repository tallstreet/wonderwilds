"""Initialize the cloud runtime role and run the existing migration runner."""

import json
import os
from pathlib import Path
import shutil
import subprocess

DEPLOYMENT_DIR = Path(__file__).resolve().parent
REPOSITORY_DIR = DEPLOYMENT_DIR.parents[1]


def connection_env(secret, host, database):
    """Keep credentials in child process environments and out of arguments."""
    return {
        **os.environ,
        "PGHOST": host,
        "PGPORT": "5432",
        "PGDATABASE": database,
        "PGUSER": secret["username"],
        "PGPASSWORD": secret["password"],
        "PGSSLMODE": "verify-full",
        "PGSSLROOTCERT": "/etc/ssl/certs/rds-global-bundle.pem",
        "PGCONNECT_TIMEOUT": "60",
    }


def create_database(admin_env, database, psql):
    # CREATE DATABASE must run outside a transaction. Use a session lock
    # in the maintenance database so concurrent first releases can retry safely.
    subprocess.run(
        [psql, "-X", "-v", "ON_ERROR_STOP=1", "-v", f"app_db={database}"],
        input=r"""
SELECT pg_advisory_lock(812743092);
SELECT format('CREATE DATABASE %I', :'app_db')
WHERE NOT EXISTS (SELECT 1 FROM pg_database WHERE datname = :'app_db')
\gexec
SELECT pg_advisory_unlock(812743092);
""",
        text=True,
        env={**admin_env, "PGDATABASE": "postgres"},
        check=True,
    )


RESTRICTED_ROLES = ("ww_demo_runtime", "ww_deletion_worker")


def ensure_restricted_role(admin_env, role_name, password, psql):
    if role_name not in RESTRICTED_ROLES:
        raise ValueError(f"Unsupported restricted role: {role_name}")
    # psql interpolates the setting as a quoted SQL literal.
    subprocess.run(
        [psql, "-X", "-v", "ON_ERROR_STOP=1", "-v", f"role_name={role_name}"],
        input=r"""
BEGIN;
SELECT pg_advisory_xact_lock(812743091);
SELECT format('CREATE ROLE %I LOGIN', :'role_name')
WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = :'role_name')
\gexec
SELECT format(
    'DO $$ BEGIN IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = %L AND (rolsuper OR rolbypassrls OR rolcreaterole OR rolcreatedb OR rolreplication)) THEN RAISE EXCEPTION ''Restricted role %% has unexpected privileges'', %L; END IF; END $$;',
    :'role_name',
    :'role_name'
)
\gexec
\getenv role_password WW_ROLE_PASSWORD
ALTER ROLE :"role_name" LOGIN PASSWORD :'role_password';
COMMIT;
""",
        text=True,
        env={**admin_env, "WW_ROLE_PASSWORD": password},
        check=True,
    )


def initialise(admin_env, runtime_password, deletion_worker_password, psql, runner):
    ensure_restricted_role(admin_env, "ww_demo_runtime", runtime_password, psql)
    ensure_restricted_role(admin_env, "ww_deletion_worker", deletion_worker_password, psql)
    subprocess.run(
        ["sh", str(runner)],
        env={
            **admin_env,
            "WONDERWILDS_PG_BIN": str(Path(psql).parent),
            "WONDERWILDS_DATABASE_URL": f"dbname={admin_env['PGDATABASE']}",
        },
        check=True,
    )
    subprocess.run(
        [psql, "-X", "-v", "ON_ERROR_STOP=1", "-f", str(DEPLOYMENT_DIR / "runtime-grants.sql")],
        env=admin_env,
        check=True,
    )


def verify_secret(secret, host, database, expected_user, label):
    expected = ("postgres", host, 5432, database, expected_user)
    if tuple(secret[key] for key in ("engine", "host", "port", "dbname", "username")) != expected:
        raise SystemExit(f"{label} secret does not match this Aurora cluster")


def main():
    admin = json.loads(os.environ.pop("DB_MASTER"))
    runtime = json.loads(os.environ.pop("DB_RUNTIME"))
    deletion_worker = json.loads(os.environ.pop("DB_DELETION_WORKER"))
    host, database = os.environ["DB_HOST"], os.environ["DB_NAME"]
    verify_secret(runtime, host, database, "ww_demo_runtime", "Runtime")
    verify_secret(deletion_worker, host, database, "ww_deletion_worker", "Deletion worker")
    psql = shutil.which("psql")
    if psql is None:
        raise SystemExit("psql is required in the migration image")
    admin_env = connection_env(admin, host, database)
    if os.environ.get("DB_CREATE_IF_MISSING") == "true":
        create_database(admin_env, database, psql)

    initialise(
        admin_env,
        runtime["password"],
        deletion_worker["password"],
        psql,
        REPOSITORY_DIR / "scripts/migrate-postgres.sh",
    )
    for role_secret in (runtime, deletion_worker):
        subprocess.run(
            [psql, "-X", "-v", "ON_ERROR_STOP=1", "-c",
             "SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()"],
            env=connection_env(role_secret, host, database),
            check=True,
        )


if __name__ == "__main__":
    main()
