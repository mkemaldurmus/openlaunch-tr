#!/usr/bin/env python3
"""WP23 branch 3 ingestor: VAG and Fiat/FCA/Stellantis deep-hunt corpora.

Reads only local, gitignored files under ``data/`` (never writes upstream
``data/`` bytes, never uses the network, never writes SQLite) and emits a
:class:`NormalizedBatch` following the shared ``tools/ingestors/common.py``
contract.  Every row carries explicit ``source`` / ``license`` /
``confidence`` provenance and ``vehicle_verified=0``.

VAG (``data/vag/wp23_deep_hunt``)
  * rusefi-vag-oem-docs OEM DBCs: B8/Q5/D4/C7 MLB (227 messages / 1,822
    simple signals), Audi C6 ACAN (202 / 786) and pq35-cluster-simulator
    ``vw_pq.dbc`` (87 / 1,224) -> ``can_messages``.
  * rusefi OEM xlsx: PQ35/46 ACAN K-Matrix (239 messages / 2,222 signals),
    A4 B8 CAN matrix (78 / 523) -> ``can_messages``; Audi R8 2010 V10 ECU
    pinout -> 2 ``manuals`` pinout rows (170 pins per 94A/94B connector).
    Legacy OLE2 ``D4_C7_ACAN_6.9.13_02.xls`` is quarantined as
    ``legacy_ole2_xls`` (no fabricated rows).
  * vag-bap-re: 105 catalogue JSON files (2,234 BAP functions) +
    ``asg_requests_mib2.json`` (210 MIB2 ASG requests) -> ``dids_pids``.
  * golf7-gtd-dsg-pids: 40 MQB DID candidates + 2 Torque custom PIDs ->
    ``dids_pids`` (DSG/DPF metadata in ``extra``).
  * dq250-defs: 3 XDF files (216 tables / 26 constants) +
    ``F49M_DSG_conv.xml`` (98 maps) -> read-only ``dids_pids`` reference rows
    (``write_capable=False``).
  * kline-kwp1281-lib: 182 distinct hex formula/case handlers from
    ``src/KLineKWP1281Lib.cpp`` -> read-only ``routines`` (``kwp1281_formula``).
  * vag-ssp-pdfs/manifest.json: 13 verified SSP PDF metadata entries ->
    ``manuals`` (metadata only, no PDF bytes embedded).

Stellantis / Fiat-FCA (``data/stellantis/wp23_deep_hunt``)
  * DBCs -> ``can_messages``: Iveco Daily J1939 (546 / 3,642), Jeep WK/WH
    CRD (59 / 145, MIT), Jeep Wrangler 4xe can_high (165 / 231) and can_low
    (111 / 129), Stellantis DASM (23 / 85).
  * gaucho1978__BACCAble ``uds_parameters.c``: only read-only UDS 0x22
    entries (71 entries / 60 unique ECU+DID pairs) -> ``dids_pids``.
  * serverkuznetsov-afk__alfa-giulia-can-ids/giulia.json: 26 CAN IDs /
    29 signals -> ``can_messages``.
  * BiggRanger ODS files: 60 + 66 + 56 = 182 documented CAN IDs ->
    ``can_messages`` (brand jeep, alias dodge).
  * danderik88 Ducato X250 WiCAN filter: 17 decoded signals / 7 CAN IDs ->
    ``can_messages`` (MIT).
  * alierguney1 fiorino protocol.py: 20 read-only/non-writing commands
    (14 IDENTITY + 5 read-only DTC commands + 1 3E00 keep-alive) ->
    ``dids_pids``; no write/clear/seed-key commands.
  * MZULALI xj-scanner ``pc/dtc_table.py``: 232 Chrysler OBD1 SCI DTCs
    parsed with ``ast.literal_eval`` (never exec) -> ``dtcs``.
  * oem_bodybuilder_pdfs/manifest.json: 5 official PDF metadata entries ->
    ``manuals`` (metadata only, no PDF bytes embedded).

CLI::

    python3 -B tools/ingestors/wp23_vag_fiat.py --selftest
    python3 -B tools/ingestors/wp23_vag_fiat.py --json >/tmp/out.json
"""

from __future__ import annotations

import argparse
import ast
import csv
import hashlib
import json
import posixpath
import re
import sys
import zipfile
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        rel_source,
        resolve_data_root,
        selftest_cli,
    )
except (ImportError, ValueError):  # direct script execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        rel_source,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "wp23_vag_fiat"
CONF = "imported_unverified"
CONF_OEM = "oem_manual"

LIC_GPL3 = "GPL-3.0"
LIC_MIT = "MIT"
LIC_UNLIC = "unlicensed-public-github"
LIC_BACCABLE = "Custom (see LICENSE.MD)"
LIC_OEM_MANUAL = "oem-manual-local"

VAG_REL = "vag/wp23_deep_hunt"
STEL_REL = "stellantis/wp23_deep_hunt"

# ---------------------------------------------------------------------------
# Generic helpers
# ---------------------------------------------------------------------------
def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        try:
            return path.read_bytes().decode("utf-8", errors="replace")
        except OSError:
            return ""
    except OSError:
        return ""


def _read_latin(path: Path) -> str:
    try:
        return path.read_bytes().decode("latin-1")
    except OSError:
        return ""


def _rel(root: Path, path: Path) -> str:
    try:
        return "data/" + path.relative_to(root).as_posix()
    except ValueError:
        pass
    try:
        return "data/" + path.resolve().relative_to(Path(root).resolve()).as_posix()
    except (ValueError, OSError):
        try:
            return rel_source(path, root) or path.as_posix()
        except Exception:
            return path.as_posix()


def _num_value(text: Any) -> Any:
    if text is None:
        return None
    s = str(text).strip()
    if not s:
        return None
    try:
        if re.fullmatch(r"[+-]?\d+", s):
            return int(s)
        return float(s)
    except ValueError:
        return s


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


def _unique_ident(base: str, seen: set[str]) -> str:
    ident = base.upper()
    if ident not in seen:
        seen.add(ident)
        return ident
    n = 2
    while f"{base.upper()}~{n}" in seen:
        n += 1
    ident = f"{base.upper()}~{n}"
    seen.add(ident)
    return ident


def _sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


# ---------------------------------------------------------------------------
# 1. DBC parser (messages + simple non-multiplexed signals)
# ---------------------------------------------------------------------------
BO_RE = re.compile(r"^BO_\s+(\d+)\s+(\S+)\s*:\s*(\d+)\s+(\S+)")
SG_SIMPLE_RE = re.compile(
    r'^\s+SG_\s+(\S+)\s*:\s*(\d+)\|(\d+)@([01])([+-])\s*'
    r'\(([^,]+),([^)]+)\)\s*\[([^|]+)\|([^\]]+)\]\s*"([^"]*)"\s*(.*)$'
)
SG_ANY_RE = re.compile(r"^\s+SG_\s")


def _parse_dbc(path: Path) -> list[dict[str, Any]]:
    """Parse BO_ messages and simple ``SG_ name : ...`` signal definitions.

    Multiplexed signals (``SG_ name m0/M : ...``) are counted but not emitted,
    matching the WP23 corpus counts (B8 1822, C6 786, vw_pq 1224, J1939 3642,
    Jeep WK/WH 145).  No rows are fabricated for unparsed lines.
    """
    text = _read_latin(path)
    messages: list[dict[str, Any]] = []
    cur: dict[str, Any] | None = None
    for raw in text.splitlines():
        bm = BO_RE.match(raw)
        if bm:
            cur = {
                "frame_id": int(bm.group(1)),
                "name": bm.group(2),
                "dlc": int(bm.group(3)),
                "sender": bm.group(4),
                "raw_lines": [raw.strip()],
                "signals": [],
                "signal_lines": [],
                "mux_skipped": 0,
            }
            messages.append(cur)
            continue
        if SG_ANY_RE.match(raw):
            if cur is None:
                continue
            cur["raw_lines"].append(raw.strip())
            sm = SG_SIMPLE_RE.match(raw)
            if sm:
                sig = {
                    "name": sm.group(1),
                    "start_bit": int(sm.group(2)),
                    "bit_len": int(sm.group(3)),
                    "byte_order": "little" if sm.group(4) == "1" else "big",
                    "signed": sm.group(5) == "-",
                    "scale": _num_value(sm.group(6)),
                    "offset": _num_value(sm.group(7)),
                    "min": _num_value(sm.group(8)),
                    "max": _num_value(sm.group(9)),
                    "unit": sm.group(10).strip(),
                    "receivers": [
                        r.strip() for r in sm.group(11).split(",") if r.strip()
                    ],
                }
                cur["signals"].append(sig)
                cur["signal_lines"].append(raw.strip())
            else:
                cur["mux_skipped"] += 1
            continue
        if raw.strip() == "":
            # Some DBCs (e.g. vw_pq.dbc) contain blank lines inside a BO_
            # message's SG_ block; keep the current message across blanks.
            continue
        if not raw.startswith((" ", "\t")):
            cur = None
    return messages


def _frame_ident(frame_id: int) -> str:
    if frame_id <= 0x7FF:
        return f"{frame_id:03X}"
    return f"{frame_id:08X}"


DBC_SPECS: tuple[dict[str, Any], ...] = (
    {
        "key": "b8_q5_d4_c7_mlb",
        "rel": f"{VAG_REL}/rusefi-vag-oem-docs/OEM-Docs/VAG/B8_Q5_D4_C7_MLB.dbc",
        "brand": "audi",
        "vehicle": "Audi B8/Q5/D4/C7 (MLB)",
        "scope": "wp23_vag_mlb_b8_q5_d4_c7",
        "license": LIC_GPL3,
        "bus": "MLB CAN",
        "title": "B8_Q5_D4_C7_MLB.dbc",
    },
    {
        "key": "audi_c6_acan",
        "rel": f"{VAG_REL}/rusefi-vag-oem-docs/OEM-Docs/VAG/audi_c6_acan_497_01.dbc",
        "brand": "audi",
        "vehicle": "Audi C6 (A6) ACAN",
        "scope": "wp23_vag_audi_c6_acan",
        "license": LIC_GPL3,
        "bus": "ACAN",
        "title": "audi_c6_acan_497_01.dbc",
    },
    {
        "key": "vw_pq",
        "rel": f"{VAG_REL}/pq35-cluster-simulator/vw_pq.dbc",
        "brand": "volkswagen",
        "vehicle": "VW PQ35",
        "scope": "wp23_vag_vw_pq35",
        "license": LIC_UNLIC,
        "bus": "PQ35 CAN",
        "title": "vw_pq.dbc",
    },
    {
        "key": "iveco_daily_j1939",
        "rel": f"{STEL_REL}/DanielLeone__iveco-daily-can-exporter/input/j1939.dbc",
        "brand": "iveco",
        "vehicle": "Iveco Daily",
        "scope": "wp23_iveco_daily_j1939",
        "license": LIC_UNLIC,
        "bus": "J1939 CAN",
        "title": "j1939.dbc",
    },
    {
        "key": "jeep_wk_wh_crd",
        "rel": f"{STEL_REL}/latonita__jeep-canbus/jeep-wk-wh-crd.dbc",
        "brand": "jeep",
        "vehicle": "Jeep Grand Cherokee WK/WH CRD",
        "scope": "wp23_jeep_wk_wh_crd",
        "license": LIC_MIT,
        "bus": "CAN-C",
        "title": "jeep-wk-wh-crd.dbc",
    },
    {
        "key": "jeep_wrangler4xe_can_high",
        "rel": f"{STEL_REL}/robbiebyrd__CANtou/dbcs/Jeep/Wrangler 4xe/can_high.dbc",
        "brand": "jeep",
        "vehicle": "Jeep Wrangler 4xe",
        "scope": "wp23_jeep_wrangler4xe_can_high",
        "license": LIC_UNLIC,
        "bus": "CAN High",
        "title": "can_high.dbc",
    },
    {
        "key": "jeep_wrangler4xe_can_low",
        "rel": f"{STEL_REL}/robbiebyrd__CANtou/dbcs/Jeep/Wrangler 4xe/can_low.dbc",
        "brand": "jeep",
        "vehicle": "Jeep Wrangler 4xe",
        "scope": "wp23_jeep_wrangler4xe_can_low",
        "license": LIC_UNLIC,
        "bus": "CAN Low",
        "title": "can_low.dbc",
    },
    {
        "key": "stellantis_dasm",
        "rel": f"{STEL_REL}/robbiebyrd__CANtou/dbcs/Stellantis/stellantis_dasm.dbc",
        "brand": "stellantis",
        "vehicle": "Stellantis DASM",
        "scope": "wp23_stellantis_dasm",
        "license": LIC_UNLIC,
        "bus": "CAN",
        "title": "stellantis_dasm.dbc",
    },
)


def _ingest_dbc_spec(batch: NormalizedBatch, root: Path, spec: dict[str, Any]) -> None:
    path = root / spec["rel"]
    key = spec["key"]
    if not path.is_file():
        batch.add_quarantine(f"data/{spec['rel']}", "missing_file")
        batch.stats.setdefault("dbc", {})[key] = {"missing": True}
        return
    rel = _rel(root, path)
    messages = _parse_dbc(path)
    seen_msg: set[str] = set()
    seen_sig: set[str] = set()
    rows: list[dict[str, Any]] = []
    total_signals = 0
    total_mux = 0
    for msg in messages:
        frame_id = msg["frame_id"]
        msg_ident = _unique_ident(_frame_ident(frame_id), seen_msg)
        fields = {
            "format": "dbc_message",
            "frame_id": frame_id,
            "frame_id_hex": f"0x{frame_id:X}",
            "name": msg["name"],
            "dlc": msg["dlc"],
            "sender": msg["sender"],
            "signals": msg["signals"],
            "multiplexed_signals_skipped": msg["mux_skipped"],
        }
        rows.append(
            {
                "kind": "dbc_message",
                "identifier": msg_ident,
                "name": msg["name"],
                "bus": spec["bus"],
                "dlc": str(msg["dlc"]),
                "period_ms": None,
                "content": "\n".join(msg["raw_lines"]),
                "fields_json": fields,
                "brand": spec["brand"],
                "vehicle": spec["vehicle"],
                "scope": spec["scope"],
                "extra": {
                    "format": "dbc_message",
                    "dbc": path.name,
                    "source_file": rel,
                    "frame_id": frame_id,
                    "frame_id_hex": f"0x{frame_id:X}",
                    "sender": msg["sender"],
                    "signal_count": len(msg["signals"]),
                    "multiplexed_signals_skipped": msg["mux_skipped"],
                    "bus": spec["bus"],
                },
            }
        )
        for sig, raw_sig in zip(msg["signals"], msg["signal_lines"]):
            sig_ident = _unique_ident(f"{msg_ident}:{sig['name']}", seen_sig)
            rows.append(
                {
                    "kind": "dbc_signal",
                    "identifier": sig_ident,
                    "name": sig["name"],
                    "bus": spec["bus"],
                    "dlc": str(msg["dlc"]),
                    "period_ms": None,
                    "content": raw_sig,
                    "fields_json": {
                        "format": "dbc_signal",
                        "message": msg["name"],
                        "message_identifier": msg_ident,
                        "frame_id": frame_id,
                        "frame_id_hex": f"0x{frame_id:X}",
                        **sig,
                    },
                    "brand": spec["brand"],
                    "vehicle": spec["vehicle"],
                    "scope": spec["scope"],
                    "extra": {
                        "format": "dbc_signal",
                        "dbc": path.name,
                        "source_file": rel,
                        "message": msg["name"],
                        "message_identifier": msg_ident,
                        "frame_id": frame_id,
                        "frame_id_hex": f"0x{frame_id:X}",
                        "bus": spec["bus"],
                    },
                }
            )
            total_signals += 1
        total_mux += msg["mux_skipped"]
    batch.add_rows(
        "can_messages",
        rows,
        source=rel,
        license=spec["license"],
        confidence=CONF,
    )
    _register(
        batch,
        rel,
        kind="wp23_dbc",
        title=spec["title"],
        license=spec["license"],
        records=len(rows),
        confidence=CONF,
        notes=f"WP23 DBC parser: {len(messages)} messages / {total_signals} simple signals"
        f" / {total_mux} multiplexed signals skipped",
    )
    batch.stats.setdefault("dbc", {})[key] = {
        "source": rel,
        "brand": spec["brand"],
        "vehicle": spec["vehicle"],
        "scope": spec["scope"],
        "license": spec["license"],
        "messages": len(messages),
        "signals": total_signals,
        "multiplexed_signals_skipped": total_mux,
        "message_rows": len(messages),
        "signal_rows": total_signals,
        "rows": len(rows),
    }


# ---------------------------------------------------------------------------
# 2. XLSX reader (stdlib zipfile + xml.etree) + VAG xlsx corpora
# ---------------------------------------------------------------------------
XLSX_NS = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
XLSX_RNS = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"


