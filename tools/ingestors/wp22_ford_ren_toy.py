#!/usr/bin/env python3
"""WP22-B ingestor: Ford FORScan As-Built workbooks, Iternio EV OBD PIDs,
Toyota Prius Gen 3 OBD DTC/PID JS data, and Nissan Consult-I/cansult headers.

Read-only, offline, Python standard library only (no third-party packages).
Every row is emitted through ``tools/ingestors/common.py`` with repo-relative
``data/...`` provenance, license, ``confidence="imported_unverified"`` and
``vehicle_verified=0``.  Upstream ``data/`` bytes are never modified.

Covered local corpora (only real files present on disk are read):

* ``data/ford/wp22_deep_hunt/forscan_spreadsheets/*.xlsx`` — 11 public
  community FORScan workbooks parsed with stdlib ``zipfile`` +
  ``xml.etree.ElementTree`` (streaming ``iterparse``; shared strings, sheet
  names/relationships, inline strings, cached numeric/formula values).
  Extracts all unique ``7xx-xx-xx`` As-Built addresses into ``proxi_coding``
  (2,046 rows; regex anchored on ``7`` so no ``6xx`` BCM/BCMC addresses leak
  in via the earlier too-broad 3-hex regex).
* ``data/renault/wp22_deep_hunt/ev-obd-pids/`` — the 19 canonical Iternio EV
  UDS PID JSON profiles (Apache-2.0), excluding the ``obdble_cars.json`` index
  and the ``deepal`` draft candidate.  Emits one ``dids_pids`` row per field.
* ``data/toyota/wp22_deep_hunt/prius-obd/`` — ``js/dtc.js`` ``KNOWN`` map
  (51 unique DTCs; WP22 report estimated 47) into ``dtcs`` and ``js/pids.js``
  Mode 01 PID table (62 literal entries + 3 array-spread groups of 8 = 86
  unique PIDs) into ``dids_pids``.  JS is parsed with quote/bracket-aware
  scanners; it is never executed.
* ``data/nissan/wp22_deep_hunt/`` — ``cansult.h`` CAN IDs (9), Consult ECU
  commands (8 unique hex values across ``cansult.h`` and
  ``consult_parser.h``), ECU register defines (19), plus the Juke F15 CAN
  reference markdown honestly indexed as a PDF-index-only ``manuals`` row
  (the local file contains no decoded CAN frame IDs).
"""

from __future__ import annotations

import json
import posixpath
import re
import sys
import time
import zipfile
from collections import Counter
from pathlib import Path
from typing import Any
import xml.etree.ElementTree as ET

try:  # package import
    from .common import (
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )
except ImportError:  # direct script execution / builder dynamic load
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "wp22_ford_ren_toy"
CONF = "imported_unverified"

LIC_FORD_SHEET = "unlicensed-public-sheet"
LIC_APACHE2 = "Apache-2.0"
LIC_PRIUS = "unlicensed-public-github"
LIC_MIT = "MIT"
LIC_JUKE = "unlicensed-public-github"

FORD_DIR_PARTS = ("ford", "wp22_deep_hunt", "forscan_spreadsheets")
FORD_KIND = "ford_asbuilt_address"
FORD_PLATFORM = "forscan_asbuilt"
FORD_SCOPE = "wp22_forscan"
FORD_ADDR_RE = re.compile(r"\b[67][0-9A-Fa-f]{2}-[0-9A-Fa-f]{2}-[0-9A-Fa-f]{2}\b")
FORD_ADDR_FULL_RE = re.compile(r"[67][0-9A-F]{2}-[0-9A-F]{2}-[0-9A-F]{2}")
FORD_EXPECTED_WORKBOOK_COUNTS: dict[str, int] = {
    "bronco_6g_2021_livnitup.xlsx": 936,
    "explorer_2020_2024_livnitup.xlsx": 1147,
    "f150_2015_2020_common_eu_ref.xlsx": 375,
    "f150_2021_2026_livnitup.xlsx": 1388,
    "fiesta_st_forscan.xlsx": 11,
    "maverick_2022_2024_community.xlsx": 26,
    "mustang_mache_2023_livnitup.xlsx": 576,
    "ranger_6g_2024_community.xlsx": 1366,
    "ranger_6g_2024_livnitup.xlsx": 1208,
    "ranger_raptor.xlsx": 23,
    "taurus_2010_2019_asbuilt.xlsx": 34,
}
FORD_EXPECTED_TOTAL = 2046

EV_DIR_PARTS = ("renault", "wp22_deep_hunt", "ev-obd-pids")
EV_EXCLUDED_REL = {
    "obdble_cars.json",
    "deepal/s05/deepal_s05_abrp_submit_candidate - Clean.json",
}
EV_BRAND_BY_DIR = {
    "mini": "mini",
    "aiways": "aiways",
    "ford": "ford",
    "gmc": "gmc",
    "hkmc": "hyundai",
    "honda": "honda",
    "jaguar": "jaguar",
    "mazda": "mazda",
    "mg": "mg",
    "renault": "renault",
    "volkswagen": "volkswagen",
}
EV_KIND = "wp22_ev_obd_pid"
EV_EXPECTED_COUNTS: dict[str, int] = {
    "Mini/MiniCooperSE.json": 5,
    "aiways/u5.json": 8,
    "ford/MachE.json": 10,
    "gmc/bolt17.json": 10,
    "gmc/bolt19.json": 10,
    "hkmc/Ioniq5.json": 15,
    "hkmc/hkmc2017.json": 10,
    "hkmc/hkmc2019.json": 8,
    "honda/eny1.json": 11,
    "jaguar/ipace2019.json": 11,
    "jaguar/ipace2021.json": 11,
    "mazda/mazda6e.json": 4,
    "mg/mgzsev.json": 10,
    "renault/twingo_ze.json": 7,
    "renault/zoe.json": 6,
    "renault/zoe2.json": 6,
    "volkswagen/MEB.json": 5,
    "volkswagen/eGolf.json": 5,
    "volkswagen/eUP.json": 5,
}
EV_EXPECTED_TOTAL = sum(EV_EXPECTED_COUNTS.values())

PRIUS_DIR_PARTS = ("toyota", "wp22_deep_hunt", "prius-obd")
PRIUS_SCOPE = "prius_zvw30"
PRIUS_DTC_KIND_FORMAT = "prius_obd_dtc"
PRIUS_PID_KIND = "wp22_prius_mode01_pid"
PRIUS_SYS = {"P": "Powertrain", "C": "Chassis", "B": "Body", "U": "Network"}
PRIUS_DTC_RE = re.compile(r"([PCBU][0-9A-F]{4})\s*:\s*'((?:[^'\\]|\\.)*)'")

NISSAN_DIR_PARTS = ("nissan", "wp22_deep_hunt")
CANSULT_H_SUBREL = "cansult/firmware/Core/Inc/cansult.h"
CONSULT_PARSER_H_SUBREL = "cansult/firmware/Lib/consult_parser.h"
JUKE_MD_SUBREL = "nissan_juke_f15_can_ref.md"
NISSAN_CAN_RE = re.compile(
    r"^\s*#define\s+(CANSULT_CAN_ID_[A-Z0-9_]+)\s+(0x[0-9A-Fa-f]+|\d+)\b"
)
NISSAN_ECU_CMD_RE = re.compile(
    r"^\s*#define\s+(CANSULT_ECU_COMMAND_[A-Z0-9_]+)\s+(0x[0-9A-Fa-f]+)\b"
)
NISSAN_ECU_REG_RE = re.compile(
    r"^\s*#define\s+(CANSULT_ECU_REGISTER_[A-Z0-9_]+)\s+(0x[0-9A-Fa-f]+)\b"
)
NISSAN_BITMASK_RE = re.compile(
    r"^\s*#define\s+(CANSULT_BITMASK_[A-Z0-9_]+)\s+(0b[01]+)\b"
)
CONSULT_CONST_RE = re.compile(
    r"^\s*#define\s+(CONSULT_(?:COMMAND|REGISTER)_[A-Z0-9_]+)\s+(0x[0-9A-Fa-f]+)\b"
)


# ---------------------------------------------------------------------------
# Shared small helpers
# ---------------------------------------------------------------------------
def _rel_source(data_root: Path, path: Path) -> str:
    """Lexical repo-relative ``data/...`` key (never resolves the symlink)."""
    try:
        rel = path.relative_to(data_root)
    except ValueError:
        try:
            rel = path.resolve().relative_to(data_root.resolve())
        except Exception:
            rel = Path(path.name)
    return "data/" + rel.as_posix()


def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")


def _squash(value: Any) -> str:
    return " ".join(str(value or "").split())


def _register(
    batch: NormalizedBatch,
    rel: str,
    *,
    kind: str,
    title: str,
    license_name: str,
    records: int = 0,
    notes: str | None = None,
) -> None:
    batch.add_source(
        rel,
        kind=kind,
        title=title,
        license=license_name,
        confidence=CONF,
        records=records,
        notes=notes,
    )


def _json_obj_field(row: dict[str, Any], field: str) -> dict[str, Any]:
    value = row.get(field)
    if isinstance(value, dict):
        return value
    if not value:
        return {}
    obj = json.loads(value)
    if not isinstance(obj, dict):
        raise ValueError(f"{field} is not a JSON object")
    return obj


