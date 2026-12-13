import http.client
import importlib.util
import json
from pathlib import Path
import sys
import threading
import unittest
from urllib.parse import parse_qs, urlencode, urlparse

MODULE_PATH = Path(__file__).with_name("mock-workos.py")
SPEC = importlib.util.spec_from_file_location("mock_workos", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
mock_workos = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = mock_workos
SPEC.loader.exec_module(mock_workos)


class FakeClock:
    def __init__(self, now: float = 1000.0) -> None:
        self.now = now

    def __call__(self) -> float:
        return self.now


class MockWorkOsServerTest(unittest.TestCase):
    def _start(self, **kwargs):
        state = mock_workos.MockWorkOsState(
            client_id="client_test",
            api_key="sk_test_secret",
            **kwargs,
        )
        server = mock_workos.create_server("127.0.0.1", 0, state)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        return server.server_port, state

    def _request(self, port: int, method: str, path: str, body: bytes | None = None, headers=None):
        conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
        try:
            conn.request(method, path, body=body, headers=headers or {})
            res = conn.getresponse()
            return res.status, dict(res.getheaders()), res.read()
        finally:
            conn.close()

    def test_refuses_non_loopback_bind_host(self):
        state = mock_workos.MockWorkOsState(client_id="c", api_key="k")
        with self.assertRaises(ValueError):
            mock_workos.create_server("0.0.0.0", 0, state)

    def test_rejects_non_loopback_redirect_uri(self):
        port, _ = self._start(auto_user="user_local_alice")
        query = urlencode(
            {
                "response_type": "code",
                "client_id": "client_test",
                "redirect_uri": "https://evil.example/callback",
                "state": "a" * 64,
                "provider": "authkit",
            }
        )
        status, _, _ = self._request(port, "GET", f"/user_management/authorize?{query}")
        self.assertEqual(status, 400)

    def test_auto_login_issues_single_use_code_and_rejects_replay(self):
        port, _ = self._start(auto_user="user_local_alice")
        status, _, body = self._request(port, "GET", "/healthz")
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(body), {"ok": True, "mode": "auto"})

        query = urlencode(
            {
                "response_type": "code",
                "client_id": "client_test",
                "redirect_uri": "http://127.0.0.1:5173/api/v1/auth/callback",
                "state": "state_token_123",
                "provider": "authkit",
            }
        )
        status, headers, _ = self._request(port, "GET", f"/user_management/authorize?{query}")
        self.assertEqual(status, 302)
        location = urlparse(headers["Location"])
        self.assertEqual(location.path, "/api/v1/auth/callback")
        params = parse_qs(location.query)
        self.assertEqual(params["state"], ["state_token_123"])
        code = params["code"][0]

        auth_payload = json.dumps(
            {
                "grant_type": "authorization_code",
                "client_id": "client_test",
                "client_secret": "sk_test_secret",
                "code": code,
            }
        ).encode("utf-8")
        status, _, body = self._request(
            port,
            "POST",
            "/user_management/authenticate",
            body=auth_payload,
            headers={"Content-Type": "application/json"},
        )
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(body), {"user": {"id": "user_local_alice"}})

        # Replay of the same code must fail closed.
        status, _, _ = self._request(
            port,
            "POST",
            "/user_management/authenticate",
            body=auth_payload,
            headers={"Content-Type": "application/json"},
        )
        self.assertEqual(status, 401)

    def test_picker_mode_allows_selecting_custom_user(self):
        port, _ = self._start(auto_user=None, users=("user_local_alice", "user_local_bob"))
        query = urlencode(
            {
                "response_type": "code",
                "client_id": "client_test",
                "redirect_uri": "http://127.0.0.1:5173/api/v1/auth/callback",
                "state": "picker_state",
            }
        )
        status, _, body = self._request(port, "GET", f"/user_management/authorize?{query}")
        self.assertEqual(status, 200)
        text = body.decode("utf-8")
        self.assertIn("user_local_alice", text)
        self.assertIn("user_local_bob", text)

        form = urlencode(
            {
                "client_id": "client_test",
                "redirect_uri": "http://127.0.0.1:5173/api/v1/auth/callback",
                "state": "picker_state",
                "user_id": "user_custom_parent",
            }
        ).encode("utf-8")
        status, headers, _ = self._request(
            port,
            "POST",
            "/user_management/authorize",
            body=form,
            headers={"Content-Type": "application/x-www-form-urlencoded"},
        )
        self.assertEqual(status, 302)
        code = parse_qs(urlparse(headers["Location"]).query)["code"][0]

        auth_payload = json.dumps(
            {
                "grant_type": "authorization_code",
                "client_id": "client_test",
                "client_secret": "sk_test_secret",
                "code": code,
            }
        ).encode("utf-8")
        status, _, body = self._request(
            port,
            "POST",
            "/user_management/authenticate",
            body=auth_payload,
            headers={"Content-Type": "application/json"},
        )
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(body), {"user": {"id": "user_custom_parent"}})

    def test_expired_code_and_wrong_secret_fail_closed(self):
        clock = FakeClock(1000.0)
        port, state = self._start(auto_user="user_local_alice", clock=clock)
        code = state.issue_code("user_local_alice", "client_test")

        bad_secret = json.dumps(
            {
                "grant_type": "authorization_code",
                "client_id": "client_test",
                "client_secret": "wrong_secret",
                "code": code,
            }
        ).encode("utf-8")
        status, _, _ = self._request(port, "POST", "/user_management/authenticate", body=bad_secret)
        self.assertEqual(status, 401)

        clock.now += mock_workos.CODE_TTL_SECONDS + 1.0
        expired_payload = json.dumps(
            {
                "grant_type": "authorization_code",
                "client_id": "client_test",
                "client_secret": "sk_test_secret",
                "code": code,
            }
        ).encode("utf-8")
        status, _, _ = self._request(
            port, "POST", "/user_management/authenticate", body=expired_payload
        )
        self.assertEqual(status, 401)


if __name__ == "__main__":
    unittest.main()
