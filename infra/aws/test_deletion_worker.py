"""Unit tests for the deletion-outbox Fargate worker and migration role helpers."""

import json
import unittest
from unittest import mock

import deletion_worker
import migrate


class FakeCursor:
    def __init__(self, conn):
        self.conn = conn
        self._fetchone_result = None

    def __enter__(self):
        return self

    def __exit__(self, exc_type, exc, tb):
        return False

    def execute(self, sql, params=None):
        normalized = " ".join(sql.split())
        if normalized.startswith("SELECT id, object_key FROM wonderwilds.deletion_outbox"):
            attempted = set(params[0])
            pending = [
                row
                for row in sorted(self.conn.rows.values(), key=lambda r: r["id"])
                if row["completed_at"] is None
                and row["id"] not in attempted
                and row["id"] not in self.conn.locked_by_other
            ]
            if pending:
                chosen = pending[0]
                self.conn.events.append(("select", chosen["id"]))
                self._fetchone_result = (chosen["id"], chosen["object_key"])
            else:
                self._fetchone_result = None
        elif normalized.startswith("UPDATE wonderwilds.deletion_outbox SET completed_at = now()"):
            job_id = params[0]
            self.conn.pending_updates.append(job_id)
            self.conn.events.append(("update", job_id))
        else:
            raise AssertionError(f"Unexpected SQL: {normalized}")

    def fetchone(self):
        return self._fetchone_result


class FakeConnection:
    def __init__(self, rows, locked_by_other=()):
        self.rows = {row["id"]: dict(row) for row in rows}
        self.locked_by_other = set(locked_by_other)
        self.pending_updates = []
        self.events = []

    def cursor(self):
        return FakeCursor(self)

    def commit(self):
        for job_id in self.pending_updates:
            self.rows[job_id]["completed_at"] = "2026-12-13T00:00:00Z"
        self.pending_updates.clear()
        self.events.append(("commit", None))

    def rollback(self):
        self.pending_updates.clear()
        self.events.append(("rollback", None))


class FakeS3Client:
    def __init__(self, failing_keys=None, events=None):
        self.failing_keys = dict(failing_keys or {})
        self.deleted = []
        self.events = events if events is not None else []

    def delete_object(self, *, Bucket, Key):
        self.events.append(("s3_delete", Bucket, Key))
        if Key in self.failing_keys:
            raise self.failing_keys[Key]
        self.deleted.append((Bucket, Key))
        return {"ResponseMetadata": {"HTTPStatusCode": 204}}


