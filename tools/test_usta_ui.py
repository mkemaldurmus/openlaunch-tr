#!/usr/bin/env python3
"""End-to-end verification for the OpenLaunch Usta web UI/API (WP36).

Standard-library only. Runs the real `openlaunch-cli web` server in a fresh
temporary working directory under /tmp/opencode (never writing reports,
backups, sessions or recordings into the repository), exercises every
`/api/usta/*` endpoint, the token/Origin/Host/mode-escalation/read-only-MCP
security gates, real-mode (`--mode real`, RealReadOnly) blocks, the existing
`/api/unified/search` endpoint, and finally loads `/usta` in headless
Google Chrome (`--dump-dom`) to assert the SPA boots with zero captured JS
errors and shows all Turkish garage screens.

The unified SQLite database is only ever opened read-only by the server:
the repository's `data/openlaunch_unified.sqlite` is used when present
(never modified), otherwise the synthetic fixture
`crates/openlaunch-core/tests/fixtures/unified_mini.sqlite` is passed via
`--unified-db`.

Usage:
    python3 -B tools/test_usta_ui.py

Environment:
    OPENLAUNCH_BIN   optional path to openlaunch-cli (default:
                     target/release/openlaunch-cli)
    OPENLAUNCH_KEEP_TMP  set to 1 to keep the temporary test cwd
"""

from __future__ import annotations

import html
import http.client
import json
import os
import queue
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import traceback
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BIN = ROOT / "target" / "release" / "openlaunch-cli"
REAL_DB = ROOT / "data" / "openlaunch_unified.sqlite"
FIXTURE_DB = (
    ROOT / "crates" / "openlaunch-core" / "tests" / "fixtures" / "unified_mini.sqlite"
)
TMP_BASE = Path("/tmp/opencode")

REQUIRED_PRESET_TITLES = [
    "Fiat Egea",
    "Renault Clio",
    "Renault Megane",
    "VW Passat",
    "VW Golf",
    "Ford Focus",
    "Ford Transit",
    "Opel Astra",
    "Opel Corsa",
    "Hyundai i20",
    "Hyundai Tucson",
]

REQUIRED_SERVICE_IDS = [
    "oil-reset",
    "dpf-regen",
    "epb-retract",
    "battery-registration",
    "injector-coding",
    "throttle-relearn",
    "steering-angle-calibration",
    "abs-brake-bleed",
    "gearbox-adaptation",
    "proxy-alignment",
]

REQUIRED_CARD_IDS = [
    "motor",
    "sanziman",
    "abs",
    "airbag",
    "bcm",
    "gosterge",
    "epb",
    "direksiyon",
]

EXPECTED_CARD_TITLES = {
    "motor": "Motor",
    "sanziman": "Şanzıman",
    "abs": "ABS",
    "airbag": "Airbag",
    "bcm": "BCM / Gövde",
    "gosterge": "Gösterge",
    "epb": "EPB (Park Freni)",
    "direksiyon": "Direksiyon",
}

REQUIRED_ASSET_KEYWORDS = [
    "Akıllı Otomatik Bağlan",
    "Müşteri Raporu",
    "Arıza Kodları",
    "SHA-256",
    "Servis & Bakım",
    "Yağ / Servis Sıfırlama",
    "DPF Rejenerasyon",
    "EPB Balata Modu",
    "Akü Tanıtma",
    "Enjektör Kodlama",
    "Boğaz Kelebeği",
    "Direksiyon Açı",
    "ABS Hava Alma",
    "Şanzıman",
    "PROXI",
    "Canlı Değerler",
    "Grafik",
    "Gösterge",
    "Kayıt",
    "Marka & Model Seçimi",
    "Gizli Özellik",
    "Delphi Y-Kablo Öğrenme",
    "Sniff-Learn",
    "Kablo / Cihaz Doktoru",
    "Simülatör Demo Aracı",
    "Uzman / Ham Veri",
    "FTS5",
    "vehicle_verified:false",
    "MES A1-A6",
    "Güvenlik Modu",
    "Salt Okunur",
    "Arıza Silme",
    "Servis Yazma",
]

REQUIRED_SCREEN_IDS = [
    "screenScan",
    "screenSupport",
    "screenDtc",
    "screenService",
    "screenLive",
    "screenBrands",
    "screenCoding",
    "screenTools",
]

REQUIRED_DOM_HEADINGS = [
    "Akıllı Otomatik Bağlan",
    "Hangi Araçta Ne Yapabilirim?",
    "Müşteri Raporu",
    "Arıza Kodları",
    "Servis & Bakım",
    "Canlı Değerler",
    "Marka & Model Seçimi",
    "Gizli Özellik",
    "Araçlar & Doctor",
]

TOKEN_RE = re.compile(r'token\s*:\s*["\']([0-9a-fA-F]{16,})["\']')
META_TOKEN_RES = [
    re.compile(
        r'<meta[^>]*name=["\'](?:openlaunch[-_]?token|usta[-_]?token)["\'][^>]*content=["\']([0-9a-fA-F]{16,})["\']',
        re.I,
    ),
    re.compile(
        r'<meta[^>]*content=["\']([0-9a-fA-F]{16,})["\'][^>]*name=["\'](?:openlaunch[-_]?token|usta[-_]?token)["\']',
        re.I,
    ),
]

TURKISH_RE = re.compile(r"[çğıöşüÇĞİÖŞÜ]")
TURKISH_WORDS = (
    "arıza",
    "hata",
    "devre",
    "sensör",
    "sıcaklık",
    "yetersiz",
    "katalizör",
    "silindir",
    "motor",
    "hava",
    "yakıt",
    "ateşleme",
    "sinyal",
    "basınç",
    "düşük",
    "yüksek",
    "akış",
    "ölçer",
    "konum",
    "zamanlama",
    "sistem",
)


def short(value: object, limit: int = 320) -> str:
    text = value if isinstance(value, str) else str(value)
    text = re.sub(r"\s+", " ", text).strip()
    if len(text) > limit:
        text = text[:limit] + "…"
    return text


def looks_turkish(text: object) -> bool:
    if not isinstance(text, str) or not text.strip():
        return False
    if TURKISH_RE.search(text):
        return True
    low = text.lower()
    return any(word in low for word in TURKISH_WORDS)


def as_dict(value: object) -> dict:
    return value if isinstance(value, dict) else {}


def as_list(value: object) -> list:
    return value if isinstance(value, list) else []


class Checker:
    def __init__(self) -> None:
        self.passed = 0
        self.failed: list[tuple[str, str]] = []

    def check(self, name: str, cond: object, detail: str = "") -> bool:
        ok = bool(cond)
        if ok:
            self.passed += 1
            print(f"[PASS] {name}" + (f" — {detail}" if detail else ""))
        else:
            clean = short(detail, 500) if detail else ""
            self.failed.append((name, clean))
            print(f"[FAIL] {name}" + (f" — {clean}" if clean else ""))
        return ok

    def section(self, title: str) -> None:
        print(f"\n== {title} ==")

    def summary(self) -> int:
        total = self.passed + len(self.failed)
        print(
            f"\n=== SUMMARY: {self.passed}/{total} checks passed, "
            f"{len(self.failed)} failed ==="
        )
        if self.failed:
            print("FAILURES:")
            for name, detail in self.failed:
                print(f"  - {name}" + (f" — {detail}" if detail else ""))
            return 1
        print("ALL CHECKS PASSED")
        return 0


class HttpResponse:
    __slots__ = ("status", "headers", "body")

    def __init__(self, status: int, headers: dict[str, str], body: bytes) -> None:
        self.status = status
        self.headers = headers
        self.body = body

    @property
    def text(self) -> str:
        return self.body.decode("utf-8", "replace")

    def json(self) -> object:
        return json.loads(self.body.decode("utf-8"))


def http_call(
    port: int,
    method: str,
    path: str,
    headers: list[tuple[str, str]] | None = None,
    body: object = None,
    timeout: float = 60.0,
) -> HttpResponse:
    """Send one HTTP/1.1 request to 127.0.0.1:port with exact headers."""
    header_list = list(headers or [])
    body_bytes: bytes | None = None
    if body is not None:
        if isinstance(body, bytes):
            body_bytes = body
        elif isinstance(body, str):
            body_bytes = body.encode("utf-8")
        else:
            body_bytes = json.dumps(body, ensure_ascii=False).encode("utf-8")
        if not any(k.lower() == "content-length" for k, _ in header_list):
            header_list.append(("Content-Length", str(len(body_bytes))))
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    try:
        conn.putrequest(method, path, skip_host=True, skip_accept_encoding=True)
        for name, value in header_list:
            conn.putheader(name, value)
        conn.endheaders(body_bytes)
        resp = conn.getresponse()
        data = resp.read()
        resp_headers: dict[str, str] = {}
        for key, value in resp.getheaders():
            resp_headers[key.lower()] = value
        return HttpResponse(resp.status, resp_headers, data)
    finally:
        try:
            conn.close()
        except Exception:
            pass


def safe_json(resp: HttpResponse | None) -> dict | None:
    if resp is None:
        return None
    try:
        data = resp.json()
    except Exception:
        return None
    return data if isinstance(data, dict) else None


_USE_DEFAULT = object()


class UstaClient:
    def __init__(self, port: int, token: str) -> None:
        self.port = int(port)
        self.token = token
        self.host = f"127.0.0.1:{self.port}"
        self.origin = f"http://127.0.0.1:{self.port}"

    def request(
        self,
        method: str,
        path: str,
        body: object = None,
        *,
        token: object = _USE_DEFAULT,
        include_token: bool = True,
        host: object = _USE_DEFAULT,
        origin: object = _USE_DEFAULT,
        content_type: str | None = "application/json",
        extra_headers: list[tuple[str, str]] | None = None,
        timeout: float = 60.0,
    ) -> HttpResponse:
        headers: list[tuple[str, str]] = []
        host_val = self.host if host is _USE_DEFAULT else host
        if host_val is not None:
            headers.append(("Host", str(host_val)))
        if include_token:
            tok = self.token if token is _USE_DEFAULT else token
            if tok is not None:
                headers.append(("X-OpenLaunch-Token", str(tok)))
        origin_val = self.origin if origin is _USE_DEFAULT else origin
        if origin_val is not None:
            headers.append(("Origin", str(origin_val)))
        if body is not None and content_type is not None:
            headers.append(("Content-Type", content_type))
        if extra_headers:
            headers.extend(extra_headers)
        return http_call(self.port, method, path, headers=headers, body=body, timeout=timeout)


