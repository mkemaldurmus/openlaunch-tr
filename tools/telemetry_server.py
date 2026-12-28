#!/usr/bin/env python3
"""Self-hosted, stdlib-only OpenLaunch debug telemetry receiver.

Run directly behind nginx/Caddy HTTPS (recommended) or with ``--tls-cert`` /
``--tls-key`` for Python's built-in TLS:

    OPENLAUNCH_TELEMETRY_TOKEN=secret python3 tools/telemetry_server.py \\
        --host 127.0.0.1 --port 8787 --storage /var/lib/openlaunch-telemetry

Protocol (matched by ``openlaunch-cli telemetry-sync``):
  POST /api/v1/sessions
  Authorization: Bearer <OPENLAUNCH_TELEMETRY_TOKEN>
  Content-Type: application/json
  Body: JSON bundle with files[{name, sha256, size, encoding, content}].
        Raw request body is capped at 20 MB (20 * 1024 * 1024 bytes).
  Every file's declared SHA-256 is verified against its UTF-8 content bytes.
  Bundles are stored atomically under
  ``<storage>/<brand>/<date>_<bundle_sha256>/`` (bundle.json + files) and
  appended to ``<storage>/telemetry_catalog.sqlite``.
  Response: ``{"ok":true,"bundle_sha256":"<sha256 of raw request body>",...}``.

``--selftest`` starts ephemeral loopback servers and verifies auth, size cap,
SHA-256 integrity, atomic storage, catalog rows and path-traversal rejection.
"""
from __future__ import annotations

import argparse
import hashlib
import hmac
import json
import os
import shutil
import sqlite3
import ssl
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

MAX_BUNDLE_BYTES = 20 * 1024 * 1024
DEFAULT_TOKEN_ENV = "OPENLAUNCH_TELEMETRY_TOKEN"
CATALOG_NAME = "telemetry_catalog.sqlite"
API_PATH = "/api/v1/sessions"

CATALOG_SCHEMA = """
CREATE TABLE IF NOT EXISTS bundles (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    bundle_sha256 TEXT NOT NULL UNIQUE,
    session_id TEXT NOT NULL,
    brand TEXT NOT NULL,
    date TEXT NOT NULL,
    vin TEXT,
    vin_redacted INTEGER NOT NULL DEFAULT 0,
    vin_sha256 TEXT,
    raw_vin_included INTEGER NOT NULL DEFAULT 0,
    size_bytes INTEGER NOT NULL,
    file_count INTEGER NOT NULL,
    stored_path TEXT NOT NULL,
    received_at TEXT NOT NULL,
    openlaunch_version TEXT,
    source TEXT,
    duplicate INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS bundle_files (
    bundle_sha256 TEXT NOT NULL,
    name TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    PRIMARY KEY (bundle_sha256, name)
);
CREATE INDEX IF NOT EXISTS idx_bundles_session_id ON bundles(session_id);
CREATE INDEX IF NOT EXISTS idx_bundles_received_at ON bundles(received_at);
"""


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def init_catalog(storage: Path) -> None:
    storage.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(str(storage / CATALOG_NAME), timeout=10.0)
    try:
        conn.executescript(CATALOG_SCHEMA)
        conn.commit()
    finally:
        conn.close()


def _safe_component(raw: Any, fallback: str) -> str:
    if not isinstance(raw, str):
        return fallback
    cleaned = "".join(
        ch if (ch.isalnum() or ch in "-_") else "_" for ch in raw.strip().lower()
    )
    return cleaned or fallback


def _safe_filename(raw: Any) -> str | None:
    if not isinstance(raw, str):
        return None
    name = raw.strip()
    if not name or name in (".", ".."):
        return None
    if len(name.encode("utf-8")) > 255:
        return None
    if any(ch in name for ch in ("/", "\\", "\x00")):
        return None
    if name.startswith("."):
        return None
    return name