def _read_xlsx(path: Path) -> list[tuple[str, list[tuple[int, dict[str, str]]]]]:
    """Read an xlsx workbook into ``[(sheet_name, [(rownum, {col: text})])]``."""
    out: list[tuple[str, list[tuple[int, dict[str, str]]]]] = []
    with zipfile.ZipFile(path) as zf:
        names = set(zf.namelist())
        shared: list[str] = []
        if "xl/sharedStrings.xml" in names:
            root = ET.fromstring(zf.read("xl/sharedStrings.xml"))
            for si in root.findall(f"{XLSX_NS}si"):
                shared.append("".join(t.text or "" for t in si.iter(f"{XLSX_NS}t")))
        wb = ET.fromstring(zf.read("xl/workbook.xml"))
        relmap: dict[str, str] = {}
        if "xl/_rels/workbook.xml.rels" in names:
            rels = ET.fromstring(zf.read("xl/_rels/workbook.xml.rels"))
            for r in rels:
                rid = r.attrib.get("Id")
                target = r.attrib.get("Target")
                if rid and target:
                    relmap[rid] = target
        for sh in wb.findall(f".//{XLSX_NS}sheet"):
            sheet_name = sh.attrib.get("name") or ""
            rid = sh.attrib.get(f"{XLSX_RNS}id")
            target = relmap.get(rid or "", "")
            if not target:
                continue
            target = target.replace("\\", "/")
            if target.startswith("/"):
                target = target.lstrip("/")
            elif not target.startswith("xl/"):
                target = "xl/" + target
            target = posixpath.normpath(target)
            if target not in names:
                continue
            sroot = ET.fromstring(zf.read(target))
            rows: list[tuple[int, dict[str, str]]] = []
            for row in sroot.findall(f".//{XLSX_NS}sheetData/{XLSX_NS}row"):
                try:
                    rownum = int(row.attrib.get("r") or (len(rows) + 1))
                except ValueError:
                    rownum = len(rows) + 1
                cells: dict[str, str] = {}
                sequential = 0
                for c in row.findall(f"{XLSX_NS}c"):
                    sequential += 1
                    ref = c.attrib.get("r") or ""
                    mcol = re.match(r"([A-Z]+)\d+", ref)
                    col = mcol.group(1) if mcol else chr(64 + min(sequential, 26))
                    t = c.attrib.get("t")
                    v = c.find(f"{XLSX_NS}v")
                    if t == "s" and v is not None and v.text is not None:
                        try:
                            val = shared[int(v.text)]
                        except (ValueError, IndexError):
                            val = v.text or ""
                    elif t == "inlineStr":
                        val = "".join(x.text or "" for x in c.iter(f"{XLSX_NS}t"))
                    elif v is not None:
                        val = v.text or ""
                    else:
                        val = ""
                    if str(val).strip():
                        cells[col] = str(val).strip()
                if cells:
                    rows.append((rownum, cells))
            out.append((sheet_name, rows))
    return out


def _find_xlsx_sheet(
    sheets: list[tuple[str, list[tuple[int, dict[str, str]]]]], predicate
) -> tuple[str, list[tuple[int, dict[str, str]]]] | None:
    for name, rows in sheets:
        if predicate(name):
            return name, rows
    return None


def _ingest_vag_xlsx(batch: NormalizedBatch, root: Path) -> None:
    vx = root / VAG_REL / "rusefi-vag-oem-docs" / "OEM-Docs" / "VAG"
    stats: dict[str, Any] = {}

    # ---- PQ35/46 ACAN K-Matrix xlsx -------------------------------------
    pq_path = vx / "PQ35_46_ACAN_KMatrix_V5.20.6F_20160530_MH.xlsx"
    if pq_path.is_file():
        rel = _rel(root, pq_path)
        sheets = _read_xlsx(pq_path)
        found = _find_xlsx_sheet(
            sheets, lambda n: n.strip().upper().startswith("PQ35_46_ACAN")
        )
        if found is None:
            batch.add_quarantine(rel, "missing_kmatrix_sheet")
            stats["pq35_kmatrix"] = {"missing_sheet": True}
        else:
            sheet_name, rows = found
            msgs: dict[str, dict[str, Any]] = {}
            order: list[str] = []
            row_count = 0
            void_signal_rows = 0
            for rownum, c in rows:
                if rownum < 5:
                    continue
                b_raw = c.get("B", "")
                if not b_raw.lower().startswith("0x"):
                    continue
                try:
                    frame_id = int(b_raw, 16)
                except ValueError:
                    continue
                id_hex = f"{frame_id:03X}" if frame_id <= 0xFFF else f"{frame_id:08X}"
                row_count += 1
                group = msgs.get(id_hex)
                if group is None:
                    group = {
                        "meta": {},
                        "signals": [],
                        "rows": [],
                        "void_rows": 0,
                    }
                    msgs[id_hex] = group
                    order.append(id_hex)
                meta = group["meta"]
                for label, col in (
                    ("message", "A"),
                    ("identifier_dec", "C"),
                    ("protocol", "D"),
                    ("dlc", "E"),
                    ("cycle_ms", "F"),
                    ("fast_cycle_ms", "G"),
                    ("inhibit_ms", "H"),
                    ("start_delay_ms", "I"),
                    ("message_type", "J"),
                    ("send_type", "K"),
                    ("repetitions", "L"),
                ):
                    if c.get(col) and not meta.get(label):
                        meta[label] = c[col]
                group["rows"].append(rownum)
                sig_name = c.get("M")
                if not sig_name:
                    continue
                if sig_name == "void":
                    group["void_rows"] += 1
                    void_signal_rows += 1
                    continue
                sig = {
                    "name": sig_name,
                    "start_byte": c.get("N"),
                    "start_bit": c.get("O"),
                    "length": c.get("P"),
                    "end_type": c.get("Q"),
                    "repetitions_active": c.get("R"),
                    "mux_signal": c.get("S"),
                    "mux_group": c.get("T"),
                    "init_raw": c.get("U"),
                    "error_raw": c.get("V"),
                    "sign": c.get("W"),
                    "worst_case": c.get("X"),
                    "min_raw": c.get("Y"),
                    "max_raw": c.get("Z"),
                    "phys_values": c.get("AA"),
                    "unit": c.get("AB"),
                    "offset": c.get("AC"),
                    "scale": c.get("AD"),
                    "raw_values": c.get("AE"),
                    "description": c.get("AF"),
                    "comment": c.get("CB"),
                    "xlsx_row": rownum,
                }
                sig = {k: v for k, v in sig.items() if v not in (None, "")}
                sig["name"] = sig_name
                group["signals"].append(sig)
            rows_out: list[dict[str, Any]] = []
            seen_msg: set[str] = set()
            seen_sig: set[str] = set()
            for id_hex in order:
                group = msgs[id_hex]
                meta = group["meta"]
                msg_name = meta.get("message") or f"CAN_ID_{id_hex}"
                msg_ident = _unique_ident(id_hex, seen_msg)
                rows_out.append(
                    {
                        "kind": "xlsx_kmatrix_message",
                        "identifier": msg_ident,
                        "name": msg_name,
                        "bus": "PQ35/PQ46 ACAN",
                        "dlc": meta.get("dlc"),
                        "period_ms": meta.get("cycle_ms"),
                        "content": f"{msg_name} (0x{id_hex})",
                        "fields_json": {
                            "format": "xlsx_kmatrix_message",
                            "identifier_hex": f"0x{id_hex}",
                            "message": msg_name,
                            "meta": meta,
                            "signals": group["signals"],
                            "xlsx_rows": group["rows"],
                        },
                        "brand": "volkswagen",
                        "vehicle": "VW PQ35/PQ46 ACAN",
                        "scope": "wp23_vag_pq35_46_acan",
                        "extra": {
                            "format": "xlsx_kmatrix_message",
                            "workbook": pq_path.name,
                            "sheet": sheet_name,
                            "source_file": rel,
                            "meta": meta,
                            "signal_count": len(group["signals"]),
                            "void_signal_rows": group["void_rows"],
                            "first_row": group["rows"][0] if group["rows"] else None,
                            "last_row": group["rows"][-1] if group["rows"] else None,
                        },
                    }
                )
                for sig in group["signals"]:
                    sig_ident = _unique_ident(f"{msg_ident}:{sig['name']}", seen_sig)
                    rows_out.append(
                        {
                            "kind": "xlsx_kmatrix_signal",
                            "identifier": sig_ident,
                            "name": sig["name"],
                            "bus": "PQ35/PQ46 ACAN",
                            "dlc": meta.get("dlc"),
                            "period_ms": None,
                            "content": sig.get("description") or sig.get("comment") or sig["name"],
                            "fields_json": {
                                "format": "xlsx_kmatrix_signal",
                                "message": msg_name,
                                "message_identifier": msg_ident,
                                "identifier_hex": f"0x{id_hex}",
                                **sig,
                            },
                            "brand": "volkswagen",
                            "vehicle": "VW PQ35/PQ46 ACAN",
                            "scope": "wp23_vag_pq35_46_acan",
                            "extra": {
                                "format": "xlsx_kmatrix_signal",
                                "workbook": pq_path.name,
                                "sheet": sheet_name,
                                "source_file": rel,
                                "message": msg_name,
                                "message_identifier": msg_ident,
                                "xlsx_row": sig.get("xlsx_row"),
                            },
                        }
                    )
            batch.add_rows("can_messages", rows_out, source=rel, license=LIC_GPL3, confidence=CONF)
            total_sig = sum(len(g["signals"]) for g in msgs.values())
            _register(
                batch,
                rel,
                kind="oem_kmatrix_xlsx",
                title=pq_path.name,
                license=LIC_GPL3,
                records=len(rows_out),
                confidence=CONF,
                notes="PQ35/46 ACAN OEM K-Matrix xlsx (stdlib zipfile+xml.etree)",
            )
            stats["pq35_kmatrix"] = {
                "source": rel,
                "sheet": sheet_name,
                "messages": len(msgs),
                "signals": total_sig,
                "void_signal_rows": void_signal_rows,
                "matrix_rows": row_count,
                "message_rows": len(msgs),
                "signal_rows": total_sig,
                "rows": len(rows_out),
            }
    else:
        batch.add_quarantine(f"data/{VAG_REL}/rusefi-vag-oem-docs/OEM-Docs/VAG/PQ35_46_ACAN_KMatrix_V5.20.6F_20160530_MH.xlsx", "missing_file")

    # ---- A4 B8 CAN matrix xlsx ------------------------------------------
    a4_path = vx / "A4_B8_Can.xlsx"
    if a4_path.is_file():
        rel = _rel(root, a4_path)
        sheets = _read_xlsx(a4_path)
        found = _find_xlsx_sheet(sheets, lambda n: n.strip() == "Can")
        if found is None:
            batch.add_quarantine(rel, "missing_can_sheet")
            stats["a4_b8_can"] = {"missing_sheet": True}
        else:
            sheet_name, rows = found
            msgs: dict[str, dict[str, Any]] = {}
            order: list[str] = []
            raw_signal_rows = 0
            for rownum, c in rows:
                f_raw = c.get("F", "")
                sig_name = c.get("H")
                if not f_raw or not sig_name:
                    continue
                if not re.fullmatch(r"[0-9A-Fa-f]+", f_raw):
                    continue
                try:
                    frame_id = int(f_raw, 16)
                except ValueError:
                    continue
                id_hex = f"{frame_id:03X}" if frame_id <= 0xFFF else f"{frame_id:08X}"
                raw_signal_rows += 1
                group = msgs.get(id_hex)
                if group is None:
                    group = {"id_name": None, "senders": set(), "signals": [], "rows": []}
                    msgs[id_hex] = group
                    order.append(id_hex)
                if c.get("G") and not group["id_name"]:
                    group["id_name"] = c.get("G")
                if c.get("E"):
                    group["senders"].add(c["E"])
                group["rows"].append(rownum)
                sig = {
                    "name": sig_name,
                    "id_raw": f_raw,
                    "id_hex": id_hex,
                    "sender": c.get("E"),
                    "id_name": c.get("G"),
                    "comment": c.get("I"),
                    "start_bit": c.get("J"),
                    "length": c.get("K"),
                    "byte": c.get("L"),
                    "factor": c.get("M"),
                    "offset": c.get("N"),
                    "min": c.get("O"),
                    "max": c.get("P"),
                    "unit": c.get("Q"),
                    "range": c.get("R"),
                    "bus_flags": {
                        k: c.get(k)
                        for k in ("A", "B", "C", "D")
                        if c.get(k) is not None
                    },
                    "example_bytes": {
                        k: c.get(k)
                        for k in ("S", "T", "U", "V", "W", "X", "Y", "Z")
                        if c.get(k) is not None
                    },
                    "xlsx_row": rownum,
                }
                sig = {k: v for k, v in sig.items() if v not in (None, "", {})}
                sig["name"] = sig_name
                group["signals"].append(sig)
            rows_out = []
            seen_msg = set()
            seen_sig = set()
            for id_hex in order:
                group = msgs[id_hex]
                msg_name = group["id_name"] or f"CAN ID {id_hex}"
                msg_ident = _unique_ident(id_hex, seen_msg)
                rows_out.append(
                    {
                        "kind": "xlsx_can_matrix_message",
                        "identifier": msg_ident,
                        "name": msg_name,
                        "bus": "Audi A4 B8 CAN (Antrieb/Komfort/Motor/ACC)",
                        "dlc": None,
                        "period_ms": None,
                        "content": f"{msg_name}; senders: {', '.join(sorted(group['senders']))}",
                        "fields_json": {
                            "format": "xlsx_can_matrix_message",
                            "identifier_hex": f"0x{id_hex}",
                            "message": msg_name,
                            "senders": sorted(group["senders"]),
                            "signals": group["signals"],
                            "xlsx_rows": group["rows"],
                        },
                        "brand": "audi",
                        "vehicle": "Audi A4 B8",
                        "scope": "wp23_audi_a4_b8_can",
                        "extra": {
                            "format": "xlsx_can_matrix_message",
                            "workbook": a4_path.name,
                            "sheet": sheet_name,
                            "source_file": rel,
                            "senders": sorted(group["senders"]),
                            "signal_count": len(group["signals"]),
                            "first_row": group["rows"][0] if group["rows"] else None,
                            "last_row": group["rows"][-1] if group["rows"] else None,
                        },
                    }
                )
                for sig in group["signals"]:
                    sig_ident = _unique_ident(f"{msg_ident}:{sig['name']}", seen_sig)
                    rows_out.append(
                        {
                            "kind": "xlsx_can_matrix_signal",
                            "identifier": sig_ident,
                            "name": sig["name"],
                            "bus": "Audi A4 B8 CAN (Antrieb/Komfort/Motor/ACC)",
                            "dlc": None,
                            "period_ms": None,
                            "content": sig.get("comment") or sig["name"],
                            "fields_json": {
                                "format": "xlsx_can_matrix_signal",
                                "message": msg_name,
                                "message_identifier": msg_ident,
                                "identifier_hex": f"0x{id_hex}",
                                **sig,
                            },
                            "brand": "audi",
                            "vehicle": "Audi A4 B8",
                            "scope": "wp23_audi_a4_b8_can",
                            "extra": {
                                "format": "xlsx_can_matrix_signal",
                                "workbook": a4_path.name,
                                "sheet": sheet_name,
                                "source_file": rel,
                                "message": msg_name,
                                "message_identifier": msg_ident,
                                "xlsx_row": sig.get("xlsx_row"),
                            },
                        }
                    )
            batch.add_rows("can_messages", rows_out, source=rel, license=LIC_GPL3, confidence=CONF)
            _register(
                batch,
                rel,
                kind="oem_can_matrix_xlsx",
                title=a4_path.name,
                license=LIC_GPL3,
                records=len(rows_out),
                confidence=CONF,
                notes="Audi A4 B8 OEM CAN matrix xlsx (stdlib zipfile+xml.etree)",
            )
            stats["a4_b8_can"] = {
                "source": rel,
                "sheet": sheet_name,
                "messages": len(msgs),
                "signals": raw_signal_rows,
                "unique_id_signal": len(
                    {(g_id, s["name"]) for g_id, g in msgs.items() for s in g["signals"]}
                ),
                "message_rows": len(msgs),
                "signal_rows": raw_signal_rows,
                "rows": len(rows_out),
            }
    else:
        batch.add_quarantine(f"data/{VAG_REL}/rusefi-vag-oem-docs/OEM-Docs/VAG/A4_B8_Can.xlsx", "missing_file")

    # ---- Audi R8 2010 V10 ECU pinout xlsx -------------------------------
    r8_path = vx / "Audi R8 2010 V10 ECUs Pinout.xlsx"
    if r8_path.is_file():
        rel = _rel(root, r8_path)
        sheets = _read_xlsx(r8_path)
        found = _find_xlsx_sheet(sheets, lambda n: n.strip() == "Stock Harness")
        if found is None:
            batch.add_quarantine(rel, "missing_pinout_sheet")
            stats["r8_pinout"] = {"missing_sheet": True}
        else:
            sheet_name, rows = found
            rowmap = {rn: c for rn, c in rows}
            header_a = rowmap.get(2, {}).get("B", "94A")
            header_b = rowmap.get(2, {}).get("H", "94B")
            role_a = rowmap.get(3, {}).get("B", "154-way MED9.1 Receptable")
            role_b = rowmap.get(3, {}).get("H", "154-way MED9.1 Receptable")
            sides = {
                header_a: {"pin_col": "B", "cols": ("C", "D", "E", "F"), "role": role_a, "pins": []},
                header_b: {"pin_col": "H", "cols": ("I", "J", "K", "L"), "role": role_b, "pins": []},
            }
            for rn, c in rows:
                if rn <= 4:
                    continue
                for conn, cfg in sides.items():
                    pin = c.get(cfg["pin_col"])
                    if not pin or not re.fullmatch(r"\d+(?:\.\d+)?", pin):
                        continue
                    code, func, wire, dest = (c.get(col) for col in cfg["cols"])
                    cfg["pins"].append(
                        {
                            "pin": pin,
                            "code": code,
                            "function": func,
                            "wire_color": wire,
                            "destination": dest,
                            "row": rn,
                        }
                    )
            manual_rows: list[dict[str, Any]] = []
            for conn, cfg in sides.items():
                pins = cfg["pins"]
                lines = [
                    f"Audi R8 2010 V10 ECU pinout - connector {conn} ({cfg['role']})",
                    f"Workbook: {r8_path.name}; sheet: {sheet_name}; pins: {len(pins)}",
                ]
                for p in pins:
                    lines.append(
                        f"Pin {p['pin']} | Code {p['code'] or '-'} | Function {p['function'] or '-'} "
                        f"| Wire/Color {p['wire_color'] or '-'} | Destination {p['destination'] or '-'}"
                    )
                content = "\n".join(lines)
                ident = f"AUDI_R8_2010_V10_ECU_{conn}_PINOUT".upper()
                manual_rows.append(
                    {
                        "kind": "oem_xlsx_pinout",
                        "identifier": ident,
                        "title": f"Audi R8 2010 V10 ECU pinout - connector {conn} ({cfg['role']})",
                        "path": rel,
                        "url": None,
                        "chars": len(content),
                        "keywords": {
                            "audi": True,
                            "r8": True,
                            "v10": True,
                            "pinout": True,
                            "ecu": True,
                            "oem": True,
                        },
                        "content": content,
                        "brand": "audi",
                        "scope": "r8_2010_v10",
                        "extra": {
                            "format": "oem_xlsx_pinout",
                            "workbook": r8_path.name,
                            "sheet": sheet_name,
                            "source_file": rel,
                            "connector": conn,
                            "connector_role": cfg["role"],
                            "pin_count": len(pins),
                            "pins": pins,
                            "read_only_reference": True,
                        },
                    }
                )
            batch.add_rows("manuals", manual_rows, source=rel, license=LIC_GPL3, confidence=CONF)
            _register(
                batch,
                rel,
                kind="oem_pinout_xlsx",
                title=r8_path.name,
                license=LIC_GPL3,
                records=len(manual_rows),
                confidence=CONF,
                notes="Audi R8 2010 V10 ECU pinout metadata/xlsx parse (stdlib zipfile+xml.etree)",
            )
            stats["r8_pinout"] = {
                "source": rel,
                "sheet": sheet_name,
                "connectors": {k: len(v["pins"]) for k, v in sides.items()},
                "pin_rows": sum(len(v["pins"]) for v in sides.values()),
                "manual_rows": len(manual_rows),
            }
    else:
        batch.add_quarantine(f"data/{VAG_REL}/rusefi-vag-oem-docs/OEM-Docs/VAG/Audi R8 2010 V10 ECUs Pinout.xlsx", "missing_file")

    # ---- Legacy OLE2 .xls (D4/C7 ACAN) ----------------------------------
    xls_path = vx / "D4_C7_ACAN_6.9.13_02.xls"
    if xls_path.is_file():
        rel = _rel(root, xls_path)
        magic = xls_path.read_bytes()[:8]
        if magic == bytes.fromhex("d0cf11e0a1b11ae1"):
            batch.add_quarantine(rel, "legacy_ole2_xls")
            _register(
                batch,
                rel,
                kind="oem_kmatrix_xls_legacy",
                title=xls_path.name,
                license=LIC_GPL3,
                records=0,
                confidence=CONF,
                notes="Legacy OLE2 binary .xls; stdlib cannot parse BIFF; quarantined as legacy_ole2_xls (0 rows fabricated)",
            )
            stats["d4_c7_xls"] = {
                "source": rel,
                "quarantined": True,
                "reason": "legacy_ole2_xls",
                "magic": magic.hex(),
                "rows": 0,
            }
        else:
            batch.add_quarantine(rel, "unexpected_xls_magic")
            stats["d4_c7_xls"] = {
                "source": rel,
                "quarantined": True,
                "reason": "unexpected_xls_magic",
                "magic": magic.hex(),
                "rows": 0,
            }
    else:
        batch.add_quarantine(f"data/{VAG_REL}/rusefi-vag-oem-docs/OEM-Docs/VAG/D4_C7_ACAN_6.9.13_02.xls", "missing_file")
        stats["d4_c7_xls"] = {"missing": True, "rows": 0}
    batch.stats["vag_xlsx"] = stats