def api_json(
    ck: Checker,
    label: str,
    client: UstaClient,
    method: str,
    path: str,
    body: object = None,
    status: int = 200,
    **kwargs: object,
) -> dict | None:
    """Call an endpoint expecting JSON; record a FAIL if the call breaks."""
    try:
        resp = client.request(method, path, body=body, **kwargs)
    except Exception as exc:  # noqa: BLE001
        ck.check(label, False, f"request error: {type(exc).__name__}: {exc}")
        return None
    if resp.status != status:
        ck.check(
            label,
            False,
            f"HTTP {resp.status} (expected {status}) body={short(resp.text)}",
        )
        return None
    data = safe_json(resp)
    if data is None:
        ck.check(label, False, f"invalid JSON object: {short(resp.text)}")
        return None
    return data


def extract_token(html_text: str) -> str | None:
    match = TOKEN_RE.search(html_text)
    if match:
        return match.group(1)
    for regex in META_TOKEN_RES:
        match = regex.search(html_text)
        if match:
            return match.group(1)
    return None


def resolve_server_path(cwd: Path, raw: object) -> Path | None:
    if not isinstance(raw, str) or not raw.strip():
        return None
    path = Path(raw)
    if not path.is_absolute():
        path = cwd / path
    return path.resolve()


def normalize_asset_text(text: str) -> str:
    try:
        decoded = html.unescape(text)
    except Exception:
        decoded = text
    return re.sub(
        r"\\u([0-9a-fA-F]{4})",
        lambda m: chr(int(m.group(1), 16)),
        decoded,
    )


def normalize_dom_text(dom_html: str) -> str:
    without_tags = re.sub(r"<[^>]+>", " ", dom_html)
    return re.sub(r"\s+", " ", html.unescape(without_tags)).strip()


def get_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


def _pump_stream(
    stream: object,
    sink: list[str],
    line_queue: queue.Queue | None,
) -> None:
    try:
        while True:
            raw = stream.readline()  # type: ignore[attr-defined]
            if not raw:
                break
            line = raw.decode("utf-8", "replace").rstrip("\r\n")
            sink.append(line)
            if line_queue is not None:
                line_queue.put(line)
    except Exception:
        pass
    finally:
        try:
            stream.close()  # type: ignore[attr-defined]
        except Exception:
            pass


class ServerProcess:
    def __init__(
        self,
        name: str,
        proc: subprocess.Popen,
        port: int,
        addr: str,
    ) -> None:
        self.name = name
        self.proc = proc
        self.port = port
        self.addr = addr
        self.stdout_lines: list[str] = []
        self.stderr_lines: list[str] = []
        self._queue: queue.Queue = queue.Queue()
        self._threads: list[threading.Thread] = []
        for stream, sink, q in (
            (proc.stdout, self.stdout_lines, self._queue),
            (proc.stderr, self.stderr_lines, None),
        ):
            thread = threading.Thread(
                target=_pump_stream,
                args=(stream, sink, q),
                daemon=True,
            )
            thread.start()
            self._threads.append(thread)

    def stderr_tail(self, lines: int = 8) -> str:
        return " | ".join(self.stderr_lines[-lines:])

    def stop(self) -> None:
        proc = self.proc
        if proc.poll() is None:
            try:
                proc.terminate()
                proc.wait(timeout=4)
            except subprocess.TimeoutExpired:
                try:
                    proc.kill()
                    proc.wait(timeout=4)
                except Exception:
                    pass
            except Exception:
                pass
        for thread in self._threads:
            thread.join(timeout=1)


