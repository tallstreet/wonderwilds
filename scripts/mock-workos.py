#!/usr/bin/env python3
"""Loopback-only mock WorkOS AuthKit OAuth 2.0 server for local development and E2E tests.

Implements the two HTTP endpoints used by wonderwilds-api:
  - GET  /user_management/authorize    (account picker or --auto-user immediate 302)
  - POST /user_management/authenticate (single-use authorization_code -> {"user": {"id": ...}})
  - GET  /healthz                      (readiness probe)
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import hmac
import html
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
import secrets
import signal
import sys
import threading
import time
from typing import Callable
from urllib.parse import parse_qs, urlencode, urlparse, urlunparse

DEFAULT_USERS = ("user_local_alice", "user_local_bob", "user_local_charlie")
LOOPBACK_HOSTS = frozenset({"127.0.0.1", "localhost", "::1"})
CODE_TTL_SECONDS = 300.0
MAX_BODY_BYTES = 16 * 1024


def is_allowed_redirect_uri(uri: str) -> bool:
    parsed = urlparse(uri)
    if parsed.scheme != "http":
        return False
    if parsed.hostname not in ("127.0.0.1", "localhost"):
        return False
    if parsed.port is None:
        return False
    if parsed.username or parsed.password:
        return False
    return True


def sanitize_user_id(raw: str) -> str | None:
    value = raw.strip()
    if not value or len(value) > 256:
        return None
    if any(ord(ch) < 33 or ord(ch) > 126 for ch in value):
        return None
    return value


def append_query(uri: str, params: dict[str, str]) -> str:
    parsed = urlparse(uri)
    existing = parse_qs(parsed.query, keep_blank_values=True)
    merged: list[tuple[str, str]] = []
    for key, values in existing.items():
        if key in params:
            continue
        for value in values:
            merged.append((key, value))
    for key, value in params.items():
        merged.append((key, value))
    return urlunparse(parsed._replace(query=urlencode(merged)))


@dataclass
class IssuedCode:
    user_id: str
    client_id: str
    expires_at: float


@dataclass
class MockWorkOsState:
    client_id: str
    api_key: str
    auto_user: str | None = None
    users: tuple[str, ...] = DEFAULT_USERS
    clock: Callable[[], float] = time.monotonic
    _lock: threading.Lock = field(default_factory=threading.Lock, repr=False)
    _codes: dict[str, IssuedCode] = field(default_factory=dict, repr=False)

    def issue_code(self, user_id: str, client_id: str) -> str:
        now = self.clock()
        code = f"mock_code_{secrets.token_urlsafe(24)}"
        with self._lock:
            self._prune_locked(now)
            self._codes[code] = IssuedCode(
                user_id=user_id,
                client_id=client_id,
                expires_at=now + CODE_TTL_SECONDS,
            )
        return code

    def consume_code(self, code: str, client_id: str, client_secret: str) -> str | None:
        if not (
            hmac.compare_digest(client_id, self.client_id)
            and hmac.compare_digest(client_secret, self.api_key)
        ):
            return None
        now = self.clock()
        with self._lock:
            self._prune_locked(now)
            issued = self._codes.pop(code, None)
        if issued is None or issued.expires_at <= now:
            return None
        if not hmac.compare_digest(issued.client_id, client_id):
            return None
        return issued.user_id

    def _prune_locked(self, now: float) -> None:
        expired = [k for k, v in self._codes.items() if v.expires_at <= now]
        for key in expired:
            del self._codes[key]


def render_picker_html(
    *,
    client_id: str,
    redirect_uri: str,
    state: str,
    users: tuple[str, ...],
    error: str | None = None,
) -> bytes:
    esc = lambda value: html.escape(value, quote=True)
    error_html = (
        f'<p role="alert" style="color:#b91c1c;font-weight:600">{esc(error)}</p>'
        if error
        else ""
    )
    buttons = []
    for user_id in users:
        buttons.append(
            f'<button type="submit" name="user_id" value="{esc(user_id)}" '
            f'style="display:block;width:100%;margin:0.5rem 0;padding:0.75rem 1rem;'
            f'font-size:1rem;border:1px solid #cbd5e1;border-radius:8px;background:#f8fafc;'
            f'cursor:pointer;text-align:left"><strong>{esc(user_id)}</strong></button>'
        )
    buttons_html = "\n".join(buttons)
    body = f"""<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Local Mock WorkOS Sign-In</title>