# ---------------------------------------------------------------------------
# 3. VAG BAP catalogue + MIB2 ASG requests
# ---------------------------------------------------------------------------
def _ingest_vag_bap(batch: NormalizedBatch, root: Path) -> None:
    base = root / VAG_REL / "vag-bap-re" / "data"
    cat_dir = base / "catalogue"
    stats: dict[str, Any] = {
        "catalogue_files": 0,
        "functions": 0,
        "asg_requests": 0,
        "rows": 0,
    }
    func_rows: list[dict[str, Any]] = []
    if cat_dir.is_dir():
        files = sorted(cat_dir.glob("*.json"))
        stats["catalogue_files"] = len(files)
        for path in files:
            rel = _rel(root, path)
            try:
                data = json.loads(_read_text(path))
            except (json.JSONDecodeError, OSError) as exc:
                batch.add_quarantine(rel, f"json_parse_error: {exc}")
                continue
            lsg = data.get("lsg")
            lsg_name = data.get("lsg_name")
            df = data.get("df")
            funcs = data.get("functions") or []
            if not isinstance(funcs, list):
                batch.add_quarantine(rel, "invalid_catalogue_functions")
                continue
            for func in funcs:
                if not isinstance(func, dict):
                    continue
                fct = func.get("fct")
                name = func.get("name") or f"BAP function {fct}"
                ident = f"BAP_LSG{int(lsg):02d}_DF{df}_FCT{int(fct):03d}".upper()
                extra = {
                    "format": "vag_bap_function",
                    "protocol": "vag_bap",
                    "lsg": lsg,
                    "lsg_name": lsg_name,
                    "df": df,
                    "source_file": path.name,
                    "function": func,
                }
                for k in (
                    "fct",
                    "class",
                    "type",
                    "tx_size",
                    "rx_size",
                    "variable",
                    "layout",
                    "logged_in_car",
                    "simulated",
                ):
                    if k in func:
                        extra[k] = func[k]
                func_rows.append(
                    {
                        "kind": "vag_bap_function",
                        "identifier": ident,
                        "source": rel,
                        "name": name,
                        "description": f"BAP {func.get('class')} {func.get('type')} "
                        f"LSG {lsg} ({lsg_name}) DF {df} fct {fct}",
                        "brand": "vag",
                        "scope": "vag_bap_catalogue",
                        "header": str(lsg) if lsg is not None else None,
                        "ecu": None,
                        "unit": None,
                        "formula": f"fct={fct}; class={func.get('class')}; type={func.get('type')}; "
                        f"tx={func.get('tx_size')}; rx={func.get('rx_size')}",
                        "aliases": [name, f"LSG{lsg}"],
                        "extra": extra,
                    }
                )
            _register(
                batch,
                rel,
                kind="vag_bap_catalogue_json",
                title=path.name,
                license=LIC_MIT,
                records=len(funcs),
                confidence=CONF,
                notes=f"VAG BAP catalogue LSG {lsg} ({lsg_name}) DF {df}",
            )
    else:
        batch.add_quarantine(f"data/{VAG_REL}/vag-bap-re/data/catalogue", "missing_dir")

    asg_rows: list[dict[str, Any]] = []
    asg_path = base / "asg_requests_mib2.json"
    if asg_path.is_file():
        rel = _rel(root, asg_path)
        try:
            asg = json.loads(_read_text(asg_path))
        except (json.JSONDecodeError, OSError) as exc:
            batch.add_quarantine(rel, f"json_parse_error: {exc}")
            asg = []
        if not isinstance(asg, list):
            batch.add_quarantine(rel, "invalid_asg_list")
            asg = []
        for idx, req in enumerate(asg, 1):
            if not isinstance(req, dict):
                continue
            lsg = req.get("lsg")
            df = req.get("df")
            fct = req.get("fct")
            opcode = req.get("opcode")
            what = req.get("what") or f"ASG request {idx}"
            ident = (
                f"BAP_ASG_{idx:03d}_LSG{int(lsg):02d}_DF{df}_FCT{int(fct):03d}"
            ).upper()
            asg_rows.append(
                {
                    "kind": "vag_bap_asg_request",
                    "identifier": ident,
                    "source": rel,
                    "name": what,
                    "description": f"{opcode} {what} (LSG {lsg} DF {df} fct {fct})",
                    "brand": "vag",
                    "scope": "vag_bap_asg_mib2",
                    "header": str(lsg) if lsg is not None else None,
                    "ecu": None,
                    "unit": None,
                    "formula": f"opcode={opcode}; bytes={req.get('bytes')}; base={req.get('base')}",
                    "aliases": [opcode] if opcode else [],
                    "extra": {
                        "format": "vag_bap_asg_request",
                        "protocol": "vag_bap",
                        "source_file": asg_path.name,
                        "index": idx,
                        "request": req,
                        **{k: req.get(k) for k in ("lsg", "df", "fct", "opcode", "what", "bytes", "base", "status")},
                    },
                }
            )
        _register(
            batch,
            rel,
            kind="vag_bap_asg_requests_json",
            title=asg_path.name,
            license=LIC_MIT,
            records=len(asg_rows),
            confidence=CONF,
            notes="VAG BAP MIB2 ASG requests",
        )
    else:
        batch.add_quarantine(f"data/{VAG_REL}/vag-bap-re/data/asg_requests_mib2.json", "missing_file")

    batch.add_rows("dids_pids", func_rows + asg_rows, source=None, license=LIC_MIT, confidence=CONF)
    # add_rows with source=None uses each row's source; set it above.
    stats["functions"] = len(func_rows)
    stats["asg_requests"] = len(asg_rows)
    stats["rows"] = len(func_rows) + len(asg_rows)
    stats["lsg_count"] = len({r["extra"]["lsg"] for r in func_rows})
    stats["asg_lsg_count"] = len({r["extra"]["lsg"] for r in asg_rows})
    batch.stats["bap"] = stats


# ---------------------------------------------------------------------------
# 4. Golf 7 GTD / DSG MQB DID candidates + Torque custom PIDs
# ---------------------------------------------------------------------------
def _ingest_golf7(batch: NormalizedBatch, root: Path) -> None:
    base = root / VAG_REL / "golf7-gtd-dsg-pids"
    cand_path = base / "research" / "vag_mqb_did_candidates.csv"
    torque_path = base / "Torque_customPID_Golf_7_GTD_DSG.csv"
    rows_out: list[dict[str, Any]] = []
    stats: dict[str, Any] = {
        "candidates": 0,
        "torque_pids": 0,
        "subsystems": {},
        "rows": 0,
    }
    if cand_path.is_file():
        rel = _rel(root, cand_path)
        try:
            records = list(csv.DictReader(cand_path.open(newline="", encoding="utf-8-sig")))
        except (OSError, csv.Error) as exc:
            batch.add_quarantine(rel, f"csv_parse_error: {exc}")
            records = []
        sub_counter: Counter[str] = Counter()
        for rec in records:
            mode_pid = (rec.get("mode_pid") or "").strip().upper()
            if not mode_pid:
                continue
            subsystem = (rec.get("subsystem") or "").strip().lower()
            sub_counter[subsystem] += 1
            did = mode_pid[2:] if mode_pid.startswith("22") and len(mode_pid) == 6 else mode_pid
            service = mode_pid[:2] if len(mode_pid) >= 2 else None
            rows_out.append(
                {
                    "kind": "vag_mqb_did_candidate",
                    "identifier": mode_pid,
                    "name": (rec.get("name") or mode_pid).strip(),
                    "description": (rec.get("notes") or "").strip() or None,
                    "brand": "volkswagen",
                    "scope": "mqb_golf7_gtd_dsg",
                    "header": (rec.get("request_header") or "").strip() or None,
                    "ecu": (rec.get("response_header") or "").strip() or None,
                    "unit": (rec.get("unit") or "").strip() or None,
                    "formula": (rec.get("formula") or "").strip() or None,
                    "aliases": [mode_pid, did],
                    "extra": {
                        "format": "vag_mqb_did_candidate",
                        "subsystem": subsystem,
                        "mode_pid": mode_pid,
                        "did": did,
                        "service": service,
                        "required_session": (rec.get("required_session") or "").strip() or None,
                        "status": (rec.get("status") or "").strip() or None,
                        "source_ref": (rec.get("source") or "").strip() or None,
                        "notes": (rec.get("notes") or "").strip() or None,
                        "request_header": (rec.get("request_header") or "").strip() or None,
                        "response_header": (rec.get("response_header") or "").strip() or None,
                        "protocol": "UDS 0x22 read DID on CAN",
                        "vehicle": "VW Golf 7 GTD",
                        "dsg": subsystem == "dsg",
                        "dpf": subsystem == "dpf",
                    },
                }
            )
        _register(
            batch,
            rel,
            kind="vag_mqb_did_candidates_csv",
            title=cand_path.name,
            license=LIC_UNLIC,
            records=len(records),
            confidence=CONF,
            notes="VW Golf 7 GTD MQB DID candidates (DSG/DPF/engine/battery/cluster)",
        )
        stats["candidates"] = len(records)
        stats["subsystems"] = dict(sorted(sub_counter.items()))
    else:
        batch.add_quarantine(
            f"data/{VAG_REL}/golf7-gtd-dsg-pids/research/vag_mqb_did_candidates.csv",
            "missing_file",
        )

    torque_count = 0
    if torque_path.is_file():
        rel = _rel(root, torque_path)
        try:
            with torque_path.open(newline="", encoding="utf-8-sig") as fh:
                raw_rows = list(csv.reader(fh))
        except (OSError, csv.Error) as exc:
            batch.add_quarantine(rel, f"csv_parse_error: {exc}")
            raw_rows = []
        if raw_rows:
            header = [h.strip().strip('"').strip() for h in raw_rows[0]]
            for raw in raw_rows[1:]:
                if not any(str(x).strip() for x in raw):
                    continue
                rec = {header[i] if i < len(header) else f"col{i}": raw[i] for i in range(len(raw))}
                mode_raw = (rec.get("ModeAndPID") or "").strip().strip('"')
                if not mode_raw:
                    continue
                mode_pid = mode_raw[2:] if mode_raw.lower().startswith("0x") else mode_raw
                mode_pid = mode_pid.strip().upper()
                name = (rec.get("Name") or "").strip()
                short = (rec.get("ShortName") or "").strip()
                name_l = name.lower()
                if "dsg" in name_l or "transmission" in name_l:
                    subsystem = "dsg"
                elif "oil temperature" in name_l:
                    subsystem = "engine"
                else:
                    subsystem = "unknown"
                did = mode_pid[2:] if mode_pid.startswith("22") and len(mode_pid) == 6 else mode_pid
                torque_count += 1
                rows_out.append(
                    {
                        "kind": "vag_mqb_torque_pid",
                        "identifier": mode_pid,
                        "name": name or mode_pid,
                        "description": short or None,
                        "brand": "volkswagen",
                        "scope": "mqb_golf7_gtd_dsg",
                        "header": (rec.get("Header") or "").strip() or None,
                        "ecu": None,
                        "unit": (rec.get("Units") or "").strip() or None,
                        "formula": (rec.get("Equation") or "").strip() or None,
                        "min_value": (rec.get("Min Value") or "").strip() or None,
                        "max_value": (rec.get("Max Value") or "").strip() or None,
                        "aliases": [short] if short else [],
                        "extra": {
                            "format": "vag_mqb_torque_pid",
                            "mode_pid": mode_pid,
                            "did": did,
                            "service": mode_pid[:2] if len(mode_pid) >= 2 else None,
                            "subsystem": subsystem,
                            "dsg": subsystem == "dsg",
                            "dpf": False,
                            "short_name": short or None,
                            "min_value": (rec.get("Min Value") or "").strip() or None,
                            "max_value": (rec.get("Max Value") or "").strip() or None,
                            "units": (rec.get("Units") or "").strip() or None,
                            "header": (rec.get("Header") or "").strip() or None,
                            "start_diagnostic": rec.get("startDiagnostic"),
                            "stop_diagnostic": rec.get("stopDiagnostic"),
                            "scale": (rec.get("Scale") or "").strip() or None,
                            "vehicle": "VW Golf 7 GTD DSG",
                            "protocol": "Torque custom PID / UDS 0x22 on CAN",
                        },
                    }
                )
        _register(
            batch,
            rel,
            kind="vag_mqb_torque_custom_pid_csv",
            title=torque_path.name,
            license=LIC_UNLIC,
            records=torque_count,
            confidence=CONF,
            notes="VW Golf 7 GTD DSG Torque Pro custom PIDs",
        )
    else:
        batch.add_quarantine(
            f"data/{VAG_REL}/golf7-gtd-dsg-pids/Torque_customPID_Golf_7_GTD_DSG.csv",
            "missing_file",
        )

    # Rows must carry their own per-file source.  Set source on each row.
    for row in rows_out:
        if row["kind"] == "vag_mqb_did_candidate":
            row["source"] = _rel(root, cand_path)
        else:
            row["source"] = _rel(root, torque_path)
    batch.add_rows("dids_pids", rows_out, source=None, license=LIC_UNLIC, confidence=CONF)
    stats["torque_pids"] = torque_count
    stats["rows"] = len(rows_out)
    batch.stats["golf7"] = stats


# ---------------------------------------------------------------------------
# 5. DQ250 XDF definitions + F49M conversion XML (read-only reference rows)
# ---------------------------------------------------------------------------
def _xdf_axis_info(axis: ET.Element) -> dict[str, Any]:
    info: dict[str, Any] = {"id": axis.attrib.get("id"), "uniqueid": axis.attrib.get("uniqueid")}
    ed = axis.find("EMBEDDEDDATA")
    if ed is not None:
        info["embedded_data"] = dict(ed.attrib)
    for tag in (
        "units",
        "indexcount",
        "decimalpl",
        "datatype",
        "unittype",
        "outputtype",
        "embedinfo",
        "min",
        "max",
        "LABEL",
    ):
        el = axis.find(tag)
        if el is None:
            continue
        if el.attrib:
            info[tag.lower()] = dict(el.attrib)
        elif el.text and el.text.strip():
            info[tag.lower()] = el.text.strip()
    math = axis.find("MATH")
    if math is not None:
        info["math"] = math.attrib.get("equation")
    return info


def _slug(text: str, maxlen: int = 40) -> str:
    s = re.sub(r"[^A-Za-z0-9]+", "_", text).strip("_").upper()
    return (s[:maxlen].strip("_") or "MAP")