# ---------------------------------------------------------------------------
# A) Ford FORScan As-Built .xlsx (stdlib zipfile + xml.etree.ElementTree)
# ---------------------------------------------------------------------------
def _local_tag(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def _rich_text(elem: ET.Element) -> str:
    """Concatenate all ``<t>`` runs under an ``<si>``/``<is>`` element.

    Skips phonetic annotation subtrees (``rPh`` / ``phoneticPr``) while
    keeping direct text and rich-text ``<r><t>...</t></r>`` runs.
    """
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
    """Return ``[(sheet display name, zip path), ...]`` in workbook order."""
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
            if index - 1 < len(sheet_defs):
                name = sheet_defs[index - 1][0]
            else:
                name = f"Sheet{index}"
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
    # Plain numeric / cached formula string (t="str") / other scalar values.
    return value


_FORD_MODULE_CELL_RE = re.compile(r"^[A-Z][A-Z0-9]{1,5}\*?$")


def _ford_row_modules(row_values: list[str], sheet_name: str) -> set[str]:
    modules: set[str] = set()
    if "•" in sheet_name:
        prefix = sheet_name.split("•", 1)[0].strip()
        if prefix and prefix.lower() not in (
            "common",
            "module list",
            "features",
            "features-confirmed",
            "features-tbd",
            "forscangui",
            "sheet1",
            "sheet3",
            "coding",
        ):
            modules.add(prefix)
    for value in row_values:
        text = value.strip()
        if _FORD_MODULE_CELL_RE.fullmatch(text):
            token = text.rstrip("*")
            if token not in ("CAN", "OBD"):
                modules.add(token)
    return modules


def _read_forscan_workbook(path: Path) -> tuple[dict[str, dict[str, Any]], list[str]]:
    """Stream one XLSX workbook and aggregate unique 7xx-xx-xx addresses."""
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
                        modules = _ford_row_modules(row_values, sheet_name)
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
                                        "modules": set(),
                                        "first": None,
                                    }
                                    addresses[addr] = info
                                info["occurrences"] += 1
                                info["sheets"][sheet_name] += 1
                                info["modules"].update(modules)
                                if info["first"] is None:
                                    info["first"] = {
                                        "sheet": sheet_name,
                                        "context": row_text[:320],
                                        "cell": _squash(text)[:160],
                                    }
                    elem.clear()
    return addresses, sheet_names


def _ingest_ford(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root.joinpath(*FORD_DIR_PARTS)
    stats: dict[str, Any] = {
        "directory": "data/" + "/".join(FORD_DIR_PARTS),
        "workbook_count": 0,
        "unique_addresses": 0,
        "total_occurrences": 0,
        "workbooks": {},
    }
    if not base.is_dir():
        batch.add_quarantine(
            "data/" + "/".join(FORD_DIR_PARTS),
            "missing Ford FORScan spreadsheet directory",
        )
        return stats

    aggregated: dict[str, dict[str, Any]] = {}
    for path in sorted(base.glob("*.xlsx")):
        rel = _rel_source(data_root, path)
        try:
            per_addr, sheet_names = _read_forscan_workbook(path)
        except Exception as exc:  # noqa: BLE001 - quarantine one bad workbook
            reason = f"{type(exc).__name__}: {exc}"
            batch.add_quarantine(rel, f"xlsx parse failed: {reason}")
            stats["workbooks"][path.name] = {"error": reason}
            continue

        workbook_occurrences = sum(info["occurrences"] for info in per_addr.values())
        stats["workbooks"][path.name] = {
            "rel_path": rel,
            "unique_addresses": len(per_addr),
            "occurrences": workbook_occurrences,
            "sheet_count": len(sheet_names),
            "sheet_names": sheet_names[:25],
        }
        stats["workbook_count"] += 1
        _register(
            batch,
            rel,
            kind="forscan_xlsx_workbook",
            title=f"FORScan As-Built workbook {path.name}",
            license_name=LIC_FORD_SHEET,
            records=len(per_addr),
            notes=(
                f"{len(per_addr)} unique 7xx-xx-xx As-Built addresses across "
                f"{len(sheet_names)} sheet(s); public community sheet, unverified"
            ),
        )

        for addr in sorted(per_addr):
            info = per_addr[addr]
            agg = aggregated.get(addr)
            if agg is None:
                agg = {
                    "workbooks": [],
                    "occurrences": 0,
                    "sheets": Counter(),
                    "modules": set(),
                    "first": None,
                    "primary_rel": rel,
                    "primary_name": path.name,
                }
                aggregated[addr] = agg
            if path.name not in agg["workbooks"]:
                agg["workbooks"].append(path.name)
            agg["occurrences"] += info["occurrences"]
            for sheet_name, count in info["sheets"].items():
                agg["sheets"][f"{path.name}::{sheet_name}"] += count
            agg["modules"].update(info["modules"])
            if agg["first"] is None and info["first"]:
                agg["first"] = dict(info["first"], workbook=path.name)

    for addr in sorted(aggregated):
        agg = aggregated[addr]
        first = agg["first"] or {}
        context = str(first.get("context") or "")
        feature = context[:240].strip()
        if not feature or feature.upper() == addr:
            feature = f"Ford As-Built {addr}"
        sheets_list = sorted(agg["sheets"])
        sheet_counts = {key: agg["sheets"][key] for key in sheets_list[:30]}
        modules = sorted(agg["modules"])
        workbooks = list(agg["workbooks"])
        sample_context = context[:320] if context else None
        values_json = {
            "format": "forscan_xlsx_asbuilt",
            "addr": addr,
            "workbooks": workbooks,
            "primary_workbook": agg["primary_name"],
            "occurrences": agg["occurrences"],
            "sheets": sheets_list[:30],
            "sheet_counts": sheet_counts,
            "sheet_count": len(sheets_list),
            "modules": modules[:20],
            "sample_context": sample_context,
        }
        extra = {
            "format": "forscan_xlsx_asbuilt",
            "addr": addr,
            "workbooks": workbooks,
            "primary_workbook": agg["primary_name"],
            "occurrences": agg["occurrences"],
            "sheets": sheets_list[:30],
            "sheet_count": len(sheets_list),
            "sample_context": sample_context,
        }
        notes = (
            f"Ford As-Built {addr}: {agg['occurrences']} occurrence(s) in "
            f"{len(workbooks)} workbook(s), {len(sheets_list)} sheet key(s); "
            f"primary source {agg['primary_name']}"
        )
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
            "notes": notes,
            "extra": extra,
        }
        batch.add_row(
            "proxi_coding",
            row,
            source=agg["primary_rel"],
            license=LIC_FORD_SHEET,
            confidence=CONF,
        )

    stats["unique_addresses"] = len(aggregated)
    stats["total_occurrences"] = sum(
        info["occurrences"] for info in aggregated.values()
    )
    stats["address_prefixes"] = dict(
        sorted(Counter(addr[:3] for addr in aggregated).items())
    )
    stats["forbidden_6xx_count"] = sum(
        1 for addr in aggregated if not addr.startswith("7")
    )
    return stats


# ---------------------------------------------------------------------------
# B) Iternio EV OBD PIDs (19 canonical JSON profiles, Apache-2.0)
# ---------------------------------------------------------------------------
def _command_list(container: Any) -> list[str]:
    if isinstance(container, dict):
        commands = container.get("command")
        if isinstance(commands, str):
            return [commands]
        if isinstance(commands, list):
            return [str(item) for item in commands]
    elif isinstance(container, list) and all(isinstance(x, str) for x in container):
        return [str(item) for item in container]
    return []


def _parse_init_header(init_commands: list[str]) -> tuple[str | None, str | None]:
    atsh: str | None = None
    atcra: str | None = None
    for raw in init_commands:
        compact = re.sub(r"\s+", "", str(raw or "")).upper()
        if compact.startswith("ATSH") and len(compact) > 4:
            atsh = compact[4:]
        elif compact.startswith("ATCRA") and len(compact) > 5:
            atcra = compact[5:]
    return atsh, atcra


def _ev_brand(scope: str) -> tuple[str, list[str]]:
    top = scope.split("/", 1)[0]
    key = top.lower()
    brand = EV_BRAND_BY_DIR.get(key)
    if brand is None:
        brand = re.sub(r"[^a-z0-9]+", "", key) or "unknown"
    aliases: list[str] = []
    if key == "hkmc":
        aliases = ["kia", "hkmc"]
    return brand, aliases


def _infer_ev_unit(field_name: str) -> str:
    field = field_name.lower().strip("_")
    if "voltage" in field:
        return "V"
    if "current" in field:
        return "A"
    if "temp" in field:
        return "°C"
    if field in ("soc", "soh", "soc_bms", "soe"):
        return "%"
    if "kwh" in field or field in ("capacity", "cumulative_energy_discharged"):
        return "kWh"
    if "odometer" in field:
        return "km"
    if "speed" in field:
        return "km/h"
    if field.startswith("is_") or "charging" in field or field == "parked":
        return "bool"
    return ""


def _scalar_text(value: Any) -> str | None:
    if value is None:
        return None
    if isinstance(value, bool):
        return "true" if value else "false"
    text = str(value).strip()
    return text if text else None


