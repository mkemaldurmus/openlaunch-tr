#!/usr/bin/env python3
"""WP21 — deep extraction of previously mislabeled EXTERNAL_TOOL/NO_USABLE_DATA corpora.

Read-only, stdlib-only, offline.  Reads only real, structured diagnostic data
that was verified during the WP21 local audit and emits normalized rows into
the unified SQLite tables (with ``source``, ``license``,
``confidence="imported_unverified"`` and ``vehicle_verified=0``):

* ``stellantis/x290-body-can`` — 29-bit body-CAN frame/signal map (36 frames:
  28 documented + sample-only network IDs) and 32 advertised Mode 01 OBD PIDs.
* ``global/volvo-ddd`` — 7 ECM/TCM/DEM/REM/SWM/CEM/CCM modules + 41 active
  request-bearing sensor DIDs with C scaling formulas (1 commented-out source
  sensor is intentionally not emitted).
* ``global/volvo-can`` — 7 documented 29-bit Volvo CAN frames (6 with bit
  layouts/decoders + SWM2 label).
* ``bmw/refs`` — EDIABAS VehicleSeries.xml (16,923 raw ECU entries → 12,491
  unique series/DA/name/SGBD rows), 124 opendiag chassis, 50 opendiag module
  diagnostic addresses, 38 idrive7 G20/F-series runtime ECU addresses, and
  65 EDIABAS ccpage read-errors ECU→SGBD rows.
* ``stellantis/esco-ev-obd-scanner`` — the missed ``volvo-v70-2008.json``
  (4 ECUs, 65 DIDs, 22 discovered DIDs, 6 live PIDs; CC-BY-4.0).
* ``bmw/bimmer-json`` — 3 full DME telegram dumps (90 KWP/DS2 requests,
  432 parameter rows with FACT_A/FACT_B scaling metadata).
* ``test_tools/uds_emulators`` — 3 unindexed EcuBus-Pro DBCs (35 messages,
  249 signals; Apache-2.0; duplicate Model3CAN.dbc intentionally skipped).
* ``vag/vw-eup-obd-can-logs`` — 2 CarScanner CSVs (51 Mode 22 PID rows).
* ``bmw/node-bmw-ref`` — e90 Tool32 IDs (407 rows), module diag IDs (67
  rows) and I-Bus message table (2,871 data rows).

No upstream data bytes are modified and no discovered scripts are executed.
"""

from __future__ import annotations

import csv
import gzip
import io
import json
import re
import sys
import time
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (  # type: ignore
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )
except ImportError:  # pragma: no cover
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "wp21_ext_mined"
CONF = "imported_unverified"


def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def _rel(data_root: Path, path: Path) -> str:
    return "data/" + path.relative_to(data_root).as_posix()


def _upper(value: Any) -> str:
    return str(value or "").strip().upper()


def _uniq(seen: Counter, base: str) -> str:
    base = _upper(base) or "UNKNOWN"
    seen[base] += 1
    return base if seen[base] == 1 else f"{base}#{seen[base]}"


def _add_source(batch: NormalizedBatch, rel: str, *, kind: str, title: str,
                license_name: str, records: int, notes: str | None = None) -> None:
    batch.add_source(
        rel,
        kind=kind,
        title=title,
        license=license_name,
        confidence=CONF,
        records=records,
        notes=notes,
    )


# ---------------------------------------------------------------------------
# 1. Stellantis X290 body CAN (Ducato / Jumper / Boxer)
# ---------------------------------------------------------------------------
_X290_FRAME_RE = re.compile(r"\b([0-9A-F]{7})\b")
_X290_SIG_CELL_RE = re.compile(r"^\s*(\d{2})\s*$")


def _md_cells(line: str) -> list[str]:
    return [c.strip().replace("\\|", "|") for c in re.split(r"(?<!\\)\|", line.strip().strip("|"))]