def _ingest_dq250(batch: NormalizedBatch, root: Path) -> None:
    base = root / VAG_REL / "dq250-defs"
    stats: dict[str, Any] = {
        "files": {},
        "tables": 0,
        "constants": 0,
        "conv_maps": 0,
        "rows": 0,
    }
    rows_out: list[dict[str, Any]] = []
    for fname in ("F45M_DSG.xdf", "F49M_DSG.xdf", "F50M_DSG.xdf"):
        path = base / fname
        if not path.is_file():
            batch.add_quarantine(f"data/{VAG_REL}/dq250-defs/{fname}", "missing_file")
            continue
        rel = _rel(root, path)
        try:
            tree = ET.parse(path)
            xroot = tree.getroot()
        except (ET.ParseError, OSError) as exc:
            batch.add_quarantine(rel, f"xml_parse_error: {exc}")
            continue
        tables = xroot.findall(".//XDFTABLE")
        consts = xroot.findall(".//XDFCONSTANT")
        stem = path.stem.upper()
        f_rows = 0
        for tbl in tables:
            uid = (tbl.attrib.get("uniqueid") or "").strip().upper()
            title = (tbl.findtext("title") or "").strip() or uid
            desc = (tbl.findtext("description") or "").strip() or None
            cat_el = tbl.find("CATEGORYMEM")
            category = cat_el.attrib.get("category") if cat_el is not None else None
            axes = [_xdf_axis_info(a) for a in tbl.findall("XDFAXIS")]
            first = axes[0] if axes else {}
            row = {
                "kind": "dq250_tcu_table",
                "identifier": f"DQ250_{stem}_TABLE_{uid}".upper(),
                "source": rel,
                "name": title,
                "description": desc,
                "brand": "volkswagen",
                "scope": "dsg_dq250",
                "header": first.get("embedded_data", {}).get("mmedaddress"),
                "ecu": "DQ250 TCU (offline definition)",
                "unit": first.get("units"),
                "formula": first.get("math"),
                "aliases": ["DSG", "DQ250"],
                "extra": {
                    "format": "dq250_xdf_table",
                    "subsystem": "dsg_dq250",
                    "xdf_file": fname,
                    "source_file": rel,
                    "uniqueid": uid,
                    "title": title,
                    "description": desc,
                    "category": category,
                    "axes": axes,
                    "read_only_reference": True,
                    "write_capable": False,
                },
            }
            rows_out.append(row)
            f_rows += 1
        for const in consts:
            uid = (const.attrib.get("uniqueid") or "").strip().upper()
            title = (const.findtext("title") or "").strip() or uid
            desc = (const.findtext("description") or "").strip() or None
            ed = const.find("EMBEDDEDDATA")
            math = const.find("MATH")
            row = {
                "kind": "dq250_constant",
                "identifier": f"DQ250_{stem}_CONST_{uid}".upper(),
                "source": rel,
                "name": title,
                "description": desc,
                "brand": "volkswagen",
                "scope": "dsg_dq250",
                "header": ed.attrib.get("mmedaddress") if ed is not None else None,
                "ecu": "DQ250 TCU (offline definition)",
                "unit": (const.findtext("units") or "").strip() or None,
                "formula": math.attrib.get("equation") if math is not None else None,
                "aliases": ["DSG", "DQ250"],
                "extra": {
                    "format": "dq250_xdf_constant",
                    "subsystem": "dsg_dq250",
                    "xdf_file": fname,
                    "source_file": rel,
                    "uniqueid": uid,
                    "title": title,
                    "description": desc,
                    "embedded_data": dict(ed.attrib) if ed is not None else None,
                    "read_only_reference": True,
                    "write_capable": False,
                },
            }
            rows_out.append(row)
            f_rows += 1
        _register(
            batch,
            rel,
            kind="dq250_xdf",
            title=fname,
            license=LIC_UNLIC,
            records=f_rows,
            confidence=CONF,
            notes="DQ250 DSG XDF definitions (read-only reference rows; no write capability)",
        )
        stats["files"][fname] = {
            "source": rel,
            "tables": len(tables),
            "constants": len(consts),
            "rows": f_rows,
        }
        stats["tables"] += len(tables)
        stats["constants"] += len(consts)

    conv_path = base / "F49M_DSG_conv.xml"
    conv_count = 0
    if conv_path.is_file():
        rel = _rel(root, conv_path)
        try:
            conv_root = ET.parse(conv_path).getroot()
        except (ET.ParseError, OSError) as exc:
            batch.add_quarantine(rel, f"xml_parse_error: {exc}")
            conv_root = None
        if conv_root is not None:
            maps = conv_root.findall(".//map")
            for idx, m in enumerate(maps, 1):
                name = (m.attrib.get("name") or f"Map {idx}").strip()
                children = []
                for ch in list(m):
                    children.append({"tag": ch.tag, "attrib": dict(ch.attrib)})
                data_el = m.find("data")
                cols_el = m.find("cols")
                formula = data_el.attrib.get("func_2val") if data_el is not None else None
                unit = None
                if cols_el is not None:
                    unit = cols_el.attrib.get("metric")
                if unit is None and data_el is not None:
                    unit = data_el.attrib.get("metric")
                rows_out.append(
                    {
                        "kind": "dq250_tcu_conv_map",
                        "identifier": f"DQ250_F49M_DSG_CONV_{idx:03d}_{_slug(name)}".upper(),
                        "source": rel,
                        "name": name,
                        "description": (m.attrib.get("help") or "").strip() or None,
                        "brand": "volkswagen",
                        "scope": "dsg_dq250",
                        "header": data_el.attrib.get("offset") if data_el is not None else None,
                        "ecu": "DQ250 TCU (F49M conversion definition)",
                        "unit": unit,
                        "formula": formula,
                        "aliases": [m.attrib.get("class") or "DQ250"],
                        "extra": {
                            "format": "dq250_conv_xml_map",
                            "subsystem": "dsg_dq250",
                            "conv_file": conv_path.name,
                            "source_file": rel,
                            "index": idx,
                            "name": name,
                            "class": m.attrib.get("class"),
                            "type": m.attrib.get("type"),
                            "help": m.attrib.get("help"),
                            "children": children,
                            "read_only_reference": True,
                            "write_capable": False,
                        },
                    }
                )
                conv_count += 1
            _register(
                batch,
                rel,
                kind="dq250_conv_xml",
                title=conv_path.name,
                license=LIC_UNLIC,
                records=conv_count,
                confidence=CONF,
                notes="DQ250 F49M conversion XML maps (read-only reference rows; no write capability)",
            )
    else:
        batch.add_quarantine(f"data/{VAG_REL}/dq250-defs/F49M_DSG_conv.xml", "missing_file")

    batch.add_rows("dids_pids", rows_out, source=None, license=LIC_UNLIC, confidence=CONF)
    # Rows already carry source set above? set fallback by kind if absent.
    stats["conv_maps"] = conv_count
    stats["rows"] = len(rows_out)
    batch.stats["dq250"] = stats


# ---------------------------------------------------------------------------
# 6. KWP1281 formula/handler metadata from KLineKWP1281Lib.cpp
# ---------------------------------------------------------------------------
def _ingest_kline_kwp1281(batch: NormalizedBatch, root: Path) -> None:
    path = root / VAG_REL / "kline-kwp1281-lib" / "src" / "KLineKWP1281Lib.cpp"
    if not path.is_file():
        batch.add_quarantine(
            f"data/{VAG_REL}/kline-kwp1281-lib/src/KLineKWP1281Lib.cpp", "missing_file"
        )
        batch.stats["kwp1281"] = {"formulas": 0}
        return
    rel = _rel(root, path)
    lines = _read_text(path).splitlines()
    func_re = re.compile(r"\bKLineKWP1281Lib::(\w+)\s*\(")
    case_re = re.compile(r"^\s*case\s+(0x[0-9A-Fa-f]+)\s*:\s*(.*?)\s*$")
    forms: dict[int, list[dict[str, Any]]] = defaultdict(list)
    cur_func: str | None = None
    for lineno, line in enumerate(lines, 1):
        stripped = line.strip()
        if not stripped.startswith(("//", "*", "/*")):
            fm = func_re.search(line)
            if fm and not line.rstrip().endswith(";"):
                cur_func = fm.group(1)
        cm = case_re.match(line)
        if not cm:
            continue
        value = int(cm.group(1), 16)
        rest = cm.group(2)
        if "//" in rest:
            code, comment = rest.split("//", 1)
            code = code.strip()
            comment = comment.strip()
        else:
            code = rest.strip()
            comment = ""
        if not code:
            for j in range(lineno, min(lineno + 7, len(lines))):
                nxt = lines[j].strip()
                if not nxt:
                    continue
                if nxt.startswith(("case ", "default")):
                    break
                if "//" in nxt:
                    c1, c2 = nxt.split("//", 1)
                    c1 = c1.strip()
                    c2 = c2.strip()
                else:
                    c1, c2 = nxt, ""
                if not comment and c2:
                    comment = c2
                if c1 and c1 not in ("{", "}"):
                    code = c1
                    break
        forms[value].append(
            {
                "function": cur_func,
                "line": lineno,
                "code": code or None,
                "comment": comment or None,
            }
        )

    rows: list[dict[str, Any]] = []
    for value in sorted(forms):
        occ = forms[value]
        xx = f"{value:02X}"
        roles = sorted({o["function"] for o in occ if o["function"]})
        comments: list[str] = []
        for o in occ:
            if o["comment"] and o["comment"] not in comments:
                comments.append(o["comment"])
        label = None
        value_unit = None
        val_occ = [o for o in occ if o["function"] == "getMeasurementValue"]
        for o in val_occ:
            cmt = (o["comment"] or "").strip()
            if not cmt or cmt == "N/A":
                continue
            m = re.match(r"^(.*?)\s*\[([^\]]+)\]$", cmt)
            if m:
                label = m.group(1).strip()
                value_unit = m.group(2).strip()
            else:
                label = cmt
            break
        # Fall back to any informative comment.
        if not label:
            for cmt in comments:
                if cmt and cmt != "N/A":
                    label = re.sub(r"\s+", " ", cmt).strip()
                    break
        expression = None
        unit_constant = None
        for o in occ:
            code = o["code"] or ""
            if o["function"] == "getMeasurementValue" and code.startswith("return "):
                expression = code
                break
        for o in occ:
            code = o["code"] or ""
            m = re.search(r"unit_pointer\s*=\s*([A-Za-z0-9_]+)", code)
            if m:
                unit_constant = m.group(1)
                break
        name = f"KWP1281 formula 0x{xx}"
        if label:
            name += f" - {label}"
        desc_parts = []
        if comments:
            desc_parts.append("; ".join(dict.fromkeys(c for c in comments if c)))
        if roles:
            desc_parts.append("handlers: " + ", ".join(roles))
        description = " | ".join(desc_parts) or f"KWP1281 measurement formula 0x{xx}"
        rows.append(
            {
                "kind": "kwp1281_formula",
                "identifier": f"KWP1281_0X{xx}".upper(),
                "name": name,
                "description": description,
                "ecu": "VAG K-Line ECU (KWP1281)",
                "routine_id": f"0x{xx}",
                "options": ", ".join(roles) or None,
                "procedure": expression or unit_constant,
                "brand": "vag",
                "scope": "vag_kwp1281",
                "extra": {
                    "format": "kwp1281_formula_handler",
                    "source_file": rel,
                    "formula_byte": value,
                    "formula_hex": f"0x{xx}",
                    "label": label,
                    "value_unit_comment": value_unit,
                    "value_expression": expression,
                    "unit_constant": unit_constant,
                    "roles": roles,
                    "comments": comments,
                    "occurrences": occ,
                    "read_only_reference": True,
                    "write_capable": False,
                },
            }
        )
    batch.add_rows("routines", rows, source=rel, license=LIC_GPL3, confidence=CONF)
    _register(
        batch,
        rel,
        kind="kwp1281_formula_handlers_cpp",
        title="KLineKWP1281Lib.cpp",
        license=LIC_GPL3,
        records=len(rows),
        confidence=CONF,
        notes="182 distinct hex KWP1281 formula/case handlers extracted read-only from switch cases",
    )
    batch.stats["kwp1281"] = {
        "source": rel,
        "formulas": len(rows),
        "roles": sorted(
            {o["function"] for occ in forms.values() for o in occ if o["function"]}
        ),
        "with_comment": sum(1 for v in forms if any(o["comment"] for o in forms[v])),
        "with_code": sum(1 for v in forms if any(o["code"] for o in forms[v])),
    }


# ---------------------------------------------------------------------------
# 7. SSP PDF manifest + OEM bodybuilder PDF manifest (metadata only)
# ---------------------------------------------------------------------------
def _ingest_ssp(batch: NormalizedBatch, root: Path) -> None:
    manifest_path = root / VAG_REL / "vag-ssp-pdfs" / "manifest.json"
    stats: dict[str, Any] = {"entries": 0, "rows": 0, "sha256_verified": 0}
    if not manifest_path.is_file():
        batch.add_quarantine(f"data/{VAG_REL}/vag-ssp-pdfs/manifest.json", "missing_file")
        batch.stats["ssp"] = stats
        return
    mrel = _rel(root, manifest_path)
    try:
        manifest = json.loads(_read_text(manifest_path))
    except (json.JSONDecodeError, OSError) as exc:
        batch.add_quarantine(mrel, f"json_parse_error: {exc}")
        batch.stats["ssp"] = stats
        return
    files = manifest.get("files") if isinstance(manifest, dict) else manifest
    if not isinstance(files, list):
        files = []
    rows: list[dict[str, Any]] = []
    for entry in files:
        if not isinstance(entry, dict) or not entry.get("file"):
            continue
        pdf_path = manifest_path.parent / str(entry["file"])
        if not pdf_path.is_file():
            batch.add_quarantine(
                _rel(root, pdf_path), "missing_pdf"
            )
            continue
        rel_pdf = _rel(root, pdf_path)
        sha = _sha256(pdf_path)
        size_ok = pdf_path.stat().st_size == entry.get("size_bytes")
        sha_ok = sha == entry.get("sha256")
        if sha_ok:
            stats["sha256_verified"] += 1
        else:
            batch.add_quarantine(rel_pdf, "sha256_mismatch")
        if not size_ok and sha_ok:
            batch.add_quarantine(rel_pdf, "size_mismatch")
        stem = pdf_path.stem  # e.g. ssp_202
        m = re.match(r"ssp_?(\d+)$", stem, re.IGNORECASE)
        ident = f"SSP_{m.group(1)}" if m else stem.upper()
        title = entry.get("title") or pdf_path.name
        source_url = entry.get("source_url")
        content = (
            f"SSP PDF metadata only (no PDF bytes embedded): {title}; file {entry['file']}; "
            f"size {entry.get('size_bytes')} bytes; sha256 {sha}; source {source_url}"
        )
        rows.append(
            {
                "kind": "oem_ssp_pdf",
                "identifier": ident,
                "source": rel_pdf,
                "title": title,
                "path": rel_pdf,
                "url": source_url,
                "chars": len(content),
                "keywords": {
                    "ssp": True,
                    "pdf": True,
                    "volkswagen": True,
                    "oem": True,
                },
                "content": content,
                "brand": "volkswagen",
                "scope": "vag_ssp",
                "extra": {
                    "format": "oem_ssp_pdf_manifest_entry",
                    "file": entry["file"],
                    "source_url": source_url,
                    "size_bytes": entry.get("size_bytes"),
                    "sha256": entry.get("sha256"),
                    "sha256_verified": sha_ok and size_ok,
                    "license": entry.get("license"),
                    "confidence": entry.get("confidence"),
                    "vehicle_verified": False,
                    "manifest": mrel,
                    "dataset_source": manifest.get("source") if isinstance(manifest, dict) else None,
                    "pdf_bytes_embedded": False,
                    "text_extracted": False,
                },
            }
        )
        _register(
            batch,
            rel_pdf,
            kind="oem_ssp_pdf",
            title=title,
            license=entry.get("license") or LIC_OEM_MANUAL,
            records=1,
            confidence=entry.get("confidence") or CONF_OEM,
            url=source_url,
            notes=f"SSP PDF metadata only; sha256={entry.get('sha256')}; manifest={mrel}",
        )
    batch.add_rows(
        "manuals",
        rows,
        source=None,
        license=LIC_OEM_MANUAL,
        confidence=CONF_OEM,
    )
    _register(
        batch,
        mrel,
        kind="oem_ssp_pdf_manifest",
        title="manifest.json",
        license=LIC_OEM_MANUAL,
        records=len(rows),
        confidence=CONF_OEM,
        notes="VAG SSP PDF manifest (13 verified entries; metadata only)",
    )
    stats["entries"] = len(files)
    stats["rows"] = len(rows)
    batch.stats["ssp"] = stats


BODYBUILDER_INFO: dict[str, tuple[str, str, list[str]]] = {
    "fms_truck_standard_v05_2024.pdf": (
        "iveco",
        "FMS Truck Standard v05 2024",
        ["iveco", "fms"],
    ),
    "fms_truck_connector_v02_2012.pdf": (
        "iveco",
        "FMS Truck Connector v02 2012",
        ["iveco", "fms"],
    ),
    "ram_promaster_vf_power_conn_2015.pdf": (
        "ram",
        "RAM ProMaster 2015 VF Power Connector",
        ["ram", "fiat"],
    ),
    "ram_upfitter_wiring_2014.pdf": (
        "ram",
        "RAM Upfitter Wiring 2014",
        ["ram"],
    ),
    "ram_electrical_mod_2015.pdf": (
        "ram",
        "RAM Electrical Modification 2015",
        ["ram"],
    ),
}


