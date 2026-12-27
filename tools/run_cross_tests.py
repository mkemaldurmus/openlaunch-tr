#!/usr/bin/env python3
"""OpenLaunch TR — hardware-free independent cross-test pipeline (WP11).

Runs the compiled ``openlaunch-cli`` / ``openlaunch-sim`` /
``openlaunch-doip-sim`` binaries (built offline in this worktree when missing
or stale) against INDEPENDENT third-party emulators/clients and real recorded
CAN logs. No vehicle, no network downloads, no hardware.

Usage (from any directory):
  data/test_tools/.venv/bin/python tools/run_cross_tests.py
  python3 tools/run_cross_tests.py --suite multibrand-elm
  python3 tools/run_cross_tests.py --suite elm327-emulator-tcp,doip-cli-simulator
  python3 tools/run_cross_tests.py --list-suites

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
(gitignored data/; override with OPENLAUNCH_CROSS_REPORT or --report) and
exits nonzero if any check FAILs. With no --suite argument all suites run in
the default order; --suite is repeatable and accepts comma-separated names.
Temporary artifacts live under /tmp/opencode and are removed on exit.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import logging
import os
import re
import shlex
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
CAN_SIM = TARGET / f"openlaunch-can-sim{EXE}"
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
def ensure_binaries(required: list[Path] | None = None) -> bool:
    suite = "Build"
    if required is None:
        required = [CLI, SIM, DOIP_SIM, CAN_SIM]
    if not required:
        record(suite, "binaries-ready", True, "no release binaries required for selected suite(s)")
        return True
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
        bin_names: list[str] = []
        for path in required:
            name = path.name
            if EXE and name.endswith(EXE):
                name = name[: -len(EXE)]
            if name not in bin_names:
                bin_names.append(name)
        cmd = [cargo, "build", "--release", "--offline", "--locked", "-p", "openlaunch-cli"]
        for name in bin_names:
            cmd.extend(["--bin", name])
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
# Suite E: Optional external tools (real cross-tests when available, SKIP when absent)
# ---------------------------------------------------------------------------
def _module_available(name: str) -> bool:
    try:
        return importlib.util.find_spec(name) is not None
    except Exception:
        return False


def _venv_bin() -> Path:
    return Path(sys.executable).parent


def _find_optional_tool(name: str, fallback: Path | None = None) -> str | None:
    hit = shutil.which(name)
    if hit:
        return hit
    candidates = [_venv_bin() / name]
    if fallback is not None:
        candidates.insert(0, fallback)
    for cand in candidates:
        if cand.exists() and os.access(cand, os.X_OK):
            return str(cand)
    return None


def _unshare_vcan_available() -> bool:
    if not shutil.which("unshare") or not shutil.which("ip") or not shutil.which("bash"):
        return False
    try:
        probe = subprocess.run(
            [
                "unshare",
                "-Urn",
                "bash",
                "-c",
                "ip link set lo up && ip link add dev vcan0 type vcan && ip link set vcan0 up",
            ],
            capture_output=True,
            text=True,
            timeout=8,
        )
        return probe.returncode == 0
    except Exception:
        return False


def _run_in_vcan(td: Path, stem: str, body: str, timeout: float = 30.0) -> tuple[int, str, str, float]:
    script = td / f"{stem}.sh"
    script.write_text(
        "#!/bin/bash\n"
        "set -u\n"
        "ip link set lo up 2>/dev/null || exit 91\n"
        "ip link add dev vcan0 type vcan 2>/dev/null || exit 92\n"
        "ip link set vcan0 mtu 72 2>/dev/null || exit 93\n"
        "ip link set vcan0 up 2>/dev/null || exit 94\n"
        f"cd {shlex.quote(str(ROOT))}\n"
        f"export PATH={shlex.quote(str(_venv_bin()))}:$PATH\n"
        "cleanup() { jobs -p | xargs -r kill 2>/dev/null || true; }\n"
        "trap cleanup EXIT\n"
        + body
        + "\n",
        encoding="utf-8",
    )
    return run_cmd(["unshare", "-Urn", "bash", str(script)], timeout=timeout, cwd=ROOT)


def suite_optional_tools(td: Path) -> None:
    suite = "Optional-Tools"
    vcan_ok = _unshare_vcan_available()
    vcan_skip_reason = "Linux unprivileged user+net namespace (unshare -Urn) with vcan unavailable"

    # xaloqi-tester (independent UDS client) -> openlaunch-can-sim over vcan0
    if not _module_available("xaloqi"):
        present = (DATA / "test_tools" / "uds_emulators" / "xaloqi-testlab-core").exists()
        skip(
            suite,
            "xaloqi-testlab-core",
            "xaloqi not installed in venv/PATH"
            + (" (source checkout present; install xaloqi-tester to run)" if present else ""),
        )
    elif not vcan_ok:
        skip(suite, "xaloqi-testlab-core", vcan_skip_reason)
    else:
        helper = td / "xaloqi_vcan_check.py"
        helper.write_text(
            "import asyncio, json\n"
            "from xaloqi.tester import UdsTester\n"
            "from xaloqi.tester.conformance.python_can_bus import PythonCanBus\n"
            "async def main():\n"
            "    bus = PythonCanBus(channel='vcan0')\n"
            "    try:\n"
            "        async with UdsTester(interface=bus, rx_id=0x7E8, tx_id=0x7E0, keepalive=False) as t:\n"
            "            vin = await t.raw_exchange(bytes.fromhex('22f190'))\n"
            "            tp = await t.raw_exchange(bytes.fromhex('3e00'))\n"
            "            print(json.dumps({'vin_resp': vin.hex(), 'tp_resp': tp.hex()}))\n"
            "    finally:\n"
            "        await bus.close()\n"
            "asyncio.run(main())\n",
            encoding="utf-8",
        )
        sim_log = td / "xaloqi-can-sim.log"
        out_file = td / "xaloqi-out.txt"
        body = f"""
{CAN_SIM} renault vcan0 > {shlex.quote(str(sim_log))} 2>&1 &
SIM=$!
sleep 0.4
{PYTHON} {helper} > {out_file} 2>&1
RC=$?
kill $SIM 2>/dev/null || true
wait $SIM 2>/dev/null || true
cat {out_file}
exit $RC
"""
        try:
            rc, out, err, ms = _run_in_vcan(td, "xaloqi_vcan", body, timeout=30.0)
            data = None
            for line in out.splitlines():
                try:
                    parsed = json.loads(line)
                    if isinstance(parsed, dict) and "vin_resp" in parsed:
                        data = parsed
                except json.JSONDecodeError:
                    pass
            ok = (
                rc == 0
                and data is not None
                and data.get("vin_resp") == "62f1905646313132333435363738393031323334"
                and data.get("tp_resp") == "7e00"
            )
            record(
                suite,
                "xaloqi-testlab-core",
                ok,
                f"UdsTester over vcan0 -> openlaunch-can-sim renault: vin={data.get('vin_resp') if data else None} tp={data.get('tp_resp') if data else None}"
                if ok
                else err_detail(rc, out, err),
                ms,
            )
        except subprocess.TimeoutExpired:
            record(suite, "xaloqi-testlab-core", False, "timeout (30s)")

    # udslib iso14229_server (C server) <- openlaunch-cli raw over vcan0
    udslib_bin = DATA / "test_tools" / "uds_emulators" / "udslib" / "iso14229_server"
    if not udslib_bin.exists():
        skip(suite, "udslib-iso14229-server", "udslib iso14229_server binary not built/found")
    elif not vcan_ok:
        skip(suite, "udslib-iso14229-server", vcan_skip_reason)
    else:
        srv_log = td / "udslib-server.log"
        body = f"""
{shlex.quote(str(udslib_bin))} vcan0 0x7E0 0x7E8 > {shlex.quote(str(srv_log))} 2>&1 &
SRV=$!
sleep 0.4
OUT1=$(./target/release/openlaunch-cli raw renault 0 3E00 --can vcan0 2>&1); RC1=$?
OUT2=$(./target/release/openlaunch-cli raw renault 0 22F190 --can vcan0 2>&1); RC2=$?
kill $SRV 2>/dev/null || true
wait $SRV 2>/dev/null || true
echo "$OUT1"
echo "$OUT2"
[ $RC1 -eq 0 ] || exit 1
echo "$OUT1" | grep -q '"response":"7E 00"' || exit 1
echo "$OUT2" | grep -q 'NRC 0x11 for service 0x22' || exit 1
exit 0
"""
        try:
            rc, out, err, ms = _run_in_vcan(td, "udslib_vcan", body, timeout=30.0)
            ok = rc == 0 and "7E 00" in out and "NRC 0x11" in out
            record(
                suite,
                "udslib-iso14229-server",
                ok,
                "openlaunch-cli raw 3E00 -> 7E 00; raw 22F190 -> NRC 0x11 (expected unsupported service)"
                if ok
                else err_detail(rc, out, err),
                ms,
            )
        except subprocess.TimeoutExpired:
            record(suite, "udslib-iso14229-server", False, "timeout (30s)")

    # gallia UDS client -> openlaunch-doip-sim over loopback DoIP
    gallia_bin = _find_optional_tool("gallia")
    if not gallia_bin:
        gallia_src = DATA / "test_tools" / "fuzz_replay" / "gallia"
        skip(
            suite,
            "gallia",
            "gallia not installed in venv/PATH"
            + (" (source checkout present)" if gallia_src.exists() else ""),
        )
    else:
        port = free_port()
        sim_log = td / "gallia-doip-sim.log"
        sim = subprocess.Popen(
            [str(DOIP_SIM), "renault", f"127.0.0.1:{port}"],
            stdin=subprocess.DEVNULL,
            stdout=sim_log.open("w", encoding="utf-8"),
            stderr=subprocess.STDOUT,
            text=True,
        )
        try:
            if not wait_port("127.0.0.1", port, timeout=5.0):
                record(suite, "gallia", False, f"openlaunch-doip-sim did not open 127.0.0.1:{port}")
            else:
                art = td / "gallia-artifacts"
                art.mkdir(exist_ok=True)
                target = f"doip://127.0.0.1:{port}?src_addr=0x0e00&target_addr=0x0100&protocol_version=2"
                rc, out, err, ms = run_cmd(
                    [
                        gallia_bin,
                        "primitive",
                        "uds",
                        "vin",
                        "-v",
                        "1",
                        "--target",
                        target,
                        "--no-dumpcap",
                        "--no-tester-present",
                        "--artifacts-base",
                        str(art),
                    ],
                    timeout=30.0,
                    cwd=ROOT,
                )
                vin_hex = "5646313132333435363738393031323334"
                combined = (out + "\n" + err).replace(" ", "").lower()
                ok = rc == 0 and vin_hex in combined
                record(
                    suite,
                    "gallia",
                    ok,
                    "gallia primitive uds vin --target doip://... -> VIN decoded (56 46 31 ...)" if ok else err_detail(rc, out, err),
                    ms,
                )
        except subprocess.TimeoutExpired:
            record(suite, "gallia", False, "timeout (30s)")
        finally:
            sim.terminate()
            try:
                sim.wait(timeout=3)
            except subprocess.TimeoutExpired:
                sim.kill()

    # can-replay ISO-TP responder <- openlaunch-cli raw over vcan0
    can_replay_script = DATA / "test_tools" / "fuzz_replay" / "can-replay" / "can-replay"
    if not (can_replay_script.exists() or _module_available("can_replay")):
        skip(suite, "can-replay", "can-replay checkout/script not found")
    elif not vcan_ok:
        skip(suite, "can-replay", vcan_skip_reason)
    else:
        log_path = td / "can-replay.log"
        map_path = td / "can-replay-mapping.json"
        log_path.write_text(
            "1700000000.000000 can0 7E0#023E00\n"
            "1700000000.100000 can0 7E8#027E00\n",
            encoding="utf-8",
        )
        env = os.environ.copy()
        env["PYTHONPATH"] = str(can_replay_script.parent) + (os.pathsep + env["PYTHONPATH"] if env.get("PYTHONPATH") else "")
        rc_b, out_b, err_b, _ = run_cmd(
            [
                PYTHON,
                str(can_replay_script),
                "build-index",
                "--format",
                "candump_basic",
                "--log",
                str(log_path),
                "--pair",
                "7E0:7E8",
                "-o",
                str(map_path),
            ],
            timeout=20.0,
            cwd=can_replay_script.parent,
            env=env,
        )
        if rc_b != 0 or not map_path.exists():
            record(suite, "can-replay", False, err_detail(rc_b, out_b, err_b))
        else:
            srv_log = td / "can-replay-server.log"
            body = f"""
{PYTHON} {shlex.quote(str(can_replay_script))} replay -i vcan0 --mapping {shlex.quote(str(map_path))} --exhaust --no-color > {shlex.quote(str(srv_log))} 2>&1 &
RP=$!
sleep 0.5
OUT=$(./target/release/openlaunch-cli raw renault 0 3E00 --can vcan0 2>&1); RC=$?
kill $RP 2>/dev/null || true
wait $RP 2>/dev/null || true
echo "$OUT"
[ $RC -eq 0 ] || exit 1
echo "$OUT" | grep -q '"response":"7E 00"' || exit 1
exit 0
"""
            try:
                rc, out, err, ms = _run_in_vcan(td, "can_replay_vcan", body, timeout=30.0)
                ok = rc == 0 and "7E 00" in out
                record(
                    suite,
                    "can-replay",
                    ok,
                    "openlaunch-cli raw 3E00 -> can-replay ISO-TP mapping reply 7E 00" if ok else err_detail(rc, out, err),
                    ms,
                )
            except subprocess.TimeoutExpired:
                record(suite, "can-replay", False, "timeout (30s)")

    # can-utils candump / canplayer (checkout-built or PATH)
    candump = _find_optional_tool("candump", DATA / "test_tools" / "can-utils" / "candump")
    canplayer = _find_optional_tool("canplayer", DATA / "test_tools" / "can-utils" / "canplayer")
    capture = td / "can-utils-capture.log"
    if not candump:
        skip(suite, "can-utils-candump", "candump not installed on PATH or data/test_tools/can-utils")
    elif not vcan_ok:
        skip(suite, "can-utils-candump", vcan_skip_reason)
    else:
        body = f"""
