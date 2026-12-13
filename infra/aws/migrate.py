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
        "PGCONNECT_TIMEOUT": "10",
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


def initialise(admin_env, password, psql, runner):
    # psql interpolates the setting as a quoted SQL literal.
    subprocess.run(
        [psql, "-X", "-v", "ON_ERROR_STOP=1"],
        input=r"""
BEGIN;
SELECT pg_advisory_xact_lock(812743091);
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ww_demo_runtime') THEN
        CREATE ROLE ww_demo_runtime LOGIN;
    END IF;
    IF EXISTS (
        SELECT 1 FROM pg_roles
        WHERE rolname = 'ww_demo_runtime'
          AND (rolsuper OR rolbypassrls OR rolcreaterole OR rolcreatedb OR rolreplication)
    ) THEN
        RAISE EXCEPTION 'Runtime role has unexpected privileges';
    END IF;
END
$$;
\getenv runtime_password WW_RUNTIME_PASSWORD
ALTER ROLE ww_demo_runtime LOGIN PASSWORD :'runtime_password';
COMMIT;
""",
        text=True,
        env={**admin_env, "WW_RUNTIME_PASSWORD": password},
        check=True,
    )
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


def main():
    admin = json.loads(os.environ.pop("DB_MASTER"))
    runtime = json.loads(os.environ.pop("DB_RUNTIME"))
    host, database = os.environ["DB_HOST"], os.environ["DB_NAME"]
    expected = ("postgres", host, 5432, database, "ww_demo_runtime")
    if tuple(runtime[key] for key in ("engine", "host", "port", "dbname", "username")) != expected:
        raise SystemExit("Runtime secret does not match this Aurora cluster")
    psql = shutil.which("psql")
    if psql is None:
        raise SystemExit("psql is required in the migration image")
    admin_env = connection_env(admin, host, database)
    if os.environ.get("DB_CREATE_IF_MISSING") == "true":
        create_database(admin_env, database, psql)

    initialise(
        admin_env,
        runtime["password"],
        psql,
        REPOSITORY_DIR / "scripts/migrate-postgres.sh",
    )
    subprocess.run(
        [psql, "-X", "-v", "ON_ERROR_STOP=1", "-c",
         "SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()"],
        env=connection_env(runtime, host, database),
        check=True,
    )


if __name__ == "__main__":
    main()
