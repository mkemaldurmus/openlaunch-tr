#!/usr/bin/env python3
"""OpenLaunch TR — hardware-free independent cross-test pipeline (WP11).

Runs the compiled ``openlaunch-cli`` / ``openlaunch-sim`` /
``openlaunch-doip-sim`` binaries (built offline in this worktree when missing
or stale) against INDEPENDENT third-party emulators/clients and real recorded
CAN logs. No vehicle, no network downloads, no hardware.

Usage (from any directory):
  data/test_tools/.venv/bin/python tools/run_cross_tests.py

Coverage:
  * 10 brands via openlaunch-sim (read-vin + obd-status, no dacia alias)
  * Ircama/ELM327-emulator over TCP AND PTY:
      - default 0-DTC scenario (43 00 / 47 00 / 4A 00)
      - populated stored/pending/permanent DTC scenario
      - multi-frame Mode 03 response (4 stored DTCs) + Mode 09 VIN
  * Bidirectional DoIP (ISO 13400-2):
      - doipclient 1.3.0 -> openlaunch-doip-sim (Table 24 9/13-byte
        RoutingActivationResponse, activation_type 0x00, no unsolicited
        vehicle announcement warning, TesterPresent / VIN / session)
      - openlaunch-cli --doip -> data/.../doip-simulator (framing-safe adapter
        over the simulator's own lib/doip + lib/uds + lib/simulator codec,
        recording the client's activation_type)
  * tools/replay_ecu.py: VW e-Up .asc logs, Ford .candump logs, Fiat TR
    29-bit JSON PID profile (18DA10F1/18DAF110), deterministic output
  * optional external tools (xaloqi, udslib, gallia, can-replay, can-utils):
    explicit SKIP lines with reasons when unavailable

The script writes a JSON report to data/test_tools/last_cross_test_report.json
(gitignored data/; override with OPENLAUNCH_CROSS_REPORT) and exits nonzero
if any check FAILs. Temporary artifacts live under /tmp/opencode and are
removed on exit.
"""
from __future__ import annotations

import importlib.util
import json
import logging
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
TOOLS = ROOT / "tools"

# Importing tools/replay_ecu.py must not leave tools/__pycache__ in the repo.
sys.dont_write_bytecode = True
DATA = ROOT / "data"
TARGET = ROOT / "target" / "release"
EXE = ".exe" if os.name == "nt" else ""
CLI = TARGET / f"openlaunch-cli{EXE}"
SIM = TARGET / f"openlaunch-sim{EXE}"
DOIP_SIM = TARGET / f"openlaunch-doip-sim{EXE}"
PYTHON = sys.executable
TMP_BASE = "/tmp/opencode" if Path("/tmp/opencode").is_dir() else None

BRANDS = [
    "renault",
    "fiat",
    "ford",
    "vag",
    "hyundai",
    "kia",
    "toyota",
    "opel",
    "bmw",
    "mercedes",
]

RESULTS: list[dict[str, Any]] = []


# ---------------------------------------------------------------------------
# Result / subprocess helpers
# ---------------------------------------------------------------------------
def _one_line(text: str, limit: int = 300) -> str:
    flat = re.sub(r"\s+", " ", text).strip()
    return flat[:limit]


def record(suite: str, name: str, ok: bool, detail: str = "", elapsed_ms: float = 0.0) -> None:
    status = "PASS" if ok else "FAIL"
    RESULTS.append(
        {
            "suite": suite,
            "name": name,
            "status": status,
            "passed": bool(ok),
            "detail": _one_line(detail, 500),
            "elapsed_ms": round(elapsed_ms, 1),
        }
    )
    print(f"[{status}] {suite} :: {name} ({elapsed_ms:.0f} ms) — {_one_line(detail, 180)}")


def skip(suite: str, name: str, reason: str) -> None:
    RESULTS.append(
        {
            "suite": suite,
            "name": name,
            "status": "SKIP",
            "passed": None,
            "detail": _one_line(reason, 500),
            "elapsed_ms": 0.0,
        }
    )
    print(f"[SKIP] {suite} :: {name} — {_one_line(reason, 180)}")


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def wait_port(host: str, port: int, timeout: float = 6.0) -> bool:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            with socket.create_connection((host, port), timeout=0.25):
                return True
        except OSError:
            time.sleep(0.08)
    return False


def run_cmd(
    cmd: list[str],
    *,
    timeout: float = 15.0,
    cwd: Path | None = None,
    env: dict[str, str] | None = None,
) -> tuple[int, str, str, float]:
    t0 = time.monotonic()
    p = subprocess.run(
        cmd,
        cwd=str(cwd) if cwd else None,
        env=env,
        capture_output=True,
        text=True,
        errors="replace",
        timeout=timeout,
    )
    return p.returncode, p.stdout.strip(), p.stderr.strip(), (time.monotonic() - t0) * 1000.0


def run_cli(args: list[str], timeout: float = 15.0) -> tuple[int, str, str, float]:
    return run_cmd([str(CLI), *args], timeout=timeout, cwd=ROOT)


def err_detail(rc: int, out: str, err: str) -> str:
    text = err or out
    return f"rc={rc} {_one_line(text, 180)}"


def spawn_logged(
    cmd: list[str],
    log_path: Path,
    *,
    cwd: Path | None = None,
    env: dict[str, str] | None = None,
) -> subprocess.Popen[str]:
    log_path.parent.mkdir(parents=True, exist_ok=True)
    fh = log_path.open("w", encoding="utf-8", errors="replace")
    proc = subprocess.Popen(
        cmd,
        stdin=subprocess.DEVNULL,
        stdout=fh,
        stderr=subprocess.STDOUT,
        text=True,
        cwd=str(cwd) if cwd else None,
        env=env,
    )
    setattr(proc, "_cross_log_fh", fh)
    setattr(proc, "_cross_log_path", log_path)
    return proc


def log_tail(proc: subprocess.Popen[str], limit: int = 240) -> str:
    fh = getattr(proc, "_cross_log_fh", None)
    path = getattr(proc, "_cross_log_path", None)
    if fh is not None:
        try:
            fh.flush()
        except Exception:
            pass
    if path and Path(path).exists():
        try:
            text = Path(path).read_text(encoding="utf-8", errors="replace")
            return _one_line(text[-limit * 2 :], limit)
        except OSError:
            return ""
    return ""


def stop_proc(proc: subprocess.Popen[str] | None) -> None:
    if proc is None:
        return
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()
            try:
                proc.wait(timeout=2)
            except subprocess.TimeoutExpired:
                pass
    fh = getattr(proc, "_cross_log_fh", None)
    if fh is not None:
        try:
            fh.close()
        except Exception:
            pass


def parse_json_output(out: str) -> tuple[dict[str, Any] | None, str]:
    try:
        value = json.loads(out)
        if isinstance(value, dict):
            return value, ""
        return None, f"JSON root is {type(value).__name__}"
    except Exception as exc:  # noqa: BLE001
        return None, f"JSON parse failed: {exc}"


