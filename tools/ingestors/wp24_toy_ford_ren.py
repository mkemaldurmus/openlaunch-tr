#!/usr/bin/env python3
"""WP24-B ingestor: Toyota/Lexus, Ford, Mazda, Renault/Dacia and Nissan
deep-hunt corpora.

Reads only local, gitignored files under ``data/{toyota,ford,renault,nissan}/
wp24_deep_hunt`` and emits a :class:`NormalizedBatch`.  Every row preserves
``source``, ``license``, ``confidence`` and ``vehicle_verified=0``.
All Excel/KCD/XML parsing uses only the Python standard library
(``zipfile``, ``xml.etree.ElementTree``, ``csv``, ``json``, ``re``).

Highlights
----------
* 12 Ford FORScan As-Built ``.xlsx`` workbooks (2,512 unique 7xx-xx-xx
  addresses; 933 net-new vs WP22).
* OBDb v3 signalsets for Toyota bZ4X (98 cmds / 159 signals) and Ford
  EcoSport (203 cmds / 217 signals).
* Ford DTC CSV (704 codes) + Ford master DTC PDF / PID reference docs.
* WiCAN vehicle profiles (20 profiles / 140 PIDs / 353 params) plus
  2021 Ford Transit (30 PIDs).
* 9 Mazda3 ``.kcd`` XML databases (223 messages / 1,637 active signals;
  1,653 raw ``<Signal`` tokens including 16 commented-out signals).
* Mazda3 2nd-gen HS/MS-CAN ``.xlsx`` workbooks (53 rows).
* Renault K9K 832/836 Torque CSV (255 PIDs) + SID305 DDT2000 XML
  (1,166 Data / 819 Request) + Dacia Lodgy K9K CSV (26 PIDs).
* Infiniti G37 DBC (22 msgs / 152 signals), Nissan 11-sheet CAN workbook,
  Lexus RX350 CAN markdown (30 CAN IDs), OVMS Toyota EV reference,
  Qashqai Mode-01 enum (18 PIDs).

Usage::

    python3 -B tools/ingestors/wp24_toy_ford_ren.py --selftest
    python3 -B tools/ingestors/wp24_toy_ford_ren.py --json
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

MODULE = "wp24_toy_ford_ren"
CONF = "imported_unverified"

LIC_MIT = "MIT"
LIC_GITHUB = "unlicensed-public-github"
LIC_SHEETS = "unlicensed-public-sheet"
LIC_OBDB = "CC-BY-SA-4.0"
LIC_WICAN = "GPL-3.0"
LIC_OVMS = "GPL-3.0"

FORD_KIND = "ford_asbuilt_address"
FORD_PLATFORM = "forscan_asbuilt"
FORD_SCOPE = "wp22_forscan"
FORD_ADDR_RE = re.compile(r"\b[67][0-9A-Fa-f]{2}-[0-9A-Fa-f]{2}-[0-9A-Fa-f]{2}\b")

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
    "psi": "psi",
    "seconds": "s",
    "kilometers": "km",
    "kilowattHours": "kWh",
    "hertz": "Hz",
    "degrees": "°",
    "ratio": "ratio",
    "scalar": "scalar",
    "unknown": "unknown",
}


# ---------------------------------------------------------------------------
# Generic helpers
# ---------------------------------------------------------------------------
def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def _rel(data_root: Path, path: Path) -> str:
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


def _squash(value: Any) -> str:
    return " ".join(str(value or "").split())


def _local_tag(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def _fmt_formula(fmt: dict[str, Any]) -> str:
    parts: list[str] = []
    for key in ("len", "sign", "mul", "div", "add", "min", "max", "bix", "blsb", "unit"):
        if key in fmt:
            parts.append(f"{key}={fmt[key]}")
    if "map" in fmt:
        parts.append(f"map[{len(fmt.get('map') or {})}]")
    return "; ".join(parts) or "raw"


def _human_unit(token: Any) -> str | None:
    if token is None:
        return None
    s = str(token)
    return UNIT_MAP.get(s, s)


# ---------------------------------------------------------------------------
# XLSX helpers (stdlib zipfile + xml.etree)
# ---------------------------------------------------------------------------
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


def _xlsx_sheets(zf: zipfile.ZipFile, names: set[str]) -> list[tuple[str, str]]:
    worksheet_files = sorted(
        (n for n in names if re.fullmatch(r"xl/worksheets/sheet\d+\.xml", n)),
        key=lambda n: int(re.search(r"(\d+)", n.rsplit("/", 1)[-1]).group(1)),
    )
    rel_map: dict[str, str] = {}
    rels_key = "xl/_rels/workbook.xml.rels"
    if rels_key in names:
        try:
            rels_root = ET.fromstring(zf.read(rels_key))
            for rel in rels_root.iter():
                if _local_tag(rel.tag) != "Relationship":
                    continue
                rid = rel.get("Id")
                target = (rel.get("Target") or "").strip().replace("\\", "/")
                if not rid or not target:
                    continue
                if target.startswith("/"):
                    path = posixpath.normpath(target.lstrip("/"))
                elif target.startswith("xl/"):
                    path = posixpath.normpath(target)
                else:
                    path = posixpath.normpath(posixpath.join("xl", target))
                rel_map[rid] = path
        except ET.ParseError:
            rel_map = {}
    sheet_defs: list[tuple[str, str | None]] = []
    if "xl/workbook.xml" in names:
        try:
            wb_root = ET.fromstring(zf.read("xl/workbook.xml"))
            index = 0
            for el in wb_root.iter():
                if _local_tag(el.tag) != "sheet":
                    continue
                index += 1
                name = (el.get("name") or f"Sheet{index}").strip() or f"Sheet{index}"
                rid = None
                for attr_name, attr_val in el.attrib.items():
                    if _local_tag(attr_name) == "id":
                        rid = attr_val
                        break
                sheet_defs.append((name, rid))
        except ET.ParseError:
            sheet_defs = []
    sheets: list[tuple[str, str]] = []
    used: set[str] = set()
    for index, (name, rid) in enumerate(sheet_defs):
        path = rel_map.get(rid) if rid else None
        if (not path or path not in names) and index < len(worksheet_files):
            candidate = worksheet_files[index]
            if candidate not in used:
                path = candidate
        if path and path in names and path not in used:
            sheets.append((name, path))
            used.add(path)
    if not sheets and worksheet_files:
        for index, path in enumerate(worksheet_files, 1):
            name = sheet_defs[index - 1][0] if index - 1 < len(sheet_defs) else f"Sheet{index}"
            sheets.append((name, path))
    return sheets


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


def _read_xlsx_rows(path: Path) -> list[tuple[str, list[list[str]]]]:
    """Read every sheet into ``[(sheet_name, [[cell, ...], ...]), ...]``."""
    out: list[tuple[str, list[list[str]]]] = []
    with zipfile.ZipFile(path) as zf:
        names = set(zf.namelist())
        shared = _xlsx_shared_strings(zf, names)
        for sheet_name, sheet_path in _xlsx_sheets(zf, names):
            rows: list[list[str]] = []
            with zf.open(sheet_path) as fh:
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
            out.append((sheet_name, rows))
    return out


# ---------------------------------------------------------------------------
# 1. Ford FORScan As-Built workbooks (12 xlsx / 2,512 unique addresses)
# ---------------------------------------------------------------------------
def _read_forscan_workbook(path: Path) -> tuple[dict[str, dict[str, Any]], list[str]]:
    addresses: dict[str, dict[str, Any]] = {}
    with zipfile.ZipFile(path) as zf:
        names = set(zf.namelist())
        shared = _xlsx_shared_strings(zf, names)
        sheets = _xlsx_sheets(zf, names)
        sheet_names = [name for name, _ in sheets]
        for sheet_name, sheet_path in sheets:
            with zf.open(sheet_path) as fh:
                for _event, elem in ET.iterparse(fh, events=("end",)):
                    if _local_tag(elem.tag) != "row":
                        continue
                    row_values: list[str] = []
                    for cell in elem:
                        if _local_tag(cell.tag) != "c":
                            continue
                        text = _xlsx_cell_text(cell, shared)
                        if text:
                            row_values.append(text)
                    if row_values:
                        row_text = _squash(" | ".join(row_values))
                        for text in row_values:
                            if not FORD_ADDR_RE.search(text):
                                continue
                            for match in FORD_ADDR_RE.finditer(text):
                                addr = match.group(0).upper()
                                info = addresses.get(addr)
                                if info is None:
                                    info = {
                                        "occurrences": 0,
                                        "sheets": Counter(),
                                        "first": None,
                                    }
                                    addresses[addr] = info
                                info["occurrences"] += 1
                                info["sheets"][sheet_name] += 1
                                if info["first"] is None:
                                    info["first"] = {
                                        "sheet": sheet_name,
                                        "context": row_text[:320],
                                        "cell": _squash(text)[:160],
                                    }
                    elem.clear()
    return addresses, sheet_names


def _ingest_forscan(batch: NormalizedBatch, root: Path) -> None:
    base = root / "ford" / "wp24_deep_hunt" / "forscan_spreadsheets"
    if not base.is_dir():
        batch.add_quarantine(_rel(root, base), "missing Ford WP24 FORScan directory")
        return
    aggregated: dict[str, dict[str, Any]] = {}
    workbook_count = 0
    for path in sorted(base.glob("*.xlsx")):
        rel = _rel(root, path)
        try:
            per_addr, sheet_names = _read_forscan_workbook(path)
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"xlsx parse failed: {type(exc).__name__}: {exc}")
            continue
        workbook_count += 1
        _register(
            batch,
            rel,
            kind="forscan_xlsx_workbook",
            title=f"WP24 FORScan As-Built workbook {path.name}",
            license=LIC_SHEETS,
            records=len(per_addr),
            notes=f"{len(per_addr)} unique 7xx-xx-xx addresses / {len(sheet_names)} sheets",
        )
        for addr, info in per_addr.items():
            agg = aggregated.get(addr)
            if agg is None:
                agg = {
                    "workbooks": [],
                    "occurrences": 0,
                    "sheets": Counter(),
                    "first": None,
                    "primary_rel": rel,
                    "primary_name": path.name,
                }
                aggregated[addr] = agg
            if path.name not in agg["workbooks"]:
                agg["workbooks"].append(path.name)
            agg["occurrences"] += info["occurrences"]
            for sheet_name, cnt in info["sheets"].items():
                agg["sheets"][f"{path.name}::{sheet_name}"] += cnt
            if agg["first"] is None and info["first"]:
                agg["first"] = dict(info["first"], workbook=path.name)

    for addr in sorted(aggregated):
        agg = aggregated[addr]
        first = agg["first"] or {}
        context = str(first.get("context") or "")
        feature = context[:240].strip() or f"Ford As-Built {addr}"
        sheets_list = sorted(agg["sheets"])
        sheet_counts = {k: agg["sheets"][k] for k in sheets_list[:30]}
        workbooks = list(agg["workbooks"])
        values_json = {
            "format": "forscan_xlsx_asbuilt",
            "addr": addr,
            "workbooks": workbooks,
            "primary_workbook": agg["primary_name"],
            "occurrences": agg["occurrences"],
            "sheets": sheets_list[:30],
            "sheet_counts": sheet_counts,
            "sheet_count": len(sheets_list),
            "sample_context": context[:320] if context else None,
        }
        extra = {k: v for k, v in values_json.items() if k != "sheet_counts"}
        row = {
            "kind": FORD_KIND,
            "identifier": addr,
            "brand": "ford",
            "platform": FORD_PLATFORM,
            "scope": FORD_SCOPE,
            "byte_index": None,
            "bit_mask": None,
            "feature": feature,
            "values_json": values_json,
            "notes": (
                f"Ford As-Built {addr}: {agg['occurrences']} occurrence(s) in "
                f"{len(workbooks)} workbook(s), {len(sheets_list)} sheet key(s); "
                f"primary source {agg['primary_name']}"
            ),
            "extra": extra,
        }
        _add(
            batch,
            "proxi_coding",
            row,
            source=agg["primary_rel"],
            license=LIC_SHEETS,
        )

    batch.stats["forscan"] = {
        "workbooks": workbook_count,
        "unique_addresses": len(aggregated),
    }


# ---------------------------------------------------------------------------
# 2. OBDb v3 signalsets (Toyota bZ4X + Ford EcoSport)
# ---------------------------------------------------------------------------
def _ingest_obdb(
    batch: NormalizedBatch,
    root: Path,
    *,
    brand: str,
    model: str,
    rel_path: str,
    scope: str,
) -> None:
    path = root / rel_path
    if not path.is_file():
        batch.add_quarantine(f"data/{rel_path}", "missing OBDb signalset")
        return
    rel = _rel(root, path)
    data = json.loads(_read_text(path))
    commands = data.get("commands") if isinstance(data, dict) else None
    if not isinstance(commands, list):
        commands = []
    seen_cmd: Counter[str] = Counter()
    seen_sig: Counter[str] = Counter()
    cmd_rows = 0
    sig_rows = 0
    for idx, command in enumerate(commands):
        if not isinstance(command, dict):
            continue
        cmd_obj = command.get("cmd") if isinstance(command.get("cmd"), dict) else {}
        mode = str(next(iter(cmd_obj.keys()), "22")).strip()
        payload = str(next(iter(cmd_obj.values()), "") or "").strip()
        base_ident = f"{mode}{payload}".upper()
        seen_cmd[base_ident] += 1
        cmd_ident = base_ident
        if seen_cmd[base_ident] > 1:
            cmd_ident = f"{base_ident}_{seen_cmd[base_ident]}"
            while seen_cmd[cmd_ident]:
                cmd_ident += "_"
            seen_cmd[cmd_ident] += 1
        hdr = str(command.get("hdr") or "").strip().upper() or None
        rax = str(command.get("rax") or "").strip().upper() or None
        signals = command.get("signals") if isinstance(command.get("signals"), list) else []
        sig_names = [str(s.get("name") or s.get("id") or "") for s in signals if isinstance(s, dict)]
        cmd_extra = {
            "format": "obdb_v3_command",
            "model": model,
            "scope": scope,
            "command": dict(command),
            "freq_hz": command.get("freq"),
            "command_index": idx,
        }
        cmd_row = {
            "kind": "wp24_obdb_v3_command",
            "identifier": cmd_ident,
            "name": f"{model} OBDb {mode}{payload}"[:200],
            "description": "; ".join(n for n in sig_names if n)[:1000] or f"OBDb command {mode}{payload}",
            "brand": brand,
            "scope": scope,
            "header": hdr,
            "ecu": rax,
            "formula": f"{mode}:{payload}",
            "extra": cmd_extra,
        }
        _add(batch, "dids_pids", cmd_row, source=rel, license=LIC_OBDB)
        cmd_rows += 1

        for sidx, signal in enumerate(signals):
            if not isinstance(signal, dict):
                continue
            sid = str(signal.get("id") or f"SIG{sidx}").strip()
            sig_ident_base = f"{base_ident}:{sid}".upper()
            seen_sig[sig_ident_base] += 1
            sig_ident = sig_ident_base
            if seen_sig[sig_ident_base] > 1:
                sig_ident = f"{sig_ident_base}_{seen_sig[sig_ident_base]}"
                while seen_sig[sig_ident]:
                    sig_ident += "_"
                seen_sig[sig_ident] += 1
            fmt = signal.get("fmt") if isinstance(signal.get("fmt"), dict) else {}
            extra = {
                "format": "obdb_v3_signal",
                "model": model,
                "scope": scope,
                "signal": dict(signal),
                "fmt": dict(fmt),
                "cmd": {mode: payload},
                "hdr": hdr,
                "rax": rax,
                "command_index": idx,
                "signal_index": sidx,
                "path": signal.get("path"),
            }
            sig_row = {
                "kind": "wp24_obdb_v3_signal",
                "identifier": sig_ident,
                "name": str(signal.get("name") or sid)[:200],
                "description": f"{model} {signal.get('path', '')} signal {sid}".strip(),
                "brand": brand,
                "scope": scope,
                "header": hdr,
                "ecu": rax,
                "unit": _human_unit(fmt.get("unit")),
                "formula": _fmt_formula(fmt),
                "min_value": str(fmt["min"]) if "min" in fmt else None,
                "max_value": str(fmt["max"]) if "max" in fmt else None,
                "extra": extra,
            }
            _add(batch, "dids_pids", sig_row, source=rel, license=LIC_OBDB)
            sig_rows += 1
    _register(
        batch,
        rel,
        kind="wp24_obdb_v3_signalset",
        title=f"OBDb v3 signalset {model}",
        license=LIC_OBDB,
        records=cmd_rows + sig_rows,
        notes=f"{len(commands)} commands / {sig_rows} signals",
    )
    batch.stats.setdefault("obdb", {})[scope] = {
        "commands": len(commands),
        "cmd_rows": cmd_rows,
        "signals": sig_rows,
    }


# ---------------------------------------------------------------------------
# 3. Ford DTC CSV + reference docs
# ---------------------------------------------------------------------------
def _ingest_ford_dtcs(batch: NormalizedBatch, root: Path) -> None:
    base = root / "ford" / "wp24_deep_hunt" / "kotchasaan-Ford_OBD2_Smart_Gauge"
    csv_path = base / "ford_dtc_codes.csv"
    if csv_path.is_file():
        rel = _rel(root, csv_path)
        rows = list(csv.DictReader(_read_text(csv_path).splitlines()))
        count = 0
        for row in rows:
            code = str(row.get("CODE") or "").strip().upper()
            desc = str(row.get("DESCRIPTION") or "").strip()
            if not code:
                continue
            extra = {"format": "ford_obd2_smart_gauge_csv", "description_raw": desc}
            drow = {
                "code": code,
                "brand": "ford",
                "scope": "ford_obd2_smart_gauge",
                "title": desc,
                "description": desc,
                "system": "powertrain",
                "category": "saew",
                "aliases": [],
                "related_codes": [],
                "extra": extra,
            }
            _add(batch, "dtcs", drow, source=rel, license=LIC_MIT)
            count += 1
        _register(
            batch,
            rel,
            kind="wp24_ford_dtc_csv",
            title="Ford DTC CSV (Ford_OBD2_Smart_Gauge)",
            license=LIC_MIT,
            records=count,
            notes=f"{count} Ford DTC codes",
        )
        batch.stats["ford_dtcs"] = {"rows": count}
    else:
        batch.add_quarantine(_rel(root, csv_path), "missing ford_dtc_codes.csv")

    pdf = base / "docs" / "Master List of Ford DTC Codes.pdf"
    if pdf.is_file():
        rel = _rel(root, pdf)
        content = f"Ford DTC Master List PDF reference ({pdf.stat().st_size} bytes)"
        brow = {
            "kind": "wp24_ford_document",
            "identifier": "FORD_MASTER_DTC_LIST_PDF",
            "title": "Master List of Ford DTC Codes (PDF)",
            "path": rel,
            "chars": len(content),
            "keywords": {"ford": True, "dtc": True, "pdf": True},
            "content": content,
            "brand": "ford",
            "scope": "ford_obd2_smart_gauge",
            "extra": {"format": "pdf_reference", "size_bytes": pdf.stat().st_size},
        }
        _add(batch, "manuals", brow, source=rel, license=LIC_MIT)
        _register(
            batch,
            rel,
            kind="ford_dtc_pdf_reference",
            title="Master List of Ford DTC Codes PDF",
            license=LIC_MIT,
            records=1,
        )
    md = base / "docs" / "Ford_PID_Reference_2009.md"
    if md.is_file():
        rel = _rel(root, md)
        text = _read_text(md)
        content = text[:100000]
        brow = {
            "kind": "wp24_ford_document",
            "identifier": "FORD_PID_REFERENCE_2009_MD",
            "title": "Ford PID Reference 2009",
            "path": rel,
            "chars": len(content),
            "keywords": {"ford": True, "pid": True, "mode22": True},
            "content": content,
            "brand": "ford",
            "scope": "ford_obd2_smart_gauge",
            "extra": {"format": "markdown_reference", "full_chars": len(text)},
        }
        _add(batch, "manuals", brow, source=rel, license=LIC_MIT)
        _register(
            batch,
            rel,
            kind="ford_pid_reference_md",
            title="Ford PID Reference 2009 (markdown)",
            license=LIC_MIT,
            records=1,
        )


# ---------------------------------------------------------------------------
# 4. WiCAN profiles (Toyota/Ford/Renault/Nissan + Ford Transit)
# ---------------------------------------------------------------------------
def _wican_brand(car_model: str, fallback: str) -> tuple[str, list[str]]:
    prefix = car_model.split(":", 1)[0].strip().lower() if ":" in car_model else ""
    if prefix == "dacia":
        return "dacia", ["renault"]
    if prefix in ("toyota", "lexus"):
        return prefix, []
    if prefix in ("nissan",):
        return "nissan", []
    if prefix in ("ford", "mazda", "audi", "volkswagen", "porsche"):
        if fallback == "ford" and prefix == "audi":
            return "ford", []
        return prefix, []
    if prefix in ("renault",):
        return "renault", ["dacia"]
    return fallback, []


def _ingest_wican_profiles(batch: NormalizedBatch, root: Path) -> None:
    total_profiles = total_pids = total_params = 0
    files = [
        ("toyota", "data/toyota/wp24_deep_hunt/wican_vehicle_profiles_toyota.json"),
        ("ford", "data/ford/wp24_deep_hunt/wican_vehicle_profiles_ford.json"),
        ("renault", "data/renault/wp24_deep_hunt/wican_vehicle_profiles_renault.json"),
        ("nissan", "data/nissan/wp24_deep_hunt/wican_vehicle_profiles_nissan.json"),
    ]
    seen_scope: Counter[str] = Counter()
    for fallback_brand, rel_path in files:
        path = root / rel_path[len("data/") :]
        if not path.is_file():
            batch.add_quarantine(rel_path, "missing WiCAN profile JSON")
            continue
        rel = _rel(root, path)
        data = json.loads(_read_text(path))
        cars = data.get("cars") if isinstance(data, dict) else []
        if not isinstance(cars, list):
            cars = []
        rows_here = 0
        pids_here = 0
        params_here = 0
        for car in cars:
            if not isinstance(car, dict):
                continue
            car_model = str(car.get("car_model") or "WiCAN profile").strip()
            brand, aliases = _wican_brand(car_model, fallback_brand)
            model_slug = _slug(car_model)[:80]
            base_scope = f"wican_{brand}_{model_slug}"
            seen_scope[base_scope] += 1
            scope = base_scope
            if seen_scope[base_scope] > 1:
                scope = f"{base_scope}_{seen_scope[base_scope]}"
            pids = car.get("pids") if isinstance(car.get("pids"), list) else []
            total_profiles += 1
            pids_here += len(pids)
            seen_pid: Counter[str] = Counter()
            for pid in pids:
                if not isinstance(pid, dict):
                    continue
                pid_hex = str(pid.get("pid") or "").strip().upper()
                if not pid_hex:
                    continue
                seen_pid[pid_hex] += 1
                ident = pid_hex
                if seen_pid[pid_hex] > 1:
                    ident = f"{pid_hex}_{seen_pid[pid_hex]}"
                parameters = pid.get("parameters") if isinstance(pid.get("parameters"), list) else []
                params_here += len(parameters)
                pnames = [str(p.get("name") or "") for p in parameters if isinstance(p, dict)]
                units = [str(p.get("unit") or "") for p in parameters if isinstance(p, dict) and p.get("unit")]
                exprs = []
                for p in parameters:
                    if not isinstance(p, dict):
                        continue
                    nm = p.get("name") or "?"
                    ex = p.get("expression") or p.get("equation") or ""
                    un = p.get("unit") or ""
                    exprs.append(f"{nm}={ex}" + (f" [{un}]" if un else ""))
                pid_init = str(pid.get("pid_init") or car.get("init") or "")
                atsh = re.search(r"ATSH([0-9A-Fa-f]+)", pid_init)
                atcra = re.search(r"ATCRA([0-9A-Fa-f]+)", pid_init)
                extra = {
                    "format": "wican_profile_pid",
                    "car_model": car_model,
                    "init": car.get("init"),
                    "pid_init": pid.get("pid_init"),
                    "pid": pid_hex,
                    "parameters": parameters,
                    "parameter_count": len(parameters),
                    "aliases": aliases,
                }
                row = {
                    "kind": "wp24_wican_pid",
                    "identifier": ident,
                    "name": ", ".join(n for n in pnames if n)[:240] or pid_hex,
                    "description": f"WiCAN {car_model} PID {pid_hex} ({len(parameters)} parameter(s))",
                    "brand": brand,
                    "scope": scope,
                    "header": atsh.group(1).upper() if atsh else None,
                    "ecu": atcra.group(1).upper() if atcra else None,
                    "unit": units[0] if len(set(units)) == 1 else ("mixed" if units else None),
                    "formula": "; ".join(exprs)[:1500] or None,
                    "aliases": aliases,
                    "extra": extra,
                }
                _add(batch, "dids_pids", row, source=rel, license=LIC_WICAN)
                rows_here += 1
        total_pids += pids_here
        total_params += params_here
        _register(
            batch,
            rel,
            kind="wp24_wican_vehicle_profiles",
            title=f"WiCAN vehicle profiles ({fallback_brand})",
            license=LIC_WICAN,
            records=rows_here,
            notes=f"{len(cars)} profiles / {pids_here} PIDs / {params_here} parameters",
        )
    # 2021 Ford Transit profile
    transit_rel = "data/ford/wp24_deep_hunt/anthonysecco-WiCAN-Ford-Transit/2021-Ford-Transit-North-America.json"
    tpath = root / transit_rel[len("data/") :]
    if tpath.is_file():
        rel = _rel(root, tpath)
        car = json.loads(_read_text(tpath))
        pids = car.get("pids") if isinstance(car, dict) and isinstance(car.get("pids"), list) else []
        seen_pid: Counter[str] = Counter()
        t_rows = 0
        for pid in pids:
            if not isinstance(pid, dict):
                continue
            pid_hex = str(pid.get("pid") or "").strip().upper()
            if not pid_hex:
                continue
            seen_pid[pid_hex] += 1
            ident = pid_hex if seen_pid[pid_hex] == 1 else f"{pid_hex}_{seen_pid[pid_hex]}"
            parameters = pid.get("parameters") if isinstance(pid.get("parameters"), list) else []
            units = [str(p.get("unit") or "") for p in parameters if isinstance(p, dict) and p.get("unit")]
            exprs = [
                f"{p.get('name') or '?'}={p.get('expression') or ''}" + (f" [{p.get('unit')}]" if p.get("unit") else "")
                for p in parameters
                if isinstance(p, dict)
            ]
            pid_init = str(pid.get("pid_init") or car.get("init") or "")
            atsh = re.search(r"ATSH([0-9A-Fa-f]+)", pid_init)
            atcra = re.search(r"(?:ATCRA|STCAFCP[0-9A-Fa-f]*,)([0-9A-Fa-f]+)", pid_init)
            extra = {
                "format": "wican_transit_pid",
                "car_model": car.get("car_model"),
                "init": car.get("init"),
                "pid_init": pid.get("pid_init"),
                "pid": pid_hex,
                "parameters": parameters,
            }
            row = {
                "kind": "wp24_wican_pid",
                "identifier": ident,
                "name": ", ".join(str(p.get("name")) for p in parameters if isinstance(p, dict) and p.get("name"))[:240] or pid_hex,
                "description": f"WiCAN 2021 Ford Transit PID {pid_hex}",
                "brand": "ford",
                "scope": "wican_ford_transit_na_2021",
                "header": atsh.group(1).upper() if atsh else None,
                "ecu": atcra.group(1).upper() if atcra else None,
                "unit": units[0] if len(set(units)) == 1 else ("mixed" if units else None),
                "formula": "; ".join(exprs)[:1500] or None,
                "aliases": [],
                "extra": extra,
            }
            _add(batch, "dids_pids", row, source=rel, license=LIC_GITHUB)
            t_rows += 1
        _register(
            batch,
            rel,
            kind="wp24_wican_transit_profile",
            title="WiCAN 2021 Ford Transit North America",
            license=LIC_GITHUB,
            records=t_rows,
            notes=f"{t_rows} Mode 22/OBD PIDs",
        )
        batch.stats["wican_transit"] = {"pids": t_rows}
    batch.stats["wican"] = {
        "profiles": total_profiles,
        "pids": total_pids,
        "parameters": total_params,
    }


# ---------------------------------------------------------------------------
# 5. Mazda3 .kcd XML databases
# ---------------------------------------------------------------------------
def _parse_kcd_file(path: Path) -> tuple[list[dict[str, Any]], str | None, str | None]:
    root = ET.parse(path).getroot()
    doc_name = None
    doc_version = None
    for elem in root.iter():
        if _local_tag(elem.tag) == "Document":
            doc_name = elem.attrib.get("name")
            doc_version = elem.attrib.get("version")
            break
    messages: list[dict[str, Any]] = []
    buses = [e for e in root.iter() if _local_tag(e.tag) == "Bus"]
    seen_message_elems: set[int] = set()
    for bus in buses:
        bus_name = bus.attrib.get("name")
        baud = bus.attrib.get("baudrate")
        for child in bus:
            if _local_tag(child.tag) != "Message":
                continue
            seen_message_elems.add(id(child))
            messages.append(_kcd_message(child, bus_name, baud))
    for child in root.iter():
        if _local_tag(child.tag) != "Message" or id(child) in seen_message_elems:
            continue
        messages.append(_kcd_message(child, None, None))
    return messages, doc_name, doc_version


def _kcd_message(elem: ET.Element, bus_name: str | None, baud: str | None) -> dict[str, Any]:
    raw_id = elem.attrib.get("id", "")
    try:
        can_id = int(raw_id, 0)
    except Exception:
        can_id = 0
    signals: list[dict[str, Any]] = []
    for sub in elem.iter():
        if sub is elem or _local_tag(sub.tag) != "Signal":
            continue
        attrs = sub.attrib
        sig: dict[str, Any] = {
            "name": attrs.get("name", ""),
            "offset": int(attrs.get("offset") or 0),
            "length": int(attrs.get("length") or 1),
        }
        for key in ("endianess", "signed", "name"):
            if attrs.get(key):
                sig[key] = attrs.get(key)
        for val in sub.iter():
            if _local_tag(val.tag) != "Value":
                continue
            for k_src, k_dst in (
                ("slope", "scale"),
                ("intercept", "offset_value"),
                ("unit", "unit"),
                ("min", "min"),
                ("max", "max"),
                ("type", "type"),
            ):
                if val.attrib.get(k_src) is not None:
                    sig[k_dst] = val.attrib.get(k_src)
            labels = []
            for lab in val.iter():
                if _local_tag(lab.tag) in ("Label", "Value") and lab is not val:
                    labels.append(dict(lab.attrib))
            if labels:
                sig["labels"] = labels[:64]
        signals.append(sig)
    return {
        "can_id": can_id,
        "raw_id": raw_id,
        "name": elem.attrib.get("name") or f"msg_{can_id:X}",
        "dlc": elem.attrib.get("length"),
        "period_ms": elem.attrib.get("interval"),
        "signals": signals,
        "bus": bus_name,
        "baudrate": baud,
        "triggered": elem.attrib.get("triggered"),
        "count": elem.attrib.get("count"),
    }


def _ingest_mazda_kcd(batch: NormalizedBatch, root: Path) -> None:
    base = root / "ford" / "wp24_deep_hunt" / "silverchris-Mazda3_Canbus_Messages"
    if not base.is_dir():
        batch.add_quarantine(_rel(root, base), "missing Mazda3 KCD directory")
        return
    files = sorted(base.rglob("*.kcd"))
    total_messages = 0
    total_signals = 0
    raw_signal_tokens = 0
    file_count = 0
    for path in files:
        rel = _rel(root, path)
        try:
            messages, doc_name, doc_version = _parse_kcd_file(path)
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"kcd parse failed: {type(exc).__name__}: {exc}")
            continue
        raw_signal_tokens += len(re.findall(r"<Signal\b", _read_text(path)))
        file_count += 1
        used: Counter[str] = Counter()
        scope = "mazda_kcd_" + _slug(path.relative_to(base).as_posix().rsplit(".", 1)[0])
        for msg in messages:
            ident_base = f"0X{msg['can_id']:X}"
            used[ident_base] += 1
            ident = ident_base if used[ident_base] == 1 else f"{ident_base}_{used[ident_base]}"
            sigs = msg["signals"]
            names = ", ".join(str(s.get("name", "")) for s in sigs[:8])
            content = f"{msg['name']} signals={len(sigs)}" + (f": {names}" if names else "")
            fields = {
                "bus": msg["bus"],
                "baudrate": msg["baudrate"],
                "message_id": msg["raw_id"],
                "signals": sigs,
            }
            extra = {
                "format": "kcd_xml",
                "file": rel,
                "doc_name": doc_name,
                "doc_version": doc_version,
                "can_id": msg["can_id"],
                "raw_id": msg["raw_id"],
                "signal_count": len(sigs),
                "bus": msg["bus"],
            }
            crow = {
                "kind": "wp24_mazda_kcd",
                "identifier": ident,
                "name": msg["name"],
                "bus": msg["bus"],
                "dlc": msg["dlc"],
                "period_ms": msg["period_ms"],
                "content": content,
                "fields_json": fields,
                "brand": "mazda",
                "vehicle": "Mazda 3 / SkyActiv",
                "scope": scope,
                "extra": extra,
            }
            _add(batch, "can_messages", crow, source=rel, license=LIC_GITHUB)
        total_messages += len(messages)
        total_signals += sum(len(m["signals"]) for m in messages)
        _register(
            batch,
            rel,
            kind="mazda_kcd_xml",
            title=f"Mazda3 KCD {path.name}",
            license=LIC_GITHUB,
            records=len(messages),
            notes=f"{len(messages)} messages / {sum(len(m['signals']) for m in messages)} active signals",
        )
    batch.stats["mazda_kcd"] = {
        "files": file_count,
        "messages": total_messages,
        "active_signals": total_signals,
        "raw_signal_tokens": raw_signal_tokens,
    }


# ---------------------------------------------------------------------------
# 6. Mazda3 2nd-gen HS/MS-CAN xlsx
# ---------------------------------------------------------------------------
def _ingest_mazda_xlsx(batch: NormalizedBatch, root: Path) -> None:
    base = root / "ford" / "wp24_deep_hunt" / "mazda_can_sheets"
    specs = [
        ("mazda3_2g_hs_can.xlsx", "HS-CAN"),
        ("mazda3_2g_ms_can.xlsx", "MS-CAN"),
    ]
    total = 0
    for fname, bus in specs:
        path = base / fname
        if not path.is_file():
            batch.add_quarantine(_rel(root, path), f"missing {fname}")
            continue
        rel = _rel(root, path)
        sheets = _read_xlsx_rows(path)
        rows_here = 0
        for sheet_name, rows in sheets:
            if not rows:
                continue
            header = [c.strip() for c in rows[0]]
            for ridx, row in enumerate(rows[1:], 1):
                if not row:
                    continue
                msg_id = row[0].strip().upper()
                if not re.fullmatch(r"0X[0-9A-F]{2,3}", msg_id):
                    continue
                freq = row[1].strip() if len(row) > 1 else ""
                examples = row[2].strip() if len(row) > 2 else ""
                notes = row[3].strip() if len(row) > 3 else ""
                fields = {
                    "sheet": sheet_name,
                    "header": header,
                    "msg_id": msg_id,
                    "freq": freq,
                    "example_values": examples,
                    "notes": notes,
                }
                crow = {
                    "kind": "wp24_mazda3_2g_xlsx_can",
                    "identifier": msg_id,
                    "name": f"Mazda3 2G {bus} {msg_id}",
                    "bus": bus,
                    "period_ms": _parse_period_ms(freq),
                    "content": (notes or examples or f"{msg_id} {freq}")[:2000],
                    "fields_json": fields,
                    "brand": "mazda",
                    "vehicle": "Mazda 3 2nd generation",
                    "scope": f"mazda3_2g_{bus.lower().replace('-', '')}",
                    "extra": {
                        "format": "mazda3_2g_xlsx",
                        "file": rel,
                        "sheet": sheet_name,
                        "freq": freq,
                    },
                }
                _add(batch, "can_messages", crow, source=rel, license=LIC_GITHUB)
                rows_here += 1
        total += rows_here
        _register(
            batch,
            rel,
            kind="mazda3_2g_xlsx_can",
            title=f"Mazda3 2G {bus} CAN sheet",
            license=LIC_GITHUB,
            records=rows_here,
            notes=f"{rows_here} CAN message rows",
        )
    batch.stats["mazda_xlsx"] = {"rows": total}


def _parse_period_ms(text: str) -> int | None:
    m = re.fullmatch(r"\s*(\d+(?:\.\d+)?)\s*ms\s*", text or "")
    if m:
        return int(float(m.group(1)))
    return None


# ---------------------------------------------------------------------------
# 7. Nissan 11-sheet CAN xlsx
# ---------------------------------------------------------------------------
def _ingest_nissan_xlsx(batch: NormalizedBatch, root: Path) -> None:
    path = root / "nissan" / "wp24_deep_hunt" / "nissan_various_models_can.xlsx"
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing nissan_various_models_can.xlsx")
        return
    rel = _rel(root, path)
    sheets = _read_xlsx_rows(path)
    can_rows = 0
    iso_rows = 0
    sheet_names: list[str] = []
    for sheet_name, rows in sheets:
        sheet_names.append(sheet_name)
        slug = _slug(sheet_name)
        scope_can = f"nissan_xlsx_{slug}"
        # Extract CAN IDs from first column and explicit 0x tokens in any cell.
        ids: dict[int, list[dict[str, Any]]] = {}
        for ridx, row in enumerate(rows):
            if not row:
                continue
            cells = [c.strip() for c in row]
            first = cells[0]
            cand: list[int] = []
            if re.fullmatch(r"[0-9A-Fa-f]{3}", first):
                cand.append(int(first, 16))
            if re.fullmatch(r"0[xX][0-9A-Fa-f]{2,3}", first):
                cand.append(int(first, 16))
            for cell in cells:
                if re.fullmatch(r"0[xX][0-9A-Fa-f]{3}", cell):
                    cand.append(int(cell, 16))
            for cid in set(cand):
                ids.setdefault(cid, []).append({"row": ridx + 1, "cells": cells[:12]})
        if ids and not sheet_name.lower().startswith(("79b", "797", "792")):
            for cid in sorted(ids):
                entries = ids[cid]
                first_cells = entries[0]["cells"]
                fields = {
                    "sheet": sheet_name,
                    "can_id": f"0x{cid:03X}",
                    "row_count": len(entries),
                    "sample_rows": entries[:20],
                }
                crow = {
                    "kind": "wp24_nissan_xlsx_can",
                    "identifier": f"0X{cid:X}",
                    "name": f"Nissan {sheet_name} CAN 0x{cid:X}",
                    "bus": sheet_name,
                    "content": " | ".join(c for c in first_cells if c)[:2000],
                    "fields_json": fields,
                    "brand": "nissan",
                    "vehicle": sheet_name,
                    "scope": scope_can,
                    "extra": {
                        "format": "nissan_xlsx_can",
                        "file": rel,
                        "sheet": sheet_name,
                        "can_id": f"0x{cid:X}",
                        "row_count": len(entries),
                    },
                }
                _add(batch, "can_messages", crow, source=rel, license=LIC_GITHUB)
                can_rows += 1
        if sheet_name.lower().startswith(("79b", "797", "792")):
            req, _, resp = sheet_name.partition("-")
            for ridx, row in enumerate(rows, 1):
                cells = [c.strip() for c in row]
                if not any(cells):
                    continue
                desc = " | ".join(c for c in cells if c)[:1000]
                ident = f"ISOTP_{slug}_{ridx:03d}"
                drow = {
                    "kind": "wp24_nissan_xlsx_isotp",
                    "identifier": ident.upper(),
                    "name": desc[:200],
                    "description": desc,
                    "brand": "nissan",
                    "scope": f"nissan_xlsx_isotp_{slug}",
                    "header": req.upper(),
                    "ecu": resp.upper() if resp else None,
                    "formula": desc[:500],
                    "extra": {
                        "format": "nissan_xlsx_isotp",
                        "file": rel,
                        "sheet": sheet_name,
                        "row_index": ridx,
                        "cells": cells,
                        "aliases": ["infiniti"],
                    },
                }
                _add(batch, "dids_pids", drow, source=rel, license=LIC_GITHUB)
                iso_rows += 1
    _register(
        batch,
        rel,
        kind="nissan_xlsx_can_workbook",
        title="Nissan various models CAN/ISO-TP workbook",
        license=LIC_GITHUB,
        records=can_rows + iso_rows,
        notes=f"{len(sheets)} sheets; {can_rows} CAN rows, {iso_rows} ISO-TP rows",
    )
    batch.stats["nissan_xlsx"] = {
        "sheets": len(sheet_names),
        "sheet_names": sheet_names,
        "can_rows": can_rows,
        "iso_rows": iso_rows,
    }


# ---------------------------------------------------------------------------
# 8. Infiniti G37 DBC (22 msgs / 152 signals)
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


def _ingest_infiniti_dbc(batch: NormalizedBatch, root: Path) -> None:
    path = root / "nissan" / "wp24_deep_hunt" / "InfinitiG37_icecube45.dbc"
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing InfinitiG37.dbc")
        return
    rel = _rel(root, path)
    messages = _parse_dbc(_read_text(path))
    for msg in messages:
        sigs = msg["signals"]
        names = ", ".join(s["name"] for s in sigs[:8])
        content = f"{msg['name']} ({msg['sender']}) signals={len(sigs)}"
        if names:
            content += ": " + names + (" ..." if len(sigs) > 8 else "")
        fields = {
            "sender": msg["sender"],
            "extended": msg["extended"],
            "signals": sigs,
        }
        extra = {
            "format": "dbc",
            "file": rel,
            "raw_id": msg["raw_id"],
            "extended": msg["extended"],
            "sender": msg["sender"],
            "aliases": ["nissan"],
            "signal_count": len(sigs),
        }
        crow = {
            "kind": "wp24_infiniti_g37_dbc",
            "identifier": f"0X{msg['can_id']:X}",
            "name": msg["name"],
            "bus": "CAN",
            "dlc": msg["dlc"],
            "period_ms": msg["period_ms"],
            "content": content,
            "fields_json": fields,
            "brand": "infiniti",
            "vehicle": "G37 (2011) / Nissan 370Z",
            "scope": "infiniti_g37_icecube45",
            "extra": extra,
        }
        _add(batch, "can_messages", crow, source=rel, license=LIC_GITHUB)
    _register(
        batch,
        rel,
        kind="wp24_infiniti_g37_dbc",
        title="Infiniti G37 CAN DBC",
        license=LIC_GITHUB,
        records=len(messages),
        notes=f"{len(messages)} messages / {sum(len(m['signals']) for m in messages)} signals",
    )
    batch.stats["infiniti_dbc"] = {
        "messages": len(messages),
        "signals": sum(len(m["signals"]) for m in messages),
    }


# ---------------------------------------------------------------------------
# 9. Renault K9K CSV + SID305 XML + Dacia Lodgy K9K CSV
# ---------------------------------------------------------------------------
def _clean_dict_row(row: dict[str, Any]) -> dict[str, str]:
    out: dict[str, str] = {}
    for k, v in row.items():
        if k is None:
            continue
        key = str(k).strip().strip('"').strip()
        out[key] = "" if v is None else str(v).strip()
    return out


def _ingest_renault_k9k(batch: NormalizedBatch, root: Path) -> None:
    # K9K Torque CSV (255 rows)
    base = root / "renault" / "wp24_deep_hunt"
    csv_path = base / "seninp-r-torque" / "K9K_832_and_836_v.1.97.csv"
    if csv_path.is_file():
        rel = _rel(root, csv_path)
        rows = [_clean_dict_row(r) for r in csv.DictReader(_read_text(csv_path).splitlines())]
        seen: Counter[str] = Counter()
        count = 0
        for idx, row in enumerate(rows):
            mapid = row.get("ModeAndPID", "").strip().upper()
            if not mapid:
                continue
            seen[mapid] += 1
            ident = mapid
            if seen[mapid] > 1:
                suffix = _slug(row.get("ShortName") or str(seen[mapid]))[:30]
                ident = f"{mapid}_{suffix}"
                bump = 2
                while seen[ident]:
                    ident = f"{mapid}_{suffix}_{bump}"
                    bump += 1
                seen[ident] += 1
            extra = {
                "format": "renault_k9k_torque_csv",
                "row_index": idx,
                "row": row,
                "aliases": ["dacia"],
            }
            drow = {
                "kind": "wp24_renault_k9k_torque_pid",
                "identifier": ident,
                "name": row.get("Name", ident)[:240],
                "description": f"{row.get('ShortName', '')} ({mapid})".strip(),
                "brand": "renault",
                "scope": "renault_k9k_832_836",
                "header": row.get("Header", "7E0") or "7E0",
                "ecu": "7E8",
                "unit": row.get("Units") or None,
                "formula": row.get("Equation") or None,
                "min_value": row.get("Min Value") or None,
                "max_value": row.get("Max Value") or None,
                "aliases": ["dacia"],
                "extra": extra,
            }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_GITHUB)
            count += 1
        _register(
            batch,
            rel,
            kind="wp24_renault_k9k_csv",
            title="Renault K9K 832/836 Torque PIDs CSV (v1.97)",
            license=LIC_GITHUB,
            records=count,
            notes=f"{count} Torque PID rows",
        )
        batch.stats["renault_k9k_csv"] = {"rows": count}

    # SID305 DDT2000 XML (1,166 Data / 819 Request)
    xml_path = (
        base
        / "seninp-r-torque"
        / "SID_305_RM6_940_B32_L38_L43_X91_X95_V17_20091123T101748.xml"
    )
    if xml_path.is_file():
        rel = _rel(root, xml_path)
        root_xml = ET.parse(xml_path).getroot()

        def lt(tag: str) -> str:
            return tag.rsplit("}", 1)[-1]

        send_id = "7E0"
        recv_id = "7E8"
        for elem in root_xml.iter():
            if lt(elem.tag) == "SendId":
                for child in elem.iter():
                    if lt(child.tag) == "CANId" and child.get("Value"):
                        try:
                            send_id = f"{int(child.get('Value')):X}"
                        except ValueError:
                            pass
            elif lt(elem.tag) == "ReceiveId":
                for child in elem.iter():
                    if lt(child.tag) == "CANId" and child.get("Value"):
                        try:
                            recv_id = f"{int(child.get('Value')):X}"
                        except ValueError:
                            pass
        datas = [e for e in root_xml.iter() if lt(e.tag) == "Data"]
        reqs = [e for e in root_xml.iter() if lt(e.tag) == "Request"]
        seen_ids: set[str] = set()
        data_rows = 0
        for idx, elem in enumerate(datas, 1):
            name = (elem.attrib.get("Name") or f"Data {idx}").strip()
            comment = ""
            mnemonic = ""
            bits_count = None
            unit = None
            formula = None
            for sub in elem.iter():
                tag = lt(sub.tag)
                if tag == "Comment" and sub.text:
                    comment = " ".join(sub.text.split())
                elif tag == "Mnemonic" and sub.text:
                    mnemonic = sub.text.strip()
                elif tag == "Bits":
                    if sub.get("count"):
                        bits_count = sub.get("count")
                    for sc in sub:
                        if lt(sc.tag) == "Scaled":
                            unit = sc.get("Unit") or unit
                            db = sc.get("DivideBy")
                            off = sc.get("Offset")
                            parts = []
                            if db:
                                parts.append(f"raw/{db.strip()}")
                            if off:
                                parts.append(f"offset={off.strip()}")
                            formula = " ".join(parts) or formula
            raw_ident = _slug(mnemonic) if mnemonic else f"SID305_DATA_{idx:04d}"
            ident = raw_ident
            if ident in seen_ids:
                ident = f"{raw_ident}_{idx:04d}"
            seen_ids.add(ident)
            extra = {
                "format": "renault_sid305_ddt2000_data",
                "mnemonic": mnemonic,
                "comment": comment,
                "bits_count": bits_count,
                "row_index": idx,
                "source_file": rel,
            }
            drow = {
                "kind": "renault_sid305_data",
                "identifier": ident.upper(),
                "name": name[:240],
                "description": comment or name,
                "brand": "renault",
                "scope": "renault_k9k_sid305_ddt2000",
                "header": send_id,
                "ecu": recv_id,
                "unit": unit,
                "formula": formula,
                "aliases": ["dacia"],
                "extra": extra,
            }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_GITHUB)
            data_rows += 1
        req_rows = 0
        for idx, elem in enumerate(reqs, 1):
            name = (elem.attrib.get("Name") or f"Request {idx}").strip()
            comment = ""
            sent = ""
            reply = ""
            for sub in elem.iter():
                tag = lt(sub.tag)
                if tag == "Comment" and sub.text:
                    comment = " ".join(sub.text.split())
                elif tag == "SentBytes" and sub.text:
                    sent = sub.text.strip().upper()
                elif tag == "ReplyBytes" and sub.text:
                    reply = sub.text.strip().upper()
            ident = f"SID305_REQ_{idx:04d}" + (f"_{sent[:8]}" if sent else "")
            extra = {
                "format": "renault_sid305_ddt2000_request",
                "request_name": name,
                "comment": comment,
                "sent_bytes": sent,
                "reply_bytes": reply,
                "row_index": idx,
                "source_file": rel,
            }
            drow = {
                "kind": "renault_sid305_request",
                "identifier": ident.upper(),
                "name": name[:240],
                "description": comment or name,
                "brand": "renault",
                "scope": "renault_k9k_sid305_ddt2000",
                "header": send_id,
                "ecu": recv_id,
                "formula": f"{sent} -> {reply}".strip(" ->"),
                "aliases": ["dacia"],
                "extra": extra,
            }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_GITHUB)
            req_rows += 1
        _register(
            batch,
            rel,
            kind="renault_sid305_ddt2000_xml",
            title="Renault SID305 DDT2000 XML (K9K 832/836)",
            license=LIC_GITHUB,
            records=data_rows + req_rows,
            notes=f"{data_rows} Data / {req_rows} Request items",
        )
        batch.stats["renault_sid305_xml"] = {
            "data": data_rows,
            "requests": req_rows,
            "send_id": send_id,
            "recv_id": recv_id,
        }
    else:
        batch.add_quarantine(_rel(root, xml_path), "missing SID305 XML")

    # Dacia Lodgy K9K CSV (26 rows)
    dacia_path = base / "gdincu-DaciaLodgy-K9K-OBD2-PIDs" / "K9K.csv"
    if dacia_path.is_file():
        rel = _rel(root, dacia_path)
        rows = [
            _clean_dict_row(r)
            for r in csv.DictReader(_read_text(dacia_path).splitlines())
        ]
        seen = Counter()
        count = 0
        for idx, row in enumerate(rows):
            mapid = row.get("ModeAndPID", "").strip().upper()
            if not mapid:
                mapid = f"DERIVED_{_slug(row.get('Name') or f'ROW_{idx}')}"
            seen[mapid] += 1
            ident = mapid if seen[mapid] == 1 else f"{mapid}_{seen[mapid]}"
            extra = {
                "format": "dacia_lodgy_k9k_torque_csv",
                "row_index": idx,
                "row": row,
                "aliases": ["renault"],
                "derived_without_mode22": not bool(row.get("ModeAndPID", "").strip()),
            }
            drow = {
                "kind": "wp24_dacia_lodgy_k9k_torque_pid",
                "identifier": ident,
                "name": row.get("Name", ident)[:240],
                "description": f"{row.get('ShortName', '')} ({row.get('ModeAndPID', '') or 'derived'})".strip(),
                "brand": "dacia",
                "scope": "dacia_lodgy_k9k",
                "header": row.get("Header", "7E0") or ("DERIVED" if mapid.startswith("DERIVED_") else "7E0"),
                "ecu": "7E8",
                "unit": row.get("Units") or None,
                "formula": row.get("Equation") or None,
                "min_value": row.get("Min Value") or None,
                "max_value": row.get("Max Value") or None,
                "aliases": ["renault"],
                "extra": extra,
            }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_GITHUB)
            count += 1
        _register(
            batch,
            rel,
            kind="wp24_dacia_lodgy_k9k_csv",
            title="Dacia Lodgy K9K OBD2 PIDs CSV",
            license=LIC_GITHUB,
            records=count,
            notes=f"{count} Torque PID rows",
        )
        batch.stats["dacia_k9k_csv"] = {"rows": count}


# ---------------------------------------------------------------------------
# 10. Lexus RX350 CAN markdown + OVMS Toyota EV references
# ---------------------------------------------------------------------------
_LEXUS_LINE_RE = re.compile(r"^\s*\*\s*(?:0x)?([0-9A-Fa-f]{3})(?:#|\s)")


def _ingest_lexus_can_md(batch: NormalizedBatch, root: Path) -> None:
    path = root / "toyota" / "wp24_deep_hunt" / "Paucpauc-lexus_canbus_id" / "README.md"
    if not path.is_file():
        batch.add_quarantine(_rel(root, path), "missing lexus CAN README.md")
        return
    rel = _rel(root, path)
    text = _read_text(path)
    first_seen: dict[int, dict[str, Any]] = {}
    counts: Counter[int] = Counter()
    for line in text.splitlines():
        m = _LEXUS_LINE_RE.match(line)
        if not m:
            continue
        cid = int(m.group(1), 16)
        counts[cid] += 1
        if cid not in first_seen:
            first_seen[cid] = {"line": line.strip(), "line_number": len(first_seen) + 1}
    for cid in sorted(first_seen):
        info = first_seen[cid]
        fields = {
            "can_id": f"0x{cid:X}",
            "first_line": info["line"],
            "occurrences": counts[cid],
        }
        crow = {
            "kind": "wp24_lexus_canbus_md",
            "identifier": f"0X{cid:X}",
            "name": f"Lexus RX350 CAN 0x{cid:X}",
            "bus": "CAN",
            "content": info["line"][:1000],
            "fields_json": fields,
            "brand": "lexus",
            "vehicle": "RX350 (2011, AL10)",
            "scope": "lexus_rx350_al10",
            "extra": {
                "format": "lexus_canbus_md",
                "file": rel,
                "occurrences": counts[cid],
            },
        }
        _add(batch, "can_messages", crow, source=rel, license=LIC_GITHUB)
    _register(
        batch,
        rel,
        kind="wp24_lexus_canbus_md",
        title="Lexus RX350 CAN bus IDs (Paucpauc, RU)",
        license=LIC_GITHUB,
        records=len(first_seen),
        notes=f"{len(first_seen)} unique CAN IDs extracted from markdown",
    )
    batch.stats["lexus_can_md"] = {"can_ids": len(first_seen)}


def _ingest_ovms_refs(batch: NormalizedBatch, root: Path) -> None:
    base = root / "toyota" / "wp24_deep_hunt" / "ovms-toyota-ev"
    if not base.is_dir():
        batch.add_quarantine(_rel(root, base), "missing ovms-toyota-ev")
        return
    files = sorted(p for p in base.rglob("*") if p.is_file() and p.suffix.lower() in (".cpp", ".h"))
    count = 0
    for path in files:
        rel = _rel(root, path)
        text = _read_text(path)
        content = text[:50000]
        rows = {
            "kind": "wp24_ovms_toyota_ev_ref",
            "identifier": "OVMS_" + _slug(path.relative_to(base).as_posix().rsplit(".", 1)[0]),
            "title": path.name,
            "path": rel,
            "chars": len(content),
            "keywords": {"ovms": True, "toyota": True, "lexus": True, "etnga": True},
            "content": content,
            "brand": "toyota",
            "scope": "ovms_toyota_ev",
            "extra": {
                "format": "ovms_cpp_reference",
                "rel_path": rel,
                "full_chars": len(text),
                "aliases": ["lexus"],
            },
        }
        _add(batch, "manuals", rows, source=rel, license=LIC_OVMS)
        _register(
            batch,
            rel,
            kind="wp24_ovms_toyota_ev_ref",
            title=path.name,
            license=LIC_OVMS,
            records=1,
        )
        count += 1
    batch.stats["ovms_toyota_ev"] = {"files": count}


# ---------------------------------------------------------------------------
# 11. Qashqai Pid.kt Mode-01 enum (18 PIDs) + README reference
# ---------------------------------------------------------------------------
_QASHQAI_PID_RE = re.compile(
    r'([A-Z][A-Z0-9_]+)\(\s*0x([0-9A-Fa-f]{2})\s*,\s*"([^"]*)"\s*,\s*"([^"]*)"\s*,\s*(\d+)\s*,',
    re.MULTILINE,
)


def _ingest_qashqai(batch: NormalizedBatch, root: Path) -> None:
    base = root / "nissan" / "wp24_deep_hunt" / "milos-silni-qashqai-obd"
    pid_path = base / "app" / "src" / "main" / "java" / "com" / "qashqai" / "obd" / "obd" / "Pid.kt"
    readme = base / "README.md"
    if pid_path.is_file():
        rel = _rel(root, pid_path)
        entries = _QASHQAI_PID_RE.findall(_read_text(pid_path))
        for enum_name, pid_hex, label, unit, nbytes in entries:
            ident = f"01{pid_hex.upper()}"
            extra = {
                "format": "qashqai_pid_kt",
                "enum_name": enum_name,
                "mode": "01",
                "pid": pid_hex.upper(),
                "bytes": int(nbytes),
                "aliases": ["renault"],
            }
            drow = {
                "kind": "wp24_qashqai_k9k_mode01_pid",
                "identifier": ident,
                "name": label or enum_name,
                "description": f"Qashqai 1.5 dCi Mode 01 PID {pid_hex.upper()} ({enum_name})",
                "brand": "nissan",
                "scope": "nissan_qashqai_j10_k9k",
                "header": "7DF",
                "ecu": "7E8",
                "unit": unit or None,
                "formula": enum_name,
                "aliases": ["renault"],
                "extra": extra,
            }
            _add(batch, "dids_pids", drow, source=rel, license=LIC_GITHUB)
        _register(
            batch,
            rel,
            kind="wp24_qashqai_pid_kt",
            title="Qashqai 1.5 dCi Pid.kt Mode-01 enum",
            license=LIC_GITHUB,
            records=len(entries),
            notes=f"{len(entries)} Mode-01 PIDs",
        )
        batch.stats["qashqai_pid_kt"] = {"rows": len(entries)}
    else:
        batch.add_quarantine(_rel(root, pid_path), "missing Qashqai Pid.kt")
    if readme.is_file():
        rel = _rel(root, readme)
        text = _read_text(readme)
        content = text[:50000]
        mrow = {
            "kind": "wp24_qashqai_readme_ref",
            "identifier": "QASHQAI_OBD_README",
            "title": "Qashqai 1.5 dCi OBD reference README",
            "path": rel,
            "chars": len(content),
            "keywords": {"nissan": True, "qashqai": True, "k9k": True, "obd": True},
            "content": content,
            "brand": "nissan",
            "scope": "nissan_qashqai_j10_k9k",
            "extra": {"format": "qashqai_readme", "full_chars": len(text)},
        }
        _add(batch, "manuals", mrow, source=rel, license=LIC_GITHUB)
        _register(
            batch,
            rel,
            kind="wp24_qashqai_readme",
            title="Qashqai OBD README",
            license=LIC_GITHUB,
            records=1,
        )


# ---------------------------------------------------------------------------
# Entry point & selftest
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    _ingest_forscan(batch, root)
    _ingest_obdb(
        batch,
        root,
        brand="toyota",
        model="Toyota bZ4X",
        rel_path="toyota/wp24_deep_hunt/OBDb-Toyota-bZ4X/signalsets/v3/default.json",
        scope="toyota_bz4x_obdb_v3",
    )
    _ingest_obdb(
        batch,
        root,
        brand="ford",
        model="Ford EcoSport",
        rel_path="ford/wp24_deep_hunt/OBDb-Ford-EcoSport/signalsets/v3/default.json",
        scope="ford_ecosport_obdb_v3",
    )
    _ingest_ford_dtcs(batch, root)
    _ingest_wican_profiles(batch, root)
    _ingest_mazda_kcd(batch, root)
    _ingest_mazda_xlsx(batch, root)
    _ingest_nissan_xlsx(batch, root)
    _ingest_infiniti_dbc(batch, root)
    _ingest_renault_k9k(batch, root)
    _ingest_lexus_can_md(batch, root)
    _ingest_ovms_refs(batch, root)
    _ingest_qashqai(batch, root)
    return batch


def _json_field(row: dict[str, Any], field: str) -> Any:
    val = row.get(field)
    if isinstance(val, (dict, list)):
        return val
    if not val:
        return {}
    return json.loads(val)


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows
    counts = batch.counts()
    assert not batch.quarantined, f"unexpected quarantine: {batch.quarantined}"
    assert batch.sources, "no sources registered"

    for rel, src in batch.sources.items():
        assert rel.startswith("data/"), f"bad source {rel}"
        assert src.get("license"), f"missing license {rel}"
        assert src.get("confidence") in ALLOWED_CONFIDENCE, f"bad source confidence {rel}"
        assert src.get("records", 0) > 0, f"source has 0 records: {rel}"
    for table, table_rows in rows.items():
        for row in table_rows:
            assert row.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            assert row.get("source", "").startswith("data/"), f"{table} bad source"
            assert row.get("license"), f"{table} missing license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence"

    # 1) Ford FORScan 12 xlsx
    st = batch.stats["forscan"]
    assert st["workbooks"] == 12, st
    ford_rows = [r for r in rows["proxi_coding"] if r["kind"] == FORD_KIND]
    assert st["unique_addresses"] >= 2512, st
    assert len(ford_rows) >= 2512
    wp24_set = {r["identifier"] for r in ford_rows}
    old_addrs: set[str] = set()
    wp22_base = data_root / "ford" / "wp22_deep_hunt" / "forscan_spreadsheets"
    if wp22_base.is_dir():
        for p in sorted(wp22_base.glob("*.xlsx")):
            try:
                old, _ = _read_forscan_workbook(p)
                old_addrs.update(old)
            except Exception:
                pass
    assert len(old_addrs) >= 2046, f"WP22 As-Built addresses {len(old_addrs)} < 2046"
    net_new = len(wp24_set - old_addrs)
    assert net_new >= 933, f"WP24 net-new As-Built addresses {net_new} < 933"
    batch.stats["forscan"].update(
        {"wp22_unique_addresses": len(old_addrs), "new_vs_wp22": net_new}
    )
    assert len({r["identifier"] for r in ford_rows}) >= 2512
    assert all(re.fullmatch(r"[67][0-9A-F]{2}-[0-9A-F]{2}-[0-9A-F]{2}", r["identifier"]) for r in ford_rows)
    assert all(r["brand"] == "ford" and r["license"] == LIC_SHEETS for r in ford_rows)
    assert all(r["kind"] == FORD_KIND and r["scope"] == FORD_SCOPE for r in ford_rows)
    assert all(_json_field(r, "extra").get("workbooks") for r in ford_rows)

    # 2) OBDb
    obdb = batch.stats["obdb"]
    assert obdb["toyota_bz4x_obdb_v3"] == {"commands": 98, "cmd_rows": 98, "signals": 159}, obdb
    assert obdb["ford_ecosport_obdb_v3"] == {"commands": 203, "cmd_rows": 203, "signals": 217}, obdb
    cmd_rows = [r for r in rows["dids_pids"] if r["kind"] == "wp24_obdb_v3_command"]
    sig_rows = [r for r in rows["dids_pids"] if r["kind"] == "wp24_obdb_v3_signal"]
    assert len(cmd_rows) == 301, f"OBDb cmd rows {len(cmd_rows)}"
    assert len(sig_rows) == 376, f"OBDb sig rows {len(sig_rows)}"
    assert len({(r["brand"], r["scope"], r["identifier"]) for r in cmd_rows + sig_rows}) == 677

    # 3) Ford DTC CSV + docs
    assert batch.stats["ford_dtcs"]["rows"] == 704
    ford_dtc = [r for r in rows["dtcs"] if r["brand"] == "ford"]
    assert len(ford_dtc) == 704 and len({r["code"] for r in ford_dtc}) == 704
    assert any(r["code"] == "P0000" for r in ford_dtc)
    assert any(r["code"] == "P0300" for r in ford_dtc)
    ford_manuals = [r for r in rows["manuals"] if r["kind"] == "wp24_ford_document"]
    assert len(ford_manuals) == 2
    assert any(r["identifier"] == "FORD_MASTER_DTC_LIST_PDF" for r in ford_manuals)

    # 4) WiCAN
    assert batch.stats["wican"] == {"profiles": 20, "pids": 140, "parameters": 353}, batch.stats["wican"]
    assert batch.stats["wican_transit"] == {"pids": 30}
    wican_rows = [r for r in rows["dids_pids"] if r["kind"] == "wp24_wican_pid"]
    assert len(wican_rows) == 170, f"WiCAN rows {len(wican_rows)}"
    assert any(r["brand"] == "dacia" and "spring" in r["scope"].lower() for r in wican_rows)
    assert any(r["brand"] == "toyota" and "bz4x" in r["scope"].lower() for r in wican_rows)
    assert any(r["brand"] == "ford" and r["scope"] == "wican_ford_transit_na_2021" for r in wican_rows)

    # 5) Mazda KCD
    mk = batch.stats["mazda_kcd"]
    assert mk["files"] == 9 and mk["messages"] == 223 and mk["active_signals"] == 1637, mk
    assert mk["raw_signal_tokens"] == 1653, mk
    kcd_rows = [r for r in rows["can_messages"] if r["kind"] == "wp24_mazda_kcd"]
    assert len(kcd_rows) == 223
    assert len({(r["scope"], r["identifier"]) for r in kcd_rows}) == 223
    assert sum(_json_field(r, "extra")["signal_count"] for r in kcd_rows) == 1637
    assert all(r["brand"] == "mazda" for r in kcd_rows)

    # 6) Mazda 2G xlsx
    assert batch.stats["mazda_xlsx"]["rows"] == 53, batch.stats["mazda_xlsx"]
    m2 = [r for r in rows["can_messages"] if r["kind"] == "wp24_mazda3_2g_xlsx_can"]
    assert len(m2) == 53
    assert {r["bus"] for r in m2} == {"HS-CAN", "MS-CAN"}
    assert len({r["identifier"] for r in m2 if r["bus"] == "HS-CAN"}) == 30
    assert len({r["identifier"] for r in m2 if r["bus"] == "MS-CAN"}) == 23

    # 7) Nissan xlsx
    nx = batch.stats["nissan_xlsx"]
    assert nx["sheets"] == 11, nx
    assert "EVcan" in nx["sheet_names"] and "79b-7bb" in nx["sheet_names"]
    assert nx["can_rows"] > 100, nx
    assert nx["iso_rows"] > 50, nx
    xlsx_can = [r for r in rows["can_messages"] if r["kind"] == "wp24_nissan_xlsx_can"]
    xlsx_iso = [r for r in rows["dids_pids"] if r["kind"] == "wp24_nissan_xlsx_isotp"]
    assert len(xlsx_can) == nx["can_rows"] and len(xlsx_iso) == nx["iso_rows"]
    assert all(r["brand"] == "nissan" for r in xlsx_can + xlsx_iso)

    # 8) Infiniti DBC
    assert batch.stats["infiniti_dbc"] == {"messages": 22, "signals": 152}, batch.stats["infiniti_dbc"]
    inf = [r for r in rows["can_messages"] if r["kind"] == "wp24_infiniti_g37_dbc"]
    assert len(inf) == 22
    assert sum(_json_field(r, "extra")["signal_count"] for r in inf) == 152
    assert all(r["brand"] == "infiniti" for r in inf)

    # 9) Renault / Dacia K9K + SID305
    assert batch.stats["renault_k9k_csv"] == {"rows": 255}, batch.stats["renault_k9k_csv"]
    sid = batch.stats["renault_sid305_xml"]
    assert sid["data"] == 1166 and sid["requests"] == 819, sid
    assert sid["send_id"] == "7E0" and sid["recv_id"] == "7E8", sid
    assert batch.stats["dacia_k9k_csv"] == {"rows": 26}, batch.stats["dacia_k9k_csv"]
    k9k = [r for r in rows["dids_pids"] if r["kind"] == "wp24_renault_k9k_torque_pid"]
    assert len(k9k) == 255 and len({r["identifier"] for r in k9k}) == 255
    sid_data = [r for r in rows["dids_pids"] if r["kind"] == "renault_sid305_data"]
    sid_req = [r for r in rows["dids_pids"] if r["kind"] == "renault_sid305_request"]
    assert len(sid_data) == 1166 and len(sid_req) == 819
    assert any(_json_field(r, "extra").get("mnemonic") == "DID_$2001" for r in sid_data)
    dacia = [r for r in rows["dids_pids"] if r["kind"] == "wp24_dacia_lodgy_k9k_torque_pid"]
    assert len(dacia) == 26 and all(r["brand"] == "dacia" for r in dacia)
    assert all("renault" in (r["aliases"] if isinstance(r["aliases"], list) else json.loads(r["aliases"])) for r in dacia)

    # 10) Lexus + OVMS
    assert batch.stats["lexus_can_md"]["can_ids"] == 30, batch.stats["lexus_can_md"]
    lex = [r for r in rows["can_messages"] if r["kind"] == "wp24_lexus_canbus_md"]
    assert len(lex) == 30 and all(r["brand"] == "lexus" for r in lex)
    assert batch.stats["ovms_toyota_ev"]["files"] == 15, batch.stats["ovms_toyota_ev"]
    ovms = [r for r in rows["manuals"] if r["kind"] == "wp24_ovms_toyota_ev_ref"]
    assert len(ovms) == 15 and all(r["license"] == LIC_OVMS for r in ovms)

    # 11) Qashqai
    assert batch.stats["qashqai_pid_kt"]["rows"] == 18, batch.stats["qashqai_pid_kt"]
    qash = [r for r in rows["dids_pids"] if r["kind"] == "wp24_qashqai_k9k_mode01_pid"]
    assert len(qash) == 18 and all(r["brand"] == "nissan" for r in qash)
    assert any(r["identifier"] == "010D" for r in qash)
    qreadme = [r for r in rows["manuals"] if r["kind"] == "wp24_qashqai_readme_ref"]
    assert len(qreadme) == 1

    # expected table counts (exact)
    expected = {
        "dtcs": 704,
        "dids_pids": (
            98 + 159 + 203 + 217  # OBDb
            + 170  # WiCAN profiles + transit
            + nx["iso_rows"]
            + 255 + 1166 + 819 + 26
            + 18
        ),
        "proxi_coding": len(ford_rows),
        "can_messages": (
            223  # Mazda KCD
            + 53  # Mazda 2G
            + nx["can_rows"]
            + 22  # Infiniti
            + 30  # Lexus
        ),
        "manuals": 2 + 15 + 1,
    }
    assert counts == expected, f"table counts {counts} != {expected}"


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