def _ingest_bodybuilder(batch: NormalizedBatch, root: Path) -> None:
    manifest_path = root / STEL_REL / "oem_bodybuilder_pdfs" / "manifest.json"
    stats: dict[str, Any] = {
        "entries": 0,
        "rows": 0,
        "brands": {},
        "sha256_verified": 0,
    }
    if not manifest_path.is_file():
        batch.add_quarantine(
            f"data/{STEL_REL}/oem_bodybuilder_pdfs/manifest.json", "missing_file"
        )
        batch.stats["bodybuilder"] = stats
        return
    mrel = _rel(root, manifest_path)
    try:
        manifest = json.loads(_read_text(manifest_path))
    except (json.JSONDecodeError, OSError) as exc:
        batch.add_quarantine(mrel, f"json_parse_error: {exc}")
        batch.stats["bodybuilder"] = stats
        return
    entries = manifest if isinstance(manifest, list) else manifest.get("files") or []
    rows: list[dict[str, Any]] = []
    brands: Counter[str] = Counter()
    for entry in entries:
        if not isinstance(entry, dict) or not entry.get("file"):
            continue
        fname = str(entry["file"])
        pdf_path = manifest_path.parent / fname
        if not pdf_path.is_file():
            batch.add_quarantine(_rel(root, pdf_path), "missing_pdf")
            continue
        rel_pdf = _rel(root, pdf_path)
        sha = _sha256(pdf_path)
        sha_ok = sha == entry.get("sha256")
        size_ok = pdf_path.stat().st_size == entry.get("size_bytes")
        if sha_ok:
            stats["sha256_verified"] += 1
        else:
            batch.add_quarantine(rel_pdf, "sha256_mismatch")
        if not size_ok and sha_ok:
            batch.add_quarantine(rel_pdf, "size_mismatch")
        brand, title, aliases = BODYBUILDER_INFO.get(
            fname,
            (
                "ram" if "ram" in fname.lower() else ("iveco" if "fms" in fname.lower() else "fiat"),
                pdf_path.stem.replace("_", " ").title(),
                [fname.split("_", 1)[0].lower()],
            ),
        )
        brands[brand] += 1
        stem = pdf_path.stem.upper()
        content = (
            f"OEM bodybuilder PDF metadata only (no PDF bytes embedded): {title}; file {fname}; "
            f"size {entry.get('size_bytes')} bytes; sha256 {sha}; url {entry.get('url')}"
        )
        rows.append(
            {
                "kind": "oem_manual_pdf",
                "identifier": stem,
                "title": title,
                "path": rel_pdf,
                "url": entry.get("url"),
                "chars": len(content),
                "keywords": {
                    "pdf": True,
                    "oem": True,
                    "bodybuilder": True,
                    brand: True,
                    **{a: True for a in aliases},
                },
                "content": content,
                "brand": brand,
                "scope": "stellantis_oem_bodybuilder",
                "source": rel_pdf,
                "extra": {
                    "format": "oem_bodybuilder_pdf_manifest_entry",
                    "file": fname,
                    "url": entry.get("url"),
                    "size_bytes": entry.get("size_bytes"),
                    "sha256": entry.get("sha256"),
                    "sha256_verified": sha_ok and size_ok,
                    "confidence": entry.get("confidence"),
                    "vehicle_verified": False,
                    "manifest": mrel,
                    "aliases": aliases,
                    "pdf_bytes_embedded": False,
                    "text_extracted": False,
                },
            }
        )
        _register(
            batch,
            rel_pdf,
            kind="oem_manual_pdf",
            title=title,
            license=LIC_OEM_MANUAL,
            records=1,
            confidence=entry.get("confidence") or CONF_OEM,
            url=entry.get("url"),
            notes=f"OEM bodybuilder PDF metadata only; sha256={entry.get('sha256')}; manifest={mrel}",
        )
    batch.add_rows(
        "manuals",
        rows,
        source=None,
        license=LIC_OEM_MANUAL,
        confidence=CONF_OEM,
    )
    _register(
        batch,
        mrel,
        kind="oem_bodybuilder_pdf_manifest",
        title="manifest.json",
        license=LIC_OEM_MANUAL,
        records=len(rows),
        confidence=CONF_OEM,
        notes="Stellantis OEM bodybuilder PDF manifest (metadata only)",
    )
    stats["entries"] = len(entries)
    stats["rows"] = len(rows)
    stats["brands"] = dict(brands)
    batch.stats["bodybuilder"] = stats


# ---------------------------------------------------------------------------
# 8. Alfa Romeo Giulia JSON CAN IDs + signals
# ---------------------------------------------------------------------------
def _ingest_giulia(batch: NormalizedBatch, root: Path) -> None:
    path = (
        root
        / STEL_REL
        / "serverkuznetsov-afk__alfa-giulia-can-ids"
        / "giulia.json"
    )
    stats: dict[str, Any] = {"messages": 0, "signals": 0, "rows": 0}
    if not path.is_file():
        batch.add_quarantine(
            f"data/{STEL_REL}/serverkuznetsov-afk__alfa-giulia-can-ids/giulia.json",
            "missing_file",
        )
        batch.stats["giulia"] = stats
        return
    rel = _rel(root, path)
    try:
        data = json.loads(_read_text(path))
    except (json.JSONDecodeError, OSError) as exc:
        batch.add_quarantine(rel, f"json_parse_error: {exc}")
        batch.stats["giulia"] = stats
        return
    vehicle = data.get("vehicle") or "Alfa Romeo Giulia 2.0T Q4"
    bus = data.get("bus") or "OBD-II CAN"
    msgs = data.get("messages") or []
    rows: list[dict[str, Any]] = []
    seen_msg: set[str] = set()
    seen_sig: set[str] = set()
    signal_count = 0
    for msg in msgs:
        if not isinstance(msg, dict):
            continue
        msg_id = str(msg.get("id") or "").strip().upper()
        if not msg_id:
            continue
        msg_ident = _unique_ident(msg_id, seen_msg)
        signals = [s for s in (msg.get("signals") or []) if isinstance(s, dict)]
        msg_name = msg.get("name") or f"CAN ID {msg_id}"
        rows.append(
            {
                "kind": "giulia_can_message",
                "identifier": msg_ident,
                "name": msg_name,
                "bus": bus,
                "dlc": None,
                "period_ms": str(msg.get("period_ms")) if msg.get("period_ms") is not None else None,
                "content": f"{msg_name}: " + ", ".join(str(s.get("name") or "") for s in signals),
                "fields_json": {
                    "format": "giulia_can_message",
                    "id": msg_id,
                    "name": msg_name,
                    "period_ms": msg.get("period_ms"),
                    "protection": msg.get("protection"),
                    "special": msg.get("special"),
                    "note": msg.get("note"),
                    "signals": signals,
                },
                "brand": "alfaromeo",
                "vehicle": vehicle,
                "scope": "wp23_alfa_giulia_952",
                "extra": {
                    "format": "giulia_can_message",
                    "source_file": rel,
                    "vin_prefix": data.get("vin_prefix"),
                    "updated": data.get("updated"),
                    "signal_count": len(signals),
                    "protection": msg.get("protection"),
                    "special": msg.get("special"),
                    "period_ms": msg.get("period_ms"),
                },
            }
        )
        for sig in signals:
            sig_name = str(sig.get("name") or "").strip()
            if not sig_name:
                continue
            sig_ident = _unique_ident(f"{msg_ident}:{sig_name}", seen_sig)
            signal_count += 1
            rows.append(
                {
                    "kind": "giulia_can_signal",
                    "identifier": sig_ident,
                    "name": sig_name,
                    "bus": bus,
                    "dlc": None,
                    "period_ms": None,
                    "content": sig.get("note") or sig_name,
                    "fields_json": {
                        "format": "giulia_can_signal",
                        "message_id": msg_id,
                        "message_name": msg_name,
                        "message_identifier": msg_ident,
                        **sig,
                    },
                    "brand": "alfaromeo",
                    "vehicle": vehicle,
                    "scope": "wp23_alfa_giulia_952",
                    "extra": {
                        "format": "giulia_can_signal",
                        "source_file": rel,
                        "message_id": msg_id,
                        "message_name": msg_name,
                        "role": sig.get("role"),
                        "confidence": sig.get("confidence"),
                        "unit": sig.get("unit"),
                        "byte": sig.get("byte"),
                        "bits": sig.get("bits"),
                        "shift": sig.get("shift"),
                    },
                }
            )
    batch.add_rows("can_messages", rows, source=rel, license=LIC_UNLIC, confidence=CONF)
    _register(
        batch,
        rel,
        kind="alfa_giulia_can_ids_json",
        title="giulia.json",
        license=LIC_UNLIC,
        records=len(rows),
        confidence=CONF,
        notes=f"Alfa Romeo Giulia CAN IDs/signals JSON: {len(msgs)} messages / {signal_count} signals",
    )
    stats["messages"] = len(msgs)
    stats["signals"] = signal_count
    stats["rows"] = len(rows)
    batch.stats["giulia"] = stats


# ---------------------------------------------------------------------------
# 9. BiggRanger ODS CAN ID spreadsheets (stdlib zipfile + xml.etree)
# ---------------------------------------------------------------------------
ODS_NS = "{urn:oasis:names:tc:opendocument:xmlns:table:1.0}"
ODS_TEXT_NS = "{urn:oasis:names:tc:opendocument:xmlns:text:1.0}"

ODS_FILES: tuple[dict[str, Any], ...] = (
    {
        "file": "CAN-C JK WK DN.ods",
        "scope": "wp23_jeep_can_c_jk_wk_dn",
        "vehicle": "Jeep JK/WK / Dodge Durango CAN-C",
        "bus": "CAN-C 500 kbps",
        "expected_ids": 60,
    },
    {
        "file": "CAN-IHS 2008 DN.ods",
        "scope": "wp23_dodge_durango_2008_can_ihs",
        "vehicle": "Dodge Durango 2008 CAN-IHS",
        "bus": "CAN-IHS 83.333 kbps",
        "expected_ids": 66,
    },
    {
        "file": "CAN-IHS 2010 JK.ods",
        "scope": "wp23_jeep_wrangler_jk_2010_can_ihs",
        "vehicle": "Jeep Wrangler JK 2010 CAN-IHS",
        "bus": "CAN-IHS 125 kbps",
        "expected_ids": 56,
    },
)


def _read_ods_tables(path: Path) -> list[tuple[str, list[list[str]]]]:
    tables: list[tuple[str, list[list[str]]]] = []
    with zipfile.ZipFile(path) as zf:
        root = ET.fromstring(zf.read("content.xml"))
    for table in root.iter(f"{ODS_NS}table"):
        name = table.attrib.get(f"{ODS_NS}name") or ""
        rows: list[list[str]] = []
        for row in table.findall(f"{ODS_NS}table-row"):
            try:
                rrep = int(row.attrib.get(f"{ODS_NS}number-rows-repeated", "1") or "1")
            except ValueError:
                rrep = 1
            rrep = max(1, min(rrep, 100))
            cells: list[str] = []
            for cell in list(row):
                tag = cell.tag.split("}")[-1]
                if tag not in ("table-cell", "covered-table-cell"):
                    continue
                try:
                    crep = int(cell.attrib.get(f"{ODS_NS}number-columns-repeated", "1") or "1")
                except ValueError:
                    crep = 1
                crep = max(1, min(crep, 128))
                text = "\n".join(
                    "".join(p.itertext()) for p in cell.findall(f"{ODS_TEXT_NS}p")
                ).strip()
                cells.extend([text] * crep)
            while cells and cells[-1] == "":
                cells.pop()
            for _ in range(rrep):
                rows.append(list(cells))
            if len(rows) > 2000:
                break
        tables.append((name, rows))
    return tables


def _ingest_biggranger_ods(batch: NormalizedBatch, root: Path) -> None:
    base = root / STEL_REL / "BiggRanger__CANBUS-Vehicle-Reverse-Engineering"
    stats: dict[str, Any] = {"files": {}, "total_ids": 0, "rows": 0}
    for cfg in ODS_FILES:
        path = base / cfg["file"]
        if not path.is_file():
            batch.add_quarantine(f"data/{STEL_REL}/BiggRanger__CANBUS-Vehicle-Reverse-Engineering/{cfg['file']}", "missing_file")
            continue
        rel = _rel(root, path)
        try:
            tables = _read_ods_tables(path)
        except (zipfile.BadZipFile, ET.ParseError, OSError) as exc:
            batch.add_quarantine(rel, f"ods_parse_error: {exc}")
            continue
        sheet = None
        for tname, trows in tables:
            if tname.strip().lower().startswith("can"):
                sheet = (tname, trows)
                break
        if sheet is None:
            batch.add_quarantine(rel, "missing_can_id_sheet")
            continue
        sheet_name, rows = sheet
        if not rows:
            batch.add_quarantine(rel, "empty_can_id_sheet")
            continue
        header = [str(h).strip() for h in rows[0]]
        entries: list[dict[str, Any]] = []
        for r_idx, row in enumerate(rows[1:], 2):
            if not row:
                continue
            raw_id = str(row[0]).strip()
            if not re.fullmatch(r"0x[0-9A-Fa-f]{2,4}", raw_id):
                continue
            id_hex = raw_id[2:].upper()
            columns: dict[str, str] = {}
            for ci, h in enumerate(header):
                if ci < len(row) and str(row[ci]).strip() and h:
                    columns[h] = str(row[ci]).strip()
            entries.append(
                {
                    "raw_id": raw_id,
                    "id_hex": id_hex,
                    "columns": columns,
                    "row": r_idx,
                }
            )
        rows_out: list[dict[str, Any]] = []
        seen: set[str] = set()
        for ent in entries:
            id_hex = ent["id_hex"]
            ident = _unique_ident(id_hex, seen)
            cols = ent["columns"]
            purpose = cols.get("Purpose") or cols.get("D0 Name")
            name = purpose or f"Documented CAN ID {ent['raw_id']}"
            content = " | ".join(f"{k}: {v}" for k, v in cols.items())
            rows_out.append(
                {
                    "kind": "jeep_ods_can_id",
                    "identifier": ident,
                    "name": name,
                    "bus": cfg["bus"],
                    "dlc": cols.get("Bytes"),
                    "period_ms": cols.get("Update Rate"),
                    "content": content,
                    "fields_json": {
                        "format": "jeep_ods_can_id",
                        "can_id": ent["raw_id"],
                        "can_id_hex": f"0x{id_hex}",
                        "columns": cols,
                    },
                    "brand": "jeep",
                    "vehicle": cfg["vehicle"],
                    "scope": cfg["scope"],
                    "extra": {
                        "format": "jeep_ods_can_id",
                        "source_file": rel,
                        "workbook": path.name,
                        "sheet": sheet_name,
                        "xlsx_row": ent["row"],
                        "aliases": ["dodge", "chrysler"],
                        "brand_alias": "dodge",
                        "columns": cols,
                        "matrix_header": header,
                    },
                }
            )
        batch.add_rows("can_messages", rows_out, source=rel, license=LIC_UNLIC, confidence=CONF)
        _register(
            batch,
            rel,
            kind="jeep_ods_can_id",
            title=path.name,
            license=LIC_UNLIC,
            records=len(rows_out),
            confidence=CONF,
            notes=f"ODS CAN ID table parsed via stdlib zipfile+xml.etree ({len(rows_out)} IDs)",
        )
        stats["files"][cfg["file"]] = {
            "source": rel,
            "scope": cfg["scope"],
            "sheet": sheet_name,
            "ids": len(rows_out),
            "rows": len(rows_out),
        }
        stats["total_ids"] += len(rows_out)
        stats["rows"] += len(rows_out)
    batch.stats["ods"] = stats


# ---------------------------------------------------------------------------
# 10. Fiat Ducato X250 WiCAN can_filter.json
# ---------------------------------------------------------------------------
def _ingest_ducato(batch: NormalizedBatch, root: Path) -> None:
    path = (
        root
        / STEL_REL
        / "danderik88__fiat-ducato-x250-wican"
        / "wican"
        / "can_filter.json"
    )
    stats: dict[str, Any] = {"can_ids": 0, "signals": 0, "rows": 0}
    if not path.is_file():
        batch.add_quarantine(
            f"data/{STEL_REL}/danderik88__fiat-ducato-x250-wican/wican/can_filter.json",
            "missing_file",
        )
        batch.stats["ducato_x250"] = stats
        return
    rel = _rel(root, path)
    try:
        data = json.loads(_read_text(path))
    except (json.JSONDecodeError, OSError) as exc:
        batch.add_quarantine(rel, f"json_parse_error: {exc}")
        batch.stats["ducato_x250"] = stats
        return
    filters = data.get("can_flt") or []
    by_id: dict[int, list[dict[str, Any]]] = defaultdict(list)
    for item in filters:
        if not isinstance(item, dict) or item.get("CANID") is None:
            continue
        try:
            canid = int(item["CANID"])
        except (TypeError, ValueError):
            continue
        by_id[canid].append(item)
    rows_out: list[dict[str, Any]] = []
    seen_sig: set[str] = set()
    for canid in sorted(by_id):
        sigs = by_id[canid]
        id_hex = f"{canid:03X}"
        cycles = sorted({s.get("Cycle") for s in sigs if s.get("Cycle") is not None})
        period = str(cycles[0]) if len(cycles) == 1 else (",".join(str(c) for c in cycles) if cycles else None)
        rows_out.append(
            {
                "kind": "ducato_x250_wican_message",
                "identifier": id_hex,
                "name": f"Fiat Ducato X250 CAN ID 0x{id_hex}",
                "bus": "Fiat Ducato X250 CAN (WiCAN)",
                "dlc": None,
                "period_ms": period,
                "content": ", ".join(str(s.get("Name")) for s in sigs),
                "fields_json": {
                    "format": "wican_can_filter_message",
                    "can_id": canid,
                    "can_id_hex": f"0x{id_hex}",
                    "signals": sigs,
                },
                "brand": "fiat",
                "vehicle": "Fiat Ducato X250",
                "scope": "wp23_fiat_ducato_x250_wican",
                "extra": {
                    "format": "wican_can_filter_message",
                    "source_file": rel,
                    "can_id_dec": canid,
                    "signal_count": len(sigs),
                    "cycles_ms": cycles,
                    "cycle_ms": cycles[0] if len(cycles) == 1 else None,
                },
            }
        )
        for item in sigs:
            nm = str(item.get("Name") or "").strip()
            if not nm:
                continue
            sig_ident = _unique_ident(f"{id_hex}:{nm}", seen_sig)
            rows_out.append(
                {
                    "kind": "ducato_x250_wican_signal",
                    "identifier": sig_ident,
                    "name": nm,
                    "bus": "Fiat Ducato X250 CAN (WiCAN)",
                    "dlc": None,
                    "period_ms": str(item.get("Cycle")) if item.get("Cycle") is not None else None,
                    "content": item.get("Expression"),
                    "fields_json": {
                        "format": "wican_can_filter_signal",
                        "can_id": canid,
                        "can_id_hex": f"0x{id_hex}",
                        **item,
                    },
                    "brand": "fiat",
                    "vehicle": "Fiat Ducato X250",
                    "scope": "wp23_fiat_ducato_x250_wican",
                    "extra": {
                        "format": "wican_can_filter_signal",
                        "source_file": rel,
                        "can_id_dec": canid,
                        "can_id_hex": f"0x{id_hex}",
                        "name": nm,
                        "pid": item.get("PID"),
                        "pid_index": item.get("PIDIndex"),
                        "start_bit": item.get("StartBit"),
                        "bit_length": item.get("BitLength"),
                        "expression": item.get("Expression"),
                        "cycle_ms": item.get("Cycle"),
                    },
                }
            )
    batch.add_rows("can_messages", rows_out, source=rel, license=LIC_MIT, confidence=CONF)
    _register(
        batch,
        rel,
        kind="fiat_ducato_x250_wican_can_filter",
        title="can_filter.json",
        license=LIC_MIT,
        records=len(rows_out),
        confidence=CONF,
        notes="Fiat Ducato X250 WiCAN decoded CAN filter (7 IDs / 17 signals)",
    )
    stats["can_ids"] = len(by_id)
    stats["signals"] = sum(len(v) for v in by_id.values())
    stats["rows"] = len(rows_out)
    batch.stats["ducato_x250"] = stats