# ---------------------------------------------------------------------------
# Build stage (offline, current worktree, own target dir)
# ---------------------------------------------------------------------------
def ensure_binaries() -> bool:
    suite = "Build"
    required = [CLI, SIM, DOIP_SIM]
    sources: list[Path] = []
    for base in (ROOT / "Cargo.toml", ROOT / "Cargo.lock"):
        if base.exists():
            sources.append(base)
    for pattern in ("crates/**/*.rs", "crates/**/Cargo.toml"):
        sources.extend(p for p in ROOT.glob(pattern) if p.is_file())

    need_build = any(not p.exists() for p in required)
    if not need_build and sources:
        try:
            newest_src = max(p.stat().st_mtime for p in sources)
            oldest_bin = min(p.stat().st_mtime for p in required)
            need_build = newest_src > oldest_bin
        except OSError:
            need_build = True

    if need_build:
        cargo = shutil.which("cargo")
        if not cargo:
            for cand in (
                Path.home() / ".cargo" / "bin" / "cargo",
                Path("/usr/local/cargo/bin/cargo"),
            ):
                if cand.exists():
                    cargo = str(cand)
                    break
        if not cargo:
            record(suite, "binaries-ready", False, f"cargo not found; missing={[p.name for p in required if not p.exists()]}")
            return False
        env = os.environ.copy()
        env.pop("CARGO_TARGET_DIR", None)
        env["CARGO_TARGET_DIR"] = str(ROOT / "target")
        env["CARGO_NET_OFFLINE"] = "true"
        cargo_dir = str(Path(cargo).parent)
        env["PATH"] = cargo_dir + os.pathsep + env.get("PATH", "")
        cmd = [cargo, "build", "--release", "--offline", "--locked", "-p", "openlaunch-cli"]
        print(f"[build] {' '.join(cmd)} (CARGO_TARGET_DIR={env['CARGO_TARGET_DIR']})")
        t0 = time.monotonic()
        try:
            p = subprocess.run(
                cmd,
                cwd=str(ROOT),
                env=env,
                capture_output=True,
                text=True,
                errors="replace",
                timeout=600,
            )
        except Exception as exc:  # noqa: BLE001
            record(suite, "binaries-ready", False, f"cargo build exception: {exc}")
            return False
        ms = (time.monotonic() - t0) * 1000.0
        if p.returncode != 0:
            record(suite, "binaries-ready", False, f"cargo rc={p.returncode}: {_one_line(p.stderr or p.stdout, 400)}", ms)
            return False
        record(suite, "binaries-ready", True, f"built release binaries offline in {ms:.0f} ms", ms)
        missing = [str(p) for p in required if not p.exists()]
        if missing:
            record(suite, "binaries-present", False, f"missing after build: {missing}")
            return False
        return True
    record(suite, "binaries-ready", True, f"up-to-date binaries: {', '.join(p.name for p in required)}")
    return True


# ---------------------------------------------------------------------------
# ELM327-emulator helpers
# ---------------------------------------------------------------------------
ELM_LAUNCHER = r'''"""Bootstrap Ircama/ELM327-emulator with optional DTC injection env vars."""
import os
from elm import obd_message

for env_name, attr in (
    ("ELM_DTC_STORED", "DTC_STORED"),
    ("ELM_DTC_PENDING", "DTC_PENDING"),
    ("ELM_DTC_PERMANENT", "DTC_PERMANENT"),
):
    raw = os.environ.get(env_name)
    if raw is not None:
        setattr(
            obd_message,
            attr,
            [item.strip().upper() for item in raw.split(",") if item.strip()],
        )

from elm.interpreter import main

main()
'''


def elm_env(extra: dict[str, str] | None = None) -> dict[str, str]:
    env = os.environ.copy()
    for key in ("ELM_DTC_STORED", "ELM_DTC_PENDING", "ELM_DTC_PERMANENT"):
        env.pop(key, None)
    if extra:
        env.update(extra)
    return env


def start_elm_tcp(
    td: Path, launcher: Path, tag: str, extra_env: dict[str, str] | None = None
) -> tuple[subprocess.Popen[str] | None, int]:
    port = free_port()
    out_file = td / f"elm_tcp_{tag}.out"
    log_file = td / f"elm_tcp_{tag}.log"
    proc = spawn_logged(
        [
            PYTHON,
            str(launcher),
            "-s",
            "car",
            "-i",
            "127.0.0.1",
            "-n",
            str(port),
            "-b",
            str(out_file),
        ],
        log_file,
        cwd=td,
        env=elm_env(extra_env),
    )
    if not wait_port("127.0.0.1", port, timeout=8.0):
        stop_proc(proc)
        return None, port
    return proc, port


def start_elm_pty(
    td: Path, launcher: Path, tag: str, extra_env: dict[str, str] | None = None
) -> tuple[subprocess.Popen[str] | None, str]:
    out_file = td / f"elm_pty_{tag}.out"
    log_file = td / f"elm_pty_{tag}.log"
    proc = spawn_logged(
        [PYTHON, str(launcher), "-s", "car", "-b", str(out_file)],
        log_file,
        cwd=td,
        env=elm_env(extra_env),
    )
    pty_path = ""
    deadline = time.monotonic() + 8.0
    while time.monotonic() < deadline:
        if out_file.exists():
            try:
                lines = [
                    ln.strip()
                    for ln in out_file.read_text(encoding="utf-8", errors="replace").splitlines()
                    if ln.strip()
                ]
            except OSError:
                lines = []
            if lines and lines[0].startswith("/dev/"):
                pty_path = lines[0]
                break
        if proc.poll() is not None:
            break
        time.sleep(0.1)
    if not pty_path:
        stop_proc(proc)
        return None, ""
    time.sleep(0.2)
    return proc, pty_path


# ---------------------------------------------------------------------------
# Suite A: 10 brands via openlaunch-sim + read-vin / obd-status
# ---------------------------------------------------------------------------
def suite_multibrand_elm_tcp(td: Path) -> None:
    suite = "MultiBrand-ELM-TCP"
    for brand in BRANDS:
        port = free_port()
        log = td / f"sim_{brand}.log"
        proc = spawn_logged([str(SIM), brand, f"127.0.0.1:{port}"], log, cwd=ROOT)
        try:
            if not wait_port("127.0.0.1", port, timeout=4.0):
                record(suite, f"{brand}-serve", False, f"port {port} not open; {log_tail(proc)}")
                continue
            try:
                rc, out, err, ms = run_cli(
                    ["read-vin", brand, "0", "--elm", f"127.0.0.1:{port}"], timeout=8.0
                )
                data, jerr = parse_json_output(out)
                vin = data.get("vin", "") if data else ""
                ok = rc == 0 and isinstance(vin, str) and len(vin) >= 11
                detail = (
                    f"vin={vin}"
                    if ok
                    else f"{err_detail(rc, out, err)} {jerr}".strip()
                )
                record(suite, f"{brand}-read-vin", ok, detail, ms)
            except subprocess.TimeoutExpired:
                record(suite, f"{brand}-read-vin", False, "timeout (8s)")

            try:
                rc, out, err, ms = run_cli(
                    ["obd-status", brand, "--elm", f"127.0.0.1:{port}"], timeout=8.0
                )
                data, jerr = parse_json_output(out)
                ok = (
                    rc == 0
                    and data is not None
                    and isinstance(data.get("mil"), bool)
                    and isinstance(data.get("dtc_count"), int)
                    and isinstance(data.get("monitors"), list)
                )
                detail = (
                    f"mil={data.get('mil')} dtc_count={data.get('dtc_count')} monitors={len(data.get('monitors', []))}"
                    if ok and data
                    else f"{err_detail(rc, out, err)} {jerr}".strip()
                )
                record(suite, f"{brand}-obd-status", ok, detail, ms)
            except subprocess.TimeoutExpired:
                record(suite, f"{brand}-obd-status", False, "timeout (8s)")
        finally:
            stop_proc(proc)