class TelemetryServer(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True

    def __init__(
        self,
        server_address: tuple[str, int],
        storage: Path,
        token: str,
        max_bundle_bytes: int = MAX_BUNDLE_BYTES,
        quiet: bool = False,
    ) -> None:
        super().__init__(server_address, TelemetryHandler)
        self.storage = storage
        self.token = token
        self.max_bundle_bytes = int(max_bundle_bytes)
        self.quiet = quiet
        init_catalog(storage)


class TelemetryHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "OpenLaunchTelemetry/1.0"

    server: TelemetryServer

    def log_message(self, fmt: str, *args: Any) -> None:  # noqa: A003
        if not getattr(self.server, "quiet", False):
            sys.stderr.write(
                "[telemetry] %s - %s\n" % (self.address_string(), fmt % args)
            )

    def _send_json(self, status: int, payload: dict[str, Any]) -> None:
        body = json.dumps(payload, separators=(",", ":"), sort_keys=True).encode(
            "utf-8"
        )
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Connection", "close")
        self.end_headers()
        try:
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            pass
        self.close_connection = True

    def _error(self, status: int, message: str) -> None:
        self._send_json(status, {"ok": False, "error": message})

    def _read_body(self) -> bytes | None:
        max_bytes = self.server.max_bundle_bytes
        length_header = self.headers.get("Content-Length")
        if length_header is not None:
            try:
                length = int(length_header)
            except ValueError:
                self._error(400, "invalid Content-Length")
                return None
            if length < 0:
                self._error(400, "invalid Content-Length")
                return None
            if length > max_bytes:
                self._error(
                    413,
                    f"bundle exceeds size cap ({length} > {max_bytes} bytes)",
                )
                return None
            body = self.rfile.read(length)
            if len(body) != length:
                self._error(400, "truncated request body")
                return None
            return body
        # No Content-Length: bounded streaming read.
        chunks: list[bytes] = []
        total = 0
        while True:
            chunk = self.rfile.read(65536)
            if not chunk:
                break
            total += len(chunk)
            if total > max_bytes:
                self._error(413, f"bundle exceeds size cap ({max_bytes} bytes)")
                return None
            chunks.append(chunk)
        return b"".join(chunks)

    def _check_auth(self) -> bool:
        header = self.headers.get("Authorization", "")
        if not header.startswith("Bearer "):
            self._error(401, "missing Bearer token")
            return False
        supplied = header[len("Bearer ") :]
        if not hmac.compare_digest(supplied, self.server.token):
            self._error(401, "invalid Bearer token")
            return False
        return True

    def do_GET(self) -> None:  # noqa: N802
        path = self.path.split("?", 1)[0].rstrip("/") or "/"
        if path == "/health":
            self._send_json(
                200,
                {
                    "ok": True,
                    "service": "openlaunch-telemetry",
                    "max_bundle_bytes": self.server.max_bundle_bytes,
                    "api": API_PATH,
                },
            )
            return
        self._error(404, "not found")

    def do_POST(self) -> None:  # noqa: N802
        path = self.path.split("?", 1)[0].rstrip("/")
        if path != API_PATH:
            self._error(404, "not found")
            return
        if not self._check_auth():
            return
        body = self._read_body()
        if body is None:
            return
        if len(body) > self.server.max_bundle_bytes:
            self._error(413, "bundle exceeds size cap")
            return
        try:
            payload = json.loads(body.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            self._error(400, f"invalid JSON body: {exc}")
            return
        if not isinstance(payload, dict):
            self._error(400, "bundle must be a JSON object")
            return
        session_id = payload.get("session_id")
        brand_raw = payload.get("brand")
        date_raw = payload.get("date")
        files_raw = payload.get("files")
        if not isinstance(session_id, str) or not session_id.strip():
            self._error(400, "missing session_id")
            return
        if not isinstance(files_raw, list) or not files_raw:
            self._error(400, "missing files[]")
            return
        brand = _safe_component(brand_raw, "unknown")
        date = _safe_component(date_raw, "unknown-date")
        if len(date) != 10:
            date = _safe_component(date, "unknown-date")[:10] or "unknown-date"

        verified_files: list[tuple[str, str, int, str]] = []
        seen_names: set[str] = set()
        for entry in files_raw:
            if not isinstance(entry, dict):
                self._error(400, "files[] entries must be objects")
                return
            name = _safe_filename(entry.get("name"))
            if name is None:
                self._error(400, "invalid file name (path traversal rejected)")
                return
            if name in seen_names:
                self._error(400, f"duplicate file name {name}")
                return
            content = entry.get("content")
            declared = entry.get("sha256")
            if not isinstance(content, str) or not isinstance(declared, str):
                self._error(400, f"file {name}: missing content or sha256")
                return
            content_bytes = content.encode("utf-8")
            actual_sha = sha256_hex(content_bytes)
            if not hmac.compare_digest(actual_sha.lower(), declared.strip().lower()):
                self._error(
                    400,
                    f"file {name}: sha256 mismatch (declared {declared}, actual {actual_sha})",
                )
                return
            declared_size = entry.get("size")
            if declared_size is not None:
                if not isinstance(declared_size, int) or isinstance(declared_size, bool):
                    self._error(400, f"file {name}: invalid size")
                    return
                if declared_size != len(content_bytes):
                    self._error(400, f"file {name}: size mismatch")
                    return
            seen_names.add(name)
            verified_files.append(
                (name, actual_sha, len(content_bytes), content)
            )

        bundle_sha = sha256_hex(body)
        storage = self.server.storage
        brand_dir = storage / brand
        brand_dir.mkdir(parents=True, exist_ok=True)
        final_dir = brand_dir / f"{date}_{bundle_sha}"
        duplicate = final_dir.exists()
        if not duplicate:
            tmp_dir = brand_dir / (
                f".tmp-{session_id[:24]}-{os.getpid()}-{threading.get_ident()}-"
                f"{int(time.time() * 1_000_000)}"
            )
            try:
                tmp_dir.mkdir(parents=True, exist_ok=False)
                for name, _sha, _size, content in verified_files:
                    (tmp_dir / name).write_bytes(content.encode("utf-8"))
                (tmp_dir / "bundle.json").write_bytes(body)
                try:
                    os.rename(tmp_dir, final_dir)
                except FileExistsError:
                    duplicate = True
                    shutil.rmtree(tmp_dir, ignore_errors=True)
                except OSError:
                    # Another writer may have won the race; re-check.
                    if final_dir.exists():
                        duplicate = True
                        shutil.rmtree(tmp_dir, ignore_errors=True)
                    else:
                        raise
            except Exception as exc:  # cleanup temp dir on any failure
                shutil.rmtree(tmp_dir, ignore_errors=True)
                self._error(500, f"storage write failed: {exc}")
                return

        received_at = utc_now_iso()
        conn = sqlite3.connect(str(storage / CATALOG_NAME), timeout=10.0)
        try:
            conn.execute("PRAGMA busy_timeout = 5000")
            existing = conn.execute(
                "SELECT bundle_sha256 FROM bundles WHERE bundle_sha256 = ?",
                (bundle_sha,),
            ).fetchone()
            if existing is not None:
                duplicate = True
            conn.execute(
                "INSERT OR IGNORE INTO bundles "
                "(bundle_sha256, session_id, brand, date, vin, vin_redacted, "
                " vin_sha256, raw_vin_included, size_bytes, file_count, stored_path, "
                " received_at, openlaunch_version, source, duplicate) "
                "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                (
                    bundle_sha,
                    session_id.strip(),
                    brand,
                    date,
                    payload.get("vin"),
                    1 if payload.get("vin_redacted") else 0,
                    payload.get("vin_sha256"),
                    1 if payload.get("raw_vin_included") else 0,
                    len(body),
                    len(verified_files),
                    str(final_dir),
                    received_at,
                    payload.get("openlaunch_version"),
                    payload.get("source"),
                    1 if duplicate else 0,
                ),
            )
            for name, sha, size, _content in verified_files:
                conn.execute(
                    "INSERT OR IGNORE INTO bundle_files "
                    "(bundle_sha256, name, sha256, size_bytes) VALUES (?, ?, ?, ?)",
                    (bundle_sha, name, sha, size),
                )
            conn.commit()
        except sqlite3.Error as exc:
            self._error(500, f"catalog write failed: {exc}")
            return
        finally:
            conn.close()

        self._send_json(
            200,
            {
                "ok": True,
                "bundle_sha256": bundle_sha,
                "sha256": bundle_sha,
                "session_id": session_id.strip(),
                "brand": brand,
                "date": date,
                "stored_path": str(final_dir),
                "duplicate": duplicate,
                "received_bytes": len(body),
                "files": [
                    {"name": name, "sha256": sha, "size": size}
                    for name, sha, size, _content in verified_files
                ],
            },
        )


def start_server(
    host: str,
    port: int,
    storage: Path,
    token: str,
    max_bundle_bytes: int = MAX_BUNDLE_BYTES,
    quiet: bool = False,
    tls_cert: str | None = None,
    tls_key: str | None = None,
) -> tuple[TelemetryServer, threading.Thread]:
    server = TelemetryServer(
        (host, port),
        storage=storage,
        token=token,
        max_bundle_bytes=max_bundle_bytes,
        quiet=quiet,
    )
    if tls_cert or tls_key:
        if not tls_cert or not tls_key:
            server.server_close()
            raise ValueError("--tls-cert and --tls-key must be supplied together")
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.minimum_version = ssl.TLSVersion.TLSv1_2
        ctx.load_cert_chain(certfile=tls_cert, keyfile=tls_key)
        server.socket = ctx.wrap_socket(server.socket, server_side=True)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, thread


def _http_request(
    url: str,
    *,
    method: str = "GET",
    token: str | None = None,
    body: bytes | None = None,
    timeout: float = 5.0,
) -> tuple[int, dict[str, Any]]:
    headers = {"Accept": "application/json"}
    if token is not None:
        headers["Authorization"] = f"Bearer {token}"
    if body is not None:
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=body, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            raw = resp.read()
            return resp.status, json.loads(raw.decode("utf-8"))
    except urllib.error.HTTPError as exc:
        raw = exc.read()
        try:
            payload = json.loads(raw.decode("utf-8"))
        except Exception:
            payload = {"ok": False, "error": raw.decode("utf-8", "replace")}
        return exc.code, payload


def _selftest_bundle(files: list[tuple[str, str]]) -> tuple[bytes, str]:
    entries = []
    for name, content in files:
        data = content.encode("utf-8")
        entries.append(
            {
                "name": name,
                "sha256": sha256_hex(data),
                "size": len(data),
                "encoding": "utf-8",
                "content": content,
            }
        )
    payload = {
        "schema_version": 1,
        "source": "openlaunch-telemetry-selftest",
        "openlaunch_version": "selftest",
        "created_at": utc_now_iso(),
        "session_id": "2026-12-28_TESTVIN000000001",
        "brand": "fiat",
        "date": "2026-12-28",
        "vin": "VF11234567",
        "vin_redacted": True,
        "vin_sha256": sha256_hex(b"TESTVIN000000001"),
        "raw_vin_included": False,
        "files": entries,
    }
    raw = json.dumps(payload, separators=(",", ":"), sort_keys=True).encode("utf-8")
    return raw, sha256_hex(raw)


def selftest() -> int:
    checks: list[str] = []
    with tempfile.TemporaryDirectory(prefix="openlaunch-telemetry-selftest-") as tmp:
        storage = Path(tmp) / "store"
        token = "selftest-secret-token"
        server, thread = start_server(
            "127.0.0.1", 0, storage, token, quiet=True
        )
        port = server.server_address[1]
        base = f"http://127.0.0.1:{port}"
        try:
            assert MAX_BUNDLE_BYTES == 20 * 1024 * 1024
            checks.append("default_20mb_cap_constant")

            status, payload = _http_request(base + "/health")
            assert status == 200 and payload.get("ok") is True
            assert payload.get("max_bundle_bytes") == MAX_BUNDLE_BYTES
            checks.append("health_endpoint")

            raw, bundle_sha = _selftest_bundle(
                [
                    ("frames.jsonl", '{"dir":"tx","id":"0x7E0"}\n'),
                    ("raw.candump", "(1.0) can0 7E0#0322F190\n"),
                ]
            )
            status, payload = _http_request(
                base + API_PATH, method="POST", body=raw
            )
            assert status == 401 and payload.get("ok") is False
            checks.append("missing_token_rejected_401")

            status, payload = _http_request(
                base + API_PATH, method="POST", token="wrong-token", body=raw
            )
            assert status == 401 and payload.get("ok") is False
            checks.append("wrong_token_rejected_401")

            status, payload = _http_request(
                base + API_PATH, method="POST", token=token, body=raw
            )
            assert status == 200, payload
            assert payload.get("ok") is True
            assert payload.get("bundle_sha256") == bundle_sha
            assert payload.get("received_bytes") == len(raw)
            stored = Path(payload["stored_path"])
            assert stored.is_dir()
            assert stored.name == f"2026-12-28_{bundle_sha}"
            assert stored.parent.name == "fiat"
            assert (stored / "frames.jsonl").read_text(encoding="utf-8") == (
                '{"dir":"tx","id":"0x7E0"}\n'
            )
            assert (stored / "bundle.json").read_bytes() == raw
            ack_files = {f["name"]: f["sha256"] for f in payload["files"]}
            assert ack_files["frames.jsonl"] == sha256_hex(
                b'{"dir":"tx","id":"0x7E0"}\n'
            )
            checks.append("valid_upload_and_atomic_storage")

            conn = sqlite3.connect(str(storage / CATALOG_NAME))
            try:
                rows = conn.execute("SELECT COUNT(*) FROM bundles").fetchone()[0]
                files_rows = conn.execute(
                    "SELECT COUNT(*) FROM bundle_files"
                ).fetchone()[0]
                assert rows == 1 and files_rows == 2
                assert conn.execute(
                    "SELECT brand, date, size_bytes FROM bundles"
                ).fetchone() == ("fiat", "2026-12-28", len(raw))
            finally:
                conn.close()
            checks.append("sqlite_catalog_row")

            status, payload = _http_request(
                base + API_PATH, method="POST", token=token, body=raw
            )
            assert status == 200 and payload.get("duplicate") is True
            conn = sqlite3.connect(str(storage / CATALOG_NAME))
            try:
                assert conn.execute("SELECT COUNT(*) FROM bundles").fetchone()[0] == 1
            finally:
                conn.close()
            checks.append("duplicate_upload_idempotent")

            tampered_obj = json.loads(raw.decode("utf-8"))
            tampered_obj["files"][0]["content"] += "TAMPERED"
            tampered = json.dumps(
                tampered_obj, separators=(",", ":"), sort_keys=True
            ).encode("utf-8")
            status, payload = _http_request(
                base + API_PATH, method="POST", token=token, body=tampered
            )
            assert status == 400 and "sha256" in payload.get("error", ""), payload
            checks.append("file_sha256_mismatch_rejected")

            bad_name_entries = json.loads(raw.decode("utf-8"))
            bad_name_entries["session_id"] = "traversal"
            bad_name_entries["files"] = [
                {
                    "name": "../escape.txt",
                    "sha256": sha256_hex(b"x"),
                    "size": 1,
                    "content": "x",
                }
            ]
            bad_name_raw = json.dumps(bad_name_entries).encode("utf-8")
            status, payload = _http_request(
                base + API_PATH, method="POST", token=token, body=bad_name_raw
            )
            assert status == 400 and "traversal" in payload.get("error", "")
            checks.append("path_traversal_rejected")
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=2)

        # Oversize cap behavior (small cap on ephemeral server).
        small_storage = Path(tmp) / "small"
        small_server, small_thread = start_server(
            "127.0.0.1", 0, small_storage, token, max_bundle_bytes=1024, quiet=True
        )
        try:
            small_base = f"http://127.0.0.1:{small_server.server_address[1]}"
            big_raw, _ = _selftest_bundle(
                [("frames.jsonl", "x" * 2048)]
            )
            status, payload = _http_request(
                small_base + API_PATH,
                method="POST",
                token=token,
                body=big_raw,
            )
            assert status == 413 and payload.get("ok") is False
            checks.append("oversize_bundle_rejected_413")
        finally:
            small_server.shutdown()
            small_server.server_close()
            small_thread.join(timeout=2)

    print(
        json.dumps(
            {
                "selftest": "ok",
                "checks": checks,
                "max_bundle_bytes": MAX_BUNDLE_BYTES,
            },
            sort_keys=True,
        )
    )
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Self-hosted OpenLaunch debug telemetry receiver (stdlib only)"
    )
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8787)
    parser.add_argument("--storage", default="telemetry_data")
    parser.add_argument("--token-env", default=DEFAULT_TOKEN_ENV)
    parser.add_argument(
        "--max-bundle-bytes",
        type=int,
        default=MAX_BUNDLE_BYTES,
        help="per-bundle size cap (default 20 MB = 20971520 bytes)",
    )
    parser.add_argument("--tls-cert", default=None)
    parser.add_argument("--tls-key", default=None)
    parser.add_argument("--selftest", action="store_true")
    parser.add_argument("--quiet", action="store_true")
    args = parser.parse_args(argv)

    if args.selftest:
        try:
            return selftest()
        except AssertionError as exc:
            sys.stderr.write(f"selftest failed: {exc}\n")
            return 1

    token = os.environ.get(args.token_env, "")
    if not token:
        sys.stderr.write(
            json.dumps(
                {
                    "error": f"missing bearer token in environment variable {args.token_env}"
                }
            )
            + "\n"
        )
        return 2
    if args.max_bundle_bytes <= 0:
        sys.stderr.write(json.dumps({"error": "bad --max-bundle-bytes"}) + "\n")
        return 2
    storage = Path(args.storage)
    try:
        server, thread = start_server(
            args.host,
            args.port,
            storage,
            token,
            max_bundle_bytes=args.max_bundle_bytes,
            quiet=args.quiet,
            tls_cert=args.tls_cert,
            tls_key=args.tls_key,
        )
    except (OSError, ValueError) as exc:
        sys.stderr.write(json.dumps({"error": str(exc)}) + "\n")
        return 2
    sys.stdout.write(
        json.dumps(
            {
                "service": "openlaunch-telemetry",
                "addr": f"{args.host}:{server.server_address[1]}",
                "api": API_PATH,
                "storage": str(storage),
                "max_bundle_bytes": args.max_bundle_bytes,
                "tls": bool(args.tls_cert and args.tls_key),
            },
            sort_keys=True,
        )
        + "\n"
    )
    sys.stdout.flush()
    try:
        while thread.is_alive():
            thread.join(timeout=0.5)
    except KeyboardInterrupt:
        pass
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=2)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