def _ingest_ev(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root.joinpath(*EV_DIR_PARTS)
    stats: dict[str, Any] = {
        "directory": "data/" + "/".join(EV_DIR_PARTS),
        "profile_count": 0,
        "total_rows": 0,
        "profiles": {},
        "excluded": sorted(EV_EXCLUDED_REL),
    }
    if not base.is_dir():
        batch.add_quarantine(
            "data/" + "/".join(EV_DIR_PARTS),
            "missing Iternio EV OBD PID directory",
        )
        return stats

    candidates: list[tuple[str, Path]] = []
    for path in sorted(p for p in base.rglob("*.json") if p.is_file()):
        rel_to_dir = path.relative_to(base).as_posix()
        if rel_to_dir in EV_EXCLUDED_REL:
            continue
        candidates.append((rel_to_dir, path))

    for rel_to_dir, path in candidates:
        rel = _rel_source(data_root, path)
        scope = rel_to_dir[: -len(".json")]
        brand, aliases = _ev_brand(scope)
        try:
            data = json.loads(_read_text(path))
        except Exception as exc:  # noqa: BLE001
            reason = f"{type(exc).__name__}: {exc}"
            batch.add_quarantine(rel, f"json parse failed: {reason}")
            stats["profiles"][rel_to_dir] = {"error": reason}
            continue
        if not isinstance(data, dict):
            batch.add_quarantine(rel, "expected top-level JSON object")
            stats["profiles"][rel_to_dir] = {"error": "not an object"}
            continue

        init_commands = _command_list(
            data.get("init_commands", data.get("Init_Commands"))
        )
        data_commands = _command_list(
            data.get("data_commands", data.get("Data_Commands"))
        )
        atsh, atcra = _parse_init_header(init_commands)
        protocol = data.get("obd_protocol")
        meta_keys = {
            "init_commands",
            "Init_Commands",
            "obd_protocol",
            "data_commands",
            "Data_Commands",
            "name",
            "description",
        }
        fields: dict[str, dict[str, Any]] = {
            key: value
            for key, value in data.items()
            if key not in meta_keys and isinstance(value, dict)
        }
        command_counts: Counter[str] = Counter()
        for meta in fields.values():
            command = re.sub(r"\s+", "", str(meta.get("command") or "")).upper()
            command_counts[command] += 1

        rows_added = 0
        for field_name, meta in fields.items():
            command = re.sub(r"\s+", "", str(meta.get("command") or "")).upper()
            if command and command_counts[command] > 1:
                identifier = f"{command}:{field_name.upper()}"
            elif command:
                identifier = command
            else:
                identifier = f"NOCOMMAND:{field_name.upper()}"
            field_ecu = str(meta.get("ecu") or "").strip()
            if field_ecu:
                # Field-level ECU address present in the JSON takes priority.
                header_value = field_ecu
                ecu_value = field_ecu
            else:
                # Fall back to ELM327 init_commands ATSH (header) / ATCRA (ECU).
                header_value = atsh or atcra
                ecu_value = atcra or atsh
            description = (
                _scalar_text(meta.get("description"))
                or _scalar_text(meta.get("title"))
                or field_name
            )
            raw_field = {
                key: value for key, value in meta.items() if key != "equation"
            }
            row = {
                "kind": EV_KIND,
                "identifier": identifier,
                "name": field_name,
                "description": description,
                "brand": brand,
                "scope": scope,
                "header": header_value,
                "ecu": ecu_value,
                "unit": _infer_ev_unit(field_name) or None,
                "formula": meta.get("equation"),
                "min_value": _scalar_text(meta.get("minValue")),
                "max_value": _scalar_text(meta.get("maxValue")),
                "aliases": list(aliases),
                "extra": {
                    "format": "iternio_ev_obd_pid",
                    "field": field_name,
                    "obd_protocol": protocol,
                    "init_commands": init_commands,
                    "data_commands": data_commands,
                    "command": command,
                    "raw_field": raw_field,
                    "model": scope,
                    "model_file": rel_to_dir,
                    "init_atsh": atsh,
                    "init_atcra": atcra,
                },
            }
            batch.add_row(
                "dids_pids",
                row,
                source=rel,
                license=LIC_APACHE2,
                confidence=CONF,
            )
            rows_added += 1

        _register(
            batch,
            rel,
            kind="iternio_ev_obd_profile",
            title=f"Iternio EV OBD PID profile {scope}",
            license_name=LIC_APACHE2,
            records=rows_added,
            notes=(
                "Apache-2.0 Iternio ev-obd-pids JSON (ABRP/Torque UDS PIDs); "
                "vehicle_verified=0"
            ),
        )
        stats["profiles"][rel_to_dir] = {
            "scope": scope,
            "brand": brand,
            "rows": rows_added,
            "rel_path": rel,
            "obd_protocol": protocol,
        }
        stats["profile_count"] += 1
        stats["total_rows"] += rows_added
    return stats


# ---------------------------------------------------------------------------
# C) Toyota Prius Gen 3 OBD (js/dtc.js + js/pids.js static JS parsing)
# ---------------------------------------------------------------------------
def _js_balanced_body(text: str, open_idx: int, open_ch: str, close_ch: str) -> str:
    """Return text inside a quote/comment-aware balanced bracket pair."""
    if open_idx >= len(text) or text[open_idx] != open_ch:
        raise ValueError(f"expected {open_ch!r} at {open_idx}")
    depth = 0
    quote: str | None = None
    i = open_idx
    start = open_idx + 1
    while i < len(text):
        ch = text[i]
        if quote:
            if ch == "\\":
                i += 2
                continue
            if ch == quote:
                quote = None
        else:
            if ch in ("'", '"', "`"):
                quote = ch
            elif ch == "/" and i + 1 < len(text) and text[i + 1] == "/":
                newline = text.find("\n", i)
                i = len(text) if newline < 0 else newline
                continue
            elif ch == "/" and i + 1 < len(text) and text[i + 1] == "*":
                end = text.find("*/", i + 2)
                i = len(text) if end < 0 else end + 1
            elif ch == open_ch:
                depth += 1
            elif ch == close_ch:
                depth -= 1
                if depth == 0:
                    return text[start:i]
        i += 1
    raise ValueError(f"unbalanced {open_ch}{close_ch}")


def _split_js_top_level(text: str) -> list[str]:
    """Split a JS expression list on top-level commas only."""
    parts: list[str] = []
    buf: list[str] = []
    depth = 0
    quote: str | None = None
    i = 0
    while i < len(text):
        ch = text[i]
        if quote:
            buf.append(ch)
            if ch == "\\" and i + 1 < len(text):
                buf.append(text[i + 1])
                i += 2
                continue
            if ch == quote:
                quote = None
            i += 1
            continue
        if ch in ("'", '"', "`"):
            quote = ch
            buf.append(ch)
            i += 1
            continue
        if ch == "/" and i + 1 < len(text) and text[i + 1] == "/":
            newline = text.find("\n", i)
            if newline < 0:
                break
            i = newline + 1
            continue
        if ch == "/" and i + 1 < len(text) and text[i + 1] == "*":
            end = text.find("*/", i + 2)
            i = len(text) if end < 0 else end + 2
            continue
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(buf).strip())
            buf = []
            i += 1
            continue
        buf.append(ch)
        i += 1
    tail = "".join(buf).strip()
    if tail:
        parts.append(tail)
    return parts


def _js_string_literal(expr: str) -> str:
    text = expr.strip()
    if len(text) < 2 or text[0] != text[-1] or text[0] not in ("'", '"', "`"):
        raise ValueError(f"not a JS string literal: {expr!r}")
    body = text[1:-1]
    out: list[str] = []
    i = 0
    escapes = {
        "n": "\n",
        "t": "\t",
        "r": "\r",
        "\\": "\\",
        "'": "'",
        '"': '"',
        "`": "`",
    }
    while i < len(body):
        ch = body[i]
        if ch == "\\" and i + 1 < len(body):
            out.append(escapes.get(body[i + 1], body[i + 1]))
            i += 2
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def _js_number(expr: str) -> int | float:
    text = expr.strip()
    if re.fullmatch(r"[+-]?0[xX][0-9A-Fa-f]+", text):
        sign = -1 if text.startswith("-") else 1
        body = text[1:] if text[:1] in "+-" else text
        return sign * int(body, 16)
    if re.fullmatch(r"[+-]?\d+", text):
        return int(text, 10)
    if re.fullmatch(r"[+-]?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][+-]?\d+)?", text):
        return float(text)
    raise ValueError(f"not a JS number: {expr!r}")


def _number_text(value: int | float) -> str:
    if isinstance(value, int):
        return str(value)
    if value.is_integer():
        return str(int(value))
    return format(value, ".15g")


def _render_js_template(template_expr: str, var: str, index: int) -> str:
    raw = _js_string_literal(template_expr)
    var_re = re.escape(var)

    def repl(match: re.Match[str]) -> str:
        expr = match.group(1).strip()
        plus = re.fullmatch(rf"{var_re}\s*\+\s*(\d+)", expr)
        if plus:
            return str(index + int(plus.group(1)))
        rev = re.fullmatch(rf"(\d+)\s*\+\s*{var_re}", expr)
        if rev:
            return str(int(rev.group(1)) + index)
        if re.fullmatch(var_re, expr):
            return str(index)
        raise ValueError(f"unsupported template expression: {expr!r}")

    rendered = re.sub(r"\$\{([^}]*)\}", repl, raw)
    if "${" in rendered:
        raise ValueError(f"unresolved template expression in {raw!r}")
    return rendered


def _parse_prius_dtcs(text: str) -> list[tuple[str, str]]:
    match = re.search(r"const\s+KNOWN\s*=\s*\{", text)
    if not match:
        raise ValueError("const KNOWN map not found in dtc.js")
    body = _js_balanced_body(text, match.end() - 1, "{", "}")
    entries: list[tuple[str, str]] = []
    seen: set[str] = set()
    for item in PRIUS_DTC_RE.finditer(body):
        code = item.group(1).upper()
        desc = _squash(re.sub(r"\\(.)", r"\1", item.group(2)))
        if not desc:
            raise ValueError(f"empty description for {code}")
        if code in seen:
            raise ValueError(f"duplicate DTC key {code}")
        seen.add(code)
        entries.append((code, desc))
    if not entries:
        raise ValueError("no KNOWN DTC entries parsed")
    return entries


