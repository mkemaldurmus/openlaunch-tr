#!/usr/bin/env python3
"""Deterministic CAN log / diagnostic profile audit and replay helpers.

Stdlib only. Parses:
  * Vector ASCII CAN logs (``.asc``): timestamps, 11/29-bit IDs, DLC/data.
  * can-utils ``candump`` logs (both ``-L`` log and screen lines).
  * FCA/Fiat-TR 29-bit UDS PID profile JSONs (``fiat_fca_29bit_uds_pids.json``).
  * talking-with-cars ``can0 TX/RX - - ID [dlc] data 'ascii'`` logs.
  * Fiatcan annotated ``(ts) can0 ID#data`` traces (with trailing annotations).
  * Volvo CSV traces (``Time Stamp,ID,Extended,Dir,...``).
  * Nissan Leaf TSV traces (``ParserFlags...``; data column 8, CAN ID col 6).
  * Dacia Spring PuTTY logs (``(ts) RX0 ID [len] bytes``).
  * BMW i3 PP2CAN logs (``> n time St 0xID dlc bytes``).
  * Kia EV6 Vector ``.asc`` logs via the existing Vector parser.

All local-trace parsers are deterministic streaming line parsers: only one
line/frame is held at a time, sample frames are bounded, and malformed lines
are ignored and counted (``ignored_lines`` / ``malformed_lines``) instead of
aborting or allocating unbounded memory.

Library use (imported by ``tools/run_cross_tests.py``):

    from tools.replay_ecu import (
        summarize_asc_paths, summarize_candump_paths, parse_fiat_tr_json,
        iter_asc_frames, iter_candump_frames,
        summarize_talking_with_cars_paths, summarize_fiatcan_paths,
        summarize_volvo_csv_paths, summarize_nissan_leaf_paths,
        summarize_dacia_putty_paths, summarize_bmw_i3_paths,
    )

CLI use:
    data/test_tools/.venv/bin/python tools/replay_ecu.py \
        --asc data/vag/vw-eup-obd-can-logs \
        --candump data/ford/abraham-dbc/data \
        --fiat-tr data/stellantis/fiat_tr/parsed/fiat_fca_29bit_uds_pids.json

The command prints a deterministic JSON summary (sorted keys, no wall-clock
timestamps) and exits nonzero on malformed input or self-test failure.
``--selftest`` exercises extended-ID parsing, ISO-TP/UDS DID extraction,
29-bit Fiat request/response ID derivation and every local-trace line format
(plus malformed-line tolerance and deterministic output) on synthetic
fixtures, cleaning its temporary directory before exit.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
from pathlib import Path
from typing import Any, Callable, Iterator

SAMPLE_LIMIT = 5
LFS_POINTER_PREFIX = "version https://git-lfs.github.com/spec/v1"

_HEX_RE = re.compile(r"^[0-9A-Fa-f]+$")
_BYTE_RE = re.compile(r"^[0-9A-Fa-f]{2}$")
_BYTE1_RE = re.compile(r"^[0-9A-Fa-f]{1,2}$")
_FLOAT_RE = re.compile(r"^[0-9]+(?:\.[0-9]+)?$")
_FIATCAN_RE = re.compile(
    r"^\s*\(\s*(?P<ts>[0-9]+(?:\.[0-9]+)?)\s*\)\s+(?P<iface>\S+)\s+"
    r"(?P<can_id>[0-9A-Fa-f]+)#(?P<data>[0-9A-Fa-f]*)(?:\s+.*)?$"
)

_CANDUMP_LOG_RE = re.compile(
    r"^\((?P<ts>[0-9]+\.[0-9]+)\)\s+(?P<iface>\S+)\s+"
    r"(?P<can_id>[0-9A-Fa-f]+)#(?P<data>[0-9A-Fa-f]*)\b"
)
_CANDUMP_SCREEN_RE = re.compile(
    r"^\s*(?P<iface>\S+)\s+(?P<can_id>[0-9A-Fa-f]+)\s+"
    r"\[(?P<dlc>\d{1,2})\]\s*(?P<data>(?:[0-9A-Fa-f]{2}\s*)*)$"
)
_UDS_REQUEST_RE = re.compile(
    r"(?:->\s*request\s*=\s*|request\s*=\s*|OBD Mode&PID\s*--\s*)([0-9A-Fa-f]{6,})",
    re.IGNORECASE,
)


def _fmt_id(can_id: int, extended: bool) -> str:
    return f"0x{can_id:08X}" if extended else f"0x{can_id:03X}"


def _fmt_hex_bytes(raw: bytes) -> str:
    return " ".join(f"{b:02X}" for b in raw)


def _parse_hex_int(raw: Any) -> int | None:
    if raw is None:
        return None
    if isinstance(raw, bool):
        return None
    if isinstance(raw, int):
        return raw
    s = str(raw).strip()
    if not s:
        return None
    try:
        if s.lower().startswith("0x"):
            return int(s, 16)
        if re.fullmatch(r"[0-9A-Fa-f]+", s):
            return int(s, 16)
    except ValueError:
        return None
    return None


def _is_diagnostic_id(can_id: int, extended: bool) -> bool:
    if extended:
        return 0x18DA0000 <= can_id <= 0x18DBFFFF
    return 0x700 <= can_id <= 0x7FF


def _extract_uds_info(data: bytes) -> tuple[int | None, int | None]:
    """Extract (uds_service, DID) from classic ISO-TP SF/FF diagnostic frames.

    Single frame: PCI 0x0N followed by N payload bytes.
    First frame: PCI 0x1N, length byte, then 6 payload bytes; enough to catch
    ReadDataByIdentifier (0x22/0x62) requests/responses starting a multi-frame
    transfer.
    """
    if not data:
        return None, None
    pci = data[0] >> 4
    if pci == 0:
        length = data[0] & 0x0F
        if length <= 0 or len(data) < 1 + length:
            return None, None
        payload = data[1 : 1 + length]
    elif pci == 1:
        # First frame: data[0] PCI, data[1] length, payload starts data[2:].
        payload = data[2:]
    else:
        return None, None
    if not payload:
        return None, None
    service = payload[0]
    did = None
    if len(payload) >= 3 and service in (0x22, 0x62, 0x2E, 0x6E):
        did = (payload[1] << 8) | payload[2]
    return service, did


class _Stats:
    def __init__(self, dataset: str, sample_limit: int = SAMPLE_LIMIT) -> None:
        self.dataset = dataset
        self.sample_limit = sample_limit
        self.files_discovered = 0
        self.files_parsed = 0
        self.files_lfs_pointer = 0
        self.files_failed = 0
        self.messages = 0
        self.ids: set[tuple[int, bool]] = set()
        self.extended_ids: set[int] = set()
        self.diagnostic_messages = 0
        self.uds_services: set[int] = set()
        self.dids: set[int] = set()
        self.dlc_histogram: dict[int, int] = {}
        self.directions: dict[str, int] = {}
        self.ignored_lines = 0
        self.malformed_lines = 0
        self.sample_frames: list[dict[str, Any]] = []
        self.per_file: list[dict[str, Any]] = []

    def add_frame(
        self,
        *,
        ts: str,
        can_id: int,
        extended: bool,
        data: bytes,
        dlc: int | None,
        direction: str | None,
        file_label: str,
    ) -> None:
        self.messages += 1
        self.ids.add((can_id, extended))
        if extended:
            self.extended_ids.add(can_id)
        if dlc is None:
            dlc = len(data)
        self.dlc_histogram[dlc] = self.dlc_histogram.get(dlc, 0) + 1
        if direction:
            self.directions[direction] = self.directions.get(direction, 0) + 1
        if _is_diagnostic_id(can_id, extended):
            self.diagnostic_messages += 1
            service, did = _extract_uds_info(data)
            if service is not None:
                self.uds_services.add(service)
            if did is not None:
                self.dids.add(did)
        if len(self.sample_frames) < self.sample_limit:
            self.sample_frames.append(
                {
                    "file": file_label,
                    "timestamp": ts,
                    "id": _fmt_id(can_id, extended),
                    "extended": extended,
                    "direction": direction,
                    "dlc": dlc,
                    "data": _fmt_hex_bytes(data),
                }
            )

    def summary(self) -> dict[str, Any]:
        return {
            "dataset": self.dataset,
            "files_discovered": self.files_discovered,
            "files_parsed": self.files_parsed,
            "files_lfs_pointer": self.files_lfs_pointer,
            "files_failed": self.files_failed,
            "ignored_lines": self.ignored_lines,
            "malformed_lines": self.malformed_lines,
            "messages": self.messages,
            "unique_ids": len(self.ids),
            "ids": [
                _fmt_id(cid, ext)
                for cid, ext in sorted(self.ids, key=lambda item: (item[0], item[1]))
            ],
            "extended_ids": [
                _fmt_id(cid, True) for cid in sorted(self.extended_ids)
            ],
            "diagnostic_messages": self.diagnostic_messages,
            "uds_services": [f"0x{s:02X}" for s in sorted(self.uds_services)],
            "dids": [f"0x{d:04X}" for d in sorted(self.dids)],
            "dlc_histogram": {
                str(k): self.dlc_histogram[k] for k in sorted(self.dlc_histogram)
            },
            "directions": {
                str(k): self.directions[k] for k in sorted(self.directions)
            },
            "sample_frames": self.sample_frames,
            "per_file": self.per_file,
        }


def _is_lfs_pointer(path: Path) -> bool:
    try:
        with path.open("r", encoding="utf-8", errors="replace") as fh:
            first = fh.readline().strip()
        return first.startswith(LFS_POINTER_PREFIX)
    except OSError:
        return False


def iter_asc_frames(path: Path) -> Iterator[dict[str, Any]]:
    """Yield parsed frames from a Vector ASCII .asc log.

    Each yielded dict has timestamp, channel, can_id, extended, direction,
    dlc and data (bytes). Header/metadata lines are skipped. Raises ValueError
    for lines that look like frame records but cannot be parsed.
    """
    base_hex = True
    with Path(path).open("r", encoding="utf-8", errors="replace") as fh:
        for raw_line in fh:
            line = raw_line.strip()
            if not line:
                continue
            lower = line.lower()
            if lower.startswith("base "):
                if "dec" in lower:
                    base_hex = False
                elif "hex" in lower:
                    base_hex = True
                continue
            parts = line.split()
            if len(parts) < 5:
                continue
            # Data rows begin with a floating-point timestamp followed by an
            # integer channel and a CAN identifier. Everything else (status,
            # error, start/end markers, comments) is ignored.
            try:
                float(parts[0])
            except ValueError:
                continue
            if not re.fullmatch(r"\d+", parts[1]):
                continue
            id_token = parts[2]
            extended_flag = id_token.lower().endswith("x")
            id_clean = id_token[:-1] if extended_flag else id_token
            if not re.fullmatch(r"[0-9A-Fa-f]+", id_clean):
                continue
            try:
                can_id = int(id_clean, 16 if base_hex else 10)
            except ValueError:
                continue
            # Find the direction (Tx/Rx) and frame type (d/r) tokens.
            idx = 3
            direction = None
            if idx < len(parts) and parts[idx] in ("Tx", "Rx"):
                direction = parts[idx]
                idx += 1
            if idx >= len(parts) or parts[idx] not in ("d", "r"):
                continue
            frame_type = parts[idx]
            idx += 1
            if idx >= len(parts) or not parts[idx].isdigit():
                continue
            dlc = int(parts[idx])
            idx += 1
            data_bytes: list[int] = []
            if frame_type == "d":
                for tok in parts[idx : idx + dlc]:
                    if not re.fullmatch(r"[0-9A-Fa-f]{2}", tok):
                        break
                    data_bytes.append(int(tok, 16))
            extended = extended_flag or can_id > 0x7FF
            yield {
                "timestamp": parts[0],
                "channel": int(parts[1]),
                "can_id": can_id,
                "extended": extended,
                "direction": direction,
                "dlc": dlc,
                "data": bytes(data_bytes),
            }


def parse_asc_file(path: Path, stats: _Stats, label: str | None = None) -> None:
    label = label or Path(path).name
    if _is_lfs_pointer(path):
        stats.files_lfs_pointer += 1
        stats.per_file.append(
            {"file": label, "lfs_pointer": True, "messages": 0, "unique_ids": 0}
        )
        return
    file_ids: set[tuple[int, bool]] = set()
    file_messages = 0
    try:
        for frame in iter_asc_frames(path):
            stats.add_frame(
                ts=frame["timestamp"],
                can_id=frame["can_id"],
                extended=frame["extended"],
                data=frame["data"],
                dlc=frame["dlc"],
                direction=frame["direction"],
                file_label=label,
            )
            file_messages += 1
            file_ids.add((frame["can_id"], frame["extended"]))
        stats.files_parsed += 1
        stats.per_file.append(
            {
                "file": label,
                "lfs_pointer": False,
                "messages": file_messages,
                "unique_ids": len(file_ids),
            }
        )
    except Exception as exc:  # noqa: BLE001 - report parser failure in output
        stats.files_failed += 1
        stats.per_file.append(
            {
                "file": label,
                "lfs_pointer": False,
                "messages": file_messages,
                "unique_ids": len(file_ids),
                "error": str(exc)[:160],
            }
        )


def _collect_files(paths: list[str | Path], suffix: str) -> list[Path]:
    out: list[Path] = []
    for raw in paths:
        p = Path(raw)
        if p.is_dir():
            out.extend(sorted(p.glob(f"*{suffix}")))
        else:
            out.append(p)
    # De-duplicate while preserving deterministic sorted order by name.
    seen: set[Path] = set()
    unique: list[Path] = []
    for p in out:
        rp = p.resolve()
        if rp in seen:
            continue
        seen.add(rp)
        unique.append(p)
    return unique


def summarize_asc_paths(
    paths: list[str | Path], sample_limit: int = SAMPLE_LIMIT
) -> dict[str, Any]:
    stats = _Stats("vector-asc", sample_limit)
    files = _collect_files(paths, ".asc")
    stats.files_discovered = len(files)
    for p in files:
        if not p.exists():
            stats.files_failed += 1
            stats.per_file.append(
                {
                    "file": p.name,
                    "lfs_pointer": False,
                    "messages": 0,
                    "unique_ids": 0,
                    "error": "missing file",
                }
            )
            continue
        parse_asc_file(p, stats)
    return stats.summary()


def iter_candump_frames(path: Path) -> Iterator[dict[str, Any]]:
    """Yield parsed frames from a candump log or candump screen capture."""
    with Path(path).open("r", encoding="utf-8", errors="replace") as fh:
        for raw_line in fh:
            line = raw_line.strip()
            if not line or line.startswith("#"):
                continue
            m = _CANDUMP_LOG_RE.match(line)
            if m:
                ts = m.group("ts")
                id_token = m.group("can_id")
                data_hex = m.group("data")
                if data_hex.upper() == "R":
                    data_bytes = b""
                else:
                    if len(data_hex) % 2:
                        continue
                    data_bytes = bytes.fromhex(data_hex)
                extended = len(id_token) > 3
                can_id = int(id_token, 16)
                yield {
                    "timestamp": ts,
                    "can_id": can_id,
                    "extended": extended,
                    "direction": None,
                    "dlc": len(data_bytes),
                    "data": data_bytes,
                }
                continue
            m = _CANDUMP_SCREEN_RE.match(line)
            if m:
                id_token = m.group("can_id")
                data_hex = re.sub(r"\s+", "", m.group("data"))
                if len(data_hex) % 2:
                    continue
                data_bytes = bytes.fromhex(data_hex)
                extended = len(id_token) > 3
                can_id = int(id_token, 16)
                yield {
                    "timestamp": "",
                    "can_id": can_id,
                    "extended": extended,
                    "direction": None,
                    "dlc": int(m.group("dlc")),
                    "data": data_bytes,
                }


def parse_candump_file(path: Path, stats: _Stats, label: str | None = None) -> None:
    label = label or Path(path).name
    file_ids: set[tuple[int, bool]] = set()
    file_messages = 0
    try:
        for frame in iter_candump_frames(path):
            stats.add_frame(
                ts=frame["timestamp"],
                can_id=frame["can_id"],
                extended=frame["extended"],
                data=frame["data"],
                dlc=frame["dlc"],
                direction=frame["direction"],
                file_label=label,
            )
            file_messages += 1
            file_ids.add((frame["can_id"], frame["extended"]))
        stats.files_parsed += 1
        stats.per_file.append(
            {
                "file": label,
                "lfs_pointer": False,
                "messages": file_messages,
                "unique_ids": len(file_ids),
            }
        )
    except Exception as exc:  # noqa: BLE001
        stats.files_failed += 1
        stats.per_file.append(
            {
                "file": label,
                "lfs_pointer": False,
                "messages": file_messages,
                "unique_ids": len(file_ids),
                "error": str(exc)[:160],
            }
        )


def summarize_candump_paths(
    paths: list[str | Path], sample_limit: int = SAMPLE_LIMIT
) -> dict[str, Any]:
    stats = _Stats("candump", sample_limit)
    files = _collect_files(paths, ".candump")
    stats.files_discovered = len(files)
    for p in files:
        if not p.exists():
            stats.files_failed += 1
            stats.per_file.append(
                {
                    "file": p.name,
                    "lfs_pointer": False,
                    "messages": 0,
                    "unique_ids": 0,
                    "error": "missing file",
                }
            )
            continue
        parse_candump_file(p, stats)
    return stats.summary()


# ---------------------------------------------------------------------------
# Local real-trace streaming parsers (talking-with-cars, Fiatcan, Volvo CSV,
# Nissan Leaf TSV, Dacia Spring PuTTY, BMW i3 PP2CAN).
# ---------------------------------------------------------------------------
def _parse_talking_with_cars_line(line: str) -> dict[str, Any] | None:
    s = line.strip()
    if not s or s.startswith("#"):
        return None
    tokens = s.split()
    if len(tokens) < 6 or tokens[0] != "can0":
        return None
    direction = tokens[1]
    if direction not in ("TX", "RX") or tokens[2] != "-" or tokens[3] != "-":
        return None
    id_token = tokens[4]
    if not (3 <= len(id_token) <= 8) or not _HEX_RE.fullmatch(id_token):
        return None
    dlc_token = tokens[5]
    if not (dlc_token.startswith("[") and dlc_token.endswith("]")):
        return None
    dlc_text = dlc_token[1:-1]
    if not dlc_text.isdigit():
        return None
    dlc = int(dlc_text)
    if dlc > 64 or len(tokens) < 6 + dlc:
        return None
    data_tokens = tokens[6 : 6 + dlc]
    if any(not _BYTE_RE.fullmatch(tok) for tok in data_tokens):
        return None
    data = bytes.fromhex("".join(data_tokens)) if data_tokens else b""
    can_id = int(id_token, 16)
    return {
        "timestamp": "",
        "channel": "can0",
        "can_id": can_id,
        "extended": len(id_token) > 3 or can_id > 0x7FF,
        "direction": direction,
        "dlc": dlc,
        "data": data,
    }


def _parse_fiatcan_line(line: str) -> dict[str, Any] | None:
    m = _FIATCAN_RE.match(line)
    if not m:
        return None
    id_token = m.group("can_id")
    data_hex = m.group("data")
    if len(data_hex) % 2:
        return None
    try:
        data = bytes.fromhex(data_hex)
    except ValueError:
        return None
    can_id = int(id_token, 16)
    return {
        "timestamp": m.group("ts"),
        "can_id": can_id,
        "extended": len(id_token) > 3 or can_id > 0x7FF,
        "direction": None,
        "dlc": len(data),
        "data": data,
    }


def _parse_volvo_csv_line(line: str) -> dict[str, Any] | None:
    fields = line.split(",")
    if fields[0].lstrip("\ufeff").strip() == "Time Stamp":
        return None
    if len(fields) < 6:
        return None
    ts = fields[0].lstrip("\ufeff").strip()
    id_token = fields[1].strip()
    if not id_token or not _HEX_RE.fullmatch(id_token):
        return None
    ext_text = fields[2].strip().lower()
    if ext_text in ("true", "1", "yes"):
        extended_flag = True
    elif ext_text in ("false", "0", "no"):
        extended_flag = False
    else:
        return None
    direction = fields[3].strip() or None
    len_text = fields[5].strip()
    if not len_text.isdigit():
        return None
    dlc = int(len_text)
    if dlc > 64 or len(fields) < 6 + dlc:
        return None
    data_fields = [f.strip() for f in fields[6 : 6 + dlc]]
    joined = "".join(data_fields)
    if len(joined) != dlc * 2 or not _HEX_RE.fullmatch(joined or "00"):
        return None
    data = bytes.fromhex(joined) if joined else b""
    can_id = int(id_token, 16)
    return {
        "timestamp": ts,
        "can_id": can_id,
        "extended": extended_flag or can_id > 0x7FF,
        "direction": direction,
        "dlc": dlc,
        "data": data,
    }


def _parse_nissan_leaf_line(line: str) -> dict[str, Any] | None:
    parts = line.rstrip("\r\n").split("\t")
    if parts and parts[0].lstrip("\ufeff").strip() == "ParserFlags":
        return None
    if len(parts) < 9:
        return None
    direction = parts[3].strip() or None
    ts = parts[4].strip()
    id_token = parts[6].strip()
    if id_token.lower().startswith("0x"):
        id_token = id_token[2:]
    if not id_token or not _HEX_RE.fullmatch(id_token):
        return None
    len_text = parts[7].strip()
    if not len_text.isdigit():
        return None
    dlc = int(len_text)
    if dlc > 64:
        return None
    data_clean = parts[8].strip().replace("0x", "").replace("0X", "")
    data_tokens = data_clean.split()
    joined = "".join(data_tokens)
    if len(data_tokens) != dlc or len(joined) != dlc * 2:
        return None
    if joined and not _HEX_RE.fullmatch(joined):
        return None
    data = bytes.fromhex(joined) if joined else b""
    can_id = int(id_token, 16)
    return {
        "timestamp": ts,
        "can_id": can_id,
        "extended": can_id > 0x7FF,
        "direction": direction,
        "dlc": dlc,
        "data": data,
    }


def _parse_dacia_putty_line(line: str) -> dict[str, Any] | None:
    s = line.strip()
    if not s.startswith("("):
        return None
    close = s.find(")")
    if close < 0:
        return None
    ts = s[1:close].strip()
    if not ts or not _FLOAT_RE.fullmatch(ts):
        return None
    tokens = s[close + 1 :].split()
    if len(tokens) < 4:
        return None
    channel = tokens[0]
    if channel not in ("RX0", "TX0"):
        return None
    id_token = tokens[1]
    if not (1 <= len(id_token) <= 8) or not _HEX_RE.fullmatch(id_token):
        return None
    len_token = tokens[2]
    if not (len_token.startswith("[") and len_token.endswith("]")):
        return None
    dlc_text = len_token[1:-1]
    if not dlc_text.isdigit():
        return None
    dlc = int(dlc_text)
    if dlc > 64 or len(tokens) != 3 + dlc:
        return None
    data_tokens = tokens[3:]
    if any(not _BYTE_RE.fullmatch(tok) for tok in data_tokens):
        return None
    data = bytes.fromhex("".join(data_tokens)) if data_tokens else b""
    can_id = int(id_token, 16)
    return {
        "timestamp": ts,
        "can_id": can_id,
        "extended": len(id_token) > 3 or can_id > 0x7FF,
        "direction": "RX" if channel == "RX0" else "TX",
        "dlc": dlc,
        "data": data,
    }


def _parse_bmw_i3_line(line: str) -> dict[str, Any] | None:
    s = line.strip()
    if not s.startswith(">"):
        return None
    parts = s.split("\t")
    if len(parts) < 8 or parts[0].strip() != ">":
        return None
    ts = parts[2].strip()
    frame_type = parts[3].strip()
    if not frame_type:
        return None
    id_token = parts[4].strip()
    if not id_token.lower().startswith("0x"):
        return None
    id_hex = id_token[2:]
    if not id_hex or not _HEX_RE.fullmatch(id_hex):
        return None
    dlc_text = parts[6].strip()
    if not dlc_text.isdigit():
        return None
    dlc = int(dlc_text)
    if dlc > 64 or len(parts) < 7 + dlc:
        return None
    data_parts = [p.strip() for p in parts[7 : 7 + dlc]]
    if any(not _BYTE1_RE.fullmatch(p) for p in data_parts):
        return None
    joined = "".join(p if len(p) == 2 else "0" + p for p in data_parts)
    data = bytes.fromhex(joined) if joined else b""
    can_id = int(id_hex, 16)
    return {
        "timestamp": ts,
        "can_id": can_id,
        "extended": can_id > 0x7FF,
        "direction": None,
        "dlc": dlc,
        "data": data,
    }


def _iter_format_frames(
    path: Path, parser: Callable[[str], dict[str, Any] | None]
) -> Iterator[dict[str, Any]]:
    with Path(path).open("r", encoding="utf-8", errors="replace") as fh:
        for raw_line in fh:
            frame = parser(raw_line.rstrip("\r\n"))
            if frame is not None:
                yield frame


def iter_talking_with_cars_frames(path: Path) -> Iterator[dict[str, Any]]:
    """Yield frames from talking-with-cars ``can_logs/*.log`` captures."""
    yield from _iter_format_frames(path, _parse_talking_with_cars_line)


def iter_fiatcan_frames(path: Path) -> Iterator[dict[str, Any]]:
    """Yield frames from Fiatcan annotated ``(ts) can0 ID#data`` traces."""
    yield from _iter_format_frames(path, _parse_fiatcan_line)


def iter_volvo_csv_frames(path: Path) -> Iterator[dict[str, Any]]:
    """Yield frames from Volvo CSV ``Time Stamp,ID,Extended,Dir,...`` logs."""
    yield from _iter_format_frames(path, _parse_volvo_csv_line)


def iter_nissan_leaf_frames(path: Path) -> Iterator[dict[str, Any]]:
    """Yield frames from Nissan Leaf ``ParserFlags`` TSV logs."""
    yield from _iter_format_frames(path, _parse_nissan_leaf_line)


def iter_dacia_putty_frames(path: Path) -> Iterator[dict[str, Any]]:
    """Yield frames from Dacia Spring PuTTY logs (``(ts) RX0 ID [len] bytes``)."""
    yield from _iter_format_frames(path, _parse_dacia_putty_line)


def iter_bmw_i3_frames(path: Path) -> Iterator[dict[str, Any]]:
    """Yield frames from BMW i3 PP2CAN logs (``> n time St 0xID dlc bytes``)."""
    yield from _iter_format_frames(path, _parse_bmw_i3_line)


def _looks_like_pp2can_log(path: Path) -> bool:
    try:
        with Path(path).open("r", encoding="utf-8", errors="replace") as fh:
            for _ in range(12):
                line = fh.readline()
                if not line:
                    break
                if "PP2CAN log file" in line or line.lstrip().startswith(">"):
                    return True
    except OSError:
        return False
    return False


def _parse_format_file(
    path: Path,
    parser: Callable[[str], dict[str, Any] | None],
    malformed_pred: Callable[[str], bool],
    stats: _Stats,
    label: str | None = None,
) -> None:
    label = label or Path(path).name
    file_ids: set[tuple[int, bool]] = set()
    file_messages = 0
    ignored = 0
    malformed = 0
    try:
        with Path(path).open("r", encoding="utf-8", errors="replace") as fh:
            for raw_line in fh:
                line = raw_line.rstrip("\r\n")
                if not line.strip():
                    continue
                frame = parser(line)
                if frame is None:
                    ignored += 1
                    if malformed_pred(line):
                        malformed += 1
                    continue
                stats.add_frame(
                    ts=frame["timestamp"],
                    can_id=frame["can_id"],
                    extended=frame["extended"],
                    data=frame["data"],
                    dlc=frame["dlc"],
                    direction=frame["direction"],
                    file_label=label,
                )
                file_messages += 1
                file_ids.add((frame["can_id"], frame["extended"]))
        stats.ignored_lines += ignored
        stats.malformed_lines += malformed
        stats.files_parsed += 1
        stats.per_file.append(
            {
                "file": label,
                "lfs_pointer": False,
                "messages": file_messages,
                "unique_ids": len(file_ids),
                "ignored_lines": ignored,
                "malformed_lines": malformed,
            }
        )
    except Exception as exc:  # noqa: BLE001 - report parser failure in output
        stats.ignored_lines += ignored
        stats.malformed_lines += malformed
        stats.files_failed += 1
        stats.per_file.append(
            {
                "file": label,
                "lfs_pointer": False,
                "messages": file_messages,
                "unique_ids": len(file_ids),
                "ignored_lines": ignored,
                "malformed_lines": malformed,
                "error": str(exc)[:160],
            }
        )


def _collect_format_files(
    paths: list[str | Path],
    suffix: str,
    *,
    recursive: bool = False,
    sniff: Callable[[Path], bool] | None = None,
) -> list[Path]:
    out: list[Path] = []
    for raw in paths:
        p = Path(raw)
        if p.is_dir():
            matches = p.rglob(f"*{suffix}") if recursive else p.glob(f"*{suffix}")
            for f in sorted(matches):
                if f.is_file() and (sniff is None or sniff(f)):
                    out.append(f)
        else:
            out.append(p)
    seen: set[Path] = set()
    unique: list[Path] = []
    for p in out:
        rp = p.resolve()
        if rp in seen:
            continue
        seen.add(rp)
        unique.append(p)
    return unique


def _summarize_format_paths(
    *,
    dataset: str,
    paths: list[str | Path],
    suffix: str,
    parser: Callable[[str], dict[str, Any] | None],
    malformed_pred: Callable[[str], bool],
    sample_limit: int = SAMPLE_LIMIT,
    recursive: bool = False,
    sniff: Callable[[Path], bool] | None = None,
) -> dict[str, Any]:
    stats = _Stats(dataset, sample_limit)
    files = _collect_format_files(paths, suffix, recursive=recursive, sniff=sniff)
    stats.files_discovered = len(files)
    for p in files:
        if not p.exists():
            stats.files_failed += 1
            stats.per_file.append(
                {
                    "file": p.name,
                    "lfs_pointer": False,
                    "messages": 0,
                    "unique_ids": 0,
                    "ignored_lines": 0,
                    "malformed_lines": 0,
                    "error": "missing file",
                }
            )
            continue
        _parse_format_file(p, parser, malformed_pred, stats)
    return stats.summary()


def summarize_talking_with_cars_paths(
    paths: list[str | Path], sample_limit: int = SAMPLE_LIMIT
) -> dict[str, Any]:
    return _summarize_format_paths(
        dataset="talking-with-cars",
        paths=paths,
        suffix=".log",
        parser=_parse_talking_with_cars_line,
        malformed_pred=lambda line: line.lstrip().startswith("can0"),
        sample_limit=sample_limit,
    )


def summarize_fiatcan_paths(
    paths: list[str | Path], sample_limit: int = SAMPLE_LIMIT
) -> dict[str, Any]:
    return _summarize_format_paths(
        dataset="fiatcan",
        paths=paths,
        suffix=".log",
        parser=_parse_fiatcan_line,
        malformed_pred=lambda line: line.lstrip().startswith("("),
        sample_limit=sample_limit,
    )


def summarize_volvo_csv_paths(
    paths: list[str | Path], sample_limit: int = SAMPLE_LIMIT
) -> dict[str, Any]:
    return _summarize_format_paths(
        dataset="volvo-csv",
        paths=paths,
        suffix=".csv",
        parser=_parse_volvo_csv_line,
        malformed_pred=lambda line: (
            line.split(",")[0].lstrip("\ufeff").strip() != "Time Stamp"
        ),
        sample_limit=sample_limit,
    )


def summarize_nissan_leaf_paths(
    paths: list[str | Path], sample_limit: int = SAMPLE_LIMIT
) -> dict[str, Any]:
    return _summarize_format_paths(
        dataset="nissan-leaf-tsv",
        paths=paths,
        suffix=".log",
        parser=_parse_nissan_leaf_line,
        malformed_pred=lambda line: (
            line.lstrip("\ufeff").split("\t", 1)[0].strip() != "ParserFlags"
        ),
        sample_limit=sample_limit,
        recursive=True,
    )


def summarize_dacia_putty_paths(
    paths: list[str | Path], sample_limit: int = SAMPLE_LIMIT
) -> dict[str, Any]:
    return _summarize_format_paths(
        dataset="dacia-spring-putty",
        paths=paths,
        suffix=".log",
        parser=_parse_dacia_putty_line,
        malformed_pred=lambda line: not line.lstrip().startswith("=~"),
        sample_limit=sample_limit,
    )


def summarize_bmw_i3_paths(
    paths: list[str | Path], sample_limit: int = SAMPLE_LIMIT
) -> dict[str, Any]:
    return _summarize_format_paths(
        dataset="bmw-i3-pp2can",
        paths=paths,
        suffix=".log",
        parser=_parse_bmw_i3_line,
        malformed_pred=lambda line: line.lstrip().startswith(">"),
        sample_limit=sample_limit,
        recursive=True,
        sniff=_looks_like_pp2can_log,
    )


def normalize_29bit_header(raw: Any) -> int | None:
    """Normalize ELM-style ``DA10F1`` or full ``0x18DA10F1`` headers."""
    if raw is None:
        return None
    s = str(raw).strip()
    if s.lower().startswith("0x"):
        s = s[2:]
    s = s.replace(" ", "")
    if not re.fullmatch(r"[0-9A-Fa-f]+", s):
        return None
    if len(s) == 6:
        s = "18" + s
    elif len(s) < 6:
        return None
    if len(s) > 8:
        return None
    value = int(s, 16)
    if value <= 0x7FF:
        return None
    return value


def derive_fiat_response_id(request_id: int) -> int | None:
    """Derive 29-bit normal-fixed response ID (0x18DA<TA>F1 -> 0x18DAF1<TA>)."""
    if (request_id >> 24) != 0x18:
        return None
    if ((request_id >> 16) & 0xFF) != 0xDA:
        return None
    ta = (request_id >> 8) & 0xFF
    sa = request_id & 0xFF
    if sa == 0xF1 and ta != 0xF1:
        return 0x18DA0000 | (0xF1 << 8) | ta
    return None


def parse_fiat_tr_json(path: str | Path, sample_limit: int = SAMPLE_LIMIT) -> dict[str, Any]:
    p = Path(path)
    data = json.loads(p.read_text(encoding="utf-8"))
    headers_raw: set[str] = set()
    request_ids: set[int] = set()
    response_ids: set[int] = set()
    all_ids: set[int] = set()
    dids: set[int] = set()
    services: set[int] = set()
    pid_definitions = 0
    sample_pids: list[dict[str, Any]] = []
    source_counts: dict[str, int] = {}

    def note_header(raw: Any) -> int | None:
        if raw is None:
            return None
        headers_raw.add(str(raw))
        val = normalize_29bit_header(raw)
        if val is not None:
            all_ids.add(val)
            derived = derive_fiat_response_id(val)
            if derived is not None:
                request_ids.add(val)
                response_ids.add(derived)
                all_ids.add(derived)
            elif 0x18DB0000 <= val <= 0x18DBFFFF:
                # 29-bit functional OBD request (e.g. 18DB33F1)
                request_ids.add(val)
            else:
                response_ids.add(val)
        return val

    def note_command(command: str, header_value: int | None) -> tuple[int | None, int | None]:
        cmd = re.sub(r"\s+", "", str(command))
        if cmd.lower().startswith("0x"):
            cmd = cmd[2:]
        cmd = cmd.upper()
        if not re.fullmatch(r"[0-9A-F]+", cmd) or len(cmd) < 2:
            return None, None
        service = int(cmd[:2], 16)
        services.add(service)
        did = None
        if service in (0x22, 0x2E, 0x2F) and len(cmd) >= 6:
            did = int(cmd[2:6], 16)
            dids.add(did)
        return service, did

    if isinstance(data, dict):
        for key, value in data.items():
            if isinstance(value, list):
                source_counts[key] = len(value)
        lists: list[tuple[str, list[Any]]] = [
            (k, v) for k, v in data.items() if isinstance(v, list)
        ]
        for list_name, entries in lists:
            for entry in entries:
                if not isinstance(entry, dict):
                    continue
                header_value = None
                if "header" in entry:
                    header_value = note_header(entry["header"])
                command = entry.get("command")
                fields: dict[str, Any] = {}
                if command is not None:
                    svc, did = note_command(command, header_value)
                    fields["command"] = str(command)
                    fields["service"] = f"0x{svc:02X}" if svc is not None else None
                    fields["did"] = f"0x{did:04X}" if did is not None else None
                    pid_definitions += 1
                if "service" in entry:
                    svc = _parse_hex_int(entry["service"])
                    if svc is not None:
                        services.add(svc)
                if "did" in entry:
                    did_val = _parse_hex_int(entry["did"])
                    svc_val = _parse_hex_int(entry.get("service"))
                    # Only count UDS data identifiers (0x22/0x2E/0x2F);
                    # Mode 01 PIDs use a different namespace.
                    if did_val is not None and svc_val in (0x22, 0x2E, 0x2F):
                        dids.add(did_val)
                    if did_val is not None:
                        fields["did"] = f"0x{did_val:04X}"
                text = entry.get("text")
                if isinstance(text, str):
                    for match in _UDS_REQUEST_RE.finditer(text):
                        svc, did = note_command(match.group(1), header_value)
                        if svc is not None and did is not None:
                            pid_definitions += 1
                            fields["command"] = match.group(1)
                            fields["service"] = f"0x{svc:02X}"
                            fields["did"] = f"0x{did:04X}"
                name = entry.get("name") or entry.get("short") or entry.get("group")
                if len(sample_pids) < sample_limit and (name or fields):
                    sample: dict[str, Any] = {
                        "list": list_name,
                        "name": str(name) if name is not None else "",
                    }
                    if entry.get("header") is not None:
                        hv = normalize_29bit_header(entry.get("header"))
                        sample["header"] = (
                            f"0x{hv:08X}" if hv is not None else str(entry.get("header"))
                        )
                    sample.update({k: v for k, v in fields.items() if v is not None})
                    sample_pids.append(sample)

    # Headers in free-text contexts (e.g. clubalfa_verified_raw_contexts) can
    # be detected from the JSON note as well; only explicit header fields are
    # counted above so the summary stays grounded in structured records.
    pairs = [
        {"request": f"0x{rid:08X}", "response": f"0x{derive_fiat_response_id(rid):08X}"}
        for rid in sorted(request_ids)
        if derive_fiat_response_id(rid) is not None
    ]
    return {
        "dataset": "fiat-tr-29bit",
        "files": [p.name],
        "file_count": 1,
        "source_counts": {
            k: source_counts[k] for k in sorted(source_counts)
        },
        "pid_definitions": pid_definitions,
        "unique_29bit_ids": [f"0x{i:08X}" for i in sorted(all_ids)],
        "request_ids": [f"0x{i:08X}" for i in sorted(request_ids)],
        "response_ids": [f"0x{i:08X}" for i in sorted(response_ids)],
        "id_pairs": pairs,
        "headers_raw": sorted(headers_raw),
        "services": [f"0x{s:02X}" for s in sorted(services)],
        "dids": [f"0x{d:04X}" for d in sorted(dids)],
        "grounded": {
            "0x18DA10F1": 0x18DA10F1 in all_ids,
            "0x18DAF110": 0x18DAF110 in all_ids,
        },
        "sample_pids": sample_pids,
    }


def summarize_fiat_tr_paths(
    paths: list[str | Path], sample_limit: int = SAMPLE_LIMIT
) -> dict[str, Any]:
    files = [
        p
        for raw in paths
        for p in (sorted(Path(raw).glob("*.json")) if Path(raw).is_dir() else [Path(raw)])
    ]
    if len(files) == 1:
        return parse_fiat_tr_json(files[0], sample_limit=sample_limit)
    merged: dict[str, Any] = {
        "dataset": "fiat-tr-29bit",
        "files": [p.name for p in files],
        "file_count": len(files),
        "pid_definitions": 0,
        "unique_29bit_ids": set(),
        "request_ids": set(),
        "response_ids": set(),
        "dids": set(),
        "services": set(),
        "headers_raw": set(),
        "sample_pids": [],
    }
    for path in files:
        part = parse_fiat_tr_json(path, sample_limit=sample_limit)
        merged["pid_definitions"] += part["pid_definitions"]
        for key in ("unique_29bit_ids", "request_ids", "response_ids", "dids", "services", "headers_raw"):
            merged[key].update(part[key])
        if len(merged["sample_pids"]) < sample_limit:
            merged["sample_pids"].extend(
                part["sample_pids"][: sample_limit - len(merged["sample_pids"])]
            )
    for key in ("unique_29bit_ids", "request_ids", "response_ids", "dids", "services", "headers_raw"):
        merged[key] = sorted(merged[key])
    merged["grounded"] = {
        "0x18DA10F1": "0x18DA10F1" in merged["unique_29bit_ids"],
        "0x18DAF110": "0x18DAF110" in merged["unique_29bit_ids"],
    }
    return merged


def summarize_inputs(
    *,
    asc_paths: list[str | Path] | None = None,
    candump_paths: list[str | Path] | None = None,
    fiat_tr_paths: list[str | Path] | None = None,
    talking_with_cars_paths: list[str | Path] | None = None,
    fiatcan_paths: list[str | Path] | None = None,
    volvo_paths: list[str | Path] | None = None,
    nissan_leaf_paths: list[str | Path] | None = None,
    dacia_spring_paths: list[str | Path] | None = None,
    bmw_i3_paths: list[str | Path] | None = None,
    sample_limit: int = SAMPLE_LIMIT,
) -> dict[str, Any]:
    summary: dict[str, Any] = {}
    if asc_paths:
        summary["asc"] = summarize_asc_paths(asc_paths, sample_limit=sample_limit)
    if candump_paths:
        summary["candump"] = summarize_candump_paths(
            candump_paths, sample_limit=sample_limit
        )
    if fiat_tr_paths:
        summary["fiat_tr"] = summarize_fiat_tr_paths(
            fiat_tr_paths, sample_limit=sample_limit
        )
    if talking_with_cars_paths:
        summary["talking_with_cars"] = summarize_talking_with_cars_paths(
            talking_with_cars_paths, sample_limit=sample_limit
        )
    if fiatcan_paths:
        summary["fiatcan"] = summarize_fiatcan_paths(
            fiatcan_paths, sample_limit=sample_limit
        )
    if volvo_paths:
        summary["volvo"] = summarize_volvo_csv_paths(
            volvo_paths, sample_limit=sample_limit
        )
    if nissan_leaf_paths:
        summary["nissan_leaf"] = summarize_nissan_leaf_paths(
            nissan_leaf_paths, sample_limit=sample_limit
        )
    if dacia_spring_paths:
        summary["dacia_spring"] = summarize_dacia_putty_paths(
            dacia_spring_paths, sample_limit=sample_limit
        )
    if bmw_i3_paths:
        summary["bmw_i3"] = summarize_bmw_i3_paths(
            bmw_i3_paths, sample_limit=sample_limit
        )
    return summary


def _selftest() -> int:
    errors: list[str] = []
    td_obj = tempfile.TemporaryDirectory(prefix="replay_ecu_selftest_")
    td_path = Path(td_obj.name)
    try:
        root = td_path
        asc = root / "ext.asc"
        asc.write_text(
            "date Tue Apr 7 05:27:30.723 pm 2020\n"
            "base hex  timestamps absolute\n"
            "internal events logged\n"
            "   0.100000 CAN 1 Status:chip status error active\n"
            "   0.200000 1  7E0             Tx   d 8 03 22 F1 90 00 00 00 00  Length = 10 BitCount = 10 ID = 2016\n"
            "   0.300000 1  18DA10F1x  Rx   d 8 03 7E 00 00 00 00 00 00  Length = 10 BitCount = 10 ID = 1\n"
            "   0.400000 1  18DAF110x  Rx   d 8 10 14 62 F1 90 57 50 30  Length = 10 BitCount = 10 ID = 1\n",
            encoding="utf-8",
        )
        asc_sum = summarize_asc_paths([asc], sample_limit=5)
        if asc_sum["messages"] != 3:
            errors.append(f"asc messages={asc_sum['messages']} expected 3")
        if asc_sum["extended_ids"] != ["0x18DA10F1", "0x18DAF110"]:
            errors.append(f"asc extended ids={asc_sum['extended_ids']}")
        if "0xF190" not in asc_sum["dids"]:
            errors.append(f"asc dids={asc_sum['dids']} missing 0xF190")
        if asc_sum["sample_frames"][0]["id"] != "0x7E0":
            errors.append("asc sample frame id mismatch")

        cd = root / "ext.candump"
        cd.write_text(
            "(1495052523.254860) can0 358#0000000000000000\n"
            "(1495052523.354860) can0 18DA10F1#0322F190\n"
            "  can0  18DAF110   [8]  02 7E 00 00 00 00 00 00\n",
            encoding="utf-8",
        )
        cd_sum = summarize_candump_paths([cd], sample_limit=5)
        if cd_sum["messages"] != 3:
            errors.append(f"candump messages={cd_sum['messages']} expected 3")
        if cd_sum["extended_ids"] != ["0x18DA10F1", "0x18DAF110"]:
            errors.append(f"candump extended ids={cd_sum['extended_ids']}")
        if "0xF190" not in cd_sum["dids"]:
            errors.append(f"candump dids={cd_sum['dids']} missing 0xF190")

        fiat = root / "fiat.json"
        fiat.write_text(
            json.dumps(
                {
                    "note": "test",
                    "danardi78_pids": [
                        {
                            "name": "DPF clogging (DA10F1)",
                            "header": "DA10F1",
                            "command": "2218E4",
                        }
                    ],
                    "dpf_monitor_pids": [
                        {
                            "group": "MAIN_PIDS",
                            "name": "OIL_PRESSURE",
                            "header": "0x18DA10F1",
                            "service": "0x22",
                            "did": "0x04B2",
                        }
                    ],
                    "clubalfa_verified_raw_contexts": [
                        {"page": 9, "text": "-> request = 221302"}
                    ],
                }
            ),
            encoding="utf-8",
        )
        fiat_sum = parse_fiat_tr_json(fiat)
        if not fiat_sum["grounded"]["0x18DA10F1"]:
            errors.append("fiat missing 0x18DA10F1")
        if not fiat_sum["grounded"]["0x18DAF110"]:
            errors.append("fiat missing derived 0x18DAF110")
        for did in ("0x18E4", "0x04B2", "0x1302"):
            if did not in fiat_sum["dids"]:
                errors.append(f"fiat missing DID {did}: {fiat_sum['dids']}")
        if fiat_sum["file_count"] != 1:
            errors.append("fiat file_count mismatch")

        # --- talking-with-cars can0 TX/RX log format ---
        twc = root / "twc.log"
        twc.write_text(
            "  can0  TX - -  713   [8]  02 10 03 00 00 00 00 00   '........'\n"
            "  can0  RX - -  77D   [8]  06 50 03 00 32 01 F4 AA   '.P..2...'\n"
            "  can0  RX - -  18DAF128   [8]  05 62 08 80 00 00 00 00   '.b......'\n"
            "this is not a frame line\n"
            "  can0  TX - -  713   [8]  02 ZZ 00 00 00 00 00 00   '........'\n",
            encoding="utf-8",
        )
        twc_sum = summarize_talking_with_cars_paths([twc], sample_limit=5)
        if twc_sum["messages"] != 3:
            errors.append(f"twc messages={twc_sum['messages']} expected 3")
        if twc_sum["extended_ids"] != ["0x18DAF128"]:
            errors.append(f"twc extended ids={twc_sum['extended_ids']}")
        if twc_sum["directions"] != {"RX": 2, "TX": 1}:
            errors.append(f"twc directions={twc_sum['directions']}")
        if "0x0880" not in twc_sum["dids"]:
            errors.append(f"twc dids={twc_sum['dids']} missing 0x0880")
        if twc_sum["malformed_lines"] != 1 or twc_sum["ignored_lines"] != 2:
            errors.append(
                f"twc bad-line summary ignored={twc_sum['ignored_lines']} "
                f"malformed={twc_sum['malformed_lines']}"
            )

        # --- Fiatcan annotated (ts) can0 ID#data format ---
        fiatcan = root / "fiatcan.log"
        fiatcan.write_text(
            "(         0.450024) can0 0E094000#001C00000001\t\t\t\tbody computer wake\n"
            "(1517155327.508190) can0 0E094003#000A\n"
            "File decoded, known messages=1; unknown=0\n"
            "not a trace row\n"
            "(0.1) can0 123#ZZ\n",
            encoding="utf-8",
        )
        fiatcan_sum = summarize_fiatcan_paths([fiatcan], sample_limit=5)
        if fiatcan_sum["messages"] != 2:
            errors.append(f"fiatcan messages={fiatcan_sum['messages']} expected 2")
        if fiatcan_sum["extended_ids"] != ["0x0E094000", "0x0E094003"]:
            errors.append(f"fiatcan extended ids={fiatcan_sum['extended_ids']}")
        if fiatcan_sum["sample_frames"][0]["timestamp"] != "0.450024":
            errors.append("fiatcan timestamp normalization mismatch")
        if fiatcan_sum["malformed_lines"] != 1 or fiatcan_sum["ignored_lines"] != 3:
            errors.append(
                f"fiatcan bad-line summary ignored={fiatcan_sum['ignored_lines']} "
                f"malformed={fiatcan_sum['malformed_lines']}"
            )

        # --- Volvo CSV format ---
        volvo = root / "volvo.csv"
        volvo.write_text(
            "\ufeffTime Stamp,ID,Extended,Dir,Bus,LEN,D1,D2,D3,D4,D5,D6,D7,D8\n"
            "117762809,0110483C,true,Rx,0,8,08,E7,62,00,44,66,FC,52,\n"
            "2,123,false,Tx,0,2,AA,BB,,,,,,\n"
            "3,123,false,Tx,0,2,AA,ZZ,,,,,,\n",
            encoding="utf-8",
        )
        volvo_sum = summarize_volvo_csv_paths([volvo], sample_limit=5)
        if volvo_sum["messages"] != 2:
            errors.append(f"volvo messages={volvo_sum['messages']} expected 2")
        if volvo_sum["extended_ids"] != ["0x0110483C"]:
            errors.append(f"volvo extended ids={volvo_sum['extended_ids']}")
        if volvo_sum["directions"] != {"Rx": 1, "Tx": 1}:
            errors.append(f"volvo directions={volvo_sum['directions']}")
        if volvo_sum["malformed_lines"] != 1:
            errors.append(f"volvo malformed={volvo_sum['malformed_lines']} expected 1")

        # --- Nissan Leaf ParserFlags TSV format ---
        nissan = root / "leaf.log"
        nissan.write_text(
            "ParserFlags\tCh\tCounter\tT/R\tTime\tFlags\tCAN ID\tLen\tData\tParser Name\tdefault\n"
            "1\t0\t1\tRX\t4651298\t\t0x00000120\t4\t0x00 00 02 8f \tDefault Parser\t\n"
            "1\t0\t2\tTX\t4651301\t\t0x0000011a\t1\t0x55 \tDefault Parser\t\n"
            "1\t0\t3\tRX\t4651302\t\t0x00000120\t4\t0x00 00 \tDefault Parser\t\n",
            encoding="utf-8",
        )
        nissan_sum = summarize_nissan_leaf_paths([nissan], sample_limit=5)
        if nissan_sum["messages"] != 2:
            errors.append(f"nissan messages={nissan_sum['messages']} expected 2")
        if nissan_sum["ids"] != ["0x11A", "0x120"]:
            errors.append(f"nissan ids={nissan_sum['ids']}")
        if nissan_sum["directions"] != {"RX": 1, "TX": 1}:
            errors.append(f"nissan directions={nissan_sum['directions']}")
        if nissan_sum["malformed_lines"] != 1:
            errors.append(f"nissan malformed={nissan_sum['malformed_lines']} expected 1")

        # --- Dacia Spring PuTTY format ---
        dacia = root / "dacia.log"
        dacia.write_text(
            "=~=~=~=~=~= PuTTY log 2026.04.03 13:04:27 =~=~=~=~=~=\n"
            "(360.26) RX0 142 [8] 40 6E 3E 73 E1 01 00 00\n"
            "(361.00) RX0 18DADBF1 [8] 03 22 91 C1 00 00 00 00\n"
            "(360.30) RX0 142 [8] 40 6E\n",
            encoding="utf-8",
        )
        dacia_sum = summarize_dacia_putty_paths([dacia], sample_limit=5)
        if dacia_sum["messages"] != 2:
            errors.append(f"dacia messages={dacia_sum['messages']} expected 2")
        if dacia_sum["extended_ids"] != ["0x18DADBF1"]:
            errors.append(f"dacia extended ids={dacia_sum['extended_ids']}")
        if "0x91C1" not in dacia_sum["dids"]:
            errors.append(f"dacia dids={dacia_sum['dids']} missing 0x91C1")
        if dacia_sum["malformed_lines"] != 1:
            errors.append(f"dacia malformed={dacia_sum['malformed_lines']} expected 1")

        # --- BMW i3 PP2CAN format ---
        bmw = root / "i3.log"
        bmw.write_text(
            "Sended messages\n"
            "PP2CAN log file - CANLAB s.r.o. - www.canlab.cz\n"
            ">\t0\t   17:18:39.303:4446.00\tSt\t0x197\t0\t4\t64\tE0\t9E\tC0\t \t \t \t \tp:1\n"
            ">\t1\t   17:18:39.334:2993.00\tSt\t0x18DA10F1\t0\t8\t03\t22\tF1\t90\t00\t00\t00\t00\tp:2\n"
            ">\t2\t   17:18:39.355:2240.00\tSt\t0x112\t0\t4\tFF\t \t \t \tp:1\n",
            encoding="utf-8",
        )
        bmw_sum = summarize_bmw_i3_paths([bmw], sample_limit=5)
        if bmw_sum["messages"] != 2:
            errors.append(f"bmw messages={bmw_sum['messages']} expected 2")
        if bmw_sum["extended_ids"] != ["0x18DA10F1"]:
            errors.append(f"bmw extended ids={bmw_sum['extended_ids']}")
        if "0xF190" not in bmw_sum["dids"]:
            errors.append(f"bmw dids={bmw_sum['dids']} missing 0xF190")
        if bmw_sum["malformed_lines"] != 1:
            errors.append(f"bmw malformed={bmw_sum['malformed_lines']} expected 1")

        # Deterministic output for every new streaming parser.
        repeats = [
            ("twc", summarize_talking_with_cars_paths([twc], sample_limit=5), twc_sum),
            ("fiatcan", summarize_fiatcan_paths([fiatcan], sample_limit=5), fiatcan_sum),
            ("volvo", summarize_volvo_csv_paths([volvo], sample_limit=5), volvo_sum),
            ("nissan", summarize_nissan_leaf_paths([nissan], sample_limit=5), nissan_sum),
            ("dacia", summarize_dacia_putty_paths([dacia], sample_limit=5), dacia_sum),
            ("bmw", summarize_bmw_i3_paths([bmw], sample_limit=5), bmw_sum),
        ]
        for name, again, first in repeats:
            if json.dumps(again, sort_keys=True) != json.dumps(first, sort_keys=True):
                errors.append(f"{name} summary is not deterministic")
    finally:
        td_obj.cleanup()
    if td_path.exists():
        errors.append("selftest temporary directory was not cleaned up")

    out = {
        "selftest": "pass" if not errors else "fail",
        "errors": errors,
    }
    print(json.dumps(out, indent=2, sort_keys=True))
    return 0 if not errors else 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description=(
            "Deterministic audit/replay parser for Vector ASC, candump, Fiat TR "
            "profiles and local real-trace formats."
        )
    )
    parser.add_argument(
        "--asc",
        action="append",
        default=[],
        metavar="PATH",
        help="Vector .asc file or directory (repeatable; also Kia EV6 .asc)",
    )
    parser.add_argument(
        "--candump",
        action="append",
        default=[],
        metavar="PATH",
        help="candump file or directory (repeatable)",
    )
    parser.add_argument(
        "--fiat-tr",
        action="append",
        default=[],
        metavar="PATH",
        help="Fiat TR 29-bit JSON profile file or directory (repeatable)",
    )
    parser.add_argument(
        "--talking-with-cars",
        action="append",
        default=[],
        metavar="PATH",
        help="talking-with-cars can0 TX/RX .log file or directory (repeatable)",
    )
    parser.add_argument(
        "--fiatcan",
        action="append",
        default=[],
        metavar="PATH",
        help="Fiatcan annotated (ts) can0 ID#data .log file or directory (repeatable)",
    )
    parser.add_argument(
        "--volvo",
        action="append",
        default=[],
        metavar="PATH",
        help="Volvo CSV (Time Stamp,ID,Extended,Dir,...) file or directory (repeatable)",
    )
    parser.add_argument(
        "--nissan-leaf",
        action="append",
        default=[],
        metavar="PATH",
        help="Nissan Leaf ParserFlags TSV .log file or directory (repeatable, recursive)",
    )
    parser.add_argument(
        "--dacia-spring",
        action="append",
        default=[],
        metavar="PATH",
        help="Dacia Spring PuTTY (ts) RX0 ID [len] bytes .log file or directory (repeatable)",
    )
    parser.add_argument(
        "--bmw-i3",
        action="append",
        default=[],
        metavar="PATH",
        help="BMW i3 PP2CAN > n time St 0xID dlc bytes .log file or directory (repeatable, recursive)",
    )
    parser.add_argument(
        "--samples", type=int, default=SAMPLE_LIMIT, help="sample frames/PIDs to keep"
    )
    parser.add_argument("--out", metavar="FILE", help="also write JSON summary to FILE")
    parser.add_argument(
        "--selftest", action="store_true", help="run synthetic parser self-tests"
    )
    args = parser.parse_args(argv)

    if args.selftest:
        return _selftest()
    if not (
        args.asc
        or args.candump
        or args.fiat_tr
        or args.talking_with_cars
        or args.fiatcan
        or args.volvo
        or args.nissan_leaf
        or args.dacia_spring
        or args.bmw_i3
    ):
        parser.error(
            "provide at least one trace/profile input "
            "(--asc/--candump/--fiat-tr/--talking-with-cars/--fiatcan/--volvo/"
            "--nissan-leaf/--dacia-spring/--bmw-i3) or --selftest"
        )

    summary = summarize_inputs(
        asc_paths=args.asc or None,
        candump_paths=args.candump or None,
        fiat_tr_paths=args.fiat_tr or None,
        talking_with_cars_paths=args.talking_with_cars or None,
        fiatcan_paths=args.fiatcan or None,
        volvo_paths=args.volvo or None,
        nissan_leaf_paths=args.nissan_leaf or None,
        dacia_spring_paths=args.dacia_spring or None,
        bmw_i3_paths=args.bmw_i3 or None,
        sample_limit=max(0, args.samples),
    )
    text = json.dumps(summary, indent=2, sort_keys=True, ensure_ascii=False) + "\n"
    if args.out:
        Path(args.out).write_text(text, encoding="utf-8")
    sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