./target/release/openlaunch-can-sim renault vcan0 > {shlex.quote(str(td / 'candump-sim.log'))} 2>&1 &
SIM=$!
{shlex.quote(candump)} -L vcan0 > {shlex.quote(str(capture))} 2>{shlex.quote(str(td / 'candump.err'))} &
DUMP=$!
sleep 0.3
./target/release/openlaunch-cli read-vin renault 0 --can vcan0 > {shlex.quote(str(td / 'candump-cli.out'))} 2>&1
RC=$?
sleep 0.2
kill $DUMP 2>/dev/null || true
wait $DUMP 2>/dev/null || true
kill $SIM 2>/dev/null || true
wait $SIM 2>/dev/null || true
cat {shlex.quote(str(td / 'candump-cli.out'))}
[ $RC -eq 0 ] || exit 1
grep -q '7E0#' {shlex.quote(str(capture))} || exit 1
grep -q '7E8#' {shlex.quote(str(capture))} || exit 1
exit 0
"""
        try:
            rc, out, err, ms = _run_in_vcan(td, "candump_vcan", body, timeout=30.0)
            ok = rc == 0 and "VF112345678901234" in out
            record(
                suite,
                "can-utils-candump",
                ok,
                "candump -L vcan0 captured 7E0 request + 7E8 VIN response during openlaunch-cli read-vin" if ok else err_detail(rc, out, err),
                ms,
            )
        except subprocess.TimeoutExpired:
            record(suite, "can-utils-candump", False, "timeout (30s)")

    if not canplayer:
        skip(suite, "can-utils-canplayer", "canplayer not installed on PATH or data/test_tools/can-utils")
    elif not vcan_ok:
        skip(suite, "can-utils-canplayer", vcan_skip_reason)
    elif not (candump and capture.exists() and capture.stat().st_size > 0):
        skip(suite, "can-utils-canplayer", "requires candump capture from the previous can-utils check")
    else:
        replay_capture = td / "can-utils-replayed.log"
        body = f"""
{shlex.quote(candump)} -L vcan0 > {shlex.quote(str(replay_capture))} 2>/dev/null &
DUMP=$!
sleep 0.25
{shlex.quote(canplayer)} -I {shlex.quote(str(capture))} -t > {shlex.quote(str(td / 'canplayer.out'))} 2>&1
RC=$?
sleep 0.25
kill $DUMP 2>/dev/null || true
wait $DUMP 2>/dev/null || true
[ $RC -eq 0 ] || exit 1
grep -q '7E0#' {shlex.quote(str(replay_capture))} || exit 1
grep -q '7E8#' {shlex.quote(str(replay_capture))} || exit 1
exit 0
"""
        try:
            rc, out, err, ms = _run_in_vcan(td, "canplayer_vcan", body, timeout=30.0)
            ok = rc == 0
            record(
                suite,
                "can-utils-canplayer",
                ok,
                "canplayer -I captured.log -t vcan0 replayed 7E0/7E8 frames (observed by candump)" if ok else err_detail(rc, out, err),
                ms,
            )
        except subprocess.TimeoutExpired:
            record(suite, "can-utils-canplayer", False, "timeout (30s)")

# ---------------------------------------------------------------------------
# Suite H: Independent ELM327-emulator K-Line PTY cross-test
# ---------------------------------------------------------------------------
def suite_elm327_kline(td: Path) -> None:
    suite = "ELM327-KLine"
    if os.name == "nt":
        skip(suite, "kline-pty", "pseudo-terminals are Unix-only")
        return
    if not shutil.which("socat"):
        skip(suite, "kline-pty", "socat not installed")
        return
    if not _module_available("elm"):
        skip(suite, "kline-pty", "ELM327-emulator `elm` package not available in this Python")
        return
    ecu_pty = td / "kline_ecu"
    cli_pty = td / "kline_cli"
    elm_log = td / "kline_elm.log"
    socat = subprocess.Popen(
        ["socat", f"pty,raw,echo=0,link={ecu_pty}", f"pty,raw,echo=0,link={cli_pty}"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
    )
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline and not (ecu_pty.exists() and cli_pty.exists()):
        time.sleep(0.05)
    if not (ecu_pty.exists() and cli_pty.exists()):
        stop_proc(socat)
        record(suite, "pty-start", False, "socat did not create K-Line PTY pair")
        return
    log_handle = elm_log.open("w", encoding="utf-8")
    elm = subprocess.Popen(
        [PYTHON, "-m", "elm", "-K", str(ecu_pty), "-s", "car"],
        stdout=log_handle,
        stderr=subprocess.STDOUT,
        cwd=td,
        text=True,
    )
    try:
        time.sleep(0.7)
        rc, out, err, ms = run_cli(
            ["kwp-start", "fiat", "--kline", str(cli_pty), "--mode", "real"],
            timeout=12.0,
        )
        ok = (
            rc == 0
            and '"command":"kwp-start"' in out
            and '"transport":"kwp-kline"' in out
            and '"mode":"real"' in out
            and '"kb1":"0x8F"' in out
            and '"kb2":"0x8F"' in out
        )
        record(
            suite,
            "kwp-start-real-via-elm-kline",
            ok,
            "kwp-start real via echoed ELM327-emulator K-Line: C1 8F 8F" if ok else err_detail(rc, out, err),
            ms,
        )
        rc2, out2, err2, ms2 = run_cli(
            ["kwp-clear", "fiat", "--kline", str(cli_pty), "--mode", "real"],
            timeout=10.0,
        )
        msg2 = out2 + err2
        ok2 = rc2 != 0 and "blocked" in msg2.lower()
        record(
            suite,
            "kwp-clear-real-blocked",
            ok2,
            "kwp-clear blocked in real mode without --allow-clear-dtc" if ok2 else err_detail(rc2, out2, err2),
            ms2,
        )
    finally:
        stop_proc(elm)
        stop_proc(socat)
        log_handle.close()
    log_text = elm_log.read_text(encoding="utf-8", errors="replace") if elm_log.is_file() else ""
    legacy = "Unknown request: '1081'" in log_text
    record(
        suite,
        "emulator-no-legacy-1081",
        not legacy,
        "emulator log has no legacy 10 81 request" if not legacy else "emulator saw legacy request '1081'",
        0.0,
    )


# ---------------------------------------------------------------------------
# Suite G: Wire-level RealReadOnly/RealClearDtc/RealWrite safety gate
# ---------------------------------------------------------------------------
def _capture_payloads(capture: Path) -> list[bytes]:
    """Extract ISO-TP first-frame payloads from `candump -L` output."""
    payloads: list[bytes] = []
    if not capture.is_file():
        return payloads
    for line in capture.read_text(encoding="utf-8", errors="replace").splitlines():
        line = line.strip()
        if not line or "#" not in line:
            continue
        try:
            frame = line.split()[-1]
            _, data_hex = frame.split("#", 1)
            if data_hex.startswith("#"):
                data_hex = data_hex[1:]
            data_hex = "".join(c for c in data_hex if c in "0123456789abcdefABCDEF")
            if len(data_hex) < 2 or len(data_hex) % 2:
                continue
            data = bytes.fromhex(data_hex)
        except ValueError:
            continue
        if not data:
            continue
        b0 = data[0]
        if b0 & 0xF0 == 0:
            n = b0 & 0x0F
            if 0 < n <= 7 and len(data) >= 1 + n:
                payloads.append(data[1:1 + n])
        elif b0 & 0xF0 == 0x10 and len(data) >= 3:
            payloads.append(data[2:])
    return payloads


def _forbidden_payload(payload: bytes) -> bool:
    if not payload:
        return False
    svc = payload[0]
    if svc in {0x2E, 0x14, 0x31, 0x27, 0x2F, 0x11, 0x28, 0x85}:
        return True
    if svc == 0x10 and len(payload) >= 2 and payload[1] == 0x02:
        return True
    return False


def suite_real_write_gate(td: Path) -> None:
    suite = "RealWrite-Gate"
    if not _unshare_vcan_available():
        skip(suite, "real-write-gate", "unshare -Urn/vcan unavailable")
        return
    candump = _find_optional_tool("candump", DATA / "test_tools" / "can-utils" / "candump")
    if not candump:
        skip(suite, "real-write-gate", "candump not available (PATH or data/test_tools/can-utils)")
        return
    cli = shlex.quote(str(CLI))
    can_sim = shlex.quote(str(CAN_SIM))
    candump_q = shlex.quote(str(candump))
    td_q = shlex.quote(str(td))

    def run_phase(stem: str, body: str) -> tuple[int, str, str, float]:
        return _run_in_vcan(td, stem, body, timeout=45.0)

    # Phase 1: allowed read commands succeed; forbidden commands blocked with
    # zero forbidden service frames on the captured CAN bus.
    cap1 = td / "gate_cap.log"
    rc1_file = td / "gate_rc.txt"
    body1 = f"""
