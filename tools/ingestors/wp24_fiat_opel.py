#!/usr/bin/env python3
"""WP24-B ingestor: Fiat/Stellantis + Opel/GM deep-hunt corpora.

Reads only local, gitignored files under ``data/`` and emits a
:class:`NormalizedBatch` (shared ``tools/ingestors/common.py`` contract).
Every row keeps ``source``, ``license``, ``confidence`` and
``vehicle_verified=0``.  No network, no writes to upstream ``data/`` bytes.

Targets
-------
Opel/GM (``data/gm/wp24_deep_hunt``):
  * ``Zafira_LSCAN.dbc``: 88 BO_ messages / 143 SG_ signals -> can_messages.
  * ``corsa_e_pids.json``: 47 UDS 0x22 PIDs (46 unique DIDs) -> dids_pids.
  * ``CAN-analysis.xlsx`` sheet1: 16 GMW3110 0xAA DPIDs -> dids_pids
    (parsed with stdlib zipfile + xml.etree.ElementTree).
  * ``gm_opel.cpp``: 122 Opel/GM P1xxx DTCs -> dtcs.
  * ``ampera.py``: 6 BECM UDS 0x22 PIDs -> dids_pids.

Fiat/Stellantis (``data/stellantis/wp24_deep_hunt``):
  * ``DashboardFAP.ino``: 7 Fiat Tipo/Egea 1.6 MultiJet EDC17C69 DPF PIDs
    -> dids_pids.
  * ``proxi_tipo356_wp24.json``: 4 Fiat Tipo/Egea 356 PROXI bytes
    -> proxi_coding.

Usage::

    python3 -B tools/ingestors/wp24_fiat_opel.py --selftest
    python3 -B tools/ingestors/wp24_fiat_opel.py --json
"""

from __future__ import annotations

import argparse
import csv
import json
import posixpath
import re
import sys
import zipfile
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (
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

MODULE = "wp24_fiat_opel"
CONF = "imported_unverified"

LIC_MIT = "MIT"
LIC_GITHUB = "unlicensed-public-github"
LIC_FORUM = "public-forum-reference"

GM_REL = ("gm", "wp24_deep_hunt")
STEL_REL = ("stellantis", "wp24_deep_hunt")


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
    """Lexical repo-relative ``data/...`` key (never resolves the symlink)."""
    try:
        rel = path.relative_to(data_root)
    except ValueError:
        try:
            rel = path.resolve().relative_to(data_root.resolve())
        except Exception:
            rel = Path(path.name)
    return "data/" + rel.as_posix()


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
    notes: str | None = None,
    confidence: str = CONF,
) -> None:
    batch.add_source(
        rel,
        kind=kind,
        title=title,
        license=license,
        confidence=confidence,
        records=records,
        notes=notes,
    )


def _slug(value: str) -> str:
    return re.sub(r"[^A-Z0-9]+", "_", value.upper()).strip("_") or "ITEM"


# ---------------------------------------------------------------------------
# 1. Opel Zafira B LSCAN DBC (88 messages / 143 signals)
# ---------------------------------------------------------------------------
_DBC_BO_RE = re.compile(r"^\s*BO_\s+(\d+)\s+(\S+?)\s*:\s*(\d+)\s+(\S+)")
_DBC_SG_RE = re.compile(
    r'^\s*SG_\s+(\S+)\s*(.*?)\s*:\s*(\d+)\|(\d+)@([01])([+-])\s*'
    r'\(\s*([^,]*?)\s*,\s*([^)]*?)\s*\)\s*'
    r'\[\s*([^|]*?)\s*\|\s*([^\]]*?)\s*\]\s*"([^"]*)"\s*(.*)$'
)
_DBC_CYCLE_RE = re.compile(r'^\s*BA_\s+"GenMsgCycleTime"\s+BO_\s+(\d+)\s+(\d+)\s*;')