# ---------------------------------------------------------------------------
# 11. Alfa Romeo / Stelvio BACCAble read-only UDS 0x22 entries
# ---------------------------------------------------------------------------
def _parse_numeric_text(s: str) -> float | int | None:
    s = (s or "").strip().replace(",", ".")
    if not s:
        return None
    try:
        if re.fullmatch(r"[+-]?\d+", s):
            return int(s)
        return float(s)
    except ValueError:
        return None


def _decode_c_unit(raw: str) -> str | None:
    if not raw:
        return None
    tokens: list[str] = []
    for m in re.finditer(r"0x([0-9A-Fa-f]+)|'([^']*)'", raw):
        if m.group(1):
            try:
                tokens.append(chr(int(m.group(1), 16)))
            except ValueError:
                pass
        elif m.group(2) is not None:
            tokens.append(m.group(2))
    unit = "".join(tokens).strip()
    return unit or None


def _ingest_alfa_baccable(batch: NormalizedBatch, root: Path) -> None:
    path = (
        root
        / STEL_REL
        / "gaucho1978__BACCAble"
        / "firmware"
        / "ledsStripController"
        / "Core"
        / "Src"
        / "uds_parameters.c"
    )
    stats: dict[str, Any] = {
        "rows": 0,
        "unique_ecu_did_pairs": 0,
        "dpf_regen_enums": [],
        "skipped_non_uds22": 0,
    }
    if not path.is_file():
        batch.add_quarantine(
            f"data/{STEL_REL}/gaucho1978__BACCAble/firmware/ledsStripController/Core/Src/uds_parameters.c",
            "missing_file",
        )
        batch.stats["alfa_baccable"] = stats
        return
    rel = _rel(root, path)
    text = _read_text(path)
    lines = text.splitlines()
    try:
        start = next(
            i for i, l in enumerate(lines) if "single_uds_params_array[100]" in l
        )
        end = next(i for i in range(start + 1, len(lines)) if lines[i].strip() == "};")
    except StopIteration:
        batch.add_quarantine(rel, "missing_single_uds_params_array")
        batch.stats["alfa_baccable"] = stats
        return
    dpf_enums: list[str] = []
    em = re.search(
        r"dpfRegenEnumStrings\s*\[\s*\]\s*=\s*\{(.*?)\};", text, re.S
    )
    if em:
        for sm in re.finditer(r'"([^"]*)"', em.group(1)):
            dpf_enums.append(sm.group(1).strip())

    def _field(pat: str, line: str) -> str | None:
        m = re.search(pat, line)
        return m.group(1) if m else None

    rows: list[dict[str, Any]] = []
    pairs: set[tuple[int, int]] = set()
    skipped = 0
    for i in range(start + 1, end):
        line = lines[i]
        if ".reqId=" not in line:
            continue
        req_data = _field(r"\.reqData\s*=\s*SWAP_UINT32\((0x[0-9A-Fa-f]+)\)", line)
        if not req_data or not re.fullmatch(r"0x0[23]22[0-9A-Fa-f]{4}", req_data):
            skipped += 1
            continue
        req_id_raw = _field(r"\.reqId\s*=\s*(0x[0-9A-Fa-f]+)", line)
        reply_id_raw = _field(r"\.replyId\s*=\s*(0x[0-9A-Fa-f]+)", line)
        if not req_id_raw or not reply_id_raw:
            skipped += 1
            continue
        req_id = int(req_id_raw, 16)
        reply_id = int(reply_id_raw, 16)
        lit = int(req_data, 16)
        # SWAP_UINT32(0x03223A16) is stored little-endian as 03 22 3A 16:
        # byte 1 is UDS service 0x22, lower 16 bits are the DID.
        request_bytes = f"{(lit >> 24) & 0xFF:02X} {(lit >> 16) & 0xFF:02X} {(lit >> 8) & 0xFF:02X} {lit & 0xFF:02X}"
        service = (lit >> 16) & 0xFF
        if service != 0x22:
            skipped += 1
            continue
        did = lit & 0xFFFF
        did_hex = f"{did:04X}"
        comment = ""
        param_idx: int | None = None
        if "//" in line:
            tail = line.rsplit("//", 1)[1].strip()
            cm = re.match(r"(\d+)\s*(.*)$", tail)
            if cm:
                param_idx = int(cm.group(1))
                comment = cm.group(2).strip()
            else:
                comment = tail
        if param_idx is None:
            param_idx = len(rows) + 1
        reply_len = _parse_numeric_text(_field(r"\.replyLen\s*=\s*([0-9]+)", line) or "")
        reply_offset = _parse_numeric_text(_field(r"\.replyOffset\s*=\s*([0-9]+)", line) or "")
        reply_val_offset = _parse_numeric_text(
            _field(r"\.replyValOffset\s*=\s*([+-]?[0-9]+)", line) or ""
        )
        reply_scale = _parse_numeric_text(
            _field(r"\.replyScale\s*=\s*([+-]?(?:\d+(?:[.,]\d+)?|[.,]\d+))", line) or ""
        )
        reply_scale_offset = _parse_numeric_text(
            _field(r"\.replyScaleOffset\s*=\s*([+-]?(?:\d+(?:[.,]\d+)?|[.,]\d+))", line) or ""
        )
        reply_digits = _parse_numeric_text(
            _field(r"\.replyDecimalDigits\s*=\s*([0-9]+)", line) or ""
        )
        req_len = _parse_numeric_text(_field(r"\.reqLen\s*=\s*([0-9]+)", line) or "")
        unit_raw = _field(r"\.replyMeasurementUnit\s*=\s*\{([^}]*)\}", line) or ""
        unit = _decode_c_unit(unit_raw)
        pairs.add((req_id, did))
        scale_txt = f"{reply_scale}" if reply_scale is not None else "?"
        val_off_txt = f"{reply_val_offset}" if reply_val_offset is not None else "0"
        scale_off_txt = f"{reply_scale_offset}" if reply_scale_offset is not None else "0"
        formula = f"((raw + {val_off_txt}) * {scale_txt}) + {scale_off_txt}"
        family = None
        if "(gasoline)" in comment:
            family = "gasoline"
        elif "(diesel)" in comment:
            family = "diesel"
        ident = f"BACCA_UDS22_{param_idx:02d}_{req_id:X}_{did_hex}".upper()
        name = comment or f"UDS 0x22 DID {did_hex} (entry {param_idx})"
        rows.append(
            {
                "kind": "alfa_uds22_read",
                "identifier": ident,
                "name": name,
                "description": f"BACCAble read-only UDS 0x22 entry #{param_idx}: {comment}"
                if comment
                else f"BACCAble read-only UDS 0x22 entry #{param_idx} DID 0x{did_hex}",
                "brand": "alfaromeo",
                "scope": "giulia_stelvio_baccable",
                "header": f"{req_id:08X}",
                "ecu": f"{reply_id:08X}",
                "unit": unit,
                "formula": formula,
                "min_value": None,
                "max_value": None,
                "aliases": [
                    f"0x{did:04X}",
                    f"22{did_hex}",
                    f"entry:{param_idx}",
                ],
                "extra": {
                    "format": "baccable_uds_parameters_c",
                    "subsystem": "giulia_stelvio",
                    "vehicle": "Alfa Romeo Giulia / Stelvio",
                    "vehicle_family": "Giulia/Stelvio",
                    "protocol": "UDS on CAN 29-bit (ISO 15765-4)",
                    "service": "22",
                    "service_hex": "0x22",
                    "did": did_hex,
                    "did_hex": f"0x{did_hex}",
                    "req_id": f"0x{req_id:08X}",
                    "reply_id": f"0x{reply_id:08X}",
                    "request_header": f"{req_id:08X}",
                    "response_header": f"{reply_id:08X}",
                    "req_len": req_len,
                    "request_data_literal": req_data,
                    "request_bytes_hex": request_bytes,
                    "reply_len": reply_len,
                    "reply_offset": reply_offset,
                    "reply_val_offset": reply_val_offset,
                    "reply_scale": reply_scale,
                    "reply_scale_offset": reply_scale_offset,
                    "reply_decimal_digits": reply_digits,
                    "reply_measurement_unit_raw": unit_raw or None,
                    "reply_measurement_unit": unit,
                    "entry_index": param_idx,
                    "comment": comment or None,
                    "family": family,
                    "dpf_regen_enums": dpf_enums,
                    "read_only": True,
                    "write_capable": False,
                    "source_file": rel,
                },
            }
        )
    batch.add_rows("dids_pids", rows, source=rel, license=LIC_BACCABLE, confidence=CONF)
    _register(
        batch,
        rel,
        kind="baccable_uds_parameters_c",
        title="uds_parameters.c",
        license=LIC_BACCABLE,
        records=len(rows),
        confidence=CONF,
        notes="Only read-only UDS 0x22 entries parsed (71 entries / 60 unique ECU+DID pairs); "
        "write/active/anti-theft functions never parsed",
    )
    stats["rows"] = len(rows)
    stats["unique_ecu_did_pairs"] = len(pairs)
    stats["dpf_regen_enums"] = dpf_enums
    stats["skipped_non_uds22"] = skipped
    batch.stats["alfa_baccable"] = stats


# ---------------------------------------------------------------------------
# 12. Fiat Fiorino 1.3 MultiJet protocol.py read-only commands
# ---------------------------------------------------------------------------
def _ast_assign_literal(tree: ast.Module, name: str) -> Any:
    for node in tree.body:
        if isinstance(node, ast.Assign):
            for tgt in node.targets:
                if isinstance(tgt, ast.Name) and tgt.id == name:
                    return ast.literal_eval(node.value)
    return None


def _ast_assign_string_consts(tree: ast.Module, name: str) -> list[str]:
    for node in tree.body:
        if isinstance(node, ast.Assign):
            for tgt in node.targets:
                if isinstance(tgt, ast.Name) and tgt.id == name:
                    return [
                        n.value
                        for n in ast.walk(node.value)
                        if isinstance(n, ast.Constant) and isinstance(n.value, str)
                    ]
    return []


def _ingest_fiorino(batch: NormalizedBatch, root: Path) -> None:
    path = root / STEL_REL / "alierguney1__fiorino-obd" / "fiorino" / "protocol.py"
    stats: dict[str, Any] = {
        "rows": 0,
        "identity": 0,
        "dtc_read": 0,
        "tester_present": 0,
        "write_commands": 0,
    }
    if not path.is_file():
        batch.add_quarantine(
            f"data/{STEL_REL}/alierguney1__fiorino-obd/fiorino/protocol.py",
            "missing_file",
        )
        batch.stats["fiorino"] = stats
        return
    rel = _rel(root, path)
    src = _read_text(path)
    try:
        tree = ast.parse(src)
        identity = tuple(_ast_assign_literal(tree, "IDENTITY") or ())
        dtc = dict(_ast_assign_literal(tree, "DTC") or {})
        sessions = tuple(_ast_assign_literal(tree, "SESSIONS") or ())
        physical = tuple(_ast_assign_literal(tree, "PHYSICAL") or ())
        reset = tuple(_ast_assign_literal(tree, "RESET") or ())
        restore = tuple(_ast_assign_literal(tree, "RESTORE") or ())
        protocols = tuple(_ast_assign_literal(tree, "PROTOCOLS") or ())
        extra_consts = _ast_assign_string_consts(tree, "EXTRA")
    except (SyntaxError, ValueError) as exc:
        batch.add_quarantine(rel, f"ast_parse_error: {exc}")
        batch.stats["fiorino"] = stats
        return
    # 20 non-writing read-only/read-class commands:
    # 14 IDENTITY + 5 DTC read commands + 3E00 TesterPresent keep-alive.
    forbid_services = {"2E", "2F", "31", "27", "11", "14", "04", "28", "85", "3E80"}
    commands: list[tuple[str, str, str, str]] = []
    for cmd in identity:
        commands.append((str(cmd), "identity", "IDENTITY", "Read-only identity command from protocol.IDENTITY"))
    for cmd, label in dtc.items():
        commands.append(
            (
                str(cmd),
                "dtc_read",
                "DTC",
                f"Read-only DTC query ({label}) from protocol.DTC",
            )
        )
    if "3E00" in extra_consts and "3E00" not in {c[0] for c in commands}:
        commands.append(
            (
                "3E00",
                "tester_present",
                "EXTRA",
                "TesterPresent keep-alive from protocol.EXTRA (non-writing)",
            )
        )
    # Keep deterministic order: identity, DTC, 3E00; limit to the 20 known commands.
    rows: list[dict[str, Any]] = []
    seen: set[str] = set()
    for cmd, category, const_name, desc in commands:
        cmd_u = cmd.strip().upper()
        if not cmd_u or cmd_u in seen:
            continue
        service = cmd_u[:2]
        if service in forbid_services:
            stats["write_commands"] += 1
            continue
        seen.add(cmd_u)
        if category == "identity":
            name = f"Fiorino read-only identity command {cmd_u}"
        elif category == "dtc_read":
            name = f"Fiorino read-only DTC command {cmd_u}"
        else:
            name = "Fiorino TesterPresent keep-alive 3E00"
        rows.append(
            {
                "kind": "fiat_fiorino_read_command",
                "identifier": cmd_u,
                "name": name,
                "description": desc,
                "brand": "fiat",
                "scope": "fiat_fiorino_1_3_multijet_mjd6f3",
                "header": "18DA10F1",
                "ecu": "18DAF110",
                "unit": None,
                "formula": None,
                "aliases": [f"service_0x{service}"],
                "extra": {
                    "format": "fiorino_protocol_command",
                    "vehicle": "Fiat Fiorino 1.3 MultiJet MJD6F3 (2009 Euro 4, 199A2000)",
                    "command": cmd_u,
                    "service": service,
                    "category": category,
                    "source_constant": const_name,
                    "request_header": "18DA10F1",
                    "response_header": "18DAF110",
                    "request_header_at": "ATSHDA10F1",
                    "response_filter_at": "ATCRA18DAF110",
                    "protocol": "UDS/KWP over 29-bit CAN ISO-TP (Marelli MJD6F3)",
                    "physical_at_commands": list(physical),
                    "reset_at_commands": list(reset),
                    "restore_at_commands": list(restore),
                    "protocols_at": list(protocols),
                    "sessions": list(sessions),
                    "read_only": category != "tester_present",
                    "write_capable": False,
                    "source_file": rel,
                },
            }
        )
        stats[category] += 1
    batch.add_rows("dids_pids", rows, source=rel, license=LIC_UNLIC, confidence=CONF)
    _register(
        batch,
        rel,
        kind="fiat_fiorino_protocol_py",
        title="protocol.py",
        license=LIC_UNLIC,
        records=len(rows),
        confidence=CONF,
        notes="Fiat Fiorino 1.3 MultiJet MJD6F3 read-only/non-writing protocol commands "
        "(14 IDENTITY + 5 DTC read + 3E00 keep-alive; write/clear/seed-key not parsed)",
    )
    stats["rows"] = len(rows)
    batch.stats["fiorino"] = stats