TD={td_q}
{can_sim} renault vcan0 >"$TD/gate_sim.log" 2>&1 &
SIM=$!
sleep 0.4
{candump_q} -L vcan0 >"$TD/gate_cap.log" 2>"$TD/gate_dump.err" &
DUMP=$!
sleep 0.25
run_cli() {{
  name="$1"; shift
  {cli} "$@" >"$TD/$name.out" 2>"$TD/$name.err"
  echo "$name=$?" >>"$TD/gate_rc.txt"
}}
run_cli read_vin --mode real read-vin renault 0 --can vcan0
run_cli read_did --mode real read-did renault 0 F190 --can vcan0
run_cli obd_status --mode real obd-status renault --can vcan0
run_cli read_dtc --mode real read-dtc renault 0 --can vcan0
run_cli raw_tp --mode real raw renault 0 3E00 --can vcan0
run_cli session03 --mode real session renault 0 03 --can vcan0
run_cli blk_write --mode real write-did renault 0 F199 00112233445566778899AABBCCDDEEFF --can vcan0
run_cli blk_clear --mode real clear-dtc renault 0 --can vcan0
run_cli blk_obdclear --mode real obd-clear-dtc renault --can vcan0
run_cli blk_raw2e --mode real raw renault 0 2EF1990011 --can vcan0
run_cli blk_raw31 --mode real raw renault 0 3101FF00 --can vcan0
run_cli blk_session02 --mode real session renault 0 02 --can vcan0
run_cli blk_control --mode real control-dtc renault 0 on --can vcan0
run_cli blk_reset --mode real ecu-reset renault 0 --can vcan0
run_cli blk_raw27 --mode real raw renault 0 2701 --can vcan0
sleep 0.3
kill $DUMP $SIM 2>/dev/null || true
wait $DUMP 2>/dev/null || true
wait $SIM 2>/dev/null || true
exit 0
"""
    try:
        rc, out, err, ms = run_phase("gate_phase1", body1)
    except subprocess.TimeoutExpired:
        record(suite, "readonly-gate", False, "timeout (45s)")
        return
    rcs: dict[str, int] = {}
    if rc1_file.is_file():
        for line in rc1_file.read_text(encoding="utf-8", errors="replace").splitlines():
            if "=" in line:
                name, val = line.split("=", 1)
                try:
                    rcs[name] = int(val.strip())
                except ValueError:
                    pass
    allowed = ["read_vin", "read_did", "obd_status", "read_dtc", "raw_tp", "session03"]
    blocked = [
        "blk_write", "blk_clear", "blk_obdclear", "blk_raw2e", "blk_raw31",
        "blk_session02", "blk_control", "blk_reset", "blk_raw27",
    ]
    allowed_ok = all(rcs.get(name) == 0 for name in allowed)
    blocked_ok = all(name in rcs and rcs[name] != 0 for name in blocked)
    payloads = _capture_payloads(cap1)
    forbidden = [p.hex() for p in payloads if _forbidden_payload(p)]
    has_22 = any(p and p[0] == 0x22 for p in payloads)
    has_10_03 = any(len(p) >= 2 and p[0] == 0x10 and p[1] == 0x03 for p in payloads)
    has_3e = any(p and p[0] == 0x3E for p in payloads)
    allowed_detail = "allowed rcs: " + ", ".join(
        f"{n}={rcs.get(n)}" for n in allowed
    )
    record(
        suite,
        "readonly-allowed-commands",
        allowed_ok,
        allowed_detail if allowed_ok else err_detail(rc, out, err) + f" rcs={rcs}",
        ms,
    )
    record(
        suite,
        "readonly-forbidden-blocked",
        blocked_ok,
        f"blocked {len(blocked)}/{len(blocked)} write/control/clear commands" if blocked_ok else f"rcs={rcs}",
        ms,
    )
    record(
        suite,
        "readonly-wire-zero-forbidden-tx",
        not forbidden,
        "zero forbidden service frames in capture" if not forbidden else f"leaked frames: {forbidden[:5]}",
        0.0,
    )
    record(
        suite,
        "readonly-wire-allowed-tx-present",
        has_22 and has_10_03 and has_3e,
        f"captured allowed frames: 0x22={has_22} 0x10/03={has_10_03} 0x3E={has_3e}",
        0.0,
    )

    # Phase 2: RealClearDtc positive control (0x14 + pre-clear JSON backup).
    bk_clear = td / "gate_clear_backup"
    cap2 = td / "gate_cap_clear.log"
    body2 = f"""