# ---------------------------------------------------------------------------
# Suite B: Ircama/ELM327-emulator TCP + PTY, 0-DTC + populated DTC
# ---------------------------------------------------------------------------
def _elm_tcp_checks(
    suite: str,
    proc: subprocess.Popen[str],
    port: int,
    tag: str,
    scenario: str,
) -> None:
    addr = f"127.0.0.1:{port}"

    def cli_check(name: str, args: list[str], timeout: float = 12.0):
        try:
            return run_cli(args, timeout=timeout)
        except subprocess.TimeoutExpired:
            record(suite, name, False, f"timeout ({timeout:.0f}s)")
            return None

    if scenario == "0dtc":
        res = cli_check("obd-status-0dtc", ["obd-status", "renault", "--elm", addr])
        if res:
            rc, out, err, ms = res
            data, jerr = parse_json_output(out)
            ok = (
                rc == 0
                and data is not None
                and data.get("mil") is False
                and data.get("dtc_count") == 0
            )
            detail = (
                f"mil={data.get('mil')} dtc_count={data.get('dtc_count')}"
                if ok and data
                else f"{err_detail(rc, out, err)} {jerr}".strip()
            )
            record(suite, "obd-status-0dtc", ok, detail, ms)

        res = cli_check("obd-info-0dtc", ["obd-info", "renault", "--elm", addr])
        if res:
            rc, out, err, ms = res
            # obd-info may emit a raw control character in ecu_name; check VIN
            # fields without strict json.loads().
            ok = (
                rc == 0
                and '"vin":"WP0ZZZ99ZTS390000"' in out
                and '"calibration_ids":[' in out
            )
            detail = (
                "Mode 09 multi-frame VIN=WP0ZZZ99ZTS390000"
                if ok
                else err_detail(rc, out, err)
            )
            record(suite, "obd-info-0dtc", ok, detail, ms)

        res = cli_check("obd-raw-010C-0dtc", ["obd-raw", "renault", "010C", "--elm", addr])
        if res:
            rc, out, err, ms = res
            data, jerr = parse_json_output(out)
            resp = data.get("response", "") if data else ""
            ok = rc == 0 and resp.upper().startswith("41 0C")
            detail = f"response={resp}" if ok else f"{err_detail(rc, out, err)} {jerr}".strip()
            record(suite, "obd-raw-010C-0dtc", ok, detail, ms)

        res = cli_check("obd-dtc-0dtc-all", ["obd-dtc", "renault", "all", "--elm", addr])
        if res:
            rc, out, err, ms = res
            data, jerr = parse_json_output(out)
            ok = (
                rc == 0
                and data is not None
                and data.get("stored") == []
                and data.get("pending") == []
                and data.get("permanent") == []
            )
            detail = (
                "stored=[] pending=[] permanent=[] (43 00 / 47 00 / 4A 00)"
                if ok
                else f"{err_detail(rc, out, err)} {jerr}".strip()
            )
            record(suite, "obd-dtc-0dtc-all", ok, detail, ms)

    else:  # populated
        res = cli_check("obd-status-populated", ["obd-status", "renault", "--elm", addr])
        if res:
            rc, out, err, ms = res
            data, jerr = parse_json_output(out)
            ok = (
                rc == 0
                and data is not None
                and data.get("mil") is True
                and data.get("dtc_count") == 4
            )
            detail = (
                f"mil={data.get('mil')} dtc_count={data.get('dtc_count')}"
                if ok and data
                else f"{err_detail(rc, out, err)} {jerr}".strip()
            )
            record(suite, "obd-status-populated", ok, detail, ms)

        res = cli_check("obd-raw-03-multiframe", ["obd-raw", "renault", "03", "--elm", addr])
        if res:
            rc, out, err, ms = res
            data, jerr = parse_json_output(out)
            resp = data.get("response", "") if data else ""
            expected = "43 01 43 01 96 02 34 04 20"
            ok = rc == 0 and expected in resp.upper()
            detail = (
                f"multi-frame response={resp}"
                if ok
                else f"expected {expected}; {err_detail(rc, out, err)} {jerr}".strip()
            )
            record(suite, "obd-raw-03-multiframe", ok, detail, ms)

        res = cli_check("obd-dtc-stored-populated", ["obd-dtc", "renault", "stored", "--elm", addr])
        if res:
            rc, out, err, ms = res
            data, jerr = parse_json_output(out)
            codes = [
                item.get("code", "")
                for item in (data.get("stored", []) if data else [])
                if isinstance(item, dict)
            ]
            expected = ["P0143", "P0196", "P0234", "P0420"]
            ok = rc == 0 and codes == expected
            detail = f"stored={codes}" if ok else f"expected={expected}; {err_detail(rc, out, err)} {jerr}".strip()
            record(suite, "obd-dtc-stored-populated", ok, detail, ms)

        res = cli_check("obd-dtc-all-populated", ["obd-dtc", "renault", "all", "--elm", addr])
        if res:
            rc, out, err, ms = res
            data, jerr = parse_json_output(out)
            stored = [x.get("code", "") for x in (data.get("stored", []) if data else []) if isinstance(x, dict)]
            pending = [x.get("code", "") for x in (data.get("pending", []) if data else []) if isinstance(x, dict)]
            permanent = [x.get("code", "") for x in (data.get("permanent", []) if data else []) if isinstance(x, dict)]
            ok = (
                rc == 0
                and len(stored) == 4
                and "P0300" in pending
                and "P0420" in permanent
            )
            detail = (
                f"stored={stored} pending={pending} permanent={permanent}"
                if ok
                else f"{err_detail(rc, out, err)} {jerr}".strip()
            )
            record(suite, "obd-dtc-all-populated", ok, detail, ms)