# ---------------------------------------------------------------------------
# 13. Jeep XJ scanner Chrysler OBD1 SCI DTC table (ast.literal_eval)
# ---------------------------------------------------------------------------
def _ingest_xj_scanner_dtcs(batch: NormalizedBatch, root: Path) -> None:
    path = root / STEL_REL / "MZULALI__xj-scanner" / "pc" / "dtc_table.py"
    stats: dict[str, Any] = {"dtcs": 0, "rows": 0}
    if not path.is_file():
        batch.add_quarantine(
            f"data/{STEL_REL}/MZULALI__xj-scanner/pc/dtc_table.py", "missing_file"
        )
        batch.stats["xj_scanner"] = stats
        return
    rel = _rel(root, path)
    src = _read_text(path)
    try:
        tree = ast.parse(src)
    except SyntaxError as exc:
        batch.add_quarantine(rel, f"ast_parse_error: {exc}")
        batch.stats["xj_scanner"] = stats
        return
    mapping: Any = None
    for node in tree.body:
        if isinstance(node, ast.Assign):
            for tgt in node.targets:
                if isinstance(tgt, ast.Name) and tgt.id == "DTC_DESCRIPTIONS":
                    try:
                        mapping = ast.literal_eval(node.value)
                    except (ValueError, SyntaxError) as exc:
                        batch.add_quarantine(rel, f"literal_eval_error: {exc}")
                        mapping = None
    if not isinstance(mapping, dict):
        batch.add_quarantine(rel, "missing_DTC_DESCRIPTIONS")
        batch.stats["xj_scanner"] = stats
        return
    rows: list[dict[str, Any]] = []
    for key, desc in sorted(mapping.items()):
        if not isinstance(key, int) or not isinstance(desc, str):
            continue
        code = f"{key:02X}"
        rows.append(
            {
                "code": code,
                "brand": "jeep",
                "scope": "chrysler_sci_obd1",
                "title": desc,
                "description": desc,
                "system": "engine",
                "category": "chrysler_sci_obd1",
                "severity": None,
                "aliases": [f"0x{code}", str(key)],
                "related_codes": [],
                "extra": {
                    "format": "chrysler_sci_obd1_dtc_table",
                    "byte_int": key,
                    "byte_hex": f"0x{code}",
                    "source_function": "DTC_DESCRIPTIONS",
                    "source_attribution": "ChryslerScanner (GPLv3) via MZULALI/xj-scanner pc/dtc_table.py",
                    "parsed_with": "ast.literal_eval",
                    "source_file": rel,
                },
            }
        )
    batch.add_rows("dtcs", rows, source=rel, license=LIC_GPL3, confidence=CONF)
    _register(
        batch,
        rel,
        kind="chrysler_sci_obd1_dtc_py",
        title="dtc_table.py",
        license=LIC_GPL3,
        records=len(rows),
        confidence=CONF,
        notes="Chrysler OBD1 SCI fault code byte descriptions (232 entries) via ast.literal_eval; no exec",
    )
    stats["dtcs"] = len(mapping)
    stats["rows"] = len(rows)
    batch.stats["xj_scanner"] = stats


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)

    # VAG
    for spec in DBC_SPECS:
        _ingest_dbc_spec(batch, root, spec)
    _ingest_vag_xlsx(batch, root)
    _ingest_vag_bap(batch, root)
    _ingest_golf7(batch, root)
    _ingest_dq250(batch, root)
    _ingest_kline_kwp1281(batch, root)
    _ingest_ssp(batch, root)

    # Stellantis / Fiat-FCA
    _ingest_alfa_baccable(batch, root)
    _ingest_giulia(batch, root)
    _ingest_biggranger_ods(batch, root)
    _ingest_ducato(batch, root)
    _ingest_fiorino(batch, root)
    _ingest_xj_scanner_dtcs(batch, root)
    _ingest_bodybuilder(batch, root)

    batch.stats["expected_counts"] = {
        "can_messages": 13218,
        "dids_pids": 2917,
        "routines": 182,
        "dtcs": 232,
        "manuals": 20,
        "total": 16569,
    }
    return batch


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    def jx(row: dict[str, Any], field: str = "extra") -> dict[str, Any]:
        value = row.get(field)
        if isinstance(value, dict):
            return value
        return json.loads(value or "{}")

    def jl(row: dict[str, Any], field: str) -> list[Any]:
        value = row.get(field)
        if isinstance(value, list):
            return value
        return json.loads(value or "[]")

    def by_kind(table: str, kind: str) -> list[dict[str, Any]]:
        return [r for r in batch.rows[table] if r.get("kind") == kind]

    def by_scope(table: str, scope: str) -> list[dict[str, Any]]:
        return [r for r in batch.rows[table] if r.get("scope") == scope]

    rows = batch.rows
    can = rows["can_messages"]
    dids = rows["dids_pids"]
    routines = rows["routines"]
    dtcs = rows["dtcs"]
    manuals = rows["manuals"]

    # ---- global provenance / uniqueness / canonical identifiers ----------
    assert batch.sources, "no sources registered"
    for src_rel, src in batch.sources.items():
        assert src_rel.startswith("data/"), f"source not under data/: {src_rel}"
        assert (data_root / src_rel[len("data/"):]).exists(), f"missing source file: {src_rel}"
        assert src.get("license"), f"source missing license: {src_rel}"
        assert src.get("confidence") in ALLOWED_CONFIDENCE, f"bad source confidence: {src_rel}"

    key_fields = {
        "dtcs": ("code", "brand", "scope"),
        "dids_pids": ("kind", "identifier", "brand", "scope"),
        "proxi_coding": ("kind", "identifier", "platform", "scope"),
        "ecus": ("kind", "identifier", "brand", "scope"),
        "seedkey_refs": ("kind", "identifier", "provider", "scope"),
        "routines": ("kind", "identifier", "brand", "scope"),
        "can_messages": ("kind", "identifier", "scope"),
        "manuals": ("kind", "identifier"),
        "translations": ("locale", "context", "key", "scope"),
        "wmi": ("kind", "code", "scope"),
    }
    for table, table_rows in rows.items():
        seen: set[tuple[Any, ...]] = set()
        kf = key_fields.get(table)
        for row in table_rows:
            src = str(row.get("source") or "")
            assert src.startswith("data/"), f"{table} bad source: {src!r}"
            assert row.get("license"), f"{table} missing license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence"
            assert row.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            if kf:
                key = tuple(str(row.get(k) or "") for k in kf)
                assert key not in seen, f"{table} duplicate key {key}"
                seen.add(key)
            if table in ("dids_pids", "routines", "can_messages", "manuals"):
                ident = str(row.get("identifier") or "")
                assert ident and ident == ident.upper(), f"{table} non-canonical identifier {ident!r}"
            if table == "dtcs":
                code = str(row.get("code") or "")
                assert code and code == code.upper(), f"dtcs non-canonical code {code!r}"

    # ---- DBC counts ------------------------------------------------------
    dbc_stats = batch.stats["dbc"]
    expected_dbc = {
        "b8_q5_d4_c7_mlb": (227, 1822, 126),
        "audi_c6_acan": (202, 786, 123),
        "vw_pq": (87, 1224, 71),
        "iveco_daily_j1939": (546, 3642, 186),
        "jeep_wk_wh_crd": (59, 145, 35),
        "jeep_wrangler4xe_can_high": (165, 231, 0),
        "jeep_wrangler4xe_can_low": (111, 129, 0),
        "stellantis_dasm": (23, 85, 0),
    }
    for key, (msgs, sigs, mux) in expected_dbc.items():
        st = dbc_stats[key]
        assert st["messages"] == msgs, f"DBC {key} messages {st['messages']} != {msgs}"
        assert st["signals"] == sigs, f"DBC {key} signals {st['signals']} != {sigs}"
        assert st["multiplexed_signals_skipped"] == mux, (
            f"DBC {key} mux skipped {st['multiplexed_signals_skipped']} != {mux}"
        )
    dbc_msgs = by_kind("can_messages", "dbc_message")
    dbc_sigs = by_kind("can_messages", "dbc_signal")
    assert len(dbc_msgs) == 1420, f"dbc_message rows={len(dbc_msgs)}"
    assert len(dbc_sigs) == 8064, f"dbc_signal rows={len(dbc_sigs)}"
    # Spot checks on parsed DBC fields.
    b8_scope = by_scope("can_messages", "wp23_vag_mlb_b8_q5_d4_c7")
    b8_msg = next(r for r in b8_scope if r["kind"] == "dbc_message" and r["identifier"] == "109")
    assert b8_msg["name"] == "ACC_01"
    b8_fields = jx(b8_msg, "fields_json")
    assert len(b8_fields["signals"]) == 9
    sig0 = b8_fields["signals"][0]
    assert sig0["name"] == "ACC_01_CHK" and sig0["scale"] == 1 and sig0["byte_order"] == "little"
    assert sig0["receivers"] and "Motor_MLB_Q5_Hybrid" in sig0["receivers"]
    assert b8_msg["brand"] == "audi" and b8_msg["license"] == LIC_GPL3
    b8_sig = next(
        r for r in b8_scope if r["kind"] == "dbc_signal" and r["identifier"] == "109:ACC_01_CHK"
    )
    assert jx(b8_sig, "fields_json")["start_bit"] == 0
    assert jx(b8_sig, "fields_json")["bit_len"] == 8
    c6_pq = by_scope("can_messages", "wp23_vag_vw_pq35")
    pq_msg = next(r for r in c6_pq if r["kind"] == "dbc_message" and r["identifier"] == "572")
    assert pq_msg["name"] == "ZAS_1" and pq_msg["brand"] == "volkswagen"
    assert pq_msg["license"] == LIC_UNLIC
    iveco = by_scope("can_messages", "wp23_iveco_daily_j1939")
    assert len([r for r in iveco if r["kind"] == "dbc_message"]) == 546
    assert all(r["brand"] == "iveco" and r["license"] == LIC_UNLIC for r in iveco)
    wr_hi = by_scope("can_messages", "wp23_jeep_wrangler4xe_can_high")
    assert len(wr_hi) == 396 and all(r["brand"] == "jeep" for r in wr_hi)
    dasm = by_scope("can_messages", "wp23_stellantis_dasm")
    assert len([r for r in dasm if r["kind"] == "dbc_message"]) == 23
    assert all(r["brand"] == "stellantis" for r in dasm)

    # ---- VAG xlsx / xls quarantine --------------------------------------
    vx = batch.stats["vag_xlsx"]
    pqx = vx["pq35_kmatrix"]
    assert pqx["messages"] == 239, f"pq35 xlsx msgs={pqx['messages']}"
    assert pqx["signals"] == 2222, f"pq35 xlsx signals={pqx['signals']}"
    assert pqx["void_signal_rows"] == 205 and pqx["matrix_rows"] == 2427
    assert len(by_kind("can_messages", "xlsx_kmatrix_message")) == 239
    assert len(by_kind("can_messages", "xlsx_kmatrix_signal")) == 2222
    pq_sig = next(
        r
        for r in by_kind("can_messages", "xlsx_kmatrix_signal")
        if r["identifier"] == "1A0:BR1_LAMPE_ABS"
    )
    assert jx(pq_sig, "fields_json")["start_byte"] == "2"
    assert jx(pq_sig, "fields_json")["start_bit"] == "0"
    assert jx(pq_sig, "fields_json")["length"] == "1"
    a4 = vx["a4_b8_can"]
    assert a4["messages"] == 135, f"a4 xlsx msgs={a4['messages']}"
    assert a4["signals"] == 877 and a4["unique_id_signal"] == 849
    assert len(by_kind("can_messages", "xlsx_can_matrix_message")) == 135
    assert len(by_kind("can_messages", "xlsx_can_matrix_signal")) == 877
    a4_sig = next(
        r
        for r in by_kind("can_messages", "xlsx_can_matrix_signal")
        if r["name"] == "Air_040_Checksumme"
    )
    assert a4_sig["identifier"].startswith("040:")
    assert jx(a4_sig, "fields_json")["length"] == "8"
    r8 = vx["r8_pinout"]
    assert r8["connectors"] == {"94A": 167, "94B": 167}, r8["connectors"]
    r8_rows = by_kind("manuals", "oem_xlsx_pinout")
    assert len(r8_rows) == 2
    for r in r8_rows:
        assert r["brand"] == "audi" and r["scope"] == "r8_2010_v10"
        assert r["chars"] == len(r["content"]) > 0
        assert jx(r)["pin_count"] == 167
    assert vx["d4_c7_xls"]["quarantined"] is True
    assert vx["d4_c7_xls"]["reason"] == "legacy_ole2_xls"
    assert vx["d4_c7_xls"]["rows"] == 0
    q = {item["path"]: item["reason"] for item in batch.quarantined}
    xls_rel = f"data/{VAG_REL}/rusefi-vag-oem-docs/OEM-Docs/VAG/D4_C7_ACAN_6.9.13_02.xls"
    assert q.get(xls_rel) == "legacy_ole2_xls", batch.quarantined
    assert len(batch.quarantined) == 1

    # ---- VAG BAP ---------------------------------------------------------
    bap = batch.stats["bap"]
    bap_files = sorted(
        (data_root / VAG_REL / "vag-bap-re" / "data" / "catalogue").glob("*.json")
    )
    actual_functions = sum(
        len(json.loads(_read_text(p)).get("functions") or []) for p in bap_files
    )
    actual_asg = len(
        json.loads(
            _read_text(data_root / VAG_REL / "vag-bap-re" / "data" / "asg_requests_mib2.json")
        )
    )
    assert len(bap_files) == 105 and actual_functions >= 2234 and actual_asg == 210
    assert bap["catalogue_files"] == 105
    assert bap["functions"] == 2234 and bap["functions"] == actual_functions
    assert bap["asg_requests"] == 210 and bap["asg_requests"] == actual_asg
    bap_funcs = by_kind("dids_pids", "vag_bap_function")
    bap_asg = by_kind("dids_pids", "vag_bap_asg_request")
    assert len(bap_funcs) == 2234 and len(bap_asg) == 210
    assert all(r["brand"] == "vag" and r["license"] == LIC_MIT for r in bap_funcs + bap_asg)
    assert all(jx(r)["protocol"] == "vag_bap" for r in bap_funcs + bap_asg)
    f1 = next(
        r for r in bap_funcs if r["identifier"] == "BAP_LSG01_DF3.0_FCT001"
    )
    assert f1["name"] == "GetAll" and jx(f1)["class"] == "Cache"
    assert jx(f1)["tx_size"] == 75 and jx(f1)["lsg_name"] == "Klima1"
    a1 = next(
        r for r in bap_asg if r["identifier"].startswith("BAP_ASG_001_")
    )
    assert "Aircon set factory default master" in a1["name"]
    assert jx(a1)["opcode"] == "SetGet" and jx(a1)["status"] == "simulated"
    assert len([s for s in batch.sources if "vag-bap-re/data/catalogue/" in s]) == 105
    asg_src = f"data/{VAG_REL}/vag-bap-re/data/asg_requests_mib2.json"
    assert batch.sources[asg_src]["records"] == 210

    # ---- Golf 7 GTD DSG PIDs --------------------------------------------
    golf = batch.stats["golf7"]
    assert golf["candidates"] == 40 and golf["torque_pids"] == 2
    assert golf["subsystems"] == {
        "battery": 4,
        "cluster": 3,
        "dpf": 20,
        "dsg": 4,
        "engine": 9,
    }, golf["subsystems"]
    cands = by_kind("dids_pids", "vag_mqb_did_candidate")
    torque = by_kind("dids_pids", "vag_mqb_torque_pid")
    assert len(cands) == 40 and len(torque) == 2
    assert all(
        r["brand"] == "volkswagen" and r["license"] == LIC_UNLIC and r["scope"] == "mqb_golf7_gtd_dsg"
        for r in cands + torque
    )
    dpf_rows = [r for r in cands if jx(r)["subsystem"] == "dpf"]
    assert len(dpf_rows) == 20 and all(jx(r)["dpf"] is True for r in dpf_rows)
    dsg_rows = [r for r in cands if jx(r)["subsystem"] == "dsg"]
    assert len(dsg_rows) == 4 and all(jx(r)["dsg"] is True for r in dsg_rows)
    eot = next(r for r in cands if r["identifier"] == "2211BE")
    assert eot["name"] == "Engine oil temperature" and eot["unit"] == "degC"
    assert jx(eot)["did"] == "11BE" and jx(eot)["required_session"] == "03"
    dpf_temp = next(r for r in cands if r["identifier"] == "2211B2")
    assert dpf_temp["name"] == "DPF inlet temperature"
    assert "T6Forum" in (dpf_temp["extra"] if isinstance(dpf_temp["extra"], str) else "")
    tq = next(r for r in torque if r["identifier"] == "222104")
    assert tq["name"] == "DSG Transmission Temperature"
    assert tq["unit"] == "°C" and tq["header"] == "7E1"
    assert jx(tq)["dsg"] is True and jx(tq)["dpf"] is False
    assert "ATAL" in jx(tq)["start_diagnostic"]

    # ---- DQ250 XDF / conv XML -------------------------------------------
    dq = batch.stats["dq250"]
    assert dq["tables"] == 216, f"dq250 tables={dq['tables']}"
    assert dq["constants"] == 26, f"dq250 constants={dq['constants']}"
    assert dq["conv_maps"] == 98, f"dq250 conv maps={dq['conv_maps']}"
    assert dq["files"]["F45M_DSG.xdf"]["tables"] == 95 and dq["files"]["F45M_DSG.xdf"]["constants"] == 8
    assert dq["files"]["F49M_DSG.xdf"]["tables"] == 115 and dq["files"]["F49M_DSG.xdf"]["constants"] == 16
    assert dq["files"]["F50M_DSG.xdf"]["tables"] == 6 and dq["files"]["F50M_DSG.xdf"]["constants"] == 2
    dq_tables = by_kind("dids_pids", "dq250_tcu_table")
    dq_consts = by_kind("dids_pids", "dq250_constant")
    dq_conv = by_kind("dids_pids", "dq250_tcu_conv_map")
    assert len(dq_tables) == 216 and len(dq_consts) == 26 and len(dq_conv) == 98
    assert all(
        r["brand"] == "volkswagen" and r["scope"] == "dsg_dq250" and jx(r)["write_capable"] is False
        for r in dq_tables + dq_consts + dq_conv
    )
    dq_sample = next(
        r for r in dq_tables if r["identifier"] == "DQ250_F49M_DSG_TABLE_0X2926"
    )
    assert dq_sample["name"] == "Target Shift Times Eco Mode"
    assert jx(dq_sample)["axes"][0]["embedded_data"]["mmedaddress"] == "0x184F0"
    assert jx(dq_sample)["axes"][0]["units"] == "%"
    dq_const = next(
        r for r in dq_consts if r["identifier"] == "DQ250_F49M_DSG_CONST_0XB"
    )
    assert "Gear Shift Display" in dq_const["name"]
    assert jx(dq_const)["embedded_data"]["mmedaddress"] == "0x14AA0"
    conv1 = next(r for r in dq_conv if jx(r)["index"] == 1)
    assert conv1["name"] == "Target Shift Times Eco Mode"
    assert jx(conv1)["children"][0]["attrib"]["offset"] == "#184FC"

    # ---- KWP1281 formula handlers ---------------------------------------
    kw = batch.stats["kwp1281"]
    assert kw["formulas"] == 182, f"kwp1281 formulas={kw['formulas']}"
    assert len(routines) == 182
    assert all(
        r["kind"] == "kwp1281_formula"
        and r["brand"] == "vag"
        and r["scope"] == "vag_kwp1281"
        and r["license"] == LIC_GPL3
        and jx(r)["write_capable"] is False
        for r in routines
    )
    kw_by_id = {r["identifier"]: r for r in routines}
    assert kw_by_id["KWP1281_0X01"]["name"].startswith("KWP1281 formula 0x01")
    assert "RPM" in kw_by_id["KWP1281_0X01"]["name"]
    ke1 = jx(kw_by_id["KWP1281_0X01"])
    assert "getMeasurementValue" in ke1["roles"]
    assert any("RPM" in c for c in ke1["comments"])
    k22 = jx(kw_by_id["KWP1281_0X22"])
    assert "getMeasurementUnits" in k22["roles"]
    assert "Idle correction" in " ".join(k22["comments"])
    k5f = jx(kw_by_id["KWP1281_0X5F"])
    assert "getMeasurementType" in k5f["roles"] and "getMeasurementText" in k5f["roles"]
    assert "ASCII long text" in " ".join(k5f["comments"])
    assert "KWP1281_0XB5" in kw_by_id
    assert all(r["procedure"] or r["description"] for r in routines)

    # ---- SSP manifest ----------------------------------------------------
    ssp = batch.stats["ssp"]
    assert ssp["entries"] == 13 and ssp["rows"] == 13 and ssp["sha256_verified"] == 13
    ssp_rows = by_kind("manuals", "oem_ssp_pdf")
    assert len(ssp_rows) == 13
    assert {r["identifier"] for r in ssp_rows} == {
        "SSP_202", "SSP_204", "SSP_206", "SSP_231", "SSP_238", "SSP_308",
        "SSP_311", "SSP_315", "SSP_326", "SSP_333", "SSP_364", "SSP_370", "SSP_382",
    }
    for r in ssp_rows:
        assert r["confidence"] == CONF_OEM and r["license"] == LIC_OEM_MANUAL
        assert r["brand"] == "volkswagen" and r["scope"] == "vag_ssp"
        assert r["url"] and r["url"].startswith("https://www.volkspage.net/")
        assert r["path"].endswith(".pdf")
        assert (data_root / r["path"][len("data/"):]).is_file()
        ex = jx(r)
        assert ex["file"] in r["path"] and ex["sha256"] and len(ex["sha256"]) == 64
        assert ex["pdf_bytes_embedded"] is False and ex["text_extracted"] is False
        assert "%PDF" not in r["content"] and len(r["content"]) < 1000
        assert r["chars"] == len(r["content"])
    ssp202 = next(r for r in ssp_rows if r["identifier"] == "SSP_202")
    assert ssp202["title"] == "SSP 202 - Vehicle Diagnosis System VAS 5051"
    assert jx(ssp202)["file"] == "ssp_202.pdf"
    assert jx(ssp202)["source_url"].endswith("SSP_202.pdf")
    ssp_manifest = f"data/{VAG_REL}/vag-ssp-pdfs/manifest.json"
    assert batch.sources[ssp_manifest]["confidence"] == CONF_OEM
    assert batch.sources[ssp_manifest]["license"] == LIC_OEM_MANUAL
    assert batch.sources[ssp_manifest]["records"] == 13

    # ---- Alfa Romeo BACCAble UDS 0x22 -----------------------------------
    ab = batch.stats["alfa_baccable"]
    assert ab["rows"] == 71, f"alfa baccable rows={ab['rows']}"
    assert ab["unique_ecu_did_pairs"] == 60, f"alfa unique pairs={ab['unique_ecu_did_pairs']}"
    assert len(ab["dpf_regen_enums"]) == 8 and "NSC De-NOx" in ab["dpf_regen_enums"]
    alfa_rows = by_kind("dids_pids", "alfa_uds22_read")
    assert len(alfa_rows) == 71
    assert all(
        r["brand"] == "alfaromeo"
        and r["scope"] == "giulia_stelvio_baccable"
        and r["license"] == LIC_BACCABLE
        and jx(r)["read_only"] is True
        and jx(r)["write_capable"] is False
        and jx(r)["service"] == "22"
        for r in alfa_rows
    )
    assert len({(jx(r)["request_header"], jx(r)["did"]) for r in alfa_rows}) == 60
    # Duplicate ECU+DID entries preserved as distinct entry rows.
    dup_rows = [r for r in alfa_rows if jx(r)["request_header"] == "18DA10F1" and jx(r)["did"] == "195A"]
    assert len(dup_rows) == 3
    a30 = next(r for r in alfa_rows if jx(r)["entry_index"] == 30)
    assert a30["name"] == "oil temperature (gasoline)"
    assert jx(a30)["did"] == "1302" and jx(a30)["reply_offset"] == 1
    assert a30["unit"] == "°C" and a30["header"] == "18DA10F1" and a30["ecu"] == "18DAF110"
    assert jx(a30)["reply_scale"] == 1 and jx(a30)["reply_val_offset"] == 0
    assert jx(a30)["vehicle"] == "Alfa Romeo Giulia / Stelvio"
    a56 = next(r for r in alfa_rows if jx(r)["entry_index"] == 56)
    assert "DPF temperature" in a56["name"] and a56["unit"] == "°C"
    assert jx(a56)["reply_scale"] == 0.02 and jx(a56)["reply_scale_offset"] == -40
    assert "NSC De-NOx" in jx(a56)["dpf_regen_enums"]
    a38 = next(r for r in alfa_rows if jx(r)["entry_index"] == 38)
    assert jx(a38)["reply_id"] == "0xDA18F110"
    assert jx(a38)["family"] == "gasoline"
    a19 = next(r for r in alfa_rows if jx(r)["entry_index"] == 19)
    assert jx(a19)["did"] == "3A16" and a19["header"] == "18DA10F1"
    assert jx(a19)["request_bytes_hex"] == "03 22 3A 16"
    assert jx(a19)["reply_len"] == 1 and jx(a19)["reply_val_offset"] == 0
    assert not any(jx(r)["write_capable"] for r in alfa_rows)

    # ---- Alfa Giulia JSON ------------------------------------------------
    gi = batch.stats["giulia"]
    assert gi["messages"] == 26 and gi["signals"] == 29
    gi_msgs = by_kind("can_messages", "giulia_can_message")
    gi_sigs = by_kind("can_messages", "giulia_can_signal")
    assert len(gi_msgs) == 26 and len(gi_sigs) == 29
    assert all(
        r["brand"] == "alfaromeo"
        and r["scope"] == "wp23_alfa_giulia_952"
        and "2.0T Q4" in r["vehicle"]
        for r in gi_msgs + gi_sigs
    )
    g0fc = next(r for r in gi_msgs if r["identifier"] == "0FC")
    assert g0fc["name"] == "Engine" and g0fc["period_ms"] == "10"
    gf = jx(g0fc, "fields_json")
    assert gf["signals"][0]["name"] == "Engine RPM" and gf["signals"][0]["role"] == "rpm"
    g2ef = next(r for r in gi_msgs if r["identifier"] == "2EF")
    assert len(jx(g2ef, "fields_json")["signals"]) == 3
    g101 = next(r for r in gi_msgs if r["identifier"] == "101")
    assert len(jx(g101, "fields_json")["signals"]) == 2
    assert len(gi_msgs) == 26 and len({r["identifier"] for r in gi_msgs}) == 26
    assert len({r["identifier"] for r in gi_sigs}) == 29
    gs = next(r for r in gi_sigs if r["name"] == "Engine RPM")
    assert jx(gs, "fields_json")["role"] == "rpm" and jx(gs, "fields_json")["unit"] == "rpm"

    # ---- BiggRanger ODS --------------------------------------------------
    ods = batch.stats["ods"]
    assert ods["files"]["CAN-C JK WK DN.ods"]["ids"] == 60
    assert ods["files"]["CAN-IHS 2008 DN.ods"]["ids"] == 66
    assert ods["files"]["CAN-IHS 2010 JK.ods"]["ids"] == 56
    assert ods["total_ids"] == 182 and ods["rows"] == 182
    ods_rows = by_kind("can_messages", "jeep_ods_can_id")
    assert len(ods_rows) == 182
    assert all(r["brand"] == "jeep" and r["license"] == LIC_UNLIC for r in ods_rows)
    assert all("dodge" in jx(r)["aliases"] for r in ods_rows)
    assert all(jx(r)["brand_alias"] == "dodge" for r in ods_rows)
    ods_sets = {r["scope"] for r in ods_rows}
    assert ods_sets == {
        "wp23_jeep_can_c_jk_wk_dn",
        "wp23_dodge_durango_2008_can_ihs",
        "wp23_jeep_wrangler_jk_2010_can_ihs",
    }
    ods_c = [r for r in ods_rows if r["scope"] == "wp23_jeep_can_c_jk_wk_dn"]
    assert len(ods_c) == 60 and "0A0" in {r["identifier"] for r in ods_c}
    ods_0a0 = next(r for r in ods_c if r["identifier"] == "0A0")
    assert "Key Position" in jx(ods_0a0)["columns"].get("Purpose", "")
    ods_2010 = [r for r in ods_rows if r["scope"] == "wp23_jeep_wrangler_jk_2010_can_ihs"]
    assert len(ods_2010) == 56 and "1E1" in {r["identifier"] for r in ods_2010}
    assert jx(ods_2010[0])["matrix_header"][0] == "CAN IHS ID"

    # ---- Fiat Ducato X250 WiCAN -----------------------------------------
    dc = batch.stats["ducato_x250"]
    assert dc["can_ids"] == 7 and dc["signals"] == 17 and dc["rows"] == 24
    dc_msgs = by_kind("can_messages", "ducato_x250_wican_message")
    dc_sigs = by_kind("can_messages", "ducato_x250_wican_signal")
    assert len(dc_msgs) == 7 and len(dc_sigs) == 17
    assert all(
        r["brand"] == "fiat"
        and r["vehicle"] == "Fiat Ducato X250"
        and r["scope"] == "wp23_fiat_ducato_x250_wican"
        and r["license"] == LIC_MIT
        for r in dc_msgs + dc_sigs
    )
    assert {r["identifier"] for r in dc_msgs} == {"180", "281", "286", "380", "39A", "603", "643"}
    assert {r["name"] for r in dc_sigs} >= {"speed_kmh", "rpm", "coolant_c", "odometer_km", "doors"}
    ds = next(r for r in dc_sigs if r["name"] == "speed_kmh")
    assert jx(ds)["can_id_dec"] == 646 and jx(ds)["start_bit"] == 16 and jx(ds)["bit_length"] == 16
    assert jx(ds)["expression"] == "V/16" and jx(ds)["cycle_ms"] == 1000
    assert jx(next(r for r in dc_msgs if r["identifier"] == "286"))["signal_count"] == 1

    # ---- Fiat Fiorino protocol.py ---------------------------------------
    fi = batch.stats["fiorino"]
    assert fi["rows"] == 20 and fi["identity"] == 14 and fi["dtc_read"] == 5
    assert fi["tester_present"] == 1 and fi["write_commands"] == 0
    fi_rows = by_kind("dids_pids", "fiat_fiorino_read_command")
    assert len(fi_rows) == 20
    assert all(
        r["brand"] == "fiat"
        and r["scope"] == "fiat_fiorino_1_3_multijet_mjd6f3"
        and r["header"] == "18DA10F1"
        and r["ecu"] == "18DAF110"
        and jx(r)["write_capable"] is False
        and jx(r)["request_header"] == "18DA10F1"
        and jx(r)["response_header"] == "18DAF110"
        and jx(r)["request_header_at"] == "ATSHDA10F1"
        and jx(r)["response_filter_at"] == "ATCRA18DAF110"
        for r in fi_rows
    )
    fi_by_id = {r["identifier"]: r for r in fi_rows}
    for cmd in (
        "0902", "0904", "1A80", "1A90", "1A91", "1A92", "1A94", "1A97",
        "22F187", "22F189", "22F190", "22F191", "22F194", "22F195",
        "03", "07", "0A", "1902FF", "1800FF00", "3E00",
    ):
        assert cmd in fi_by_id, f"Fiorino missing command {cmd}"
    assert jx(fi_by_id["0902"])["category"] == "identity"
    assert jx(fi_by_id["1902FF"])["category"] == "dtc_read"
    assert jx(fi_by_id["1902FF"])["service"] == "19"
    assert jx(fi_by_id["3E00"])["category"] == "tester_present"
    assert all(
        jx(r)["service"] not in {"2E", "2F", "31", "27", "11", "14", "04", "28", "85"}
        for r in fi_rows
    )

    # ---- Jeep XJ scanner DTCs -------------------------------------------
    xj = batch.stats["xj_scanner"]
    assert xj["dtcs"] == 232 and xj["rows"] == 232
    assert len(dtcs) == 232
    assert all(
        r["brand"] == "jeep"
        and r["scope"] == "chrysler_sci_obd1"
        and r["license"] == LIC_GPL3
        and re.fullmatch(r"[0-9A-F]{2}", r["code"])
        for r in dtcs
    )
    dtc_by_code = {r["code"]: r for r in dtcs}
    assert dtc_by_code["00"]["title"] == "UNRECOGNIZED DTC"
    assert dtc_by_code["01"]["title"] == "NO CAM SIGNAL AT PCM"
    assert dtc_by_code["EF"]["title"] == "AISIN AW4 TRANSMISSION DTC PRESENT"
    assert "BE" not in dtc_by_code
    assert jx(dtc_by_code["01"])["byte_int"] == 1
    assert jx(dtc_by_code["01"])["parsed_with"] == "ast.literal_eval"

    # ---- OEM bodybuilder PDF manifest -----------------------------------
    bb = batch.stats["bodybuilder"]
    assert bb["entries"] == 5 and bb["rows"] == 5 and bb["sha256_verified"] == 5
    assert bb["brands"] == {"iveco": 2, "ram": 3}
    bb_rows = by_kind("manuals", "oem_manual_pdf")
    assert len(bb_rows) == 5
    assert all(
        r["confidence"] == CONF_OEM
        and r["license"] == LIC_OEM_MANUAL
        and r["scope"] == "stellantis_oem_bodybuilder"
        and r["url"] and r["url"].startswith("https://web.archive.org/")
        and r["path"].endswith(".pdf")
        and r["chars"] == len(r["content"]) > 0
        and jx(r)["pdf_bytes_embedded"] is False
        and "%PDF" not in r["content"]
        for r in bb_rows
    )
    bb_by_id = {r["identifier"]: r for r in bb_rows}
    assert bb_by_id["FMS_TRUCK_STANDARD_V05_2024"]["brand"] == "iveco"
    ram_promaster = bb_by_id["RAM_PROMASTER_VF_POWER_CONN_2015"]
    assert ram_promaster["brand"] == "ram"
    assert "fiat" in jx(ram_promaster)["aliases"]
    assert bb_by_id["RAM_UPFITTER_WIRING_2014"]["brand"] == "ram"
    assert bb_by_id["RAM_ELECTRICAL_MOD_2015"]["brand"] == "ram"
    assert batch.sources[f"data/{STEL_REL}/oem_bodybuilder_pdfs/manifest.json"]["records"] == 5

    # ---- final table counts ---------------------------------------------
    assert len(can) == 13218, f"can_messages={len(can)}"
    assert len(dids) == 2917, f"dids_pids={len(dids)}"
    assert len(routines) == 182, f"routines={len(routines)}"
    assert len(dtcs) == 232, f"dtcs={len(dtcs)}"
    assert len(manuals) == 20, f"manuals={len(manuals)}"
    counts = batch.counts()
    assert counts == {
        "can_messages": 13218,
        "dids_pids": 2917,
        "routines": 182,
        "dtcs": 232,
        "manuals": 20,
    }, f"unexpected table counts: {counts}"
    assert not rows["proxi_coding"] and not rows["ecus"] and not rows["seedkey_refs"]
    assert not rows["translations"] and not rows["wmi"]

    print(
        "selftest details:",
        f"can_messages={len(can)}",
        f"dids_pids={len(dids)}",
        f"routines={len(routines)}",
        f"dtcs={len(dtcs)}",
        f"manuals={len(manuals)}",
        f"sources={len(batch.sources)}",
        f"quarantined={len(batch.quarantined)}",
        f"dbc_messages={len(dbc_msgs)}",
        f"dbc_signals={len(dbc_sigs)}",
        f"pq35_xlsx_msgs={pqx['messages']}",
        f"pq35_xlsx_signals={pqx['signals']}",
        f"a4b8_xlsx_msgs={a4['messages']}",
        f"a4b8_xlsx_signals={a4['signals']}",
        f"r8_pins={r8['connectors']}",
        f"bap_functions={bap['functions']}",
        f"bap_asg={bap['asg_requests']}",
        f"golf7_candidates={golf['candidates']}",
        f"golf7_torque={golf['torque_pids']}",
        f"dq250_tables={dq['tables']}",
        f"dq250_constants={dq['constants']}",
        f"dq250_conv_maps={dq['conv_maps']}",
        f"kwp1281_formulas={kw['formulas']}",
        f"ssp_pdfs={ssp['rows']}",
        f"alfa_baccable={ab['rows']}",
        f"alfa_unique_pairs={ab['unique_ecu_did_pairs']}",
        f"giulia_msgs={gi['messages']}",
        f"giulia_signals={gi['signals']}",
        f"jeep_ods_ids={ods['total_ids']}",
        f"ducato_ids={dc['can_ids']}",
        f"ducato_signals={dc['signals']}",
        f"fiorino_commands={fi['rows']}",
        f"xj_dtcs={xj['dtcs']}",
        f"bodybuilder_pdfs={bb['rows']}",
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="WP23 branch 3 VAG + Fiat/FCA/Stellantis deep-hunt ingestor"
    )
    parser.add_argument("--selftest", action="store_true", help="run ingestion selftest")
    parser.add_argument("--data-root", default=None, help="override data root")
    parser.add_argument("--json", action="store_true", help="emit batch.to_dict() as JSON")
    args = parser.parse_args(argv)
    if args.selftest and not args.data_root:
        return selftest_cli(ingest, MODULE, _selftest_checks)
    root = resolve_data_root(args.data_root) if args.data_root else DEFAULT_DATA_ROOT
    batch = ingest(root)
    if args.selftest:
        if not isinstance(batch, NormalizedBatch):
            raise AssertionError("wp23_vag_fiat.ingest() must return NormalizedBatch")
        _selftest_checks(batch, root)
        total = sum(batch.counts().values())
        print(batch.summary())
        print(f"{MODULE}.selftest OK: rows={total} sources={len(batch.sources)}")
        return 0
    if args.json:
        print(json.dumps(batch.to_dict(), ensure_ascii=False, sort_keys=True, default=str))
    else:
        print(batch.summary())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