def parse_dbc_text(text: str) -> list[dict[str, Any]]:
    messages: list[dict[str, Any]] = []
    by_raw: dict[int, dict[str, Any]] = {}
    current: dict[str, Any] | None = None
    for line in text.splitlines():
        stripped = line.lstrip()
        if stripped.startswith("BO_ "):
            m = _DBC_BO_RE.match(line)
            if not m:
                current = None
                continue
            raw_id = int(m.group(1))
            extended = bool(raw_id & 0x80000000)
            can_id = raw_id & 0x1FFFFFFF if extended else raw_id & 0x7FF
            current = {
                "raw_id": raw_id,
                "extended": extended,
                "can_id": can_id,
                "name": m.group(2),
                "dlc": int(m.group(3)),
                "sender": m.group(4).strip(),
                "period_ms": None,
                "signals": [],
            }
            messages.append(current)
            by_raw.setdefault(raw_id, current)
        elif stripped.startswith("SG_ ") and current is not None:
            g = _DBC_SG_RE.match(line)
            if not g:
                continue
            mux = (g.group(2) or "").strip()
            receivers = [
                r.strip()
                for r in (g.group(12) or "").split(",")
                if r.strip() and r.strip() != "Vector__XXX"
            ]
            sig: dict[str, Any] = {
                "name": g.group(1),
                "start_bit": int(g.group(3)),
                "length": int(g.group(4)),
                "byte_order": "little" if g.group(5) == "1" else "big",
                "signed": g.group(6) == "-",
                "scale": g.group(7).strip(),
                "offset": g.group(8).strip(),
                "min": g.group(9).strip(),
                "max": g.group(10).strip(),
                "unit": g.group(11).strip(),
            }
            if mux:
                sig["mux"] = mux
            if receivers:
                sig["receivers"] = receivers
            current["signals"].append(sig)
        elif stripped.startswith("BA_ "):
            m = _DBC_CYCLE_RE.match(line)
            if m:
                msg = by_raw.get(int(m.group(1)))
                if msg is not None and msg.get("period_ms") is None:
                    msg["period_ms"] = int(m.group(2))
    return messages


def _ingest_zafira_dbc(batch: NormalizedBatch, root: Path) -> None:
    path = root.joinpath(*GM_REL, "xymetox__OpelZafiraB_CanBus_dbc", "LSCAN", "Zafira_LSCAN.dbc")
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing Zafira_LSCAN.dbc")
        return
    rel = _rel(root, path)
    messages = parse_dbc_text(_read_text(path))
    registered = 0
    for msg in messages:
        sigs = msg["signals"]
        names = ", ".join(s["name"] for s in sigs[:8])
        content = f"{msg['name']} ({msg['sender']}) signals={len(sigs)}"
        if names:
            content += ": " + names + (" ..." if len(sigs) > 8 else "")
        ident = f"0X{msg['can_id']:X}"
        extra = {
            "format": "dbc",
            "file": rel,
            "raw_id": msg["raw_id"],
            "extended": msg["extended"],
            "sender": msg["sender"],
            "aliases": ["vauxhall"],
            "signal_count": len(sigs),
        }
        fields = {
            "sender": msg["sender"],
            "extended": msg["extended"],
            "raw_id": msg["raw_id"],
            "signals": sigs,
        }
        row = {
            "kind": "wp24_zafira_lscan_dbc",
            "identifier": ident,
            "name": msg["name"],
            "bus": "LS-CAN",
            "dlc": msg["dlc"],
            "period_ms": msg["period_ms"],
            "content": content,
            "fields_json": fields,
            "brand": "opel",
            "vehicle": "Zafira B",
            "scope": "opel_zafira_b_lscan",
            "extra": extra,
        }
        _add(batch, "can_messages", row, source=rel, license=LIC_GITHUB)
        registered += 1
    _register(
        batch,
        rel,
        kind="wp24_opel_zafira_dbc",
        title="Opel Zafira B LSCAN DBC",
        license=LIC_GITHUB,
        records=registered,
        notes=f"{len(messages)} BO_ messages / {sum(len(m['signals']) for m in messages)} SG_ signals",
    )
    batch.stats["zafira_dbc"] = {
        "messages": len(messages),
        "signals": sum(len(m["signals"]) for m in messages),
    }


# ---------------------------------------------------------------------------
# 2. Opel Corsa-e e-CMP UDS 0x22 JSON (47 PIDs / 46 unique DIDs)
# ---------------------------------------------------------------------------
def _numeric_text(value: Any) -> str | None:
    if value is None:
        return None
    if isinstance(value, bool):
        return "true" if value else "false"
    return str(value)