</head>
<body style="font-family:system-ui,sans-serif;max-width:440px;margin:3rem auto;padding:0 1rem;color:#0f172a">
  <h1 style="font-size:1.35rem;margin-bottom:0.25rem">Local Mock WorkOS</h1>
  <p style="color:#475569;margin-top:0">Development-only OAuth simulator. Pick a simulated WorkOS account to sign in to Wonderwilds.</p>
  {error_html}
  <form method="POST" action="/user_management/authorize">
    <input type="hidden" name="client_id" value="{esc(client_id)}" />
    <input type="hidden" name="redirect_uri" value="{esc(redirect_uri)}" />
    <input type="hidden" name="state" value="{esc(state)}" />
    {buttons_html}
  </form>
  <hr style="margin:1.5rem 0;border:none;border-top:1px solid #e2e8f0" />
  <form method="POST" action="/user_management/authorize">
    <input type="hidden" name="client_id" value="{esc(client_id)}" />
    <input type="hidden" name="redirect_uri" value="{esc(redirect_uri)}" />
    <input type="hidden" name="state" value="{esc(state)}" />
    <label for="custom_user_id" style="display:block;font-weight:600;margin-bottom:0.35rem">Or sign in with any custom WorkOS user ID</label>
    <div style="display:flex;gap:0.5rem">
      <input id="custom_user_id" name="user_id" type="text" placeholder="user_local_custom" required
             style="flex:1;padding:0.6rem 0.75rem;border:1px solid #cbd5e1;border-radius:8px;font-size:1rem" />
      <button type="submit"
              style="padding:0.6rem 1rem;border:none;border-radius:8px;background:#0f766e;color:#fff;font-weight:600;cursor:pointer">
        Sign in
      </button>
    </div>
  </form>
