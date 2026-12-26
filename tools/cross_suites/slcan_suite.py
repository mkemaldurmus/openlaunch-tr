#!/usr/bin/env python3
"""Standalone SLCAN (Lawicel) cross-test suite (WP18 lane 2).

Hardware-free cross-check between ``openlaunch-cli --slcan <port>`` and
Ircama/ELM327-emulator in SLCAN mode, using a ``socat`` linked pseudo-terminal
pair. Missing prerequisites (Windows/non-POSIX, ``socat``, the ``elm`` Python
package, pyserial, the release CLI binary, or ``--slcan`` support not yet
integrated) yield explicit SKIP results, never a crash.

Direct usage (use the same interpreter as ``tools/run_cross_tests.py``):

  data/test_tools/.venv/bin/python tools/cross_suites/slcan_suite.py --selftest
  data/test_tools/.venv/bin/python tools/cross_suites/slcan_suite.py --root /path/to/repo --json

Integration contract for the main agent (no change made here):
``from``-load this file from ``tools/run_cross_tests.py`` and call
``run_checks(ROOT)``. Every returned dict has ``name``, ``status``
(``PASS``/``FAIL``/``SKIP``), ``ok`` (bool/None) and ``detail``.

Expected CLI invocations (10-bit/11-bit functional OBD and 11-bit physical
UDS; ``--slcan`` is placed after the command like existing ``--elm`` calls and
is parsed position-independently by the CLI argument loop):

  openlaunch-cli obd-raw renault 0100 --slcan <cli_pty>
  openlaunch-cli obd-status renault --slcan <cli_pty>
  openlaunch-cli raw renault 0 220200 --slcan <cli_pty>   # UDS 0x22 SF
  openlaunch-cli raw renault 0 2101 --slcan <cli_pty>     # UDS 0x21 MF + FC
  openlaunch-cli obd-status renault --slcan <nonexistent>

Emulator command used:

  <sys.executable> -m elm -c <ecu_pty> -s car -b <batch_out> -v 10

``-c`` selects ELM327-emulator's SLCAN bus mode; the default ``car`` scenario
has zero stored/pending/permanent DTCs. The 29-bit framing check runs a
self-contained stdlib PTY loopback responder (strict extended ``T`` frames)
because ELM327-emulator 4.0.0 lacks 29-bit response mapping. Temporary
PTYs/processes are always removed in ``finally`` and emulator log tails are
attached to failing checks.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import os
import pty as pty_mod
import re
import select
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import tty
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[2]
TMP_BASE = "/tmp/opencode" if Path("/tmp/opencode").is_dir() else None
EMU_READY_TIMEOUT = 8.0
CLI_TIMEOUT = 10.0
TIMEOUT_CHECK_LIMIT = 5.0
_SLCAN_REQUEST_RE = re.compile(r"SLCAN request '([0-9A-Fa-f]+)' from ([0-9A-Fa-f]+)")
_SLCAN_RECEIVED_RE = re.compile(r"SLCAN received '([tT][0-9A-Fa-f]+)'")
_SLCAN_FC_RE = re.compile(r"SLCAN received flow control from ([0-9A-Fa-f]+)")
_HEX_DIGITS = set("0123456789abcdefABCDEF")


# ---------------------------------------------------------------------------
# Result / subprocess helpers
# ---------------------------------------------------------------------------
def _record(
    results: list[dict[str, Any]],
    name: str,
    ok: bool | None,
    detail: str,
) -> None:
    status = "SKIP" if ok is None else ("PASS" if ok else "FAIL")
    results.append(
        {
            "name": name,
            "status": status,
            "ok": ok,
            "detail": _one_line(detail, 480),
        }
    )


def _one_line(text: str, limit: int = 300) -> str:
    return re.sub(r"\s+", " ", str(text)).strip()[:limit]


def _as_text(value: Any) -> str:
    if value is None:
        return ""
    if isinstance(value, bytes):
        return value.decode("utf-8", errors="replace")
    return str(value)


def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def _tail(path: Path, limit: int = 200) -> str:
    text = _read_text(path)
    if not text:
        return ""
    return _one_line(text[-limit * 3 :], limit)


def _emu_log_tail(td: Path, limit: int = 220) -> str:
    parts: list[str] = []
    for name in ("elm.log", "elm_batch.out", "emulator_stderr.log", "socat.log"):
        path = td / name
        tail = _tail(path, limit // 2 if name != "elm.log" else limit)
        if tail:
            parts.append(f"{name}: {tail}")
    return _one_line(" | ".join(parts), limit)


def _stop_proc(proc: subprocess.Popen[str] | None) -> bool:
    if proc is None:
        return True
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
    return proc.poll() is not None


def _run_cli(
    cli: Path,
    root: Path,
    args: list[str],
    timeout: float,
) -> tuple[int | None, str, str, float, bool]:
    t0 = time.monotonic()
    try:
        cp = subprocess.run(
            [str(cli), *args],
            cwd=str(root),
            capture_output=True,
            text=True,
            errors="replace",
            timeout=timeout,
        )
        elapsed_ms = (time.monotonic() - t0) * 1000.0
        return cp.returncode, (cp.stdout or "").strip(), (cp.stderr or "").strip(), elapsed_ms, False
    except subprocess.TimeoutExpired as exc:
        elapsed_ms = (time.monotonic() - t0) * 1000.0
        return (
            None,
            _as_text(exc.stdout).strip(),
            _as_text(exc.stderr).strip(),
            elapsed_ms,
            True,
        )


def _cli_failure(
    rc: int | None,
    out: str,
    err: str,
    elapsed_ms: float,
    timed_out: bool,
    timeout: float,
    td: Path | None = None,
) -> str:
    if timed_out:
        text = f"timeout after {elapsed_ms:.0f} ms (limit {timeout:.0f}s)"
    else:
        text = f"rc={rc} {_one_line(err or out, 180)}"
    if td is not None:
        tail = _emu_log_tail(td)
        if tail:
            text += f" | emu: {tail}"
    return text


def _parse_json(out: str) -> tuple[dict[str, Any] | None, str]:
    try:
        value = json.loads(out)
    except Exception as exc:  # noqa: BLE001
        return None, f"json={exc}"
    if not isinstance(value, dict):
        return None, f"json root={type(value).__name__}"
    return value, ""


def _norm_hex(value: Any) -> str:
    if not isinstance(value, str):
        return ""
    return re.sub(r"[^0-9A-Fa-f]", "", value).upper()


def _valid_11bit_slcan_frame(frame: str) -> bool:
    if not frame.startswith("t") or len(frame) < 5:
        return False
    body = frame[1:]
    id_hex, dlc_hex, data_hex = body[:3], body[3], body[4:]
    if any(ch not in _HEX_DIGITS for ch in body):
        return False
    try:
        dlc = int(dlc_hex, 16)
    except ValueError:
        return False
    return dlc <= 8 and len(data_hex) >= dlc * 2


def _slcan_frame(extended: bool, can_id: str, data: list[int]) -> str:
    prefix = "T" if extended else "t"
    return f"{prefix}{can_id.upper()}{len(data):X}" + "".join(f"{b:02X}" for b in data)


def _parse_extended_slcan_frame(line: str) -> tuple[str, int, bytes] | None:
    """Parse a strict 29-bit Lawicel frame line ``T<8hex id><dlc><data>``."""
    if not line.startswith("T") or len(line) < 10:
        return None
    body = line[1:]
    if any(ch not in _HEX_DIGITS for ch in body):
        return None
    can_id_hex, dlc_hex, data_hex = body[:8], body[8], body[9:]
    if int(can_id_hex, 16) > 0x1FFFFFFF:
        return None
    dlc = int(dlc_hex, 16)
    if dlc > 8 or len(data_hex) != dlc * 2:
        return None
    return can_id_hex.upper(), dlc, bytes.fromhex(data_hex)


# ---------------------------------------------------------------------------
# Prerequisites / CLI capability detection
# ---------------------------------------------------------------------------
def _cli_has_slcan(cli: Path, root: Path) -> tuple[bool, str]:
    try:
        cp = subprocess.run(
            [str(cli), "--help"],
            cwd=str(root),
            capture_output=True,
            text=True,
            errors="replace",
            timeout=5.0,
        )
    except Exception as exc:  # noqa: BLE001
        return False, f"cannot run --help: {exc!r}"
    text = f"{cp.stdout or ''}\n{cp.stderr or ''}"
    if "--slcan" in text:
        return True, "usage mentions --slcan"

    # The integrated parser should recognize --slcan even if the usage string
    # was not updated. Probe before the command so old parsers mistake
    # --slcan for an unknown command instead of silently ignoring it.
    missing = Path(tempfile.gettempdir()) / f"openlaunch-slcan-probe-{os.getpid()}-missing"
    try:
        cp = subprocess.run(
            [str(cli), "--slcan", str(missing), "obd-status", "renault"],
            cwd=str(root),
            capture_output=True,
            text=True,
            errors="replace",
            timeout=6.0,
        )
    except Exception as exc:  # noqa: BLE001
        return False, f"--slcan probe failed: {exc!r}"
    probe = f"{cp.stdout or ''}\n{cp.stderr or ''}"
    low = probe.lower()
    if (
        "unknown command '--slcan'" in low
        or "unknown option '--slcan'" in low
        or "unexpected argument '--slcan'" in low
    ):
        return False, "usage has no --slcan and parser rejects --slcan"
    if cp.returncode != 0 and any(
        token in low
        for token in ("--slcan", "slcan", "open serial", "io error", "no such file", "serial port")
    ):
        return True, "parser recognized --slcan on nonexistent-port probe"
    return False, f"usage has no --slcan (help={_one_line(text, 100)})"


def _preconditions(root: Path) -> tuple[str | None, Path | None]:
    if os.name == "nt" or os.name != "posix":
        return (
            "SLCAN suite needs Unix pseudo-terminals (socat/ELM327-emulator PTY); "
            "skipped on this platform",
            None,
        )
    if not shutil.which("socat"):
        return "socat not installed (required to link the emulator/CLI PTY pair)", None
    if importlib.util.find_spec("elm") is None:
        return (
            "ELM327-emulator `elm` package not available in this Python "
            "(run under data/test_tools/.venv/bin/python)",
            None,
        )
    if importlib.util.find_spec("serial") is None:
        return "pyserial `serial` package not available in this Python (needed for emulator probe)", None
    cli = root / "target" / "release" / ("openlaunch-cli.exe" if os.name == "nt" else "openlaunch-cli")
    if not cli.is_file():
        return f"release binary missing: {cli} (build openlaunch-cli first)", None
    supported, why = _cli_has_slcan(cli, root)
    if not supported:
        return f"openlaunch-cli lacks --slcan transport ({why})", None
    return None, cli


# ---------------------------------------------------------------------------
# PTY / emulator helpers
# ---------------------------------------------------------------------------
def _wait_symlinks(
    ecu_pty: Path,
    cli_pty: Path,
    proc: subprocess.Popen[str],
    timeout: float = 5.0,
) -> bool:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            return False
        if ecu_pty.exists() and cli_pty.exists():
            try:
                if os.path.exists(os.path.realpath(ecu_pty)) and os.path.exists(os.path.realpath(cli_pty)):
                    return True
            except OSError:
                pass
        time.sleep(0.05)
    return False


def _serial_read_quiet(ser: Any, max_wait: float = 0.4, quiet: float = 0.08) -> bytes:
    deadline = time.monotonic() + max_wait
    last_data = time.monotonic()
    buf = bytearray()
    while time.monotonic() < deadline:
        try:
            waiting = ser.in_waiting
        except Exception:  # noqa: BLE001
            waiting = 0
        if waiting:
            chunk = ser.read(min(waiting, 4096))
            if chunk:
                buf.extend(chunk)
                last_data = time.monotonic()
        else:
            if buf and time.monotonic() - last_data >= quiet:
                break
            time.sleep(0.01)
    return bytes(buf)


def _wait_emulator(cli_pty: Path, emu: subprocess.Popen[str], td: Path) -> tuple[bool, str]:
    import serial  # precondition verified availability

    deadline = time.monotonic() + EMU_READY_TIMEOUT
    last = "no probe yet"
    while time.monotonic() < deadline:
        if emu.poll() is not None:
            return False, f"emulator exited early rc={emu.returncode}; {_emu_log_tail(td)}"
        try:
            with serial.Serial(str(cli_pty), baudrate=115200, timeout=0.08) as ser:
                ser.reset_input_buffer()
                ser.write(b"V\r")
                text = _serial_read_quiet(ser, 0.35, 0.08).decode("utf-8", errors="replace")
            stripped = text.strip()
            if "V1013" in text or (stripped.startswith("V") and len(stripped) >= 2):
                return True, f"SLCAN V probe -> {stripped!r}"
            last = f"V probe got {text!r}"
        except Exception as exc:  # noqa: BLE001
            last = f"V probe error {exc!r}"
        time.sleep(0.08)
    return False, f"emulator not ready within {EMU_READY_TIMEOUT:.0f}s ({last}); {_emu_log_tail(td)}"


def _log_requests(elm_log: Path) -> set[tuple[str, str]]:
    text = _read_text(elm_log)
    return {(data.upper(), can_id.upper()) for data, can_id in _SLCAN_REQUEST_RE.findall(text)}


def _log_fc_ids(elm_log: Path) -> set[str]:
    return {can_id.upper() for can_id in _SLCAN_FC_RE.findall(_read_text(elm_log))}


# ---------------------------------------------------------------------------
# Live checks (emulator + socat already running)
# ---------------------------------------------------------------------------
# Expected 29-bit request/response vectors for the self-contained loopback:
# functional OBD/UDS request 0x18DB33F1 (or physical 0x18DA10F1) with an
# ISO-TP single frame, answered by ECU 0x10 -> tester 0xF1 (0x18DAF110).
_29BIT_REQUEST_IDS = ("18DB33F1", "18DA10F1")
_29BIT_RESPONSE_ID = "18DAF110"
_29BIT_UDS_REQUEST = [0x03, 0x22, 0xF1, 0x90]
# ISO-TP SF: PCI length 0x06 + 6 payload bytes (62 F1 90 31 32 33) = 7 bytes.
_29BIT_UDS_RESPONSE = [0x06, 0x62, 0xF1, 0x90, 0x31, 0x32, 0x33]
_29BIT_PROBE_REQUEST = [0x02, 0x01, 0x00]
_29BIT_PROBE_RESPONSE = [0x06, 0x41, 0x00, 0xBE, 0x3F, 0xA8, 0x13]


def _slcan_29bit_loopback_check() -> tuple[bool, str]:
    """Run a self-contained 29-bit Lawicel/SLCAN PTY loopback round-trip.

    ELM327-emulator 4.0.0 accepts ``T`` frames but replies with an 11-bit
    ``t`` header, so 29-bit framing is cross-checked against a minimal stdlib
    PTY responder implementing strict ``T<8hex id><dlc><data>`` parsing and an
    extended ``T`` response. The client side uses pyserial like a real adapter.
    """
    import serial

    master_fd = -1
    slave_fd = -1
    stop_evt = threading.Event()
    state_lock = threading.Lock()
    state: dict[str, Any] = {"requests": [], "responses": [], "errors": []}
    responder: threading.Thread | None = None
    try:
        master_fd, slave_fd = pty_mod.openpty()
        port_path = os.ttyname(slave_fd)
        tty.setraw(master_fd)
        tty.setraw(slave_fd)

        def serve() -> None:
            buf = bytearray()

            def write_reply(reply: bytes) -> bool:
                view = memoryview(reply)
                while view:
                    try:
                        written = os.write(master_fd, view)
                    except (BlockingIOError, InterruptedError):
                        select.select([], [master_fd], [], 0.1)
                        continue
                    except OSError as exc:
                        with state_lock:
                            state["errors"].append(repr(exc))
                        return False
                    view = view[written:]
                return True

            while not stop_evt.is_set():
                try:
                    ready, _, _ = select.select([master_fd], [], [], 0.05)
                except (OSError, ValueError):
                    break
                if not ready:
                    continue
                try:
                    chunk = os.read(master_fd, 4096)
                except (BlockingIOError, InterruptedError):
                    continue
                except OSError as exc:
                    with state_lock:
                        state["errors"].append(repr(exc))
                    break
                if not chunk:
                    break
                buf.extend(chunk)
                keep_serving = True
                while keep_serving:
                    sep = next(
                        (i for i, byte in enumerate(buf) if byte in (0x0D, 0x0A)),
                        -1,
                    )
                    if sep < 0:
                        break
                    line = bytes(buf[:sep]).decode("ascii", errors="replace").strip()
                    del buf[: sep + 1]
                    if not line:
                        continue
                    with state_lock:
                        state["requests"].append(line)
                    reply = bytearray()
                    if line == "V":
                        reply.extend(b"V1013\r")
                    elif line in ("C", "O") or re.fullmatch(r"S[0-8]", line):
                        reply.extend(b"\r")
                    elif line.startswith("T"):
                        parsed = _parse_extended_slcan_frame(line)
                        if parsed is not None:
                            can_id, _dlc, data = parsed
                            if can_id in _29BIT_REQUEST_IDS and (
                                data == bytes(_29BIT_UDS_REQUEST)
                                or data == bytes(_29BIT_PROBE_REQUEST)
                            ):
                                resp_data = (
                                    _29BIT_UDS_RESPONSE
                                    if data == bytes(_29BIT_UDS_REQUEST)
                                    else _29BIT_PROBE_RESPONSE
                                )
                                frame = _slcan_frame(True, _29BIT_RESPONSE_ID, resp_data)
                                with state_lock:
                                    state["responses"].append(frame)
                                reply.extend(b"z\r")
                                reply.extend((frame + "\r").encode("ascii"))
                    if reply and not write_reply(bytes(reply)):
                        keep_serving = False
                if len(buf) > 4096:
                    buf.clear()

        responder = threading.Thread(
            target=serve, name="slcan-29bit-loopback", daemon=True
        )
        responder.start()

        request = _slcan_frame(True, "18DB33F1", _29BIT_UDS_REQUEST)
        with serial.Serial(port_path, baudrate=115200, timeout=0.1) as ser:
            ser.reset_input_buffer()
            ser.write((request + "\r").encode("ascii"))
            ser.flush()
            raw = _serial_read_quiet(ser, 1.2, 0.15).decode("utf-8", errors="replace")
        lines = [
            line.strip()
            for line in raw.replace("\r", "\n").split("\n")
            if line.strip()
        ]
        ext_lines = [line for line in lines if line.startswith("T")]
        std_lines = [line for line in lines if line.startswith("t")]
        parsed_resp = _parse_extended_slcan_frame(ext_lines[0]) if ext_lines else None
        resp_ok = (
            len(ext_lines) == 1
            and parsed_resp is not None
            and parsed_resp[0] == _29BIT_RESPONSE_ID
            and parsed_resp[1] == len(_29BIT_UDS_RESPONSE)
            and list(parsed_resp[2]) == _29BIT_UDS_RESPONSE
            and list(parsed_resp[2][:4]) == [0x06, 0x62, 0xF1, 0x90]
        )
        ack = "z" in lines
        deadline = time.monotonic() + 0.5
        reqs: list[str] = []
        while time.monotonic() < deadline:
            with state_lock:
                reqs = list(state["requests"])
            if reqs:
                break
            time.sleep(0.01)
        with state_lock:
            resps = list(state["responses"])
            errors = list(state["errors"])
        request_is_extended = (
            request in reqs
            and request.startswith("T")
            and _parse_extended_slcan_frame(request) is not None
        )
        ok = bool(ack and resp_ok and not std_lines and request_is_extended)
        response_frame = ext_lines[0] if ext_lines else ""
        if ok and parsed_resp is not None:
            detail = (
                f"29-bit SLCAN PTY loopback request={request} "
                f"request_frame=T(29-bit) ack=z response={response_frame} "
                f"response_id={parsed_resp[0]} dlc={parsed_resp[1]} "
                f"sf_len={parsed_resp[2][0]} payload={parsed_resp[2][1:].hex().upper()}"
            )
        else:
            detail = (
                f"29-bit loopback mismatch request={request} "
                f"request_recorded_T={request_is_extended} ack={ack} "
                f"ext_responses={ext_lines} std_responses={std_lines} resp_ok={resp_ok} "
                f"recorded_requests={reqs} responder_responses={resps} "
                f"raw={_one_line(raw, 140)} errors={errors}"
            )
        return ok, detail
    except Exception as exc:  # noqa: BLE001
        return False, f"29-bit SLCAN PTY loopback error {exc!r}"
    finally:
        stop_evt.set()
        if responder is not None:
            responder.join(timeout=2.0)
        for fd in (master_fd, slave_fd):
            if fd >= 0:
                try:
                    os.close(fd)
                except OSError:
                    pass
        if responder is not None and responder.is_alive():
            responder.join(timeout=0.5)


def _live_checks(
    results: list[dict[str, Any]],
    root: Path,
    cli: Path,
    td: Path,
    cli_pty: Path,
    elm_log: Path,
) -> None:
    # 1) 0-DTC default scenario: functional 11-bit OBD Mode 01 PID 00.
    rc, out, err, ms, timed = _run_cli(
        cli,
        root,
        ["obd-raw", "renault", "0100", "--slcan", str(cli_pty)],
        CLI_TIMEOUT,
    )
    data, jerr = _parse_json(out)
    response = data.get("response", "") if isinstance(data, dict) else ""
    norm = _norm_hex(response)
    ok = (
        not timed
        and rc == 0
        and isinstance(data, dict)
        and data.get("command") == "obd-raw"
        and norm.startswith("4100")
    )
    detail = (
        f"response={response} response_id={data.get('response_id') if data else None} "
        f"elapsed={ms:.0f}ms"
        if ok
        else f"{_cli_failure(rc, out, err, ms, timed, CLI_TIMEOUT, td)} {jerr}".strip()
    )
    _record(results, "obd-raw-0100-0dtc", ok, detail)

    # 2) obd-status JSON consistency with the 0-DTC ELM327-emulator scenario.
    rc, out, err, ms, timed = _run_cli(
        cli,
        root,
        ["obd-status", "renault", "--slcan", str(cli_pty)],
        CLI_TIMEOUT,
    )
    data, jerr = _parse_json(out)
    monitors = data.get("monitors") if isinstance(data, dict) else None
    ok = (
        not timed
        and rc == 0
        and isinstance(data, dict)
        and data.get("command") == "obd-status"
        and data.get("mode") == "sim"
        and data.get("mil") is False
        and data.get("dtc_count") == 0
        and isinstance(monitors, list)
        and bool(monitors)
        and isinstance(data.get("readiness_complete"), bool)
    )
    detail = (
        f"mil={data.get('mil')} dtc_count={data.get('dtc_count')} "
        f"ignition={data.get('ignition')} readiness_complete={data.get('readiness_complete')} "
        f"monitors={len(monitors) if isinstance(monitors, list) else 'n/a'} elapsed={ms:.0f}ms"
        if ok
        else f"{_cli_failure(rc, out, err, ms, timed, CLI_TIMEOUT, td)} {jerr}".strip()
    )
    _record(results, "obd-status-0dtc", ok, detail)

    # 3) 11-bit Lawicel wire framing: emulator log must show t-frames to 0x7DF
    #    and the two OBD requests, with no extended T frame before this point.
    log_text = _read_text(elm_log)
    received = _SLCAN_RECEIVED_RE.findall(log_text)
    valid_11 = [f for f in received if _valid_11bit_slcan_frame(f)]
    requests = _log_requests(elm_log)
    has_7df_frame = any(f[1:4].upper() == "7DF" for f in valid_11)
    has_0100 = ("0100", "7DF") in requests
    has_0101 = ("0101", "7DF") in requests
    extended_before = [f for f in received if f.startswith("T")]
    ok = bool(valid_11) and has_7df_frame and has_0100 and has_0101 and not extended_before
    detail = (
        f"11bit_frames={len(valid_11)} to_7DF={has_7df_frame} "
        f"requests_0100={has_0100} requests_0101={has_0101} extended={len(extended_before)}"
        if ok
        else (
            f"11bit_frames={len(valid_11)} to_7DF={has_7df_frame} "
            f"requests_0100={has_0100} requests_0101={has_0101} extended={len(extended_before)} "
            f"| emu: {_emu_log_tail(td)}"
        )
    )
    _record(results, "slcan-11bit-wire-framing", ok, detail)

    # 4a) UDS ReadDataByIdentifier single frame on physical 11-bit 0x7E0.
    rc, out, err, ms, timed = _run_cli(
        cli,
        root,
        ["raw", "renault", "0", "220200", "--slcan", str(cli_pty)],
        CLI_TIMEOUT,
    )
    data, jerr = _parse_json(out)
    response = data.get("response", "") if isinstance(data, dict) else ""
    norm = _norm_hex(response)
    req_log_ok = ("220200", "7E0") in _log_requests(elm_log)
    ok = (
        not timed
        and rc == 0
        and isinstance(data, dict)
        and data.get("command") == "raw"
        and norm == "62020001"
        and req_log_ok
    )
    detail = (
        f"UDS 0x22 SF on 0x7E0 response={response} request_log={req_log_ok} elapsed={ms:.0f}ms"
        if ok
        else (
            f"{_cli_failure(rc, out, err, ms, timed, CLI_TIMEOUT, td)} "
            f"request_log={req_log_ok} response={response!r} {jerr}".strip()
        )
    )
    _record(results, "uds-11bit-single-frame", ok, detail)

    # 4b) UDS ReadDataByLocalId multi-frame response (27 bytes / 4 CAN frames)
    #     requiring tester Flow Control (0x30 0x00 0x00) from the CLI.
    rc, out, err, ms, timed = _run_cli(
        cli,
        root,
        ["raw", "renault", "0", "2101", "--slcan", str(cli_pty)],
        CLI_TIMEOUT,
    )
    data, jerr = _parse_json(out)
    response = data.get("response", "") if isinstance(data, dict) else ""
    norm = _norm_hex(response)
    req_log = _log_requests(elm_log)
    req_log_ok = ("2101", "7E0") in req_log
    fc_ids = _log_fc_ids(elm_log)
    fc_ok = "7E0" in fc_ids
    ok = (
        not timed
        and rc == 0
        and isinstance(data, dict)
        and data.get("command") == "raw"
        and len(norm) == 54
        and norm.startswith("6101")
        and req_log_ok
        and fc_ok
    )
    detail = (
        f"UDS 0x21 MF bytes={len(norm) // 2} response={response} "
        f"flow_control_7E0={fc_ok} elapsed={ms:.0f}ms"
        if ok
        else (
            f"{_cli_failure(rc, out, err, ms, timed, CLI_TIMEOUT, td)} "
            f"bytes={len(norm) // 2} request_log={req_log_ok} flow_control_7E0={fc_ok} "
            f"response={response!r} {jerr}".strip()
        )
    )
    _record(results, "uds-11bit-multiframe", ok, detail)

    # 4c) 29-bit/UDS framing. ELM327-emulator 4.0.0 accepts SLCAN T frames but
    #     has no 29-bit response mapping (replies use the scenario's 11-bit
    #     header), so cross-check the extended Lawicel T wire format against a
    #     self-contained stdlib PTY loopback responder instead of skipping.
    ok_29bit, detail_29bit = _slcan_29bit_loopback_check()
    _record(results, "slcan-29bit-framing", ok_29bit, detail_29bit)

    # 5a) Healthy PTY with no emulator/responder: bounded timeout error.
    master_fd, slave_fd = pty_mod.openpty()
    try:
        silent_path = os.ttyname(slave_fd)
        rc, out, err, ms, timed = _run_cli(
            cli,
            root,
            ["obd-status", "renault", "--slcan", silent_path],
            TIMEOUT_CHECK_LIMIT,
        )
    finally:
        try:
            os.close(slave_fd)
        except OSError:
            pass
        try:
            os.close(master_fd)
        except OSError:
            pass
    combined = f"{out}\n{err}".strip()
    low = combined.lower()
    timeout_error = any(
        token in low
        for token in ("timeout", "timed out", "no response", "would block", "temporarily unavailable")
    )
    no_crash = "panicked at" not in low and rc != 101
    ok = (
        not timed
        and rc is not None
        and rc != 0
        and no_crash
        and timeout_error
        and ms <= 4500.0
    )
    detail = (
        f"rc={rc} elapsed={ms:.0f}ms error={_one_line(combined, 140)}"
        if ok
        else (
            f"{_cli_failure(rc, out, err, ms, timed, TIMEOUT_CHECK_LIMIT)} "
            f"elapsed={ms:.0f}ms timeout_error={timeout_error} no_crash={no_crash}"
        )
    )
    _record(results, "slcan-timeout-silent-pty", ok, detail)

    # 5b) Nonexistent port: fast nonzero exit with a clear error.
    missing = td / "slcan-does-not-exist"
    rc, out, err, ms, timed = _run_cli(
        cli,
        root,
        ["obd-status", "renault", "--slcan", str(missing)],
        TIMEOUT_CHECK_LIMIT,
    )
    combined = f"{out}\n{err}".strip()
    low = combined.lower()
    clear = (
        bool(combined)
        and "error" in low
        and (missing.name.lower() in low or "no such file" in low or "open serial" in low)
        and "unknown command '--slcan'" not in low
    )
    no_crash = "panicked at" not in low and rc != 101
    ok = not timed and rc is not None and rc != 0 and clear and no_crash
    detail = (
        f"rc={rc} elapsed={ms:.0f}ms error={_one_line(combined, 140)}"
        if ok
        else (
            f"{_cli_failure(rc, out, err, ms, timed, TIMEOUT_CHECK_LIMIT)} "
            f"clear_error={clear} no_crash={no_crash}"
        )
    )
    _record(results, "slcan-error-nonexistent-port", ok, detail)


# ---------------------------------------------------------------------------
# Entrypoints
# ---------------------------------------------------------------------------
def run_checks(root: Path = ROOT) -> list[dict[str, Any]]:
    root = Path(root)
    results: list[dict[str, Any]] = []
    reason, cli = _preconditions(root)
    if reason is not None or cli is None:
        _record(results, "slcan-preconditions", None, reason or "prerequisites unavailable")
        return results

    td = Path(tempfile.mkdtemp(prefix="openlaunch_slcan_", dir=TMP_BASE))
    ecu_pty = td / "slcan_ecu"
    cli_pty = td / "slcan_cli"
    socat_log = td / "socat.log"
    elm_log = td / "elm.log"  # ELM327-emulator RotatingFileHandler log in cwd=td
    elm_batch = td / "elm_batch.out"
    elm_stderr = td / "emulator_stderr.log"

    socat: subprocess.Popen[str] | None = None
    emu: subprocess.Popen[str] | None = None
    handles: list[Any] = []
    cleanup_ok = False
    attempted_live = False
    try:
        attempted_live = True
        socat_fh = socat_log.open("w", encoding="utf-8")
        handles.append(socat_fh)
        socat = subprocess.Popen(
            ["socat", f"pty,raw,echo=0,link={ecu_pty}", f"pty,raw,echo=0,link={cli_pty}"],
            stdout=subprocess.DEVNULL,
            stderr=socat_fh,
            text=True,
        )
        if not _wait_symlinks(ecu_pty, cli_pty, socat):
            _record(
                results,
                "slcan-start",
                False,
                f"socat did not create linked PTYs (rc={socat.poll()}); {_emu_log_tail(td)}",
            )
        else:
            elm_stderr_fh = elm_stderr.open("w", encoding="utf-8")
            handles.append(elm_stderr_fh)
            emu = subprocess.Popen(
                [
                    sys.executable,
                    "-m",
                    "elm",
                    "-c",
                    str(ecu_pty),
                    "-s",
                    "car",
                    "-b",
                    str(elm_batch),
                    "-v",
                    "10",
                ],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=elm_stderr_fh,
                text=True,
                cwd=str(td),
            )
            ready, ready_detail = _wait_emulator(cli_pty, emu, td)
            if not ready:
                _record(results, "slcan-start", False, ready_detail)
            else:
                _record(
                    results,
                    "slcan-start",
                    True,
                    f"ELM327-emulator SLCAN on {os.path.realpath(ecu_pty)} via socat pair "
                    f"{cli_pty} -> {os.path.realpath(cli_pty)} (scenario=car 0-DTC; {ready_detail})",
                )
                _live_checks(results, root, cli, td, cli_pty, elm_log)
    except Exception as exc:  # noqa: BLE001
        _record(results, "slcan-suite-error", False, f"{exc!r}; {_emu_log_tail(td)}")
    finally:
        emu_stopped = _stop_proc(emu)
        socat_stopped = _stop_proc(socat)
        for handle in handles:
            try:
                handle.close()
            except Exception:  # noqa: BLE001
                pass
        try:
            shutil.rmtree(td)
        except OSError:
            pass
        removed = not td.exists()
        cleanup_ok = emu_stopped and socat_stopped and removed
        if attempted_live and not cleanup_ok:
            _record(
                results,
                "slcan-cleanup",
                False,
                f"emulator_stopped={emu_stopped} socat_stopped={socat_stopped} temp_removed={removed}",
            )
        elif attempted_live:
            _record(
                results,
                "slcan-cleanup",
                True,
                f"emulator_stopped={emu_stopped} socat_stopped={socat_stopped} temp_removed={removed}",
            )
    return results


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="OpenLaunch WP18 SLCAN cross-test suite (ELM327-emulator -c vs openlaunch-cli --slcan)"
    )
    parser.add_argument("root_pos", nargs="?", default=None, help="repository root (default: this checkout)")
    parser.add_argument("--root", dest="root_opt", default=None, help="repository root override")
    parser.add_argument("--selftest", action="store_true", help="run the suite (default action)")
    parser.add_argument("--json", action="store_true", help="also print a JSON summary")
    args = parser.parse_args(argv)
    del args.selftest
    root = Path(args.root_opt or args.root_pos or ROOT)
    results = run_checks(root)
    for result in results:
        print(f"[{result['status']}] {result['name']} — {result['detail']}")
    passed = sum(1 for r in results if r["status"] == "PASS")
    failed = sum(1 for r in results if r["status"] == "FAIL")
    skipped = sum(1 for r in results if r["status"] == "SKIP")
    if args.json:
        summary = {
            "suite": "SLCAN",
            "status": "pass" if failed == 0 else "fail",
            "passed": passed,
            "failed": failed,
            "skipped": skipped,
            "results": results,
        }
        print(json.dumps(summary, indent=2, sort_keys=True))
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
