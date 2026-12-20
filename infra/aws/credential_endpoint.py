"""Serve narrow assumed-role credentials to containers on the EC2 host.

Containers cannot reach the instance metadata service (hop limit 1), so they
never receive the instance role. Each container instead gets a bearer token and
uses the AWS SDK container credentials provider
(AWS_CONTAINER_CREDENTIALS_FULL_URI + AWS_CONTAINER_AUTHORIZATION_TOKEN) to
fetch short-lived credentials for its own least-privilege role. Each listener
caps concurrent connections and times out idle sockets so a misbehaving
container cannot exhaust the host process.
"""

import datetime
import hmac
import json
import logging
import os
import secrets
import subprocess
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

LOGGER = logging.getLogger("wonderwilds.credential_endpoint")

CREDENTIALS_PATH = "/v1/credentials"
SESSION_SECONDS = 3600
REFRESH_MARGIN = datetime.timedelta(minutes=15)
MAX_CONNECTIONS = 8
REQUEST_TIMEOUT_SECONDS = 5


def utc_now():
    return datetime.datetime.now(datetime.timezone.utc)


def parse_expiration(value):
    parsed = datetime.datetime.fromisoformat(value.replace("Z", "+00:00"))
    if parsed.tzinfo is None:
        raise ValueError(f"expiration without timezone: {value!r}")
    return parsed.astimezone(datetime.timezone.utc)


def load_or_create_token(path):
    try:
        with open(path, encoding="ascii") as handle:
            token = handle.read().strip()
        if len(token) >= 32:
            return token
    except FileNotFoundError:
        pass
    token = secrets.token_hex(32)
    os.makedirs(os.path.dirname(path), mode=0o700, exist_ok=True)
    temporary = f"{path}.tmp"
    descriptor = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(descriptor, "w", encoding="ascii") as handle:
        handle.write(token + "\n")
    os.replace(temporary, path)
    return token


def assume_role(role_arn, session_name, run=subprocess.run):
    result = run(
        [
            "aws", "sts", "assume-role",
            "--role-arn", role_arn,
            "--role-session-name", session_name,
            "--duration-seconds", str(SESSION_SECONDS),
            "--query", "Credentials",
            "--output", "json",
        ],
        check=True,
        capture_output=True,
        text=True,
        timeout=30,
    )
    credentials = json.loads(result.stdout)
    expiration = parse_expiration(credentials["Expiration"])
    return {
        "AccessKeyId": credentials["AccessKeyId"],
        "SecretAccessKey": credentials["SecretAccessKey"],
        "Token": credentials["SessionToken"],
        "Expiration": expiration.strftime("%Y-%m-%dT%H:%M:%SZ"),
    }, expiration


class CredentialCache:
    def __init__(self, role_arn, session_name, assume=assume_role, now=utc_now):
        self._role_arn = role_arn
        self._session_name = session_name
        self._assume = assume
        self._now = now
        self._lock = threading.Lock()
        self._credentials = None
        self._expiration = None

    def get(self):
        with self._lock:
            if self._credentials is None or self._now() >= self._expiration - REFRESH_MARGIN:
                self._credentials, self._expiration = self._assume(
                    self._role_arn, self._session_name
                )
            return self._credentials


def find_client(clients, authorization):
    if not authorization:
        return None
    match = None
    for token, cache in clients:
        if hmac.compare_digest(token.encode(), authorization.encode()):
            match = cache
    return match


class BoundedHTTPServer(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, address, handler, max_connections=MAX_CONNECTIONS):
        self._slots = threading.BoundedSemaphore(max_connections)
        super().__init__(address, handler)

    def process_request(self, request, client_address):
        if not self._slots.acquire(blocking=False):
            self.shutdown_request(request)
            return
        try:
            super().process_request(request, client_address)
        except Exception:
            self._slots.release()
            raise

    def process_request_thread(self, request, client_address):
        try:
            super().process_request_thread(request, client_address)
        finally:
            self._slots.release()


def make_handler(clients):
    class Handler(BaseHTTPRequestHandler):
        server_version = "wonderwilds-credentials"
        sys_version = ""
        timeout = REQUEST_TIMEOUT_SECONDS

        def _send(self, status, body):
            payload = json.dumps(body).encode()
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)

        def do_GET(self):
            if self.path != CREDENTIALS_PATH:
                self._send(404, {"message": "not found"})
                return
            cache = find_client(clients, self.headers.get("Authorization"))
            if cache is None:
                self._send(401, {"message": "unauthorized"})
                return
            try:
                credentials = cache.get()
            except Exception:
                LOGGER.exception("Failed to assume container role")
                self._send(500, {"message": "credentials unavailable"})
                return
            self._send(200, credentials)

        def log_message(self, format, *args):
            LOGGER.info("%s %s", self.address_string(), format % args)

    return Handler


def main():
    logging.basicConfig(level=logging.INFO)
    token_dir = os.environ.get("CREDENTIAL_TOKEN_DIR", "/etc/wonderwilds/credential-tokens")
    roles = {"api": os.environ["API_ROLE_ARN"]}
    clients = [
        (
            load_or_create_token(os.path.join(token_dir, name)),
            CredentialCache(role_arn, f"wonderwilds-{name}"),
        )
        for name, role_arn in roles.items()
    ]
    address = (
        os.environ.get("CREDENTIAL_ENDPOINT_ADDRESS", "169.254.170.2"),
        int(os.environ.get("CREDENTIAL_ENDPOINT_PORT", "80")),
    )
    server = BoundedHTTPServer(address, make_handler(clients))
    LOGGER.info("Serving container credentials on %s:%s", *address)
    server.serve_forever()


if __name__ == "__main__":
    main()