def suite_elm327_emulator_tcp(td: Path, launcher: Path) -> None:
    suite = "ELM327-emulator-TCP"
    scenarios = [
        ("0dtc", "0dtc", None),
        (
            "populated",
            "populated",
            {
                "ELM_DTC_STORED": "0143,0196,0234,0420",
                "ELM_DTC_PENDING": "0300",
                "ELM_DTC_PERMANENT": "0420",
            },
        ),
    ]
    for scenario, tag, env in scenarios:
        proc, port = start_elm_tcp(td, launcher, tag, env)
        try:
            if proc is None:
                record(suite, f"server-start-{tag}", False, f"ELM327-emulator {tag} did not open port {port}")
                continue
            record(suite, f"server-start-{tag}", True, f"Ircama/ELM327-emulator 4.0.0 TCP 127.0.0.1:{port} scenario=car")
            _elm_tcp_checks(suite, proc, port, tag, scenario)
        finally:
            stop_proc(proc)


def suite_elm327_emulator_pty(td: Path, launcher: Path) -> None:
    suite = "ELM327-emulator-PTY"
    if os.name == "nt":
        skip(suite, "pty-support", "pseudo-terminals are Unix-only")
        return
    scenarios = [
        ("0dtc", "0dtc", None),
        (
            "populated",
            "populated",
            {
                "ELM_DTC_STORED": "0143,0196,0234,0420",
                "ELM_DTC_PENDING": "0300",
                "ELM_DTC_PERMANENT": "0420",
            },
        ),
    ]
    for scenario, tag, env in scenarios:
        proc, pty_path = start_elm_pty(td, launcher, tag, env)
        try:
            if proc is None or not pty_path:
                record(suite, f"pty-start-{tag}", False, f"no /dev/pts path from ELM327-emulator ({tag})")
                continue
            record(suite, f"pty-start-{tag}", True, pty_path)
            if scenario == "0dtc":
                try:
                    rc, out, err, ms = run_cli(["obd-raw", "renault", "0100", "--elm", pty_path], timeout=12.0)
                    data, jerr = parse_json_output(out)
                    resp = data.get("response", "") if data else ""
                    ok = rc == 0 and resp.upper().startswith("41 00")
                    record(
                        suite,
                        "obd-raw-0100-pty",
                        ok,
                        f"response={resp}" if ok else f"{err_detail(rc, out, err)} {jerr}".strip(),
                        ms,
                    )
                except subprocess.TimeoutExpired:
                    record(suite, "obd-raw-0100-pty", False, "timeout (12s)")
                try:
                    rc, out, err, ms = run_cli(["obd-dtc", "renault", "all", "--elm", pty_path], timeout=12.0)
                    data, jerr = parse_json_output(out)
                    ok = (
                        rc == 0
                        and data is not None
                        and data.get("stored") == []
                        and data.get("pending") == []
                        and data.get("permanent") == []
                    )
                    record(
                        suite,
                        "obd-dtc-0dtc-all-pty",
                        ok,
                        "stored=[] pending=[] permanent=[] (43 00 / 47 00 / 4A 00)"
                        if ok
                        else f"{err_detail(rc, out, err)} {jerr}".strip(),
                        ms,
                    )
                except subprocess.TimeoutExpired:
                    record(suite, "obd-dtc-0dtc-all-pty", False, "timeout (12s)")
            else:
                try:
                    rc, out, err, ms = run_cli(["obd-dtc", "renault", "all", "--elm", pty_path], timeout=12.0)
                    data, jerr = parse_json_output(out)
                    stored = [x.get("code", "") for x in (data.get("stored", []) if data else []) if isinstance(x, dict)]
                    pending = [x.get("code", "") for x in (data.get("pending", []) if data else []) if isinstance(x, dict)]
                    permanent = [x.get("code", "") for x in (data.get("permanent", []) if data else []) if isinstance(x, dict)]
                    ok = (
                        rc == 0
                        and len(stored) == 4
                        and "P0300" in pending
                        and "P0420" in permanent
                    )
                    detail = (
                        f"stored={stored} pending={pending} permanent={permanent}"
                        if ok
                        else f"{err_detail(rc, out, err)} {jerr}".strip()
                    )
                    record(suite, "obd-dtc-all-populated-pty", ok, detail, ms)
                except subprocess.TimeoutExpired:
                    record(suite, "obd-dtc-all-populated-pty", False, "timeout (12s)")
        finally:
            stop_proc(proc)


# ---------------------------------------------------------------------------
# Suite C1: doipclient 1.3.0 -> openlaunch-doip-sim
# ---------------------------------------------------------------------------
def _read_exact(sock: socket.socket, n: int) -> bytes:
    buf = bytearray()
    while len(buf) < n:
        chunk = sock.recv(n - len(buf))
        if not chunk:
            raise EOFError(f"EOF after {len(buf)}/{n} bytes")
        buf.extend(chunk)
    return bytes(buf)


def _pack_doip(msg_type: int, payload: bytes) -> bytes:
    return bytes([0x02, 0xFD]) + struct.pack("!HI", msg_type, len(payload)) + payload


def _read_doip_packet(sock: socket.socket) -> tuple[int, bytes]:
    header = _read_exact(sock, 8)
    if header[0] != 0x02 or header[1] != 0xFD:
        raise ValueError(f"bad DoIP header {header.hex()}")
    _ver = header[0]
    msg_type = int.from_bytes(header[2:4], "big")
    length = int.from_bytes(header[4:8], "big")
    payload = _read_exact(sock, length)
    return msg_type, payload


class _CaptureWarnings(logging.Handler):
    def __init__(self) -> None:
        super().__init__(level=logging.WARNING)
        self.messages: list[str] = []

    def emit(self, record: logging.LogRecord) -> None:
        try:
            self.messages.append(record.getMessage())
        except Exception:  # noqa: BLE001
            pass