def _ingest_corsa_e(batch: NormalizedBatch, root: Path) -> None:
    path = root.joinpath(
        *GM_REL, "leonsuv__elmdash", "docs", "corsa_e_pids.json"
    )
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing corsa_e_pids.json")
        return
    rel = _rel(root, path)
    data = json.loads(_read_text(path))
    ecus = data.get("ecus") if isinstance(data.get("ecus"), dict) else {}
    pids = data.get("pids") if isinstance(data.get("pids"), list) else []
    seen: Counter[str] = Counter()
    rows = 0
    for idx, pid in enumerate(pids):
        if not isinstance(pid, dict):
            continue
        did = str(pid.get("did") or "").strip().upper()
        service = str(pid.get("service") or "22").strip().upper()
        base_ident = f"{service}{did}"
        seen[base_ident] += 1
        ident = base_ident
        if seen[base_ident] > 1:
            suffix = _slug(str(pid.get("id") or str(seen[base_ident])))
            ident = f"{base_ident}_{suffix}"
            bump = 2
            while seen[ident]:
                ident = f"{base_ident}_{suffix}_{bump}"
                bump += 1
            seen[ident] += 1
        ecu_key = str(pid.get("ecu") or "").strip()
        ecu_info = ecus.get(ecu_key) if isinstance(ecus.get(ecu_key), dict) else {}
        tx = str(ecu_info.get("txHeader") or "").strip().upper() or None
        rx = str(ecu_info.get("rxHeader") or "").strip().upper() or None
        offset = pid.get("byteOffset")
        length = pid.get("byteLength")
        endian = str(pid.get("endianness") or "").strip().upper()
        signed = bool(pid.get("signed"))
        scale = pid.get("scale")
        add_off = pid.get("offset")
        formula = (
            f"raw[{offset}:+{length}] {endian} "
            f"{'signed' if signed else 'unsigned'} * {scale} + {add_off}"
        )
        name = str(pid.get("name") or pid.get("id") or ident).strip()
        desc = (
            f"{ecu_info.get('name', ecu_key)} UDS 0x22 DID 0x{did} "
            f"({pid.get('id', 'pid')}); {pid.get('valueType', 'scalar')}"
        )
        extra = {
            "format": "corsa_e_pids_json",
            "pid": dict(pid),
            "ecu": ecu_key,
            "ecu_info": dict(ecu_info),
            "did": did,
            "aliases": ["vauxhall"],
            "protocol": data.get("protocol"),
            "schema_version": data.get("schemaVersion"),
            "vehicle": data.get("vehicle"),
        }
        row = {
            "kind": "wp24_corsa_e_ecmp_pid",
            "identifier": ident,
            "name": name,
            "description": desc,
            "brand": "opel",
            "scope": "opel_corsa_e_ecmp",
            "header": tx,
            "ecu": rx,
            "unit": pid.get("unit"),
            "formula": formula,
            "min_value": _numeric_text(pid.get("min")),
            "max_value": _numeric_text(pid.get("max")),
            "aliases": ["vauxhall"],
            "extra": extra,
        }
        _add(batch, "dids_pids", row, source=rel, license=LIC_GITHUB)
        rows += 1
    _register(
        batch,
        rel,
        kind="wp24_corsa_e_pids_json",
        title="Opel Corsa-e e-CMP UDS PIDs JSON",
        license=LIC_GITHUB,
        records=rows,
        notes=f"{len(pids)} PIDs / {len({str(p.get('did', '')).upper() for p in pids if isinstance(p, dict)})} unique DIDs",
    )
    batch.stats["corsa_e"] = {
        "pids": len(pids),
        "rows": rows,
        "unique_dids": len({str(p.get("did", "")).upper() for p in pids if isinstance(p, dict)}),
    }


