"""Unit tests for the host container-credentials endpoint."""

import datetime
import json
import os
import socket
import stat
import tempfile
import threading
import unittest
import urllib.error
import urllib.request
from http.server import ThreadingHTTPServer
from types import SimpleNamespace

import credential_endpoint

UTC = datetime.timezone.utc


def sts_output(expiration="2026-12-20T01:00:00+00:00"):
    return json.dumps(
        {
            "AccessKeyId": "ASIAEXAMPLE",
            "SecretAccessKey": "secret-example",
            "SessionToken": "session-example",
            "Expiration": expiration,
        }
    )


class AssumeRoleTest(unittest.TestCase):
    def test_returns_container_credentials_format(self):
        calls = []

        def run(args, **kwargs):
            calls.append(args)
            return SimpleNamespace(stdout=sts_output())

        credentials, expiration = credential_endpoint.assume_role(
            "arn:aws:iam::123456789012:role/narrow", "wonderwilds-api", run=run
        )
        self.assertEqual(
            credentials,
            {
                "AccessKeyId": "ASIAEXAMPLE",
                "SecretAccessKey": "secret-example",
                "Token": "session-example",
                "Expiration": "2026-12-20T01:00:00Z",
            },
        )
        self.assertEqual(expiration, datetime.datetime(2026, 12, 20, 1, tzinfo=UTC))
        self.assertIn("arn:aws:iam::123456789012:role/narrow", calls[0])
        self.assertIn("wonderwilds-api", calls[0])

    def test_rejects_naive_expiration(self):
        with self.assertRaises(ValueError):
            credential_endpoint.parse_expiration("2026-12-20T01:00:00")


class CredentialCacheTest(unittest.TestCase):
    def test_reuses_until_refresh_margin(self):
        now = [datetime.datetime(2026, 12, 20, 0, 0, tzinfo=UTC)]
        expiration = datetime.datetime(2026, 12, 20, 1, 0, tzinfo=UTC)
        calls = []

        def assume(role_arn, session_name):
            calls.append((role_arn, session_name))
            return {"call": len(calls)}, expiration

        cache = credential_endpoint.CredentialCache("role", "session", assume, lambda: now[0])
        self.assertEqual(cache.get(), {"call": 1})
        now[0] = datetime.datetime(2026, 12, 20, 0, 44, tzinfo=UTC)
        self.assertEqual(cache.get(), {"call": 1})
        now[0] = datetime.datetime(2026, 12, 20, 0, 45, tzinfo=UTC)
        self.assertEqual(cache.get(), {"call": 2})


class TokenTest(unittest.TestCase):
    def test_creates_private_token_once(self):
        with tempfile.TemporaryDirectory() as directory:
            path = os.path.join(directory, "tokens", "api")
            token = credential_endpoint.load_or_create_token(path)
            self.assertEqual(len(token), 64)
            self.assertEqual(stat.S_IMODE(os.stat(path).st_mode), 0o600)
            self.assertEqual(credential_endpoint.load_or_create_token(path), token)


class FakeCache:
    def __init__(self, name):
        self.name = name

    def get(self):
        return {"role": self.name}


class FailingCache:
    def get(self):
        raise RuntimeError("sts failure")


class HandlerTest(unittest.TestCase):
    def setUp(self):
        clients = [("a" * 64, FakeCache("api")), ("b" * 64, FakeCache("worker")), ("c" * 64, FailingCache())]
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), credential_endpoint.make_handler(clients))
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()
        self.base = f"http://127.0.0.1:{self.server.server_address[1]}"

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()

    def request(self, path, token=None):
        headers = {"Authorization": token} if token is not None else {}
        try:
            with urllib.request.urlopen(urllib.request.Request(self.base + path, headers=headers)) as response:
                return response.status, json.loads(response.read())
        except urllib.error.HTTPError as error:
            return error.code, json.loads(error.read())

    def test_token_selects_its_own_role(self):
        self.assertEqual(self.request("/v1/credentials", "a" * 64), (200, {"role": "api"}))
        self.assertEqual(self.request("/v1/credentials", "b" * 64), (200, {"role": "worker"}))

    def test_rejects_missing_or_unknown_token(self):
        self.assertEqual(self.request("/v1/credentials")[0], 401)
        self.assertEqual(self.request("/v1/credentials", "")[0], 401)
        self.assertEqual(self.request("/v1/credentials", "d" * 64)[0], 401)

    def test_rejects_other_paths(self):
        self.assertEqual(self.request("/latest/meta-data/iam/", "a" * 64)[0], 404)

    def test_hides_assume_role_errors(self):
        self.assertEqual(self.request("/v1/credentials", "c" * 64), (500, {"message": "credentials unavailable"}))


class BoundedServerTest(unittest.TestCase):
    def test_rejects_connections_over_the_cap_and_recovers(self):
        clients = [("a" * 64, FakeCache("api"))]
        server = credential_endpoint.BoundedHTTPServer(
            ("127.0.0.1", 0), credential_endpoint.make_handler(clients), max_connections=1
        )
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        url = f"http://127.0.0.1:{server.server_address[1]}/v1/credentials"
        request = urllib.request.Request(url, headers={"Authorization": "a" * 64})

        idle = socket.create_connection(server.server_address)
        try:
            with self.assertRaises((urllib.error.URLError, ConnectionError, OSError)):
                for _ in range(20):
                    urllib.request.urlopen(request, timeout=2).close()
                    threading.Event().wait(0.05)
        finally:
            idle.close()

        for _ in range(40):
            try:
                with urllib.request.urlopen(request, timeout=2) as response:
                    self.assertEqual(json.loads(response.read()), {"role": "api"})
                    return
            except (urllib.error.URLError, ConnectionError, OSError):
                threading.Event().wait(0.05)
        self.fail("server did not recover after the idle connection closed")


if __name__ == "__main__":
    unittest.main()