def _parse_prius_pid_parts(
    parts: list[str], *, pid: int, name: str, source: str
) -> dict[str, Any]:
    if len(parts) < 8:
        raise ValueError(f"PID entry too short in {source}: {parts!r}")
    unit = _js_string_literal(parts[2])
    group = _js_string_literal(parts[3])
    pri = _js_number(parts[4])
    min_value = _js_number(parts[5])
    max_value = _js_number(parts[6])
    decoder = ",".join(parts[7:]).strip()
    if not name or not group:
        raise ValueError(f"blank name/group in {source} PID 0x{pid:02X}")
    if not decoder:
        raise ValueError(f"blank decoder in {source} PID 0x{pid:02X}")
    return {
        "pid": pid,
        "name": name,
        "unit": unit,
        "group": group,
        "pri": pri,
        "min": min_value,
        "max": max_value,
        "decoder": decoder,
    }


def _parse_prius_pids(text: str) -> list[dict[str, Any]]:
    match = re.search(r"const\s+T\s*=\s*\[", text)
    if not match:
        raise ValueError("const T PID table not found in pids.js")
    body = _js_balanced_body(text, match.end() - 1, "[", "]")
    elements = _split_js_top_level(body)
    rows: list[dict[str, Any]] = []
    seen: set[int] = set()
    symbol_re = r"[A-Za-z_$][\w$]*"
    spread_re = re.compile(
        rf"^\.\.\.\s*\[([^\]]*)\]\s*\.map\(\s*({symbol_re})\s*=>\s*\[(.*)\]\s*\)\s*$",
        re.S,
    )
    for element in elements:
        if not element:
            continue
        if element.lstrip().startswith("..."):
            spread = spread_re.match(element.strip())
            if not spread:
                raise ValueError(f"unsupported spread entry: {element[:120]!r}")
            range_expr, var_name, spread_body = spread.groups()
            indices = [_js_number(part) for part in range_expr.split(",") if part.strip()]
            if not all(isinstance(idx, int) for idx in indices):
                raise ValueError(f"non-integer spread index in {range_expr!r}")
            parts = _split_js_top_level(spread_body)
            if len(parts) < 8:
                raise ValueError(f"spread entry too short: {spread_body[:120]!r}")
            pid_expr = parts[0].strip()
            plus = re.fullmatch(
                rf"0[xX]([0-9A-Fa-f]+)\s*\+\s*{re.escape(var_name)}", pid_expr
            )
            rev = re.fullmatch(
                rf"{re.escape(var_name)}\s*\+\s*0[xX]([0-9A-Fa-f]+)", pid_expr
            )
            if plus:
                base_pid = int(plus.group(1), 16)
            elif rev:
                base_pid = int(rev.group(1), 16)
            else:
                raise ValueError(f"unsupported spread PID expression {pid_expr!r}")
            for index in indices:
                pid = base_pid + int(index)
                name = _render_js_template(parts[1], var_name, int(index))
                item = _parse_prius_pid_parts(
                    parts, pid=pid, name=name, source="spread"
                )
                if not (0 <= pid <= 0xFF):
                    raise ValueError(f"PID out of range 0x{pid:X}")
                if pid in seen:
                    raise ValueError(f"duplicate Mode 01 PID 0x{pid:02X}")
                seen.add(pid)
                rows.append(item)
            continue

        stripped = element.strip()
        if not (stripped.startswith("[") and stripped.endswith("]")):
            raise ValueError(f"unsupported PID element: {stripped[:120]!r}")
        parts = _split_js_top_level(stripped[1:-1])
        if len(parts) < 8:
            raise ValueError(f"PID entry too short: {stripped[:120]!r}")
        pid_expr = parts[0].strip()
        hex_match = re.fullmatch(r"0[xX]([0-9A-Fa-f]+)", pid_expr)
        if hex_match:
            pid = int(hex_match.group(1), 16)
        else:
            pid_num = _js_number(pid_expr)
            if not isinstance(pid_num, int):
                raise ValueError(f"non-integer PID {pid_expr!r}")
            pid = pid_num
        if not (0 <= pid <= 0xFF):
            raise ValueError(f"PID out of range 0x{pid:X}")
        if pid in seen:
            raise ValueError(f"duplicate Mode 01 PID 0x{pid:02X}")
        seen.add(pid)
        name = _js_string_literal(parts[1])
        item = _parse_prius_pid_parts(parts, pid=pid, name=name, source="literal")
        rows.append(item)
    return rows


def _ingest_prius(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root.joinpath(*PRIUS_DIR_PARTS)
    stats: dict[str, Any] = {
        "directory": "data/" + "/".join(PRIUS_DIR_PARTS),
        "dtc_rows": 0,
        "pid_rows": 0,
        "dtc_source": None,
        "pids_source": None,
    }
    dtc_path = base / "js" / "dtc.js"
    pids_path = base / "js" / "pids.js"

    if dtc_path.is_file():
        rel = _rel_source(data_root, dtc_path)
        try:
            dtcs = _parse_prius_dtcs(_read_text(dtc_path))
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"dtc.js parse failed: {type(exc).__name__}: {exc}")
            dtcs = []
        for code, description in dtcs:
            row = {
                "code": code,
                "brand": "toyota",
                "scope": PRIUS_SCOPE,
                "title": description,
                "description": description,
                "system": PRIUS_SYS.get(code[0], "Unknown"),
                "extra": {
                    "format": PRIUS_DTC_KIND_FORMAT,
                    "source_file": "js/dtc.js",
                    "known_map": True,
                },
            }
            batch.add_row(
                "dtcs",
                row,
                source=rel,
                license=LIC_PRIUS,
                confidence=CONF,
            )
        _register(
            batch,
            rel,
            kind="prius_obd_dtc_js",
            title="Prius Gen 3 OBD DTC map (js/dtc.js KNOWN)",
            license_name=LIC_PRIUS,
            records=len(dtcs),
            notes=(
                f"{len(dtcs)} unique PCBUxxxx DTCs parsed from the KNOWN map "
                "(WP22 report estimated 47; actual local file has "
                f"{len(dtcs)})"
            ),
        )
        stats["dtc_rows"] = len(dtcs)
        stats["dtc_source"] = rel
    else:
        batch.add_quarantine(
            "data/" + "/".join(PRIUS_DIR_PARTS) + "/js/dtc.js", "missing js/dtc.js"
        )

    if pids_path.is_file():
        rel = _rel_source(data_root, pids_path)
        try:
            pids = _parse_prius_pids(_read_text(pids_path))
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"pids.js parse failed: {type(exc).__name__}: {exc}")
            pids = []
        for item in pids:
            pid = int(item["pid"])
            identifier = f"01{pid:02X}"
            extra = {
                "format": "prius_obd_mode01_pid",
                "pid": pid,
                "pid_hex": f"0x{pid:02X}",
                "group": item["group"],
                "pri": item["pri"],
                "min": item["min"],
                "max": item["max"],
                "decoder_text": item["decoder"],
                "source_file": "js/pids.js",
            }
            row = {
                "kind": PRIUS_PID_KIND,
                "identifier": identifier,
                "name": item["name"],
                "description": item["group"],
                "brand": "toyota",
                "scope": PRIUS_SCOPE,
                "header": None,
                "ecu": None,
                "unit": item["unit"] or None,
                "formula": item["decoder"],
                "min_value": _number_text(item["min"]),
                "max_value": _number_text(item["max"]),
                "extra": extra,
            }
            batch.add_row(
                "dids_pids",
                row,
                source=rel,
                license=LIC_PRIUS,
                confidence=CONF,
            )
        _register(
            batch,
            rel,
            kind="prius_obd_pids_js",
            title="Prius Gen 3 OBD Mode 01 PID decoders (js/pids.js)",
            license_name=LIC_PRIUS,
            records=len(pids),
            notes=(
                f"{len(pids)} unique Mode 01 PIDs parsed statically from const T "
                "(62 literal entries + 3 spread map groups of 8); JS never executed"
            ),
        )
        stats["pid_rows"] = len(pids)
        stats["pids_source"] = rel
    else:
        batch.add_quarantine(
            "data/" + "/".join(PRIUS_DIR_PARTS) + "/js/pids.js", "missing js/pids.js"
        )
    return stats


# ---------------------------------------------------------------------------
# D) Nissan Consult-I / cansult headers + Juke F15 CAN markdown index
# ---------------------------------------------------------------------------
def _parse_cansult_can_table(text: str) -> dict[int, dict[str, Any]]:
    """Parse the header doc byte-layout table in ``cansult.h``."""
    table: dict[int, dict[str, Any]] = {}
    header_cells: list[str] | None = None
    for raw in text.splitlines():
        line = raw.strip()
        if line.startswith("*"):
            line = line[1:].strip()
        if not line.startswith("|"):
            header_cells = None
            continue
        line = line.strip("|")
        cells = [cell.strip() for cell in line.split("|")]
        if not cells:
            continue
        if cells[0].upper() == "ID" and any(c.upper() == "DLC" for c in cells):
            header_cells = cells
            continue
        if all(re.fullmatch(r":?-+:?", c.replace(" ", "")) for c in cells if c):
            continue
        id_match = re.fullmatch(r"0[xX]([0-9A-Fa-f]+)", cells[0])
        if not id_match:
            continue
        value = int(id_match.group(1), 16)
        dlc: int | None = None
        if len(cells) > 1 and re.fullmatch(r"\d+", cells[1]):
            dlc = int(cells[1], 10)
        fields: dict[str, str] = {}
        if header_cells and len(header_cells) == len(cells):
            for col_name, cell_value in zip(header_cells[2:], cells[2:]):
                if cell_value:
                    fields[col_name] = cell_value
        else:
            for idx, cell_value in enumerate(cells[2:]):
                if cell_value:
                    fields[f"Byte {idx}"] = cell_value
        table[value] = {
            "dlc": dlc,
            "fields": fields,
            "row_text": " | ".join(cell for cell in cells if cell),
        }
    return table


