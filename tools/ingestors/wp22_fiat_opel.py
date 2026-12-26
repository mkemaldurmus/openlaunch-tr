#!/usr/bin/env python3
"""WP22-B ingestor: GM/Opel/Vauxhall deep-hunt corpora + Stellantis Alfa/Fiat PROXI docs.

Reads only local, gitignored files under ``data/`` (never writes upstream
``data/`` bytes, never uses the network) and emits a :class:`NormalizedBatch`
following the shared ``tools/ingestors/common.py`` contract.  Every row keeps
``source``, ``license``, ``confidence`` (one of ``ALLOWED_CONFIDENCE``) and
``vehicle_verified=0``.

Sections
--------
GM / Opel (``data/gm/wp22_deep_hunt``):
  * OBDb-VauxhallOpel-Corsa + OBDb-VauxhallOpel-Mokka v3 signalsets:
    286 unique UDS 0x22 command DIDs (``wp22_opel_obdb_did``) and 1,114
    model-scoped signals (557 Corsa + 557 Mokka, ``wp22_opel_obdb_signal``).
  * PabloSoage-opendash ``Identifiers.kt``: 50 GM service 0x1A local
    identifiers in 0x42..0xDE (``wp22_gm_1a_did``).
  * mattatcha-gmlan ``GMLAN_11bit.h`` / ``GMLAN_29bit.h``: 61 + 161 = 222
    hex ``#define`` constants (``wp22_gmlan_header``).
  * sepp89117 Opel Astra H opc3BC_Tech2: request/reply CAN IDs 0x7E0/0x7E8
    (``wp22_opel_astra_h_opc_can``).
  * PNKP237 EHU32 ``CAN.ino``: 12 11-bit MS-CAN frame IDs referenced as
    identifiers / switch cases (``wp22_opel_ehu32_mscan``).
  * ajwilson Corsa D SWC: CAN ID 0x206 (``wp22_opel_corsa_d_swc``).
  * C-X1 CAN_Hacking: Astra J OBD pinout + GMLAN header notes
    (``wp22_opel_astra_j_ref`` manual).

Stellantis (``data/stellantis/wp22_deep_hunt``):
  * ``proxi_community_map_wp22.json``: 22 community PROXI bytes
    (``proxi_community_byte``; intentionally NOT ``proxi_byte``).
  * ludem-alfa-can markdown docs: 26 real docs (``wp22_ludem_alfa_doc``).

Usage::

    python3 -B tools/ingestors/wp22_fiat_opel.py --selftest
    python3 -B tools/ingestors/wp22_fiat_opel.py --json
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )
except (ImportError, ValueError):  # direct script execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "wp22_fiat_opel"
CONF = "imported_unverified"
CONF_FORUM = "forum_reported"

LIC_OBDB = "CC-BY-NC-SA"
LIC_OPENDASH = "GPL-3.0"
LIC_GMLAN_HDR = "unlicensed-public-github"
LIC_SEPP = "unlicensed-public-github"
LIC_EHU32 = "MIT"
LIC_CORSA_D = "unlicensed-public-gitlab"
LIC_ASTRA_J = "GPL-2.0"
LIC_PROXI_FORUM = "public-forum-reference"
LIC_LUDEM = "Custom (see LICENSE.md)"

GM_REL = "gm/wp22_deep_hunt"
STEL_REL = "stellantis/wp22_deep_hunt"

OBDB_MODELS = ("Corsa", "Mokka")
GMLAN_SPECS = (
    ("GMLAN_11bit.h", "gmlan_11bit", 3, "GMLAN 11-bit"),
    ("GMLAN_29bit.h", "gmlan_29bit", 8, "GMLAN 29-bit"),
)

# Human-readable unit names mapped from OBDb v3 fmt.unit tokens.
UNIT_MAP = {
    "kilometersPerHour": "km/h",
    "celsius": "°C",
    "rpm": "rpm",
    "volts": "V",
    "millivolts": "mV",
    "amps": "A",
    "milliamps": "mA",
    "kilowatts": "kW",
    "watts": "W",
    "newtonMeters": "Nm",
    "bars": "bar",
    "percent": "%",
    "seconds": "s",
    "kilometers": "km",
    "kiloohms": "kOhm",
    "kilowattHours": "kWh",
    "scalar": "scalar",
    "unknown": "unknown",
}

EHU32_NAMES = {
    0x201: "Radio button decoder / EHU button events",
    0x206: "Steering wheel buttons",
    0x208: "AC panel button events",
    0x246: "Display (DIS) measurement request",
    0x248: "ECC measurement request",
    0x2C1: "Display ISO-TP flow control frame (prevent update / abort)",
    0x4E8: "Filtered MS-CAN frame (unlabeled in source)",
    0x501: "CD30MP3 sleep notification",
    0x546: "Display measurement blocks",
    0x548: "AC measurement blocks",
    0x6C1: "Radio display update request",
    0x6C8: "ECC present / ISO-TP frame spacing",
}


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------
def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def _rel(data_root: Path, path: Path) -> str:
    return "data/" + path.resolve().relative_to(data_root.resolve()).as_posix()


def _add(
    batch: NormalizedBatch,
    table: str,
    row: dict[str, Any],
    *,
    source: str,
    license: str,
    confidence: str = CONF,
) -> dict[str, Any]:
    return batch.add_row(table, row, source=source, license=license, confidence=confidence)


def _register(
    batch: NormalizedBatch,
    rel: str,
    *,
    kind: str,
    title: str,
    license: str,
    records: int,
    confidence: str = CONF,
    notes: str | None = None,
    url: str | None = None,
) -> None:
    batch.add_source(
        rel,
        kind=kind,
        title=title,
        license=license,
        confidence=confidence,
        records=records,
        notes=notes,
        url=url,
    )


def _fmt_formula(fmt: dict[str, Any]) -> str:
    """Reproduce an OBDb fmt dict as a concise formula string (no eval)."""
    parts: list[str] = []
    if "len" in fmt:
        parts.append(f"len={fmt['len']}")
    if fmt.get("sign"):
        parts.append("signed")
    if "mul" in fmt:
        parts.append(f"mul={fmt['mul']}")
    if "div" in fmt:
        parts.append(f"div={fmt['div']}")
    if "add" in fmt:
        parts.append(f"add={fmt['add']}")
    if "min" in fmt:
        parts.append(f"min={fmt['min']}")
    if "max" in fmt:
        parts.append(f"max={fmt['max']}")
    if "bix" in fmt:
        parts.append(f"bix={fmt['bix']}")
    if "blsb" in fmt:
        parts.append(f"blsb={fmt['blsb']}")
    if "unit" in fmt:
        parts.append(f"unit={fmt['unit']}")
    return "; ".join(parts) or "raw"


def _human_unit(token: Any) -> str | None:
    if token is None:
        return None
    s = str(token)
    return UNIT_MAP.get(s, s)


def _num_text(value: Any) -> str | None:
    if value is None:
        return None
    if isinstance(value, bool):
        return "true" if value else "false"
    return str(value)


# ---------------------------------------------------------------------------
# 1. OBDb Vauxhall/Opel Corsa + Mokka signalsets v3
# ---------------------------------------------------------------------------
def _ingest_obdb(batch: NormalizedBatch, root: Path) -> None:
    base = root / GM_REL
    loaded: dict[str, dict[str, Any]] = {}
    paths: dict[str, Path] = {}
    rels: dict[str, str] = {}
    for model in OBDB_MODELS:
        p = base / f"OBDb-VauxhallOpel-{model}" / "signalsets" / "v3" / "default.json"
        if not p.is_file():
            continue
        try:
            data = json.loads(_read_text(p))
        except (ValueError, TypeError):
            continue
        loaded[model] = data
        paths[model] = p
        rels[model] = _rel(root, p)
    if not loaded:
        return

    # Per-DID aggregation (Corsa is the primary DID row source; both models'
    # commands/signals are aggregated into each unique DID row).
    did_agg: dict[str, dict[str, Any]] = {}
    seen_signal_ids: Counter[str] = Counter()
    signal_counts: dict[str, int] = {}

    for model in OBDB_MODELS:
        data = loaded.get(model)
        if not data:
            continue
        model_key = model.lower()
        model_signal_count = 0
        for command in data.get("commands") or []:
            if not isinstance(command, dict):
                continue
            cmd = command.get("cmd") or {}
            if "22" not in cmd:
                continue
            did = str(cmd.get("22") or "").strip().upper()
            if not did:
                continue
            signals = [s for s in (command.get("signals") or []) if isinstance(s, dict)]
            agg = did_agg.setdefault(
                did,
                {
                    "models": [],
                    "commands": defaultdict(list),
                    "signals": defaultdict(list),
                    "first_command": None,
                    "first_command_model": None,
                    "preview": [],
                },
            )
            if model not in agg["models"]:
                agg["models"].append(model)
            agg["commands"][model].append(command)
            agg["signals"][model].extend(signals)
            if agg["first_command"] is None:
                agg["first_command"] = command
                agg["first_command_model"] = model

            hdr = command.get("hdr")
            rax = command.get("rax")
            fcm1 = command.get("fcm1")
            freq = command.get("freq")
            dbgfilter = command.get("dbgfilter")
            for sig in signals:
                raw_sid = str(sig.get("id") or "").strip()
                if not raw_sid:
                    continue
                base_id = f"22{did}:{raw_sid.upper()}"
                seen_signal_ids[base_id] += 1
                ident = base_id if seen_signal_ids[base_id] == 1 else f"{base_id}:{seen_signal_ids[base_id]}"
                fmt = sig.get("fmt") if isinstance(sig.get("fmt"), dict) else {}
                formula = _fmt_formula(fmt)
                unit_token = fmt.get("unit")
                unit_h = _human_unit(unit_token)
                sig_path = sig.get("path")
                description = f"{model} / {sig_path or 'Uncategorized'}: {formula}"
                extra: dict[str, Any] = {
                    "format": "opel_obdb_v3_signal",
                    "model": model_key,
                    "signal_id": raw_sid,
                    "path": sig_path,
                    "suggestedMetric": sig.get("suggestedMetric"),
                    "fmt": fmt,
                    "cmd": cmd,
                    "freq": freq,
                    "fcm1": fcm1,
                    "hdr": hdr,
                    "rax": rax,
                }
                if dbgfilter:
                    extra["dbgfilter"] = dbgfilter
                row = {
                    "kind": "wp22_opel_obdb_signal",
                    "identifier": ident.upper(),
                    "name": str(sig.get("name") or raw_sid),
                    "description": description,
                    "brand": "opel",
                    "scope": model_key,
                    "header": hdr,
                    "ecu": rax,
                    "unit": unit_h,
                    "formula": formula,
                    "min_value": _num_text(fmt.get("min")),
                    "max_value": _num_text(fmt.get("max")),
                    "aliases": [],
                    "extra": extra,
                }
                _add(batch, "dids_pids", row, source=rels[model], license=LIC_OBDB)
                model_signal_count += 1
                if len(agg["preview"]) < 8:
                    agg["preview"].append(
                        {
                            "model": model_key,
                            "signal_id": raw_sid,
                            "name": sig.get("name"),
                            "path": sig_path,
                            "unit": unit_h,
                            "formula": formula,
                        }
                    )
        signal_counts[model_key] = model_signal_count

    # One row per unique UDS 0x22 DID across both models.
    corsa_rel = rels.get("Corsa") or next(iter(rels.values()))
    command_counts: dict[str, int] = {}
    total_cmds = 0
    for model in OBDB_MODELS:
        if model in loaded:
            n_cmd = sum(
                1
                for c in (loaded[model].get("commands") or [])
                if isinstance(c, dict) and "22" in (c.get("cmd") or {})
            )
            command_counts[model.lower()] = n_cmd
            total_cmds += n_cmd
    did_signal_counts: dict[str, dict[str, int]] = {}
    for did, agg in did_agg.items():
        did_signal_counts[did] = {
            model.lower(): len(agg["signals"].get(model, [])) for model in OBDB_MODELS if model in loaded
        }

    did_rows = 0
    for did in sorted(did_agg):
        agg = did_agg[did]
        first_cmd = agg["first_command"] or {}
        first_signals = [s for s in (first_cmd.get("signals") or []) if isinstance(s, dict)]
        primary_sig = first_signals[0] if first_signals else {}
        name = str(primary_sig.get("name") or (first_cmd.get("name") or "") or f"UDS DID 0x{did}")
        first_fmt = primary_sig.get("fmt") if isinstance(primary_sig.get("fmt"), dict) else {}
        formula = _fmt_formula(first_fmt) if first_fmt else None
        models_present = [m for m in OBDB_MODELS if m in agg["models"]]
        cmd_counts = {
            m.lower(): len(agg["commands"].get(m, [])) for m in models_present
        }
        sig_counts = {
            m.lower(): len(agg["signals"].get(m, [])) for m in models_present
        }
        total_sigs = sum(sig_counts.values())
        cmd_total_for_did = sum(cmd_counts.values())
        description = (
            f"UDS 0x22 DID 0x{did} in Vauxhall/Opel OBDb v3 signalsets for "
            f"{' & '.join(models_present)}: {cmd_total_for_did} command(s), "
            f"{total_sigs} model-scoped signal(s) "
            f"({', '.join(f'{m} {cmd_counts.get(m.lower(), 0)} cmd/{sig_counts.get(m.lower(), 0)} sig' for m in models_present)})."
        )
        extra = {
            "format": "opel_obdb_v3",
            "did": did,
            "models": models_present,
            "command_counts": cmd_counts,
            "signal_counts": sig_counts,
            "hdr": first_cmd.get("hdr"),
            "rax": first_cmd.get("rax"),
            "fcm1": first_cmd.get("fcm1"),
            "freq": first_cmd.get("freq"),
            "signals_preview": agg["preview"],
            "source_files": [rels[m] for m in models_present if m in rels],
            "model_command_totals": command_counts,
            "model_signal_totals": signal_counts,
        }
        if first_cmd.get("dbgfilter"):
            extra["dbgfilter"] = first_cmd.get("dbgfilter")
        row = {
            "kind": "wp22_opel_obdb_did",
            "identifier": f"22{did}".upper(),
            "name": name,
            "description": description,
            "brand": "opel",
            "scope": "obdb_corsa_mokka",
            "header": first_cmd.get("hdr"),
            "ecu": first_cmd.get("rax"),
            "formula": formula,
            "aliases": ["vauxhall", "opel"],
            "extra": extra,
        }
        _add(batch, "dids_pids", row, source=corsa_rel, license=LIC_OBDB)
        did_rows += 1

    # Register both source JSON files with positive record counts.
    for model in OBDB_MODELS:
        if model not in rels:
            continue
        p = paths[model]
        n_cmds = len(loaded[model].get("commands") or [])
        n_sigs = sum(
            len(c.get("signals") or []) for c in (loaded[model].get("commands") or []) if isinstance(c, dict)
        )
        records = (did_rows if model == "Corsa" else 0) + signal_counts.get(model.lower(), 0)
        _register(
            batch,
            rels[model],
            kind="obdb_v3_signalset",
            title=f"OBDb Vauxhall/Opel {model} signalset v3 default.json",
            license=LIC_OBDB,
            records=max(records, n_cmds + n_sigs),
            notes=(
                f"UDS 0x22 signalset v3: {n_cmds} commands, {n_sigs} signals; "
                f"286 unique DIDs across Corsa+Mokka; primary DID source={corsa_rel}."
            ),
        )
    batch.stats["obdb"] = {
        "did_rows": did_rows,
        "signal_rows": sum(signal_counts.values()),
        "signal_counts": signal_counts,
        "commands": command_counts,
    }


# ---------------------------------------------------------------------------
# 2. PabloSoage-opendash Identifiers.kt (GM service 0x1A local DIDs)
# ---------------------------------------------------------------------------
_IDENT_ENTRY_RE = re.compile(
    r'Entry\(\s*(0x[0-9A-Fa-f]+)\s*,\s*"((?:[^"\\]|\\.)*)"\s*,\s*Shape\.([A-Za-z0-9_]+)\s*\)'
)


def _ingest_opendash(batch: NormalizedBatch, root: Path) -> None:
    p = (
        root
        / GM_REL
        / "PabloSoage-opendash"
        / "android"
        / "src"
        / "main"
        / "java"
        / "com"
        / "varuna"
        / "opendash"
        / "obd"
        / "Identifiers.kt"
    )
    if not p.is_file():
        return
    txt = _read_text(p)
    rel = _rel(root, p)
    entries: list[tuple[int, str, str]] = []
    for m in _IDENT_ENTRY_RE.finditer(txt):
        local_id = int(m.group(1), 16)
        label = m.group(2).replace('\\"', '"').replace("\\\\", "\\").strip()
        shape = m.group(3).strip().upper()
        # Local GM 0x1A identifiers only; skip the 28 UDS 0xF1xx entries.
        if not (0x42 <= local_id <= 0xDE):
            continue
        entries.append((local_id, label, shape))

    for local_id, label, shape in entries:
        row = {
            "kind": "wp22_gm_1a_did",
            "identifier": f"1A{local_id:02X}",
            "name": label,
            "description": f"GM service 0x1A local identifier 0x{local_id:02X} ({shape})",
            "brand": "opel",
            "scope": "gmw3110_1a",
            "header": "1A",
            "formula": shape,
            "aliases": ["vauxhall", "gm"],
            "extra": {
                "format": "gm_opendash_1a",
                "local_id": f"0x{local_id:02X}",
                "local_id_int": local_id,
                "shape": shape,
                "service": "0x1A",
            },
        }
        _add(batch, "dids_pids", row, source=rel, license=LIC_OPENDASH)
    _register(
        batch,
        rel,
        kind="opendash_identifiers_kt",
        title="PabloSoage/opendash Identifiers.kt (GM 0x1A local identifiers)",
        license=LIC_OPENDASH,
        records=len(entries),
        notes="50 GM 0x1A local identifiers (0x42..0xDE); 28 UDS 0xF1xx entries intentionally skipped.",
    )
    batch.stats["opendash"] = {"rows": len(entries)}


# ---------------------------------------------------------------------------
# 3. mattatcha-gmlan header constants
# ---------------------------------------------------------------------------
_GMLAN_DEFINE_RE = re.compile(
    r"^[ \t]*#define[ \t]+(GMLAN_[A-Za-z0-9_]+)[ \t]+(0x[0-9A-Fa-f]+)\b"
)


def _ingest_gmlan_headers(batch: NormalizedBatch, root: Path) -> None:
    base = root / GM_REL / "mattatcha-gmlan"
    totals: dict[str, int] = {}
    for filename, scope, width, bus in GMLAN_SPECS:
        p = base / filename
        if not p.is_file():
            continue
        rel = _rel(root, p)
        count = 0
        for line in _read_text(p).splitlines():
            m = _GMLAN_DEFINE_RE.match(line)
            if not m:
                continue
            macro, value_hex = m.group(1), m.group(2)
            value = int(value_hex, 16)
            ident = f"{value:0{width}X}"
            row = {
                "kind": "wp22_gmlan_header",
                "identifier": ident,
                "name": macro,
                "bus": bus,
                "dlc": None,
                "content": line.strip(),
                "brand": "gm",
                "scope": scope,
                "extra": {
                    "macro": macro,
                    "value_hex": f"0x{value:X}",
                    "format": "gmlan_header",
                    "source_file": filename,
                },
            }
            _add(batch, "can_messages", row, source=rel, license=LIC_GMLAN_HDR)
            count += 1
        totals[scope] = count
        _register(
            batch,
            rel,
            kind="gmlan_header_constants",
            title=f"mattatcha/gmlan {filename}",
            license=LIC_GMLAN_HDR,
            records=count,
            notes=f"{count} hex GMLAN_* #define constants (header guard excluded).",
        )
    batch.stats["gmlan_headers"] = totals


# ---------------------------------------------------------------------------
# 4. sepp89117 Opel Astra H opc3BC_Tech2.ino
# ---------------------------------------------------------------------------
_ASTRA_H_DEFINE_RE = re.compile(
    r"^\s*#define\s+(CANID_(?:REQUEST|REPLY))\s+(0x[0-9A-Fa-f]+)\b"
)


def _ingest_astra_h(batch: NormalizedBatch, root: Path) -> None:
    p = (
        root
        / GM_REL
        / "sepp89117-Opel-Astra-H-opc-CAN-Gauge"
        / "opc3BC_Tech2"
        / "opc3BC_Tech2.ino"
    )
    if not p.is_file():
        return
    txt = _read_text(p)
    rel = _rel(root, p)
    found: dict[str, tuple[str, int, str]] = {}
    for lineno, line in enumerate(txt.splitlines(), 1):
        m = _ASTRA_H_DEFINE_RE.match(line)
        if m:
            macro, val = m.group(1), m.group(2)
            found.setdefault(macro, (val.upper().replace("0X", "0x"), lineno, line.strip()))
    if not found:
        return

    protocol_notes = {
        "hscan_baud": 500000,
        "obd_pins": [6, 14],
        "dtc_read_services": ["0x21", "0x1A", "0xA9"],
        "dtc_clear_services": ["0x04", "0x14"],
        "tester_present_keepalive": "0x3E",
        "observed_in_source": {
            "connect_init": "0x20",
            "data_monitor_list": "0xAA",
            "read_dtc": "0xA9",
            "clear_dtc": "0x04",
            "heartbeat": "0x3E",
        },
    }
    specs = (
        ("CANID_REQUEST", "tx", "ECU diagnostic request (Tx)"),
        ("CANID_REPLY", "rx", "ECU diagnostic reply (Rx)"),
    )
    rows = 0
    for macro, direction, name in specs:
        if macro not in found:
            continue
        val, lineno, rawline = found[macro]
        ident = f"{int(val, 16):03X}"
        if direction == "tx":
            content = (
                f"{rawline} | HSCAN 500 kBaud (OBD pins 6/14); request channel 0x{ident}. "
                "Observed sendEcuData services in opc3BC_Tech2.ino: 0x20 connect/init, "
                "0xAA data-monitor/list config, 0xA9 read DTC, 0x04 clear DTC, 0x3E heartbeat "
                "(TesterPresent keepalive). Documented KWP/GMLAN DTC read services "
                "0x21/0x1A/0xA9; DTC clear 0x04/0x14; keepalive 0x3E."
            )
        else:
            content = (
                f"{rawline} | HSCAN 500 kBaud (OBD pins 6/14); ECU response channel 0x{ident}. "
                "Used by handleDataMsg (CANID_REPLY) and FIFO filter; answers 0x20 connect "
                "and 0x3E heartbeat (buf[1] == 0x7E response)."
            )
        extra = {
            "format": "opel_astra_h_opc_can",
            "macro": macro,
            "source_line": lineno,
            "define": rawline,
            "direction": direction,
            "hscan_baud": 500000,
            "obd_pins": [6, 14],
            "protocol_notes": protocol_notes,
        }
        row = {
            "kind": "wp22_opel_astra_h_opc_can",
            "identifier": ident,
            "name": name,
            "bus": "HSCAN 500 kbps",
            "dlc": None,
            "content": content,
            "brand": "opel",
            "scope": "astra_h_opc",
            "extra": extra,
        }
        _add(batch, "can_messages", row, source=rel, license=LIC_SEPP)
        rows += 1
    _register(
        batch,
        rel,
        kind="opel_astra_h_opc_ino",
        title="sepp89117 Opel Astra H OPC CAN gauge (opc3BC_Tech2.ino)",
        license=LIC_SEPP,
        records=rows,
        notes="CANID_REQUEST 0x7E0 / CANID_REPLY 0x7E8 plus protocol notes from source.",
    )
    batch.stats["astra_h_opc"] = {"rows": rows}


# ---------------------------------------------------------------------------
# 5. PNKP237 EHU32 CAN.ino frame identifiers
# ---------------------------------------------------------------------------
def _ingest_ehu32(batch: NormalizedBatch, root: Path) -> None:
    p = root / GM_REL / "PNKP237-EHU32" / "src" / "CAN.ino"
    if not p.is_file():
        return
    txt = _read_text(p)
    rel = _rel(root, p)
    ids: dict[int, dict[str, Any]] = {}

    def _note(fid: int, lineno: int, line: str) -> None:
        item = ids.setdefault(fid, {"lines": [], "comments": []})
        item["lines"].append(lineno)
        s = line.strip()
        if s and s not in item.setdefault("raw", []):
            item["raw"].append(s[:300])
        if "//" in line:
            comment = line.split("//", 1)[1].strip()
            if comment and comment not in item["comments"]:
                item["comments"].append(comment[:200])

    for lineno, line in enumerate(txt.splitlines(), 1):
        for m in re.finditer(r"\.identifier\s*=\s*(0x[0-9A-Fa-f]{3})\b", line):
            _note(int(m.group(1), 16), lineno, line)
        if "case " in line:
            for m in re.finditer(r"\bcase\s+(0x[0-9A-Fa-f]{3})\s*:", line):
                _note(int(m.group(1), 16), lineno, line)
    # Keep only genuine 11-bit frame IDs (drop nothing here; all are <= 0x7FF).
    ids = {fid: item for fid, item in ids.items() if 0 <= fid <= 0x7FF}

    for fid in sorted(ids):
        item = ids[fid]
        ident = f"{fid:03X}"
        name = EHU32_NAMES.get(fid, f"MS-CAN frame 0x{ident}")
        raw_lines = item.get("raw") or []
        content_parts = []
        if raw_lines:
            content_parts.append(" | ".join(raw_lines[:2]))
        if item["comments"]:
            content_parts.append("; ".join(item["comments"][:2]))
        content = " // ".join(content_parts) or f"CAN frame ID 0x{ident} in CAN.ino"
        row = {
            "kind": "wp22_opel_ehu32_mscan",
            "identifier": ident,
            "name": name,
            "bus": "MS-CAN 95.2 kbps",
            "dlc": None,
            "content": content,
            "brand": "opel",
            "scope": "astra_corsa_zafira_mscan",
            "extra": {
                "format": "opel_ehu32_mscan",
                "source_line": item["lines"][0] if item["lines"] else None,
                "lines": sorted(set(item["lines"])),
                "comments": item["comments"][:3],
            },
        }
        _add(batch, "can_messages", row, source=rel, license=LIC_EHU32)
    _register(
        batch,
        rel,
        kind="opel_ehu32_can_ino",
        title="PNKP237/EHU32 src/CAN.ino (MS-CAN frame identifiers)",
        license=LIC_EHU32,
        records=len(ids),
        notes="11-bit CAN identifiers referenced as twai identifiers / switch cases in CAN.ino.",
    )
    batch.stats["ehu32"] = {"rows": len(ids), "ids": [f"{x:03X}" for x in sorted(ids)]}


# ---------------------------------------------------------------------------
# 6. ajwilson Corsa D SWC
# ---------------------------------------------------------------------------
def _ingest_corsa_d_swc(batch: NormalizedBatch, root: Path) -> None:
    p = root / GM_REL / "ajwilson-corsa-d-swc" / "corsa-d-swc.ino"
    if not p.is_file():
        return
    txt = _read_text(p)
    rel = _rel(root, p)
    m = re.search(r"#define\s+CAN_ID_SWC\s+\(?\s*(0x[0-9A-Fa-f]+)\s*\)?", txt)
    if not m:
        return
    swc_id = int(m.group(1), 16)
    ident = f"{swc_id:03X}"
    baud_m = re.search(r"#define\s+CAN_BAUD_RATE\s+\(?\s*([A-Za-z0-9_]+)\s*\)?", txt)
    press_m = re.search(r"#define\s+SWC_PRESS\s+\(?\s*(\d+)\s*\)?", txt)
    release_m = re.search(r"#define\s+SWC_RELEASE\s+\(?\s*(\d+)\s*\)?", txt)
    buttons: dict[str, str] = {}
    for bm in re.finditer(
        r'case\s+(0x[0-9A-Fa-f]+)\s*:\s*\n\s*Serial\.println\("([^"]+)"\)', txt
    ):
        buttons[f"0x{int(bm.group(1), 16):02X}"] = bm.group(2).strip()
    line_no = None
    for i, line in enumerate(txt.splitlines(), 1):
        if "CAN_ID_SWC" in line and "#define" in line:
            line_no = i
            break
    content = (
        f"CAN ID 0x{ident} on MS-CAN (95 kbps): byte 0 = pressed(1)/released(0); "
        "byte 1 = button id (0x81 mode/phone, 0x82 phone down, 0x83 seek change, "
        "0x84 seek press, 0x91 up, 0x92 down, 0x93 volume); byte 2 = hold repeat count "
        "(for seek/volume 1=up, 255=down)."
    )
    row = {
        "kind": "wp22_opel_corsa_d_swc",
        "identifier": ident,
        "name": "Steering wheel controls (SWC)",
        "bus": "MS-CAN 95.2 kbps",
        "dlc": None,
        "content": content,
        "brand": "opel",
        "scope": "corsa_d_mscan",
        "extra": {
            "format": "opel_corsa_d_swc",
            "macro": "CAN_ID_SWC",
            "source_line": line_no,
            "baud_macro": baud_m.group(1) if baud_m else None,
            "swc_press": int(press_m.group(1)) if press_m else 1,
            "swc_release": int(release_m.group(1)) if release_m else 0,
            "buttons": buttons,
        },
    }
    _add(batch, "can_messages", row, source=rel, license=LIC_CORSA_D)
    _register(
        batch,
        rel,
        kind="opel_corsa_d_swc_ino",
        title="ajwilson/corsa-d-swc corsa-d-swc.ino",
        license=LIC_CORSA_D,
        records=1,
        notes="CAN_ID_SWC 0x206 parse; SWC press/release byte notes.",
    )
    batch.stats["corsa_d_swc"] = {"rows": 1, "identifier": ident}


# ---------------------------------------------------------------------------
# 7. C-X1 CAN_Hacking Astra J OBD reference + gmlan.py header notes
# ---------------------------------------------------------------------------
def _parse_pin_table(md: str) -> list[dict[str, Any]]:
    pins: list[dict[str, Any]] = []
    for line in md.splitlines():
        s = line.strip()
        if not s.startswith("|") or not s.endswith("|"):
            continue
        cells = [c.strip() for c in s.strip("|").split("|")]
        if len(cells) < 3:
            continue
        if not re.fullmatch(r"\d+", cells[0]):
            continue
        pins.append({"pin": int(cells[0]), "function": cells[1], "speed": cells[2]})
    return pins


def _gmlan_py_fields(py_text: str) -> dict[str, Any]:
    fields: dict[str, Any] = {}
    for m in re.finditer(
        r"self\.(\w+)\s*=\s*int\(header_bin\[(\d+):(\d+)\],\s*2\)", py_text
    ):
        name, start, end = m.group(1), int(m.group(2)), int(m.group(3))
        fields[name] = {"start_bit": start, "end_bit": end, "width": end - start}
    return fields


def _ingest_astra_j(batch: NormalizedBatch, root: Path) -> None:
    base = root / GM_REL / "C-X1-CAN_Hacking"
    p = base / "ASTRA_J_OBD.md"
    if not p.is_file():
        return
    md = _read_text(p)
    rel = _rel(root, p)
    pins = _parse_pin_table(md)
    checked = [p for p in pins if p["function"].lower() != "not checked"]

    def _pins_matching(substr: str) -> list[dict[str, Any]]:
        return [p for p in pins if substr.lower() in p["function"].lower()]

    sw = _pins_matching("Single Wire")
    ms = _pins_matching("Medium Speed")
    hs = _pins_matching("High Speed")
    bus_pins = {
        "sw_can": {
            "pins": [p["pin"] for p in sw],
            "speed": sw[0]["speed"] if sw else None,
            "function": sw[0]["function"] if sw else None,
        },
        "ms_can": {
            "pins": [p["pin"] for p in ms],
            "speed": ms[0]["speed"] if ms else None,
            "function": ms[0]["function"] if ms else None,
        },
        "hs_can": {
            "pins": [p["pin"] for p in hs],
            "speed": hs[0]["speed"] if hs else None,
            "function": hs[0]["function"] if hs else None,
        },
    }
    extra: dict[str, Any] = {
        "format": "opel_astra_j_obd_pinout",
        "pins": pins,
        "checked_pins": checked,
        "bus_pins": bus_pins,
    }

    gmlan_p = base / "python_tools" / "gmlan.py"
    gmlan_rel = None
    if gmlan_p.is_file():
        gmlan_txt = _read_text(gmlan_p)
        fields = _gmlan_py_fields(gmlan_txt)
        if fields:
            gmlan_rel = _rel(root, gmlan_p)
            extra["gmlan_py"] = {
                "path": gmlan_rel,
                "class": "GMLanHeader29",
                "bit_fields": fields,
                "note": "29-bit GMLAN header unpacking: unused/priority/arbitration/ecu_send_id.",
            }
            _register(
                batch,
                gmlan_rel,
                kind="opel_gmlan_py_reference",
                title="C-X1-CAN_Hacking python_tools/gmlan.py (GMLanHeader29 bitfields)",
                license=LIC_ASTRA_J,
                records=1,
                notes="Referenced in wp22_opel_astra_j_ref extra (bitfield packing notes; no CAN IDs).",
            )

    title = "Opel/Vauxhall Astra J OBD-II pinout & CAN bus notes"
    for line in md.splitlines():
        s = line.strip()
        if s.startswith("#"):
            title = s.lstrip("#").strip() or title
            break
    content = md[:200_000].strip()
    row = {
        "kind": "wp22_opel_astra_j_ref",
        "identifier": "ASTRA_J_OBD",
        "title": title,
        "path": rel,
        "chars": len(content),
        "keywords": {
            "opel": True,
            "vauxhall": True,
            "astra": True,
            "obd": True,
            "can": True,
            "gmlan": True,
            "pinout": True,
        },
        "content": content,
        "brand": "opel",
        "scope": "astra_j",
        "extra": extra,
    }
    _add(batch, "manuals", row, source=rel, license=LIC_ASTRA_J)
    _register(
        batch,
        rel,
        kind="opel_astra_j_obd_md",
        title="C-X1-CAN_Hacking ASTRA_J_OBD.md",
        license=LIC_ASTRA_J,
        records=1,
        notes="Astra J OBD pinout (pin1 SW-CAN 33k, pin3/11 MS-CAN 125k, pin6/14 HS-CAN 500k).",
    )
    batch.stats["astra_j_ref"] = {
        "rows": 1,
        "pins": len(pins),
        "bus_pins": bus_pins,
        "gmlan_py": bool(gmlan_rel),
    }


# ---------------------------------------------------------------------------
# 8. Stellantis WP22 community PROXI bytes
# ---------------------------------------------------------------------------
def _parse_bit_mask(bit_range: str) -> str | None:
    s = (bit_range or "").strip().lower()
    if s == "full byte":
        return "0xFF"
    m = re.fullmatch(r"bits?\s+(\d+)\s*-\s*(\d+)(?:\s*\(.*\))?", s)
    if m:
        a, b = int(m.group(1)), int(m.group(2))
        if a > b:
            a, b = b, a
        mask = 0
        for bit in range(a, b + 1):
            mask |= 1 << bit
        return f"0x{mask:02X}"
    m = re.fullmatch(r"bit\s+(\d+)(?:\s*\(.*\))?", s)
    if m:
        bit = int(m.group(1))
        return f"0x{1 << bit:02X}"
    return None


def _ingest_proxi_community(batch: NormalizedBatch, root: Path) -> None:
    p = root / STEL_REL / "proxi_community_map_wp22.json"
    if not p.is_file():
        return
    try:
        data = json.loads(_read_text(p))
    except (ValueError, TypeError):
        return
    entries = data.get("entries") if isinstance(data, dict) else None
    if not isinstance(entries, list):
        return
    rel = _rel(root, p)
    seen: Counter[str] = Counter()
    counts: Counter[str] = Counter()
    for idx, entry in enumerate(entries):
        if not isinstance(entry, dict):
            continue
        brand = str(entry.get("brand") or "unknown").strip().lower()
        models = [str(m) for m in (entry.get("models") or []) if str(m).strip()]
        platform = "/".join(models) or brand
        try:
            byte_index = int(entry.get("byte_index"))
        except (TypeError, ValueError):
            byte_index = None
        bit_range = str(entry.get("bit_range") or "").strip()
        base_ident = f"COMMUNITY_{brand.upper()}_BYTE_{byte_index}".upper()
        seen[base_ident] += 1
        ident = base_ident
        if seen[base_ident] > 1:
            slug = re.sub(r"[^A-Z0-9]+", "_", bit_range.upper()).strip("_") or f"{seen[base_ident]}"
            ident = f"{base_ident}_{slug}"
            bump = 2
            while seen[ident]:
                ident = f"{base_ident}_{slug}_{bump}"
                bump += 1
            seen[ident] += 1
        feature = str(entry.get("feature") or f"PROXI byte {byte_index}")
        values = entry.get("values") if isinstance(entry.get("values"), dict) else {}
        source_url = entry.get("source")
        extra = {
            "format": "proxi_community_wp22",
            "entry_index": idx,
            "models": models,
            "bit_range": bit_range,
            "source_url": source_url,
            "confidence": CONF_FORUM,
            "source_confidence": entry.get("confidence"),
            "byte_index": byte_index,
        }
        row = {
            "kind": "proxi_community_byte",
            "identifier": ident,
            "brand": brand,
            "platform": platform,
            "scope": "proxi_community_wp22",
            "byte_index": byte_index,
            "bit_mask": _parse_bit_mask(bit_range),
            "feature": feature,
            "values_json": values,
            "notes": f"{bit_range}; models: {', '.join(models)}" if bit_range else f"models: {', '.join(models)}",
            "aliases": [],
            "extra": extra,
        }
        _add(
            batch,
            "proxi_coding",
            row,
            source=rel,
            license=str(entry.get("license") or LIC_PROXI_FORUM),
            confidence=CONF_FORUM,
        )
        counts[brand] += 1
    _register(
        batch,
        rel,
        kind="proxi_community_map_json",
        title="Stellantis WP22 community PROXI byte map (Giulia/Stelvio + Fiat/Abarth)",
        license=LIC_PROXI_FORUM,
        confidence=CONF_FORUM,
        records=sum(counts.values()),
        notes="22 forum-reported PROXI bytes (12 Alfa Romeo, 10 Fiat); distinct kind proxi_community_byte.",
    )
    batch.stats["proxi_community"] = {
        "rows": sum(counts.values()),
        "by_brand": dict(counts),
    }


# ---------------------------------------------------------------------------
# 9. ludem-alfa-can markdown docs
# ---------------------------------------------------------------------------
def _ingest_ludem_docs(batch: NormalizedBatch, root: Path) -> None:
    base = root / STEL_REL / "ludem-alfa-can"
    if not base.is_dir():
        return
    md_paths = sorted(
        p
        for p in base.rglob("*.md")
        if p.is_file() and ".git" not in p.relative_to(base).parts
    )
    rows = 0
    for p in md_paths:
        rel_in_repo = p.relative_to(base).as_posix()
        rel = _rel(root, p)
        txt = _read_text(p)
        content = txt[:200_000].strip()
        title = None
        for line in content.splitlines():
            s = line.strip()
            if s.startswith("#"):
                title = s.lstrip("#").strip()
                if title:
                    break
        if not title:
            title = p.name
        ident = re.sub(r"[^A-Z0-9/._-]+", "_", rel_in_repo.upper()).strip("_")
        row = {
            "kind": "wp22_ludem_alfa_doc",
            "identifier": ident,
            "title": title,
            "path": rel,
            "chars": len(content),
            "keywords": {
                "giulia": True,
                "alfa": True,
                "can": True,
                "multiecuscan": True,
            },
            "content": content,
            "brand": "alfaromeo",
            "scope": "giulia_952",
            "extra": {
                "format": "ludem_alfa_can_markdown",
                "repo": "ludem-alfa-can",
                "rel_path": rel_in_repo,
                "license_file": "LICENSE.md",
            },
        }
        _add(batch, "manuals", row, source=rel, license=LIC_LUDEM)
        _register(
            batch,
            rel,
            kind="ludem_alfa_can_markdown",
            title=title,
            license=LIC_LUDEM,
            records=1,
            notes=f"ludem-alfa-can markdown doc ({rel_in_repo}); personal non-commercial license.",
        )
        rows += 1
    batch.stats["ludem_docs"] = {"rows": rows}


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    """Ingest WP22-B GM/Opel + Stellantis Fiat/Alfa local corpora."""
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    _ingest_obdb(batch, root)
    _ingest_opendash(batch, root)
    _ingest_gmlan_headers(batch, root)
    _ingest_astra_h(batch, root)
    _ingest_ehu32(batch, root)
    _ingest_corsa_d_swc(batch, root)
    _ingest_astra_j(batch, root)
    _ingest_proxi_community(batch, root)
    _ingest_ludem_docs(batch, root)
    return batch


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _by_kind(batch: NormalizedBatch, table: str, kind: str) -> list[dict[str, Any]]:
    return [r for r in batch.rows[table] if r.get("kind") == kind]


def _index(rows: list[dict[str, Any]], ident: str) -> dict[str, Any]:
    for r in rows:
        if r["identifier"] == ident:
            return r
    raise AssertionError(f"missing identifier {ident!r}")


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    dids = batch.rows["dids_pids"]
    can = batch.rows["can_messages"]
    proxi = batch.rows["proxi_coding"]
    manuals = batch.rows["manuals"]

    # --- provenance + non-empty required fields across every row ----------
    assert batch.sources, "no sources registered"
    for rel, src in batch.sources.items():
        assert rel.startswith("data/"), f"source not under data/: {rel}"
        assert src.get("license"), f"source missing license: {rel}"
        assert src.get("confidence") in ALLOWED_CONFIDENCE, f"bad source conf: {rel}"
    required = {
        "dids_pids": ("kind", "identifier", "brand", "scope", "name"),
        "can_messages": ("kind", "identifier", "brand", "scope", "name", "bus", "content"),
        "proxi_coding": ("kind", "identifier", "brand", "platform", "scope", "feature", "notes"),
        "manuals": ("kind", "identifier", "title", "path", "content", "brand", "scope"),
    }
    for table, rows in (
        ("dids_pids", dids),
        ("can_messages", can),
        ("proxi_coding", proxi),
        ("manuals", manuals),
    ):
        for r in rows:
            assert r.get("source", "").startswith("data/"), f"{table} bad source: {r.get('source')}"
            assert r.get("license"), f"{table} missing license"
            assert r.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence"
            assert r.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            for field in required[table]:
                assert r.get(field) not in (None, ""), f"{table} empty {field}: {r.get('identifier')}"
            extra = json.loads(r["extra"]) if isinstance(r.get("extra"), str) else r.get("extra")
            assert isinstance(extra, dict) and extra, f"{table} empty extra: {r.get('identifier')}"
            if table in ("dids_pids", "can_messages", "manuals"):
                assert r.get("identifier") == r.get("identifier", "").upper(), (
                    f"{table} identifier not uppercase: {r.get('identifier')}"
                )

    # --- OBDb Corsa/Mokka --------------------------------------------------
    obd_dids = _by_kind(batch, "dids_pids", "wp22_opel_obdb_did")
    obd_sigs = _by_kind(batch, "dids_pids", "wp22_opel_obdb_signal")
    assert len(obd_dids) == 286, f"OBDb DID rows={len(obd_dids)}"
    assert len({r["identifier"] for r in obd_dids}) == 286
    assert len(obd_sigs) == 1114, f"OBDb signal rows={len(obd_sigs)}"
    assert len({r["identifier"] for r in obd_sigs}) == 1114
    assert len([r for r in obd_sigs if r["scope"] == "corsa"]) == 557
    assert len([r for r in obd_sigs if r["scope"] == "mokka"]) == 557
    for r in obd_dids:
        assert r["brand"] == "opel" and r["scope"] == "obdb_corsa_mokka"
        assert "vauxhall" in (json.loads(r["aliases"]) if isinstance(r["aliases"], str) else r["aliases"])
        extra = json.loads(r["extra"])
        assert extra["format"] == "opel_obdb_v3"
        assert extra["models"] == ["Corsa", "Mokka"]
        assert extra["did"] == r["identifier"][2:]
        assert extra["source_files"] and all(p.startswith("data/") for p in extra["source_files"])
        assert r["header"] and r["ecu"] and r["formula"]
    d402 = _index(obd_dids, "22D402")
    assert d402["header"] == "6A2" and d402["ecu"] == "682", (d402["header"], d402["ecu"])
    assert d402["name"] == "Vehicle speed", d402["name"]
    assert "Corsa & Mokka" in d402["description"]
    assert _index(obd_dids, "22D496")["name"] == "Service battery temperature"
    sig_vss = _index(obd_sigs, "22D402:CORSA_VSS")
    assert sig_vss["name"] == "Vehicle speed"
    assert sig_vss["unit"] == "km/h", sig_vss["unit"]
    assert sig_vss["max_value"] == "511"
    assert "div=128" in sig_vss["formula"] and "len=16" in sig_vss["formula"]
    assert sig_vss["source"].endswith("OBDb-VauxhallOpel-Corsa/signalsets/v3/default.json")
    sig_extra = json.loads(sig_vss["extra"])
    assert sig_extra["format"] == "opel_obdb_v3_signal"
    assert sig_extra["model"] == "corsa" and sig_extra["signal_id"] == "CORSA_VSS"
    assert sig_extra["fmt"] == {"len": 16, "max": 511, "div": 128, "unit": "kilometersPerHour"}
    assert sig_extra["cmd"] == {"22": "D402"}
    mok_vss = _index(obd_sigs, "22D402:MOKKA_VSS")
    assert mok_vss["scope"] == "mokka" and mok_vss["name"] == "Vehicle speed"
    assert mok_vss["source"].endswith("OBDb-VauxhallOpel-Mokka/signalsets/v3/default.json")
    mokka_sig = _index(obd_sigs, "22D8CD:MOKKA_DRIVE_MOTOR_STATOR_T")
    assert mokka_sig["unit"] == "°C" and mokka_sig["min_value"] == "-32768"
    for model in OBDB_MODELS:
        rel = f"data/gm/wp22_deep_hunt/OBDb-VauxhallOpel-{model}/signalsets/v3/default.json"
        assert rel in batch.sources and batch.sources[rel]["records"] > 0

    # --- opendash 0x1A -----------------------------------------------------
    gm_1a = _by_kind(batch, "dids_pids", "wp22_gm_1a_did")
    assert len(gm_1a) == 50, f"opendash rows={len(gm_1a)}"
    assert len({r["identifier"] for r in gm_1a}) == 50
    assert all(re.fullmatch(r"1A[0-9A-F]{2}", r["identifier"]) for r in gm_1a)
    vin = _index(gm_1a, "1A90")
    assert vin["name"] == "Vehicle identification number"
    assert vin["formula"] == "TEXT" and vin["header"] == "1A"
    assert vin["brand"] == "opel" and vin["scope"] == "gmw3110_1a"
    als = json.loads(vin["aliases"]) if isinstance(vin["aliases"], str) else vin["aliases"]
    assert "vauxhall" in als and "gm" in als
    oil = _index(gm_1a, "1A6D")
    assert oil["name"] == "Engine oil life remaining" and oil["formula"] == "RAW"
    assert "0x6D" in oil["description"]
    assert all(int(r["identifier"][2:], 16) <= 0xDE for r in gm_1a)
    assert "data/gm/wp22_deep_hunt/PabloSoage-opendash/android/src/main/java/com/varuna/opendash/obd/Identifiers.kt" in batch.sources

    # --- mattatcha GMLAN headers ------------------------------------------
    gmlan = _by_kind(batch, "can_messages", "wp22_gmlan_header")
    g11 = [r for r in gmlan if r["scope"] == "gmlan_11bit"]
    g29 = [r for r in gmlan if r["scope"] == "gmlan_29bit"]
    assert len(g11) == 61, f"gmlan 11bit rows={len(g11)}"
    assert len(g29) == 161, f"gmlan 29bit rows={len(g29)}"
    assert len(gmlan) == 222
    bcm = _index(g11, "241")
    assert bcm["name"] == "GMLAN_TO_BCM" and bcm["brand"] == "gm"
    assert bcm["bus"] == "GMLAN 11-bit"
    assert "#define GMLAN_TO_BCM" in bcm["content"]
    assert json.loads(bcm["extra"])["macro"] == "GMLAN_TO_BCM"
    pm = _index(g29, "00000001")
    assert pm["name"] == "GMLAN_ARBID_SYSTEM_POWER_MODE"
    assert pm["bus"] == "GMLAN 29-bit"
    assert json.loads(pm["extra"])["format"] == "gmlan_header"
    assert all(re.fullmatch(r"[0-9A-F]{3}", r["identifier"]) for r in g11)
    assert all(re.fullmatch(r"[0-9A-F]{8}", r["identifier"]) for r in g29)
    for fn in ("GMLAN_11bit.h", "GMLAN_29bit.h"):
        rel = f"data/gm/wp22_deep_hunt/mattatcha-gmlan/{fn}"
        assert rel in batch.sources and batch.sources[rel]["records"] > 0

    # --- EHU32 -------------------------------------------------------------
    ehu = _by_kind(batch, "can_messages", "wp22_opel_ehu32_mscan")
    assert len(ehu) >= 10, f"EHU32 rows={len(ehu)}"
    assert len({r["identifier"] for r in ehu}) == len(ehu)
    assert all(re.fullmatch(r"[0-9A-F]{3}", r["identifier"]) for r in ehu)
    assert all(r["brand"] == "opel" and r["scope"] == "astra_corsa_zafira_mscan" for r in ehu)
    assert all(r["bus"] == "MS-CAN 95.2 kbps" for r in ehu)
    assert "Steering wheel" in _index(ehu, "206")["name"]
    assert "display" in _index(ehu, "6C1")["name"].lower()
    assert _index(ehu, "546")["name"] == "Display measurement blocks"
    assert _index(ehu, "201")["extra"]
    ehu_rel = "data/gm/wp22_deep_hunt/PNKP237-EHU32/src/CAN.ino"
    assert ehu_rel in batch.sources and batch.sources[ehu_rel]["license"] == "MIT"

    # --- Corsa D SWC -------------------------------------------------------
    swc = _by_kind(batch, "can_messages", "wp22_opel_corsa_d_swc")
    assert len(swc) == 1
    assert swc[0]["identifier"] == "206"
    assert swc[0]["name"] == "Steering wheel controls (SWC)"
    assert swc[0]["bus"] == "MS-CAN 95.2 kbps"
    assert swc[0]["brand"] == "opel" and swc[0]["scope"] == "corsa_d_mscan"
    swc_extra = json.loads(swc[0]["extra"])
    assert swc_extra["format"] == "opel_corsa_d_swc"
    assert swc_extra["buttons"].get("0x84") == "Seek Press"
    assert "byte" in swc[0]["content"].lower()

    # --- Astra H opc3BC ----------------------------------------------------
    astra_h = _by_kind(batch, "can_messages", "wp22_opel_astra_h_opc_can")
    assert len(astra_h) == 2, f"Astra H rows={len(astra_h)}"
    req = _index(astra_h, "7E0")
    rep = _index(astra_h, "7E8")
    assert json.loads(req["extra"])["direction"] == "tx"
    assert json.loads(rep["extra"])["direction"] == "rx"
    assert req["brand"] == "opel" and req["scope"] == "astra_h_opc"
    assert "HSCAN 500" in req["content"] and "0x3E" in req["content"]
    notes = json.loads(req["extra"])["protocol_notes"]
    assert notes["hscan_baud"] == 500000
    assert notes["dtc_read_services"] == ["0x21", "0x1A", "0xA9"]
    assert notes["dtc_clear_services"] == ["0x04", "0x14"]
    astra_h_rel = (
        "data/gm/wp22_deep_hunt/sepp89117-Opel-Astra-H-opc-CAN-Gauge/"
        "opc3BC_Tech2/opc3BC_Tech2.ino"
    )
    assert astra_h_rel in batch.sources and batch.sources[astra_h_rel]["records"] == 2

    # --- Astra J manual ----------------------------------------------------
    astra_j = _by_kind(batch, "manuals", "wp22_opel_astra_j_ref")
    assert len(astra_j) >= 1
    aj = _index(astra_j, "ASTRA_J_OBD")
    assert aj["brand"] == "opel" and aj["scope"] == "astra_j"
    assert "ASTRA_J_OBD.md" in aj["path"]
    assert aj["chars"] == len(aj["content"]) > 0
    aj_extra = json.loads(aj["extra"])
    assert aj_extra["bus_pins"]["sw_can"]["pins"] == [1]
    assert aj_extra["bus_pins"]["sw_can"]["speed"] == "33 kbps"
    assert aj_extra["bus_pins"]["ms_can"]["pins"] == [3, 11]
    assert aj_extra["bus_pins"]["ms_can"]["speed"] == "125 kbps"
    assert aj_extra["bus_pins"]["hs_can"]["pins"] == [6, 14]
    assert aj_extra["bus_pins"]["hs_can"]["speed"] == "500 kbps"
    assert aj_extra["gmlan_py"]["bit_fields"]["arbitration"]["width"] == 13
    aj_rel = "data/gm/wp22_deep_hunt/C-X1-CAN_Hacking/ASTRA_J_OBD.md"
    assert aj_rel in batch.sources and batch.sources[aj_rel]["license"] == "GPL-2.0"

    # --- Stellantis PROXI community map -----------------------------------
    pc = _by_kind(batch, "proxi_coding", "proxi_community_byte")
    assert len(pc) == 22, f"proxi community rows={len(pc)}"
    assert len({r["identifier"] for r in pc}) == 22
    assert not _by_kind(batch, "proxi_coding", "proxi_byte")
    alfa = [r for r in pc if r["brand"] == "alfaromeo"]
    fiat = [r for r in pc if r["brand"] == "fiat"]
    assert len(alfa) == 12 and len(fiat) == 10
    alfa_bytes = {r["byte_index"] for r in alfa}
    assert alfa_bytes == {58, 63, 87, 88, 115, 126, 129, 149, 156, 157, 161, 163}
    assert {r["byte_index"] for r in fiat} == {30, 38, 67, 121, 123, 130, 148, 157, 160, 193}
    for r in pc:
        assert r["scope"] == "proxi_community_wp22"
        assert r["confidence"] == "forum_reported"
        assert isinstance(r["byte_index"], int)
        vals = json.loads(r["values_json"])
        assert isinstance(vals, dict) and vals
        ex = json.loads(r["extra"])
        assert ex["format"] == "proxi_community_wp22"
        assert ex["models"] and ex["source_url"] and ex["source_url"].startswith("http")
        assert r["bit_mask"] is None or re.fullmatch(r"0x[0-9A-F]{2}", r["bit_mask"])
    p63 = _index(pc, "COMMUNITY_ALFAROMEO_BYTE_63")
    assert p63["byte_index"] == 63 and p63["bit_mask"] == "0x0F"
    assert p63["platform"] == "Giulia (952)/Stelvio (949)"
    assert "Battery Capacity" in p63["feature"]
    p88 = _index(pc, "COMMUNITY_ALFAROMEO_BYTE_88")
    assert p88["byte_index"] == 88 and p88["bit_mask"] == "0xFF"
    assert "Dynamic Control" in p88["feature"]
    p157 = _index(pc, "COMMUNITY_FIAT_BYTE_157")
    assert p157["byte_index"] == 157 and p157["bit_mask"] == "0xFF"
    assert "Apple CarPlay" in p157["feature"]
    a157 = _index(pc, "COMMUNITY_ALFAROMEO_BYTE_157")
    assert a157["bit_mask"] == "0x01"
    p87 = _index(pc, "COMMUNITY_ALFAROMEO_BYTE_87")
    assert p87["bit_mask"] == "0xC0"
    p149 = _index(pc, "COMMUNITY_ALFAROMEO_BYTE_149")
    assert p149["bit_mask"] is None  # "full byte / bit 2" is ambiguous -> null
    p58 = _index(pc, "COMMUNITY_ALFAROMEO_BYTE_58")
    assert p58["bit_mask"] == "0x02"
    proxi_rel = "data/stellantis/wp22_deep_hunt/proxi_community_map_wp22.json"
    assert proxi_rel in batch.sources and batch.sources[proxi_rel]["records"] == 22

    # --- ludem-alfa-can markdown docs -------------------------------------
    ludem = _by_kind(batch, "manuals", "wp22_ludem_alfa_doc")
    assert len(ludem) >= 10, f"ludem docs={len(ludem)}"
    assert len({r["identifier"] for r in ludem}) == len(ludem)
    for r in ludem:
        assert r["brand"] == "alfaromeo" and r["scope"] == "giulia_952"
        assert r["chars"] == len(r["content"]) > 0
        kw = json.loads(r["keywords"])
        assert all(k in kw for k in ("giulia", "alfa", "can", "multiecuscan"))
        assert r["license"] == LIC_LUDEM
    mes = _index(ludem, "DOCS/FUNZIONI/MULTIECUSCAN.MD")
    assert mes["title"] == "Multiecuscan dalla scheda C1"
    assert mes["source"].endswith("ludem-alfa-can/docs/funzioni/multiecuscan.md")
    _index(ludem, "README.MD")
    _index(ludem, "DOCS/GUIDA/01-HARDWARE.MD")
    assert any(k.startswith("data/stellantis/wp22_deep_hunt/ludem-alfa-can/") for k in batch.sources)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP22-B GM/Opel + Stellantis Fiat/Alfa ingestor")
    parser.add_argument("--selftest", action="store_true", help="ingest real local corpora and assert checks")
    parser.add_argument("--json", action="store_true", help="print batch counts/stats as JSON")
    parser.add_argument("--data-root", default=None, help="override data root (non-selftest)")
    args = parser.parse_args(argv)
    if args.selftest:
        return selftest_cli(ingest, MODULE, _selftest_checks)
    root = resolve_data_root(args.data_root) if args.data_root else None
    batch = ingest(root)
    if args.json:
        print(
            json.dumps(
                {
                    "module": MODULE,
                    "counts": batch.counts(),
                    "sources": list(batch.sources.values()),
                    "quarantined": batch.quarantined,
                    "stats": batch.stats,
                },
                ensure_ascii=False,
                indent=2,
                sort_keys=True,
                default=str,
            )
        )
    else:
        print(batch.summary())
        print("stats:", json_compact(batch.stats))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