TD={td_q}
{can_sim} renault vcan0 >"$TD/gate_sim2.log" 2>&1 &
SIM=$!
sleep 0.4
{candump_q} -L vcan0 >"$TD/gate_cap_clear.log" 2>"$TD/gate_dump2.err" &
DUMP=$!
sleep 0.25
{cli} --mode real --allow-clear-dtc --backup-dir {shlex.quote(str(bk_clear))} clear-dtc renault 0 --can vcan0 >"$TD/clear_allow.out" 2>"$TD/clear_allow.err"
echo "clear_allow=$?" >"$TD/clear_rc.txt"
sleep 0.3
kill $DUMP $SIM 2>/dev/null || true
wait $DUMP 2>/dev/null || true
wait $SIM 2>/dev/null || true
exit 0
"""
    try:
        rc, out, err, ms = run_phase("gate_phase2", body2)
    except subprocess.TimeoutExpired:
        record(suite, "clear-positive-backup-and-0x14", False, "timeout (45s)")
    else:
        clear_rc = -1
        if (td / "clear_rc.txt").is_file():
            try:
                clear_rc = int((td / "clear_rc.txt").read_text().strip().split("=", 1)[1])
            except Exception:
                pass
        backups = sorted(bk_clear.glob("*.json")) if bk_clear.is_dir() else []
        out2 = (td / "clear_allow.out").read_text(encoding="utf-8", errors="replace") if (td / "clear_allow.out").is_file() else ""
        cap2_payloads = _capture_payloads(cap2)
        has_14 = any(p and p[0] == 0x14 for p in cap2_payloads)
        other_forbidden = [p.hex() for p in cap2_payloads if _forbidden_payload(p) and not (p and p[0] == 0x14)]
        ok = (
            clear_rc == 0
            and "cleared" in out2
            and len(backups) >= 1
            and has_14
            and not other_forbidden
        )
        detail = f"rc={clear_rc} backups={len(backups)} has_0x14={has_14} other_forbidden={len(other_forbidden)}" if ok else err_detail(rc, out, err) + f" clear_rc={clear_rc} backups={len(backups)} payloads={[p.hex() for p in cap2_payloads[:12]]}"
        record(suite, "clear-positive-backup-and-0x14", ok, detail, ms)

    # Phase 3: RealWrite preflight blocks before any 0x2E write/backup.
    bk_write = td / "gate_write_backup"
    cap3 = td / "gate_cap_write.log"
    body3 = f"""