</body>
</html>
"""
    return body.encode("utf-8")


def make_handler(state: MockWorkOsState) -> type[BaseHTTPRequestHandler]:
    class MockWorkOsHandler(BaseHTTPRequestHandler):
        server_version = "MockWorkOS/1.0"

        def log_message(self, format: str, *args: object) -> None:
            if os.environ.get("MOCK_WORKOS_QUIET") == "1":
                return
            super().log_message(format, *args)

        def _send_json(self, status: HTTPStatus, payload: dict[str, object]) -> None:
            body = json.dumps(payload).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def _send_html(self, status: HTTPStatus, body: bytes) -> None:
            self.send_response(status)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def _send_redirect(self, location: str) -> None:
            self.send_response(HTTPStatus.FOUND)
            self.send_header("Location", location)
            self.send_header("Cache-Control", "no-store")
            self.send_header("Content-Length", "0")
            self.end_headers()

        def _read_body(self) -> bytes | None:
            raw_len = self.headers.get("Content-Length")
            if raw_len is None:
                return b""
            try:
                length = int(raw_len)
            except ValueError:
                return None
            if length < 0 or length > MAX_BODY_BYTES:
                return None
            return self.rfile.read(length)

        def _validate_authorize_params(
            self,
            client_id: str,
            redirect_uri: str,
            oauth_state: str,
            response_type: str | None = None,
        ) -> str | None:
            if response_type is not None and response_type != "code":
                return "response_type must be code"
            if not hmac.compare_digest(client_id, state.client_id):
                return "unknown client_id"
            if not is_allowed_redirect_uri(redirect_uri):
                return "redirect_uri must be a loopback http URL"
            if not oauth_state or len(oauth_state) > 256:
                return "missing or invalid state"
            return None

        def do_GET(self) -> None:  # noqa: N802
            parsed = urlparse(self.path)
            if parsed.path == "/healthz":
                self._send_json(
                    HTTPStatus.OK,
                    {
                        "ok": True,
                        "mode": "auto" if state.auto_user else "picker",
                    },
                )
                return

            if parsed.path != "/user_management/authorize":
                self._send_json(HTTPStatus.NOT_FOUND, {"error": "not_found"})
                return

            query = parse_qs(parsed.query, keep_blank_values=False)
            first = lambda key: query.get(key, [""])[0]
            response_type = first("response_type")
            client_id = first("client_id")
            redirect_uri = first("redirect_uri")
            oauth_state = first("state")
            error = self._validate_authorize_params(
                client_id=client_id,
                redirect_uri=redirect_uri,
                oauth_state=oauth_state,
                response_type=response_type,
            )
            if error:
                self._send_json(HTTPStatus.BAD_REQUEST, {"error": error})
                return

            if state.auto_user:
                code = state.issue_code(state.auto_user, client_id)
                location = append_query(redirect_uri, {"code": code, "state": oauth_state})
                self._send_redirect(location)
                return

            page = render_picker_html(
                client_id=client_id,
                redirect_uri=redirect_uri,
                state=oauth_state,
                users=state.users,
            )
            self._send_html(HTTPStatus.OK, page)

        def do_POST(self) -> None:  # noqa: N802
            parsed = urlparse(self.path)
            if parsed.path == "/user_management/authorize":
                body = self._read_body()
                if body is None:
                    self._send_json(HTTPStatus.BAD_REQUEST, {"error": "invalid_body"})
                    return
                form = parse_qs(body.decode("utf-8", errors="replace"), keep_blank_values=False)
                first = lambda key: form.get(key, [""])[0]
                client_id = first("client_id")
                redirect_uri = first("redirect_uri")
                oauth_state = first("state")
                error = self._validate_authorize_params(
                    client_id=client_id,
                    redirect_uri=redirect_uri,
                    oauth_state=oauth_state,
                )
                if error:
                    self._send_json(HTTPStatus.BAD_REQUEST, {"error": error})
                    return
                user_id = sanitize_user_id(first("user_id"))
                if not user_id:
                    page = render_picker_html(
                        client_id=client_id,
                        redirect_uri=redirect_uri,
                        state=oauth_state,
                        users=state.users,
                        error="User ID must be 1-256 visible ASCII characters with no spaces.",
                    )
                    self._send_html(HTTPStatus.BAD_REQUEST, page)
                    return
                code = state.issue_code(user_id, client_id)
                location = append_query(redirect_uri, {"code": code, "state": oauth_state})
                self._send_redirect(location)
                return

            if parsed.path == "/user_management/authenticate":
                body = self._read_body()
                if body is None:
                    self._send_json(HTTPStatus.BAD_REQUEST, {"error": "invalid_body"})
                    return
                try:
                    payload = json.loads(body.decode("utf-8"))
                except (UnicodeDecodeError, json.JSONDecodeError):
                    self._send_json(HTTPStatus.BAD_REQUEST, {"error": "invalid_json"})
                    return
                if not isinstance(payload, dict):
                    self._send_json(HTTPStatus.BAD_REQUEST, {"error": "invalid_json"})
                    return
                grant_type = payload.get("grant_type")
                client_id = payload.get("client_id")
                client_secret = payload.get("client_secret")
                code = payload.get("code")
                if (
                    grant_type != "authorization_code"
                    or not isinstance(client_id, str)
                    or not isinstance(client_secret, str)
                    or not isinstance(code, str)
                ):
                    self._send_json(HTTPStatus.UNAUTHORIZED, {"error": "invalid_grant"})
                    return
                user_id = state.consume_code(code, client_id, client_secret)
                if user_id is None:
                    self._send_json(HTTPStatus.UNAUTHORIZED, {"error": "invalid_grant"})
                    return
                self._send_json(HTTPStatus.OK, {"user": {"id": user_id}})
                return

            self._send_json(HTTPStatus.NOT_FOUND, {"error": "not_found"})

    return MockWorkOsHandler


def create_server(host: str, port: int, state: MockWorkOsState) -> ThreadingHTTPServer:
    if host not in LOOPBACK_HOSTS:
        raise ValueError(f"Mock WorkOS refuses non-loopback bind host: {host!r}")
    return ThreadingHTTPServer((host, port), make_handler(state))


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run a loopback-only mock WorkOS AuthKit server for local testing."
    )
    parser.add_argument("--host", default="127.0.0.1", help="Loopback bind host (default: 127.0.0.1)")
    parser.add_argument(
        "--port",
        type=int,
        default=int(os.environ.get("MOCK_WORKOS_PORT", "4100")),
        help="TCP port (default: 4100 or MOCK_WORKOS_PORT)",
    )
    parser.add_argument(
        "--client-id",
        default=os.environ.get("WORKOS_CLIENT_ID", "client_local_dev"),
        help="Expected WorkOS client_id",
    )
    parser.add_argument(
        "--api-key",
        default=os.environ.get("WORKOS_API_KEY", "sk_local_dev"),
        help="Expected WorkOS API key (client_secret)",
    )
    parser.add_argument(
        "--auto-user",
        default=os.environ.get("MOCK_WORKOS_AUTO_USER") or None,
        help="Immediately redirect /authorize as this WorkOS user ID (no picker UI)",
    )
    parser.add_argument(
        "--users",
        default=os.environ.get("MOCK_WORKOS_USERS", ",".join(DEFAULT_USERS)),
        help="Comma-separated preset user IDs for the account picker",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    auto_user = None
    if args.auto_user is not None:
        auto_user = sanitize_user_id(args.auto_user)
        if auto_user is None:
            raise SystemExit("Invalid --auto-user ID")
    users = tuple(
        uid for raw in args.users.split(",") if (uid := sanitize_user_id(raw)) is not None
    ) or DEFAULT_USERS
    state = MockWorkOsState(
        client_id=args.client_id,
        api_key=args.api_key,
        auto_user=auto_user,
        users=users,
    )
    server = create_server(args.host, args.port, state)

    def handle_signal(_signum: int, _frame: object) -> None:
        threading.Thread(target=server.shutdown, daemon=True).start()

    for sig in (signal.SIGINT, signal.SIGTERM):
        signal.signal(sig, handle_signal)

    mode = f"auto-login as {auto_user}" if auto_user else f"account picker ({', '.join(users)})"
    print(
        f"Mock WorkOS AuthKit listening on http://{args.host}:{server.server_port} ({mode})",
        file=sys.stderr,
        flush=True,
    )
    try:
        server.serve_forever()
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