# ---------------------------------------------------------------------------
# 3. Astra H OPC GMW3110 0xAA DPID XLSX (stdlib zipfile + xml.etree)
# ---------------------------------------------------------------------------
def _local_tag(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def _rich_text(elem: ET.Element) -> str:
    parts: list[str] = []

    def walk(node: ET.Element) -> None:
        for child in node:
            local = _local_tag(child.tag)
            if local in ("rPh", "phoneticPr"):
                continue
            if local == "t":
                if child.text:
                    parts.append(child.text)
            else:
                walk(child)

    walk(elem)
    return "".join(parts)


def _xlsx_shared_strings(zf: zipfile.ZipFile, names: set[str]) -> list[str]:
    key = "xl/sharedStrings.xml"
    if key not in names:
        return []
    out: list[str] = []
    with zf.open(key) as fh:
        for _event, elem in ET.iterparse(fh, events=("end",)):
            if _local_tag(elem.tag) != "si":
                continue
            out.append(_rich_text(elem))
            elem.clear()
    return out


def _xlsx_cell_text(cell: ET.Element, shared: list[str]) -> str:
    cell_type = cell.get("t") or "n"
    if cell_type == "inlineStr":
        for child in cell:
            if _local_tag(child.tag) == "is":
                return _rich_text(child)
        return ""
    value: str | None = None
    for child in cell:
        local = _local_tag(child.tag)
        if local == "v":
            value = child.text or ""
            break
        if local == "is":
            return _rich_text(child)
    if value is None:
        return ""
    if cell_type == "s":
        try:
            idx = int(value.strip())
        except ValueError:
            return ""
        return shared[idx] if 0 <= idx < len(shared) else ""
    return value


def _read_sheet1_rows(path: Path) -> list[list[str]]:
    rows: list[list[str]] = []
    with zipfile.ZipFile(path) as zf:
        names = set(zf.namelist())
        shared = _xlsx_shared_strings(zf, names)
        sheet_key = "xl/worksheets/sheet1.xml"
        if sheet_key not in names:
            return rows
        with zf.open(sheet_key) as fh:
            for _event, elem in ET.iterparse(fh, events=("end",)):
                if _local_tag(elem.tag) != "row":
                    continue
                values: list[str] = []
                for cell in elem:
                    if _local_tag(cell.tag) != "c":
                        continue
                    values.append(_xlsx_cell_text(cell, shared))
                if any(v.strip() for v in values):
                    rows.append(values)
                elem.clear()
    return rows


def _ingest_astra_h_dpid(batch: NormalizedBatch, root: Path) -> None:
    path = root.joinpath(
        *GM_REL,
        "sepp89117__Opel_Astra_H_opc_CAN-GaugeV2",
        "CAN-analysis.xlsx",
    )
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing CAN-analysis.xlsx")
        return
    rel = _rel(root, path)
    rows = _read_sheet1_rows(path)
    dpid_re = re.compile(r"^\$([0-9A-Fa-f]{2})$")
    count = 0
    samples: list[str] = []
    for row_index, cells in enumerate(rows):
        first = next((c.strip() for c in cells if c.strip()), "")
        m = dpid_re.match(first)
        if not m:
            continue
        dpid = m.group(1).upper()
        values = [c.strip() for c in cells[1:] if c.strip()]
        desc = " | ".join(values)
        params = [v.replace("\n", " ").strip() for v in values]
        ident = f"AA{dpid}"
        extra = {
            "format": "gmw3110_xlsx_dpid",
            "dpid": f"${dpid}",
            "service": "AA",
            "row": row_index + 1,
            "columns": values,
            "parameters": params,
            "request_header": "7E0",
            "response_header": "5E8",
            "aliases": ["vauxhall", "gm"],
        }
        row = {
            "kind": "wp24_astra_h_gmw3110_dpid",
            "identifier": ident,
            "name": f"Astra H OPC GMW3110 DPID ${dpid}",
            "description": desc[:2000],
            "brand": "opel",
            "scope": "opel_astra_h_opc_z20leh",
            "header": "7E0",
            "ecu": "5E8",
            "formula": desc[:1000],
            "aliases": ["vauxhall", "gm"],
            "extra": extra,
        }
        _add(batch, "dids_pids", row, source=rel, license=LIC_GITHUB)
        count += 1
        if dpid in ("03", "10", "18"):
            samples.append(dpid)
    _register(
        batch,
        rel,
        kind="wp24_astra_h_dpid_xlsx",
        title="Opel Astra H OPC CAN-analysis.xlsx (GMW3110 DPIDs)",
        license=LIC_GITHUB,
        records=count,
        notes="sheet1 Packet details; 16 GMW3110 0xAA DPIDs; raw 37k-row log sheet skipped",
    )
    batch.stats["astra_h_dpid"] = {"rows": count, "samples": samples}


# ---------------------------------------------------------------------------
# 4. GM/Opel P1xxx DTCs (C++ table)
# ---------------------------------------------------------------------------
_DTC_ENTRY_RE = re.compile(r'\{\s*0x([0-9A-Fa-f]{4})\s*,\s*"([^"]+)"\s*\}')


def _ingest_gm_opel_dtcs(batch: NormalizedBatch, root: Path) -> None:
    path = root.joinpath(
        *GM_REL,
        "Gershy13__dtc-lookup",
        "src",
        "manufacturers",
        "gm_opel.cpp",
    )
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing gm_opel.cpp")
        return
    rel = _rel(root, path)
    text = _read_text(path)
    entries = _DTC_ENTRY_RE.findall(text)
    count = 0
    for idx, (hex_code, description) in enumerate(entries):
        code = f"P{hex_code.upper()}"
        extra = {
            "format": "gm_opel_cpp_dtc",
            "hex": f"0x{hex_code.upper()}",
            "entry_index": idx,
            "aliases": ["vauxhall"],
        }
        row = {
            "code": code,
            "brand": "opel",
            "scope": "gm_opel_p1xxx",
            "title": description.strip(),
            "description": description.strip(),
            "system": "powertrain",
            "category": "manufacturer_specific",
            "aliases": ["vauxhall"],
            "related_codes": [],
            "extra": extra,
        }
        _add(batch, "dtcs", row, source=rel, license=LIC_MIT)
        count += 1
    _register(
        batch,
        rel,
        kind="wp24_gm_opel_dtc_cpp",
        title="GM/Opel P1xxx DTC table (gm_opel.cpp)",
        license=LIC_MIT,
        records=count,
        notes=f"{count} P1xxx entries",
    )
    batch.stats["gm_opel_dtcs"] = {"rows": count}


# ---------------------------------------------------------------------------
# 5. Opel Ampera BECM UDS 0x22 PIDs
# ---------------------------------------------------------------------------
_AMPERA_PID_RE = re.compile(
    r'^(PID_[A-Z0-9_]+)\s*=\s*"([0-9A-Fa-f]{4})"\s*#\s*(.*)$', re.MULTILINE
)
AMPERA_META = {
    "PID_SOC_DISPLAYED": ("Displayed state of charge", "%", "raw * 100 / 255", "0", "100"),
    "PID_SOC_RAW_HD": ("Raw state of charge (HD)", "%", "((A<<8)|B) * 100 / 65535", "0", "100"),
    "PID_SOC_FALLBACK": ("Hybrid pack remaining (fallback)", "%", "raw * 100 / 255", "0", "100"),
    "PID_CHARGER_VOLT": ("AC charger voltage", "V", "raw * 2", "0", "510"),
    "PID_CHARGER_CURR": ("AC charger current", "A", "raw / 5.0", "0", "51"),
    "PID_EV_RANGE": ("EV range estimate", "km", "((A<<8)|B) / 64.0", "0", "1023"),
}


def _ingest_ampera(batch: NormalizedBatch, root: Path) -> None:
    path = root.joinpath(
        *GM_REL, "spidgorny__ampera-soc", "rpi", "ampera_soc", "ampera.py"
    )
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing ampera.py")
        return
    rel = _rel(root, path)
    text = _read_text(path)
    entries = _AMPERA_PID_RE.findall(text)
    count = 0
    for const_name, did, comment in entries:
        meta = AMPERA_META.get(const_name)
        if meta is None:
            continue
        name, unit, formula, min_v, max_v = meta
        ident = f"22{did.upper()}"
        extra = {
            "format": "ampera_becm_py",
            "constant": const_name,
            "did": did.upper(),
            "comment": comment.strip(),
            "tx_header": "7E4",
            "rx_header": "7EC",
            "aliases": ["vauxhall"],
        }
        row = {
            "kind": "wp24_ampera_becm_pid",
            "identifier": ident,
            "name": name,
            "description": comment.strip() or name,
            "brand": "opel",
            "scope": "opel_ampera_voltec_becm",
            "header": "7E4",
            "ecu": "7EC",
            "unit": unit,
            "formula": formula,
            "min_value": min_v,
            "max_value": max_v,
            "aliases": ["vauxhall"],
            "extra": extra,
        }
        _add(batch, "dids_pids", row, source=rel, license=LIC_GITHUB)
        count += 1
    _register(
        batch,
        rel,
        kind="wp24_ampera_becm_py",
        title="Opel Ampera BECM UDS 0x22 PIDs (ampera.py)",
        license=LIC_GITHUB,
        records=count,
        notes=f"{count} BECM PIDs (7E4->7EC)",
    )
    batch.stats["ampera"] = {"rows": count}


# ---------------------------------------------------------------------------
# 6. Fiat Tipo/Egea EDC17C69 DPF PIDs (DashboardFAP.ino)
# ---------------------------------------------------------------------------
_FIAT_PID_RE = re.compile(
    r'\{\s*"([0-9A-Fa-f]{4})"\s*,\s*(\d+)\s*,\s*([^,]+?)\s*,\s*([^,]+?)\s*,\s*(\d+)\s*,\s*"([^"]+)"\s*\}'
)
FIAT_PID_META = {
    "RIGEN_AVANZ": ("Regeneration progress", "%"),
    "TEMP_FAP": ("DPF temperature", "°C"),
    "INTASAMENTO": ("DPF soot clogging", "%"),
    "PRESS_DIFF": ("DPF differential pressure", "mbar"),
    "TEMP_MOTORE": ("Engine coolant temperature", "°C"),
    "KM_DA_RIGEN": ("Distance since last regeneration", "km"),
    "NUM_RIGEN": ("Regeneration count", "count"),
}


def _ingest_fiat_dashboard_fap(batch: NormalizedBatch, root: Path) -> None:
    path = root.joinpath(
        *STEL_REL,
        "drkontos__Dashboard-fap-esp32-FIAT-DIESEL",
        "firmware",
        "DashboardFAP",
        "DashboardFAP.ino",
    )
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing DashboardFAP.ino")
        return
    rel = _rel(root, path)
    text = _read_text(path)
    entries = _FIAT_PID_RE.findall(text)
    count = 0
    for did, nbytes, scala, offset, interval_ms, internal_name in entries:
        meta = FIAT_PID_META.get(internal_name)
        if meta is None:
            continue
        name, unit = meta
        ident = f"22{did.upper()}"
        scala_s = scala.strip().rstrip("f").strip()
        offset_s = offset.strip().rstrip("f").strip()
        extra = {
            "format": "fiat_edc17c69_ino",
            "did": did.upper(),
            "n_bytes": int(nbytes),
            "scale": scala_s,
            "offset": offset_s,
            "interval_ms": int(interval_ms),
            "internal_name": internal_name,
            "tx_header": "18DA10F1",
            "rx_header": "18DAF110",
            "vehicle": "Fiat Tipo/Egea 1.6 MultiJet (2019)",
            "ecu_family": "Bosch EDC17C69",
        }
        row = {
            "kind": "wp24_fiat_edc17c69_dpf_pid",
            "identifier": ident,
            "name": name,
            "description": f"Fiat Tipo/Egea 1.6 MultiJet EDC17C69 UDS 0x22 DPF PID 0x{did.upper()} ({internal_name})",
            "brand": "fiat",
            "scope": "fiat_tipo_egea_356_edc17c69",
            "header": "18DA10F1",
            "ecu": "18DAF110",
            "unit": unit,
            "formula": f"raw * {scala_s} + {offset_s}",
            "extra": extra,
        }
        _add(batch, "dids_pids", row, source=rel, license=LIC_MIT)
        count += 1
    _register(
        batch,
        rel,
        kind="wp24_fiat_dedc17c69_ino",
        title="Fiat Tipo/Egea 1.6 MultiJet EDC17C69 DPF PIDs (DashboardFAP.ino)",
        license=LIC_MIT,
        records=count,
        notes=f"{count} 29-bit UDS 0x22 PIDs on 18DA10F1 -> 18DAF110",
    )
    batch.stats["fiat_fap"] = {"rows": count}


# ---------------------------------------------------------------------------
# 7. Fiat Tipo/Egea 356 PROXI community bytes (4 entries)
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
        return f"0x{1 << int(m.group(1)):02X}"
    return None


def _ingest_proxi_tipo356(batch: NormalizedBatch, root: Path) -> None:
    path = root.joinpath(*STEL_REL, "proxi_tipo356_wp24.json")
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing proxi_tipo356_wp24.json")
        return
    rel = _rel(root, path)
    data = json.loads(_read_text(path))
    entries = data.get("entries") if isinstance(data, dict) else None
    if not isinstance(entries, list):
        return
    seen: Counter[str] = Counter()
    count = 0
    for idx, entry in enumerate(entries):
        if not isinstance(entry, dict):
            continue
        brand = str(entry.get("brand") or "fiat").strip().lower()
        models = [str(m) for m in (entry.get("models") or []) if str(m).strip()]
        platform = "/".join(models) or "Fiat Tipo/Egea (356)"
        byte_index = int(entry.get("byte_index"))
        bit_range = str(entry.get("bit_range") or "").strip()
        base_ident = f"COMMUNITY_{brand.upper()}_BYTE_{byte_index}".upper()
        seen[base_ident] += 1
        ident = base_ident
        if seen[base_ident] > 1:
            slug = _slug(bit_range)
            ident = f"{base_ident}_{slug}"
            bump = 2
            while seen[ident]:
                ident = f"{base_ident}_{slug}_{bump}"
                bump += 1
            seen[ident] += 1
        values = entry.get("values") if isinstance(entry.get("values"), dict) else {}
        extra = {
            "format": "proxi_community_wp24",
            "entry_index": idx,
            "models": models,
            "bit_range": bit_range,
            "source_url": entry.get("source"),
            "source_confidence": entry.get("confidence"),
            "collected_date": data.get("collected_date"),
        }
        row = {
            "kind": "proxi_community_byte",
            "identifier": ident,
            "brand": brand,
            "platform": platform,
            "scope": "proxi_tipo356_wp24",
            "byte_index": byte_index,
            "bit_mask": _parse_bit_mask(bit_range),
            "feature": str(entry.get("feature") or f"PROXI byte {byte_index}"),
            "values_json": values,
            "notes": f"{bit_range}; models: {', '.join(models)}",
            "aliases": [],
            "extra": extra,
        }
        _add(
            batch,
            "proxi_coding",
            row,
            source=rel,
            license=str(entry.get("license") or LIC_FORUM),
            confidence="forum_reported",
        )
        count += 1
    _register(
        batch,
        rel,
        kind="wp24_proxi_tipo356_json",
        title="Fiat Tipo/Egea 356 PROXI byte map WP24",
        license=LIC_FORUM,
        records=count,
        notes=f"{count} community PROXI byte entries",
        confidence="forum_reported",
    )
    batch.stats["proxi_tipo356"] = {"rows": count}


# ---------------------------------------------------------------------------
# Entry point & selftest
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    _ingest_zafira_dbc(batch, root)
    _ingest_corsa_e(batch, root)
    _ingest_astra_h_dpid(batch, root)
    _ingest_gm_opel_dtcs(batch, root)
    _ingest_ampera(batch, root)
    _ingest_fiat_dashboard_fap(batch, root)
    _ingest_proxi_tipo356(batch, root)
    return batch


def _index(rows: list[dict[str, Any]], ident: str) -> dict[str, Any]:
    for row in rows:
        if row.get("identifier") == ident:
            return row
    raise AssertionError(f"missing identifier {ident}")


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows
    counts = batch.counts()
    dids = rows["dids_pids"]
    dtcs = rows["dtcs"]
    can = rows["can_messages"]
    proxi = rows["proxi_coding"]
    assert not batch.quarantined, f"unexpected quarantine: {batch.quarantined}"
    assert batch.sources, "no sources registered"

    # global provenance
    for rel, src in batch.sources.items():
        assert rel.startswith("data/"), f"bad source path {rel}"
        assert src.get("license"), f"source missing license {rel}"
        assert src.get("confidence") in ALLOWED_CONFIDENCE, f"bad source conf {rel}"
        assert src.get("records", 0) > 0, f"source has 0 records {rel}"
    for table, table_rows in rows.items():
        for row in table_rows:
            assert row.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            assert row.get("source", "").startswith("data/"), f"{table} bad source"
            assert row.get("license"), f"{table} missing license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence"

    # Zafira DBC
    assert len(can) == 88, f"Zafira messages {len(can)} != 88"
    assert all(r["kind"] == "wp24_zafira_lscan_dbc" for r in can)
    assert all(r["brand"] == "opel" and r["bus"] == "LS-CAN" for r in can)
    total_sig = sum(json.loads(r["fields_json"])["signals"].__len__() for r in can)
    assert total_sig == 143, f"Zafira signals {total_sig} != 143"
    assert batch.stats["zafira_dbc"] == {"messages": 88, "signals": 143}
    assert len({r["identifier"] for r in can}) == 88

    # Corsa-e
    corsa = [r for r in dids if r["kind"] == "wp24_corsa_e_ecmp_pid"]
    assert len(corsa) == 47, f"Corsa-e PIDs {len(corsa)} != 47"
    assert len({json.loads(r["extra"])["did"] for r in corsa}) == 46
    assert len({r["identifier"] for r in corsa}) == 47
    c0 = corsa[0]
    assert c0["header"] == "6B4" and c0["ecu"] == "694"
    assert c0["unit"] == "V" and "0.0625" in c0["formula"]
    assert _index(corsa, "22D402")["header"] == "6A2"
    assert _index(corsa, "22D402")["ecu"] == "682"
    assert len([r for r in corsa if "vauxhall" in (r["aliases"] if isinstance(r["aliases"], list) else json.loads(r["aliases"]))]) == 47
    assert any(r["identifier"].startswith("22D42E") for r in corsa)
    corsa_reasons = [r for r in corsa if r["identifier"].startswith("22D42E")]
    assert len(corsa_reasons) == 2

    # Astra H DPIDs
    astra = [r for r in dids if r["kind"] == "wp24_astra_h_gmw3110_dpid"]
    assert len(astra) == 16, f"Astra DPIDs {len(astra)} != 16"
    assert {r["identifier"] for r in astra} == {
        "AA03", "AA04", "AA05", "AA10", "AA11", "AA12", "AA13", "AA14",
        "AA15", "AA16", "AA17", "AA18", "AA19", "AA1A", "AA1C", "AA32",
    }
    a10 = _index(astra, "AA10")
    assert "RPM" in a10["description"] and "Batterie" in a10["description"]
    assert a10["header"] == "7E0" and a10["ecu"] == "5E8"
    assert all(r["brand"] == "opel" and r["scope"] == "opel_astra_h_opc_z20leh" for r in astra)

    # GM/Opel DTCs
    assert len(dtcs) == 122, f"gm_opel DTCs {len(dtcs)} != 122"
    assert len({r["code"] for r in dtcs}) == 122
    assert all(re.fullmatch(r"P[0-9A-F]{4}", r["code"]) for r in dtcs)
    assert all(r["brand"] == "opel" and r["license"] == LIC_MIT for r in dtcs)
    p1031 = next(r for r in dtcs if r["code"] == "P1031")
    assert p1031["title"] == "O2 Sensor Heater Control Circuit Problem"
    assert p1031["source"].endswith("gm_opel.cpp")

    # Ampera
    ampera = [r for r in dids if r["kind"] == "wp24_ampera_becm_pid"]
    assert len(ampera) == 6, f"Ampera PIDs {len(ampera)} != 6"
    assert {r["identifier"] for r in ampera} == {
        "228334", "2243AF", "22005B", "224368", "224369", "2241A6",
    }
    assert all(r["header"] == "7E4" and r["ecu"] == "7EC" for r in ampera)
    assert "ac charger voltage" in _index(ampera, "224368")["name"].lower()

    # Fiat EDC17C69 DPF PIDs
    fiat = [r for r in dids if r["kind"] == "wp24_fiat_edc17c69_dpf_pid"]
    assert len(fiat) == 7, f"Fiat EDC17C69 PIDs {len(fiat)} != 7"
    assert {r["identifier"] for r in fiat} == {
        "22380B", "2218DE", "2218E4", "2218E2", "221003", "223807", "2218A4",
    }
    assert all(r["brand"] == "fiat" and r["license"] == LIC_MIT for r in fiat)
    assert all(r["header"] == "18DA10F1" and r["ecu"] == "18DAF110" for r in fiat)
    assert "0.02" in _index(fiat, "2218DE")["formula"]
    assert "65535" in _index(fiat, "2218E4")["formula"]

    # Fiat Tipo/Egea 356 PROXI
    assert len(proxi) == 4, f"PROXI rows {len(proxi)} != 4"
    assert {r["byte_index"] for r in proxi} == {60, 68, 109, 139}
    assert _index(proxi, "COMMUNITY_FIAT_BYTE_60")["bit_mask"] == "0x08"
    assert _index(proxi, "COMMUNITY_FIAT_BYTE_68")["bit_mask"] == "0xFF"
    assert _index(proxi, "COMMUNITY_FIAT_BYTE_109")["bit_mask"] == "0x10"
    assert _index(proxi, "COMMUNITY_FIAT_BYTE_139")["bit_mask"] == "0x80"
    assert all(r["brand"] == "fiat" and r["confidence"] == "forum_reported" for r in proxi)
    assert all(r["kind"] == "proxi_community_byte" for r in proxi)

    # expected source set
    expected_sources = {
        "data/gm/wp24_deep_hunt/xymetox__OpelZafiraB_CanBus_dbc/LSCAN/Zafira_LSCAN.dbc",
        "data/gm/wp24_deep_hunt/leonsuv__elmdash/docs/corsa_e_pids.json",
        "data/gm/wp24_deep_hunt/sepp89117__Opel_Astra_H_opc_CAN-GaugeV2/CAN-analysis.xlsx",
        "data/gm/wp24_deep_hunt/Gershy13__dtc-lookup/src/manufacturers/gm_opel.cpp",
        "data/gm/wp24_deep_hunt/spidgorny__ampera-soc/rpi/ampera_soc/ampera.py",
        "data/stellantis/wp24_deep_hunt/drkontos__Dashboard-fap-esp32-FIAT-DIESEL/firmware/DashboardFAP/DashboardFAP.ino",
        "data/stellantis/wp24_deep_hunt/proxi_tipo356_wp24.json",
    }
    assert set(batch.sources) == expected_sources, f"sources mismatch: {set(batch.sources) ^ expected_sources}"

    assert counts == {
        "dtcs": 122,
        "dids_pids": 47 + 16 + 6 + 7,
        "proxi_coding": 4,
        "can_messages": 88,
    }, f"counts {counts}"
    batch.stats["expected_rows"] = {
        "dtcs": 122,
        "dids_pids": 76,
        "can_messages": 88,
        "proxi_coding": 4,
        "total": 290,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--selftest", action="store_true", help="run ingestion selftest")
    parser.add_argument("--data-root", default=None)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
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