def _ingest_x290(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root / "stellantis" / "x290-body-can"
    doc_can = base / "docs" / "CAN_SIGNALS.md"
    doc_obd = base / "docs" / "OBD_AND_DPF.md"
    sample = base / "samples" / "2026-11-13-marked-tests.csv.gz"
    if not doc_can.is_file():
        return {}
    license_doc = "CC-BY-4.0"

    signals: dict[int, list[dict[str, Any]]] = {}
    candidates: dict[int, list[dict[str, Any]]] = {}
    txt = _read_text(doc_can)
    in_x250 = False
    for line in txt.splitlines():
        if not line.startswith("|"):
            in_x250 = False
            continue
        cells = _md_cells(line)
        if len(cells) == 4 and cells[0] == "Signal":
            in_x250 = False
            continue
        if len(cells) >= 2 and cells[0].startswith("X250"):
            in_x250 = True
            continue
        if in_x250:
            continue
        if len(cells) == 4 and cells[0] not in ("Signal",) and not set(cells[0]) <= set("- "):
            ids = [int(m.group(1), 16) for m in _X290_FRAME_RE.finditer(cells[1])]
            for fid in ids:
                signals.setdefault(fid, []).append({
                    "signal": cells[0],
                    "bytes": cells[1],
                    "scaling": cells[2],
                    "status": cells[3],
                })
        elif len(cells) == 2 and cells[0] not in ("Frame / bits",) and not set(cells[0]) <= set("- "):
            ids = [int(m.group(1), 16) for m in _X290_FRAME_RE.finditer(cells[0])]
            for fid in ids:
                candidates.setdefault(fid, []).append({
                    "bits": cells[0],
                    "observed": cells[1],
                })

    doc_ids = set(signals) | set(candidates)

    # Sample capture: frame IDs, DLC and frame counts (no payload mutation).
    sample_counts: dict[int, int] = {}
    sample_dlcs: dict[int, set[int]] = {}
    sample_lines = 0
    if sample.is_file():
        with gzip.open(sample, "rt", encoding="utf-8", errors="replace") as fh:
            for line in fh:
                r = line.rstrip("\n").split(",")
                if len(r) < 6 or r[1] != "F":
                    continue
                try:
                    fid = int(r[3].rstrip("Xx"), 16)
                    data_bytes = bytes.fromhex(r[5])
                except ValueError:
                    continue
                sample_counts[fid] = sample_counts.get(fid, 0) + 1
                sample_dlcs.setdefault(fid, set()).add(len(data_bytes))
                sample_lines += 1

    all_ids = sorted(doc_ids | set(sample_counts))
    seen: Counter = Counter()
    rows: list[dict[str, Any]] = []
    for fid in all_ids:
        sig_rows = signals.get(fid, [])
        cand_rows = candidates.get(fid, [])
        observed = sample_counts.get(fid)
        if observed:
            src_rel = _rel(data_root, sample) if fid not in doc_ids else _rel(data_root, doc_can)
        else:
            src_rel = _rel(data_root, doc_can)
        if sig_rows:
            name = sig_rows[0]["signal"]
        elif cand_rows:
            name = f"X290 CAN candidate {fid:07X}"
        else:
            name = f"X290 CAN frame {fid:07X}"
        parts = [f"0x{fid:07X}"]
        if sig_rows:
            parts.append("decoded: " + "; ".join(
                f"{s['signal']} ({s['bytes']}): {s['scaling']} [{s['status']}]"
                for s in sig_rows
            ))
        if cand_rows:
            parts.append("undecoded candidates: " + "; ".join(
                f"{c['bits']}: {c['observed']}" for c in cand_rows
            ))
        if observed:
            parts.append(f"sample: {observed} frames, DLC {sorted(sample_dlcs.get(fid, set()))}")
        content = " | ".join(parts)[:900]
        fields = {
            "can_id_hex": f"0x{fid:07X}",
            "signals": sig_rows,
            "undecoded_candidates": cand_rows,
            "sample_frames": observed,
            "sample_dlc": sorted(sample_dlcs.get(fid, set())) if observed else [],
        }
        extra = {
            "format": "x290_body_can_map",
            "dataset": "stellantis/x290-body-can",
            "documented": fid in doc_ids,
            "sample_observed": bool(observed),
            "can_id_dec": fid,
            "bitrate_kbps": 50,
            "id_format": "29-bit extended",
            "docs_file": _rel(data_root, doc_can),
            "sample_file": _rel(data_root, sample) if sample.is_file() else None,
            "license": license_doc,
        }
        rows.append({
            "kind": "x290_body_can_frame",
            "identifier": _uniq(seen, f"0X{fid:08X}"),
            "name": name[:240],
            "bus": "Body CAN 50 kbit/s (29-bit)",
            "dlc": str(sorted(sample_dlcs[fid])[-1]) if fid in sample_dlcs and len(sample_dlcs[fid]) == 1 else None,
            "period_ms": None,
            "content": content,
            "fields_json": fields,
            "brand": "fiat",
            "vehicle": "Ducato / Jumper / Boxer (X290)",
            "scope": "stellantis/x290-body-can",
            "extra": extra,
        })
    for fid_s, row in zip(all_ids, rows):
        src = (
            _rel(data_root, sample)
            if (fid_s in sample_counts and fid_s not in doc_ids)
            else _rel(data_root, doc_can)
        )
        batch.add_row("can_messages", row, source=src, license=license_doc, confidence=CONF)
    added_rows = len(rows)

    if doc_can.is_file():
        _add_source(
            batch, _rel(data_root, doc_can), kind="x290_can_signals_md",
            title="X290 body CAN signal map", license_name=license_doc,
            records=len(doc_ids), notes="CC BY 4.0 per repository README.",
        )
    if sample.is_file():
        _add_source(
            batch, _rel(data_root, sample), kind="x290_marked_test_capture",
            title="X290 18-minute marked-tests capture", license_name=license_doc,
            records=len(sample_counts),
            notes=f"{sample_lines} frames; VIN/immobiliser/module-ID frames removed upstream.",
        )

    # OBD Mode 01 PIDs documented for 29-bit ECU 18DAF110.
    obd_rows = 0
    if doc_obd.is_file():
        obd_text = _read_text(doc_obd)
        m = re.search(r"Advertised Mode 01 PIDs:\s*\n+```\n([^`]+)```", obd_text)
        pids: list[str] = []
        if m:
            pids = re.findall(r"\b([0-9A-F]{2})\b", m.group(1).upper())
        highlights: dict[str, tuple[str, str]] = {}
        for line in obd_text.splitlines():
            if not line.startswith("|"):
                continue
            cells = _md_cells(line)
            if len(cells) == 3 and re.fullmatch(r"`([0-9A-Fa-f]{2})`", cells[0]):
                highlights[cells[0].strip("`").upper()] = (cells[1], cells[2])
        merged: list[str] = []
        for pid in pids + list(highlights):
            if pid not in merged:
                merged.append(pid)
        for pid in sorted(merged):
            name, notes = highlights.get(pid, (f"Mode 01 PID 0x{pid}", ""))
            description = f"Mode 01 PID 0x{pid} advertised by ECU 18DAF110 on X290."
            if notes:
                description += f" {notes}"
            formula = notes if pid in ("7A",) else None
            row = {
                "kind": "x290_obd_mode01_pid",
                "identifier": _uniq(seen, f"0X{pid}"),
                "name": name[:240],
                "description": description[:600],
                "brand": "fiat",
                "scope": "stellantis/x290-body-can/obd_mode01",
                "header": "18DAF110",
                "ecu": "Engine ECU (29-bit 18DAF110)",
                "unit": "kPa" if pid == "7A" else ("g/s" if pid == "10" else None),
                "formula": formula,
                "min_value": None,
                "max_value": None,
                "extra": {
                    "format": "x290_obd_mode01_pid",
                    "service": "0x01",
                    "pid": f"0x{pid}",
                    "advertised": pid in pids,
                    "highlight_note": notes or None,
                    "file": _rel(data_root, doc_obd),
                },
            }
            batch.add_row(
                "dids_pids", row, source=_rel(data_root, doc_obd),
                license=license_doc, confidence=CONF,
            )
            obd_rows += 1
        _add_source(
            batch, _rel(data_root, doc_obd), kind="x290_obd_dpf_md",
            title="X290 standard OBD and DPF guide", license_name=license_doc,
            records=obd_rows, notes="Mode 01 PID list + DPF ΔP/fuel regeneration method.",
        )

    return {
        "can_frames": added_rows,
        "documented_frames": len(doc_ids),
        "sample_frames": len(sample_counts),
        "sample_lines": sample_lines,
        "obd_pids": obd_rows,
    }


# ---------------------------------------------------------------------------
# 2. Volvo DDD firmware (2005 XC70 B5254T2 AW55) module/sensor definitions
# ---------------------------------------------------------------------------
def _strip_c_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = re.sub(r"//[^\n]*", "", text)
    return text


def _c_calls(text: str, macro: str) -> list[tuple[int, list[str]]]:
    out: list[tuple[int, list[str]]] = []
    i = 0
    n = len(text)
    needle = macro + "("
    while True:
        j = text.find(needle, i)
        if j < 0:
            break
        k = j + len(needle)
        depth = 1
        in_str: str | None = None
        esc = False
        while k < n and depth:
            c = text[k]
            if in_str:
                if esc:
                    esc = False
                elif c == "\\":
                    esc = True
                elif c == in_str:
                    in_str = None
            else:
                if c in "\"'":
                    in_str = c
                elif c == "(":
                    depth += 1
                elif c == ")":
                    depth -= 1
            k += 1
        inner = text[j + len(needle):k - 1]
        parts: list[str] = []
        cur: list[str] = []
        d = 0
        st: str | None = None
        es = False
        for c in inner:
            if st:
                cur.append(c)
                if es:
                    es = False
                elif c == "\\":
                    es = True
                elif c == st:
                    st = None
            else:
                if c in "\"'":
                    st = c
                    cur.append(c)
                elif c in "([{":
                    d += 1
                    cur.append(c)
                elif c in ")]}":
                    d -= 1
                    cur.append(c)
                elif c == "," and d == 0:
                    parts.append("".join(cur).strip())
                    cur = []
                else:
                    cur.append(c)
        if cur:
            parts.append("".join(cur).strip())
        out.append((j, parts))
        i = k
    return out


def _clean_c_expr(expr: str) -> str | None:
    s = expr.strip()
    if s.startswith("(") and s.endswith(")"):
        s = s[1:-1].strip()
    s = re.sub(r"sensor->value\.v_(?:float|int|string)\s*=\s*", "", s)
    # Drop parenthesised C statements after the assignment (side effects).
    s = s.strip()
    return s or None


def _parse_int(token: str) -> int | None:
    try:
        return int(token.strip(), 0)
    except ValueError:
        return None


def _ingest_volvo_ddd(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    path = data_root / "global" / "volvo-ddd" / "data" / "2005_xc70_b5254t2_aw55_us.h"
    if not path.is_file():
        return {}
    rel = _rel(data_root, path)
    lic = "GPL-3.0"
    raw_text = _read_text(path)
    text = _strip_c_comments(raw_text)
    scope = "volvo_ddd:2005_xc70_b5254t2_aw55_us"
    seen: Counter = Counter()
    module_rows = 0
    modules: dict[str, dict[str, Any]] = {}
    for _, args in _c_calls(text, "DECLARE_MODULE"):
        if len(args) < 7:
            continue
        mod = args[1].strip()
        name = args[2].strip().strip('"')
        req_id = _parse_int(args[3])
        can_id = _parse_int(args[4])
        bus = args[5].strip()
        frame_type = args[6].strip()
        modules[mod] = {
            "name": name,
            "req_id": req_id,
            "can_id": can_id,
            "bus": bus,
            "frame_type": frame_type,
        }
        row = {
            "kind": "volvo_ddd_module",
            "identifier": _uniq(seen, f"VOLVO_DDD:{mod}:0X{req_id:02X}" if req_id is not None else f"VOLVO_DDD:{mod}"),
            "name": name[:240],
            "brand": "volvo",
            "scope": scope,
            "platform": "Volvo P2 (2005 XC70)",
            "part_number": None,
            "engine": "B5254T2",
            "vehicle": "2005 Volvo XC70 (P2)",
            "tx_id": None,
            "rx_id": None,
            "protocol": f"{bus} {frame_type}",
            "keys": {
                "diag_req_id": f"0x{req_id:02X}" if req_id is not None else None,
                "can_id": f"0x{can_id:08X}" if can_id is not None else None,
                "canbus": bus,
                "frame_type": frame_type,
            },
            "extra": {
                "format": "volvo_ddd_module",
                "file": rel,
                "license": lic,
            },
        }
        batch.add_row("ecus", row, source=rel, license=lic, confidence=CONF)
        module_rows += 1

    did_rows = 0
    skipped = 0
    commented_line = None
    for line in raw_text.splitlines():
        if line.lstrip().startswith("//") and "DECLARE_SENSOR" in line:
            commented_line = line.strip()
            break
    for _, args in _c_calls(text, "DECLARE_SENSOR"):
        if len(args) < 7:
            skipped += 1
            continue
        mod = args[1].strip()
        enum_id = args[2].strip()
        name = args[3].strip().strip('"')
        req_arg = args[4].strip()
        val_type = args[5].strip()
        fn = args[6].strip()
        m = re.match(r"ARRAY\s*\((.*)\)$", req_arg, re.S)
        req_tokens = [x.strip() for x in m.group(1).split(",") if x.strip()] if m else []
        req_ints = [_parse_int(x) for x in req_tokens]
        if (
            not req_ints
            or any(v is None for v in req_ints)
            or len(req_ints) < 3
            or req_ints[0] not in (0xA5, 0xA6)
        ):
            skipped += 1
            continue
        req_bytes = [int(v) for v in req_ints if v is not None]
        mod_info = modules.get(mod, {})
        did_hex = ":".join(f"{b:02X}" for b in req_bytes)
        formula = _clean_c_expr(fn)
        row = {
            "kind": "volvo_ddd_sensor_did",
            "identifier": _uniq(seen, f"{mod}:{did_hex}"),
            "name": name[:240],
            "description": f"{enum_id} ({val_type}) on {mod}",
            "brand": "volvo",
            "scope": scope,
            "header": f"0X{mod_info['can_id']:08X}" if mod_info.get("can_id") is not None else None,
            "ecu": mod,
            "unit": None,
            "formula": formula[:600] if formula else None,
            "min_value": None,
            "max_value": None,
            "extra": {
                "format": "volvo_ddd_sensor",
                "request_bytes": req_bytes,
                "request_hex": " ".join(f"{b:02X}" for b in req_bytes),
                "request_service": f"0x{req_bytes[0]:02X}",
                "sensor_enum": enum_id,
                "value_type": val_type,
                "module": mod,
                "module_req_id": f"0x{mod_info['req_id']:02X}" if mod_info.get("req_id") is not None else None,
                "module_can_id": f"0x{mod_info['can_id']:08X}" if mod_info.get("can_id") is not None else None,
                "canbus": mod_info.get("bus"),
                "raw_fn": fn[:600],
                "file": rel,
                "license": lic,
            },
        }
        batch.add_row("dids_pids", row, source=rel, license=lic, confidence=CONF)
        did_rows += 1
    if did_rows:
        _add_source(
            batch, rel, kind="volvo_ddd_car_header",
            title="Volvo DDD 2005 XC70 B5254T2 AW55 car definition",
            license_name=lic, records=did_rows + module_rows,
            notes="GPL-3.0 firmware source; read-only, not executed.",
        )
    return {
        "modules": module_rows,
        "sensor_dids": did_rows,
        "non_request_sensors_skipped": skipped,
        "commented_out_sensor_line": commented_line is not None,
    }


# ---------------------------------------------------------------------------
# 3. Volvo low-speed CAN adapter firmware + decoded module notes
# ---------------------------------------------------------------------------
_VOLVO_CAN_DOCS = {
    "00e00442": ("CCM", "ccm.txt"),
    "00617ff8": ("CEM", "cem.txt"),
    "03003028": ("GearBox", "gearbox.txt"),
    "02605020": ("LSM", "lsm.txt"),
    "01e0522e": ("REM", "rem.txt"),
    "00404066": ("SWM", "swm.txt"),
    "0221300a": ("SWM2", "swm.txt"),
}


def _parse_volvo_doc(path: Path) -> tuple[list[tuple[int, str]], str]:
    text = _read_text(path)
    lines = [l.strip() for l in text.splitlines() if l.strip()]
    ids: list[tuple[int, str]] = []
    if lines:
        first = lines[0]
        for token in re.findall(r"\b([0-9A-Fa-f]{7,8})\b", first):
            val = int(token, 16)
            ids.append((val, "first-line id"))
        if path.name == "swm.txt":
            for i, line in enumerate(lines):
                if line.lower().startswith("swm2") and i + 1 < len(lines):
                    for token in re.findall(r"\b([0-9A-Fa-f]{7,8})\b", line):
                        ids.append((int(token, 16), lines[i + 1] if i + 1 < len(lines) else "swm2"))
    return ids, text


def _ingest_volvo_can(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root / "global" / "volvo-can"
    header = base / "VolvoCan" / "include" / "VolvoCan.h"
    if not header.is_file():
        return {}
    lic = "LGPL-2.1"
    header_text = _read_text(header)
    code_ids: dict[int, dict[str, str]] = {}
    for m in re.finditer(r"static\s+const\s+unsigned\s+long\s+(\w+)\s*Id\s*=\s*(0x[0-9A-Fa-f]+)\s*;", header_text):
        code_ids[int(m.group(2), 16)] = {"var": m.group(1), "raw": m.group(2)}
    expr_by_var: dict[str, list[str]] = {}
    for cm in re.finditer(r"case\s+(\w+)\s*:\s*\{(.*?)\n\s*\}", header_text, re.S):
        lines = [
            l.strip()
            for l in cm.group(2).splitlines()
            if "msg.data" in l and not l.lstrip().startswith("//")
        ]
        if lines:
            expr_by_var[cm.group(1)] = lines

    doc_ids: dict[int, dict[str, Any]] = {}
    doc_files: dict[int, Path] = {}
    for key, (label, fname) in _VOLVO_CAN_DOCS.items():
        fid = int(key, 16)
        path = base / "doc" / "VolvoModules" / fname
        if not path.is_file():
            continue
        id_list, text = _parse_volvo_doc(path)
        if not any(v == fid for v, _ in id_list):
            continue
        # Store only the docs section relevant to the ID where possible.
        doc_ids[fid] = {"label": label, "doc_file": path, "doc_text": text}
    all_ids = sorted(set(doc_ids) | set(code_ids))
    seen: Counter = Counter()
    rows = 0
    for fid in all_ids:
        meta = doc_ids.get(fid, {})
        code_meta = code_ids.get(fid, {})
        label = meta.get("label") or code_meta.get("var") or f"CAN 0x{fid:X}"
        exprs = (
            expr_by_var.get(code_meta.get("var", "") + "Id")
            or expr_by_var.get(code_meta.get("var", ""), [])
        )
        doc_text = meta.get("doc_text", "")
        summary = " ".join(l.strip() for l in doc_text.splitlines() if l.strip())[:500]
        fields = {
            "can_id_hex": f"0x{fid:08X}",
            "label": label,
            "firmware_var": code_meta.get("var"),
            "firmware_case": code_meta.get("var"),
            "firmware_expressions": exprs,
            "documentation_text": doc_text[:2000] if doc_text else None,
        }
        extra = {
            "format": "volvo_can_frame",
            "dataset": "global/volvo-can",
            "bus": "Volvo low-speed CAN 125 kbit/s",
            "header_file": _rel(data_root, header) if fid in code_ids else None,
            "doc_file": _rel(data_root, meta["doc_file"]) if meta.get("doc_file") else None,
            "license": lic,
        }
        src_path = meta.get("doc_file") or header
        row = {
            "kind": "volvo_can_frame",
            "identifier": _uniq(seen, f"0X{fid:08X}"),
            "name": f"{label} (0x{fid:08X})",
            "bus": "Low-speed CAN 125 kbit/s (29-bit)",
            "dlc": "8" if doc_text else None,
            "period_ms": None,
            "content": (f"{label}: {summary}" if summary else f"{label}: {len(exprs)} firmware decode expressions")[:900],
            "fields_json": fields,
            "brand": "volvo",
            "vehicle": "Volvo P2 (XC70/XC90/V70 low-speed CAN)",
            "scope": "global/volvo-can",
            "extra": extra,
        }
        batch.add_row("can_messages", row, source=_rel(data_root, src_path), license=lic, confidence=CONF)
        rows += 1
    # Register only files that actually furnished rows.
    used_doc_files = sorted({meta["doc_file"] for meta in doc_ids.values() if meta.get("doc_file")})
    for p in used_doc_files:
        _add_source(
            batch, _rel(data_root, p), kind="volvo_can_module_notes",
            title=f"Volvo CAN module notes ({p.name})", license_name=lic,
            records=1, notes="Decoded module bitfield notes.",
        )
    if any(fid in code_ids for fid in all_ids):
        _add_source(
            batch, _rel(data_root, header), kind="volvo_can_firmware_header",
            title="VolvoCan.h MCP2515 listen-only firmware header",
            license_name=lic, records=len(code_ids),
            notes="LGPL-2.1; CC BY 4.0 docs notes in doc/VolvoModules.",
        )
    return {"frames": rows, "firmware_ids": len(code_ids), "documented_ids": len(doc_ids)}


# ---------------------------------------------------------------------------
# 4. BMW refs (VehicleSeries.xml, opendiag JSON, idrive7 map, ccpage errors)
# ---------------------------------------------------------------------------
def _local(tag: str) -> str:
    return tag.rsplit("}", 1)[-1] if "}" in tag else tag


def _ingest_bmw_refs(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root / "bmw" / "refs"
    if not base.is_dir():
        return {}
    stats: dict[str, Any] = {}
    seen: Counter = Counter()

    # 4a. VehicleSeries.xml (GPL-3.0)
    xml_path = base / "ediabaslib" / "VehicleSeries.xml"
    if xml_path.is_file():
        rel = _rel(data_root, xml_path)
        lic = "GPL-3.0"
        root = ET.parse(xml_path).getroot()
        version = root.findtext("Version/Version")
        timestamp = root.findtext("TimeStamp")
        vs = root.find("VehicleSeriesDict")
        raw_el = 0
        unique: dict[tuple[str, str, str, str], dict[str, Any]] = {}
        vsi_count = 0
        keys: set[str] = set()
        if vs is not None:
            for item in vs.findall("item"):
                key = item.findtext("key/string") or ""
                keys.add(key)
                for vsi in item.findall("value/ArrayOfVSI/VSI"):
                    vsi_count += 1
                    sr = vsi.findtext("Sr") or key
                    variant = {
                        "BS": vsi.findtext("BS"),
                        "BT": vsi.findtext("BT"),
                        "BL": vsi.findtext("BL"),
                        "MS": vsi.findtext("MS"),
                        "RE": vsi.findtext("RE"),
                        "Dt": vsi.findtext("Dt"),
                        "DtC": vsi.findtext("DtC"),
                        "SA": vsi.findtext("SA"),
                    }
                    for el in vsi.findall("EL"):
                        raw_el += 1
                        da = (el.findtext("DA") or "").strip()
                        nm = (el.findtext("Nm") or "").strip()
                        gs = (el.findtext("GS") or "").strip()
                        tup = (sr, da, nm, gs)
                        entry = unique.setdefault(tup, {"variants": set(), "count": 0})
                        entry["count"] += 1
                        vkey = json_compact({k: v for k, v in variant.items() if v})
                        entry["variants"].add(vkey)
        rows = 0
        for (sr, da, nm, gs), info in sorted(unique.items()):
            da_int = _parse_int(da)
            ident = f"BMW:VSI:{sr}:{da}:{nm}:{gs or '-'}"
            variants = sorted(info["variants"])
            try:
                variant_objs = [json.loads(v) for v in variants]
            except Exception:
                variant_objs = variants
            row = {
                "kind": "bmw_vehicle_series_ecu",
                "identifier": _uniq(seen, ident),
                "name": nm[:240],
                "brand": "bmw",
                "scope": f"bmw_vehicle_series:v{version or 'unknown'}",
                "platform": sr,
                "part_number": None,
                "engine": None,
                "vehicle": sr,
                "tx_id": None,
                "rx_id": None,
                "protocol": f"EDIABAS diagnostic address 0x{da_int:02X}" if da_int is not None and da_int >= 0 else "EDIABAS diagnostic address",
                "keys": {
                    "series": sr,
                    "diag_address_dec": da,
                    "diag_address_hex": f"0x{da_int:02X}" if da_int is not None and da_int >= 0 else None,
                    "sgbd_groups": gs.split("|") if gs else [],
                },
                "extra": {
                    "format": "bmw_ediabas_vehicle_series_ecu",
                    "file": rel,
                    "version": version,
                    "timestamp": timestamp,
                    "raw_entries": info["count"],
                    "variants": variant_objs,
                    "license": lic,
                },
            }
            batch.add_row("ecus", row, source=rel, license=lic, confidence=CONF)
            rows += 1
        stats["vehicle_series"] = {
            "keys": len(keys),
            "vsi": vsi_count,
            "raw_el": raw_el,
            "unique_rows": rows,
        }
        _add_source(
            batch, rel, kind="bmw_ediabas_vehicle_series_xml",
            title="EDIABAS VehicleSeries.xml", license_name=lic,
            records=rows,
            notes=f"version={version}; {raw_el} raw ECU entries -> {rows} unique rows.",
        )

    # 4b. opendiag chassis JSON (facts restated, no explicit licence)
    chassis_path = base / "opendiag" / "bmw-chassis.json"
    if chassis_path.is_file():
        rel = _rel(data_root, chassis_path)
        try:
            data = json.loads(_read_text(chassis_path))
        except Exception:
            data = []
        n = 0
        for entry in data if isinstance(data, list) else []:
            if not isinstance(entry, dict):
                continue
            code = _upper(entry.get("code"))
            if not code:
                continue
            models = entry.get("models") if isinstance(entry.get("models"), list) else []
            engines = entry.get("engineFamilies") if isinstance(entry.get("engineFamilies"), list) else []
            row = {
                "kind": "bmw_opendiag_chassis",
                "identifier": _uniq(seen, f"BMW:CHASSIS:{code}"),
                "name": f"BMW {code}"[:240],
                "brand": "bmw",
                "scope": "bmw_opendiag",
                "platform": entry.get("family"),
                "part_number": None,
                "engine": ",".join(str(x) for x in engines) or None,
                "vehicle": ", ".join(str(x) for x in models) or None,
                "tx_id": None,
                "rx_id": None,
                "protocol": entry.get("transport"),
                "keys": {
                    "code": code,
                    "family": entry.get("family"),
                    "module_family": entry.get("moduleFamily"),
                    "years": entry.get("years"),
                },
                "extra": {
                    "format": "bmw_opendiag_chassis",
                    "file": rel,
                    "models": models,
                    "engine_families": engines,
                    "years": entry.get("years"),
                    "transport": entry.get("transport"),
                    "sources": entry.get("sources"),
                    "confidence": entry.get("confidence"),
                    "single_source": entry.get("single_source"),
                    "notes": entry.get("notes"),
                    "license": "unspecified",
                },
            }
            batch.add_row("ecus", row, source=rel, license="unspecified", confidence=CONF)
            n += 1
        stats["opendiag_chassis"] = n
        _add_source(
            batch, rel, kind="bmw_opendiag_chassis_json",
            title="opendiag BMW chassis catalog", license_name="unspecified",
            records=n, notes="Facts restated from cited public sources; no explicit file licence.",
        )

    # 4c. opendiag modules JSON (MIT per source entries)
    modules_path = base / "opendiag" / "bmw-modules.json"
    if modules_path.is_file():
        rel = _rel(data_root, modules_path)
        lic = "MIT"
        try:
            data = json.loads(_read_text(modules_path))
        except Exception:
            data = []
        n = 0
        for entry in data if isinstance(data, list) else []:
            if not isinstance(entry, dict):
                continue
            addr = _upper(entry.get("address"))
            short = _upper(entry.get("short"))
            fams = entry.get("families") if isinstance(entry.get("families"), list) else []
            fam = ",".join(str(x) for x in fams)
            if not addr or not short:
                continue
            row = {
                "kind": "bmw_opendiag_module",
                "identifier": _uniq(seen, f"BMW:MODULE:{addr}:{short}:{fam}"),
                "name": short[:240],
                "brand": "bmw",
                "scope": "bmw_opendiag",
                "platform": fam or None,
                "part_number": None,
                "engine": None,
                "vehicle": f"BMW families {fam}" if fam else "BMW",
                "tx_id": None,
                "rx_id": None,
                "protocol": f"BMW diagnostic address {addr}",
                "keys": {"address": addr, "short": short, "families": fams},
                "extra": {
                    "format": "bmw_opendiag_module",
                    "file": rel,
                    "function": entry.get("function"),
                    "safety": entry.get("safety"),
                    "confidence": entry.get("confidence"),
                    "single_source": entry.get("single_source"),
                    "sources": entry.get("sources"),
                    "notes": entry.get("notes"),
                    "license": lic,
                },
            }
            batch.add_row("ecus", row, source=rel, license=lic, confidence=CONF)
            n += 1
        stats["opendiag_modules"] = n
        _add_source(
            batch, rel, kind="bmw_opendiag_modules_json",
            title="opendiag BMW module diagnostic addresses", license_name=lic,
            records=n, notes="Per-entry sources are MIT (repository LICENSE).",
        )

    # 4d. idrive7 runtime ECU address map (MIT)
    kit_path = base / "idrive7_dpf_app" / "kit_runtime_ecus.js"
    if kit_path.is_file():
        rel = _rel(data_root, kit_path)
        lic = "MIT"
        text = _read_text(kit_path)
        n = 0
        for m in re.finditer(r"0x([0-9A-Fa-f]{1,2})\s*:\s*'([^']*)'", text):
            addr = int(m.group(1), 16)
            label = m.group(2).strip()
            row = {
                "kind": "bmw_idrive7_runtime_ecu",
                "identifier": _uniq(seen, f"0X{addr:02X}"),
                "name": label[:240],
                "brand": "bmw",
                "scope": "bmw_idrive7_dpf_app",
                "platform": "G20/F-series diagnostic addresses",
                "part_number": None,
                "engine": None,
                "vehicle": "BMW G20 330e / F-series",
                "tx_id": None,
                "rx_id": None,
                "protocol": f"BMW diagnostic address 0x{addr:02X}",
                "keys": {"address": f"0x{addr:02X}"},
                "extra": {
                    "format": "bmw_idrive7_runtime_ecu",
                    "file": rel,
                    "license": lic,
                },
            }
            batch.add_row("ecus", row, source=rel, license=lic, confidence=CONF)
            n += 1
        stats["idrive7_runtime_ecus"] = n
        if n:
            _add_source(
                batch, rel, kind="bmw_idrive7_runtime_ecu_js",
                title="iDrive7 DPF app runtime ECU address map",
                license_name=lic, records=n, notes="MIT; diagnostic address -> ECU name.",
            )

    # 4e. ccpage read_errors ECU -> SGBD mappings (GPL-3.0)
    cc_dir = base / "ediabaslib"
    cc_total = 0
    for path in sorted(cc_dir.glob("*_Errors.ccpage")):
        rel = _rel(data_root, path)
        lic = "GPL-3.0"
        try:
            root = ET.parse(path).getroot()
        except Exception:
            continue
        file_rows = 0
        for re_block in (e for e in root.iter() if _local(e.tag) == "read_errors"):
            series = re_block.attrib.get("vehicle_series") or path.stem.split("_")[0]
            functional = re_block.attrib.get("sgbd_functional")
            for ecu in (c for c in re_block if _local(c.tag) == "ecu"):
                raw_name = ecu.attrib.get("name") or ""
                clean_name = raw_name.replace("!ECU#", "").strip()
                sgbd = (ecu.attrib.get("sgbd") or "").strip()
                if not clean_name or not sgbd:
                    continue
                row = {
                    "kind": "bmw_ccpage_error_ecu",
                    "identifier": _uniq(seen, f"{series}:{clean_name}:{sgbd}"),
                    "name": clean_name[:240],
                    "brand": "bmw",
                    "scope": f"bmw_ccpage:{path.stem}",
                    "platform": series,
                    "part_number": None,
                    "engine": None,
                    "vehicle": series,
                    "tx_id": None,
                    "rx_id": None,
                    "protocol": "EDIABAS DeepOBD read_errors SGBD",
                    "keys": {"sgbd": sgbd, "ecu_raw": raw_name, "results": ecu.attrib.get("results")},
                    "extra": {
                        "format": "bmw_ccpage_error_ecu",
                        "file": rel,
                        "vehicle_series": series,
                        "sgbd": sgbd,
                        "sgbd_functional": functional,
                        "results": ecu.attrib.get("results"),
                        "license": lic,
                    },
                }
                batch.add_row("ecus", row, source=rel, license=lic, confidence=CONF)
                file_rows += 1
                cc_total += 1
        if file_rows:
            _add_source(
                batch, rel, kind="bmw_ediabas_ccpage",
                title=f"EDIABAS DeepOBD {path.name}", license_name=lic,
                records=file_rows, notes="read_errors ECU→SGBD mapping; samples not executed.",
            )
    stats["ccpage_error_ecus"] = cc_total
    return stats


# ---------------------------------------------------------------------------
# 5. Stellantis Esco EV OBD Scanner missed Volvo V70 2008 car JSON
# ---------------------------------------------------------------------------
def _ingest_esco_volvo(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    path = (
        data_root / "stellantis" / "esco-ev-obd-scanner" / "EscoEvObdScanner"
        / "cars" / "volvo-v70-2008.json"
    )
    if not path.is_file():
        return {}
    rel = _rel(data_root, path)
    lic = "CC-BY-4.0"
    try:
        data = json.loads(_read_text(path))
    except Exception:
        return {}
    if not isinstance(data, dict):
        return {}
    scope = "esco_ev_obd:volvo_v70_2008"
    platform_info = data.get("platform") if isinstance(data.get("platform"), dict) else {}
    platform_name = str(platform_info.get("name") or "Volvo V70 (2008, P3)")
    attr = data.get("attribution")
    seen: Counter = Counter()
    ecu_rows = 0
    did_rows = 0
    disc_rows = 0
    live_rows = 0

    def _no(txt: Any) -> str:
        if isinstance(txt, dict):
            return str(txt.get("en") or next((v for v in txt.values() if isinstance(v, str)), "") or "")
        return str(txt or "")

    for ecu in data.get("ecus") or []:
        if not isinstance(ecu, dict):
            continue
        eid = _upper(ecu.get("id"))
        if not eid:
            continue
        req = _upper(ecu.get("request")) or None
        resp = _upper(ecu.get("response")) or None
        ename = _no(ecu.get("name")) or eid
        erow = {
            "kind": "esco_ev_obd_ecu",
            "identifier": _uniq(seen, f"VOLVO_V70_2008:{eid}"),
            "name": ename[:240],
            "brand": "volvo",
            "scope": scope,
            "platform": "Volvo P3 (2008 V70)",
            "part_number": None,
            "engine": None,
            "vehicle": platform_name,
            "tx_id": req,
            "rx_id": resp,
            "protocol": f"ELM327 protocol {platform_info.get('elm_protocol')} / UDS over CAN",
            "keys": {"ecu_id": eid, "request": req, "response": resp, "identifying": platform_info.get("identifying")},
            "extra": {
                "format": "esco_ev_obd_ecu",
                "file": rel,
                "notes": ecu.get("notes"),
                "scanned": ecu.get("scanned"),
                "license": lic,
                "attribution": attr,
            },
        }
        batch.add_row("ecus", erow, source=rel, license=lic, confidence=CONF)
        ecu_rows += 1
        for did in ecu.get("dids") or []:
            if not isinstance(did, dict):
                continue
            code = _upper(did.get("did") or did.get("pid"))
            if not code:
                continue
            nm = _no(did.get("name")) or code
            drow = {
                "kind": "esco_ev_obd_did",
                "identifier": _uniq(seen, f"{eid}:{code}"),
                "name": nm[:240],
                "description": (str(did.get("notes") or "")[:600] or None),
                "brand": "volvo",
                "scope": scope,
                "header": req,
                "ecu": eid,
                "unit": did.get("unit"),
                "formula": did.get("expression") or did.get("encoding"),
                "min_value": did.get("min"),
                "max_value": did.get("max"),
                "extra": {
                    "format": "esco_ev_obd_did_json",
                    "file": rel,
                    "did": code,
                    "response": resp,
                    "bytes": did.get("bytes"),
                    "confidence": did.get("confidence"),
                    "changes": did.get("changes"),
                    "source": did.get("source"),
                    "license": lic,
                },
            }
            batch.add_row("dids_pids", drow, source=rel, license=lic, confidence=CONF)
            did_rows += 1
        for did in ecu.get("discovered") or []:
            if not isinstance(did, dict):
                continue
            code = _upper(did.get("did") or did.get("pid"))
            if not code:
                continue
            drow = {
                "kind": "esco_ev_obd_discovered_did",
                "identifier": _uniq(seen, f"{eid}:{code}"),
                "name": f"Discovered DID {code}"[:240],
                "description": f"Responded {did.get('kind') or 'unknown'} ({did.get('bytes')} bytes, confidence={did.get('confidence')})",
                "brand": "volvo",
                "scope": scope,
                "header": req,
                "ecu": eid,
                "unit": None,
                "formula": None,
                "min_value": None,
                "max_value": None,
                "extra": {
                    "format": "esco_ev_obd_discovered_did_json",
                    "file": rel,
                    "did": code,
                    "response": resp,
                    "kind": did.get("kind"),
                    "bytes": did.get("bytes"),
                    "confidence": did.get("confidence"),
                    "source": did.get("source"),
                    "samples": did.get("samples"),
                    "license": lic,
                },
            }
            batch.add_row("dids_pids", drow, source=rel, license=lic, confidence=CONF)
            disc_rows += 1
    for key, val in sorted((data.get("live") or {}).items()):
        if not isinstance(val, dict):
            continue
        did = _upper(val.get("did") or val.get("pid"))
        eid = _upper(val.get("ecu"))
        if not did:
            continue
        req_map = {str(e.get("id") or "").upper(): _upper(e.get("request")) for e in data.get("ecus") or [] if isinstance(e, dict)}
        lrow = {
            "kind": "esco_ev_obd_live_pid",
            "identifier": _uniq(seen, f"{eid or 'LIVE'}:{did}:{key}"),
            "name": str(key)[:240],
            "description": f"Live PID {key} on {eid or 'unknown ECU'}",
            "brand": "volvo",
            "scope": scope,
            "header": req_map.get(eid) or None,
            "ecu": eid or None,
            "unit": None,
            "formula": val.get("expression") or val.get("formula"),
            "min_value": val.get("min"),
            "max_value": val.get("max"),
            "extra": {
                "format": "esco_ev_obd_live_json",
                "file": rel,
                "did": did,
                "poll": val.get("poll"),
                "live_key": key,
                "license": lic,
            },
        }
        batch.add_row("dids_pids", lrow, source=rel, license=lic, confidence=CONF)
        live_rows += 1
    _add_source(
        batch, rel, kind="esco_ev_obd_car_json",
        title="Esco EV OBD Scanner Volvo V70 2008 car file",
        license_name=lic, records=ecu_rows + did_rows + disc_rows + live_rows,
        notes="CC BY 4.0 (cars/LICENSE.md); other 3 car JSONs already indexed elsewhere.",
    )
    return {
        "ecus": ecu_rows,
        "dids": did_rows,
        "discovered": disc_rows,
        "live": live_rows,
    }


# ---------------------------------------------------------------------------
# 6. BimmerJson full DME telegram outputs
# ---------------------------------------------------------------------------
def _norm_num(value: Any) -> str | None:
    s = str(value or "").strip()
    if not s:
        return None
    return s.replace(",", ".")


def _ingest_bimmer_json(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root / "bmw" / "bimmer-json" / "assets" / "example"
    if not base.is_dir():
        return {}
    lic = "unspecified"
    scope_prefix = "bmw_bimmer_json"
    total_params = 0
    total_requests = 0
    files = 0
    seen: Counter = Counter()
    for path in sorted(base.glob("*_output_full.json")):
        rel = _rel(data_root, path)
        stem = path.name.replace("_output_full.json", "")
        try:
            data = json.loads(_read_text(path))
        except Exception:
            continue
        if not isinstance(data, dict):
            continue
        files += 1
        file_params = 0
        request_keys = [k for k in data if isinstance(data[k], list)]
        total_requests += len(request_keys)
        for req_idx, key in enumerate(request_keys):
            compact = re.sub(r"[,\s]+", "", key.upper().replace("0X", ""))
            compact = compact or "0"
            for p_idx, p in enumerate(data[key]):
                if not isinstance(p, dict):
                    continue
                pname = str(p.get("NAME") or "").strip()
                if not pname:
                    continue
                fa = _norm_num(p.get("FACT_A"))
                fb = _norm_num(p.get("FACT_B"))
                formula = f"raw*{fa}+{fb}" if fa is not None and fb is not None else None
                meas = str(p.get("MEAS") or "").strip() or None
                job = str(p.get("JOBNAME") or "").strip() or None
                row = {
                    "kind": "bmw_bimmerjson_param",
                    "identifier": _uniq(seen, f"{stem}:{compact}:{pname}:{req_idx}:{p_idx}"),
                    "name": pname[:240],
                    "description": job,
                    "brand": "bmw",
                    "scope": f"{scope_prefix}:{stem}",
                    "header": compact,
                    "ecu": stem,
                    "unit": meas,
                    "formula": formula,
                    "min_value": str(p.get("min") or "") or None,
                    "max_value": str(p.get("max") or "") or None,
                    "extra": {
                        "format": "bmw_bimmerjson_parameter",
                        "file": rel,
                        "model": stem,
                        "telegram": key,
                        "telegram_hex": compact,
                        "request_index": req_idx,
                        "param_index": p_idx,
                        "parameter": p,
                        "license": lic,
                    },
                }
                batch.add_row("dids_pids", row, source=rel, license=lic, confidence=CONF)
                file_params += 1
                total_params += 1
        _add_source(
            batch, rel, kind="bimmer_json_full_output",
            title=f"BimmerJson full DME output ({stem})", license_name=lic,
            records=file_params,
            notes=f"{len(request_keys)} telegram requests, {file_params} parameters.",
        )
    return {"files": files, "requests": total_requests, "parameters": total_params}


# ---------------------------------------------------------------------------
# 7. EcuBus-Pro unindexed DBC files (Apache-2.0)
# ---------------------------------------------------------------------------
_DBC_BO_RE = re.compile(r"^\s*BO_\s+(\d+)\s+(\S+?)\s*:\s*(\d+)\s+(\S+)")
_DBC_SG_RE = re.compile(
    r'^\s*SG_\s+(\S+)\s*(.*?)\s*:\s*(\d+)\|(\d+)@([01])([+-])\s*'
    r'\(\s*([^,]*?)\s*,\s*([^)]*?)\s*\)\s*'
    r'\[\s*([^|]*?)\s*\|\s*([^\]]*?)\s*\]\s*"([^"]*)"\s*(.*)$'
)
_DBC_CYCLE_RE = re.compile(r'^\s*BA_\s+"GenMsgCycleTime"\s+BO_\s+(\d+)\s+(\d+)\s*;')


def _parse_dbc(text: str) -> list[dict[str, Any]]:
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
            ext = bool(raw_id & 0x80000000)
            can_id = raw_id & 0x1FFFFFFF if ext else raw_id & 0x7FF
            current = {
                "raw_id": raw_id,
                "extended": ext,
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
                r.strip() for r in (g.group(12) or "").split(",")
                if r.strip() and r.strip() != "Vector__XXX"
            ]
            sig = {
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


def _ingest_ecubus_dbcs(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root / "test_tools" / "uds_emulators" / "EcuBus-Pro" / "test" / "dbc"
    if not base.is_dir():
        return {}
    lic = "Apache-2.0"
    specs = (
        ("can1-hyundai-kia-uds-v2.4.dbc", "hyundai", "Hyundai/Kia UDS CAN DBC"),
        ("can1-vw-skoda-audi-uds-v2.5.dbc", "volkswagen", "VW/Skoda/Audi UDS CAN DBC"),
        ("SCU.dbc", "generic", "SCU PTEXTCAN DBC"),
    )
    total_msgs = 0
    total_sigs = 0
    seen: Counter = Counter()
    for fname, brand, title in specs:
        path = base / fname
        if not path.is_file():
            continue
        rel = _rel(data_root, path)
        msgs = _parse_dbc(_read_text(path))
        file_rows = 0
        for m in msgs:
            sigs = m["signals"]
            sig_names = ", ".join(s["name"] for s in sigs[:8])
            content = f"{m['name']} ({m['sender']}) signals={len(sigs)}"
            if sig_names:
                content += ": " + sig_names + (" ..." if len(sigs) > 8 else "")
            row = {
                "kind": "dbc_message",
                "identifier": _uniq(seen, f"0X{m['can_id']:X}"),
                "name": m["name"][:240],
                "bus": "CAN",
                "dlc": str(m["dlc"]),
                "period_ms": str(m["period_ms"]) if m.get("period_ms") is not None else None,
                "content": content[:900],
                "fields_json": {
                    "sender": m["sender"],
                    "extended": m["extended"],
                    "signals": sigs,
                },
                "brand": brand,
                "vehicle": path.stem,
                "scope": f"ecubus_dbc:{path.stem}",
                "extra": {
                    "format": "dbc",
                    "file": rel,
                    "raw_id": m["raw_id"],
                    "license": lic,
                    "dataset": "test_tools/uds_emulators",
                },
            }
            batch.add_row("can_messages", row, source=rel, license=lic, confidence=CONF)
            file_rows += 1
            total_sigs += len(sigs)
        total_msgs += file_rows
        _add_source(
            batch, rel, kind="ecubus_dbc",
            title=title, license_name=lic, records=file_rows,
            notes="EcuBus-Pro test DBC (Apache-2.0); parsed read-only.",
        )
    return {"messages": total_msgs, "signals": total_sigs}


# ---------------------------------------------------------------------------
# 8. VW e-Up OBD/CAN CarScanner Mode 22 PIDs
# ---------------------------------------------------------------------------
def _ingest_vw_eup(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root / "vag" / "vw-eup-obd-can-logs"
    if not base.is_dir():
        return {}
    lic = "unspecified"
    total = 0
    headers: Counter = Counter()
    seen: Counter = Counter()
    for fname in ("carscanner.csv", "carscanner_7E5.csv"):
        path = base / fname
        if not path.is_file():
            continue
        rel = _rel(data_root, path)
        text = _read_text(path)
        reader = csv.DictReader(io.StringIO(text), delimiter=";")
        file_rows = 0
        for idx, row in enumerate(reader, start=2):
            mode_pid = _upper(row.get("ModeAndPID"))
            name = str(row.get("Name") or "").strip()
            if not mode_pid or not name:
                continue
            hdr = _upper(row.get("Header"))
            mode = mode_pid[:2] if len(mode_pid) >= 6 else ""
            did = mode_pid[2:] if len(mode_pid) > 2 else ""
            textrow = {
                "kind": "vag_eup_mode22_pid",
                "identifier": _uniq(seen, f"{hdr}:{mode_pid}"),
                "name": name[:240],
                "description": str(row.get("ShortName") or name)[:600],
                "brand": "volkswagen",
                "scope": "vag_eup_obd_can_logs",
                "header": hdr or None,
                "ecu": hdr or None,
                "unit": str(row.get("Units") or "").strip() or None,
                "formula": str(row.get("Equation") or "").strip() or None,
                "min_value": str(row.get("Min Value") or "").strip() or None,
                "max_value": str(row.get("Max Value") or "").strip() or None,
                "extra": {
                    "format": "carscanner_mode22_csv",
                    "file": rel,
                    "line": idx,
                    "mode_and_pid": mode_pid,
                    "service": f"0x{mode}" if mode else None,
                    "did": f"0x{did}" if did else None,
                    "short_name": str(row.get("ShortName") or "").strip() or None,
                    "license": lic,
                },
            }
            batch.add_row("dids_pids", textrow, source=rel, license=lic, confidence=CONF)
            file_rows += 1
            headers[hdr] += 1
            total += 1
        _add_source(
            batch, rel, kind="vw_eup_carscanner_csv",
            title=f"VW e-Up CarScanner PIDs ({fname})", license_name=lic,
            records=file_rows,
            notes="Mode 22 UDS identifiers with CarScanner scaling equations.",
        )
    return {"pids": total, "by_header": dict(headers)}


# ---------------------------------------------------------------------------
# 9. BMW node-bmw-ref CSV tables
# ---------------------------------------------------------------------------
def _ingest_node_bmw_ref(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root / "bmw" / "node-bmw-ref"
    if not base.is_dir():
        return {}
    lic = "unspecified"
    stats: dict[str, Any] = {}
    seen: Counter = Counter()

    # 9a. e90-tool32-ids.csv (407 rows)
    tool_path = base / "canbus" / "e90-tool32-ids.csv"
    if tool_path.is_file():
        rel = _rel(data_root, tool_path)
        reader = csv.DictReader(io.StringIO(_read_text(tool_path)))
        n = 0
        for idx, row in enumerate(reader, start=2):
            arbid = _upper(row.get("ARBID"))
            diag = _upper(row.get("Diag ID"))
            module = _upper(row.get("Module"))
            length = _upper(row.get("Length"))
            if not arbid or not module:
                continue
            de = str(row.get("Description (German)") or "").strip()
            en = str(row.get("Description (translated)") or "").strip()
            row_out = {
                "kind": "bmw_node_e90_tool32_id",
                "identifier": _uniq(seen, f"E90:{arbid}:{diag}:{module}:{length}"),
                "name": (en or de or f"{module} {arbid}")[:240],
                "bus": "CAN (E90 K-CAN / Tool32)",
                "dlc": None,
                "period_ms": None,
                "content": f"{module} {arbid} Diag {diag} len {length}: {de} / {en}"[:900],
                "fields_json": {
                    "arbid": arbid,
                    "diag_id": diag,
                    "module": module,
                    "length": length,
                    "description_de": de,
                    "description_en": en,
                },
                "brand": "bmw",
                "vehicle": "BMW E90",
                "scope": "bmw_node_ref:e90-tool32-ids",
                "extra": {
                    "format": "bmw_e90_tool32_csv",
                    "file": rel,
                    "line": idx,
                    "license": lic,
                },
            }
            batch.add_row("can_messages", row_out, source=rel, license=lic, confidence=CONF)
            n += 1
        stats["e90_tool32_ids"] = n
        _add_row_dummy = None
        _add_source(
            batch, rel, kind="bmw_e90_tool32_ids_csv",
            title="BMW E90 Tool32 CAN ARBID table", license_name=lic,
            records=n, notes="407 rows of ARBID/Diag ID/Module/Length/DE+EN descriptions.",
        )

    # 9b. module-diag-ids.csv (67 rows)
    mod_path = base / "canbus" / "module-diag-ids.csv"
    if mod_path.is_file():
        rel = _rel(data_root, mod_path)
        reader = csv.DictReader(io.StringIO(_read_text(mod_path)))
        n = 0
        for row in reader:
            module = _upper(row.get("Module"))
            diag = _upper(row.get("Diag ID"))
            if not module or not diag:
                continue
            out = {
                "kind": "bmw_node_module_diag_id",
                "identifier": _uniq(seen, f"BMW:MODULE:{module}:{diag}"),
                "name": module[:240],
                "brand": "bmw",
                "scope": "bmw_node_ref:module-diag-ids",
                "platform": "BMW E-series",
                "part_number": None,
                "engine": None,
                "vehicle": "BMW E-series",
                "tx_id": None,
                "rx_id": None,
                "protocol": f"BMW module diagnostic ID {diag}",
                "keys": {"module": module, "diag_id": diag},
                "extra": {
                    "format": "bmw_module_diag_ids_csv",
                    "file": rel,
                    "license": lic,
                },
            }
            batch.add_row("ecus", out, source=rel, license=lic, confidence=CONF)
            n += 1
        stats["module_diag_ids"] = n
        _add_source(
            batch, rel, kind="bmw_module_diag_ids_csv",
            title="BMW module diagnostic IDs", license_name=lic,
            records=n, notes="67 module -> diagnostic ID rows.",
        )

    # 9c. fmt-bus-lib-clean.csv (2,871 data rows)
    ibus_path = base / "ibus" / "fmt-bus-lib-clean.csv"
    if ibus_path.is_file():
        rel = _rel(data_root, ibus_path)
        n = 0
        for idx, line in enumerate(_read_text(ibus_path).splitlines(), start=1):
            s = line.strip()
            if not s or s.startswith("//") or s.startswith("#"):
                continue
            try:
                cols = next(csv.reader([line]))
            except Exception:
                continue
            if len(cols) < 4:
                continue
            src_bytes, dest, payload, desc = (str(c).strip() for c in cols[:4])
            if not src_bytes and not dest:
                continue
            out = {
                "kind": "bmw_ibus_message",
                "identifier": _uniq(seen, f"IBUS:{src_bytes}:{dest}:{payload}"),
                "name": (desc or f"{src_bytes}->{dest}")[:240],
                "bus": "BMW I-Bus",
                "dlc": None,
                "period_ms": None,
                "content": f"{src_bytes} -> {dest} [{payload}]: {desc}"[:900],
                "fields_json": {
                    "source_bytes": src_bytes,
                    "destination": dest,
                    "payload": payload,
                    "description": desc,
                },
                "brand": "bmw",
                "vehicle": "BMW E-series I-Bus",
                "scope": "bmw_node_ref:fmt-bus-lib-clean",
                "extra": {
                    "format": "bmw_ibus_fmt_bus_lib_clean_csv",
                    "file": rel,
                    "line": idx,
                    "license": lic,
                },
            }
            batch.add_row("can_messages", out, source=rel, license=lic, confidence=CONF)
            n += 1
        stats["ibus_messages"] = n
        _add_source(
            batch, rel, kind="bmw_ibus_messages_csv",
            title="BMW I-Bus formatted message library", license_name=lic,
            records=n, notes="2,871 data rows (header comment + blank excluded).",
        )
    return stats


# ---------------------------------------------------------------------------
# Public contract
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    start = time.perf_counter()
    root = resolve_data_root(data_root) if data_root is not None else Path(__file__).resolve().parents[2] / "data"
    root = root.resolve()
    batch = NormalizedBatch(MODULE)
    stats: dict[str, Any] = {"data_root": str(root)}
    timings: dict[str, float] = {}

    for key, fn in (
        ("x290_body_can", _ingest_x290),
        ("volvo_ddd", _ingest_volvo_ddd),
        ("volvo_can", _ingest_volvo_can),
        ("bmw_refs", _ingest_bmw_refs),
        ("esco_ev_obd_volvo", _ingest_esco_volvo),
        ("bimmer_json", _ingest_bimmer_json),
        ("ecubus_dbcs", _ingest_ecubus_dbcs),
        ("vw_eup", _ingest_vw_eup),
        ("node_bmw_ref", _ingest_node_bmw_ref),
    ):
        t = time.perf_counter()
        try:
            stats[key] = fn(batch, root)
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(f"data/wp21/{key}", f"{type(exc).__name__}: {exc}")
            stats[key] = {"error": f"{type(exc).__name__}: {exc}"}
        timings[key] = round(time.perf_counter() - t, 3)

    stats["timing_s"] = timings
    stats["elapsed_s"] = round(time.perf_counter() - start, 3)
    stats["counts"] = batch.counts()
    batch.stats = stats
    return batch


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    counts = batch.counts()
    assert counts.get("can_messages", 0) >= 3000, f"can_messages {counts.get('can_messages')}"
    assert counts.get("ecus", 0) >= 12600, f"ecus {counts.get('ecus')}"
    assert counts.get("dids_pids", 0) >= 600, f"dids_pids {counts.get('dids_pids')}"
    by_kind: Counter = Counter()
    for table, rows in batch.rows.items():
        for row in rows:
            assert row.get("vehicle_verified") == 0
            assert row.get("source") and row["source"].startswith("data/")
            assert row.get("license")
            assert row.get("confidence") == CONF
            if table == "dids_pids":
                by_kind[row["kind"]] += 1
                assert row.get("name") or row.get("description"), f"blank dids row {row}"
            elif table == "ecus":
                by_kind[row["kind"]] += 1
                assert row.get("name"), f"blank ecus row {row}"
            elif table == "can_messages":
                by_kind[row["kind"]] += 1
                assert row.get("identifier") == row["identifier"].upper().strip()
    expected = {
        "x290_body_can_frame": 36,
        "x290_obd_mode01_pid": 32,
        "volvo_ddd_module": 7,
        "volvo_ddd_sensor_did": 41,
        "volvo_can_frame": 7,
        "bmw_vehicle_series_ecu": 12485,
        "bmw_opendiag_chassis": 124,
        "bmw_opendiag_module": 50,
        "bmw_idrive7_runtime_ecu": 38,
        "bmw_ccpage_error_ecu": 65,
        "esco_ev_obd_ecu": 4,
        "esco_ev_obd_did": 65,
        "esco_ev_obd_discovered_did": 22,
        "esco_ev_obd_live_pid": 6,
        "bmw_bimmerjson_param": 432,
        "dbc_message": 35,
        "vag_eup_mode22_pid": 51,
        "bmw_node_e90_tool32_id": 407,
        "bmw_node_module_diag_id": 67,
        "bmw_ibus_message": 2871,
    }
    for kind, want in expected.items():
        assert by_kind[kind] == want, f"{kind}: got {by_kind[kind]} want {want}"
    # Provenance sanity on representative rows.
    x290 = [r for r in batch.rows["can_messages"] if r["kind"] == "x290_body_can_frame"]
    assert any(r["identifier"] == "0X02214000" for r in x290)
    assert any(
        r["kind"] == "bmw_opendiag_module" and r["name"] == "ZGW"
        for r in batch.rows["ecus"]
    )
    print(
        "wp21_ext_mined.selftest details:",
        json_compact({k: by_kind[k] for k in sorted(expected)}),
        "sources=", len(batch.sources),
    )


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    if "--selftest" in args:
        try:
            return selftest_cli(ingest, MODULE, _selftest_checks)
        except AssertionError as exc:
            print(f"{MODULE}.selftest FAILED: {exc}", file=sys.stderr)
            return 1
        except Exception as exc:  # noqa: BLE001
            print(f"{MODULE}.selftest ERROR: {type(exc).__name__}: {exc}", file=sys.stderr)
            return 1
    root = None
    for i, a in enumerate(args):
        if a == "--data-root" and i + 1 < len(args):
            root = Path(args[i + 1])
    batch = ingest(root)
    if "--json" in args:
        print(json.dumps(batch.to_dict(), ensure_ascii=False))
    else:
        print(batch.summary())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