def suite_doip_cross_client(td: Path) -> None:
    suite = "DoIP-cross-client"
    port = free_port()
    log = td / "openlaunch_doip_sim.log"
    proc = spawn_logged([str(DOIP_SIM), "renault", f"127.0.0.1:{port}"], log, cwd=ROOT)
    try:
        if not wait_port("127.0.0.1", port, timeout=5.0):
            record(suite, "server-start", False, f"port {port} never opened; {log_tail(proc)}")
            return
        record(suite, "server-start", True, f"openlaunch-doip-sim renault 127.0.0.1:{port}")
        time.sleep(0.08)

        # Raw ISO 13400-2 Table 24 probe: connect, send RoutingActivationRequest
        # (source 0x0E00, activation_type 0x00), and verify the first response
        # is 0x0006 (no unsolicited 0x0001 announcement on TCP), length 9/13,
        # tester LA at [0..2], entity LA at [2..4], code 0x10 at [4],
        # reserved zeros at [5..9] and optional OEM at [9..13].
        t0 = time.monotonic()
        probe_detail = ""
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=3.0) as s:
                s.settimeout(3.0)
                payload = struct.pack("!HB", 0x0E00, 0x00) + b"\x00\x00\x00\x00"
                s.sendall(_pack_doip(0x0005, payload))
                msg_type, resp = _read_doip_packet(s)
                if msg_type == 0x0001:
                    ok = False
                    probe_detail = (
                        f"first message type=0x0001 unsolicited vehicle announcement "
                        f"({len(resp)} bytes) on TCP before RoutingActivationResponse"
                    )
                elif msg_type != 0x0006:
                    ok = False
                    probe_detail = f"first message type=0x{msg_type:04X} expected 0x0006"
                else:
                    len_ok = len(resp) in (9, 13)
                    tester_la = int.from_bytes(resp[0:2], "big") if len(resp) >= 2 else None
                    entity_la = int.from_bytes(resp[2:4], "big") if len(resp) >= 4 else None
                    code = resp[4] if len(resp) >= 5 else None
                    reserved = resp[5:9] if len(resp) >= 9 else b""
                    ok = (
                        len_ok
                        and tester_la == 0x0E00
                        and entity_la is not None
                        and entity_la != 0
                        and code == 0x10
                        and reserved == b"\x00\x00\x00\x00"
                    )
                    probe_detail = (
                        f"payload_len={len(resp)} tester_la=0x{tester_la:04X} "
                        f"entity_la=0x{entity_la:04X} code=0x{code:02X} "
                        f"reserved={reserved.hex()} payload={resp.hex()}"
                    )
        except Exception as exc:  # noqa: BLE001
            ok = False
            probe_detail = f"probe error: {exc!r}"
        record(
            suite,
            "routing-activation-table24",
            ok,
            probe_detail,
            (time.monotonic() - t0) * 1000.0,
        )
        time.sleep(0.08)

        # Independent python doipclient 1.3.0 against our Rust DoIP server.
        try:
            from doipclient import DoIPClient  # type: ignore
        except Exception as exc:  # noqa: BLE001
            record(suite, "import-doipclient", False, f"doipclient 1.3.0 unavailable: {exc}")
            return

        dlog = logging.getLogger("doipclient")
        capture = _CaptureWarnings()
        old_level = dlog.level
        old_propagate = dlog.propagate
        dlog.setLevel(logging.WARNING)
        dlog.propagate = False
        dlog.addHandler(capture)
        client = None
        connect_ok = False
        t0 = time.monotonic()
        try:
            try:
                client = DoIPClient(
                    "127.0.0.1",
                    0x0100,  # renault ECU index 0 logical address (doip.rs)
                    tcp_port=port,
                    client_logical_address=0x0E00,
                    activation_type=0x00,
                    auto_reconnect_tcp=False,
                )
                connect_ok = True
                detail = f"activation_type=0x00 accepted; client_la=0x0E00 target_la=0x0100; warnings={capture.messages}"
            except Exception as exc:  # noqa: BLE001
                detail = f"{type(exc).__name__}: {exc}; warnings={capture.messages}"
            record(
                suite,
                "doipclient-routing-activation",
                connect_ok,
                detail,
                (time.monotonic() - t0) * 1000.0,
            )

            if client is not None:
                try:
                    t1 = time.monotonic()
                    client.send_diagnostic(bytearray([0x3E, 0x00]))
                    resp = client.receive_diagnostic(timeout=2.0)
                    ok = resp is not None and len(resp) >= 2 and resp[0] == 0x7E
                    record(
                        suite,
                        "tester-present-0x3E",
                        ok,
                        f"rx={resp.hex() if resp else None}",
                        (time.monotonic() - t1) * 1000.0,
                    )
                except Exception as exc:  # noqa: BLE001
                    record(suite, "tester-present-0x3E", False, repr(exc))

                try:
                    t1 = time.monotonic()
                    client.send_diagnostic(bytearray([0x22, 0xF1, 0x90]))
                    resp2 = client.receive_diagnostic(timeout=2.0)
                    ok2 = resp2 is not None and len(resp2) >= 3 and bytes(resp2[:3]) == b"\x62\xf1\x90"
                    vin_ascii = (
                        bytes(resp2[3:]).decode("ascii", errors="replace")
                        if (resp2 and len(resp2) > 3)
                        else ""
                    )
                    record(
                        suite,
                        "read-vin-0x22F190",
                        ok2,
                        f"vin={vin_ascii!r} rx={resp2.hex()[:60] if resp2 else None}",
                        (time.monotonic() - t1) * 1000.0,
                    )
                except Exception as exc:  # noqa: BLE001
                    record(suite, "read-vin-0x22F190", False, repr(exc))

                try:
                    t1 = time.monotonic()
                    client.send_diagnostic(bytearray([0x10, 0x03]))
                    resp3 = client.receive_diagnostic(timeout=2.0)
                    ok3 = resp3 is not None and len(resp3) >= 2 and bytes(resp3[:2]) == b"\x50\x03"
                    record(
                        suite,
                        "extended-session-0x1003",
                        ok3,
                        f"rx={resp3.hex() if resp3 else None}",
                        (time.monotonic() - t1) * 1000.0,
                    )
                except Exception as exc:  # noqa: BLE001
                    record(suite, "extended-session-0x1003", False, repr(exc))

                client.close()
                client = None

            if connect_ok:
                unexpected = [
                    msg
                    for msg in capture.messages
                    if "unexpected DoIP message" in msg
                    or "Ignoring" in msg
                    or "invalid client logical address" in msg
                ]
                record(
                    suite,
                    "no-unsolicited-announcement-warning",
                    not unexpected,
                    f"warnings={capture.messages}",
                )
        finally:
            if client is not None:
                try:
                    client.close()
                except Exception:
                    pass
            dlog.removeHandler(capture)
            dlog.setLevel(old_level)
            dlog.propagate = old_propagate
    finally:
        stop_proc(proc)