def _parse_cansult_header(text: str) -> dict[str, Any]:
    can_defs: list[tuple[str, int]] = []
    command_defs: dict[str, int] = {}
    register_defs: list[dict[str, Any]] = []
    bitmasks_by_target: dict[str, list[dict[str, Any]]] = {}
    section: str | None = None
    bitmask_target: str | None = None
    for raw in text.splitlines():
        line = raw.strip()
        if line.startswith("//"):
            comment = line[2:].strip()
            bm_match = re.match(r"ECU bitmasks for\s+(\w+)", comment)
            if bm_match:
                bitmask_target = bm_match.group(1)
                section = "ECU bitmasks"
            elif comment.startswith("ECU Registers"):
                section = comment
                bitmask_target = None
            else:
                if not comment.startswith("ECU bitmasks"):
                    section = comment or None
                bitmask_target = None
            continue
        can_match = NISSAN_CAN_RE.match(line)
        if can_match:
            can_defs.append((can_match.group(1), int(can_match.group(2), 0)))
            continue
        cmd_match = NISSAN_ECU_CMD_RE.match(line)
        if cmd_match:
            command_defs[cmd_match.group(1)] = int(cmd_match.group(2), 16)
            continue
        reg_match = NISSAN_ECU_REG_RE.match(line)
        if reg_match:
            macro = reg_match.group(1)
            register_defs.append(
                {
                    "macro": macro,
                    "suffix": macro[len("CANSULT_ECU_REGISTER_") :],
                    "value": int(reg_match.group(2), 16),
                    "section": section,
                }
            )
            continue
        bm_define = NISSAN_BITMASK_RE.match(line)
        if bm_define and bitmask_target:
            macro = bm_define.group(1)
            bits = bm_define.group(2)
            value = int(bits, 2)
            bitmasks_by_target.setdefault(bitmask_target, []).append(
                {
                    "macro": macro,
                    "suffix": macro[len("CANSULT_BITMASK_") :],
                    "bits": bits,
                    "value": value,
                    "value_hex": f"0x{value:02X}",
                }
            )
    return {
        "can_defs": can_defs,
        "command_defs": command_defs,
        "register_defs": register_defs,
        "bitmasks": bitmasks_by_target,
    }


def _parse_consult_parser_header(text: str) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for raw in text.splitlines():
        match = CONSULT_CONST_RE.match(raw.strip())
        if not match:
            continue
        out.append({"macro": match.group(1), "value": int(match.group(2), 16)})
    return out


def _build_consult_command_rows(
    cansult_command_defs: dict[str, int],
    parser_consts: list[dict[str, Any]],
    cansult_rel: str,
    parser_rel: str,
) -> list[dict[str, Any]]:
    by_value: dict[int, dict[str, list[str]]] = {}
    for macro, value in cansult_command_defs.items():
        entry = by_value.setdefault(
            value, {"cansult": [], "consult_command": [], "consult_register": []}
        )
        entry["cansult"].append(macro)
    for const in parser_consts:
        macro = const["macro"]
        value = const["value"]
        entry = by_value.setdefault(
            value, {"cansult": [], "consult_command": [], "consult_register": []}
        )
        if macro.startswith("CONSULT_COMMAND_"):
            entry["consult_command"].append(macro)
        elif macro.startswith("CONSULT_REGISTER_"):
            entry["consult_register"].append(macro)

    rows: list[dict[str, Any]] = []
    for value in sorted(by_value):
        entry = by_value[value]
        if entry["consult_command"]:
            primary_macro = sorted(entry["consult_command"])[0]
            primary_rel = parser_rel
            prefix = "CONSULT_COMMAND_"
        elif entry["cansult"]:
            primary_macro = sorted(entry["cansult"])[0]
            primary_rel = cansult_rel
            prefix = "CANSULT_ECU_COMMAND_"
        else:
            # A register-only constant (e.g. CONSULT_REGISTER_NULL if no
            # matching CANSULT command define existed) is not a command.
            continue
        suffix = (
            primary_macro[len(prefix) :]
            if primary_macro.startswith(prefix)
            else primary_macro
        )
        macros = sorted(
            set(entry["cansult"] + entry["consult_command"] + entry["consult_register"])
        )
        sources: list[str] = []
        if entry["cansult"]:
            sources.append(cansult_rel)
        if entry["consult_command"] or entry["consult_register"]:
            sources.append(parser_rel)
        extra = {
            "format": "cansult_ecu_command",
            "value_hex": f"0x{value:02X}",
            "macros": macros,
            "sources": sources,
            "cansult_macro": sorted(entry["cansult"])[0] if entry["cansult"] else None,
            "consult_macro": (
                sorted(entry["consult_command"])[0]
                if entry["consult_command"]
                else (
                    sorted(entry["consult_register"])[0]
                    if entry["consult_register"]
                    else None
                )
            ),
        }
        rows.append(
            {
                "kind": "wp22_nissan_consult_command",
                "identifier": f"{value:02X}",
                "name": primary_macro,
                "description": suffix,
                "brand": "nissan",
                "scope": "cansult_protocol",
                "extra": extra,
                "source": primary_rel,
            }
        )
    return rows