class DeletionWorkerTests(unittest.TestCase):
    def test_deletes_s3_object_before_marking_row_completed(self):
        conn = FakeConnection(
            [
                {"id": "00000000-0000-0000-0000-000000000001", "object_key": "exports/p1.json", "completed_at": None},
                {"id": "00000000-0000-0000-0000-000000000002", "object_key": "exports/done.json", "completed_at": "2026-12-12T00:00:00Z"},
                {"id": "00000000-0000-0000-0000-000000000003", "object_key": "exports/p3.json", "completed_at": None},
            ]
        )
        s3 = FakeS3Client(events=conn.events)

        result = deletion_worker.process_outbox(conn, s3, "wonderwilds-exports")

        self.assertEqual(
            result,
            {"completed": 2, "failed": 0, "stopped_for_time_budget": False},
        )
        self.assertEqual(
            s3.deleted,
            [
                ("wonderwilds-exports", "exports/p1.json"),
                ("wonderwilds-exports", "exports/p3.json"),
            ],
        )
        self.assertIsNotNone(conn.rows["00000000-0000-0000-0000-000000000001"]["completed_at"])
        self.assertIsNotNone(conn.rows["00000000-0000-0000-0000-000000000003"]["completed_at"])
        # Verify S3 delete strictly precedes DB completion update and commit.
        self.assertEqual(
            conn.events[:4],
            [
                ("select", "00000000-0000-0000-0000-000000000001"),
                ("s3_delete", "wonderwilds-exports", "exports/p1.json"),
                ("update", "00000000-0000-0000-0000-000000000001"),
                ("commit", None),
            ],
        )

    def test_failed_s3_delete_stays_pending_and_remaining_jobs_complete(self):
        conn = FakeConnection(
            [
                {"id": "00000000-0000-0000-0000-000000000001", "object_key": "exports/fail.json", "completed_at": None},
                {"id": "00000000-0000-0000-0000-000000000002", "object_key": "exports/ok.json", "completed_at": None},
            ]
        )
        s3 = FakeS3Client(failing_keys={"exports/fail.json": RuntimeError("AccessDenied")})

        result = deletion_worker.process_outbox(conn, s3, "wonderwilds-exports", batch_size=10)

        self.assertEqual(
            result,
            {"completed": 1, "failed": 1, "stopped_for_time_budget": False},
        )
        self.assertIsNone(conn.rows["00000000-0000-0000-0000-000000000001"]["completed_at"])
        self.assertIsNotNone(conn.rows["00000000-0000-0000-0000-000000000002"]["completed_at"])
        self.assertEqual(s3.deleted, [("wonderwilds-exports", "exports/ok.json")])

    def test_empty_object_key_fails_closed_without_calling_s3(self):
        conn = FakeConnection(
            [
                {"id": "00000000-0000-0000-0000-000000000001", "object_key": "   ", "completed_at": None},
            ]
        )
        s3 = FakeS3Client()

        result = deletion_worker.process_outbox(conn, s3, "wonderwilds-exports")

        self.assertEqual(
            result,
            {"completed": 0, "failed": 1, "stopped_for_time_budget": False},
        )
        self.assertEqual(s3.deleted, [])
        self.assertIsNone(conn.rows["00000000-0000-0000-0000-000000000001"]["completed_at"])

    def test_stops_when_remaining_time_budget_is_low(self):
        conn = FakeConnection(
            [
                {"id": "00000000-0000-0000-0000-000000000001", "object_key": "exports/a.json", "completed_at": None},
                {"id": "00000000-0000-0000-0000-000000000002", "object_key": "exports/b.json", "completed_at": None},
            ]
        )
        s3 = FakeS3Client()
        budgets = iter([30_000, 10_000])

        result = deletion_worker.process_outbox(
            conn,
            s3,
            "wonderwilds-exports",
            remaining_ms=lambda: next(budgets),
            min_remaining_ms=15_000,
        )

        self.assertEqual(
            result,
            {"completed": 1, "failed": 0, "stopped_for_time_budget": True},
        )
        self.assertEqual(s3.deleted, [("wonderwilds-exports", "exports/a.json")])

    def test_skips_rows_locked_by_concurrent_worker(self):
        conn = FakeConnection(
            [
                {"id": "00000000-0000-0000-0000-000000000001", "object_key": "exports/locked.json", "completed_at": None},
                {"id": "00000000-0000-0000-0000-000000000002", "object_key": "exports/free.json", "completed_at": None},
            ],
            locked_by_other=("00000000-0000-0000-0000-000000000001",),
        )
        s3 = FakeS3Client()

        result = deletion_worker.process_outbox(conn, s3, "wonderwilds-exports")

        self.assertEqual(
            result,
            {"completed": 1, "failed": 0, "stopped_for_time_budget": False},
        )
        self.assertEqual(s3.deleted, [("wonderwilds-exports", "exports/free.json")])

    def test_validate_db_secret_enforces_worker_role_and_fields(self):
        valid = {
            "engine": "postgres",
            "host": "cluster.example.rds.amazonaws.com",
            "port": 5432,
            "dbname": "wonderwilds",
            "username": "ww_deletion_worker",
            "password": "secret-value",
        }
        self.assertEqual(deletion_worker.validate_db_secret(valid), valid)

        for field, bad_value in [
            ("engine", "mysql"),
            ("username", "ww_demo_runtime"),
            ("host", ""),
            ("dbname", ""),
            ("password", ""),
            ("port", "5432"),
            ("port", True),
            ("port", 0),
        ]:
            candidate = dict(valid)
            candidate[field] = bad_value
            with self.assertRaises(ValueError):
                deletion_worker.validate_db_secret(candidate)

    def test_load_db_secret_parses_secret_string(self):
        payload = {
            "engine": "postgres",
            "host": "cluster.example.rds.amazonaws.com",
            "port": 5432,
            "dbname": "wonderwilds",
            "username": "ww_deletion_worker",
            "password": "secret-value",
        }
        client = mock.Mock()
        client.get_secret_value.return_value = {"SecretString": json.dumps(payload)}
        self.assertEqual(deletion_worker.load_db_secret(client, "arn:aws:secretsmanager:ap-southeast-2:123:secret:x"), payload)

    def test_load_db_secret_from_ssm_parses_parameter_value(self):
        payload = {
            "engine": "postgres",
            "host": "cluster.example.rds.amazonaws.com",
            "port": 5432,
            "dbname": "wonderwilds",
            "username": "ww_deletion_worker",
            "password": "secret-value",
        }
        client = mock.Mock()
        client.get_parameter.return_value = {"Parameter": {"Value": json.dumps(payload)}}
        self.assertEqual(
            deletion_worker.load_db_secret_from_ssm(client, "/wonderwilds/database-deletion-worker"),
            payload,
        )
        client.get_parameter.assert_called_once_with(
            Name="/wonderwilds/database-deletion-worker",
            WithDecryption=True,
        )

        client.get_parameter.return_value = {"Parameter": {"Value": ""}}
        with self.assertRaises(ValueError):
            deletion_worker.load_db_secret_from_ssm(client, "/wonderwilds/database-deletion-worker")

    def test_parse_batch_size_bounds(self):
        self.assertEqual(deletion_worker.parse_batch_size(None), deletion_worker.DEFAULT_BATCH_SIZE)
        self.assertEqual(deletion_worker.parse_batch_size("25"), 25)
        with self.assertRaises(ValueError):
            deletion_worker.parse_batch_size("0")
        with self.assertRaises(ValueError):
            deletion_worker.parse_batch_size("1001")

    def test_parse_time_budget_and_deadline_context(self):
        self.assertEqual(
            deletion_worker.parse_time_budget_seconds(None),
            deletion_worker.DEFAULT_TIME_BUDGET_SECONDS,
        )
        self.assertEqual(deletion_worker.parse_time_budget_seconds("60"), 60)
        with self.assertRaises(ValueError):
            deletion_worker.parse_time_budget_seconds("0")

        ticks = iter([100.0, 100.5, 165.0])
        ctx = deletion_worker._DeadlineContext(60, clock=lambda: next(ticks))
        self.assertEqual(ctx.get_remaining_time_in_millis(), 59_500)
        self.assertEqual(ctx.get_remaining_time_in_millis(), 0)

    def test_migrate_rejects_unsupported_role_and_mismatched_secret(self):
        with self.assertRaises(ValueError):
            migrate.ensure_restricted_role({}, "postgres", "pw", "/usr/bin/psql")
        with self.assertRaises(SystemExit):
            migrate.verify_secret(
                {"engine": "postgres", "host": "h", "port": 5432, "dbname": "wonderwilds", "username": "wrong"},
                "h",
                "wonderwilds",
                "ww_deletion_worker",
                "Deletion worker",
            )

    def test_migrate_connection_env_allows_aurora_autopause_wakeup(self):
        env = migrate.connection_env(
            {"username": "postgres", "password": "secret"},
            "cluster.example.rds.amazonaws.com",
            "wonderwilds",
        )
        self.assertGreaterEqual(int(env["PGCONNECT_TIMEOUT"]), 60)
        self.assertEqual(env["PGSSLMODE"], "verify-full")


if __name__ == "__main__":
    unittest.main()
