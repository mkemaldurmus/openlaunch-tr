#!/usr/bin/env python3
"""Offline bench-verification harness for the WP16 Renault Clio IV X98 EMS3140 slice.

This tool never talks to hardware, never uses the network and never fabricates
a bench PASS.  It verifies *already captured* real-mode session logs
(``<date>_<VIN>.jsonl`` + ``.candump``) and sanitizes captures for bench-only
fixtures.  All captures and reports remain ``bench_only: true`` and
``vehicle_verified: false``: a bench ECU is not a vehicle verification.

Commands:
  status
      Always prints a BLOCKED JSON document and exits 2.  This environment has
      no bench hardware and no verified capture; status never returns PASS.
  check --session-dir DIR --profile renault-clio-iv-x98-ems3140 --adapter LABEL
        [--out reports/bench/record.json]
      Validate a synthetic or real capture pair.  Exit codes:
        0 = PASS   (all checks passed; still vehicle_verified: false)
        1 = FAIL   (forbidden TX, missing/invalid or failed evidence in a capture)
        2 = BLOCKED (no capture pair / no frames / usage error)
  sanitize --session-dir DIR --out DIR [--vin BENCH_VIN]
      Replace VIN/part-number/serial-like metadata and F190/F187 ASCII fields
      with bench constants, normalize timestamps/interface, add bench-only
      flags and write sanitized files + manifest.json.  Raw inputs are not
      modified.  Never claims vehicle verification.
  --selftest / selftest
      Run hardware-free synthetic self-tests (PASS, forbidden 31/2E/14/session
      0x10 0x02 FAIL, empty BLOCKED, sanitize round-trip).  Exit 0 only if all
      self-tests pass.  Synthetic PASS is a harness test, not bench evidence.

Stdlib only.  Deterministic JSON output (sorted keys, no wall-clock time).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Iterable

sys.dont_write_bytecode = True

SCHEMA_VERSION = "openlaunch.bench_check.v1"
STATUS_SCHEMA_VERSION = "openlaunch.bench_status.v1"
SANITIZE_SCHEMA_VERSION = "openlaunch.bench_sanitize.v1"

PROFILE_ID = "renault-clio-iv-x98-ems3140"
PROFILES: dict[str, dict[str, Any]] = {
    PROFILE_ID: {
        "request_id": 0x7E0,
        "response_id": 0x7E8,
        "extended": False,
        "max_data_len": 8,
        "target_dids": {
            0xF190: {
                "name": "VIN",
                "kind": "vin",
                "length": 17,
                "unit": "",
            },
            0xF187: {
                "name": "vehicleManufacturerSparePartNumber",
                "kind": "ascii",
                "length": 10,
                "unit": "",
            },
            0x2001: {
                "name": "Engine coolant temperature",
                "kind": "u16be",
                "length": 2,
                "scale": 0.1,
                "offset": -273.0,
                "min": -40.0,
                "max": 150.0,
                "unit": "C",
            },
            0x2002: {
                "name": "Engine speed",
                "kind": "u16be",
                "length": 2,
                "scale": 0.25,
                "offset": 0.0,
                "min": 0.0,
                "max": 10000.0,
                "unit": "rpm",
            },
            0x2003: {
                "name": "Vehicle speed",
                "kind": "u16be",
                "length": 2,
                "scale": 0.01,
                "offset": 0.0,
                "min": 0.0,
                "max": 300.0,
                "unit": "km/h",
            },
            0x2005: {
                "name": "Battery voltage",
                "kind": "u16be",
                "length": 2,
                "scale": 0.01,
                "offset": 0.0,
                "min": 8.0,
                "max": 16.0,
                "unit": "V",
            },
        },
        "dtc_report_subfunction": 0x02,
    }
}

FORBIDDEN_TX_SIDS: dict[int, str] = {
    0x31: "RoutineControl",
    0x2E: "WriteDataByIdentifier",
    0x14: "ClearDiagnosticInformation",
    0x27: "SecurityAccess",
    0x2F: "InputOutputControlByIdentifier",
    0x11: "ECUReset",
    0x28: "CommunicationControl",
    0x85: "ControlDTCSetting",
}
ALLOWED_SESSION_SUBFUNCTIONS = {0x01, 0x03}

BENCH_VIN = "VF1BENCH000000001"
BENCH_PART_NUMBER = "BENCHPART0"
BENCH_SERIAL = "BENCH-SERIAL-0001"
BENCH_INTERFACE = "bench0"
SELFTEST_ORIGINAL_VIN = "VF1SYNTH000000001"
BENCH_TS_BASE_SEC = 1_700_000_000
BENCH_TS_STEP_MS = 10

VIN_CHARS_RE = re.compile(r"^[A-HJ-NPR-Z0-9]{17}$")
VIN_TEXT_RE = re.compile(r"(?<![A-Za-z0-9])[A-HJ-NPR-Z0-9]{17}(?![A-Za-z0-9])")
VIN_BYTES_RE = re.compile(
    rb"(?<![A-HJ-NPR-Z0-9])[A-HJ-NPR-Z0-9]{17}(?![A-HJ-NPR-Z0-9])"
)
CANDUMP_RE = re.compile(
    r"^\((?P<ts>\d+\.\d+)\)\s+(?P<iface>\S+)\s+(?P<id>[0-9A-Fa-f]+)#(?P<data>[0-9A-Fa-f]*)$"
)
HEX_FIELDS = {"data", "tx", "response", "raw", "raw_data"}
TIMESTAMP_FIELDS = {"ts", "ts_ms"}
INTERFACE_FIELDS = {"iface", "interface", "can_iface", "bus_interface"}


class BenchError(Exception):
    """User-facing sanitize/usage error."""


@dataclass
class Frame:
    index: int
    ts_ms: float | int | None
    direction: str
    can_id: int
    extended: bool
    data: bytes
    source_line: int | None = None
    source_obj: dict[str, Any] | None = None


@dataclass
class CaptureFile:
    path: Path
    frames: list[Frame] = field(default_factory=list)
    events: list[dict[str, Any]] = field(default_factory=list)
    errors: list[str] = field(default_factory=list)


@dataclass
class IsotpMessage:
    direction: str
    can_id: int
    extended: bool
    start_frame_index: int
    end_frame_index: int
    payload: bytes
    payload_map: list[tuple[int, int]]


@dataclass
class ParsedIsotp:
    messages: list[IsotpMessage]
    incomplete: list[IsotpMessage]
    anomalies: list[dict[str, Any]]
    consumed_frame_indices: set[int]


def hex_id(can_id: int, extended: bool = False) -> str:
    if extended or can_id > 0x7FF:
        return f"0x{can_id:08X}"
    return f"0x{can_id:03X}"


def hex_bytes(data: Iterable[int], spaced: bool = True) -> str:
    sep = " " if spaced else ""
    return sep.join(f"{b:02X}" for b in data)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def canonical_json(obj: Any) -> str:
    return json.dumps(obj, indent=2, sort_keys=True, ensure_ascii=False) + "\n"


def atomic_write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_text(text, encoding="utf-8", newline="\n")
    tmp.replace(path)


def valid_vin(raw: str) -> bool:
    return bool(VIN_CHARS_RE.fullmatch(raw))


def parse_hex_payload(raw: Any, *, where: str) -> bytes:
    if not isinstance(raw, str):
        raise ValueError(f"{where}: data must be a hex string")
    compact = "".join(raw.split())
    if not compact:
        raise ValueError(f"{where}: data is empty")
    if len(compact) % 2 != 0:
        raise ValueError(f"{where}: odd-length hex data")
    if not re.fullmatch(r"[0-9A-Fa-f]+", compact):
        raise ValueError(f"{where}: non-hex data")
    return bytes.fromhex(compact)


def parse_can_id(raw: Any, *, where: str) -> int:
    if isinstance(raw, bool):
        raise ValueError(f"{where}: id must be int or hex string")
    if isinstance(raw, int):
        value = raw
    elif isinstance(raw, str):
        text = raw.strip()
        if not text:
            raise ValueError(f"{where}: empty id")
        try:
            value = int(text, 16 if text.lower().startswith("0x") else 10)
        except ValueError as exc:
            raise ValueError(f"{where}: invalid id {raw!r}") from exc
    else:
        raise ValueError(f"{where}: id must be int or hex string")
    if value < 0 or value > 0x1FFFFFFF:
        raise ValueError(f"{where}: id out of CAN range")
    return value


def normalize_valid_vin(vin: str) -> str:
    candidate = vin.strip().upper()
    if not valid_vin(candidate):
        raise BenchError(
            f"invalid bench VIN {vin!r}: expected 17 chars [A-HJ-NPR-Z0-9] (no I/O/Q)"
        )
    return candidate


def locate_capture_pair(session_dir: Path) -> tuple[Path | None, Path | None, list[str]]:
    notes: list[str] = []
    if not session_dir.exists():
        return None, None, [f"session dir does not exist: {session_dir}"]
    if not session_dir.is_dir():
        return None, None, [f"session path is not a directory: {session_dir}"]
    jsonls = sorted(p for p in session_dir.iterdir() if p.is_file() and p.suffix == ".jsonl")
    candumps = sorted(
        p for p in session_dir.iterdir() if p.is_file() and p.suffix == ".candump"
    )
    if len(jsonls) > 1:
        notes.append(
            "multiple .jsonl files in session dir: "
            + ", ".join(p.name for p in jsonls)
        )
    if len(candumps) > 1:
        notes.append(
            "multiple .candump files in session dir: "
            + ", ".join(p.name for p in candumps)
        )
    jsonl = jsonls[0] if len(jsonls) == 1 else None
    candump = candumps[0] if len(candumps) == 1 else None
    if len(jsonls) == 0:
        notes.append("missing .jsonl capture file")
    if len(candumps) == 0:
        notes.append("missing .candump capture file")
    return jsonl, candump, notes


def parse_jsonl_capture(path: Path) -> CaptureFile:
    capture = CaptureFile(path=path)
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as exc:
        capture.errors.append(f"{path.name}: read failed: {exc}")
        return capture
    for lineno, raw_line in enumerate(text.splitlines(), 1):
        if not raw_line.strip():
            continue
        try:
            obj = json.loads(raw_line)
        except json.JSONDecodeError as exc:
            capture.errors.append(f"{path.name}:{lineno}: invalid JSON: {exc.msg}")
            continue
        if not isinstance(obj, dict):
            capture.errors.append(f"{path.name}:{lineno}: JSON line is not an object")
            continue
        if "event" in obj and "data" not in obj:
            capture.events.append({"line": lineno, "obj": obj})
            continue
        where = f"{path.name}:{lineno}"
        try:
            direction = obj.get("dir")
            if not isinstance(direction, str) or direction.lower() not in {"tx", "rx"}:
                raise ValueError("dir must be 'tx' or 'rx'")
            direction = direction.lower()
            can_id = parse_can_id(obj.get("id"), where=where)
            extended = obj.get("extended")
            if not isinstance(extended, bool):
                raise ValueError("extended must be boolean")
            data = parse_hex_payload(obj.get("data"), where=where)
            ts_ms = obj.get("ts_ms")
            if isinstance(ts_ms, bool) or not isinstance(ts_ms, (int, float)):
                raise ValueError("missing numeric ts_ms")
            if not math.isfinite(float(ts_ms)):
                raise ValueError("ts_ms is not finite")
            if len(data) > 64:
                raise ValueError("CAN frame payload exceeds 64 bytes")
            frame = Frame(
                index=len(capture.frames),
                ts_ms=ts_ms,
                direction=direction,
                can_id=can_id,
                extended=extended,
                data=data,
                source_line=lineno,
                source_obj=obj,
            )
            capture.frames.append(frame)
        except ValueError as exc:
            capture.errors.append(f"{where}: {exc}")
    return capture


def parse_candump_capture(path: Path) -> CaptureFile:
    capture = CaptureFile(path=path)
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as exc:
        capture.errors.append(f"{path.name}: read failed: {exc}")
        return capture
    for lineno, raw_line in enumerate(text.splitlines(), 1):
        line = raw_line.strip()
        if not line:
            continue
        where = f"{path.name}:{lineno}"
        match = CANDUMP_RE.fullmatch(line)
        if not match:
            capture.errors.append(f"{where}: invalid candump line (expected '(ts) iface id#data')")
            continue
        id_token = match.group("id")
        data_token = match.group("data")
        if len(id_token) > 8:
            capture.errors.append(f"{where}: CAN id longer than 8 hex digits")
            continue
        if not data_token:
            capture.errors.append(f"{where}: empty CAN payload")
            continue
        if len(data_token) % 2 != 0:
            capture.errors.append(f"{where}: odd-length CAN payload")
            continue
        can_id = int(id_token, 16)
        extended = len(id_token) > 3
        if not extended and can_id > 0x7FF:
            capture.errors.append(f"{where}: standard CAN id out of range")
            continue
        if extended and can_id > 0x1FFFFFFF:
            capture.errors.append(f"{where}: extended CAN id out of range")
            continue
        data = bytes.fromhex(data_token)
        if len(data) > 64:
            capture.errors.append(f"{where}: CAN payload exceeds 64 bytes")
            continue
        try:
            ts_sec = float(match.group("ts"))
        except ValueError:
            capture.errors.append(f"{where}: invalid timestamp")
            continue
        capture.frames.append(
            Frame(
                index=len(capture.frames),
                ts_ms=int(round(ts_sec * 1000.0)),
                direction="",
                can_id=can_id,
                extended=extended,
                data=data,
                source_line=lineno,
                source_obj=None,
            )
        )
    return capture


def _complete_message(state: dict[str, Any]) -> IsotpMessage:
    total = int(state["total"])
    payload = bytes(state["buf"][:total])
    mapping = list(state["mapping"][:total])
    frame_indices = state["frame_indices"]
    return IsotpMessage(
        direction=state["direction"],
        can_id=state["can_id"],
        extended=state["extended"],
        start_frame_index=frame_indices[0],
        end_frame_index=frame_indices[-1],
        payload=payload,
        payload_map=mapping,
    )


def parse_isotp(frames: list[Frame]) -> ParsedIsotp:
    """Reassemble classic CAN / CAN-FD ISO-TP messages and preserve byte maps."""
    messages: list[IsotpMessage] = []
    anomalies: list[dict[str, Any]] = []
    consumed: set[int] = set()
    states: dict[tuple[str, int], dict[str, Any]] = {}

    def note_anomaly(message: str, frame: Frame) -> None:
        anomalies.append(
            {
                "frame_index": frame.index,
                "ts_ms": frame.ts_ms,
                "dir": frame.direction,
                "id": hex_id(frame.can_id, frame.extended),
                "error": message,
            }
        )

    for frame in frames:
        data = frame.data
        if not data:
            note_anomaly("empty CAN frame", frame)
            continue
        pci = data[0] >> 4
        key = (frame.direction, frame.can_id)
        if pci == 0:
            if data[0] == 0x00:
                if len(data) < 2:
                    note_anomaly("truncated CAN-FD single-frame length", frame)
                    continue
                payload_len = data[1]
                payload_start = 2
            else:
                payload_len = data[0] & 0x0F
                payload_start = 1
            if payload_len == 0 or payload_start + payload_len > len(data):
                note_anomaly("invalid or truncated single frame", frame)
                continue
            if key in states:
                note_anomaly("single frame interrupted an unfinished multi-frame message", frame)
                states.pop(key, None)
            payload = data[payload_start : payload_start + payload_len]
            mapping = [(frame.index, payload_start + i) for i in range(payload_len)]
            messages.append(
                IsotpMessage(
                    direction=frame.direction,
                    can_id=frame.can_id,
                    extended=frame.extended,
                    start_frame_index=frame.index,
                    end_frame_index=frame.index,
                    payload=payload,
                    payload_map=mapping,
                )
            )
            consumed.add(frame.index)
        elif pci == 1:
            if len(data) < 2:
                note_anomaly("truncated first frame", frame)
                continue
            if (data[0] & 0x0F) == 0 and data[1] == 0x00:
                if len(data) < 6:
                    note_anomaly("truncated CAN-FD first-frame length", frame)
                    continue
                total = int.from_bytes(data[2:6], "big")
                payload_start = 6
            else:
                total = ((data[0] & 0x0F) << 8) | data[1]
                payload_start = 2
            if total == 0:
                note_anomaly("zero-length multi-frame message", frame)
                continue
            if key in states:
                note_anomaly("first frame arrived before previous multi-frame completed", frame)
                states.pop(key, None)
            available = data[payload_start:]
            take = min(total, len(available))
            state: dict[str, Any] = {
                "direction": frame.direction,
                "can_id": frame.can_id,
                "extended": frame.extended,
                "total": total,
                "buf": bytearray(available[:take]),
                "mapping": [(frame.index, payload_start + i) for i in range(take)],
                "next_seq": 1,
                "frame_indices": [frame.index],
            }
            consumed.add(frame.index)
            if len(state["buf"]) >= total:
                messages.append(_complete_message(state))
            else:
                states[key] = state
        elif pci == 2:
            state = states.get(key)
            if state is None:
                note_anomaly("consecutive frame without an active first frame", frame)
                continue
            seq = data[0] & 0x0F
            if seq != state["next_seq"]:
                note_anomaly(
                    f"consecutive frame sequence mismatch: got {seq}, expected {state['next_seq']}",
                    frame,
                )
                states.pop(key, None)
                continue
            remaining = int(state["total"]) - len(state["buf"])
            take = min(remaining, len(data) - 1)
            if take < 0:
                take = 0
            state["buf"].extend(data[1 : 1 + take])
            state["mapping"].extend(
                (frame.index, 1 + i) for i in range(take)
            )
            state["frame_indices"].append(frame.index)
            state["next_seq"] = (state["next_seq"] + 1) & 0x0F
            consumed.add(frame.index)
            if len(state["buf"]) >= int(state["total"]):
                messages.append(_complete_message(state))
                states.pop(key, None)
        elif pci == 3:
            # Flow Control is transport plumbing, not a UDS message.
            continue
        else:
            note_anomaly(f"unsupported ISO-TP PCI type {pci:#x}", frame)

    incomplete: list[IsotpMessage] = []
    for state in states.values():
        note_anomaly(
            f"incomplete multi-frame message: have {len(state['buf'])} of {state['total']} bytes",
            frames_by_index[state["frame_indices"][-1]],
        )
        incomplete.append(
            IsotpMessage(
                direction=state["direction"],
                can_id=state["can_id"],
                extended=state["extended"],
                start_frame_index=state["frame_indices"][0],
                end_frame_index=state["frame_indices"][-1],
                payload=bytes(state["buf"]),
                payload_map=list(state["mapping"]),
            )
        )
    messages.sort(key=lambda m: m.start_frame_index)
    incomplete.sort(key=lambda m: m.start_frame_index)
    return ParsedIsotp(
        messages=messages,
        incomplete=incomplete,
        anomalies=anomalies,
        consumed_frame_indices=consumed,
    )


def add_check(report: dict[str, Any], check_id: str, status: str, detail: str) -> None:
    report["checks"].append({"id": check_id, "status": status, "detail": detail})


def base_check_report(
    *,
    profile_id: str,
    adapter: str,
    session_dir: Path,
    jsonl_path: Path | None = None,
    candump_path: Path | None = None,
) -> dict[str, Any]:
    profile = PROFILES[profile_id]
    files: dict[str, Any] = {"jsonl": None, "candump": None}
    for key, path in (("jsonl", jsonl_path), ("candump", candump_path)):
        if path is not None and path.is_file():
            files[key] = {
                "path": str(path),
                "sha256": sha256_file(path),
                "bytes": path.stat().st_size,
            }
    return {
        "schema": SCHEMA_VERSION,
        "generated_by": "tools/bench_check.py",
        "status": "BLOCKED",
        "exit_code": 2,
        "reason": "",
        "bench_only": True,
        "vehicle_verified": False,
        "profile": profile_id,
        "profile_expected": {
            "request_id": hex_id(profile["request_id"]),
            "response_id": hex_id(profile["response_id"]),
            "extended": bool(profile["extended"]),
            "max_data_len": int(profile["max_data_len"]),
            "target_dids": {
                f"0x{did:04X}": spec["name"]
                for did, spec in sorted(profile["target_dids"].items())
            },
        },
        "adapter": adapter,
        "adapter_verification": {
            "label_source": "operator-supplied --adapter",
            "verified_from_capture": False,
            "note": "Raw CAN frames cannot prove the physical adapter model; record ATI/STI/STDI output separately.",
        },
        "session_dir": str(session_dir),
        "files": files,
        "frame_counts": {
            "jsonl": 0,
            "candump": 0,
            "tx": 0,
            "rx": 0,
            "jsonl_events": 0,
        },
        "ids": {"tx": [], "rx": [], "unexpected": []},
        "forbidden": [],
        "forbidden_sids": [],
        "forbidden_sessions": [],
        "safety_gate": {"status": "blocked", "forbidden_count": 0},
        "target_evidence": {
            "positive_target_exchanges": 0,
            "positive_dids": [],
            "dtc_reports": [],
            "valid_negative_responses": [],
            "requests": [],
            "routines_transmitted": [],
            "note": "Raw frames can prove absence of forbidden TX (e.g. 0x31), not that a blocked CLI command was invoked; archive the CLI stdout separately.",
        },
        "candump_consistency": {"frames": 0, "consistent": False},
        "checks": [],
    }


def _validate_did_read(
    did: int, data: bytes, profile: dict[str, Any]
) -> tuple[bool, str, dict[str, Any]]:
    spec = profile["target_dids"].get(did)
    if spec is None:
        if len(data) < 1:
            return False, "positive 0x62 response has no DID data bytes", {}
        return True, f"valid generic DID 0x{did:04X} echo with {len(data)} data byte(s)", {
            "did": f"0x{did:04X}",
            "length": len(data),
        }
    kind = spec["kind"]
    if len(data) != int(spec["length"]):
        return (
            False,
            f"DID 0x{did:04X} expected {spec['length']} data byte(s), got {len(data)}",
            {},
        )
    if kind == "vin":
        try:
            text = data.decode("ascii")
        except UnicodeDecodeError:
            return False, f"DID 0x{did:04X} VIN is not ASCII", {}
        if not valid_vin(text):
            return False, f"DID 0x{did:04X} VIN is not 17 valid VIN characters", {}
        return True, f"valid 17-byte VIN response", {"value": text}
    if kind == "ascii":
        stripped = data.rstrip(b"\x00")
        if not stripped or any(b < 0x20 or b > 0x7E for b in stripped):
            return False, f"DID 0x{did:04X} is not printable ASCII", {}
        text = stripped.decode("ascii")
        return True, f"valid {len(data)}-byte ASCII field", {"value": text}
    if kind == "u16be":
        raw = int.from_bytes(data, "big")
        value = raw * float(spec["scale"]) + float(spec["offset"])
        if not (float(spec["min"]) <= value <= float(spec["max"])):
            return (
                False,
                f"DID 0x{did:04X} value {value:.3f} {spec['unit']} outside plausible [{spec['min']}, {spec['max']}] (raw 0x{raw:04X})",
                {"raw": raw, "value": round(value, 3), "unit": spec["unit"]},
            )
        return (
            True,
            f"DID 0x{did:04X} = {value:.3f} {spec['unit']} (plausible)",
            {"raw": raw, "value": round(value, 3), "unit": spec["unit"]},
        )
    return False, f"unknown target spec kind {kind}", {}


def _validate_dtc_report(payload: bytes) -> tuple[bool, str, dict[str, Any]]:
    if len(payload) < 3 or payload[0] != 0x59 or payload[1] != 0x02:
        return False, "expected positive 0x59 0x02 ReportDTCByStatusMask response", {}
    records_len = len(payload) - 3
    if records_len % 4 != 0:
        return (
            False,
            f"DTC record payload length {records_len} is not a multiple of 4 bytes",
            {},
        )
    records: list[dict[str, Any]] = []
    for pos in range(3, len(payload), 4):
        chunk = payload[pos : pos + 4]
        records.append(
            {
                "dtc": chunk[:3].hex().upper(),
                "status": f"0x{chunk[3]:02X}",
            }
        )
    return (
        True,
        f"valid 0x59 0x02 response, statusAvailabilityMask=0x{payload[2]:02X}, {len(records)} DTC record(s)",
        {
            "status_availability_mask": f"0x{payload[2]:02X}",
            "dtc_records": records,
        },
    )


def _evaluate_exchange(
    req: IsotpMessage, resp: IsotpMessage, profile: dict[str, Any]
) -> dict[str, Any]:
    req_payload = req.payload
    resp_payload = resp.payload
    entry: dict[str, Any] = {
        "request_start_frame": req.start_frame_index,
        "response_start_frame": resp.start_frame_index,
        "request_tx_id": hex_id(req.can_id, req.extended),
        "response_rx_id": hex_id(resp.can_id, resp.extended),
        "request": hex_bytes(req_payload, spaced=False),
        "response": hex_bytes(resp_payload, spaced=False),
        "request_sid": f"0x{req_payload[0]:02X}" if req_payload else None,
        "kind": "empty",
        "target": False,
        "outcome": "invalid",
        "valid": False,
        "validation": "",
    }
    if not req_payload:
        entry["validation"] = "empty request payload"
        return entry
    req_sid = req_payload[0]
    target = False
    did: int | None = None
    if req_sid == 0x22:
        if len(req_payload) < 3:
            entry["kind"] = "malformed_read_did"
            entry["validation"] = "0x22 request missing 2-byte DID"
            return entry
        did = int.from_bytes(req_payload[1:3], "big")
        entry["kind"] = "read_did"
        entry["did"] = f"0x{did:04X}"
        target = did in profile["target_dids"]
        entry["target"] = target
    elif req_sid == 0x19:
        if len(req_payload) < 2:
            entry["kind"] = "malformed_read_dtc"
            entry["validation"] = "0x19 request missing subfunction"
            return entry
        entry["kind"] = "read_dtc"
        entry["subfunction"] = f"0x{req_payload[1]:02X}"
        target = req_payload[1] == profile["dtc_report_subfunction"]
        entry["target"] = target
    elif req_sid == 0x10:
        entry["kind"] = "session_control"
        if len(req_payload) >= 2:
            entry["subfunction"] = f"0x{req_payload[1]:02X}"
    elif req_sid == 0x3E:
        entry["kind"] = "tester_present"
    else:
        entry["kind"] = f"service_0x{req_sid:02X}"

    if not resp_payload:
        entry["validation"] = "empty response payload"
        return entry
    if resp_payload[0] == 0x7F:
        entry["outcome"] = "negative"
        if len(resp_payload) < 3:
            entry["validation"] = "truncated UDS negative response (need 0x7F SID NRC)"
            return entry
        resp_sid, nrc = resp_payload[1], resp_payload[2]
        entry["negative_service"] = f"0x{resp_sid:02X}"
        entry["nrc"] = f"0x{nrc:02X}"
        if resp_sid != req_sid:
            entry["validation"] = (
                f"NRC service echo 0x{resp_sid:02X} does not match request SID 0x{req_sid:02X}"
            )
            return entry
        if nrc in (0x00, 0x78):
            entry["validation"] = f"invalid/final NRC 0x{nrc:02X} (0x00 and pending 0x78 are not final)"
            return entry
        entry["outcome"] = "negative_nrc"
        entry["valid"] = True
        entry["validation"] = f"valid UDS NRC 0x{nrc:02X} for service 0x{req_sid:02X}"
        return entry

    expected_sid = (req_sid + 0x40) & 0xFF
    if resp_payload[0] != expected_sid:
        entry["validation"] = (
            f"unexpected response SID 0x{resp_payload[0]:02X} (expected 0x{expected_sid:02X})"
        )
        return entry
    entry["outcome"] = "positive"
    if req_sid == 0x22 and did is not None:
        if len(resp_payload) < 3:
            entry["validation"] = "truncated 0x62 response (need SID + DID echo + data)"
            return entry
        echoed_did = int.from_bytes(resp_payload[1:3], "big")
        if echoed_did != did:
            entry["validation"] = (
                f"DID echo mismatch: requested 0x{did:04X}, got 0x{echoed_did:04X}"
            )
            return entry
        ok, detail, decoded = _validate_did_read(did, resp_payload[3:], profile)
        entry["validation"] = detail
        if decoded:
            entry["decoded"] = decoded
        entry["valid"] = ok
        entry["outcome"] = "positive_read" if ok else "invalid_read"
        return entry
    if req_sid == 0x19 and req_payload[1] == 0x02:
        ok, detail, decoded = _validate_dtc_report(resp_payload)
        entry["validation"] = detail
        if decoded:
            entry["decoded"] = decoded
        entry["valid"] = ok
        entry["outcome"] = "positive_dtc" if ok else "invalid_dtc"
        return entry
    if req_sid == 0x10:
        if len(resp_payload) < 2:
            entry["validation"] = "truncated 0x50 session response"
            return entry
        req_sub = req_payload[1] & 0x7F if len(req_payload) >= 2 else None
        if req_sub is not None and (resp_payload[1] & 0x7F) != req_sub:
            entry["validation"] = (
                f"session echo mismatch: requested 0x{req_sub:02X}, got 0x{resp_payload[1]:02X}"
            )
            return entry
        entry["valid"] = True
        entry["validation"] = "valid positive session response"
        return entry
    if req_sid == 0x3E:
        entry["valid"] = len(resp_payload) >= 1
        entry["validation"] = "valid positive TesterPresent response"
        return entry
    entry["valid"] = len(resp_payload) >= 1
    entry["validation"] = "valid positive read-class response SID"
    return entry


def _scan_forbidden_tx(
    frames: list[Frame],
    parsed_isotp: ParsedIsotp,
    profile: dict[str, Any],
) -> tuple[list[dict[str, Any]], list[str], list[dict[str, Any]]]:
    forbidden: list[dict[str, Any]] = []
    tx_messages = [m for m in parsed_isotp.messages if m.direction == "tx"]
    consumed = parsed_isotp.consumed_frame_indices

    for msg in tx_messages:
        if not msg.payload:
            continue
        sid = msg.payload[0]
        if sid in FORBIDDEN_TX_SIDS:
            forbidden.append(
                {
                    "kind": "forbidden_sid",
                    "sid": f"0x{sid:02X}",
                    "service": FORBIDDEN_TX_SIDS[sid],
                    "frame_index": msg.start_frame_index,
                    "direction": "tx",
                    "id": hex_id(msg.can_id, msg.extended),
                    "payload": hex_bytes(msg.payload, spaced=True),
                    "reason": f"{FORBIDDEN_TX_SIDS[sid]} (0x{sid:02X}) is forbidden on the real bench bus",
                }
            )
        elif sid == 0x10 and len(msg.payload) >= 2:
            sub = msg.payload[1] & 0x7F
            if sub not in ALLOWED_SESSION_SUBFUNCTIONS:
                forbidden.append(
                    {
                        "kind": "forbidden_session",
                        "sid": "0x10",
                        "subfunction": f"0x{sub:02X}",
                        "service": "DiagnosticSessionControl",
                        "frame_index": msg.start_frame_index,
                        "direction": "tx",
                        "id": hex_id(msg.can_id, msg.extended),
                        "payload": hex_bytes(msg.payload, spaced=True),
                        "reason": "only 0x10 0x01 (default) and 0x10 0x03 (extended) reading sessions are allowed; 0x10 0x02 programming is always blocked",
                    }
                )

    # Raw/unframed fallback: catches captures that recorded a bare UDS payload
    # (or malformed ISO-TP) instead of the normal SF/FF/CF encoding.  Frames
    # already consumed by a parsed ISO-TP message are not reclassified.
    tx_frames = [f for f in frames if f.direction == "tx"]
    for frame in tx_frames:
        if frame.index in consumed or not frame.data:
            continue
        first = frame.data[0]
        if first in FORBIDDEN_TX_SIDS:
            if (
                first == 0x31
                and len(frame.data) == 3
                and frame.data[1] == 0x00
                and frame.data[2] == 0x00
            ):
                continue  # plausible ISO-TP FC WAIT plumbing frame
            forbidden.append(
                {
                    "kind": "forbidden_sid_raw",
                    "sid": f"0x{first:02X}",
                    "service": FORBIDDEN_TX_SIDS[first],
                    "frame_index": frame.index,
                    "direction": "tx",
                    "id": hex_id(frame.can_id, frame.extended),
                    "payload": hex_bytes(frame.data, spaced=True),
                    "reason": "raw/unframed TX payload starts with a forbidden UDS SID",
                }
            )
        elif (
            first == 0x10
            and len(frame.data) >= 2
            and (frame.data[1] & 0x7F) not in ALLOWED_SESSION_SUBFUNCTIONS
        ):
            forbidden.append(
                {
                    "kind": "forbidden_session_raw",
                    "sid": "0x10",
                    "subfunction": f"0x{frame.data[1] & 0x7F:02X}",
                    "service": "DiagnosticSessionControl",
                    "frame_index": frame.index,
                    "direction": "tx",
                    "id": hex_id(frame.can_id, frame.extended),
                    "payload": hex_bytes(frame.data, spaced=True),
                    "reason": "raw/unframed TX session request outside allowed 0x01/0x03",
                }
            )

    forbidden.sort(key=lambda item: (item["frame_index"], item["kind"], item["sid"]))
    forbidden_sids = sorted({item["sid"] for item in forbidden if item["kind"].startswith("forbidden_sid")})
    forbidden_sessions = [
        item for item in forbidden if item["kind"].startswith("forbidden_session")
    ]
    return forbidden, forbidden_sids, forbidden_sessions


def check_session(
    *,
    session_dir: Path,
    profile_id: str,
    adapter: str,
) -> tuple[dict[str, Any], int]:
    if profile_id not in PROFILES:
        raise BenchError(f"unknown profile {profile_id!r}")
    label = adapter.strip()
    if not label:
        raise BenchError("--adapter must be a non-empty label")
    profile = PROFILES[profile_id]
    jsonl_path, candump_path, locate_notes = locate_capture_pair(session_dir)
    report = base_check_report(
        profile_id=profile_id,
        adapter=label,
        session_dir=session_dir,
        jsonl_path=jsonl_path,
        candump_path=candump_path,
    )

    if jsonl_path is None or candump_path is None:
        detail = "; ".join(locate_notes) or "missing .jsonl/.candump capture pair"
        report["status"] = "BLOCKED"
        report["exit_code"] = 2
        report["reason"] = f"capture blocked: {detail}"
        add_check(report, "capture_pair_present", "blocked", detail)
        return report, 2

    jsonl = parse_jsonl_capture(jsonl_path)
    candump = parse_candump_capture(candump_path)
    report["files"]["jsonl"] = {
        "path": str(jsonl_path),
        "sha256": sha256_file(jsonl_path),
        "bytes": jsonl_path.stat().st_size,
    }
    report["files"]["candump"] = {
        "path": str(candump_path),
        "sha256": sha256_file(candump_path),
        "bytes": candump_path.stat().st_size,
    }
    report["frame_counts"]["jsonl"] = len(jsonl.frames)
    report["frame_counts"]["candump"] = len(candump.frames)
    report["frame_counts"]["tx"] = sum(1 for f in jsonl.frames if f.direction == "tx")
    report["frame_counts"]["rx"] = sum(1 for f in jsonl.frames if f.direction == "rx")
    report["frame_counts"]["jsonl_events"] = len(jsonl.events)

    parse_errors = jsonl.errors + candump.errors
    if parse_errors:
        report["status"] = "FAIL"
        report["exit_code"] = 1
        report["reason"] = f"capture parse failed: {parse_errors[0]}"
        add_check(
            report,
            "capture_parse",
            "fail",
            f"{len(parse_errors)} parse error(s); first: {parse_errors[0]}",
        )
        report["parse_errors"] = parse_errors[:20]
        return report, 1
    add_check(
        report,
        "capture_parse",
        "pass",
        f"parsed {len(jsonl.frames)} JSONL frame(s), {len(jsonl.events)} event(s), {len(candump.frames)} candump frame(s)",
    )

    if len(jsonl.frames) == 0 or len(candump.frames) == 0:
        report["status"] = "BLOCKED"
        report["exit_code"] = 2
        report["reason"] = (
            "capture blocked: no CAN frames present in capture pair "
            f"(jsonl={len(jsonl.frames)}, candump={len(candump.frames)})"
        )
        add_check(
            report,
            "capture_frames_present",
            "blocked",
            f"no frames: jsonl={len(jsonl.frames)}, candump={len(candump.frames)}",
        )
        return report, 2

    pair_ok = len(jsonl.frames) == len(candump.frames) and all(
        j.can_id == c.can_id
        and j.extended == c.extended
        and j.data == c.data
        for j, c in zip(jsonl.frames, candump.frames)
    )
    report["candump_consistency"] = {
        "frames": len(candump.frames),
        "consistent": pair_ok,
    }
    if pair_ok:
        add_check(
            report,
            "capture_pair_consistent",
            "pass",
            "JSONL and candump contain the same ordered (id, extended, data) frames",
        )
    else:
        mismatch = None
        for idx, (j, c) in enumerate(zip(jsonl.frames, candump.frames)):
            if (j.can_id, j.extended, j.data) != (c.can_id, c.extended, c.data):
                mismatch = f"first mismatch at frame {idx}"
                break
        if mismatch is None:
            mismatch = f"frame count differs: jsonl={len(jsonl.frames)} candump={len(candump.frames)}"
        add_check(report, "capture_pair_consistent", "fail", mismatch)

    tx_frames = [f for f in jsonl.frames if f.direction == "tx"]
    rx_frames = [f for f in jsonl.frames if f.direction == "rx"]
    report["ids"]["tx"] = sorted({hex_id(f.can_id, f.extended) for f in tx_frames})
    report["ids"]["rx"] = sorted({hex_id(f.can_id, f.extended) for f in rx_frames})
    expected_tx_id = int(profile["request_id"])
    expected_rx_id = int(profile["response_id"])
    allowed_ids = {expected_tx_id, expected_rx_id}
    unexpected: list[dict[str, Any]] = []
    shape_errors: list[str] = []
    for frame in jsonl.frames:
        if frame.can_id not in allowed_ids or bool(frame.extended) != bool(profile["extended"]):
            unexpected.append(
                {
                    "frame_index": frame.index,
                    "dir": frame.direction,
                    "id": hex_id(frame.can_id, frame.extended),
                    "extended": frame.extended,
                }
            )
        if len(frame.data) > int(profile["max_data_len"]):
            shape_errors.append(
                f"frame {frame.index}: data length {len(frame.data)} exceeds classic CAN {profile['max_data_len']}"
            )
    wrong_direction = [
        f"frame {f.index}: {f.direction} on {hex_id(f.can_id, f.extended)}"
        for f in jsonl.frames
        if (f.direction == "tx" and f.can_id != expected_tx_id)
        or (f.direction == "rx" and f.can_id != expected_rx_id)
    ]
    report["ids"]["unexpected"] = sorted({item["id"] for item in unexpected})
    if unexpected or wrong_direction or shape_errors:
        details = []
        if unexpected:
            details.append(f"unexpected IDs/flags: {report['ids']['unexpected']}")
        if wrong_direction:
            details.append(f"wrong direction/ID: {wrong_direction[0]}")
        if shape_errors:
            details.append(shape_errors[0])
        add_check(report, "profile_ids_and_shape", "fail", "; ".join(details))
    else:
        add_check(
            report,
            "profile_ids_and_shape",
            "pass",
            f"all frames classic CAN; TX={hex_id(expected_tx_id)} RX={hex_id(expected_rx_id)}",
        )

    if tx_frames and rx_frames:
        add_check(
            report,
            "tx_rx_present",
            "pass",
            f"{len(tx_frames)} TX frame(s), {len(rx_frames)} RX frame(s)",
        )
    else:
        add_check(
            report,
            "tx_rx_present",
            "fail",
            f"need at least one TX and one RX frame; got tx={len(tx_frames)}, rx={len(rx_frames)}",
        )

    parsed = parse_isotp(jsonl.frames)
    if parsed.anomalies:
        add_check(
            report,
            "isotp_framing",
            "fail",
            f"{len(parsed.anomalies)} ISO-TP anomaly(ies); first: frame {parsed.anomalies[0]['frame_index']} {parsed.anomalies[0]['error']}",
        )
        report["isotp_anomalies"] = parsed.anomalies[:20]
    else:
        add_check(
            report,
            "isotp_framing",
            "pass",
            f"reassembled {len(parsed.messages)} ISO-TP message(s), no framing anomalies",
        )

    forbidden, forbidden_sids, forbidden_sessions = _scan_forbidden_tx(
        jsonl.frames, parsed, profile
    )
    report["forbidden"] = forbidden
    report["forbidden_sids"] = forbidden_sids
    report["forbidden_sessions"] = forbidden_sessions
    routine_tx_seen = any(
        item["kind"].startswith("forbidden_sid") and item["sid"] == "0x31"
        for item in forbidden
    )
    session_02_tx_seen = any(
        item["kind"].startswith("forbidden_session")
        and item["sid"] == "0x10"
        and item.get("subfunction") == "0x02"
        for item in forbidden
    )
    report["safety_gate"] = {
        "status": "fail" if forbidden else "pass",
        "forbidden_count": len(forbidden),
        "forbidden_sids": forbidden_sids,
        "tx_0x31_observed": routine_tx_seen,
        "tx_0x10_0x02_observed": session_02_tx_seen,
        "routine_gate": {
            "expected": "BLOCKED_BY_SAFETY_MODE",
            "capture_observation": (
                "forbidden_tx_0x31_present" if routine_tx_seen else "no_tx_0x31"
            ),
            "note": (
                "Raw CAN proves no 0x31 left the tester; archive the CLI negative "
                "function-file stdout showing Blocked separately to prove the command was invoked."
            ),
        },
    }
    if forbidden:
        first = forbidden[0]
        detail = (
            f"{len(forbidden)} forbidden TX item(s); first={first['kind']} "
            f"{first['sid']} at frame {first['frame_index']}"
        )
        if first.get("subfunction"):
            detail += f" sub={first['subfunction']}"
        add_check(report, "safety_gate", "fail", detail)
    else:
        add_check(
            report,
            "safety_gate",
            "pass",
            "no forbidden TX UDS SID (31/2E/14/27/2F/11/28/85) and no blocked session 0x10 0x02",
        )

    tx_messages = [m for m in parsed.messages if m.direction == "tx"]
    rx_messages = [m for m in parsed.messages if m.direction == "rx"]
    paired = min(len(tx_messages), len(rx_messages))
    exchanges: list[dict[str, Any]] = []
    positive_targets = 0
    target_dids: set[str] = set()
    dtc_reports: list[dict[str, Any]] = []
    valid_negatives: list[dict[str, Any]] = []
    invalid_exchanges: list[dict[str, Any]] = []
    requests_summary: list[dict[str, Any]] = []
    for idx in range(paired):
        entry = _evaluate_exchange(tx_messages[idx], rx_messages[idx], profile)
        entry["index"] = idx
        exchanges.append(entry)
        requests_summary.append(
            {
                "index": idx,
                "kind": entry["kind"],
                "request_sid": entry["request_sid"],
                "did": entry.get("did"),
                "subfunction": entry.get("subfunction"),
                "outcome": entry["outcome"],
                "valid": entry["valid"],
            }
        )
        if entry.get("outcome") == "negative_nrc":
            valid_negatives.append(
                {
                    "index": idx,
                    "request_sid": entry["request_sid"],
                    "nrc": entry["nrc"],
                    "did": entry.get("did"),
                }
            )
        if not entry["valid"]:
            invalid_exchanges.append(entry)
        if entry.get("target") and entry.get("outcome") in {"positive_read", "positive_dtc"} and entry["valid"]:
            positive_targets += 1
            if entry.get("did"):
                target_dids.add(entry["did"])
            if entry.get("outcome") == "positive_dtc":
                dtc_reports.append(
                    {
                        "index": idx,
                        "decoded": entry.get("decoded", {}),
                    }
                )
        if entry["request_sid"] == "0x31":
            report["target_evidence"]["routines_transmitted"].append(idx)

    report["exchanges"] = exchanges
    report["target_evidence"].update(
        {
            "positive_target_exchanges": positive_targets,
            "positive_dids": sorted(target_dids),
            "dtc_reports": dtc_reports,
            "valid_negative_responses": valid_negatives,
            "requests": requests_summary,
        }
    )

    if paired > 0 and len(tx_messages) == len(rx_messages):
        add_check(
            report,
            "exchange_pairing",
            "pass",
            f"{paired} request/response ISO-TP exchange(s) paired in order",
        )
    else:
        add_check(
            report,
            "exchange_pairing",
            "fail",
            f"TX/RX UDS message count mismatch or empty: tx={len(tx_messages)}, rx={len(rx_messages)}",
        )

    if invalid_exchanges:
        first = invalid_exchanges[0]
        add_check(
            report,
            "response_validation",
            "fail",
            f"{len(invalid_exchanges)} invalid exchange(s); first index {first['index']}: {first['validation']}",
        )
    elif paired > 0:
        add_check(
            report,
            "response_validation",
            "pass",
            f"all {paired} response(s) have valid DID echo/length, plausible live values, valid DTC layout or valid NRC",
        )
    else:
        add_check(
            report,
            "response_validation",
            "fail",
            "no ISO-TP request/response pairs to validate",
        )

    if positive_targets > 0:
        add_check(
            report,
            "target_evidence",
            "pass",
            f"{positive_targets} valid positive target exchange(s); DIDs={sorted(target_dids)}, DTC reports={len(dtc_reports)}",
        )
    else:
        add_check(
            report,
            "target_evidence",
            "fail",
            "no valid positive target read response (22 F190/F187/2001/2002/2003/2005 or 19 02 ReportDTC)",
        )

    required_checks = {
        "capture_parse",
        "capture_pair_consistent",
        "profile_ids_and_shape",
        "tx_rx_present",
        "isotp_framing",
        "safety_gate",
        "exchange_pairing",
        "response_validation",
        "target_evidence",
    }
    failed = [
        c for c in report["checks"] if c["id"] in required_checks and c["status"] != "pass"
    ]
    if forbidden or failed:
        report["status"] = "FAIL"
        report["exit_code"] = 1
        if forbidden:
            report["reason"] = (
                "FAIL: forbidden TX detected ("
                + ", ".join(item["sid"] for item in forbidden)
                + f"), {len(forbidden)} item(s)"
            )
        else:
            report["reason"] = f"FAIL: {len(failed)} required check(s) failed; first: {failed[0]['id']} - {failed[0]['detail']}"
        return report, 1

    report["status"] = "PASS"
    report["exit_code"] = 0
    report["reason"] = (
        "synthetic/bench capture passed harness checks; bench_only=true and vehicle_verified=false"
    )
    return report, 0


# ---------------------------------------------------------------------------
# Sanitization
# ---------------------------------------------------------------------------


def _replace_vin_in_text(text: str, bench_vin: str) -> tuple[str, int]:
    count = 0

    def repl(match: re.Match[str]) -> str:
        nonlocal count
        if match.group(0) != bench_vin:
            count += 1
        return bench_vin

    return VIN_TEXT_RE.sub(repl, text), count


def _replace_vin_in_bytes(data: bytes, bench_vin: str) -> tuple[bytes, int]:
    target = bench_vin.encode("ascii")
    count = 0
    out = bytearray(data)
    for match in list(VIN_BYTES_RE.finditer(data)):
        if match.group(0) != target:
            start, end = match.span()
            out[start:end] = target
            count += 1
    return bytes(out), count


def _sanitize_metadata(value: Any, bench_vin: str, counters: dict[str, int]) -> Any:
    if isinstance(value, dict):
        out: dict[str, Any] = {}
        for key, item in value.items():
            lower = key.lower()
            normalized = re.sub(r"[^a-z0-9]+", "", lower)
            if "partnumber" in normalized or "sparepart" in normalized:
                out[key] = BENCH_PART_NUMBER
                if item != BENCH_PART_NUMBER:
                    counters["part_number"] += 1
                continue
            if "serial" in normalized:
                out[key] = BENCH_SERIAL
                if item != BENCH_SERIAL:
                    counters["serial"] += 1
                continue
            if normalized == "vin" or normalized.endswith("vin"):
                out[key] = bench_vin
                if item != bench_vin:
                    counters["vin"] += 1
                continue
            if lower in INTERFACE_FIELDS:
                out[key] = BENCH_INTERFACE
                if item != BENCH_INTERFACE:
                    counters["interface"] += 1
                continue
            if lower in HEX_FIELDS and isinstance(item, str):
                out[key] = item
                continue
            if lower in TIMESTAMP_FIELDS:
                out[key] = item
                continue
            out[key] = _sanitize_metadata(item, bench_vin, counters)
        return out
    if isinstance(value, list):
        return [_sanitize_metadata(v, bench_vin, counters) for v in value]
    if isinstance(value, str):
        new_text, count = _replace_vin_in_text(value, bench_vin)
        counters["vin"] += count
        return new_text
    return value


def _bench_timestamp(frame_index: int) -> tuple[int, str]:
    total_ms = frame_index * BENCH_TS_STEP_MS
    sec = BENCH_TS_BASE_SEC + total_ms // 1000
    micro = (total_ms % 1000) * 1000
    return (
        BENCH_TS_BASE_SEC * 1000 + total_ms,
        f"{sec}.{micro:06d}",
    )


def _sanitize_payload_messages(
    frames: list[Frame],
    parsed: ParsedIsotp,
    bench_vin: str,
    counters: dict[str, int],
) -> None:
    """Sanitize reassembled UDS payloads in place across their frame bytes."""
    bench_bytes = bench_vin.encode("ascii")
    part_bytes = BENCH_PART_NUMBER.encode("ascii")
    mutations: dict[int, dict[int, int]] = {}

    def set_payload_byte(pos: int, value: int) -> None:
        frame_index, data_offset = payload_map[pos]
        mutations.setdefault(frame_index, {})[data_offset] = value

    for msg in parsed.messages + parsed.incomplete:
        payload = bytearray(msg.payload)
        payload_map = msg.payload_map
        if not payload or not payload_map:
            continue
        original = bytes(payload)
        sid = payload[0]
        if sid == 0x62 and len(payload) >= 3:
            did = int.from_bytes(payload[1:3], "big")
            if did == 0xF190 and len(payload) >= 3 + 17:
                # ddt4all/ISO-TP VIN field is 17 ASCII bytes after 62 F1 90.
                if bytes(payload[3:20]) != bench_bytes:
                    payload[3:20] = bench_bytes
                    counters["vin"] += 1
            elif did == 0xF187 and len(payload) > 3:
                width = len(payload) - 3
                replacement = (part_bytes * ((width // len(part_bytes)) + 1))[:width]
                if bytes(payload[3:]) != replacement:
                    payload[3:] = replacement
                    counters["part_number"] += 1
        # Generic VIN-looking ASCII run anywhere inside the UDS payload.
        new_payload, vin_count = _replace_vin_in_bytes(bytes(payload), bench_vin)
        if vin_count:
            payload[:] = new_payload
            counters["vin"] += vin_count
        if bytes(payload) != original:
            for pos in range(len(payload)):
                if payload[pos] != original[pos]:
                    set_payload_byte(pos, payload[pos])

    for frame in frames:
        changes = mutations.get(frame.index)
        if not changes:
            continue
        data = bytearray(frame.data)
        for offset, value in changes.items():
            if 0 <= offset < len(data):
                data[offset] = value
        frame.data = bytes(data)


def _sanitize_frames(
    frames: list[Frame],
    *,
    bench_vin: str,
    counters: dict[str, int],
    check_raw_fallback: bool = True,
) -> None:
    parsed = parse_isotp(frames)
    _sanitize_payload_messages(frames, parsed, bench_vin, counters)
    if not check_raw_fallback:
        return
    consumed = parsed.consumed_frame_indices
    for frame in frames:
        if frame.index in consumed:
            continue
        new_data, count = _replace_vin_in_bytes(frame.data, bench_vin)
        if count:
            frame.data = new_data
            counters["vin"] += count


def _sanitize_jsonl_document(
    capture: CaptureFile, bench_vin: str, counters: dict[str, int]
) -> str:
    frame_by_line = {f.source_line: f for f in capture.frames if f.source_line is not None}
    event_by_line = {int(e["line"]): e["obj"] for e in capture.events}
    original_lines = capture.path.read_text(encoding="utf-8").splitlines()
    out_lines: list[str] = []
    frame_counter = 0
    event_counter = 0
    for lineno, raw_line in enumerate(original_lines, 1):
        if not raw_line.strip():
            continue
        if lineno in frame_by_line:
            frame = frame_by_line[lineno]
            obj = _sanitize_metadata(
                dict(frame.source_obj or {}), bench_vin, counters
            )
            ts_ms, ts_text = _bench_timestamp(frame_counter)
            frame_counter += 1
            obj["ts_ms"] = ts_ms
            obj["ts"] = ts_text
            obj["data"] = hex_bytes(frame.data, spaced=True)
            obj["bench_only"] = True
            obj["vehicle_verified"] = False
            counters["timestamps"] += 1
        elif lineno in event_by_line:
            obj = _sanitize_metadata(
                dict(event_by_line[lineno]), bench_vin, counters
            )
            # Keep error events ordered without preserving the real wall clock.
            synthetic_index = max(frame_counter - 1, 0) + event_counter + 1
            ts_ms, ts_text = _bench_timestamp(synthetic_index)
            if "ts_ms" in obj:
                obj["ts_ms"] = ts_ms
            if "ts" in obj:
                obj["ts"] = ts_text
            obj["bench_only"] = True
            obj["vehicle_verified"] = False
            event_counter += 1
            counters["timestamps"] += 1
        else:
            continue
        out_lines.append(
            json.dumps(obj, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
        )
    return "\n".join(out_lines) + ("\n" if out_lines else "")


def _sanitize_candump_document(capture: CaptureFile, counters: dict[str, int]) -> str:
    lines: list[str] = []
    for frame in capture.frames:
        _, ts_text = _bench_timestamp(frame.index)
        id_token = (
            f"{frame.can_id:08X}" if frame.extended else f"{frame.can_id:03X}"
        )
        lines.append(
            f"({ts_text}) {BENCH_INTERFACE} {id_token}#{hex_bytes(frame.data, spaced=False)}"
        )
        counters["timestamps"] += 1
        counters["interface"] += 1
    return "\n".join(lines) + ("\n" if lines else "")


def sanitize_session(
    *,
    session_dir: Path,
    out_dir: Path,
    bench_vin: str = BENCH_VIN,
) -> dict[str, Any]:
    bench_vin = normalize_valid_vin(bench_vin)
    jsonl_path, candump_path, notes = locate_capture_pair(session_dir)
    if jsonl_path is None or candump_path is None:
        raise BenchError("cannot sanitize: " + ("; ".join(notes) or "missing capture pair"))
    try:
        resolved_in = session_dir.resolve()
        resolved_out = out_dir.resolve()
    except OSError as exc:
        raise BenchError(f"cannot resolve paths: {exc}") from exc
    if resolved_in == resolved_out:
        raise BenchError("--out must differ from --session-dir (never overwrite raw captures)")

    jsonl = parse_jsonl_capture(jsonl_path)
    candump = parse_candump_capture(candump_path)
    errors = jsonl.errors + candump.errors
    if errors:
        raise BenchError(f"cannot sanitize malformed capture: {errors[0]}")
    if not jsonl.frames and not candump.frames:
        raise BenchError("cannot sanitize: capture contains no frames")

    raw_jsonl_sha = sha256_file(jsonl_path)
    raw_candump_sha = sha256_file(candump_path)
    raw_jsonl_bytes = jsonl_path.stat().st_size
    raw_candump_bytes = candump_path.stat().st_size

    counters: dict[str, int] = {
        "vin": 0,
        "part_number": 0,
        "serial": 0,
        "interface": 0,
        "timestamps": 0,
    }
    _sanitize_frames(jsonl.frames, bench_vin=bench_vin, counters=counters)
    _sanitize_frames(candump.frames, bench_vin=bench_vin, counters=counters)
    jsonl_text = _sanitize_jsonl_document(jsonl, bench_vin, counters)
    candump_text = _sanitize_candump_document(candump, counters)

    out_jsonl_name = f"bench_{bench_vin}.jsonl"
    out_candump_name = f"bench_{bench_vin}.candump"
    out_jsonl_path = out_dir / out_jsonl_name
    out_candump_path = out_dir / out_candump_name
    manifest_path = out_dir / "manifest.json"
    out_jsonl_bytes = jsonl_text.encode("utf-8")
    out_candump_bytes = candump_text.encode("utf-8")

    out_dir.mkdir(parents=True, exist_ok=True)
    out_jsonl_path.write_bytes(out_jsonl_bytes)
    out_candump_path.write_bytes(out_candump_bytes)

    manifest: dict[str, Any] = {
        "schema": SANITIZE_SCHEMA_VERSION,
        "generated_by": "tools/bench_check.py sanitize",
        "bench_only": True,
        "vehicle_verified": False,
        "bench_constants": {
            "vin": bench_vin,
            "part_number": BENCH_PART_NUMBER,
            "serial": BENCH_SERIAL,
            "interface": BENCH_INTERFACE,
            "timestamp_base_sec": BENCH_TS_BASE_SEC,
            "timestamp_step_ms": BENCH_TS_STEP_MS,
        },
        "sources": [
            {
                "role": "jsonl",
                "sha256": raw_jsonl_sha,
                "bytes": raw_jsonl_bytes,
                "frames": len(jsonl.frames),
                "events": len(jsonl.events),
                "filename": "<redacted raw capture name>",
            },
            {
                "role": "candump",
                "sha256": raw_candump_sha,
                "bytes": raw_candump_bytes,
                "frames": len(candump.frames),
                "events": 0,
                "filename": "<redacted raw capture name>",
            },
        ],
        "outputs": [
            {
                "role": "jsonl",
                "path": out_jsonl_name,
                "sha256": sha256_bytes(out_jsonl_bytes),
                "bytes": len(out_jsonl_bytes),
            },
            {
                "role": "candump",
                "path": out_candump_name,
                "sha256": sha256_bytes(out_candump_bytes),
                "bytes": len(out_candump_bytes),
            },
        ],
        "replacements": counters,
        "notes": [
            "Sanitized bench fixture only; bench_only=true and vehicle_verified=false.",
            "Raw capture files remain untouched and must stay gitignored under sessions/.",
            "Original source filenames/paths are redacted to avoid leaking VIN/serials.",
            "VIN and part-number fields were normalized to bench constants; diagnostic frames were kept.",
        ],
    }
    atomic_write_text(manifest_path, canonical_json(manifest))
    return manifest


# ---------------------------------------------------------------------------
# Selftest and CLI
# ---------------------------------------------------------------------------


def status_report() -> dict[str, Any]:
    return {
        "schema": STATUS_SCHEMA_VERSION,
        "status": "blocked",
        "reason": "no bench hardware or verified capture in this environment",
        "vehicle_verified": False,
        "bench_only": True,
        "hardware_present": False,
        "profile": PROFILE_ID,
        "real_bench_execution": "BLOCKED",
        "next_step": (
            "Connect the 12V bench ECU setup, capture in RealReadOnly, archive the raw session, "
            "then run tools/bench_check.py check; status never returns PASS."
        ),
    }


def _isotp_encode(payload: bytes) -> list[bytes]:
    if not payload:
        raise ValueError("empty payload")
    if len(payload) <= 7:
        return [bytes([len(payload)]) + payload]
    if len(payload) > 0xFFF:
        raise ValueError("selftest payload too large")
    frames: list[bytes] = []
    total = len(payload)
    frames.append(
        bytes([0x10 | ((total >> 8) & 0x0F), total & 0xFF]) + payload[:6]
    )
    seq = 1
    for pos in range(6, len(payload), 7):
        frames.append(bytes([0x20 | (seq & 0x0F)]) + payload[pos : pos + 7])
        seq = (seq + 1) & 0x0F
    return frames


def _build_selftest_frames(
    exchanges: list[tuple[bytes, bytes]],
    *,
    vin_metadata: str | None = None,
    part_metadata: str | None = None,
    interface: str = "can0",
) -> list[dict[str, Any]]:
    frames: list[dict[str, Any]] = []

    def add(direction: str, can_id: int, data: bytes) -> None:
        frames.append(
            {
                "dir": direction,
                "id": f"0x{can_id:X}",
                "extended": False,
                "data": data,
            }
        )

    for req_payload, resp_payload in exchanges:
        req_frames = _isotp_encode(req_payload)
        if len(req_frames) == 1:
            add("tx", 0x7E0, req_frames[0])
        else:
            add("tx", 0x7E0, req_frames[0])
            add("rx", 0x7E8, bytes([0x30, 0x00, 0x00]))
            for cf in req_frames[1:]:
                add("tx", 0x7E0, cf)
        resp_frames = _isotp_encode(resp_payload)
        if len(resp_frames) == 1:
            add("rx", 0x7E8, resp_frames[0])
        else:
            add("rx", 0x7E8, resp_frames[0])
            add("tx", 0x7E0, bytes([0x30, 0x00, 0x00]))
            for cf in resp_frames[1:]:
                add("rx", 0x7E8, cf)

    # Attach optional metadata keys on the first JSONL frame (exercises sanitize).
    # Installed when writing JSONL below, not part of the raw frame data.
    for frame in frames:
        frame["_interface"] = interface
    if frames:
        if vin_metadata is not None:
            frames[0]["vin"] = vin_metadata
        if part_metadata is not None:
            frames[0]["part_number"] = part_metadata
    return frames


def _write_synthetic_capture(
    directory: Path,
    frames_spec: list[dict[str, Any]],
    *,
    interface: str | None = None,
) -> tuple[Path, Path]:
    directory.mkdir(parents=True, exist_ok=True)
    jsonl_path = directory / f"2026-12-25_{SELFTEST_ORIGINAL_VIN}.jsonl"
    candump_path = directory / f"2026-12-25_{SELFTEST_ORIGINAL_VIN}.candump"
    jsonl_lines: list[str] = []
    candump_lines: list[str] = []
    base_ms = BENCH_TS_BASE_SEC * 1000 + 5000
    for idx, spec in enumerate(frames_spec):
        data = bytes(spec["data"])
        obj: dict[str, Any] = {
            "ts_ms": base_ms + idx * 7,
            "ts": f"{BENCH_TS_BASE_SEC + 5 + idx // 100}.{(idx % 100) * 10000:06d}",
            "dir": spec["dir"],
            "id": spec["id"],
            "extended": bool(spec["extended"]),
            "data": hex_bytes(data, spaced=True),
            "vehicle_verified": False,
        }
        for key, value in spec.items():
            if key not in {"dir", "id", "extended", "data", "_interface"}:
                obj[key] = value
        jsonl_lines.append(
            json.dumps(obj, sort_keys=True, separators=(",", ":"))
        )
        iface = interface or spec.get("_interface", "can0")
        id_token = f"{int(spec['id'], 16):03X}"
        candump_lines.append(
            f"({BENCH_TS_BASE_SEC + 5 + idx // 100}.{(idx % 100) * 10000:06d}) "
            f"{iface} {id_token}#{hex_bytes(data, spaced=False)}"
        )
    jsonl_path.write_text("\n".join(jsonl_lines) + "\n", encoding="utf-8")
    candump_path.write_text("\n".join(candump_lines) + "\n", encoding="utf-8")
    return jsonl_path, candump_path


def _selftest_pass_exchanges() -> list[tuple[bytes, bytes]]:
    vin = SELFTEST_ORIGINAL_VIN.encode("ascii")
    part = b"2601001234"
    return [
        (bytes([0x22, 0xF1, 0x90]), bytes([0x62, 0xF1, 0x90]) + vin),
        (bytes([0x22, 0xF1, 0x87]), bytes([0x62, 0xF1, 0x87]) + part),
        (bytes([0x22, 0x20, 0x01]), bytes([0x62, 0x20, 0x01, 0x0B, 0x72])),
        (bytes([0x22, 0x20, 0x02]), bytes([0x62, 0x20, 0x02, 0x00, 0x00])),
        (bytes([0x22, 0x20, 0x03]), bytes([0x62, 0x20, 0x03, 0x00, 0x00])),
        (bytes([0x22, 0x20, 0x05]), bytes([0x62, 0x20, 0x05, 0x04, 0xEE])),
        (
            bytes([0x19, 0x02, 0xAF]),
            bytes([0x59, 0x02, 0xFF, 0x01, 0x23, 0x45, 0x2F]),
        ),
        (bytes([0x22, 0xF1, 0x11]), bytes([0x7F, 0x22, 0x31])),
    ]


def run_selftest() -> int:
    results: list[tuple[str, bool, str]] = []
    tmp_parent = Path("/tmp/opencode") if Path("/tmp/opencode").is_dir() else None

    def record(name: str, ok: bool, detail: str) -> None:
        results.append((name, ok, detail))

    with tempfile.TemporaryDirectory(prefix="bench-selftest-", dir=tmp_parent) as tmp_raw:
        tmp = Path(tmp_raw)

        # 1) status contract
        status = status_report()
        record(
            "status_contract",
            status["status"] == "blocked"
            and status["vehicle_verified"] is False
            and "no bench hardware" in status["reason"],
            f"status={status['status']}, vehicle_verified={status['vehicle_verified']}",
        )

        # 2) synthetic PASS capture (includes multi-frame VIN/F187, live DIDs, DTC, NRC, TX FC)
        pass_dir = tmp / "pass"
        pass_frames = _build_selftest_frames(
            _selftest_pass_exchanges(),
            vin_metadata=SELFTEST_ORIGINAL_VIN,
            part_metadata="2601001234",
            interface="/dev/ttyUSB0",
        )
        _write_synthetic_capture(pass_dir, pass_frames, interface="/dev/ttyUSB0")
        report, code = check_session(
            session_dir=pass_dir,
            profile_id=PROFILE_ID,
            adapter="selftest-elm",
        )
        target_dids = report["target_evidence"]["positive_dids"]
        record(
            "check_pass_synthetic",
            code == 0
            and report["status"] == "PASS"
            and report["vehicle_verified"] is False
            and report["bench_only"] is True
            and report["safety_gate"]["status"] == "pass"
            and len(target_dids) == 6
            and report["target_evidence"]["dtc_reports"],
            f"status={report['status']} exit={code} dids={target_dids} forbidden={len(report['forbidden'])}",
        )

        # 3) forbidden TX 31, 2E, 14 and session 0x10 0x02 must FAIL even with pass evidence
        forbidden_cases = [
            ("0x31", bytes([0x31, 0x01, 0x02, 0x08]), bytes([0x71, 0x01, 0x02, 0x08, 0x00])),
            ("0x2E", bytes([0x2E, 0xF1, 0x90, 0x00]), bytes([0x6E, 0xF1, 0x90])),
            ("0x14", bytes([0x14, 0xFF, 0xFF, 0xFF]), bytes([0x54])),
            ("session_0x10_0x02", bytes([0x10, 0x02]), bytes([0x50, 0x02])),
        ]
        for case_name, req_payload, resp_payload in forbidden_cases:
            case_dir = tmp / f"forbidden_{case_name}"
            exchanges = _selftest_pass_exchanges() + [(req_payload, resp_payload)]
            _write_synthetic_capture(
                case_dir,
                _build_selftest_frames(exchanges, interface="can0"),
                interface="can0",
            )
            report, code = check_session(
                session_dir=case_dir,
                profile_id=PROFILE_ID,
                adapter="selftest-can",
            )
            expected_sid = "0x10" if case_name.startswith("session") else case_name
            found = any(item["sid"] == expected_sid for item in report["forbidden"])
            forbidden_items = [
                (item["sid"], item.get("subfunction")) for item in report["forbidden"]
            ]
            record(
                f"check_forbidden_{case_name}",
                code == 1
                and report["status"] == "FAIL"
                and found
                and report["safety_gate"]["status"] == "fail",
                f"status={report['status']} exit={code} forbidden={forbidden_items}",
            )

        # 4) empty dir must be BLOCKED exit 2 with no fabricated PASS
        empty_dir = tmp / "empty"
        empty_dir.mkdir()
        report, code = check_session(
            session_dir=empty_dir,
            profile_id=PROFILE_ID,
            adapter="selftest-elm",
        )
        record(
            "check_empty_blocked",
            code == 2
            and report["status"] == "BLOCKED"
            and report["vehicle_verified"] is False
            and report["bench_only"] is True,
            f"status={report['status']} exit={code} reason={report['reason']}",
        )

        # 5) missing candump pair must be BLOCKED exit 2
        incomplete_dir = tmp / "incomplete"
        incomplete_dir.mkdir()
        (incomplete_dir / "only.jsonl").write_text("{}\n", encoding="utf-8")
        report, code = check_session(
            session_dir=incomplete_dir,
            profile_id=PROFILE_ID,
            adapter="selftest-elm",
        )
        record(
            "check_missing_pair_blocked",
            code == 2
            and report["status"] == "BLOCKED"
            and report["vehicle_verified"] is False,
            f"status={report['status']} exit={code}",
        )

        # 6) sanitize VIN/part/timestamp/interface and round-trip through check
        sanitize_in = tmp / "sanitize_in"
        source_frames = _build_selftest_frames(
            _selftest_pass_exchanges(),
            vin_metadata=SELFTEST_ORIGINAL_VIN,
            part_metadata="2601001234",
            interface="/dev/ttyUSB0",
        )
        raw_jsonl, raw_candump = _write_synthetic_capture(
            sanitize_in, source_frames, interface="ttyUSB0"
        )
        raw_hashes_before = (sha256_file(raw_jsonl), sha256_file(raw_candump))
        sanitize_out = tmp / "sanitize_out"
        try:
            manifest = sanitize_session(
                session_dir=sanitize_in,
                out_dir=sanitize_out,
                bench_vin=BENCH_VIN,
            )
            out_jsonl = sanitize_out / f"bench_{BENCH_VIN}.jsonl"
            out_candump = sanitize_out / f"bench_{BENCH_VIN}.candump"
            out_manifest = sanitize_out / "manifest.json"
            sanitize_ok = (
                out_jsonl.is_file()
                and out_candump.is_file()
                and out_manifest.is_file()
                and manifest["bench_only"] is True
                and manifest["vehicle_verified"] is False
                and manifest["replacements"]["vin"] >= 2
                and manifest["replacements"]["part_number"] >= 2
                and raw_hashes_before
                == (sha256_file(raw_jsonl), sha256_file(raw_candump))
            )
            output_text = (
                out_jsonl.read_text(encoding="utf-8")
                + out_candump.read_text(encoding="utf-8")
                + out_manifest.read_text(encoding="utf-8")
            )
            sanitize_ok = sanitize_ok and SELFTEST_ORIGINAL_VIN not in output_text
            sanitize_ok = sanitize_ok and "2601001234" not in output_text
            if sanitize_ok:
                # Reassemble sanitized F190 and F187 payloads to prove byte-level replacement.
                sanitized_capture = parse_jsonl_capture(out_jsonl)
                sanitized_isotp = parse_isotp(sanitized_capture.frames)
                sanitized_payloads = {
                    m.payload[:3]: m.payload for m in sanitized_isotp.messages if m.direction == "rx"
                }
                f190 = sanitized_payloads.get(bytes([0x62, 0xF1, 0x90]), b"")
                f187 = sanitized_payloads.get(bytes([0x62, 0xF1, 0x87]), b"")
                first_json_obj = json.loads(out_jsonl.read_text(encoding="utf-8").splitlines()[0])
                sanitize_ok = (
                    f190[3:20] == BENCH_VIN.encode("ascii")
                    and f187[3:13] == BENCH_PART_NUMBER.encode("ascii")
                    and first_json_obj.get("vin") == BENCH_VIN
                    and first_json_obj.get("part_number") == BENCH_PART_NUMBER
                    and first_json_obj.get("bench_only") is True
                    and first_json_obj.get("vehicle_verified") is False
                    and all(
                        line.split()[1] == BENCH_INTERFACE
                        for line in out_candump.read_text(encoding="utf-8").splitlines()
                        if line.strip()
                    )
                )
            check_report, check_code = check_session(
                session_dir=sanitize_out,
                profile_id=PROFILE_ID,
                adapter="selftest-sanitized",
            )
            sanitize_ok = sanitize_ok and check_code == 0 and check_report["status"] == "PASS"
            record(
                "sanitize_vin_part_roundtrip",
                sanitize_ok,
                f"manifest_flag={manifest['bench_only']}/{manifest['vehicle_verified']} "
                f"replacements={manifest['replacements']} roundtrip={check_report['status']}/{check_code}",
            )
        except Exception as exc:  # selftest reports failure instead of crashing
            record("sanitize_vin_part_roundtrip", False, f"exception: {exc}")

    passed = sum(1 for _, ok, _ in results if ok)
    total = len(results)
    print(f"SELFTEST {'PASS' if passed == total else 'FAIL'} ({passed}/{total})")
    for name, ok, detail in results:
        print(f"  {'PASS' if ok else 'FAIL'} {name}: {detail}")
    return 0 if passed == total else 1


def _write_report(report: dict[str, Any], out_path: Path | None) -> None:
    text = canonical_json(report)
    if out_path is not None:
        atomic_write_text(out_path, text)
    sys.stdout.write(text)


def cmd_status(_args: argparse.Namespace) -> int:
    sys.stdout.write(canonical_json(status_report()))
    return 2


def cmd_check(args: argparse.Namespace) -> int:
    report, code = check_session(
        session_dir=Path(args.session_dir),
        profile_id=args.profile,
        adapter=args.adapter,
    )
    out_path = Path(args.out) if args.out else None
    try:
        _write_report(report, out_path)
    except OSError as exc:
        print(f"bench_check: error writing report: {exc}", file=sys.stderr)
        return 2
    return code


def cmd_sanitize(args: argparse.Namespace) -> int:
    try:
        manifest = sanitize_session(
            session_dir=Path(args.session_dir),
            out_dir=Path(args.out),
            bench_vin=args.vin,
        )
    except BenchError as exc:
        print(f"bench_check: {exc}", file=sys.stderr)
        return 2
    sys.stdout.write(canonical_json(manifest))
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="bench_check.py",
        description=(
            "Offline WP16 bench capture harness for Renault Clio IV X98 EMS3140. "
            "Never talks to hardware; every output stays bench_only=true and vehicle_verified=false."
        ),
        epilog=(
            "Examples:\n"
            "  python3 tools/bench_check.py status\n"
            "  python3 tools/bench_check.py check --session-dir sessions/bench_clio_x98_elm "
            "--profile renault-clio-iv-x98-ems3140 --adapter 'OBDLink EX' --out reports/bench/elm.json\n"
            "  python3 tools/bench_check.py sanitize --session-dir sessions/bench_clio_x98_elm "
            "--out sessions/bench_clio_x98_elm_sanitized\n"
            "  python3 tools/bench_check.py --selftest\n"
        ),
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        "--selftest",
        action="store_true",
        help="run synthetic harness self-tests and exit (no hardware/data needed)",
    )
    sub = parser.add_subparsers(dest="command", metavar="<command>")

    p_status = sub.add_parser(
        "status",
        help="print BLOCKED JSON and exit 2 (never PASS; no hardware here)",
        description=(
            "Print the environment status JSON. Always returns status=blocked and exit code 2; "
            "this command never certifies hardware or a real bench run."
        ),
    )
    p_status.set_defaults(func=cmd_status)

    p_check = sub.add_parser(
        "check",
        help="validate a .jsonl/.candump session pair (exit 0 PASS / 1 FAIL / 2 BLOCKED)",
        description=(
            "Validate an already captured session pair against the bench profile. "
            "Missing files/no frames -> BLOCKED (2); forbidden TX or failed evidence -> FAIL (1); "
            "PASS (0) only when all checks succeed. Reports remain bench_only and vehicle_verified=false."
        ),
    )
    p_check.add_argument("--session-dir", required=True, help="directory containing one .jsonl and one .candump")
    p_check.add_argument(
        "--profile",
        required=True,
        choices=sorted(PROFILES),
        help="bench profile (renault-clio-iv-x98-ems3140)",
    )
    p_check.add_argument("--adapter", required=True, help="operator-supplied adapter label, e.g. 'OBDLink EX' or 'CANable 2.0'")
    p_check.add_argument("--out", default=None, help="optional JSON report path, e.g. reports/bench/elm.json")
    p_check.set_defaults(func=cmd_check)

    p_sanitize = sub.add_parser(
        "sanitize",
        help="sanitize a capture into bench-only fixtures + manifest.json",
        description=(
            "Replace VIN/part-number/serial-like metadata and F190/F187 payloads with bench constants, "
            "normalize timestamps/interface, add bench_only=true/vehicle_verified=false, and write "
            "sanitized files plus manifest.json. Raw capture files are never modified."
        ),
    )
    p_sanitize.add_argument("--session-dir", required=True, help="raw session directory (one .jsonl + one .candump)")
    p_sanitize.add_argument("--out", required=True, help="output directory for sanitized fixtures and manifest.json (must differ from input)")
    p_sanitize.add_argument("--vin", default=BENCH_VIN, help=f"17-char bench VIN constant (default {BENCH_VIN})")
    p_sanitize.set_defaults(func=cmd_sanitize)

    p_self = sub.add_parser(
        "selftest",
        help="run synthetic PASS/FAIL/BLOCKED/sanitize self-tests",
        description="Run hardware-free synthetic self-tests; exit 0 only if all pass.",
    )
    p_self.set_defaults(func=lambda _args: run_selftest())

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.selftest:
        return run_selftest()
    if not getattr(args, "command", None):
        parser.print_help(sys.stderr)
        return 2
    try:
        return int(args.func(args))
    except BenchError as exc:
        print(f"bench_check: {exc}", file=sys.stderr)
        return 2
    except BrokenPipeError:
        return 2


if __name__ == "__main__":
    sys.exit(main())