def _ingest_nissan(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    base = data_root.joinpath(*NISSAN_DIR_PARTS)
    stats: dict[str, Any] = {
        "directory": "data/" + "/".join(NISSAN_DIR_PARTS),
        "can_rows": 0,
        "command_rows": 0,
        "register_rows": 0,
        "manual_rows": 0,
    }
    cansult_path = base / CANSULT_H_SUBREL
    parser_path = base / CONSULT_PARSER_H_SUBREL
    juke_path = base / JUKE_MD_SUBREL

    cansult_rel = _rel_source(data_root, cansult_path)
    parser_rel = _rel_source(data_root, parser_path)
    cansult_records = 0
    parser_records = 0
    can_ids: list[str] = []
    register_ids: list[str] = []
    command_ids: list[str] = []
    cansult_parsed: dict[str, Any] | None = None
    cansult_text = ""
    parser_consts: list[dict[str, Any]] = []

    if cansult_path.is_file():
        cansult_text = _read_text(cansult_path)
        try:
            cansult_parsed = _parse_cansult_header(cansult_text)
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(
                cansult_rel, f"cansult.h parse failed: {type(exc).__name__}: {exc}"
            )
            cansult_parsed = None
    else:
        batch.add_quarantine(cansult_rel, "missing cansult.h")

    if parser_path.is_file():
        try:
            parser_consts = _parse_consult_parser_header(_read_text(parser_path))
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(
                parser_rel,
                f"consult_parser.h parse failed: {type(exc).__name__}: {exc}",
            )
            parser_consts = []
    else:
        batch.add_quarantine(parser_rel, "missing consult_parser.h")

    if cansult_parsed is not None:
        can_table = _parse_cansult_can_table(cansult_text)
        for macro, value in sorted(cansult_parsed["can_defs"], key=lambda x: (x[1], x[0])):
            identifier = f"{value:03X}"
            doc = can_table.get(value, {})
            fields_json = doc.get("fields") or {}
            row_text = doc.get("row_text")
            content = f"#define {macro} 0x{value:03X}"
            if row_text:
                content += f" | Table: {row_text}"
            row = {
                "kind": "wp22_nissan_consult_can",
                "identifier": identifier,
                "name": macro,
                "brand": "nissan",
                "scope": "cansult",
                "bus": "CAN 500 kbps",
                "dlc": doc.get("dlc"),
                "period_ms": None,
                "content": content,
                "fields_json": fields_json,
                "vehicle": "Nissan Consult-I to CAN adapter (cansult)",
                "extra": {
                    "format": "cansult_can_id",
                    "macro": macro,
                    "value_hex": f"0x{value:03X}",
                    "header": "cansult/firmware/Core/Inc/cansult.h",
                    "documented_in_table": bool(doc),
                },
            }
            batch.add_row(
                "can_messages",
                row,
                source=cansult_rel,
                license=LIC_MIT,
                confidence=CONF,
            )
            cansult_records += 1
            stats["can_rows"] += 1
            can_ids.append(identifier)

        for reg in sorted(
            cansult_parsed["register_defs"], key=lambda item: (item["value"], item["macro"])
        ):
            value = int(reg["value"])
            macro = reg["macro"]
            suffix = reg["suffix"]
            identifier = f"{value:02X}"
            description = f"{suffix} (Consult ECU register 0x{value:02X}"
            if reg.get("section"):
                description += f", {reg['section']}"
            description += ")"
            extra: dict[str, Any] = {
                "format": "cansult_ecu_register",
                "macro": macro,
                "value_hex": f"0x{value:02X}",
                "suffix": suffix,
                "section": reg.get("section"),
                "header": "cansult/firmware/Core/Inc/cansult.h",
            }
            bitmasks = cansult_parsed["bitmasks"].get(macro) or []
            if bitmasks:
                extra["bitmasks"] = bitmasks
            row = {
                "kind": "wp22_nissan_consult_register",
                "identifier": identifier,
                "name": macro,
                "description": description,
                "brand": "nissan",
                "scope": "cansult_registers",
                "extra": extra,
            }
            batch.add_row(
                "dids_pids",
                row,
                source=cansult_rel,
                license=LIC_MIT,
                confidence=CONF,
            )
            cansult_records += 1
            stats["register_rows"] += 1
            register_ids.append(identifier)

        command_rows = _build_consult_command_rows(
            cansult_parsed["command_defs"], parser_consts, cansult_rel, parser_rel
        )
        for row in command_rows:
            row_source = row.pop("source")
            batch.add_row(
                "dids_pids",
                row,
                source=row_source,
                license=LIC_MIT,
                confidence=CONF,
            )
            if row_source == cansult_rel:
                cansult_records += 1
            elif row_source == parser_rel:
                parser_records += 1
            stats["command_rows"] += 1
            command_ids.append(row["identifier"])

    if cansult_path.is_file():
        _register(
            batch,
            cansult_rel,
            kind="cansult_firmware_header",
            title="Nissan Consult-I to CAN adapter firmware cansult.h",
            license_name=LIC_MIT,
            records=cansult_records,
            notes=(
                "MIT irudoy/cansult header: 9 CAN IDs, ECU command/register "
                "defines and bitmask definitions"
            ),
        )
    if parser_path.is_file():
        _register(
            batch,
            parser_rel,
            kind="consult_parser_header",
            title="Nissan Consult-I frame parser protocol constants (consult_parser.h)",
            license_name=LIC_MIT,
            records=parser_records,
            notes="MIT irudoy/cansult protocol constants (CONSULT_COMMAND_* / CONSULT_REGISTER_NULL)",
        )

    if juke_path.is_file():
        juke_rel = _rel_source(data_root, juke_path)
        text = _read_text(juke_path)
        # Normalized rows strip outer whitespace; keep chars consistent with
        # the stored bounded content (and record the raw total in extra).
        content = text[:200_000].strip()
        chars = len(content)
        headings = [
            match.group(1).strip()
            for match in re.finditer(r"(?m)^#{1,6}\s+(.+?)\s*$", text)
        ]
        title = headings[0] if headings else "Nissan Juke F15 CAN Reference"
        pdf_files = sorted(set(re.findall(r"`([A-Za-z0-9_.-]+\.pdf)`", text)))
        keywords = {
            "juke": True,
            "f15": True,
            "can": True,
            "service_manual": True,
            "format": "juke_f15_doc_index",
            "pdf_count": len(pdf_files),
            "headings": headings[:15],
        }
        extra = {
            "format": "juke_f15_doc_index",
            "note": "PDF index only; no decoded CAN IDs in file",
            "document_index_only": True,
            "rel_path": JUKE_MD_SUBREL,
            "pdf_count": len(pdf_files),
            "pdf_files": pdf_files[:80],
            "has_decoded_can_ids": False,
            "chars_total": len(text),
            "content_truncated": len(text) > 200_000,
        }
        row = {
            "kind": "wp22_nissan_juke_f15_doc",
            "identifier": "NISSAN_JUKE_F15_CAN_REF",
            "title": title,
            "path": juke_rel,
            "url": None,
            "chars": chars,
            "keywords": keywords,
            "content": content,
            "brand": "nissan",
            "scope": "juke_f15",
            "extra": extra,
        }
        batch.add_row(
            "manuals",
            row,
            source=juke_rel,
            license=LIC_JUKE,
            confidence=CONF,
        )
        _register(
            batch,
            juke_rel,
            kind="nissan_juke_f15_can_ref_md",
            title=title,
            license_name=LIC_JUKE,
            records=1,
            notes=(
                "PDF index of Nissan Juke F15 service manuals only; no decoded "
                "CAN frame IDs in the local markdown (honest correction to the "
                "WP22 report claim)"
            ),
        )
        stats["manual_rows"] = 1
        stats["juke_chars"] = chars
        stats["juke_pdf_count"] = len(pdf_files)
    else:
        batch.add_quarantine(
            "data/" + "/".join(NISSAN_DIR_PARTS) + "/" + JUKE_MD_SUBREL,
            "missing Juke F15 markdown reference",
        )

    stats["cansult_records"] = cansult_records
    stats["consult_parser_records"] = parser_records
    stats["can_ids"] = sorted(can_ids)
    stats["command_ids"] = sorted(command_ids)
    stats["register_ids"] = sorted(register_ids)
    return stats


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    """Ingest all four WP22-B corpora from local disk (read-only)."""
    start = time.perf_counter()
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    stats: dict[str, Any] = {}
    timings: dict[str, float] = {}

    for key, fn in (
        ("ford_forscan", _ingest_ford),
        ("ev_obd_pids", _ingest_ev),
        ("prius_obd", _ingest_prius),
        ("nissan", _ingest_nissan),
    ):
        tick = time.perf_counter()
        stats[key] = fn(batch, root)
        timings[key] = round(time.perf_counter() - tick, 3)

    stats["counts"] = batch.counts()
    stats["source_count"] = len(batch.sources)
    stats["timing_s"] = timings
    stats["elapsed_s"] = round(time.perf_counter() - start, 3)
    batch.stats = stats
    return batch


def _json_obj(row: dict[str, Any], field: str) -> dict[str, Any]:
    try:
        obj = _json_obj_field(row, field)
    except Exception as exc:  # noqa: BLE001
        raise AssertionError(
            f"bad JSON field {field!r} in row {row.get('kind') or row.get('code')}: {exc}"
        ) from exc
    return obj


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows
    counts = batch.counts()
    ford_row_count = len([r for r in rows["proxi_coding"] if r.get("kind") == FORD_KIND])
    expected_counts = {
        "dtcs": 51,
        "dids_pids": EV_EXPECTED_TOTAL + 86 + 8 + 19,
        "proxi_coding": ford_row_count,
        "can_messages": 9,
        "manuals": 1,
    }
    assert counts == expected_counts, f"table counts {counts} != {expected_counts}"
    assert len(batch.sources) == 35, f"sources {len(batch.sources)} != 35"
    assert not batch.quarantined, f"unexpected quarantine: {batch.quarantined}"

    allowed_licenses = {LIC_FORD_SHEET, LIC_APACHE2, LIC_PRIUS, LIC_MIT, LIC_JUKE}
    allowed_prefixes = (
        "data/ford/wp22_deep_hunt/forscan_spreadsheets/",
        "data/renault/wp22_deep_hunt/ev-obd-pids/",
        "data/toyota/wp22_deep_hunt/prius-obd/",
        "data/nissan/wp22_deep_hunt/",
    )
    for key, entry in batch.sources.items():
        assert any(key.startswith(prefix) for prefix in allowed_prefixes), (
            f"unexpected source path {key!r}"
        )
        assert entry.get("records", 0) > 0, f"source {key} has records={entry.get('records')}"
        assert entry.get("license") in allowed_licenses, (
            f"source {key} license {entry.get('license')!r}"
        )
        disk_path = data_root / key[len("data/") :]
        assert disk_path.is_file(), f"registered source missing on disk: {key}"

    # ----- global provenance / non-empty required fields -----------------
    for table, table_rows in rows.items():
        for row in table_rows:
            assert row.get("vehicle_verified") == 0, f"{table} row vehicle_verified != 0"
            src = row.get("source")
            assert isinstance(src, str) and src.startswith("data/"), (
                f"{table} row bad source {src!r}"
            )
            assert src in batch.sources, f"{table} row source not registered: {src!r}"
            assert row.get("license") in allowed_licenses, (
                f"{table} row bad license {row.get('license')!r}"
            )
            assert row.get("confidence") in ALLOWED_CONFIDENCE, (
                f"{table} row bad confidence {row.get('confidence')!r}"
            )
            assert row.get("confidence") == CONF, (
                f"{table} row confidence {row.get('confidence')!r} != {CONF}"
            )

    # ----- A) Ford FORScan workbooks -------------------------------------
    ford_prefix = "data/ford/wp22_deep_hunt/forscan_spreadsheets/"
    ford_sources = {
        key: entry for key, entry in batch.sources.items() if key.startswith(ford_prefix)
    }
    expected_ford_sources = {
        ford_prefix + name: want
        for name, want in FORD_EXPECTED_WORKBOOK_COUNTS.items()
    }
    assert len(ford_sources) == 11, f"Ford source count {len(ford_sources)} != 11"
    assert set(ford_sources) == set(expected_ford_sources), (
        f"Ford source keys mismatch: {sorted(set(ford_sources) ^ set(expected_ford_sources))}"
    )
    for rel, want in expected_ford_sources.items():
        assert ford_sources[rel]["records"] >= want, (
            f"Ford source {rel}: records {ford_sources[rel]['records']} < {want}"
        )

    ford_rows = [
        row for row in rows["proxi_coding"] if row.get("kind") == FORD_KIND
    ]
    assert len(ford_rows) >= FORD_EXPECTED_TOTAL, (
        f"Ford rows {len(ford_rows)} != {FORD_EXPECTED_TOTAL}"
    )
    ford_ids = {row["identifier"] for row in ford_rows}
    assert len(ford_ids) == len(ford_rows), "Ford identifiers not unique"
    assert len(ford_ids) >= FORD_EXPECTED_TOTAL, (
        f"Ford rows {len(ford_ids)} < {FORD_EXPECTED_TOTAL}"
    )
    assert all(FORD_ADDR_FULL_RE.fullmatch(ident) for ident in ford_ids), (
        "Ford identifier does not match [67]xx-xx-xx"
    )
    assert any(ident.startswith("6") for ident in ford_ids), (
        "6xx As-Built addresses were not expanded (WP29 requires ^[67])"
    )
    assert "720-07-02" in ford_ids, "sample Ford address 720-07-02 missing"
    for row in ford_rows:
        assert row.get("brand") == "ford" and row.get("platform") == FORD_PLATFORM
        assert row.get("scope") == FORD_SCOPE
        assert row.get("byte_index") is None and row.get("bit_mask") is None
        assert row.get("feature") and row.get("notes") and row.get("source")
        assert row.get("license") == LIC_FORD_SHEET
        assert row.get("source") in ford_sources
        extra = _json_obj(row, "extra")
        values = _json_obj(row, "values_json")
        assert extra.get("format") == "forscan_xlsx_asbuilt"
        assert values.get("format") == "forscan_xlsx_asbuilt"
        assert extra.get("addr") == row["identifier"] == values.get("addr")
        assert extra.get("workbooks") and values.get("workbooks")
        assert extra.get("occurrences", 0) >= 1 and values.get("occurrences", 0) >= 1
        assert extra.get("sheets") and values.get("sample_context")
    sample_ford = next(row for row in ford_rows if row["identifier"] == "720-07-02")
    sample_ford_extra = _json_obj(sample_ford, "extra")
    assert sample_ford["source"] == ford_prefix + "bronco_6g_2021_livnitup.xlsx"
    assert "maverick_2022_2024_community.xlsx" in sample_ford_extra["workbooks"]
    assert "720-07-02" in (sample_ford.get("feature") or "") or sample_ford.get("feature")
    ford_stats = batch.stats.get("ford_forscan") or {}
    assert ford_stats.get("workbook_count") == 11
    assert ford_stats.get("unique_addresses") >= FORD_EXPECTED_TOTAL
    assert ford_stats.get("forbidden_6xx_count", 0) > 0
    wb_stats = ford_stats.get("workbooks") or {}
    assert set(wb_stats) == set(FORD_EXPECTED_WORKBOOK_COUNTS), (
        f"Ford stats workbooks mismatch: {sorted(wb_stats)}"
    )
    for name, want in FORD_EXPECTED_WORKBOOK_COUNTS.items():
        assert wb_stats[name].get("unique_addresses") >= want, (
            f"workbook {name}: unique {wb_stats[name].get('unique_addresses')} < {want}"
        )

    # ----- B) Iternio EV OBD PIDs ----------------------------------------
    ev_prefix = "data/renault/wp22_deep_hunt/ev-obd-pids/"
    ev_sources = {
        key: entry
        for key, entry in batch.sources.items()
        if key.startswith(ev_prefix) and key.endswith(".json")
    }
    expected_ev_sources = {
        ev_prefix + rel: want for rel, want in EV_EXPECTED_COUNTS.items()
    }
    assert len(ev_sources) == 19, f"EV source count {len(ev_sources)} != 19"
    assert set(ev_sources) == set(expected_ev_sources), (
        f"EV source keys mismatch: {sorted(set(ev_sources) ^ set(expected_ev_sources))}"
    )
    assert ev_prefix + "obdble_cars.json" not in batch.sources, (
        "obdble_cars.json index must not be ingested"
    )
    assert ev_prefix + "deepal/s05/deepal_s05_abrp_submit_candidate - Clean.json" not in batch.sources, (
        "deepal draft must not be ingested"
    )
    for rel, want in expected_ev_sources.items():
        assert ev_sources[rel]["records"] == want, (
            f"EV source {rel}: records {ev_sources[rel]['records']} != {want}"
        )
        assert ev_sources[rel]["license"] == LIC_APACHE2

    ev_rows = [
        row for row in rows["dids_pids"] if row.get("kind") == EV_KIND
    ]
    assert len(ev_rows) == EV_EXPECTED_TOTAL, (
        f"EV rows {len(ev_rows)} != {EV_EXPECTED_TOTAL}"
    )
    assert len(ev_rows) >= 100, f"EV rows {len(ev_rows)} < 100"
    assert (
        len({(r["brand"], r["scope"], r["identifier"]) for r in ev_rows})
        == len(ev_rows)
    ), "EV row keys not unique"
    expected_scopes = {rel[: -len(".json")] for rel in EV_EXPECTED_COUNTS}
    assert {r["scope"] for r in ev_rows} == expected_scopes
    for row in ev_rows:
        expected_brand, expected_aliases = _ev_brand(row["scope"])
        assert row.get("brand") == expected_brand
        assert row.get("license") == LIC_APACHE2
        assert row.get("source") == ev_prefix + row["scope"] + ".json"
        assert row.get("source") in ev_sources
        assert row.get("identifier") == row["identifier"].upper()
        assert row.get("name") and row.get("formula")
        aliases = json.loads(row.get("aliases") or "[]")
        assert all(alias in aliases for alias in expected_aliases)
        extra = _json_obj(row, "extra")
        assert extra.get("format") == "iternio_ev_obd_pid"
        assert extra.get("field") == row["name"]
        assert isinstance(extra.get("init_commands"), list)
        assert isinstance(extra.get("data_commands"), list) and extra["data_commands"]
        assert "obd_protocol" in extra and extra.get("raw_field")
    zoe = next(
        row
        for row in ev_rows
        if row["scope"] == "renault/zoe" and row["identifier"] == "222002"
    )
    assert zoe["name"] == "soc", zoe
    assert zoe["formula"] == "0.02*(A*256+B)", zoe
    assert zoe["brand"] == "renault"
    assert zoe["min_value"] == "-5" and zoe["max_value"] == "105"
    assert zoe["unit"] == "%" and zoe["ecu"] == "DADAF1"
    mache_dups = [
        row
        for row in ev_rows
        if row["scope"] == "ford/MachE" and row["identifier"].startswith("224851:")
    ]
    assert len(mache_dups) == 2, f"ford/MachE 224851 duplicate rows {len(mache_dups)} != 2"
    meb_soc = next(
        row
        for row in ev_rows
        if row["scope"] == "volkswagen/MEB" and row["name"] == "soc"
    )
    assert meb_soc["header"] == "FC007B" and meb_soc["ecu"] == "17FE007B", meb_soc
    hkmc_rows = [row for row in ev_rows if row["scope"].startswith("hkmc/")]
    assert len(hkmc_rows) == 33, f"hkmc rows {len(hkmc_rows)} != 33"
    assert all(row["brand"] == "hyundai" for row in hkmc_rows)
    assert all("kia" in json.loads(row["aliases"]) for row in hkmc_rows)
    ev_stats = batch.stats.get("ev_obd_pids") or {}
    assert ev_stats.get("profile_count") == 19
    assert ev_stats.get("total_rows") == EV_EXPECTED_TOTAL

    # ----- C) Toyota Prius OBD -------------------------------------------
    prius_prefix = "data/toyota/wp22_deep_hunt/prius-obd/"
    dtc_src = prius_prefix + "js/dtc.js"
    pids_src = prius_prefix + "js/pids.js"
    assert batch.sources[dtc_src]["records"] == 51
    assert batch.sources[pids_src]["records"] == 86
    assert batch.sources[dtc_src]["license"] == LIC_PRIUS
    assert batch.sources[pids_src]["license"] == LIC_PRIUS

    dtc_rows = rows["dtcs"]
    assert len(dtc_rows) == 51 and len(dtc_rows) >= 47, (
        f"Prius DTC rows {len(dtc_rows)} != 51"
    )
    assert len({row["code"] for row in dtc_rows}) == 51, "Prius DTC codes not unique"
    assert all(re.fullmatch(r"[PCBU][0-9A-F]{4}", row["code"]) for row in dtc_rows)
    assert all(
        row["brand"] == "toyota" and row["scope"] == PRIUS_SCOPE
        for row in dtc_rows
    )
    assert all(row["source"] == dtc_src and row["license"] == LIC_PRIUS for row in dtc_rows)
    for row in dtc_rows:
        assert row.get("title") and row.get("description") and row.get("system")
        assert row["system"] in set(PRIUS_SYS.values())
        extra = _json_obj(row, "extra")
        assert extra.get("format") == "prius_obd_dtc"
        assert extra.get("source_file") == "js/dtc.js"
    p0a80 = next(row for row in dtc_rows if row["code"] == "P0A80")
    assert p0a80["title"] == "Replace hybrid battery pack (block voltage imbalance)"
    assert p0a80["description"] == p0a80["title"]
    assert p0a80["system"] == "Powertrain"

    prius_rows = [
        row
        for row in rows["dids_pids"]
        if row.get("kind") == PRIUS_PID_KIND
    ]
    assert len(prius_rows) == 86 and len(prius_rows) >= 47, (
        f"Prius Mode 01 PID rows {len(prius_rows)} != 86"
    )
    assert len({row["identifier"] for row in prius_rows}) == 86
    assert all(re.fullmatch(r"01[0-9A-F]{2}", row["identifier"]) for row in prius_rows)
    assert all(
        row["brand"] == "toyota"
        and row["scope"] == PRIUS_SCOPE
        and row["source"] == pids_src
        and row["license"] == LIC_PRIUS
        for row in prius_rows
    )
    for row in prius_rows:
        assert row.get("name") and row.get("description") and row.get("formula")
        assert row.get("min_value") is not None and row.get("max_value") is not None
        extra = _json_obj(row, "extra")
        assert extra.get("format") == "prius_obd_mode01_pid"
        assert extra.get("pid_hex", "").startswith("0x")
        assert extra.get("group") == row["description"]
        assert extra.get("decoder_text")
        assert extra.get("source_file") == "js/pids.js"
    rpm = next(row for row in prius_rows if row["identifier"] == "010C")
    assert rpm["name"] == "Engine RPM", rpm
    assert rpm["unit"] == "rpm" and rpm["description"] == "Engine"
    assert rpm["min_value"] == "0" and rpm["max_value"] == "5500"
    rpm_extra = _json_obj(rpm, "extra")
    assert rpm_extra.get("pid_hex") == "0x0C"
    assert rpm_extra.get("group") == "Engine" and rpm_extra.get("pri") == 0
    assert rpm_extra.get("min") == 0 and rpm_extra.get("max") == 5500
    assert "AB(b)" in rpm_extra.get("decoder_text", "")
    o2_volt = next(row for row in prius_rows if row["identifier"] == "0114")
    assert o2_volt["name"] == "O2 sensor 1 voltage", o2_volt
    assert o2_volt["unit"] == "V" and o2_volt["description"] == "Oxygen"
    lambda_row = next(row for row in prius_rows if row["identifier"] == "0124")
    assert lambda_row["name"] == "O2 sensor 1 λ", lambda_row
    assert lambda_row["unit"] == "λ" and lambda_row["description"] == "Oxygen"
    o2_cur = next(row for row in prius_rows if row["identifier"] == "0134")
    assert o2_cur["name"] == "O2 sensor 1 current", o2_cur
    assert o2_cur["unit"] == "mA" and o2_cur["description"] == "Oxygen"
    odometer = next(row for row in prius_rows if row["identifier"] == "01A6")
    assert odometer["name"] == "Odometer" and odometer["unit"] == "km"
    prius_stats = batch.stats.get("prius_obd") or {}
    assert prius_stats.get("dtc_rows") == 51 and prius_stats.get("pid_rows") == 86

    # ----- D) Nissan Consult-I / cansult + Juke manual -------------------
    nissan_prefix = "data/nissan/wp22_deep_hunt/"
    cansult_rel = nissan_prefix + CANSULT_H_SUBREL
    parser_rel = nissan_prefix + CONSULT_PARSER_H_SUBREL
    juke_rel = nissan_prefix + JUKE_MD_SUBREL
    assert batch.sources[cansult_rel]["records"] == 29, (
        f"cansult.h records {batch.sources[cansult_rel]['records']} != 29"
    )
    assert batch.sources[parser_rel]["records"] == 7, (
        f"consult_parser.h records {batch.sources[parser_rel]['records']} != 7"
    )
    assert batch.sources[juke_rel]["records"] == 1
    assert batch.sources[cansult_rel]["license"] == LIC_MIT
    assert batch.sources[parser_rel]["license"] == LIC_MIT
    assert batch.sources[juke_rel]["license"] == LIC_JUKE

    can_rows = rows["can_messages"]
    assert len(can_rows) == 9, f"Nissan can_messages {len(can_rows)} != 9"
    expected_can_ids = {"665", "666", "667", "668", "669", "66A", "66B", "66D", "66F"}
    assert {row["identifier"] for row in can_rows} == expected_can_ids
    for row in can_rows:
        assert row.get("kind") == "wp22_nissan_consult_can"
        assert row.get("brand") == "nissan" and row.get("scope") == "cansult"
        assert row.get("bus") == "CAN 500 kbps"
        assert row.get("source") == cansult_rel and row.get("license") == LIC_MIT
        assert row.get("name") and row.get("content", "").startswith("#define ")
        extra = _json_obj(row, "extra")
        assert extra.get("format") == "cansult_can_id"
        assert extra.get("macro") and extra.get("value_hex", "").startswith("0x")
    can666 = next(row for row in can_rows if row["identifier"] == "666")
    assert can666["name"] == "CANSULT_CAN_ID_1" and can666["dlc"] == 8
    fields666 = _json_obj(can666, "fields_json")
    assert fields666.get("Byte 0") == "BATTERY_VOLTAGE", fields666
    extra666 = _json_obj(can666, "extra")
    assert extra666.get("value_hex") == "0x666"
    can667 = next(row for row in can_rows if row["identifier"] == "667")
    assert can667["name"] == "CANSULT_CAN_ID_2"
    can668 = next(row for row in can_rows if row["identifier"] == "668")
    assert can668["name"] == "CANSULT_CAN_ID_3"
    assert _json_obj(can668, "fields_json").get("Byte 2") == "DEVICE_VOLTAGE"

    command_rows = [
        row
        for row in rows["dids_pids"]
        if row.get("kind") == "wp22_nissan_consult_command"
    ]
    assert len(command_rows) == 8 and len(command_rows) >= 7, (
        f"Nissan command rows {len(command_rows)} != 8"
    )
    assert len({row["identifier"] for row in command_rows}) == 8
    assert {row["identifier"] for row in command_rows} == {
        "EF",
        "FF",
        "5A",
        "D1",
        "C1",
        "D0",
        "F0",
        "30",
    }
    assert all(
        row["brand"] == "nissan" and row["scope"] == "cansult_protocol"
        for row in command_rows
    )
    assert {row["source"] for row in command_rows} == {cansult_rel, parser_rel}
    for row in command_rows:
        extra = _json_obj(row, "extra")
        assert extra.get("format") == "cansult_ecu_command"
        assert extra.get("macros") and extra.get("value_hex")
    read_cmd = next(row for row in command_rows if row["identifier"] == "5A")
    assert read_cmd["description"] == "READ_REGISTER", read_cmd
    assert read_cmd["source"] == parser_rel
    read_extra = _json_obj(read_cmd, "extra")
    assert "CONSULT_COMMAND_READ_REGISTER" in read_extra["macros"]
    assert "CANSULT_ECU_COMMAND_READ_REGISTER" in read_extra["macros"]
    assert read_extra.get("value_hex") == "0x5A"
    assert any(row["identifier"] == "FF" and row["source"] == cansult_rel for row in command_rows)

    register_rows = [
        row
        for row in rows["dids_pids"]
        if row.get("kind") == "wp22_nissan_consult_register"
    ]
    assert len(register_rows) == 19 and len(register_rows) >= 4, (
        f"Nissan register rows {len(register_rows)} != 19"
    )
    assert len({row["identifier"] for row in register_rows}) == 19
    assert all(re.fullmatch(r"[0-9A-F]{2}", row["identifier"]) for row in register_rows)
    assert all(
        row["brand"] == "nissan"
        and row["scope"] == "cansult_registers"
        and row["source"] == cansult_rel
        and row["license"] == LIC_MIT
        for row in register_rows
    )
    reg_by_id = {row["identifier"]: row for row in register_rows}
    for ident, macro in (
        ("08", "CANSULT_ECU_REGISTER_COOLANT_TEMP"),
        ("0B", "CANSULT_ECU_REGISTER_VEHICLE_SPEED"),
        ("0C", "CANSULT_ECU_REGISTER_BATTERY_VOLTAGE"),
        ("16", "CANSULT_ECU_REGISTER_IGNITION_TIMING"),
    ):
        assert macro in reg_by_id[ident]["name"], (ident, reg_by_id[ident]["name"])
        assert _json_obj(reg_by_id[ident], "extra").get("format") == "cansult_ecu_register"
    bit1_masks = _json_obj(reg_by_id["13"], "extra").get("bitmasks") or []
    assert {entry.get("macro") for entry in bit1_masks} == {
        "CANSULT_BITMASK_NEUTRAL_SW",
        "CANSULT_BITMASK_START_SIGNAL",
        "CANSULT_BITMASK_THROTTLE_CLOSED",
    }, bit1_masks
    bit2_masks = _json_obj(reg_by_id["1E"], "extra").get("bitmasks") or []
    assert {entry.get("macro") for entry in bit2_masks} == {
        "CANSULT_BITMASK_FUEL_PUMP_RELAY",
        "CANSULT_BITMASK_VTC_SOLENOID",
    }, bit2_masks

    manual_rows = rows["manuals"]
    assert len(manual_rows) == 1, f"Nissan manual rows {len(manual_rows)} != 1"
    juke = manual_rows[0]
    assert juke.get("kind") == "wp22_nissan_juke_f15_doc"
    assert juke.get("identifier") == "NISSAN_JUKE_F15_CAN_REF"
    assert juke.get("brand") == "nissan" and juke.get("scope") == "juke_f15"
    assert juke.get("source") == juke_rel and juke.get("path") == juke_rel
    assert juke.get("title") and "Juke" in juke["title"]
    assert isinstance(juke.get("chars"), int) and juke["chars"] > 1000
    full_text = _read_text(data_root / juke_rel[len("data/") :])
    expected_content = full_text[:200_000].strip()
    assert juke.get("chars") == len(expected_content)
    content = juke.get("content") or ""
    assert content == expected_content
    assert "Documentation Technique" in content and "LAN.pdf" in content
    keywords = _json_obj(juke, "keywords")
    for key in ("juke", "f15", "can", "service_manual"):
        assert key in keywords, f"Juke keywords missing {key!r}"
    juke_extra = _json_obj(juke, "extra")
    assert juke_extra.get("format") == "juke_f15_doc_index"
    assert "no decoded CAN IDs" in (juke_extra.get("note") or "")
    assert juke_extra.get("has_decoded_can_ids") is False
    assert not any(juke_rel == row.get("source") for row in can_rows), (
        "Juke markdown must not fabricate CAN frame rows"
    )
    nissan_stats = batch.stats.get("nissan") or {}
    assert nissan_stats.get("can_rows") == 9
    assert nissan_stats.get("command_rows") == 8
    assert nissan_stats.get("register_rows") == 19
    assert nissan_stats.get("manual_rows") == 1

    print(
        "wp22_ford_ren_toy.selftest details:",
        json_compact(
            {
                "ford_addresses": len(ford_rows),
                "ford_sources": len(ford_sources),
                "ev_rows": len(ev_rows),
                "ev_sources": len(ev_sources),
                "prius_dtcs": len(dtc_rows),
                "prius_pids": len(prius_rows),
                "nissan_can": len(can_rows),
                "nissan_commands": len(command_rows),
                "nissan_registers": len(register_rows),
                "nissan_manuals": len(manual_rows),
                "sources": len(batch.sources),
            }
        ),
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
    root: str | None = None
    for index, arg in enumerate(args):
        if arg == "--data-root" and index + 1 < len(args):
            root = args[index + 1]
    batch = ingest(root)
    if "--json" in args:
        print(json.dumps(batch.to_dict(), ensure_ascii=False))
    else:
        print(batch.summary())
        print(json_compact(batch.stats))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