def start_server(
    bin_path: Path,
    db_path: Path,
    cwd: Path,
    extra_flags: list[str] | None = None,
    name: str = "sim",
    timeout: float = 15.0,
) -> ServerProcess:
    flags = list(extra_flags or [])
    port = get_free_port()
    addr = f"127.0.0.1:{port}"
    cmd = [str(bin_path), "--unified-db", str(db_path)] + flags + ["web", addr]
    proc = subprocess.Popen(
        cmd,
        cwd=str(cwd),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    server = ServerProcess(name, proc, port, addr)
    deadline = time.monotonic() + timeout
    try:
        serve_seen = False
        while time.monotonic() < deadline:
            line = None
            try:
                line = server._queue.get(timeout=0.1)
            except queue.Empty:
                line = None
            if line is not None:
                stripped = line.strip()
                if stripped.startswith("{"):
                    try:
                        obj = json.loads(stripped)
                    except Exception:
                        obj = None
                    if isinstance(obj, dict) and obj.get("command") == "serve":
                        reported = obj.get("addr")
                        if reported is not None and reported != addr:
                            raise RuntimeError(
                                f"server reported addr {reported!r}, expected {addr!r}"
                            )
                        serve_seen = True
                        break
            if proc.poll() is not None:
                raise RuntimeError(
                    f"server exited early rc={proc.returncode}: {server.stderr_tail()}"
                )
        if not serve_seen:
            raise RuntimeError(
                f"server did not emit serve JSON within {timeout:.0f}s: "
                f"{server.stderr_tail()}"
            )
        ready = False
        while time.monotonic() < deadline:
            try:
                with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                    ready = True
                    break
            except OSError:
                if proc.poll() is not None:
                    raise RuntimeError(
                        f"server exited before TCP readiness rc={proc.returncode}: "
                        f"{server.stderr_tail()}"
                    )
                time.sleep(0.05)
        if not ready:
            raise RuntimeError(
                f"server TCP port {port} not ready within {timeout:.0f}s: "
                f"{server.stderr_tail()}"
            )
        print(
            f"[INFO] {name} server ready on {addr} "
            f"(pid={proc.pid}, cmd={' '.join(cmd)})"
        )
        return server
    except Exception:
        server.stop()
        raise


def find_binary() -> tuple[Path | None, str]:
    env_bin = os.environ.get("OPENLAUNCH_BIN", "").strip()
    if env_bin:
        path = Path(env_bin)
        if path.is_file():
            return path.resolve(), ""
        return None, f"OPENLAUNCH_BIN={env_bin} does not exist or is not a file"
    if DEFAULT_BIN.is_file():
        return DEFAULT_BIN, ""
    return (
        None,
        f"missing release binary {DEFAULT_BIN}; run "
        "`cargo build --release --offline --locked` or set OPENLAUNCH_BIN",
    )


def find_db() -> tuple[Path | None, bool]:
    if REAL_DB.is_file():
        return REAL_DB.resolve(), True
    if FIXTURE_DB.is_file():
        return FIXTURE_DB.resolve(), False
    return None, False


def find_chrome() -> str | None:
    for name in ("google-chrome-stable", "google-chrome", "chromium", "chromium-browser"):
        path = shutil.which(name)
        if path:
            return path
    return None


def test_static(ck: Checker, port: int) -> tuple[str | None, str, dict[str, str]]:
    ck.section("Static UI (/usta) + embedded assets")
    host = f"127.0.0.1:{port}"
    try:
        resp = http_call(port, "GET", "/usta", headers=[("Host", host)], timeout=30)
    except Exception as exc:  # noqa: BLE001
        ck.check("GET /usta reachable without token", False, str(exc))
        return None, "", {}
    ck.check(
        "GET /usta without token returns 200",
        resp.status == 200,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    ctype = resp.headers.get("content-type", "")
    ck.check("GET /usta content-type text/html", "text/html" in ctype.lower(), ctype)
    index_html = resp.text
    bad_placeholders = sorted(
        set(
            re.findall(
                r"__OPENLAUNCH_[A-Za-z0-9_]*__|__USTA_[A-Za-z0-9_]*__",
                index_html,
            )
        )
    )
    ck.check(
        "GET /usta has no unresolved __OPENLAUNCH_*__/__USTA_*__ placeholders",
        not bad_placeholders,
        f"found={bad_placeholders[:6]}",
    )
    token = extract_token(index_html)
    ck.check(
        "GET /usta injects USTA_CONFIG token (hex >= 16)",
        bool(token),
        f"token_len={len(token) if token else 0}",
    )
    ck.check(
        "GET /usta has Turkish UI title/config strings (OpenLaunch Usta, Usta, tr)",
        "OpenLaunch Usta" in index_html
        and "Usta" in index_html
        and 'lang="tr"' in index_html,
        f"html_len={len(index_html)}",
    )
    ck.check(
        "GET /usta USTA_CONFIG mode is sim",
        bool(re.search(r'\bmode\s*:\s*["\']sim["\']', index_html))
        or '"mode":"sim"' in index_html,
        "mode config missing",
    )
    ck.check(
        "GET /usta contains Turkish mode label Simülasyon",
        "Simülasyon" in index_html,
        "missing Simülasyon",
    )

    asset_specs = [
        ("/usta/usta.css", "text/css"),
        ("/usta/core.js", "javascript"),
        ("/usta/charts.js", "javascript"),
        ("/usta/app.js", "javascript"),
    ]
    asset_texts: dict[str, str] = {"index.html": index_html}
    for path, expected_kind in asset_specs:
        try:
            asset_resp = http_call(
                port, "GET", path, headers=[("Host", host)], timeout=30
            )
        except Exception as exc:  # noqa: BLE001
            ck.check(f"GET {path} reachable", False, str(exc))
            continue
        ck.check(
            f"GET {path} returns 200",
            asset_resp.status == 200,
            f"HTTP {asset_resp.status} {short(asset_resp.text, 120)}",
        )
        ck.check(
            f"GET {path} non-empty",
            len(asset_resp.body) > 0,
            f"bytes={len(asset_resp.body)}",
        )
        asset_ct = asset_resp.headers.get("content-type", "")
        low_ct = asset_ct.lower()
        if expected_kind == "text/css":
            ct_ok = "text/css" in low_ct
        else:
            ct_ok = "javascript" in low_ct or "ecmascript" in low_ct
        ck.check(
            f"GET {path} content-type {expected_kind}",
            ct_ok,
            asset_ct,
        )
        text = asset_resp.text
        ck.check(
            f"GET {path} has no literal __OPENLAUNCH_TOKEN__/__OPENLAUNCH_* placeholder",
            "__OPENLAUNCH_TOKEN__" not in text and "__OPENLAUNCH_" not in text,
            "placeholder leaked into static asset",
        )
        if asset_resp.status == 200 and text:
            asset_texts[path.lstrip("/")] = text

    combined = "\n".join(
        normalize_asset_text(text) for text in asset_texts.values()
    )
    ck.check(
        "Assets contain 'OpenLaunch Usta' and 'Usta'",
        "OpenLaunch Usta" in combined and "Usta" in combined,
        f"assets={sorted(asset_texts)}",
    )
    for keyword in REQUIRED_ASSET_KEYWORDS:
        ck.check(
            f"Assets keyword present: {keyword}",
            keyword in combined,
            "not found across /usta + css/js assets",
        )
    return token, index_html, asset_texts


def test_security(ck: Checker, client: UstaClient, port: int, token: str) -> None:
    ck.section("Security: token, Origin/Host, Content-Type, mode escalation, MCP")

    resp = client.request("GET", "/api/usta/bootstrap", include_token=False)
    ck.check(
        "GET /api/usta/bootstrap without token -> 401",
        resp.status == 401,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    wrong_token = "0" * 63 + "1"
    if wrong_token == token:
        wrong_token = "f" * 64
    resp = client.request("GET", "/api/usta/bootstrap", token=wrong_token)
    ck.check(
        "GET /api/usta/bootstrap with wrong token -> 401",
        resp.status == 401,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    resp = client.request(
        "GET",
        "/api/usta/bootstrap",
        extra_headers=[("X-OpenLaunch-Token", token)],
    )
    ck.check(
        "GET /api/usta/bootstrap with duplicate token header -> 401",
        resp.status == 401,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    resp = client.request(
        "GET", "/api/usta/bootstrap", origin="http://evil.example"
    )
    ck.check(
        "Cross-origin Origin: http://evil.example -> 403",
        resp.status == 403,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    resp = client.request("GET", "/api/usta/bootstrap", origin="null")
    ck.check(
        "Origin: null -> 403",
        resp.status == 403,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    resp = client.request(
        "GET", "/api/usta/bootstrap", host="evil.example", origin=None
    )
    ck.check(
        "Non-loopback Host: evil.example -> 403",
        resp.status == 403,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    resp = client.request(
        "POST",
        "/api/usta/scan",
        body={"preset": "fiat-egea"},
        content_type=None,
    )
    ck.check(
        "POST /api/usta/scan without Content-Type -> 415",
        resp.status == 415,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    for mode_value in ("real", "real-write", "real-clear-dtc"):
        resp = client.request(
            "POST",
            "/api/usta/scan",
            body={"preset": "fiat-egea", "mode": mode_value},
        )
        data = safe_json(resp)
        err = str((data or {}).get("error", ""))
        ok = (
            resp.status == 400
            and isinstance(data, dict)
            and data.get("ok") is False
            and "not allowed" in err.lower()
        )
        ck.check(
            f"POST /api/usta/scan mode={mode_value} rejected 400 'not allowed'",
            ok,
            f"HTTP {resp.status} {short(resp.text)}",
        )

    resp = http_call(
        port, "GET", "/mcp", headers=[("Host", f"127.0.0.1:{port}")], timeout=30
    )
    ck.check(
        "GET /mcp -> 405",
        resp.status == 405,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    mcp_request = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "openlaunch",
            "arguments": {
                "args": ["write-did", "fiat", "0", "F199", "01"]
            },
        },
    }
    resp = http_call(
        port,
        "POST",
        "/mcp",
        headers=[
            ("Host", f"127.0.0.1:{port}"),
            ("Content-Type", "application/json"),
        ],
        body=mcp_request,
        timeout=30,
    )
    mcp_json = safe_json(resp)
    result = mcp_json.get("result") if isinstance(mcp_json, dict) else None
    is_error = isinstance(result, dict) and result.get("isError") is True
    text = ""
    if isinstance(result, dict):
        contents = result.get("content")
        if isinstance(contents, list) and contents and isinstance(contents[0], dict):
            text = str(contents[0].get("text", ""))
    ck.check(
        "POST /mcp tools/call write-did read-only rejected (isError=true)",
        resp.status == 200
        and is_error
        and ("not allowed" in text.lower() or "read-only" in text.lower()),
        f"HTTP {resp.status} {short(resp.text)}",
    )


def test_bootstrap(ck: Checker, client: UstaClient) -> None:
    ck.section("GET /api/usta/bootstrap")
    boot = api_json(ck, "GET /api/usta/bootstrap", client, "GET", "/api/usta/bootstrap")
    if boot is None:
        return
    ck.check("bootstrap ok=true", boot.get("ok") is True, str(boot.get("error", "")))
    ck.check(
        "bootstrap vehicle_verified=false", boot.get("vehicle_verified") is False
    )
    ck.check(
        "bootstrap mode=sim",
        boot.get("mode") == "sim",
        f"mode={boot.get('mode')!r}",
    )
    ck.check(
        "bootstrap mode_label_tr=Simülasyon",
        boot.get("mode_label_tr") == "Simülasyon",
        f"mode_label_tr={boot.get('mode_label_tr')!r}",
    )
    brands = as_list(boot.get("brands"))
    ck.check(
        "bootstrap brands length >= 35",
        isinstance(boot.get("brands"), list) and len(brands) >= 35,
        f"len={len(brands)}",
    )
    first = brands[0] if brands and isinstance(brands[0], dict) else {}
    ck.check(
        "bootstrap first brand is Fiat",
        first.get("id") == "fiat" and first.get("name_tr") == "Fiat",
        f"first={short(str(first), 120)}",
    )
    presets = as_list(boot.get("presets"))
    preset_titles = [
        p.get("title_tr") for p in presets if isinstance(p, dict)
    ]
    ck.check(
        "bootstrap presets length >= 11",
        isinstance(boot.get("presets"), list) and len(presets) >= 11,
        f"len={len(presets)}",
    )
    missing_titles = [
        title for title in REQUIRED_PRESET_TITLES if title not in preset_titles
    ]
    ck.check(
        "bootstrap presets include all 11 required Turkish titles",
        not missing_titles,
        f"missing={missing_titles} titles={preset_titles}",
    )

    mes = as_dict(boot.get("mes"))
    cables = as_list(mes.get("cables"))
    codes = [c.get("code") if isinstance(c, dict) else None for c in cables]
    colors = [c.get("color") if isinstance(c, dict) else None for c in cables]
    ck.check(
        "bootstrap MES cables A1-A6 exactly six entries",
        codes == ["A1", "A2", "A3", "A4", "A5", "A6"],
        f"codes={codes}",
    )
    ck.check(
        "bootstrap MES cables all have colored labels",
        len(cables) == 6
        and all(isinstance(c, str) and c.strip() for c in colors),
        f"colors={colors}",
    )
    ck.check(
        "bootstrap MES cable colors match Yeşil/Kırmızı/Sarı/Mor/Mavi/Gri",
        colors == ["Yeşil", "Kırmızı", "Sarı", "Mor", "Mavi", "Gri"],
        f"colors={colors}",
    )

    service_cards = as_list(boot.get("service_cards"))
    service_ids = [
        card.get("id") if isinstance(card, dict) else None
        for card in service_cards
    ]
    ck.check(
        "bootstrap service_cards length 10",
        isinstance(boot.get("service_cards"), list) and len(service_cards) == 10,
        f"len={len(service_cards)}",
    )
    ck.check(
        "bootstrap service_cards ids exact order",
        service_ids == REQUIRED_SERVICE_IDS,
        f"ids={service_ids}",
    )

    ports = as_dict(boot.get("ports"))
    required_port_keys = [
        "platform",
        "serial_by_id",
        "tty_usb",
        "tty_acm",
        "can",
        "vcan",
        "all_paths",
        "total",
        "note_tr",
    ]
    missing_port_keys = [key for key in required_port_keys if key not in ports]
    ck.check(
        "bootstrap ports has required discovery keys",
        not missing_port_keys,
        f"missing={missing_port_keys} keys={sorted(ports)}",
    )

    adapter = as_dict(boot.get("adapter"))
    ck.check(
        "bootstrap adapter present with label_tr",
        bool(adapter)
        and isinstance(adapter.get("label_tr"), str)
        and bool(adapter["label_tr"].strip()),
        short(str(adapter), 160),
    )
    safety = as_dict(boot.get("safety"))
    ck.check(
        "bootstrap safety.programming_blocked=true",
        safety.get("programming_blocked") is True,
        str(safety),
    )
    db = as_dict(boot.get("db"))
    ck.check(
        "bootstrap db.available=true",
        db.get("available") is True,
        f"available={db.get('available')} path={db.get('path')}",
    )


def test_brands(ck: Checker, client: UstaClient, using_real_db: bool) -> None:
    ck.section("Brands & brand DB detail")
    brands_data = api_json(ck, "GET /api/usta/brands", client, "GET", "/api/usta/brands")
    if brands_data is not None:
        ck.check(
            "brands ok=true", brands_data.get("ok") is True, str(brands_data.get("error", ""))
        )
        count = brands_data.get("count")
        brand_list = as_list(brands_data.get("brands"))
        ck.check(
            "brands count >= 35",
            isinstance(count, (int, float))
            and count >= 35
            and len(brand_list) >= 35,
            f"count={count} len={len(brand_list)}",
        )

    support_data = api_json(
        ck,
        "GET /api/usta/support",
        client,
        "GET",
        "/api/usta/support",
    )
    if support_data is not None:
        ck.check(
            "support ok=true", support_data.get("ok") is True, str(support_data.get("error", ""))
        )
        ck.check(
            "support vehicle_verified=false and guide_only=true",
            support_data.get("vehicle_verified") is False
            and support_data.get("guide_only") is True,
        )
        support_brands = as_list(support_data.get("brands"))
        fiat_support = next(
            (b for b in support_brands if isinstance(b, dict) and b.get("id") == "fiat"),
            None,
        )
        ck.check(
            "support brands >= 35 and fiat has ready functions",
            len(support_brands) >= 35
            and fiat_support is not None
            and len(as_list(fiat_support.get("functions"))) > 0
            and all(
                isinstance(fn, dict) and str(fn.get("title_tr", "")).strip()
                for fn in as_list(fiat_support.get("functions"))
            ),
            f"brands={len(support_brands)} fiat_functions={len(as_list((fiat_support or {}).get('functions'))) if isinstance(fiat_support, dict) else 0}",
        )
        if using_real_db and isinstance(fiat_support, dict):
            fiat_db = as_dict(fiat_support.get("db"))
            ck.check(
                "support fiat db available with positive coverage (real DB)",
                fiat_db.get("available") is True
                and isinstance(fiat_db.get("total"), (int, float))
                and fiat_db.get("total") > 0,
                f"db={fiat_db.get('available')} total={fiat_db.get('total')}",
            )

    brand_data = api_json(
        ck,
        "GET /api/usta/brand?brand=fiat",
        client,
        "GET",
        "/api/usta/brand?brand=fiat",
    )
    if brand_data is None:
        return
    ck.check(
        "brand fiat ok=true", brand_data.get("ok") is True, str(brand_data.get("error", ""))
    )
    ck.check(
        "brand fiat vehicle_verified=false",
        brand_data.get("vehicle_verified") is False,
    )
    brand_db = as_dict(brand_data.get("db"))
    counts = as_dict(brand_db.get("counts"))
    ck.check(
        "brand fiat db.available=true",
        brand_db.get("available") is True,
        f"error={brand_db.get('error')}",
    )
    if using_real_db:
        values = {key: counts.get(key) for key in ("dtcs", "dids", "proxi", "ecus")}
        bad = {
            key: value
            for key, value in values.items()
            if not (isinstance(value, (int, float)) and value > 0)
        }
        ck.check(
            "brand fiat counts dtcs/dids/proxi/ecus > 0 (real DB)",
            not bad,
            f"counts={values}",
        )
    else:
        shape_ok = all(
            key in counts
            and isinstance(counts.get(key), (int, float))
            and counts.get(key) >= 0
            for key in ("dtcs", "dids", "proxi", "ecus")
        )
        ck.check(
            "brand fiat counts keys valid (mini fixture shape)",
            shape_ok,
            f"counts={counts}",
        )
    functions = as_list(brand_data.get("functions"))
    ck.check(
        "brand fiat functions non-empty with title_tr",
        bool(functions)
        and all(
            isinstance(fn, dict) and bool(str(fn.get("title_tr", "")).strip())
            for fn in functions
        ),
        f"len={len(functions)}",
    )
    topology = brand_data.get("topology")
    topology_rows_ok = isinstance(topology, list) and all(
        isinstance(row, dict) and isinstance(row.get("ecu_name"), str)
        for row in as_list(topology)
    )
    ck.check(
        "brand fiat topology is a list of ECU rows",
        topology_rows_ok,
        f"type={type(topology).__name__} len={len(topology) if isinstance(topology, list) else 'n/a'}",
    )


def test_scan(ck: Checker, client: UstaClient) -> str | None:
    ck.section("POST /api/usta/scan (Fiat Egea + VW Golf + Ford Transit)")
    scan = api_json(
        ck,
        "POST /api/usta/scan fiat-egea",
        client,
        "POST",
        "/api/usta/scan",
        {"preset": "fiat-egea"},
    )
    fault_desc: str | None = None
    if scan is not None:
        ck.check(
            "scan fiat-egea ok=true",
            scan.get("ok") is True,
            f"error={short(scan.get('error', ''))}",
        )
        ck.check(
            "scan fiat-egea vehicle_verified=false",
            scan.get("vehicle_verified") is False,
        )
        vehicle = as_dict(scan.get("vehicle"))
        ck.check(
            "scan fiat-egea vehicle.title_tr='Fiat Egea'",
            vehicle.get("title_tr") == "Fiat Egea",
            f"vehicle={short(str(vehicle), 160)}",
        )
        cards = as_list(scan.get("cards"))
        card_ids = [c.get("id") for c in cards if isinstance(c, dict)]
        ck.check(
            "scan fiat-egea cards length 8",
            isinstance(scan.get("cards"), list) and len(cards) == 8,
            f"len={len(cards)}",
        )
        ck.check(
            "scan fiat-egea card ids exact order",
            card_ids == REQUIRED_CARD_IDS,
            f"ids={card_ids}",
        )
        titles = {
            c.get("id"): c.get("title_tr") for c in cards if isinstance(c, dict)
        }
        wrong_titles = {
            key: titles.get(key)
            for key, expected in EXPECTED_CARD_TITLES.items()
            if titles.get(key) != expected
        }
        ck.check(
            "scan fiat-egea Turkish card titles",
            not wrong_titles,
            f"wrong={wrong_titles}",
        )
        motor = next(
            (c for c in cards if isinstance(c, dict) and c.get("id") == "motor"),
            None,
        )
        motor_dtcs = as_list(motor.get("dtcs")) if isinstance(motor, dict) else []
        ck.check(
            "scan fiat-egea motor card has >=1 DTC",
            len(motor_dtcs) >= 1,
            f"len={len(motor_dtcs)}",
        )
        dtc0 = motor_dtcs[0] if motor_dtcs and isinstance(motor_dtcs[0], dict) else {}
        description = dtc0.get("description_tr")
        ck.check(
            "scan fiat-egea motor DTC description_tr non-empty Turkish",
            looks_turkish(description),
            f"description_tr={short(description, 120)}",
        )
        freeze_frame = dtc0.get("freeze_frame")
        ck.check(
            "scan fiat-egea motor DTC freeze_frame non-empty",
            isinstance(freeze_frame, list) and len(freeze_frame) > 0,
            f"freeze_frame={short(str(freeze_frame), 120)}",
        )
        if isinstance(description, str) and description.strip():
            fault_desc = description.strip()
        telemetry = as_dict(scan.get("telemetry"))
        voltage = telemetry.get("voltage_v")
        ck.check(
            "scan fiat-egea telemetry voltage_v >= 11",
            isinstance(voltage, (int, float)) and voltage >= 11,
            f"voltage_v={voltage}",
        )
        status_tr = telemetry.get("status_tr")
        ck.check(
            "scan fiat-egea telemetry status_tr non-empty",
            isinstance(status_tr, str) and bool(status_tr.strip()),
            f"status_tr={status_tr!r}",
        )

    for preset_id, expected_title in (
        ("vw-golf", "VW Golf"),
        ("ford-transit", "Ford Transit"),
    ):
        data = api_json(
            ck,
            f"POST /api/usta/scan {preset_id}",
            client,
            "POST",
            "/api/usta/scan",
            {"preset": preset_id},
        )
        if data is None:
            continue
        vehicle = as_dict(data.get("vehicle"))
        cards = as_list(data.get("cards"))
        ids = [c.get("id") for c in cards if isinstance(c, dict)]
        ck.check(
            f"scan {preset_id} ok=true + 8 cards + title {expected_title}",
            data.get("ok") is True
            and len(cards) == 8
            and vehicle.get("title_tr") == expected_title,
            f"ok={data.get('ok')} cards={len(cards)} "
            f"title={vehicle.get('title_tr')!r} err={short(data.get('error', ''), 120)}",
        )
        ck.check(
            f"scan {preset_id} card ids match required 8",
            ids == REQUIRED_CARD_IDS,
            f"ids={ids}",
        )
    return fault_desc


def test_report(
    ck: Checker,
    client: UstaClient,
    temp_cwd: Path,
    scan_fault_desc: str | None,
) -> None:
    ck.section("Customer report generation + report/file + traversal")
    report_name = "musteri-raporu.html"
    report_expected = (temp_cwd / "reports" / report_name).resolve()
    report = api_json(
        ck,
        "POST /api/usta/report fiat-egea",
        client,
        "POST",
        "/api/usta/report",
        {"preset": "fiat-egea", "html_file": report_name},
    )
    if report is not None:
        ck.check(
            "report ok=true",
            report.get("ok") is True,
            f"error={short(report.get('error', ''))}",
        )
        ck.check(
            "report report_file=musteri-raporu.html",
            report.get("report_file") == report_name,
            f"report_file={report.get('report_file')!r}",
        )
        reported = resolve_server_path(temp_cwd, report.get("report_path"))
        ck.check(
            "report path resolves inside temp cwd reports/",
            reported is not None
            and reported == report_expected
            and reported.is_relative_to(temp_cwd.resolve()),
            f"reported={report.get('report_path')!r} resolved={reported} "
            f"expected={report_expected}",
        )
    ck.check(
        "report file exists under temp cwd reports/",
        report_expected.is_file() and report_expected.stat().st_size > 0,
        str(report_expected),
    )
    report_html = (
        report_expected.read_text(encoding="utf-8", errors="replace")
        if report_expected.is_file()
        else ""
    )
    if report_html:
        unescaped = html.unescape(report_html)
        ck.check(
            "report HTML contains 'Müşteri Raporu'",
            "Müşteri Raporu" in report_html,
            f"len={len(report_html)}",
        )
        ck.check(
            "report HTML contains 'Fiat Egea'",
            "Fiat Egea" in unescaped,
            "vehicle title missing",
        )
        ck.check(
            "report HTML contains 'vehicle_verified:false'",
            "vehicle_verified:false" in report_html,
            "candidate-data banner missing",
        )
        if scan_fault_desc:
            ck.check(
                "report HTML contains Turkish fault description",
                scan_fault_desc in unescaped,
                f"looking_for={short(scan_fault_desc, 100)}",
            )
        else:
            ck.check(
                "report HTML contains Turkish fault description",
                'class="dtc"' in report_html and looks_turkish(unescaped),
                "scan fault description unavailable; checked DTC block fallback",
            )
    else:
        ck.check(
            "report HTML readable", False, "report file missing/empty"
        )

    file_resp = client.request(
        "GET", f"/api/usta/report/file?name={report_name}"
    )
    ck.check(
        "GET /api/usta/report/file with token returns 200",
        file_resp.status == 200,
        f"HTTP {file_resp.status} {short(file_resp.text)}",
    )
    file_ct = file_resp.headers.get("content-type", "")
    ck.check(
        "report/file content-type text/html",
        "text/html" in file_ct.lower(),
        file_ct,
    )
    ck.check(
        "report/file body contains Müşteri Raporu and saved HTML",
        "Müşteri Raporu" in file_resp.text
        and (not report_html or file_resp.text == report_html),
        f"body_len={len(file_resp.body)}",
    )

    evil_in_cwd = temp_cwd / "evil.html"
    evil_parent = temp_cwd.parent / "evil.html"
    traversal = client.request(
        "POST",
        "/api/usta/report",
        body={"preset": "fiat-egea", "html_file": "../evil.html"},
    )
    ck.check(
        "report html_file='../evil.html' traversal -> 400",
        traversal.status == 400,
        f"HTTP {traversal.status} {short(traversal.text)}",
    )
    ck.check(
        "report traversal wrote no file outside reports/",
        not evil_in_cwd.exists() and not evil_parent.exists(),
        f"temp_evil={evil_in_cwd.exists()} parent_evil={evil_parent.exists()}",
    )
    traversal_get = client.request(
        "GET", "/api/usta/report/file?name=../evil.html"
    )
    ck.check(
        "report/file name='../evil.html' traversal -> 400",
        traversal_get.status == 400,
        f"HTTP {traversal_get.status} {short(traversal_get.text)}",
    )


def test_dtcs(
    ck: Checker,
    client: UstaClient,
    temp_cwd: Path,
) -> tuple[str | None, str | None]:
    ck.section("DTC read, SHA-256 backup, and simulated clear")
    dtcs = api_json(
        ck,
        "GET /api/usta/dtcs?preset=fiat-egea",
        client,
        "GET",
        "/api/usta/dtcs?preset=fiat-egea",
    )
    if dtcs is not None:
        ck.check(
            "dtcs ok=true", dtcs.get("ok") is True, f"error={short(dtcs.get('error', ''))}"
        )
        ck.check(
            "dtcs vehicle_verified=false", dtcs.get("vehicle_verified") is False
        )
        total_faults = dtcs.get("total_faults")
        ck.check(
            "dtcs total_faults > 0",
            isinstance(total_faults, (int, float)) and total_faults > 0,
            f"total_faults={total_faults}",
        )
        modules = as_list(dtcs.get("modules"))
        ck.check(
            "dtcs modules non-empty",
            isinstance(dtcs.get("modules"), list) and len(modules) > 0,
            f"len={len(modules)}",
        )
        found_dtc: dict | None = None
        for module in modules:
            if not isinstance(module, dict):
                continue
            for item in as_list(module.get("dtcs")):
                if (
                    isinstance(item, dict)
                    and looks_turkish(item.get("description_tr"))
                    and isinstance(item.get("freeze_frame"), list)
                    and len(item["freeze_frame"]) > 0
                ):
                    found_dtc = item
                    break
            if found_dtc is not None:
                break
        ck.check(
            "dtcs has at least one DTC with Turkish description_tr + freeze_frame",
            found_dtc is not None,
            f"sample={short(str(found_dtc), 140) if found_dtc else 'none'}",
        )
        clear_info = as_dict(dtcs.get("clear"))
        ck.check(
            "dtcs clear.requires_backup=true",
            clear_info.get("requires_backup") is True,
            str(clear_info),
        )

    backup_file: str | None = None
    backup_sha: str | None = None
    backup = api_json(
        ck,
        "POST /api/usta/dtc/backup fiat-egea",
        client,
        "POST",
        "/api/usta/dtc/backup",
        {"preset": "fiat-egea"},
    )
    if backup is not None:
        ck.check(
            "dtc/backup ok=true",
            backup.get("ok") is True,
            f"error={short(backup.get('error', ''))}",
        )
        bf = backup.get("backup_file")
        sha = backup.get("backup_sha256")
        count = backup.get("count")
        ck.check(
            "dtc/backup backup_file ends .json (plain filename)",
            isinstance(bf, str)
            and bf.endswith(".json")
            and "/" not in bf
            and ".." not in bf,
            f"backup_file={bf!r}",
        )
        ck.check(
            "dtc/backup backup_sha256 is 64 hex chars",
            isinstance(sha, str) and bool(re.fullmatch(r"[0-9a-fA-F]{64}", sha)),
            f"backup_sha256={sha!r}",
        )
        ck.check(
            "dtc/backup count > 0",
            isinstance(count, (int, float)) and count > 0,
            f"count={count}",
        )
        if isinstance(bf, str) and bf:
            reported = resolve_server_path(
                temp_cwd, backup.get("backup_path") or f"backups/{bf}"
            )
            expected = (temp_cwd / "backups" / bf).resolve()
            path_ok = (
                reported is not None
                and reported == expected
                and reported.is_file()
                and reported.is_relative_to(temp_cwd.resolve())
            )
            ck.check(
                "dtc/backup file exists under temp cwd backups/",
                path_ok,
                f"path={reported} expected={expected}",
            )
            if path_ok and isinstance(sha, str):
                backup_file = bf
                backup_sha = sha

    if backup_file and backup_sha:
        resp = client.request(
            "POST",
            "/api/usta/dtc/clear",
            body={
                "preset": "fiat-egea",
                "backup_file": backup_file,
                "backup_sha256": backup_sha,
            },
        )
        data = safe_json(resp)
        ck.check(
            "dtc/clear without confirm -> 400",
            resp.status == 400
            and isinstance(data, dict)
            and data.get("ok") is False,
            f"HTTP {resp.status} {short(resp.text)}",
        )
        wrong_sha = (
            "0" * 64 if backup_sha.lower() != "0" * 64 else "1" * 64
        )
        resp = client.request(
            "POST",
            "/api/usta/dtc/clear",
            body={
                "preset": "fiat-egea",
                "backup_file": backup_file,
                "backup_sha256": wrong_sha,
                "confirm": True,
            },
        )
        data = safe_json(resp)
        ck.check(
            "dtc/clear wrong SHA-256 -> 400",
            resp.status == 400
            and isinstance(data, dict)
            and data.get("ok") is False,
            f"HTTP {resp.status} {short(resp.text)}",
        )
        resp = client.request(
            "POST",
            "/api/usta/dtc/clear",
            body={
                "preset": "fiat-egea",
                "backup_file": backup_file,
                "backup_sha256": backup_sha,
                "confirm": True,
            },
        )
        data = safe_json(resp)
        ck.check(
            "dtc/clear valid sim (confirm:true) -> 200 ok=true cleared=true",
            resp.status == 200
            and isinstance(data, dict)
            and data.get("ok") is True
            and data.get("cleared") is True,
            f"HTTP {resp.status} {short(resp.text)}",
        )
        ck.check(
            "dtc backup file still present after sim clear",
            (temp_cwd / "backups" / backup_file).is_file(),
            backup_file,
        )
    else:
        ck.check(
            "dtc/clear tests have valid backup artifact",
            False,
            "dtc backup failed earlier; clear assertions could not run",
        )
    return backup_file, backup_sha


def test_service(ck: Checker, client: UstaClient) -> dict:
    ck.section("Service routines + preflight gates")
    valid_preflight = {
        "kontak_acik": True,
        "motor_kapali": True,
        "aku_voltaji": 12.6,
        "kablo_rengi": "A1 Yeşil",
        "aday_onay": True,
    }
    resp = client.request(
        "POST",
        "/api/usta/service/run",
        body={"preset": "fiat-egea", "function_id": "oil-reset"},
    )
    data = safe_json(resp)
    ck.check(
        "service/run missing preflight -> 400 preflight_required=true",
        resp.status == 400
        and isinstance(data, dict)
        and data.get("ok") is False
        and data.get("preflight_required") is True,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    low_preflight = dict(valid_preflight)
    low_preflight["aku_voltaji"] = 11.0
    resp = client.request(
        "POST",
        "/api/usta/service/run",
        body={
            "preset": "fiat-egea",
            "function_id": "oil-reset",
            "preflight": low_preflight,
        },
    )
    data = safe_json(resp)
    ck.check(
        "service/run low voltage 11.0 -> 400",
        resp.status == 400
        and isinstance(data, dict)
        and data.get("ok") is False,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    oil = api_json(
        ck,
        "POST /api/usta/service/run oil-reset valid preflight",
        client,
        "POST",
        "/api/usta/service/run",
        {
            "preset": "fiat-egea",
            "function_id": "oil-reset",
            "preflight": dict(valid_preflight),
        },
    )
    if oil is not None:
        ck.check(
            "service/run oil-reset ok=true status=2 status_tr=Tamamlandı",
            oil.get("ok") is True
            and oil.get("status") == 2
            and oil.get("status_tr") == "Tamamlandı",
            f"ok={oil.get('ok')} status={oil.get('status')} "
            f"status_tr={oil.get('status_tr')!r} err={short(oil.get('error', ''), 140)}",
        )
    proxy = api_json(
        ck,
        "POST /api/usta/service/run proxy-alignment",
        client,
        "POST",
        "/api/usta/service/run",
        {
            "preset": "fiat-egea",
            "function_id": "proxy-alignment",
            "preflight": dict(valid_preflight),
        },
    )
    if proxy is not None:
        ck.check(
            "service/run proxy-alignment works on fiat",
            proxy.get("ok") is True
            and proxy.get("function_id") == "proxy-alignment",
            f"ok={proxy.get('ok')} function_id={proxy.get('function_id')!r} "
            f"status={proxy.get('status')} err={short(proxy.get('error', ''), 140)}",
        )
    resp = client.request(
        "POST",
        "/api/usta/service/run",
        body={
            "preset": "fiat-egea",
            "function_id": "bilinmeyen-fonksiyon-xyz",
            "preflight": dict(valid_preflight),
        },
    )
    data = safe_json(resp)
    err = str((data or {}).get("error", ""))
    ck.check(
        "service/run unknown function -> 400",
        resp.status == 400
        and isinstance(data, dict)
        and data.get("ok") is False
        and "unknown service function" in err.lower(),
        f"HTTP {resp.status} {short(resp.text)}",
    )
    return valid_preflight


def test_live(ck: Checker, client: UstaClient, temp_cwd: Path, using_real_db: bool) -> None:
    ck.section("Live values: sample, record, DB search, DB read")
    sample = api_json(
        ck,
        "GET /api/usta/live/sample fiat-egea",
        client,
        "GET",
        "/api/usta/live/sample?preset=fiat-egea&pids=0C,05,0D,11,04,42",
    )
    if sample is not None:
        ck.check(
            "live/sample ok=true",
            sample.get("ok") is True,
            f"error={short(sample.get('error', ''))}",
        )
        readings = as_list(sample.get("readings"))
        keys = [r.get("key") for r in readings if isinstance(r, dict)]
        ck.check(
            "live/sample readings length 6",
            isinstance(sample.get("readings"), list) and len(readings) == 6,
            f"len={len(readings)} keys={keys}",
        )
        ck.check(
            "live/sample contains rpm and voltage readings",
            "rpm" in keys and "voltage" in keys,
            f"keys={keys}",
        )
        telemetry = as_dict(sample.get("telemetry"))
        status_tr = telemetry.get("status_tr")
        ck.check(
            "live/sample telemetry.status_tr non-empty",
            isinstance(status_tr, str) and bool(status_tr.strip()),
            f"status_tr={status_tr!r}",
        )

    samples = [
        {"t_ms": 1000, "values": {"rpm": 820, "voltage": 12.6, "speed": 0}},
        {"t_ms": 2000, "values": {"rpm": 840, "voltage": 12.5, "speed": 0}},
    ]
    record = api_json(
        ck,
        "POST /api/usta/live/record fiat-egea",
        client,
        "POST",
        "/api/usta/live/record",
        {"preset": "fiat-egea", "samples": samples},
    )
    if record is not None:
        ck.check(
            "live/record ok=true",
            record.get("ok") is True,
            f"error={short(record.get('error', ''))}",
        )
        file_name = record.get("file")
        ck.check(
            "live/record file name ends .jsonl",
            isinstance(file_name, str) and file_name.endswith(".jsonl"),
            f"file={file_name!r}",
        )
        reported = resolve_server_path(
            temp_cwd,
            record.get("path")
            or (f"reports/{file_name}" if isinstance(file_name, str) else ""),
        )
        reports_dir = (temp_cwd / "reports").resolve()
        ck.check(
            "live/record file exists under temp cwd reports/",
            reported is not None
            and reported.is_file()
            and reported.is_relative_to(reports_dir),
            f"path={reported} reports_dir={reports_dir}",
        )
        if reported is not None and reported.is_file():
            lines = [
                line
                for line in reported.read_text(
                    encoding="utf-8", errors="replace"
                ).splitlines()
                if line.strip()
            ]
            valid_json = True
            try:
                for line in lines:
                    json.loads(line)
            except Exception:
                valid_json = False
            ck.check(
                "live/record JSONL line count matches samples (2 valid lines)",
                len(lines) == len(samples) and valid_json,
                f"lines={len(lines)} valid_json={valid_json}",
            )

    search = api_json(
        ck,
        "GET /api/usta/live/search brand=fiat q=F190",
        client,
        "GET",
        "/api/usta/live/search?brand=fiat&q=F190",
    )
    if search is not None:
        ck.check(
            "live/search ok=true",
            search.get("ok") is True,
            f"error={short(search.get('error', ''))}",
        )
        results = as_list(search.get("results"))
        ck.check(
            "live/search results is a list",
            isinstance(search.get("results"), list),
            f"type={type(search.get('results')).__name__}",
        )
        if using_real_db:
            ck.check(
                "live/search F190 results non-empty (real DB)",
                len(results) > 0,
                f"count={search.get('count')} len={len(results)}",
            )
        if results:
            rows_ok = all(
                isinstance(row, dict)
                and "formula" in row
                and "unit" in row
                for row in results
            )
            sample_keys = (
                sorted(results[0].keys()) if isinstance(results[0], dict) else None
            )
            ck.check(
                "live/search results have formula/unit fields",
                rows_ok,
                f"sample_keys={sample_keys}",
            )

    resp = client.request(
        "POST",
        "/api/usta/live/read",
        body={"preset": "fiat-egea", "query": "F190"},
    )
    ck.check(
        "live/read F190 returns HTTP 200",
        resp.status == 200,
        f"HTTP {resp.status} {short(resp.text)}",
    )
    read = safe_json(resp)
    if using_real_db:
        if read is None:
            ck.check("live/read F190 ok=true (real DB)", False, short(resp.text))
            ck.check(
                "live/read F190 has text/value/did fields", False, "no JSON body"
            )
            ck.check(
                "live/read F190 text/raw non-empty (VIN)", False, "no JSON body"
            )
        else:
            ck.check(
                "live/read F190 ok=true (real DB)",
                read.get("ok") is True,
                f"ok={read.get('ok')} "
                f"detail={short(read.get('error') or read.get('hint_tr') or '', 160)}",
            )
            fields_ok = all(key in read for key in ("did", "value", "text"))
            ck.check(
                "live/read F190 has text/value/did fields",
                fields_ok,
                f"keys={sorted(read.keys())[:24]}",
            )
            text_val = read.get("text") if isinstance(read.get("text"), str) else ""
            raw_val = read.get("raw") if isinstance(read.get("raw"), str) else ""
            ck.check(
                "live/read F190 text/raw non-empty (VIN or raw)",
                bool(text_val.strip() or raw_val.strip()),
                f"text={short(text_val, 90)} raw={short(raw_val, 60)}",
            )
    else:
        # Mini fixture has no fiat F190; graceful ok:false is tolerated when
        # the real repository DB is absent.
        if read is not None and read.get("ok") is True:
            fields_ok = all(key in read for key in ("did", "value", "text"))
            ck.check(
                "live/read F190 fixture ok=true has did/value/text fields",
                fields_ok,
                f"keys={sorted(read.keys())[:24]}",
            )


def test_proxi(
    ck: Checker, client: UstaClient, temp_cwd: Path, using_real_db: bool
) -> tuple[str | None, str | None]:
    ck.section("PROXI / coding: rows, SHA-256 backup, apply + gates")
    proxi = api_json(
        ck,
        "GET /api/usta/proxi brand=fiat",
        client,
        "GET",
        "/api/usta/proxi?brand=fiat&limit=20",
    )
    if proxi is not None:
        ck.check(
            "proxi ok=true",
            proxi.get("ok") is True,
            f"error={short(proxi.get('error', ''))}",
        )
        ck.check(
            "proxi vehicle_verified=false",
            proxi.get("vehicle_verified") is False,
        )
        rows = as_list(proxi.get("rows"))
        ck.check(
            "proxi rows is a list",
            isinstance(proxi.get("rows"), list),
            f"type={type(proxi.get('rows')).__name__}",
        )
        if using_real_db:
            ck.check(
                "proxi fiat rows non-empty (real DB)",
                len(rows) > 0,
                f"total={proxi.get('total')} count={proxi.get('count')}",
            )
        if rows:
            rows_ok = all(
                isinstance(row, dict)
                and all(key in row for key in ("identifier", "feature", "values_json"))
                for row in rows
            )
            sample_keys = (
                sorted(rows[0].keys()) if isinstance(rows[0], dict) else None
            )
            ck.check(
                "proxi rows have identifier/feature/values_json fields",
                rows_ok,
                f"sample_keys={sample_keys}",
            )

    backup_file: str | None = None
    backup_sha: str | None = None
    backup = api_json(
        ck,
        "POST /api/usta/proxi/backup fiat-egea",
        client,
        "POST",
        "/api/usta/proxi/backup",
        {"preset": "fiat-egea"},
    )
    if backup is not None:
        ck.check(
            "proxi/backup ok=true",
            backup.get("ok") is True,
            f"error={short(backup.get('error', ''))}",
        )
        bf = backup.get("backup_file")
        sha = backup.get("backup_sha256")
        ck.check(
            "proxi/backup backup_sha256 is 64 hex chars",
            isinstance(sha, str) and bool(re.fullmatch(r"[0-9a-fA-F]{64}", sha)),
            f"backup_sha256={sha!r}",
        )
        ck.check(
            "proxi/backup backup_file ends .json",
            isinstance(bf, str) and bf.endswith(".json"),
            f"backup_file={bf!r}",
        )
        if isinstance(bf, str) and bf:
            reported = resolve_server_path(
                temp_cwd, backup.get("backup_path") or f"backups/{bf}"
            )
            expected = (temp_cwd / "backups" / bf).resolve()
            path_ok = (
                reported is not None
                and reported == expected
                and reported.is_file()
                and reported.is_relative_to(temp_cwd.resolve())
            )
            ck.check(
                "proxi/backup file exists under temp cwd backups/",
                path_ok,
                f"path={reported}",
            )
            if path_ok and isinstance(sha, str):
                backup_file = bf
                backup_sha = sha

    preflight = {
        "kontak_acik": True,
        "motor_kapali": True,
        "aku_voltaji": 12.6,
        "aday_onay": True,
    }
    if backup_file and backup_sha:
        resp = client.request(
            "POST",
            "/api/usta/proxi/apply",
            body={
                "preset": "fiat-egea",
                "backup_file": backup_file,
                "backup_sha256": backup_sha,
                "data_hex": "01",
                "preflight": dict(preflight),
            },
        )
        data = safe_json(resp)
        ck.check(
            "proxi/apply missing onay -> 400",
            resp.status == 400
            and isinstance(data, dict)
            and data.get("ok") is False,
            f"HTTP {resp.status} {short(resp.text)}",
        )
        wrong_sha = (
            "0" * 64 if backup_sha.lower() != "0" * 64 else "1" * 64
        )
        resp = client.request(
            "POST",
            "/api/usta/proxi/apply",
            body={
                "preset": "fiat-egea",
                "backup_file": backup_file,
                "backup_sha256": wrong_sha,
                "data_hex": "01",
                "onay": True,
                "preflight": dict(preflight),
            },
        )
        data = safe_json(resp)
        ck.check(
            "proxi/apply wrong SHA-256 -> 400",
            resp.status == 400
            and isinstance(data, dict)
            and data.get("ok") is False,
            f"HTTP {resp.status} {short(resp.text)}",
        )
        applied = api_json(
            ck,
            "POST /api/usta/proxi/apply valid sim",
            client,
            "POST",
            "/api/usta/proxi/apply",
            {
                "preset": "fiat-egea",
                "backup_file": backup_file,
                "backup_sha256": backup_sha,
                "data_hex": "01",
                "onay": True,
                "preflight": dict(preflight),
            },
        )
        if applied is not None:
            ck.check(
                "proxi/apply valid sim ok=true applied=true",
                applied.get("ok") is True and applied.get("applied") is True,
                f"ok={applied.get('ok')} applied={applied.get('applied')} "
                f"err={short(applied.get('error', ''), 160)}",
            )
    else:
        ck.check(
            "proxi/apply tests have valid backup artifact",
            False,
            "proxi backup failed earlier; apply assertions could not run",
        )
    return backup_file, backup_sha


def test_sniff(
    ck: Checker,
    client: UstaClient,
    sniff_dirs: list[Path],
    sniff_tmp_base: Path,
) -> None:
    ck.section("Delphi Y-cable Sniff-Learn (passive demo + custom replay)")
    demo = api_json(
        ck,
        "POST /api/usta/sniff/learn demo",
        client,
        "POST",
        "/api/usta/sniff/learn",
        {"demo": True, "tool": "delphi_ds150e", "label": "e2e-demo"},
    )
    if demo is not None:
        ck.check(
            "sniff/learn demo ok=true",
            demo.get("ok") is True,
            f"error={short(demo.get('error', ''))}",
        )
        ck.check(
            "sniff/learn demo listen_only=true zero_tx=true",
            demo.get("listen_only") is True and demo.get("zero_tx") is True,
            f"listen_only={demo.get('listen_only')} zero_tx={demo.get('zero_tx')}",
        )
        cards = as_list(demo.get("lesson_cards"))
        ck.check(
            "sniff/learn demo lesson_cards >= 4 with Turkish titles",
            len(cards) >= 4
            and all(
                isinstance(card, dict)
                and bool(str(card.get("title_tr", "")).strip())
                for card in cards
            ),
            f"len={len(cards)}",
        )
        summary = demo.get("summary_tr")
        ck.check(
            "sniff/learn demo summary_tr contains 'Pasif Sniff'",
            isinstance(summary, str) and "Pasif Sniff" in summary,
            short(summary, 140),
        )
        result = as_dict(demo.get("result"))
        overlay = result.get("overlay_db")
        if isinstance(overlay, str) and overlay:
            overlay_path = Path(overlay).resolve()
            under = False
            try:
                under = overlay_path.is_relative_to(sniff_tmp_base)
            except Exception:
                under = False
            ck.check(
                "sniff/learn learned overlay under /tmp/opencode (not repo/data)",
                under and overlay_path.is_file(),
                f"overlay={overlay_path} base={sniff_tmp_base}",
            )
            if under and overlay_path.exists():
                sniff_dirs.append(overlay_path.parent)
        else:
            ck.check(
                "sniff/learn learned overlay path reported",
                False,
                f"result keys={sorted(result.keys())[:16]}",
            )

    replay = api_json(
        ck,
        "POST /api/usta/sniff/learn custom candump replay",
        client,
        "POST",
        "/api/usta/sniff/learn",
        {
            "candump": "7E0#0322F190\n7E8#0562F1905742\n",
            "tool": "delphi_ds150e",
            "label": "e2e-replay",
        },
    )
    if replay is not None:
        ck.check(
            "sniff/learn custom minimal replay ok=true",
            replay.get("ok") is True,
            f"error={short(replay.get('error', ''))}",
        )
        ck.check(
            "sniff/learn replay listen_only=true zero_tx=true",
            replay.get("listen_only") is True and replay.get("zero_tx") is True,
            f"listen_only={replay.get('listen_only')} zero_tx={replay.get('zero_tx')}",
        )
        replay_result = as_dict(replay.get("result"))
        overlay = replay_result.get("overlay_db")
        if isinstance(overlay, str) and overlay:
            overlay_path = Path(overlay).resolve()
            try:
                if overlay_path.is_relative_to(sniff_tmp_base) and overlay_path.exists():
                    sniff_dirs.append(overlay_path.parent)
            except Exception:
                pass


def test_doctor(ck: Checker, client: UstaClient) -> None:
    ck.section("Cable / device doctor")
    doctor = api_json(
        ck,
        "GET /api/usta/doctor brand=fiat",
        client,
        "GET",
        "/api/usta/doctor?brand=fiat",
    )
    if doctor is None:
        return
    ck.check(
        "doctor ok=true",
        doctor.get("ok") is True,
        f"error={short(doctor.get('error', ''))}",
    )
    ck.check(
        "doctor vehicle_verified=false",
        doctor.get("vehicle_verified") is False,
    )
    guide = as_dict(doctor.get("cable_guide"))
    guide_summary = guide.get("summary_tr")
    ck.check(
        "doctor cable_guide.summary_tr non-empty",
        isinstance(guide_summary, str) and bool(guide_summary.strip()),
        f"keys={sorted(guide.keys())[:14]}",
    )
    gate = doctor.get("security_gate")
    ck.check(
        "doctor security_gate present (JSON object)",
        isinstance(gate, dict) and bool(gate),
        f"type={type(gate).__name__}",
    )
    cables = as_list(as_dict(doctor.get("mes")).get("cables"))
    cable_codes = [c.get("code") if isinstance(c, dict) else None for c in cables]
    ck.check(
        "doctor mes cables A1-A6 six entries",
        cable_codes == ["A1", "A2", "A3", "A4", "A5", "A6"],
        f"codes={cable_codes}",
    )
    ports = as_dict(doctor.get("ports"))
    platform = ports.get("platform")
    if sys.platform.startswith("linux"):
        platform_ok = platform == "linux"
    else:
        platform_ok = isinstance(platform, str) and bool(platform)
    ck.check("doctor ports.platform=linux", platform_ok, f"platform={platform!r}")


def test_unified_search(ck: Checker, client: UstaClient) -> None:
    ck.section("Existing unified API search")
    result = api_json(
        ck,
        "GET /api/unified/search?q=P0301&limit=3",
        client,
        "GET",
        "/api/unified/search?q=P0301&limit=3",
    )
    if result is None:
        return
    ck.check(
        "unified search ok=true",
        result.get("ok") is True,
        f"error={short(result.get('error', ''))}",
    )
    ck.check(
        "unified search vehicle_verified=false",
        result.get("vehicle_verified") is False,
    )
    ck.check(
        "unified search results is a list",
        isinstance(result.get("results"), list),
        f"type={type(result.get('results')).__name__}",
    )


def test_real_mode(
    ck: Checker,
    bin_path: Path,
    db_path: Path,
    temp_cwd: Path,
    valid_preflight: dict,
    dtc_backup_file: str | None,
    dtc_backup_sha: str | None,
    proxi_backup_file: str | None,
    proxi_backup_sha: str | None,
) -> None:
    ck.section("RealReadOnly server (--mode real) safety gates")
    real_srv: ServerProcess | None = None
    try:
        try:
            real_srv = start_server(
                bin_path,
                db_path,
                temp_cwd,
                extra_flags=["--mode", "real"],
                name="real",
            )
        except Exception as exc:  # noqa: BLE001
            ck.check("real server starts with --mode real", False, str(exc))
            return
        port = real_srv.port
        host = f"127.0.0.1:{port}"
        index = http_call(
            port, "GET", "/usta", headers=[("Host", host)], timeout=30
        )
        ck.check(
            "real server GET /usta returns 200",
            index.status == 200,
            f"HTTP {index.status} {short(index.text)}",
        )
        real_token = extract_token(index.text)
        ck.check(
            "real server /usta injects token",
            bool(real_token),
            f"token_len={len(real_token) if real_token else 0}",
        )
        mode_sim_pattern = bool(re.search(r'\bmode\s*:\s*["\']real["\']', index.text))
        ck.check(
            "real server /usta config mode=real + label Salt Okunur",
            mode_sim_pattern and "Salt Okunur" in index.text,
            f"mode_match={mode_sim_pattern} salt_okunur={'Salt Okunur' in index.text}",
        )
        if not real_token:
            return
        client = UstaClient(port, real_token)
        boot = api_json(
            ck,
            "GET /api/usta/bootstrap (real)",
            client,
            "GET",
            "/api/usta/bootstrap",
        )
        if boot is not None:
            ck.check(
                "real bootstrap mode=real",
                boot.get("mode") == "real",
                f"mode={boot.get('mode')!r}",
            )
            ck.check(
                "real bootstrap mode_label_tr=Salt Okunur",
                boot.get("mode_label_tr") == "Salt Okunur",
                f"mode_label_tr={boot.get('mode_label_tr')!r}",
            )
            safety = as_dict(boot.get("safety"))
            ck.check(
                "real bootstrap safety read_only=true programming_blocked=true allows_writing=false",
                safety.get("read_only") is True
                and safety.get("programming_blocked") is True
                and safety.get("allows_writing") is False,
                str(safety),
            )

        if dtc_backup_file and dtc_backup_sha:
            backup_path = temp_cwd / "backups" / dtc_backup_file
            ck.check(
                "dtc backup file present before real clear attempt",
                backup_path.is_file(),
                str(backup_path),
            )
            resp = client.request(
                "POST",
                "/api/usta/dtc/clear",
                body={
                    "preset": "fiat-egea",
                    "backup_file": dtc_backup_file,
                    "backup_sha256": dtc_backup_sha,
                    "confirm": True,
                },
            )
            data = safe_json(resp)
            ck.check(
                "real dtc/clear -> HTTP 200 ok=false blocked=true",
                resp.status == 200
                and isinstance(data, dict)
                and data.get("ok") is False
                and data.get("blocked") is True,
                f"HTTP {resp.status} {short(resp.text)}",
            )
        else:
            ck.check(
                "real dtc/clear blocked (valid backup artifact available)",
                False,
                "dtc backup missing from earlier failure",
            )

        resp = client.request(
            "POST",
            "/api/usta/service/run",
            body={
                "preset": "fiat-egea",
                "function_id": "oil-reset",
                "preflight": dict(valid_preflight),
            },
        )
        data = safe_json(resp)
        ck.check(
            "real service/run valid preflight -> HTTP 200 ok=false blocked=true",
            resp.status == 200
            and isinstance(data, dict)
            and data.get("ok") is False
            and data.get("blocked") is True,
            f"HTTP {resp.status} {short(resp.text)}",
        )

        if proxi_backup_file and proxi_backup_sha:
            resp = client.request(
                "POST",
                "/api/usta/proxi/apply",
                body={
                    "preset": "fiat-egea",
                    "backup_file": proxi_backup_file,
                    "backup_sha256": proxi_backup_sha,
                    "data_hex": "01",
                    "onay": True,
                    "preflight": {
                        "kontak_acik": True,
                        "motor_kapali": True,
                        "aku_voltaji": 12.6,
                        "aday_onay": True,
                    },
                },
            )
            data = safe_json(resp)
            ck.check(
                "real proxi/apply valid backup -> HTTP 200 ok=false blocked=true",
                resp.status == 200
                and isinstance(data, dict)
                and data.get("ok") is False
                and data.get("blocked") is True,
                f"HTTP {resp.status} {short(resp.text)}",
            )
        else:
            ck.check(
                "real proxi/apply blocked (valid backup artifact available)",
                False,
                "proxi backup missing from earlier failure",
            )

        resp = client.request(
            "POST",
            "/api/run",
            body={"args": ["brands"], "mode": "sim"},
        )
        data = safe_json(resp)
        ck.check(
            "real POST /api/run mode=sim escalation -> 400 'not allowed'",
            resp.status == 400
            and isinstance(data, dict)
            and data.get("ok") is False
            and "not allowed" in str(data.get("error", "")).lower(),
            f"HTTP {resp.status} {short(resp.text)}",
        )
        resp = client.request(
            "POST",
            "/api/usta/scan",
            body={"preset": "fiat-egea", "mode": "sim"},
        )
        data = safe_json(resp)
        ck.check(
            "real POST /api/usta/scan body mode=sim -> 400 'not allowed'",
            resp.status == 400
            and isinstance(data, dict)
            and data.get("ok") is False
            and "not allowed" in str(data.get("error", "")).lower(),
            f"HTTP {resp.status} {short(resp.text)}",
        )
    finally:
        if real_srv is not None:
            real_srv.stop()


def test_headless_chrome(
    ck: Checker, chrome: str | None, port: int, temp_cwd: Path
) -> None:
    ck.section("Headless Google Chrome UI verification (dump-dom)")
    ck.check(
        "Chrome binary available (google-chrome-stable/chrome/chromium)",
        chrome is not None,
        chrome or "no chrome binary found in PATH",
    )
    if not chrome:
        return

    url = f"http://127.0.0.1:{port}/usta"

    def run_chrome(budget_ms: int) -> tuple[int | None, str, str]:
        profile = Path(
            tempfile.mkdtemp(prefix="chrome-profile-", dir=str(temp_cwd))
        )
        cmd = [
            chrome,
            "--headless=new",
            "--no-sandbox",
            "--disable-gpu",
            "--disable-dev-shm-usage",
            f"--user-data-dir={profile}",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-background-networking",
            "--disable-sync",
            "--metrics-recording-only",
            "--mute-audio",
            f"--virtual-time-budget={budget_ms}",
            "--dump-dom",
            url,
        ]
        try:
            proc = subprocess.run(cmd, capture_output=True, timeout=40)
            return (
                proc.returncode,
                proc.stdout.decode("utf-8", "replace"),
                proc.stderr.decode("utf-8", "replace"),
            )
        except subprocess.TimeoutExpired as exc:
            return None, "", f"timeout after 40s: {exc}"
        finally:
            shutil.rmtree(profile, ignore_errors=True)

    returncode, dom, stderr_text = run_chrome(12000)
    booted = 'data-usta-ready="1"' in dom or "__USTA_BOOTED" in dom
    if returncode == 0 and not booted:
        # Give the async bootstrap slightly more virtual time before failing.
        returncode2, dom2, stderr2 = run_chrome(15000)
        if returncode2 == 0 and (
            'data-usta-ready="1"' in dom2 or "__USTA_BOOTED" in dom2
        ):
            returncode, dom, stderr_text = returncode2, dom2, stderr2
            booted = True

    ck.check(
        "headless Chrome exit code 0",
        returncode == 0,
        f"rc={returncode} stderr={short(stderr_text, 300)}",
    )
    ck.check(
        'dumped DOM contains booted marker (data-usta-ready="1" / __USTA_BOOTED)',
        'data-usta-ready="1"' in dom or "__USTA_BOOTED" in dom,
        f"dom_len={len(dom)} head={short(dom[:200])}",
    )
    error_match = re.search(
        r'<pre[^>]*id="__usta_js_errors"[^>]*>(.*?)</pre>',
        dom,
        re.S | re.I,
    )
    if error_match is None:
        ck.check(
            "DOM contains #__usta_js_errors collector element",
            False,
            f"dom_len={len(dom)}",
        )
    else:
        collector = html.unescape(error_match.group(1)).strip()
        ck.check(
            "#__usta_js_errors is empty (0 JS errors)",
            collector == "",
            f"collector={short(collector, 320)}",
        )
    ck.check(
        "Chrome stderr contains no 'Uncaught' JS exception",
        "Uncaught" not in stderr_text,
        f"stderr={short(stderr_text, 320)}",
    )

    dom_text = normalize_dom_text(dom)
    for label in (
        "OpenLaunch Usta",
        "Bağlantı",
        "Güvenlik Modu",
        "Simülatör Demo Aracı",
        "Akıllı Otomatik Bağlan",
    ):
        ck.check(
            f"DOM text contains UI label: {label}",
            label in dom_text,
            f"dom_text_len={len(dom_text)}",
        )
    demo_preset_present = "Fiat Egea" in dom_text
    ck.check(
        "DOM rendered bootstrap demo preset 'Fiat Egea'",
        demo_preset_present,
        ""
        if demo_preset_present
        else "bootstrap JSON may not have rendered into demo strip",
    )
    for screen_id in REQUIRED_SCREEN_IDS:
        screen_present = f'id="{screen_id}"' in dom
        ck.check(
            f"DOM contains screen #{screen_id}",
            screen_present,
            "" if screen_present else "screen id missing",
        )
    for heading in REQUIRED_DOM_HEADINGS:
        ck.check(
            f"DOM Turkish heading present: {heading}",
            heading in dom_text,
            f"dom_text_len={len(dom_text)}",
        )


def run_checks(
    ck: Checker,
    bin_path: Path,
    db_path: Path,
    using_real_db: bool,
    chrome: str | None,
    temp_cwd: Path,
) -> None:
    sim_srv: ServerProcess | None = None
    sniff_dirs: list[Path] = []
    sniff_tmp_base = (Path(tempfile.gettempdir()) / "opencode").resolve()
    try:
        try:
            sim_srv = start_server(bin_path, db_path, temp_cwd, name="sim")
        except Exception as exc:  # noqa: BLE001
            ck.check("sim web server starts and emits serve JSON", False, str(exc))
            return
        port = sim_srv.port
        token, _index_html, _assets = test_static(ck, port)
        if not token:
            ck.check(
                "API tests aborted: /usta token extraction failed",
                False,
                "no token available",
            )
            return
        client = UstaClient(port, token)

        test_security(ck, client, port, token)
        test_bootstrap(ck, client)
        test_brands(ck, client, using_real_db)
        scan_fault_desc = test_scan(ck, client)
        test_report(ck, client, temp_cwd, scan_fault_desc)
        dtc_backup_file, dtc_backup_sha = test_dtcs(ck, client, temp_cwd)
        valid_preflight = test_service(ck, client)
        test_live(ck, client, temp_cwd, using_real_db)
        proxi_backup_file, proxi_backup_sha = test_proxi(
            ck, client, temp_cwd, using_real_db
        )
        test_sniff(ck, client, sniff_dirs, sniff_tmp_base)
        test_doctor(ck, client)
        test_unified_search(ck, client)
        test_real_mode(
            ck,
            bin_path,
            db_path,
            temp_cwd,
            valid_preflight,
            dtc_backup_file,
            dtc_backup_sha,
            proxi_backup_file,
            proxi_backup_sha,
        )
        test_headless_chrome(ck, chrome, port, temp_cwd)
    finally:
        if sim_srv is not None:
            sim_srv.stop()
        for directory in sniff_dirs:
            try:
                resolved = directory.resolve()
                if resolved.is_relative_to(sniff_tmp_base):
                    shutil.rmtree(resolved, ignore_errors=True)
            except Exception:
                pass


def main() -> int:
    ck = Checker()
    ck.section("Environment / prerequisites")
    bin_path, bin_error = find_binary()
    ck.check(
        "openlaunch-cli binary located",
        bin_path is not None,
        str(bin_path) if bin_path else bin_error,
    )
    db_path, using_real_db = find_db()
    ck.check(
        "unified SQLite DB located (repo DB or fixture)",
        db_path is not None,
        str(db_path)
        if db_path
        else f"missing {REAL_DB} and {FIXTURE_DB}",
    )
    chrome = find_chrome()
    ck.check(
        "chrome/google-chrome-stable binary located",
        chrome is not None,
        chrome or "google-chrome-stable/google-chrome/chromium not found in PATH",
    )
    if bin_path is None or db_path is None:
        print("\nPrerequisite failure; aborting before server start.")
        return ck.summary()
    assert bin_path is not None and db_path is not None
    print(
        f"[INFO] binary={bin_path} | db={db_path} "
        f"(real_db={using_real_db}, size={db_path.stat().st_size}) | "
        f"chrome={chrome}"
    )
    db_before = (db_path.stat().st_size, db_path.stat().st_mtime_ns)

    temp_cwd: Path | None = None
    try:
        TMP_BASE.mkdir(parents=True, exist_ok=True)
        temp_cwd = Path(
            tempfile.mkdtemp(prefix="usta-e2e-", dir=str(TMP_BASE))
        ).resolve()
        print(f"[INFO] temp_cwd={temp_cwd}")
        run_checks(ck, bin_path, db_path, using_real_db, chrome, temp_cwd)
    except Exception as exc:  # noqa: BLE001
        ck.check(
            "test harness completed without unexpected error",
            False,
            f"{type(exc).__name__}: {exc}",
        )
        traceback.print_exc()
    finally:
        if temp_cwd is not None and not os.environ.get("OPENLAUNCH_KEEP_TMP"):
            shutil.rmtree(temp_cwd, ignore_errors=True)
        elif temp_cwd is not None:
            print(f"[INFO] kept temp_cwd={temp_cwd}")

    try:
        db_after = (db_path.stat().st_size, db_path.stat().st_mtime_ns)
    except OSError as exc:
        ck.check(
            "unified DB file size/mtime unchanged (read-only)",
            False,
            f"stat failed: {exc}",
        )
    else:
        ck.check(
            "unified DB file size/mtime unchanged (read-only)",
            db_before == db_after,
            f"before={db_before} after={db_after}",
        )
    return ck.summary()


if __name__ == "__main__":
    sys.exit(main())
