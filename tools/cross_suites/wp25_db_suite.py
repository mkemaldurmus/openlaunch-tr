#!/usr/bin/env python3
"""WP25 cross-suite: DB-driven ECU topology scanner & live-db reader.

End-to-end verification of ``scan --from-db``, ``health --from-db`` and
``live-db`` against the real unified SQLite topology for both 11-bit
(VAG/Ford/Renault) and 29-bit (Fiat/Alfa) brands using:

* the built-in deterministic simulator (``--mode sim`` default), and
* independent loopback transports:
  - ELM327 ASCII over TCP (minimal ELM327 responder),
  - Lawicel SLCAN over a PTY (strict ``t``/``T`` frames, 11-bit + 29-bit).

Usage::

    python3 tools/cross_suites/wp25_db_suite.py --root . --json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pty as pty_mod
import re
import select
import socket
import sqlite3
import subprocess
import sys
import threading
import time
import tty
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[2]
TMP_BASE = "/tmp/opencode" if Path("/tmp/opencode").is_dir() else None
CLI_TIMEOUT = 45.0

BRANDS = [
    # (cli_brand, db_brand, addressing)
    ("vag", "volkswagen", "11bit"),
    ("ford", "ford", "11bit"),
    ("renault", "renault", "11bit"),
    ("fiat", "fiat", "29bit"),
    ("alfa", "alfaromeo", "29bit"),
]

_LIVE_QUERIES = {
    "vag": "2002",
    "ford": "F190",
    "renault": "F190",
    "fiat": "2002",
    "alfa": "2002",
}

SLOTS = {"ford": (0x7E0, 0x7E8), "vag": (0x7E0, 0x7E8), "renault": (0x7E0, 0x7E8),
         "fiat": (0x18DA10F1, 0x18DAF110), "alfa": (0x18DA10F1, 0x18DAF110)}


def _one_line(text: Any, limit: int = 420) -> str:
    return re.sub(r"\s+", " ", str(text)).strip()[:limit]


def _record(results: list[dict], name: str, ok: bool | None, detail: str = "") -> None:
    status = "SKIP" if ok is None else ("PASS" if ok else "FAIL")
    results.append(
        {
            "name": name,
            "status": status,
            "ok": ok,
            "detail": _one_line(detail),
        }
    )


def _parse_json(stdout: str) -> dict[str, Any] | None:
    text = stdout.strip()
    if not text:
        return None
    for candidate in (text, text.splitlines()[-1]):
        try:
            value = json.loads(candidate)
            if isinstance(value, dict):
                return value
        except Exception:
            pass
    start = text.find("{")
    end = text.rfind("}")
    if start >= 0 and end > start:
        try:
            value = json.loads(text[start : end + 1])
            if isinstance(value, dict):
                return value
        except Exception:
            pass
    return None


def _run_cli(
    cli: Path, root: Path, args: list[str], timeout: float = CLI_TIMEOUT
) -> tuple[int, str, str]:
    try:
        proc = subprocess.run(
            [str(cli), *args],
            cwd=str(root),
            capture_output=True,
            text=True,
            errors="replace",
            timeout=timeout,
        )
        return proc.returncode, proc.stdout, proc.stderr
    except subprocess.TimeoutExpired as exc:
        return -9, str(exc.stdout or ""), f"timeout after {timeout}s"


_TOPOLOGY_BRAND_GROUPS = {
    "volkswagen": ["volkswagen", "audi", "skoda", "seat", "cupra", "porsche"],
    "fiat": ["fiat", "alfaromeo", "alfa", "lancia", "stellantis"],
    "renault": ["renault", "dacia"],
    "ford": ["ford"],
    "alfaromeo": ["alfaromeo"],
}


def _load_topology(db_path: Path, brand: str) -> dict[int, list[tuple[int, str]]]:
    """Return {tx_id: [(rx_id, addressing), ...]} for one brand/group.

    Several ECUs can legitimately answer on different response IDs for the
    same functional request ID (e.g. BMW 0x6F1 broadcast), so keep every
    distinct (rx, addressing) candidate per TX for the loopback responders.
    """
    con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    try:
        members = _TOPOLOGY_BRAND_GROUPS.get(brand, [brand])
        ph = ",".join("?" for _ in members)
        rows = con.execute(
            f"SELECT tx_id, rx_id, addressing FROM ecu_topology WHERE brand IN ({ph})",
            tuple(members),
        ).fetchall()
    finally:
        con.close()
    out: dict[int, list[tuple[int, str]]] = {}
    for tx, rx, addr in rows:
        entry = (int(rx), str(addr))
        bucket = out.setdefault(int(tx), [])
        if entry not in bucket:
            bucket.append(entry)
    return out


def _snapshot(path: Path) -> tuple[int, int, str]:
    st = path.stat()
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            digest.update(chunk)
    return st.st_size, st.st_mtime_ns, digest.hexdigest()


def _iso_tp_frames(payload: bytes, pad: int = 0x00) -> list[list[int]]:
    if len(payload) <= 7:
        frame = [len(payload)] + list(payload)
        return [frame]
    length = len(payload)
    first = [0x10 | ((length >> 8) & 0x0F), length & 0xFF] + list(payload[:6])
    frames = [first]
    rest = payload[6:]
    seq = 1
    while rest:
        chunk = list(rest[:7])
        rest = rest[7:]
        frames.append([0x20 | (seq & 0x0F)] + chunk)
        seq += 1
    return [f + [pad] * (8 - len(f)) if len(f) < 8 else f for f in frames]


def _uds_response(payload: bytes) -> list[bytes] | None:
    """Minimal read-only UDS ECU response for scan/health/live-db requests."""
    if len(payload) < 2:
        return None
    sid = payload[0]
    if sid == 0x10 and len(payload) >= 2:
        return [bytes([0x50, payload[1]])]
    if sid == 0x19 and len(payload) >= 3 and payload[1] == 0x02:
        # 0x59 0x02 0xFF + one record P0301 (03 01 2F) status 0x2F (7 bytes)
        return [bytes([0x59, 0x02, 0xFF, 0x03, 0x01, 0x2F, 0x2F])]
    if sid == 0x19 and len(payload) >= 6 and payload[1] in (0x04, 0x06):
        # WP27: answer 0x19 0x04 snapshot and 0x19 0x06 extended data for the
        # same P0301 record so health --from-db finishes quickly over loopback.
        dtc = bytes(payload[2:5])
        record = bytes([payload[5]])
        if dtc != bytes([0x03, 0x01, 0x2F]):
            return [bytes([0x7F, 0x19, 0x31])]
        if payload[1] == 0x04:
            # count=1, DID 0x0104 (OBD PID 04 engine load), value 0x2D (45 %)
            snap = bytes([0x01, 0x01, 0x04, 0x2D])
            return [bytes([0x59, 0x04]) + dtc + bytes([0x2F]) + record + snap]
        # occurrence=1, aging=2, odometer=123456 km, battery=14100 mV
        ext = bytes([0x01, 0x02, 0x00, 0x01, 0xE2, 0x40, 0x37, 0x14])
        return [bytes([0x59, 0x06]) + dtc + bytes([0x2F]) + record + ext]
    if sid == 0x3E:
        return [bytes([0x7E, 0x00])]
    if sid == 0x22 and len(payload) >= 3:
        did = (payload[1] << 8) | payload[2]
        if did == 0xF190:
            vin = b"VF112345678901234"
            return [bytes([0x62, 0xF1, 0x90]) + vin]
        if did == 0x2002:
            return [bytes([0x62, 0x20, 0x02, 0x00, 0x03, 0xE8, 0x00])]
        if did == 0x2001:
            return [bytes([0x62, 0x20, 0x01, 0x00, 0xFA])]
        return [bytes([0x7F, 0x22, 0x31])]
    if sid == 0x21 and len(payload) >= 2:
        if payload[1] == 0x61:
            return [bytes([0x61, 0x61, 0x1F, 0x3B])]
        return [bytes([0x7F, 0x21, 0x31])]
    return None


def _response_can_frames(request_data: bytes) -> list[bytes]:
    if not request_data:
        return []
    pci = request_data[0] >> 4
    if pci == 0:  # single frame request
        length = request_data[0] & 0x0F
        payload = bytes(request_data[1 : 1 + length])
    elif pci == 3:  # flow control from tester: no ECU response
        return []
    else:
        return []
    responses = _uds_response(payload)
    if responses is None:
        return []
    frames: list[bytes] = []
    for resp_payload in responses:
        for frame in _iso_tp_frames(resp_payload):
            frames.append(bytes(frame))
    return frames


# ---------------------------------------------------------------------------
# Minimal independent ELM327 TCP loopback responder
# ---------------------------------------------------------------------------
class ElmLoopback:
    def __init__(self, topology: dict[int, list[tuple[int, str]]]):
        self.topology = topology
        self.stop_evt = threading.Event()
        self.requests: list[tuple[int, bytes]] = []
        self.errors: list[str] = []
        self.sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self.sock.bind(("127.0.0.1", 0))
        self.sock.listen(4)
        self.sock.settimeout(0.1)
        self.port = self.sock.getsockname()[1]
        self.thread = threading.Thread(target=self._serve, daemon=True)

    def start(self) -> None:
        self.thread.start()

    def close(self) -> None:
        self.stop_evt.set()
        try:
            self.sock.close()
        except OSError:
            pass
        self.thread.join(timeout=2.0)

    def _serve(self) -> None:
        while not self.stop_evt.is_set():
            try:
                conn, _addr = self.sock.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            with conn:
                self._handle_client(conn)

    def _handle_client(self, conn: socket.socket) -> None:
        header = 0x7E0
        extended = False
        protocol = 6
        priority = 0x18
        buf = bytearray()
        conn.settimeout(0.2)
        while not self.stop_evt.is_set():
            try:
                chunk = conn.recv(4096)
            except socket.timeout:
                continue
            except OSError as exc:
                self.errors.append(repr(exc))
                return
            if not chunk:
                return
            buf.extend(chunk)
            while True:
                sep = next((i for i, b in enumerate(buf) if b in (0x0D, 0x0A)), -1)
                if sep < 0:
                    break
                line = bytes(buf[:sep]).decode("ascii", errors="replace").strip()
                del buf[: sep + 1]
                if not line:
                    continue
                compact = re.sub(r"\s+", "", line).upper()
                reply = self._handle_command(
                    line, compact, header, extended, protocol, priority
                )
                if reply is not None:
                    text, header, extended, protocol, priority = reply
                else:
                    text = "?\r>"
                try:
                    conn.sendall(text.encode("ascii"))
                except OSError:
                    return

    def _handle_command(
        self,
        line: str,
        compact: str,
        header: int,
        extended: bool,
        protocol: int,
        priority: int,
    ) -> tuple[str, int, bool, int, int] | None:
        if compact == "ATZ":
            return "ELM327 v1.5\r\r>", header, extended, protocol, priority
        if compact.startswith("AT"):
            cmd = compact[2:]
            if cmd in ("E0", "L0", "S1", "H1", "CAF0"):
                return "OK\r\r>", header, extended, protocol, priority
            if cmd.startswith("SP"):
                try:
                    protocol = int(cmd[2:], 16)
                except ValueError:
                    return "?\r\r>", header, extended, protocol, priority
                extended = protocol in (7, 9)
                return "OK\r\r>", header, extended, protocol, priority
            if cmd.startswith("CP"):
                try:
                    priority = int(cmd[2:], 16) & 0x1F
                except ValueError:
                    return "?\r\r>", header, extended, protocol, priority
                return "OK\r\r>", header, extended, protocol, priority
            if cmd.startswith("SH"):
                raw = cmd[2:]
                try:
                    if len(raw) <= 3:
                        header = int(raw, 16)
                        extended = False
                    elif len(raw) <= 6:
                        # ELM 29-bit form: ATCP <priority> + ATSH <b2><b1><b0>.
                        header = (priority << 24) | int(raw, 16)
                        extended = True
                    elif len(raw) <= 8:
                        header = int(raw, 16)
                        extended = True
                    else:
                        return "?\r\r>", header, extended, protocol, priority
                except ValueError:
                    return "?\r\r>", header, extended, protocol, priority
                return "OK\r\r>", header, extended, protocol, priority
            return "OK\r\r>", header, extended, protocol, priority
        if compact.startswith("ST"):
            if compact == "STI":
                return "STN1170 v5.5.1\r\r>", header, extended, protocol, priority
            return "?\r\r>", header, extended, protocol, priority
        if not re.fullmatch(r"[0-9A-F]+", compact) or len(compact) % 2:
            return "?\r\r>", header, extended, protocol, priority
        data = bytes.fromhex(compact)
        self.requests.append((header, data))
        response_frames = _response_can_frames(data)
        if not response_frames:
            return "NO DATA\r\r>", header, extended, protocol, priority
        candidates = self.topology.get(header)
        if not candidates:
            fallback_rx = header + 8 if header <= 0x7F7 else header
            candidates = [(fallback_rx, "11bit")]
        lines: list[str] = []
        for rx_id, _addr in candidates:
            for frame in response_frames:
                id_fmt = f"{rx_id:08X}" if (extended or rx_id > 0x7FF) else f"{rx_id:03X}"
                lines.append(id_fmt + " " + " ".join(f"{b:02X}" for b in frame))
        return "\r".join(lines) + "\r\r>", header, extended, protocol, priority


# ---------------------------------------------------------------------------
# Minimal independent Lawicel/SLCAN PTY loopback responder
# ---------------------------------------------------------------------------
def _slcan_line(extended: bool, can_id: int, data: bytes) -> str:
    prefix = "T" if extended else "t"
    id_text = f"{can_id:08X}" if extended else f"{can_id:03X}"
    return f"{prefix}{id_text}{len(data):X}" + "".join(f"{b:02X}" for b in data)


class SlcanLoopback:
    def __init__(self, topology: dict[int, list[tuple[int, str]]]):
        self.topology = topology
        self.master_fd, self.slave_fd = pty_mod.openpty()
        self.port_path = os.ttyname(self.slave_fd)
        tty.setraw(self.master_fd)
        tty.setraw(self.slave_fd)
        self.stop_evt = threading.Event()
        self.requests: list[tuple[int, bytes]] = []
        self.errors: list[str] = []
        self.thread = threading.Thread(target=self._serve, daemon=True)

    def start(self) -> None:
        self.thread.start()

    def close(self) -> None:
        self.stop_evt.set()
        self.thread.join(timeout=2.0)
        for fd in (self.master_fd, self.slave_fd):
            try:
                os.close(fd)
            except OSError:
                pass

    def _write(self, text: str) -> None:
        data = text.encode("ascii")
        view = memoryview(data)
        while view:
            try:
                written = os.write(self.master_fd, view)
                view = view[written:]
            except (BlockingIOError, InterruptedError):
                select.select([], [self.master_fd], [], 0.05)
            except OSError:
                return

    def _serve(self) -> None:
        buf = bytearray()
        while not self.stop_evt.is_set():
            try:
                ready, _, _ = select.select([self.master_fd], [], [], 0.05)
            except (OSError, ValueError):
                break
            if not ready:
                continue
            try:
                chunk = os.read(self.master_fd, 4096)
            except (BlockingIOError, InterruptedError):
                continue
            except OSError:
                break
            if not chunk:
                break
            buf.extend(chunk)
            while True:
                sep = next((i for i, b in enumerate(buf) if b in (0x0D, 0x0A)), -1)
                if sep < 0:
                    break
                line = bytes(buf[:sep]).decode("ascii", errors="replace").strip()
                del buf[: sep + 1]
                if not line:
                    continue
                self._handle_line(line)
            if len(buf) > 8192:
                buf.clear()

    def _handle_line(self, line: str) -> None:
        if line == "V":
            self._write("V1013\r")
            return
        if line in ("C", "O") or re.fullmatch(r"S[0-8]", line):
            self._write("\r")
            return
        if not (line.startswith("t") or line.startswith("T")):
            return
        extended = line.startswith("T")
        body = line[1:]
        id_len = 8 if extended else 3
        if len(body) < id_len + 1:
            return
        try:
            can_id = int(body[:id_len], 16)
            dlc = int(body[id_len], 16)
            data = bytes.fromhex(body[id_len + 1 :])
        except ValueError:
            return
        if dlc > 8 or len(data) != dlc:
            return
        self.requests.append((can_id, data))
        frames = _response_can_frames(data)
        if not frames:
            return
        candidates = self.topology.get(can_id)
        if not candidates:
            fallback_rx = can_id + 8 if can_id <= 0x7F7 else can_id
            candidates = [(fallback_rx, "29bit" if (extended or fallback_rx > 0x7FF) else "11bit")]
        # Lawicel acknowledge + response frame lines for every candidate RX.
        self._write("z\r")
        for rx_id, rx_addr in candidates:
            rx_ext = rx_addr in ("29bit", "bmw_ext") or rx_id > 0x7FF
            for frame in frames:
                self._write(_slcan_line(rx_ext, rx_id, frame) + "\r")


# ---------------------------------------------------------------------------
# Checks
# ---------------------------------------------------------------------------
def _expect_scan(data: dict | None, brand: str, addressing: str, expected_count_min: int) -> tuple[bool, str]:
    if not isinstance(data, dict):
        return False, "no JSON"
    ecus = data.get("ecus")
    if not isinstance(ecus, list) or not ecus:
        return False, f"ecus missing/empty: {str(data)[:160]}"
    ok = (
        data.get("command") == "scan"
        and data.get("topology_source") == "unified_db"
        and data.get("vehicle_verified") is False
        and len(ecus) >= expected_count_min
        and all(isinstance(e, dict) and e.get("vehicle_verified") is False for e in ecus)
        # WP26 adds valid mixed-addressing rows for some brand groups (e.g.
        # Fiat has 29-bit FCA modules plus 11-bit PSA-EMP2/legacy rows); the
        # requested primary addressing must still be present and every row
        # must declare a supported addressing mode.
        and all(e.get("addressing") in ("11bit", "29bit", "bmw_ext") for e in ecus)
        and any(e.get("addressing") == addressing for e in ecus)
    )
    online = [e for e in ecus if e.get("online")]
    has_tr = any(
        isinstance(dtc, dict) and str(dtc.get("description_tr") or "").strip()
        for e in online
        for dtc in (e.get("dtcs") or [])
    )
    ok = ok and bool(online) and has_tr
    return ok, f"count={len(ecus)} online={len(online)} tr_dtc={has_tr} addressing={addressing}"


def _expect_health(data: dict | None, brand: str, addressing: str, expected_count_min: int) -> tuple[bool, str]:
    if not isinstance(data, dict):
        return False, "no JSON"
    modules = data.get("modules")
    if not isinstance(modules, list) or not modules:
        return False, f"modules missing/empty: {str(data)[:160]}"
    summary = data.get("summary") or {}
    online = [m for m in modules if m.get("online")]
    has_tr = any(
        isinstance(dtc, dict) and str(dtc.get("description_tr") or "").strip()
        for m in online
        for dtc in (m.get("dtcs") or [])
    )
    ok = (
        data.get("command") == "health"
        and data.get("topology_source") == "unified_db"
        and data.get("vehicle_verified") is False
        and len(modules) >= expected_count_min
        and summary.get("modules_total") == len(modules)
        and summary.get("modules_online") == len(online)
        and bool(online)
        and has_tr
        # WP26 Fiat group includes both 29-bit and 11-bit valid topology rows.
        and all(
            m.get("addressing") in ("11bit", "29bit", "bmw_ext")
            for m in modules
            if m.get("addressing")
        )
        and any(m.get("addressing") == addressing for m in modules)
    )
    return ok, f"modules={len(modules)} online={len(online)} tr_dtc={has_tr} overall={data.get('overall')}"


def _expect_live(data: dict | None, brand: str) -> tuple[bool, str]:
    if not isinstance(data, dict):
        return False, "no JSON"
    samples = data.get("samples")
    if not isinstance(samples, list) or not samples:
        return False, f"samples missing/empty: {str(data)[:160]}"
    first = samples[0]
    ok = (
        data.get("command") == "live-db"
        and data.get("vehicle_verified") is False
        and data.get("protocol") == "UDS"
        and data.get("service") == "0x22"
        and isinstance(first, dict)
        and bool(str(first.get("raw") or "").strip())
        and isinstance(data.get("request_id"), str)
        and isinstance(data.get("response_id"), str)
    )
    return ok, (
        f"request={data.get('request_id')}->{data.get('response_id')} did={data.get('did')} "
        f"raw={first.get('raw')} value={first.get('value')} text={first.get('text')}"
    )


def run_checks(root: Path = ROOT) -> list[dict]:
    results: list[dict] = []
    root = Path(root).resolve()
    db_path = root / "data" / "openlaunch_unified.sqlite"
    cli = root / "target" / "release" / "openlaunch-cli"
    if not cli.is_file():
        _record(results, "wp25-cli-binary", False, f"missing release binary {cli}")
        return results
    if not db_path.is_file():
        _record(results, "wp25-unified-db", False, f"missing {db_path}")
        return results
    con = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    try:
        has_table = con.execute(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='ecu_topology'"
        ).fetchone()[0]
    finally:
        con.close()
    if not has_table:
        _record(results, "wp25-ecu-topology-table", False, "ecu_topology table missing (rebuild DB)")
        return results

    before = _snapshot(db_path)
    topologies = {db_brand: _load_topology(db_path, db_brand) for _, db_brand, _ in BRANDS}

    # 1) Built-in simulator checks: scan --from-db, health --from-db, live-db.
    for brand, db_brand, addressing in BRANDS:
        topo = topologies[db_brand]
        count_min = len(topo)
        rc, out, err = _run_cli(cli, root, ["scan", brand, "--from-db", "--unified-db", str(db_path)])
        data = _parse_json(out)
        ok, detail = _expect_scan(data, brand, addressing, count_min)
        ok = ok and rc == 0
        if ok:
            ids = {(e.get("tx_id_hex"), e.get("rx_id_hex")) for e in data.get("ecus", [])}
            if brand == "vag":
                ok = ok and ("0x710", "0x77A") in ids
            elif brand == "renault":
                ok = ok and ("0x745", "0x765") in ids
            elif brand in ("fiat", "alfa"):
                ok = ok and ("0x18DA10F1", "0x18DAF110") in ids
            elif brand == "ford":
                ok = ok and ("0x726", "0x72E") in ids
        _record(results, f"wp25-sim-scan-{brand}-from-db", ok, f"rc={rc} {detail} {_one_line(err, 120)}")

        rc, out, err = _run_cli(cli, root, ["health", brand, "--from-db", "--unified-db", str(db_path)])
        data = _parse_json(out)
        ok, detail = _expect_health(data, brand, addressing, count_min)
        ok = ok and rc == 0
        _record(results, f"wp25-sim-health-{brand}-from-db", ok, f"rc={rc} {detail} {_one_line(err, 120)}")

        query = _LIVE_QUERIES[brand]
        rc, out, err = _run_cli(
            cli, root, ["live-db", brand, query, "2", "--unified-db", str(db_path)]
        )
        data = _parse_json(out)
        ok, detail = _expect_live(data, brand)
        ok = ok and rc == 0
        if ok:
            topo_for_brand = topologies[db_brand]
            want_ext = addressing != "11bit"
            valid_ids = {
                (f"0x{tx:08X}" if want_ext else f"0x{tx:03X}").upper()
                for tx in topo_for_brand
            }
            ok = str(data.get("request_id", "")).upper() in valid_ids
            if brand in ("fiat", "alfa"):
                ok = ok and str(data.get("request_id", "")).lower() == "0x18da10f1" and (
                    str(data.get("response_id", "")).lower() == "0x18daf110"
                )
        _record(results, f"wp25-sim-live-db-{brand}", ok, f"rc={rc} {detail} {_one_line(err, 120)}")

    # Explicit --ecu-tx/--ecu-rx override in simulator.
    rc, out, err = _run_cli(
        cli,
        root,
        [
            "live-db", "renault", "F190", "1",
            "--ecu-tx", "7E0", "--ecu-rx", "7E8",
            "--unified-db", str(db_path),
        ],
    )
    data = _parse_json(out)
    ok, detail = _expect_live(data, "renault")
    ok = ok and rc == 0 and str(data.get("request_id", "")).lower() == "0x7e0" and str(
        data.get("response_id", "")
    ).lower() == "0x7e8"
    _record(results, "wp25-sim-live-db-ecu-tx-rx-override", ok, f"rc={rc} {detail} {_one_line(err, 120)}")

    # 2) Independent ELM327 TCP loopback for all 11-bit + 29-bit brands.
    elm_results: list[tuple[str, str, str]] = []
    try:
        for brand, db_brand, addressing in BRANDS:
            loop = ElmLoopback(topologies[db_brand])
            loop.start()
            try:
                for cmd, label, checker in (
                    (
                        ["scan", brand, "--from-db", "--elm", f"127.0.0.1:{loop.port}", "--unified-db", str(db_path)],
                        "scan",
                        "scan",
                    ),
                    (
                        ["health", brand, "--from-db", "--elm", f"127.0.0.1:{loop.port}", "--unified-db", str(db_path)],
                        "health",
                        "health",
                    ),
                    (
                        ["live-db", brand, _LIVE_QUERIES[brand], "1", "--elm", f"127.0.0.1:{loop.port}", "--unified-db", str(db_path)],
                        "live-db",
                        "live",
                    ),
                ):
                    rc, out, err = _run_cli(cli, root, cmd)
                    data = _parse_json(out)
                    if checker == "scan":
                        ok, detail = _expect_scan(data, brand, addressing, len(topologies[db_brand]))
                    elif checker == "health":
                        ok, detail = _expect_health(data, brand, addressing, len(topologies[db_brand]))
                    else:
                        ok, detail = _expect_live(data, brand)
                    ok = ok and rc == 0 and bool(loop.requests)
                    elm_results.append(
                        (f"wp25-elm-loopback-{label}-{brand}", "ok" if ok else "bad", f"rc={rc} {detail} {_one_line(err, 160)}")
                    )
            finally:
                loop.close()
    except Exception as exc:  # noqa: BLE001
        elm_results.append(("wp25-elm-loopback", "bad", repr(exc)))
    for name, flag, detail in elm_results:
        _record(results, name, flag == "ok", detail)

    # 3) Independent SLCAN PTY loopback (strict t/T framing, 11-bit + 29-bit).
    slcan_results: list[tuple[str, bool, str]] = []
    try:
        for brand, db_brand, addressing in BRANDS:
            loop = SlcanLoopback(topologies[db_brand])
            loop.start()
            try:
                for cmd, label, checker in (
                    (
                        ["scan", brand, "--from-db", "--slcan", loop.port_path, "--unified-db", str(db_path)],
                        "scan",
                        "scan",
                    ),
                    (
                        ["health", brand, "--from-db", "--slcan", loop.port_path, "--unified-db", str(db_path)],
                        "health",
                        "health",
                    ),
                    (
                        ["live-db", brand, _LIVE_QUERIES[brand], "1", "--slcan", loop.port_path, "--unified-db", str(db_path)],
                        "live-db",
                        "live",
                    ),
                ):
                    rc, out, err = _run_cli(cli, root, cmd)
                    data = _parse_json(out)
                    if checker == "scan":
                        ok, detail = _expect_scan(data, brand, addressing, len(topologies[db_brand]))
                    elif checker == "health":
                        ok, detail = _expect_health(data, brand, addressing, len(topologies[db_brand]))
                    else:
                        ok, detail = _expect_live(data, brand)
                    ok = ok and rc == 0 and bool(loop.requests)
                    req_ids = sorted({f"{can_id:X}" for can_id, _ in loop.requests})
                    detail = f"{detail} reqs={len(loop.requests)} ids={req_ids[:4]}"
                    slcan_results.append(
                        (f"wp25-slcan-loopback-{label}-{brand}", ok, f"rc={rc} {detail} {_one_line(err, 160)}")
                    )
            finally:
                loop.close()
    except Exception as exc:  # noqa: BLE001
        slcan_results.append(("wp25-slcan-loopback", False, repr(exc)))
    for name, ok, detail in slcan_results:
        _record(results, name, ok, detail)

    # 4) DB stayed strictly read-only across every command.
    after = _snapshot(db_path)
    _record(
        results,
        "wp25-db-read-only-unchanged",
        before == after,
        f"size={before[0]}->{after[0]} sha_changed={before[2] != after[2]}",
    )
    return results


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=str(ROOT))
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--selftest", action="store_true")
    args = parser.parse_args()
    results = run_checks(Path(args.root))
    if args.json:
        print(json.dumps(results, ensure_ascii=False, indent=2))
        return 0 if all(r.get("status") != "FAIL" for r in results) else 1
    for r in results:
        print(f"[{r['status']}] {r['name']} — {r['detail']}")
    failed = sum(1 for r in results if r.get("status") == "FAIL")
    passed = sum(1 for r in results if r.get("status") == "PASS")
    print(f"\nSUMMARY: {passed} passed, {failed} failed")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