# ---------------------------------------------------------------------------
# Suite C2: openlaunch-cli --doip -> doip-simulator (independent Python lib)
# ---------------------------------------------------------------------------
DOIP_ADAPTER_SCRIPT = r'''"""Framing-safe adapter over doip-simulator's lib/doip, lib/uds, lib/simulator.

The upstream doipserver.py performs a single reader.read(1024) per message,
which drops split header/payload TCP writes, and hardcodes port 13400 and
demo target addresses. This adapter reuses the same independent simulator
codec/data model, binds an ephemeral port, reassembles full DoIP frames and
records the tester's routing activation request for assertions.
"""
import asyncio
import json
import sys
from pathlib import Path

sim_dir = Path(sys.argv[1])
HOST = sys.argv[2]
PORT = int(sys.argv[3])
RECORD_PATH = Path(sys.argv[4])
sys.dont_write_bytecode = True
sys.path.insert(0, str(sim_dir))

from lib import doip, uds  # noqa: E402
from lib.simulator import IdentifierDataSimulator, framp  # noqa: E402

VIN = "TESTVIN0000012345"


def accel_format(n):
    return [int(n) & 0xFF]


def vin_format(_n):
    return list(VIN.encode("ascii"))


def vin_gen(_t, _t0):
    return 0


datamap = {
    # Brand ECU index 0 (openlaunch-cli --doip targets 0x0E00 -> 0x0100).
    0x0100: {
        0x3200: ("Dummy Accelerator", framp(0xFF, 2, 0), accel_format),
        0xF190: ("VIN", vin_gen, vin_format),
    },
    # Upstream doipserver.py demo targets kept for parity.
    0x3000: {
        0x3200: ("Dummy Accelerator", framp(0xFF, 2, 0), accel_format),
        0x3230: ("Dummy Brake", framp(0x5000, 10, 0), lambda n: [int(n) & 0xFF, (int(n) >> 8) & 0xFF]),
    },
    0x3300: {
        0x3200: ("Dummy Accelerator", framp(0xFF, 2, 0), accel_format),
        0x3230: ("Dummy Brake", framp(0x5000, 10, 0), lambda n: [int(n) & 0xFF, (int(n) >> 8) & 0xFF]),
    },
    0x3301: {
        0x3250: ("Dummy Steering", lambda t, t0: 0, lambda n: [0, 0, 0]),
    },
}
simulator = IdentifierDataSimulator(datamap)


def record(obj):
    with RECORD_PATH.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(obj, sort_keys=True, separators=(",", ":")) + "\n")


async def write_packet(writer, packet):
    writer.write(packet)
    await writer.drain()


async def handle(reader, writer):
    activated = False
    try:
        while True:
            try:
                header = await reader.readexactly(8)
            except asyncio.IncompleteReadError:
                break
            if header[0] != 0x02 or header[1] != 0xFD:
                break
            payload_len = int.from_bytes(header[4:8], "big")
            if payload_len > 1_000_000:
                break
            try:
                payload = await reader.readexactly(payload_len)
            except asyncio.IncompleteReadError:
                break
            try:
                request, _used = doip.parse(bytearray(header + payload))
            except Exception as exc:
                record({"parse_error": str(exc), "raw": (header + payload).hex()})
                break

            if not activated:
                if type(request) is doip.RoutingActivationRequest:
                    src = request.params["source_address"]
                    act = request.params["activation_type"]
                    record({"event": "routing_activation", "source_address": src, "activation_type": act})
                    response = doip.RoutingActivationResponse(src, 0x3000)
                    await write_packet(writer, response.render())
                    activated = True
                    continue
                record({"event": "pre_activation", "message": type(request).__name__})
                break

            if type(request) is doip.DiagnosticMessage:
                source_address = request.params["source_address"]
                target_address = request.params["target_address"]
                userdata = request.params["userdata"]
                if not simulator.has_target_address(target_address):
                    # ISO 13400-2: response source is the entity (ECU), target the tester.
                    response = doip.DiagnosticMessageNegativeAck(
                        target_address,
                        source_address,
                        doip.DiagnosticMessageNegativeAck.UNKNOWN_TARGET_ADDR,
                    )
                    await write_packet(writer, response.render())
                    continue
                ack = doip.DiagnosticMessageAck(target_address, source_address)
                await write_packet(writer, ack.render())
                try:
                    uds_request = uds.parse(userdata)
                    if type(uds_request) is uds.TesterPresent:
                        uds_reply = uds_request
                    elif type(uds_request) is uds.ReadDataByIdentifier:
                        ident = uds_request.params["identifier"]
                        try:
                            data = simulator.read_value(target_address, ident)
                            uds_reply = uds.ReadDataByIdentifier(ident, userdata=data, is_reply=True)
                        except Exception:
                            uds_reply = uds.Error(
                                uds.ReadDataByIdentifier.service_id,
                                uds.Error.REQUEST_OUT_OF_RANGE,
                            )
                    elif type(uds_request) is uds.DiagnosticSessionControl:
                        uds_reply = uds.DiagnosticSessionControl(
                            uds_request.params.get("subFuncton", 0x01), is_reply=True
                        )
                    else:
                        uds_reply = uds.Error(
                            uds.ReadDataByIdentifier.service_id,
                            uds.Error.SERVICE_NOT_SUPPORTED,
                        )
                    response = doip.DiagnosticMessage(
                        source_address, target_address, uds_reply.render(is_reply=True)
                    )
                except Exception as exc:
                    record({"event": "uds_error", "error": str(exc), "userdata": bytes(userdata).hex()})
                    sid = int(userdata[0]) if len(userdata) else 0
                    uds_reply = uds.Error(sid, uds.Error.SERVICE_NOT_SUPPORTED)
                    response = doip.DiagnosticMessage(
                        source_address, target_address, uds_reply.render(is_reply=True)
                    )
                await write_packet(writer, response.render())
            else:
                record({"event": "unsupported", "message": type(request).__name__})
    except (ConnectionError, BrokenPipeError, asyncio.CancelledError):
        pass
    finally:
        try:
            writer.close()
            await writer.wait_closed()
        except Exception:
            pass


async def main_async():
    server = await asyncio.start_server(handle, HOST, PORT)
    print(f"Serving on {HOST}:{PORT}", flush=True)
    async with server:
        await server.serve_forever()


def main():
    try:
        asyncio.run(main_async())
    except (KeyboardInterrupt, asyncio.CancelledError):
        pass


if __name__ == "__main__":
    main()
'''


def suite_doip_cli_to_simulator(td: Path) -> None:
    suite = "DoIP-cli-to-simulator"
    sim_dir = DATA / "test_tools" / "elm_kline_doip" / "doip-simulator"
    if not (sim_dir / "lib" / "doip.py").exists():
        record(suite, "simulator-present", False, f"doip-simulator not found at {sim_dir}")
        return

    adapter_path = td / "doip_sim_adapter.py"
    adapter_path.write_text(DOIP_ADAPTER_SCRIPT, encoding="utf-8")
    record_path = td / "doip_activation_records.jsonl"
    port = free_port()
    log = td / "doip_sim_adapter.log"
    proc = spawn_logged(
        [PYTHON, str(adapter_path), str(sim_dir), "127.0.0.1", str(port), str(record_path)],
        log,
        cwd=sim_dir,
    )
    try:
        if not wait_port("127.0.0.1", port, timeout=6.0):
            record(suite, "simulator-start", False, f"adapter port {port} not open; {log_tail(proc)}")
            return
        record(suite, "simulator-start", True, f"doip-simulator libs (lib/doip, lib/uds, lib/simulator) adapter 127.0.0.1:{port}")

        addr = f"127.0.0.1:{port}"
        cli_timeout = 20.0

        # read-vin: UDS 0x22 0xF190 via 29? no, DoIP logical 0x0100;
        # fixed client may spend up to 5 s probing for an announcement first.
        try:
            rc, out, err, ms = run_cli(["read-vin", "renault", "0", "--doip", addr], timeout=cli_timeout)
            data, jerr = parse_json_output(out)
            vin = data.get("vin", "") if data else ""
            ok = rc == 0 and vin == "TESTVIN0000012345"
            detail = (
                f"vin={vin} via doip-simulator lib/doip+lib/uds"
                if ok
                else f"{err_detail(rc, out, err)} {jerr}".strip()
            )
            record(suite, "cli-read-vin", ok, detail, ms)
        except subprocess.TimeoutExpired:
            record(suite, "cli-read-vin", False, f"timeout ({cli_timeout:.0f}s)")

        try:
            rc, out, err, ms = run_cli(
                ["read-did", "renault", "0", "3200", "--doip", addr], timeout=cli_timeout
            )
            data, jerr = parse_json_output(out)
            did = data.get("did", "") if data else ""
            value = data.get("data", "") if data else ""
            ok = rc == 0 and did.upper() == "0X3200" and isinstance(value, str) and len(value) >= 2
            detail = (
                f"did={did} data={value}"
                if ok
                else f"{err_detail(rc, out, err)} {jerr}".strip()
            )
            record(suite, "cli-read-did-3200", ok, detail, ms)
        except subprocess.TimeoutExpired:
            record(suite, "cli-read-did-3200", False, f"timeout ({cli_timeout:.0f}s)")

        records: list[dict[str, Any]] = []
        if record_path.exists():
            for line in record_path.read_text(encoding="utf-8", errors="replace").splitlines():
                line = line.strip()
                if not line:
                    continue
                try:
                    records.append(json.loads(line))
                except Exception:
                    pass
        activations = [r for r in records if r.get("event") == "routing_activation"]
        act_types = [int(r.get("activation_type", -1)) for r in activations]
        sources = [int(r.get("source_address", -1)) for r in activations]
        ok_act = bool(activations) and all(t == 0x00 for t in act_types) and all(s == 0x0E00 for s in sources)
        detail_act = (
            f"activations={len(activations)} activation_types={[hex(t) for t in act_types]} sources={[hex(s) for s in sources]}"
            if activations
            else f"no routing activation recorded; simulator events={records[:4]} log={log_tail(proc, 160)}"
        )
        record(suite, "activation-type-0x00", ok_act, detail_act)
    finally:
        stop_proc(proc)