TD={td_q}
{can_sim} renault vcan0 >"$TD/gate_sim3.log" 2>&1 &
SIM=$!
sleep 0.4
{candump_q} -L vcan0 >"$TD/gate_cap_write.log" 2>"$TD/gate_dump3.err" &
DUMP=$!
sleep 0.25
{cli} --mode real --allow-write --backup-dir {shlex.quote(str(bk_write))} write-did renault 0 F199 00112233445566778899AABBCCDDEEFF --can vcan0 >"$TD/write_allow.out" 2>"$TD/write_allow.err"
echo "write_allow=$?" >"$TD/write_rc.txt"
sleep 0.3
kill $DUMP $SIM 2>/dev/null || true
wait $DUMP 2>/dev/null || true
wait $SIM 2>/dev/null || true
exit 0
"""
    try:
        rc, out, err, ms = run_phase("gate_phase3", body3)
    except subprocess.TimeoutExpired:
        record(suite, "write-preflight-blocked-no-0x2e", False, "timeout (45s)")
    else:
        write_rc = -1
        if (td / "write_rc.txt").is_file():
            try:
                write_rc = int((td / "write_rc.txt").read_text().strip().split("=", 1)[1])
            except Exception:
                pass
        out3 = (td / "write_allow.out").read_text(encoding="utf-8", errors="replace") if (td / "write_allow.out").is_file() else ""
        err3 = (td / "write_allow.err").read_text(encoding="utf-8", errors="replace") if (td / "write_allow.err").is_file() else ""
        cap3_payloads = _capture_payloads(cap3)
        leaked_2e = [p.hex() for p in cap3_payloads if p and p[0] == 0x2E]
        backups_w = list(bk_write.glob("*.json")) if bk_write.is_dir() else []
        msg = out3 + err3
        blocked_preflight = "preflight refused" in msg or "blocked" in msg.lower()
        ok = write_rc != 0 and blocked_preflight and not leaked_2e and not backups_w
        record(
            suite,
            "write-preflight-blocked-no-0x2e",
            ok,
            f"rc={write_rc} backups={len(backups_w)} 0x2E_frames={len(leaked_2e)} msg={msg[:180]}",
            ms,
        )


def suite_slcan(td: Path) -> None:
    del td
    suite = "SLCAN"
    script = TOOLS / "cross_suites" / "slcan_suite.py"
    if not script.is_file():
        skip(suite, "suite", f"missing {script}")
        return
    try:
        spec = importlib.util.spec_from_file_location("openlaunch_slcan_suite", script)
        if spec is None or spec.loader is None:
            raise RuntimeError(f"cannot load {script}")
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        results = mod.run_checks(ROOT)
    except Exception as exc:  # noqa: BLE001
        record(suite, "suite-error", False, repr(exc))
        return
    for result in results:
        name = str(result.get("name", "check"))
        detail = str(result.get("detail", ""))
        status = result.get("status")
        if status == "SKIP":
            skip(suite, name, detail)
        else:
            record(suite, name, status == "PASS", detail)


def suite_wp25_db(td: Path) -> None:
    del td
    suite = "WP25-DB"
    script = TOOLS / "cross_suites" / "wp25_db_suite.py"
    if not script.is_file():
        skip(suite, "suite", f"missing {script}")
        return
    try:
        spec = importlib.util.spec_from_file_location("openlaunch_wp25_db_suite", script)
        if spec is None or spec.loader is None:
            raise RuntimeError(f"cannot load {script}")
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        results = mod.run_checks(ROOT)
    except Exception as exc:  # noqa: BLE001
        record(suite, "suite-error", False, repr(exc))
        return
    for result in results:
        name = str(result.get("name", "check"))
        detail = str(result.get("detail", ""))
        status = result.get("status")
        if status == "SKIP":
            skip(suite, name, detail)
        else:
            record(suite, name, status == "PASS", detail)


def suite_realtrace_corpus(td: Path) -> None:
    del td
    suite = "RealTrace-Corpus"
    script = TOOLS / "cross_suites" / "realtrace_corpus.py"
    if not script.is_file():
        skip(suite, "suite", f"missing {script}")
        return
    try:
        spec = importlib.util.spec_from_file_location("openlaunch_realtrace_corpus", script)
        if spec is None or spec.loader is None:
            raise RuntimeError(f"cannot load {script}")
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        results = mod.run_checks(ROOT)
    except Exception as exc:  # noqa: BLE001
        record(suite, "suite-error", False, repr(exc))
        return
    for result in results:
        name = str(result.get("name", "check"))
        detail = str(result.get("detail", ""))
        status = result.get("status")
        if status == "SKIP":
            skip(suite, name, detail)
        else:
            record(suite, name, status == "PASS", detail)


def suite_j2534_mock(td: Path) -> None:
    suite = "J2534-Mock"
    cc = shutil.which("gcc") or shutil.which("clang") or shutil.which("cc")
    if not cc:
        skip(suite, "host-selftest", "no C compiler (gcc/clang/cc) in PATH")
        return
    src = TOOLS / "mock_j2534.c"
    harness = TOOLS / "j2534_mock_selftest.c"
    if not src.is_file() or not harness.is_file():
        skip(suite, "host-selftest", "mock_j2534.c or j2534_mock_selftest.c missing")
        return
    out = td / "j2534_mock_selftest"
    cmd = [
        cc, "-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic",
        str(src), str(harness), "-o", str(out),
    ]
    started = time.time()
    cp = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
    compile_ms = (time.time() - started) * 1000.0
    if cp.returncode != 0:
        record(suite, "compile-c11-pedantic", False,
               (cp.stderr or cp.stdout or "compile failed")[-400:], compile_ms)
        return
    record(suite, "compile-c11-pedantic", True,
           f"gcc strict compile ok ({src.name} + {harness.name})", compile_ms)
    started = time.time()
    try:
        rp = subprocess.run([str(out)], capture_output=True, text=True, timeout=30)
    except subprocess.TimeoutExpired:
        record(suite, "host-selftest-166", False, "selftest timed out", 30000.0)
        return
    elapsed_ms = (time.time() - started) * 1000.0
    lines = [ln.strip() for ln in (rp.stdout or "").splitlines() if ln.strip()]
    tail = lines[-1] if lines else (rp.stderr or "").strip()[-200:]
    ok = rp.returncode == 0 and "ALL 166 CHECKS PASSED" in (rp.stdout or "")
    record(suite, "host-selftest-166", ok, tail, elapsed_ms)


# ---------------------------------------------------------------------------
# Suite selection, report paths and CLI
# ---------------------------------------------------------------------------
BINARIES: dict[str, Path] = {
    "cli": CLI,
    "sim": SIM,
    "doip-sim": DOIP_SIM,
    "can-sim": CAN_SIM,
}

SUITES: dict[str, dict[str, Any]] = {
    "multibrand-elm": {
        "description": "10 built-in brands via openlaunch-sim + openlaunch-cli ELM TCP (no data/ or venv)",
        "binaries": ("cli", "sim"),
        "run": lambda td, _launcher: suite_multibrand_elm_tcp(td),
    },
    "elm327-emulator-tcp": {
        "description": "Ircama/ELM327-emulator TCP scenarios (needs Python elm package/venv)",
        "binaries": ("cli",),
        "run": suite_elm327_emulator_tcp,
    },
    "elm327-emulator-pty": {
        "description": "Ircama/ELM327-emulator PTY scenarios (Unix; needs Python elm package/venv)",
        "binaries": ("cli",),
        "run": suite_elm327_emulator_pty,
    },
    "elm327-kline": {
        "description": "ELM327-emulator K-Line echoed PTY <-> openlaunch-cli kwp-start (needs socat + elm)",
        "binaries": ("cli",),
        "run": lambda td, _launcher: suite_elm327_kline(td),
    },
    "doip-cross-client": {
        "description": "doipclient 1.3.0 -> openlaunch-doip-sim loopback (needs Python doipclient)",
        "binaries": ("doip-sim",),
        "run": lambda td, _launcher: suite_doip_cross_client(td),
    },
    "doip-cli-simulator": {
        "description": "openlaunch-cli --doip -> data/test_tools doip-simulator libraries",
        "binaries": ("cli",),
        "run": lambda td, _launcher: suite_doip_cli_to_simulator(td),
    },
    "realtrace-replay": {
        "description": "tools/replay_ecu.py on recorded logs in data/ (needs data/ traces)",
        "binaries": (),
        "run": lambda td, _launcher: suite_replay(td),
    },
    "optional-tools": {
        "description": "Optional external tools (needs data/ and/or PATH; missing tools SKIP)",
        "binaries": ("cli", "doip-sim", "can-sim"),
        "run": lambda td, _launcher: suite_optional_tools(td),
    },
    "real-write-gate": {
        "description": "Wire-level RealReadOnly/RealClearDtc/RealWrite safety gate over vcan0",
        "binaries": ("cli", "can-sim"),
        "run": lambda td, _launcher: suite_real_write_gate(td),
    },
    "realtrace-corpus": {
        "description": "Real-trace corpus summaries/fixtures via tools/cross_suites/realtrace_corpus.py",
        "binaries": (),
        "run": lambda td, _launcher: suite_realtrace_corpus(td),
    },
    "j2534-mock": {
        "description": "J2534 mock DLL C11 host self-test (166 checks, strict gcc compile)",
        "binaries": (),
        "run": lambda td, _launcher: suite_j2534_mock(td),
    },
    "slcan": {
        "description": "SLCAN Lawicel PTY cross-tests via tools/cross_suites/slcan_suite.py (ELM327-emulator -c)",
        "binaries": ("cli",),
        "run": lambda td, _launcher: suite_slcan(td),
    },
    "wp25-db-scan": {
        "description": "WP25 scan/health --from-db and live-db simulator + ELM/SLCAN loopback cross-tests",
        "binaries": ("cli",),
        "run": lambda td, _launcher: suite_wp25_db(td),
    },
}

SUITE_ORDER = [
    "multibrand-elm",
    "elm327-emulator-tcp",
    "elm327-emulator-pty",
    "elm327-kline",
    "doip-cross-client",
    "doip-cli-simulator",
    "realtrace-replay",
    "optional-tools",
    "real-write-gate",
    "realtrace-corpus",
    "j2534-mock",
    "slcan",
    "wp25-db-scan",
]


def required_binaries(selected: list[str]) -> list[Path]:
    needed = {name for suite in selected for name in SUITES[suite]["binaries"]}
    return [BINARIES[name] for name in BINARIES if name in needed]


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="OpenLaunch TR independent cross-test pipeline (WP11).",
        epilog=(
            "Available suites: "
            + ", ".join(SUITE_ORDER)
            + ". With no --suite argument all suites run in the default order."
        ),
    )
    parser.add_argument(
        "--suite",
        action="append",
        default=[],
        metavar="NAME[,NAME...]",
        help="run only the named suite(s); repeatable and/or comma-separated (e.g. --suite multibrand-elm)",
    )
    parser.add_argument(
        "--report",
        metavar="PATH",
        default=None,
        help=(
            "write the JSON report to PATH (default: data/test_tools/last_cross_test_report.json; "
            "OPENLAUNCH_CROSS_REPORT env overrides)"
        ),
    )
    parser.add_argument(
        "--list-suites",
        action="store_true",
        help="list available suite names and exit",
    )
    return parser


def select_suites(
    raw_values: list[str], parser: argparse.ArgumentParser | None = None
) -> list[str]:
    if not raw_values:
        return list(SUITE_ORDER)
    requested: set[str] = set()
    for raw in raw_values:
        for part in raw.split(","):
            name = part.strip()
            if not name:
                message = "empty suite name in --suite"
                if parser is not None:
                    parser.error(message)
                raise ValueError(message)
            if name == "all":
                requested.update(SUITE_ORDER)
                continue
            if name not in SUITES:
                message = f"unknown suite '{name}' (available: {', '.join(SUITE_ORDER)})"
                if parser is not None:
                    parser.error(message)
                raise ValueError(message)
            requested.add(name)
    return [name for name in SUITE_ORDER if name in requested]


def print_suites() -> None:
    for name in SUITE_ORDER:
        spec = SUITES[name]
        bins = ", ".join(spec["binaries"]) or "none"
        print(f"{name:<22} binaries={bins:<22} {spec['description']}")


def resolve_report_path(cli_report: str | None = None) -> Path:
    override = os.environ.get("OPENLAUNCH_CROSS_REPORT")
    if override:
        return Path(override)
    if cli_report:
        return Path(cli_report)
    candidate = DATA / "test_tools" / "last_cross_test_report.json"
    if candidate.parent.exists():
        return candidate
    base = Path("/tmp/opencode") if Path("/tmp/opencode").is_dir() else Path(tempfile.gettempdir())
    return base / "last_cross_test_report.json"


def default_report_path() -> Path:
    return resolve_report_path(None)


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


def write_report(report_path: Path) -> tuple[int, int, int]:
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
    return passed, failed, skipped


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.list_suites:
        print_suites()
        return 0
    selected = select_suites(args.suite, parser)
    report_path = resolve_report_path(args.report)

    print("=== OpenLaunch TR Independent Cross-Test Pipeline (WP11) ===")
    print(f"repo={ROOT} python={PYTHON}")
    if not ensure_binaries(required_binaries(selected)):
        _, failed, _ = write_report(report_path)
        return 0 if failed == 0 else 1

    with tempfile.TemporaryDirectory(prefix="openlaunch_cross_", dir=TMP_BASE) as td_raw:
        td = Path(td_raw)
        launcher = td / "elm_launcher.py"
        launcher.write_text(ELM_LAUNCHER, encoding="utf-8")
        for suite_name in selected:
            SUITES[suite_name]["run"](td, launcher)

    _, failed, _ = write_report(report_path)
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