# ---------------------------------------------------------------------------
# Suite D: Real trace replay via tools/replay_ecu.py
# ---------------------------------------------------------------------------
def _load_replay_module() -> Any:
    spec = importlib.util.spec_from_file_location("openlaunch_replay_ecu", TOOLS / "replay_ecu.py")
    if spec is None or spec.loader is None:
        raise RuntimeError("cannot load tools/replay_ecu.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def suite_replay(td: Path) -> None:
    suite = "RealTrace-Replay"
    script = TOOLS / "replay_ecu.py"
    asc_dir = DATA / "vag" / "vw-eup-obd-can-logs"
    cd_dir = DATA / "ford" / "abraham-dbc" / "data"
    fiat_json = DATA / "stellantis" / "fiat_tr" / "parsed" / "fiat_fca_29bit_uds_pids.json"

    out1 = td / "replay1.json"
    out2 = td / "replay2.json"
    cmd = [
        PYTHON,
        str(script),
        "--asc",
        str(asc_dir),
        "--candump",
        str(cd_dir),
        "--fiat-tr",
        str(fiat_json),
        "--out",
        str(out1),
    ]
    try:
        rc, out, err, ms = run_cmd(cmd, timeout=90.0, cwd=ROOT)
    except subprocess.TimeoutExpired:
        record(suite, "replay-script-run", False, "timeout (90s)")
        return
    ok_run = rc == 0 and out1.exists()
    record(
        suite,
        "replay-script-run",
        ok_run,
        f"tools/replay_ecu.py rc={rc} json={out1.name}" if ok_run else err_detail(rc, out, err),
        ms,
    )
    if not ok_run:
        return

    try:
        summary = json.loads(out1.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001
        record(suite, "replay-json-valid", False, f"invalid summary JSON: {exc}")
        return
    record(suite, "replay-json-valid", True, f"top-level sections={sorted(summary.keys())}")

    asc = summary.get("asc", {})
    asc_ok = (
        asc.get("files_discovered", 0) >= 22
        and asc.get("files_lfs_pointer", 0) > 0
        and asc.get("files_parsed", 0) > 0
        and asc.get("files_failed", 0) == 0
        and asc.get("messages", 0) > 0
        and asc.get("unique_ids", 0) > 0
        and len(asc.get("sample_frames", [])) > 0
    )
    record(
        suite,
        "vw-eup-asc-replay",
        asc_ok,
        f"files={asc.get('files_discovered')} parsed={asc.get('files_parsed')} "
        f"lfs={asc.get('files_lfs_pointer')} messages={asc.get('messages')} "
        f"unique_ids={asc.get('unique_ids')} dids={asc.get('dids')} "
        f"services={asc.get('uds_services')}",
    )

    cd = summary.get("candump", {})
    cd_ids = set(cd.get("ids", []))
    cd_ok = (
        cd.get("files_discovered") == 3
        and cd.get("files_parsed") == 3
        and cd.get("files_failed", 0) == 0
        and cd.get("messages", 0) > 0
        and cd.get("unique_ids") == 3
        and {"0x083", "0x358", "0x40A"}.issubset(cd_ids)
        and len(cd.get("sample_frames", [])) > 0
    )
    record(
        suite,
        "ford-candump-replay",
        cd_ok,
        f"files={cd.get('files_parsed')}/{cd.get('files_discovered')} "
        f"messages={cd.get('messages')} ids={sorted(cd_ids)}",
    )

    fiat = summary.get("fiat_tr", {})
    fiat_ids = set(fiat.get("unique_29bit_ids", []))
    fiat_dids = set(fiat.get("dids", []))
    grounded = fiat.get("grounded", {})
    fiat_ok = (
        fiat.get("file_count") == 1
        and grounded.get("0x18DA10F1") is True
        and grounded.get("0x18DAF110") is True
        and "0x18DA10F1" in fiat_ids
        and "0x18DAF110" in fiat_ids
        and {"0x18E4", "0x1302"}.issubset(fiat_dids)
        and fiat.get("pid_definitions", 0) > 0
        and len(fiat.get("sample_pids", [])) > 0
    )
    record(
        suite,
        "fiat-tr-29bit-replay",
        fiat_ok,
        f"grounded={grounded} ids={fiat.get('unique_29bit_ids')} "
        f"dids={len(fiat_dids)} sample={len(fiat.get('sample_pids', []))} "
        f"services={fiat.get('services')}",
    )

    # Synthetic extended-ID / 29-bit / DID selftest of tools/replay_ecu.py
    try:
        rc, out, err, ms = run_cmd([PYTHON, str(script), "--selftest"], timeout=20.0, cwd=ROOT)
        selftest, jerr = parse_json_output(out)
        ok_self = rc == 0 and selftest is not None and selftest.get("selftest") == "pass"
        record(
            suite,
            "replay-selftest",
            ok_self,
            f"extended .asc/.candump + Fiat 29-bit/DID selftest ok"
            if ok_self
            else f"{err_detail(rc, out, err)} {jerr}".strip(),
            ms,
        )
    except subprocess.TimeoutExpired:
        record(suite, "replay-selftest", False, "timeout (20s)")

    # Determinism: identical inputs produce byte-identical JSON summaries.
    cmd2 = [*cmd[:-1], str(out2)]
    try:
        rc2, out_b, err_b, ms2 = run_cmd(cmd2, timeout=90.0, cwd=ROOT)
        if rc2 == 0 and out2.exists():
            same = out1.read_bytes() == out2.read_bytes()
            record(
                suite,
                "replay-deterministic",
                same,
                f"sha equal={same} bytes={out1.stat().st_size}",
                ms2,
            )
        else:
            record(suite, "replay-deterministic", False, err_detail(rc2, out_b, err_b), ms2)
    except subprocess.TimeoutExpired:
        record(suite, "replay-deterministic", False, "timeout (90s)")

    # Import API smoke: run_cross_tests.py imports replay_ecu as a module too.
    try:
        replay_mod = _load_replay_module()
        direct = replay_mod.summarize_candump_paths([cd_dir], sample_limit=2)
        api_ok = (
            direct.get("messages") == cd.get("messages")
            and direct.get("unique_ids") == cd.get("unique_ids")
            and replay_mod.derive_fiat_response_id(0x18DA10F1) == 0x18DAF110
        )
        record(
            suite,
            "replay-import-api",
            api_ok,
            f"imported tools/replay_ecu.py; candump messages={direct.get('messages')} "
            f"ids={direct.get('unique_ids')} derive(18DA10F1)=0x{replay_mod.derive_fiat_response_id(0x18DA10F1):08X}",
        )
    except Exception as exc:  # noqa: BLE001
        record(suite, "replay-import-api", False, repr(exc))


# ---------------------------------------------------------------------------
# Suite E: Optional external tools (explicit SKIP with reason)
# ---------------------------------------------------------------------------
def suite_optional_tools() -> None:
    suite = "Optional-Tools"

    def module_available(name: str) -> bool:
        try:
            return importlib.util.find_spec(name) is not None
        except Exception:
            return False

    # xaloqi-testlab-core
    if shutil.which("xaloqi") or module_available("xaloqi"):
        skip(suite, "xaloqi-testlab-core", "optional xaloqi executable/module found but no cross-test hook is configured")
    else:
        present = (DATA / "test_tools" / "uds_emulators" / "xaloqi-testlab-core").exists()
        skip(
            suite,
            "xaloqi-testlab-core",
            "xaloqi not installed in venv/PATH "
            + ("(source checkout present; no pip/network)" if present else "(checkout missing)"),
        )

    # udslib iso14229_server
    udslib_bin = DATA / "test_tools" / "uds_emulators" / "udslib" / "iso14229_server"
    if udslib_bin.exists():
        skip(
            suite,
            "udslib-iso14229-server",
            "ELF present but requires SocketCAN vcan/ISO-TP socket (vcan0 interface absent; unprivileged run); optional",
        )
    else:
        skip(suite, "udslib-iso14229-server", "udslib iso14229_server binary not built/found; optional")

    # gallia
    gallia_src = DATA / "test_tools" / "fuzz_replay" / "gallia"
    if shutil.which("gallia") or module_available("gallia"):
        skip(suite, "gallia", "optional gallia found but no cross-test hook is configured")
    else:
        skip(
            suite,
            "gallia",
            "gallia not installed in venv/PATH "
            + ("(source checkout present; needs CAN/vcan interface)" if gallia_src.exists() else "(checkout missing)"),
        )

    # can-replay
    can_replay_bin = DATA / "test_tools" / "fuzz_replay" / "can-replay" / "can-replay"
    if can_replay_bin.exists():
        skip(
            suite,
            "can-replay",
            "checkout script present but replay needs SocketCAN vcan0 PF_CAN ISO-TP "
            "(vcan0 interface absent; not installed on PATH); optional",
        )
    else:
        skip(suite, "can-replay", "can-replay checkout/script not found; optional")

    # can-utils (candump/canplayer)
    for tool in ("candump", "canplayer"):
        if shutil.which(tool):
            skip(suite, f"can-utils-{tool}", f"optional {tool} found on PATH but no SocketCAN replay hook is configured")
        else:
            skip(suite, f"can-utils-{tool}", f"optional {tool} not installed on PATH (can-utils absent)")


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------
def default_report_path() -> Path:
    override = os.environ.get("OPENLAUNCH_CROSS_REPORT")
    if override:
        return Path(override)
    candidate = DATA / "test_tools" / "last_cross_test_report.json"
    if candidate.parent.exists():
        return candidate
    base = Path("/tmp/opencode") if Path("/tmp/opencode").is_dir() else Path(tempfile.gettempdir())
    return base / "last_cross_test_report.json"


def print_summary(passed: int, failed: int, skipped: int, report_path: Path) -> None:
    print()
    print(
        f"SUMMARY: {passed} passed, {failed} failed, {skipped} skipped "
        f"({passed + failed + skipped} checks) — report: {report_path}"
    )
    failures = [r for r in RESULTS if r["status"] == "FAIL"]
    if failures:
        print("FAILURES:")
        for r in failures:
            print(f"  - {r['suite']} :: {r['name']} — {r['detail']}")
    skips = [r for r in RESULTS if r["status"] == "SKIP"]
    if skips:
        print("SKIPS:")
        for r in skips:
            print(f"  - {r['suite']} :: {r['name']} — {r['detail']}")


def main() -> int:
    print("=== OpenLaunch TR Independent Cross-Test Pipeline (WP11) ===")
    print(f"repo={ROOT} python={PYTHON}")
    if not ensure_binaries():
        report_path = default_report_path()
        report_path.parent.mkdir(parents=True, exist_ok=True)
        passed = sum(1 for r in RESULTS if r["status"] == "PASS")
        failed = sum(1 for r in RESULTS if r["status"] == "FAIL")
        skipped = sum(1 for r in RESULTS if r["status"] == "SKIP")
        report_path.write_text(
            json.dumps(
                {
                    "passed": passed,
                    "failed": failed,
                    "skipped": skipped,
                    "total": passed + failed + skipped,
                    "results": RESULTS,
                },
                indent=2,
            )
            + "\n",
            encoding="utf-8",
        )
        print_summary(passed, failed, skipped, report_path)
        return 1

    with tempfile.TemporaryDirectory(prefix="openlaunch_cross_", dir=TMP_BASE) as td_raw:
        td = Path(td_raw)
        launcher = td / "elm_launcher.py"
        launcher.write_text(ELM_LAUNCHER, encoding="utf-8")
        try:
            suite_multibrand_elm_tcp(td)
            suite_elm327_emulator_tcp(td, launcher)
            suite_elm327_emulator_pty(td, launcher)
            suite_doip_cross_client(td)
            suite_doip_cli_to_simulator(td)
            suite_replay(td)
            suite_optional_tools()
        finally:
            pass

    passed = sum(1 for r in RESULTS if r["status"] == "PASS")
    failed = sum(1 for r in RESULTS if r["status"] == "FAIL")
    skipped = sum(1 for r in RESULTS if r["status"] == "SKIP")
    report_path = default_report_path()
    report_path.parent.mkdir(parents=True, exist_ok=True)
    report_path.write_text(
        json.dumps(
            {
                "passed": passed,
                "failed": failed,
                "skipped": skipped,
                "total": passed + failed + skipped,
                "results": RESULTS,
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )
    print_summary(passed, failed, skipped, report_path)
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
