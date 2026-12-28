#!/usr/bin/env python3
"""Local bring-your-own (BYO) diagnostic file bridge for OpenLaunch.

Imports user-supplied local ``.odx`` / ``.odx-d`` / ``.odx-c`` / ``.odx-cs`` /
``.odx-v`` / ``.pdx`` / ``.cbf`` / ``.ddb`` / ``.lbl`` files and ASAM
MCD-JSON directories (``mcd-extract`` output) into a unified-schema SQLite
database.  Every row written is provenance-tagged with the local file path
(``source``), a license tag (``user-supplied-local`` by default),
``confidence='imported_unverified'`` and ``vehicle_verified=0``.

Usage::

    python3 -B tools/byo_import.py <file|dir> [--db <sqlite>] [--format auto|odx|mcd-json]
    python3 -B tools/byo_import.py mcd-extract <mcd-json-dir> [--db <sqlite>]
    python3 -B tools/byo_import.py --selftest

Bridges:

* ``.odx`` / ``.odx-d`` / ``.odx-c`` / ``.odx-cs`` / ``.odx-v`` / ``.pdx`` ->
  ODX XML (stdlib ``xml.etree`` / ``zipfile``):
  - ``0x22`` ReadDataByIdentifier -> ``dids_pids`` kind ``odx_did``
  - ``0x2E`` WriteDataByIdentifier -> ``dids_pids`` kind ``odx_write_did``
  - ``0x22 0x0600`` / ``0x2E 0x0600`` VAG long coding -> ``proxi_coding`` kind
    ``odx_long_coding``
  - ``0x2F`` InputOutputControlByIdentifier -> ``routines`` kind
    ``odx_io_control`` (options capture DID + controlParameter 0x00..0x03)
  - ``0x31`` RoutineControl -> ``routines`` kind ``odx_routine`` (options
    capture start/stop/results subfunction and suppressPosRsp bit)
  - ``0x14`` ClearDiagnosticInformation -> ``routines`` kind ``odx_clear_dtc``
  - ODX-V ``LOGICAL-LINK``s -> ``ecus`` kind ``odx_logical_link``
  - ``PROTOCOL`` / ``FUNCTIONAL-GROUP`` layers -> ``ecus`` kind
    ``odx_protocol`` / ``odx_functional_group``
  - ``COMPARAM-SPEC`` / ``COMPARAM-SUBSET`` (``.odx-c`` / ``.odx-cs``) ->
    ``ecus`` metadata + ``dids_pids`` kind ``odx_comparam``
  - DOP / COMPU-METHOD / UNIT scaling -> ``unit`` / ``formula`` columns and
    ``extra`` (value tables, tables, DOP refs)
  - ODX-F flash-only containers -> clean quarantine note
    (``odx_f_flash_container_no_diag_services``) instead of silent 0 rows
* ASAM MCD-JSON directory (``mcd-diag-rs`` / ``mcd-extract`` JSON output):
  ``MWB_*`` -> ``dids_pids`` kind ``mcd_did``, ``ADP_*`` -> ``dids_pids`` kind
  ``mcd_adaptation``, ``VRC_*`` -> ``proxi_coding`` kind ``mcd_long_coding``,
  ``BS_*`` -> ``routines`` kind ``mcd_basic_setting``, ``OT_*`` -> ``routines``
  kind ``mcd_io_control``, ``SVC_*`` -> ``dids_pids`` kind ``mcd_service`` +
  ``routines`` kind ``mcd_clear_dtc`` for ``FAULTCLEAR``, ``DTCDOP_*`` ->
  ``dtcs``, ``routing.json`` -> ``ecus`` kind ``mcd_base_variant`` /
  ``mcd_logical_link``.  All rows keep ``license="user-supplied-local"`` and
  ``vehicle_verified=0``.
* ``.lbl`` -> VCDS label blocks (measurement blocks -> ``dids_pids``,
  adaptation blocks -> ``proxi_coding``).
* ``.cbf`` -> local ``CBFParser`` binary (``CBFPARSER_BIN`` or PATH) or a
  pre-parsed OVD JSON (sibling ``<file>.json`` / ``data/mercedes/cbf_parsed``):
  ecus/patterns/connections -> ``ecus``, services/parameters -> ``dids_pids``,
  dtcs/errors -> ``dtcs``.
* ``.ddb`` -> local MIT ``data/toyota/ddb2cat/ddb2cat.py`` only when the file
  sits in a Techstream ``<region>/DB/`` layout; catalog ``B|``/``P|``/``D|``
  lines -> ``ecus`` / ``dids_pids`` / ``dtcs``.  Standalone ``.ddb`` files are
  skipped with a clear quarantine reason (never fabricated).

Standard-library only.  Never downloads anything and never writes outside the
explicit target SQLite file or temporary self-test directory.
"""

from __future__ import annotations

import argparse
import hashlib
import html as html_lib
import json
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path
from xml.etree import ElementTree as ET

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
DEFAULT_DB = DATA / "openlaunch_unified.sqlite"
CBFPARSER_SRC_DIR = DATA / "mercedes" / "open-vehicle-diag" / "CBFParser"
CBF_PARSED_DIR = DATA / "mercedes" / "cbf_parsed"
DDB2CAT_PARSER = DATA / "toyota" / "ddb2cat" / "ddb2cat.py"
SUPPORTED_EXTS = (
    ".odx",
    ".odx-d",
    ".odx-c",
    ".odx-cs",
    ".odx-v",
    ".pdx",
    ".cbf",
    ".ddb",
    ".lbl",
)
MCD_JSON_PREFIXES = (
    "MWB_",
    "ADP_",
    "VRC_",
    "BS_",
    "OT_",
    "SVC_",
    "DTCDOP_",
    "FF_",
    "PAT_",
)

DEFAULT_LICENSE = "user-supplied-local"
CONFIDENCE = "imported_unverified"
TABLES = ("dids_pids", "dtcs", "ecus", "routines", "proxi_coding")

PROV_DDL = """
    source TEXT NOT NULL,
    sources TEXT NOT NULL DEFAULT '[]',
    license TEXT NOT NULL DEFAULT 'unspecified',
    tier TEXT,
    confidence TEXT NOT NULL CHECK (confidence IN ('oem_manual','multi_source_confirmed','forum_reported','imported_unverified','auto_glossary_tr','generic_sae_tr_backfill')),
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK (vehicle_verified = 0)
"""

SCHEMA_DDL = {
    "dtcs": f"""
        CREATE TABLE IF NOT EXISTS dtcs (
            id INTEGER PRIMARY KEY,
            code TEXT NOT NULL,
            brand TEXT NOT NULL DEFAULT 'generic',
            scope TEXT NOT NULL DEFAULT '',
            title TEXT,
            title_tr TEXT,
            description TEXT,
            description_tr TEXT,
            system TEXT,
            category TEXT,
            severity TEXT,
            aliases TEXT NOT NULL DEFAULT '[]',
            related_codes TEXT NOT NULL DEFAULT '[]',
            extra TEXT NOT NULL DEFAULT '{{}}',
            conflicts TEXT NOT NULL DEFAULT '[]',
            {PROV_DDL},
            UNIQUE (code, brand, scope)
        )
    """,
    "dids_pids": f"""
        CREATE TABLE IF NOT EXISTS dids_pids (
            id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL,
            identifier TEXT NOT NULL,
            name TEXT,
            description TEXT,
            brand TEXT NOT NULL DEFAULT 'generic',
            scope TEXT NOT NULL DEFAULT '',
            header TEXT,
            ecu TEXT,
            unit TEXT,
            formula TEXT,
            min_value TEXT,
            max_value TEXT,
            aliases TEXT NOT NULL DEFAULT '[]',
            extra TEXT NOT NULL DEFAULT '{{}}',
            conflicts TEXT NOT NULL DEFAULT '[]',
            {PROV_DDL},
            UNIQUE (kind, identifier, brand, scope)
        )
    """,
    "proxi_coding": f"""
        CREATE TABLE IF NOT EXISTS proxi_coding (
            id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL,
            identifier TEXT NOT NULL,
            brand TEXT NOT NULL DEFAULT 'generic',
            platform TEXT NOT NULL DEFAULT '',
            scope TEXT NOT NULL DEFAULT '',
            byte_index INTEGER,
            bit_mask TEXT,
            feature TEXT,
            values_json TEXT NOT NULL DEFAULT '{{}}',
            notes TEXT,
            aliases TEXT NOT NULL DEFAULT '[]',
            extra TEXT NOT NULL DEFAULT '{{}}',
            conflicts TEXT NOT NULL DEFAULT '[]',
            {PROV_DDL},
            UNIQUE (kind, identifier, platform, scope)
        )
    """,
    "ecus": f"""
        CREATE TABLE IF NOT EXISTS ecus (
            id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL,
            identifier TEXT NOT NULL,
            name TEXT,
            brand TEXT NOT NULL DEFAULT 'generic',
            scope TEXT NOT NULL DEFAULT '',
            platform TEXT,
            part_number TEXT,
            engine TEXT,
            vehicle TEXT,
            tx_id TEXT,
            rx_id TEXT,
            protocol TEXT,
            keys TEXT NOT NULL DEFAULT '{{}}',
            aliases TEXT NOT NULL DEFAULT '[]',
            extra TEXT NOT NULL DEFAULT '{{}}',
            conflicts TEXT NOT NULL DEFAULT '[]',
            {PROV_DDL},
            UNIQUE (kind, identifier, brand, scope)
        )
    """,
    "routines": f"""
        CREATE TABLE IF NOT EXISTS routines (
            id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL,
            identifier TEXT NOT NULL,
            name TEXT,
            description TEXT,
            ecu TEXT,
            routine_id TEXT,
            options TEXT,
            procedure TEXT,
            brand TEXT NOT NULL DEFAULT 'generic',
            scope TEXT NOT NULL DEFAULT '',
            extra TEXT NOT NULL DEFAULT '{{}}',
            conflicts TEXT NOT NULL DEFAULT '[]',
            {PROV_DDL},
            UNIQUE (kind, identifier, brand, scope)
        )
    """,
}

COLUMNS = {
    "dtcs": [
        "code",
        "brand",
        "scope",
        "title",
        "title_tr",
        "description",
        "description_tr",
        "system",
        "category",
        "severity",
        "aliases",
        "related_codes",
        "extra",
        "conflicts",
        "source",
        "sources",
        "license",
        "tier",
        "confidence",
        "vehicle_verified",
    ],
    "dids_pids": [
        "kind",
        "identifier",
        "name",
        "description",
        "brand",
        "scope",
        "header",
        "ecu",
        "unit",
        "formula",
        "min_value",
        "max_value",
        "aliases",
        "extra",
        "conflicts",
        "source",
        "sources",
        "license",
        "tier",
        "confidence",
        "vehicle_verified",
    ],
    "proxi_coding": [
        "kind",
        "identifier",
        "brand",
        "platform",
        "scope",
        "byte_index",
        "bit_mask",
        "feature",
        "values_json",
        "notes",
        "aliases",
        "extra",
        "conflicts",
        "source",
        "sources",
        "license",
        "tier",
        "confidence",
        "vehicle_verified",
    ],
    "ecus": [
        "kind",
        "identifier",
        "name",
        "brand",
        "scope",
        "platform",
        "part_number",
        "engine",
        "vehicle",
        "tx_id",
        "rx_id",
        "protocol",
        "keys",
        "aliases",
        "extra",
        "conflicts",
        "source",
        "sources",
        "license",
        "tier",
        "confidence",
        "vehicle_verified",
    ],
    "routines": [
        "kind",
        "identifier",
        "name",
        "description",
        "ecu",
        "routine_id",
        "options",
        "procedure",
        "brand",
        "scope",
        "extra",
        "conflicts",
        "source",
        "sources",
        "license",
        "tier",
        "confidence",
        "vehicle_verified",
    ],
}

DEFAULTS = {
    "dtcs": {
        "brand": "generic",
        "scope": "",
        "aliases": "[]",
        "related_codes": "[]",
        "extra": "{}",
        "conflicts": "[]",
    },
    "dids_pids": {
        "brand": "generic",
        "scope": "",
        "aliases": "[]",
        "extra": "{}",
        "conflicts": "[]",
    },
    "proxi_coding": {
        "brand": "generic",
        "platform": "",
        "scope": "",
        "values_json": "{}",
        "aliases": "[]",
        "extra": "{}",
        "conflicts": "[]",
    },
    "ecus": {
        "brand": "generic",
        "scope": "",
        "keys": "{}",
        "aliases": "[]",
        "extra": "{}",
        "conflicts": "[]",
    },
    "routines": {
        "brand": "generic",
        "scope": "",
        "extra": "{}",
        "conflicts": "[]",
    },
}


class ByoError(RuntimeError):
    pass


class ByoQuarantine(ByoError):
    """Input is a recognized non-diagnostic container (e.g. ODX-F flash).

    Recorded as a clean skipped/quarantined file with a stable reason rather
    than an import error or a silent zero-row import.
    """

    pass


def json_compact(obj) -> str:
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def as_json_text(value, default: str) -> str:
    if value is None:
        return default
    if isinstance(value, str):
        return value
    if isinstance(value, (dict, list, tuple, int, float, bool)):
        return json_compact(value)
    return str(value)


def display_source(path: Path) -> str:
    p = Path(path)
    for candidate in (p, Path(os.path.abspath(p))):
        try:
            return candidate.relative_to(ROOT).as_posix()
        except (ValueError, OSError):
            pass
    try:
        return p.resolve().as_posix()
    except OSError:
        return p.as_posix()


def clean_text(value, limit: int | None = None) -> str | None:
    if value is None:
        return None
    text = str(value).replace("\r\n", "\n").replace("\r", "\n").strip()
    if not text:
        return None
    if limit and len(text) > limit:
        return text[: limit - 1] + "…"
    return text


def first_attr(el: ET.Element, name: str) -> str | None:
    if name in el.attrib:
        return el.attrib[name]
    for key, value in el.attrib.items():
        if key.rsplit("}", 1)[-1] == name:
            return value
    return None


def local_tag(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def child_local(el: ET.Element, name: str) -> ET.Element | None:
    for child in list(el):
        if local_tag(child.tag) == name:
            return child
    return None


def children_local(el: ET.Element, name: str) -> list[ET.Element]:
    return [child for child in list(el) if local_tag(child.tag) == name]


def descendants_local(el: ET.Element, name: str) -> list[ET.Element]:
    return [node for node in el.iter() if isinstance(node.tag, str) and local_tag(node.tag) == name]


def child_text(el: ET.Element, name: str) -> str:
    child = child_local(el, name)
    if child is None or child.text is None:
        return ""
    return child.text.strip()


def parse_int_text(text: str | None) -> int | None:
    if text is None:
        return None
    text = text.strip()
    if not text:
        return None
    try:
        return int(text, 0)
    except ValueError:
        try:
            return int(float(text))
        except ValueError:
            return None


def normalize_hex_identifier(value) -> str | None:
    if value is None:
        return None
    text = str(value).strip().upper()
    if not text:
        return None
    if text.startswith("0X"):
        text = text[2:]
    text = re.sub(r"[^0-9A-F]", "", text)
    if not text:
        return None
    if len(text) % 2 == 1:
        text = "0" + text
    return text


def did_identifier_from_request(req_hex: str | None, service: int | None = None) -> tuple[str | None, str | None]:
    if not req_hex:
        return None, None
    raw = re.sub(r"[^0-9A-Fa-f]", "", str(req_hex))
    if len(raw) < 2:
        return None, None
    try:
        req = bytes.fromhex(raw)
    except ValueError:
        return None, None
    if not req:
        return None, None
    sid = req[0]
    if sid in (0x22, 0x2E) and len(req) >= 3:
        return req[1:3].hex().upper(), f"0x{sid:02X}"
    if sid == 0x21 and len(req) >= 2:
        did = req[1:3].hex().upper() if len(req) >= 3 else req[1:].hex().upper()
        return did, "0x21"
    if service is not None:
        return None, f"0x{service:02X}"
    return None, f"0x{sid:02X}"


def make_iter_ident(seen: set[str], base: str) -> str:
    if base not in seen:
        seen.add(base)
        return base
    n = 2
    while f"{base}#{n}" in seen:
        n += 1
    ident = f"{base}#{n}"
    seen.add(ident)
    return ident


def ensure_schema(con: sqlite3.Connection) -> None:
    for ddl in SCHEMA_DDL.values():
        con.execute(ddl)
    con.commit()


def finalize_row(table: str, row: dict, source: str, license_value: str) -> dict:
    defaults = DEFAULTS.get(table, {})
    out = {}
    for col in COLUMNS[table]:
        val = row.get(col)
        if col == "source":
            val = source
        elif col == "sources":
            val = json_compact([source])
        elif col == "license":
            val = row.get("license") or license_value or DEFAULT_LICENSE
        elif col == "confidence":
            val = CONFIDENCE
        elif col == "vehicle_verified":
            val = 0
        elif col == "tier":
            val = row.get("tier") or "byo_local"
        elif col in ("aliases", "related_codes", "conflicts"):
            val = as_json_text(val, "[]")
        elif col in ("extra", "values_json", "keys"):
            val = as_json_text(val, "{}")
        elif val is None and col in defaults:
            val = defaults[col]
        out[col] = val
    # Ensure required NOT NULL text columns never receive NULL.
    for col in ("brand", "scope"):
        if col in out and out[col] is None:
            out[col] = defaults.get(col, "generic" if col == "brand" else "")
    if "platform" in out and out["platform"] is None:
        out["platform"] = ""
    return out


def write_rows(
    con: sqlite3.Connection,
    table: str,
    rows: list[dict],
    source: str,
    *,
    license_value: str = DEFAULT_LICENSE,
) -> int:
    valid: list[dict] = []
    for row in rows:
        if not row:
            continue
        if "identifier" in COLUMNS[table] and not str(row.get("identifier", "")).strip():
            continue
        if table == "dtcs" and not str(row.get("code", "")).strip():
            continue
        valid.append(finalize_row(table, row, source, license_value))
    if not valid:
        return 0
    cols = COLUMNS[table]
    placeholders = ",".join("?" for _ in cols)
    sql = f"INSERT OR REPLACE INTO {table} ({','.join(cols)}) VALUES ({placeholders})"
    con.executemany(sql, [tuple(row.get(c) for c in cols) for row in valid])
    return len(valid)


def refresh_fts(con: sqlite3.Connection, tables: set[str]) -> None:
    for table in sorted(tables):
        fts = f"{table}_fts"
        try:
            exists = con.execute(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", (fts,)
            ).fetchone()
            if not exists:
                continue
            con.execute(f"INSERT INTO {fts}({fts}) VALUES('rebuild')")
        except sqlite3.Error:
            pass
    try:
        con.commit()
    except sqlite3.Error:
        pass


# ---------------------------------------------------------------------------
# ODX / PDX
# ---------------------------------------------------------------------------
ODX_EXTS = (".odx", ".odx-d", ".odx-c", ".odx-cs", ".odx-v")
ODX_PDX_ENTRY_EXTS = (".odx-d", ".odx", ".odx-c", ".odx-cs", ".odx-v")


def expand_coded_const_bytes(value: int, bit_length: int | None) -> list[int]:
    """Expand a CODED-VALUE into big-endian bytes using BIT-LENGTH (or minimal width).

    ODX encodes a 16-bit DID/RID as a *single* ``CODED-CONST`` parameter with
    ``BIT-LENGTH=16`` at ``BYTE-POSITION=1`` (or 2 for RIDs).  Truncating that
    value to ``val & 0xFF`` loses the high byte and silently drops most DIDs
    and every routine.  This helper expands 8/16/24/32-bit (and arbitrary
    byte-aligned) constants big-endian; when no BIT-LENGTH is present it uses
    the minimal big-endian width needed for the value.
    """
    if value is None:
        return []
    value = int(value)
    if bit_length is not None and int(bit_length) > 0:
        width = max(1, (int(bit_length) + 7) // 8)
        if value < 0:
            value &= (1 << (width * 8)) - 1
        return [(value >> (8 * (width - 1 - idx))) & 0xFF for idx in range(width)]
    if value < 0:
        width = 4
        value &= (1 << (width * 8)) - 1
        return [(value >> (8 * (width - 1 - idx))) & 0xFF for idx in range(width)]
    if value > 0xFF:
        width = max(1, (value.bit_length() + 7) // 8)
        return [(value >> (8 * (width - 1 - idx))) & 0xFF for idx in range(width)]
    return [value & 0xFF]


def _odx_ref_id(el: ET.Element | None) -> str | None:
    if el is None:
        return None
    return first_attr(el, "ID-REF") or first_attr(el, "ID")


def _odx_dop_ref_id(el: ET.Element) -> str | None:
    for child in list(el):
        tag = local_tag(child.tag)
        if tag in (
            "DOP-REF",
            "DATA-OBJECT-PROP-REF",
            "STRUCTURE-REF",
            "TABLE-REF",
            "END-OF-PDU-FIELD-REF",
            "FIELD-REF",
            "STATIC-FIELD-REF",
            "DYNAMIC-LENGTH-FIELD-REF",
        ):
            ref = first_attr(child, "ID-REF")
            if ref:
                return ref
    return None


def _odx_parse_compu_method(compu: ET.Element | None) -> dict:
    """Parse COMPU-METHOD LINEAR / SCALE-LINEAR / TEXTTABLE into a summary."""
    if compu is None:
        return {}
    category = (child_text(compu, "CATEGORY") or "").strip().upper()
    itp = child_local(compu, "COMPU-INTERNAL-TO-PHYS")
    scales = (
        descendants_local(itp, "COMPU-SCALE")
        if itp is not None
        else descendants_local(compu, "COMPU-SCALE")
    )
    entries: list[dict] = []
    for scale in scales:
        lower = child_text(scale, "LOWER-LIMIT") or None
        upper = child_text(scale, "UPPER-LIMIT") or None
        numerator_el = None
        denominator_el = None
        for node in scale.iter():
            tag = local_tag(node.tag)
            if tag == "COMPU-NUMERATOR" and numerator_el is None:
                numerator_el = node
            elif tag == "COMPU-DENOMINATOR" and denominator_el is None:
                denominator_el = node
        numerator = (
            [clean_text(child.text) or "" for child in children_local(numerator_el, "V")]
            if numerator_el is not None
            else []
        )
        denominator = (
            [clean_text(child.text) or "" for child in children_local(denominator_el, "V")]
            if denominator_el is not None
            else []
        )
        numerator = [x for x in numerator if x]
        denominator = [x for x in denominator if x]
        label = None
        compu_const = next(
            (n for n in scale.iter() if local_tag(n.tag) == "COMPU-CONST"), None
        )
        if compu_const is not None:
            for node in compu_const.iter():
                if local_tag(node.tag) in ("VT", "V"):
                    val = clean_text(node.text)
                    if val:
                        label = val
                        break
            if label is None:
                label = clean_text(compu_const.text)
        formula = (
            _odx_rational_formula(numerator, denominator) if numerator else None
        )
        entry: dict = {
            "lower_limit": lower,
            "upper_limit": upper,
            "label": label,
        }
        if formula:
            entry["formula"] = formula
        if numerator:
            entry["numerator"] = numerator
        if denominator:
            entry["denominator"] = denominator
        entries.append(entry)

    value_table = [
        {
            "lower_limit": e.get("lower_limit"),
            "upper_limit": e.get("upper_limit"),
            "label": e.get("label"),
        }
        for e in entries
        if e.get("label") is not None
    ]
    formula_result = None
    formulas = [e.get("formula") for e in entries if e.get("formula")]
    if category in ("LINEAR", "SCALE-LINEAR") or (not category and formulas):
        with_limits = [
            e for e in entries if e.get("formula") and (e.get("lower_limit") or e.get("upper_limit"))
        ]
        if len(formulas) == 1:
            formula_result = formulas[0]
        elif len(with_limits) > 1:
            formula_result = "; ".join(
                f"{e.get('lower_limit') or '-inf'}<=x<={e.get('upper_limit') or 'inf'}: {e.get('formula')}"
                for e in with_limits
            )
        elif formulas:
            formula_result = formulas[0]
    elif formulas and len(set(formulas)) == 1:
        formula_result = formulas[0]
    return {
        "category": category or None,
        "formula": formula_result,
        "value_table": value_table,
        "scales": entries,
    }


def _odx_rational_formula(numerator: list[str], denominator: list[str]) -> str | None:
    nums = [n.strip() for n in numerator if n and n.strip()]
    dens = [d.strip() for d in denominator if d and d.strip()]
    if not nums:
        return None
    den = dens[0] if dens else "1"
    terms = []
    for idx, coeff in enumerate(nums):
        if idx == 0:
            terms.append(coeff)
        elif idx == 1:
            terms.append(f"(x * {coeff})")
        else:
            terms.append(f"(x^{idx} * {coeff})")
    poly = " + ".join(terms)
    return f"({poly}) / {den}"


def _odx_merge_scaling(dst: dict, src: dict) -> None:
    if not src:
        return
    for key in ("unit", "formula", "compu_category", "bit_length", "min_value", "max_value"):
        if dst.get(key) is None and src.get(key) is not None:
            dst[key] = src[key]
    for key in ("dop_refs", "value_table", "tables", "parameters"):
        if src.get(key):
            dst.setdefault(key, [])
            dst[key].extend(src[key])
    if src.get("scales"):
        dst.setdefault("scales", [])
        dst["scales"].extend(src["scales"])


def _odx_extract_dop_scaling(
    ref_id: str | None,
    elements_by_id: dict[str, ET.Element],
    units: dict[str, str],
    *,
    visited: tuple[str, ...] = (),
    depth: int = 0,
) -> dict:
    info: dict = {
        "dop_refs": [],
        "unit": None,
        "formula": None,
        "compu_category": None,
        "bit_length": None,
        "min_value": None,
        "max_value": None,
        "value_table": [],
        "tables": [],
        "parameters": [],
        "scales": [],
    }
    if not ref_id or depth > 12 or ref_id in visited:
        return info
    el = elements_by_id.get(ref_id)
    if el is None:
        return info
    tag = local_tag(el.tag)
    visited = visited + (ref_id,)
    if tag == "DATA-OBJECT-PROP":
        info["dop_refs"].append(ref_id)
        diag_type = child_local(el, "DIAG-CODED-TYPE")
        if diag_type is not None:
            info["bit_length"] = parse_int_text(child_text(diag_type, "BIT-LENGTH"))
        unit_ref = _odx_ref_id(child_local(el, "UNIT-REF"))
        if unit_ref:
            info["unit"] = units.get(unit_ref) or units.get(unit_ref.rsplit(".", 1)[-1])
        compu = _odx_parse_compu_method(child_local(el, "COMPU-METHOD"))
        if compu:
            info["compu_category"] = compu.get("category")
            info["formula"] = compu.get("formula")
            info["value_table"] = compu.get("value_table") or []
            info["scales"] = compu.get("scales") or []
        for constr in descendants_local(el, "INTERNAL-CONSTR"):
            lower = child_text(constr, "LOWER-LIMIT") or None
            upper = child_text(constr, "UPPER-LIMIT") or None
            if info["min_value"] is None and lower:
                info["min_value"] = lower
            if info["max_value"] is None and upper:
                info["max_value"] = upper
            if info["min_value"] is not None and info["max_value"] is not None:
                break
        return info
    if tag in (
        "STRUCTURE",
        "END-OF-PDU-FIELD",
        "FIELD",
        "OBJECT-FIELD",
        "ENV-DATA-DESC",
    ):
        params_el = child_local(el, "PARAMS")
        param_nodes = (
            children_local(params_el, "PARAM")
            if params_el is not None
            else children_local(el, "PARAM")
        )
        for param in param_nodes:
            pname = child_text(param, "SHORT-NAME") or child_text(param, "LONG-NAME") or None
            ptype = (first_attr(param, "type") or "").upper()
            p_info = {
                "name": pname,
                "type": ptype or None,
                "byte_position": parse_int_text(child_text(param, "BYTE-POSITION")),
                "bit_position": parse_int_text(child_text(param, "BIT-POSITION")),
                "dop_ref": None,
                "unit": None,
                "formula": None,
                "compu_category": None,
                "value_table": [],
            }
            child_ref = _odx_dop_ref_id(param)
            if child_ref:
                p_info["dop_ref"] = child_ref
                sub = _odx_extract_dop_scaling(
                    child_ref, elements_by_id, units, visited=visited, depth=depth + 1
                )
                p_info["unit"] = sub.get("unit")
                p_info["formula"] = sub.get("formula")
                p_info["compu_category"] = sub.get("compu_category")
                p_info["value_table"] = sub.get("value_table") or []
                _odx_merge_scaling(info, sub)
            info["parameters"].append(p_info)
        direct_ref = _odx_dop_ref_id(el)
        if direct_ref and direct_ref != ref_id:
            sub = _odx_extract_dop_scaling(
                direct_ref, elements_by_id, units, visited=visited, depth=depth + 1
            )
            _odx_merge_scaling(info, sub)
        return info
    if tag == "TABLE":
        rows_summary = []
        for row in descendants_local(el, "TABLE-ROW"):
            rows_summary.append(
                {
                    "short_name": child_text(row, "SHORT-NAME") or first_attr(row, "ID") or None,
                    "key": child_text(row, "KEY") or None,
                    "long_name": child_text(row, "LONG-NAME") or None,
                    "structure_ref": _odx_ref_id(child_local(row, "STRUCTURE-REF")),
                }
            )
        info["tables"].append(
            {
                "id": ref_id,
                "short_name": child_text(el, "SHORT-NAME") or None,
                "rows": rows_summary,
            }
        )
        return info
    child_ref = _odx_dop_ref_id(el)
    if child_ref and child_ref != ref_id:
        sub = _odx_extract_dop_scaling(
            child_ref, elements_by_id, units, visited=visited, depth=depth + 1
        )
        _odx_merge_scaling(info, sub)
    return info


def _odx_dop_refs_from_response(
    response_ids: list[str],
    elements_by_id: dict[str, ET.Element],
    units: dict[str, str],
) -> tuple[dict, list[dict]]:
    """Collect DOP scaling/units/formulas from all POS-RESPONSE refs of a service."""
    merged: dict = {
        "unit": None,
        "formula": None,
        "compu_category": None,
        "value_table": [],
        "tables": [],
        "dop_refs": [],
        "parameters": [],
    }
    response_params: list[dict] = []
    for rid in response_ids:
        resp = elements_by_id.get(rid)
        if resp is None:
            continue
        if local_tag(resp.tag) not in ("POS-RESPONSE", "POS-RESPONSE-SUPPRESSABLE"):
            continue
        params_el = child_local(resp, "PARAMS")
        param_nodes = (
            children_local(params_el, "PARAM")
            if params_el is not None
            else children_local(resp, "PARAM")
        )
        for param in param_nodes:
            ptype = (first_attr(param, "type") or "").upper()
            if "CONST" in ptype:
                continue
            ref = _odx_dop_ref_id(param)
            if not ref:
                continue
            sub = _odx_extract_dop_scaling(ref, elements_by_id, units)
            _odx_merge_scaling(merged, sub)
            response_params.append(
                {
                    "name": child_text(param, "SHORT-NAME") or child_text(param, "LONG-NAME") or None,
                    "byte_position": parse_int_text(child_text(param, "BYTE-POSITION")),
                    "dop_ref": ref,
                    "unit": sub.get("unit"),
                    "formula": sub.get("formula"),
                    "compu_category": sub.get("compu_category"),
                    "value_table": sub.get("value_table") or [],
                }
            )
    merged["response_parameters"] = response_params
    return merged, response_params


def _format_hex_id_text(raw, width: int = 3) -> str | None:
    if raw is None:
        return None
    text = str(raw).strip()
    if not text:
        return None
    try:
        val = int(text, 0)
    except ValueError:
        try:
            val = int(text)
        except ValueError:
            return text
    digits = max(width, len(f"{val:X}"))
    return f"0x{val:0{digits}X}"


def _odx_parse_vehicle_info(
    vi: ET.Element, root: ET.Element, source: str, scope: str, rows: dict[str, list[dict]]
) -> None:
    vi_name = child_text(vi, "SHORT-NAME") or first_attr(vi, "ID") or Path(source).stem
    vi_long = child_text(vi, "LONG-NAME") or vi_name
    pins: dict[str, dict] = {}
    for pin in descendants_local(root, "VEHICLE-CONNECTOR-PIN"):
        pid = first_attr(pin, "ID")
        if not pid:
            continue
        pins[pid] = {
            "short_name": child_text(pin, "SHORT-NAME") or None,
            "long_name": child_text(pin, "LONG-NAME") or None,
            "pin_number": child_text(pin, "PIN_NUMBER") or child_text(pin, "PIN-NUMBER") or None,
            "type": first_attr(pin, "TYPE") or None,
        }
    physical_links: dict[str, dict] = {}
    for plink in descendants_local(root, "PHYSICAL-VEHICLE-LINK"):
        plid = first_attr(plink, "ID")
        if not plid:
            continue
        pin_refs = []
        for pref in descendants_local(plink, "VEHICLE-CONNECTOR-PIN-REF"):
            ref = first_attr(pref, "ID-REF")
            if ref:
                pin_refs.append(ref)
        physical_links[plid] = {
            "id": plid,
            "short_name": child_text(plink, "SHORT-NAME") or None,
            "long_name": child_text(plink, "LONG-NAME") or None,
            "type": first_attr(plink, "TYPE") or None,
            "pins": [pins.get(ref) or {"ref": ref} for ref in pin_refs],
        }
    links = descendants_local(vi, "LOGICAL-LINK")
    seen: set[str] = set()
    for link in links:
        link_id = first_attr(link, "ID") or ""
        lname = child_text(link, "SHORT-NAME") or link_id or "logical_link"
        llong = child_text(link, "LONG-NAME") or lname
        comparams: dict[str, str] = {}
        comp_docs: dict[str, str] = {}
        for ref in descendants_local(link, "LINK-COMPARAM-REF"):
            ref_id = first_attr(ref, "ID-REF") or ""
            val = (
                child_text(ref, "VALUE")
                or child_text(ref, "SIMPLE-VALUE")
                or child_text(ref, "PHYSICAL-DEFAULT-VALUE")
            )
            if ref_id and val:
                comparams[ref_id] = val
            docref = first_attr(ref, "DOCREF")
            if ref_id and docref:
                comp_docs[ref_id] = docref
        protocol_ref = _odx_ref_id(child_local(link, "PROTOCOL-REF"))
        functional_group_ref = _odx_ref_id(child_local(link, "FUNCTIONAL-GROUP-REF"))
        base_variant_ref = _odx_ref_id(child_local(link, "BASE-VARIANT-REF"))
        phys_ref = _odx_ref_id(child_local(link, "PHYSICAL-VEHICLE-LINK-REF"))

        def comparam_value(suffix: str) -> str | None:
            for key, value in comparams.items():
                if key == suffix or key.endswith("." + suffix):
                    return value
            return None

        func_raw = comparam_value("CP_CanFuncReqId")
        phys_raw = comparam_value("CP_CanPhysReqId")
        resp_raw = comparam_value("CP_CanRespUSDTId")
        tx_id = _format_hex_id_text(func_raw) if func_raw else _format_hex_id_text(phys_raw)
        func_hex = _format_hex_id_text(func_raw) if func_raw else None
        rx_id = _format_hex_id_text(resp_raw) if resp_raw else None
        addr_mode = comparam_value("CP_RequestAddrMode")
        phys_link = physical_links.get(phys_ref or "", {})
        ident = make_iter_ident(seen, lname)
        rows["ecus"].append(
            {
                "kind": "odx_logical_link",
                "identifier": ident,
                "name": llong,
                "brand": "generic",
                "scope": scope,
                "platform": vi_name,
                "vehicle": vi_long,
                "tx_id": tx_id,
                "rx_id": rx_id,
                "protocol": protocol_ref,
                "keys": comparams,
                "aliases": [x for x in (link_id, llong) if x and x != ident],
                "extra": {
                    "format": "odx_v_logical_link",
                    "logical_link_id": link_id or None,
                    "xsi_type": first_attr(link, "type"),
                    "vehicle_info": vi_name,
                    "vehicle_long_name": vi_long,
                    "physical_link_ref": phys_ref,
                    "physical_link": phys_link or None,
                    "protocol_ref": protocol_ref,
                    "functional_group_ref": functional_group_ref,
                    "base_variant_ref": base_variant_ref,
                    "comparams": comparams,
                    "comparam_docs": comp_docs,
                    "functional_req_id": int(func_raw, 0) if func_raw and _is_int_text(func_raw) else func_raw,
                    "functional_req_id_hex": func_hex,
                    "address_mode": addr_mode,
                },
            }
        )
    if not links:
        rows["ecus"].append(
            {
                "kind": "odx_vehicle_info",
                "identifier": make_iter_ident(seen, vi_name),
                "name": vi_long,
                "brand": "generic",
                "scope": scope,
                "platform": vi_name,
                "vehicle": vi_long,
                "extra": {
                    "format": "odx_v_vehicle_info",
                    "physical_links": list(physical_links.values()),
                    "pins": list(pins.values()),
                },
            }
        )


def _is_int_text(text: str) -> bool:
    try:
        int(str(text).strip(), 0)
        return True
    except ValueError:
        return False


def _parse_odx_root(root: ET.Element, source: str, scope: str) -> dict[str, list[dict]]:
    rows: dict[str, list[dict]] = {t: [] for t in TABLES}

    # ---- ODX-F flash containers: clean quarantine instead of silent 0 rows.
    flash_nodes = descendants_local(root, "FLASH")
    if flash_nodes:
        diag_markers = (
            "DIAG-SERVICE",
            "REQUEST",
            "BASE-VARIANT",
            "ECU-VARIANT",
            "PROTOCOL",
            "FUNCTIONAL-GROUP",
            "COMPARAM-SPEC",
            "COMPARAM-SUBSET",
            "VEHICLE-INFO-SPEC",
        )
        has_diag = any(descendants_local(root, marker) for marker in diag_markers)
        if not has_diag:
            flash = flash_nodes[0]
            flash_name = child_text(flash, "SHORT-NAME") or first_attr(flash, "ID") or Path(source).stem
            sessions = len(descendants_local(flash, "SESSION"))
            datablocks = len(descendants_local(flash, "DATABLOCK"))
            flashdata = len(descendants_local(flash, "FLASHDATA"))
            raise ByoQuarantine(
                "odx_f_flash_container_no_diag_services: "
                f"FLASH {flash_name} (sessions={sessions}, datablocks={datablocks}, flashdata={flashdata})"
            )

    # Index elements/units once for DOP scaling and response lookups.
    elements_by_id: dict[str, ET.Element] = {}
    for node in root.iter():
        nid = first_attr(node, "ID")
        if nid and nid not in elements_by_id:
            elements_by_id[nid] = node
    units: dict[str, str] = {}
    for unit in descendants_local(root, "UNIT"):
        uid = first_attr(unit, "ID")
        uname = (
            child_text(unit, "DISPLAY-NAME")
            or child_text(unit, "SHORT-NAME")
            or child_text(unit, "LONG-NAME")
        )
        if uid and uname:
            units[uid] = uname
        short = child_text(unit, "SHORT-NAME")
        if short and uname and short not in units:
            units[short] = uname

    # ---- ODX-V vehicle info: LOGICAL-LINK extraction.
    vi_nodes = descendants_local(root, "VEHICLE-INFO-SPEC")
    if vi_nodes and not descendants_local(root, "BASE-VARIANT") and not descendants_local(root, "ECU-VARIANT"):
        for vi in vi_nodes:
            _odx_parse_vehicle_info(vi, root, source, scope, rows)
        return rows

    # ---- ODX-C (COMPARAM-SPEC) / ODX-CS (COMPARAM-SUBSET): metadata + comparams.
    comp_specs = descendants_local(root, "COMPARAM-SPEC")
    if comp_specs and not descendants_local(root, "BASE-VARIANT") and not descendants_local(root, "ECU-VARIANT"):
        for spec in comp_specs:
            spec_id = first_attr(spec, "ID") or ""
            spec_name = child_text(spec, "SHORT-NAME") or spec_id or Path(source).stem
            stacks = []
            for stack in descendants_local(spec, "PROT-STACK"):
                stacks.append(
                    {
                        "id": first_attr(stack, "ID") or None,
                        "short_name": child_text(stack, "SHORT-NAME") or None,
                        "pdu_protocol_type": child_text(stack, "PDU-PROTOCOL-TYPE") or None,
                        "physical_link_type": child_text(stack, "PHYSICAL-LINK-TYPE") or None,
                        "subset_refs": [
                            {
                                "id_ref": first_attr(ref, "ID-REF") or None,
                                "docref": first_attr(ref, "DOCREF") or None,
                                "doctype": first_attr(ref, "DOCTYPE") or None,
                            }
                            for ref in descendants_local(stack, "COMPARAM-SUBSET-REF")
                        ],
                    }
                )
            first_stack = stacks[0] if stacks else {}
            proto = (
                first_stack.get("pdu_protocol_type")
                or first_stack.get("physical_link_type")
                or "ODX-C"
            )
            rows["ecus"].append(
                {
                    "kind": "odx_comparam_spec",
                    "identifier": spec_name,
                    "name": spec_name,
                    "brand": "generic",
                    "scope": scope,
                    "platform": "ODX-C",
                    "protocol": str(proto),
                    "extra": {
                        "format": "odx_c",
                        "category": "COMPARAM-SPEC",
                        "comparam_spec_id": spec_id or None,
                        "prot_stacks": stacks,
                    },
                }
            )
        return rows

    comp_subsets = descendants_local(root, "COMPARAM-SUBSET")
    if comp_subsets and not descendants_local(root, "BASE-VARIANT") and not descendants_local(root, "ECU-VARIANT"):
        for subset in comp_subsets:
            subset_id = first_attr(subset, "ID") or ""
            subset_name = child_text(subset, "SHORT-NAME") or subset_id or Path(source).stem
            comparams = descendants_local(subset, "COMPARAM")
            rows["ecus"].append(
                {
                    "kind": "odx_comparam_subset",
                    "identifier": subset_name,
                    "name": subset_name,
                    "brand": "generic",
                    "scope": scope,
                    "platform": "ODX-CS",
                    "protocol": first_attr(subset, "CATEGORY") or "COMPARAM-SUBSET",
                    "extra": {
                        "format": "odx_cs",
                        "category": first_attr(subset, "CATEGORY") or None,
                        "comparam_subset_id": subset_id or None,
                        "comparam_count": len(comparams),
                        "dop_count": len(descendants_local(subset, "DATA-OBJECT-PROP")),
                        "units": units,
                    },
                }
            )
            seen_comparams: set[str] = set()
            for comp in comparams:
                cname = child_text(comp, "SHORT-NAME") or first_attr(comp, "ID") or "comparam"
                cid = first_attr(comp, "ID") or cname
                value = child_text(comp, "PHYSICAL-DEFAULT-VALUE") or child_text(comp, "VALUE") or None
                dop_ref = (
                    _odx_ref_id(child_local(comp, "DOP-REF"))
                    or _odx_ref_id(child_local(comp, "DATA-OBJECT-PROP-REF"))
                    or _odx_ref_id(child_local(comp, "STRUCTURE-REF"))
                )
                scaling = (
                    _odx_extract_dop_scaling(dop_ref, elements_by_id, units)
                    if dop_ref
                    else {}
                )
                ident = make_iter_ident(seen_comparams, cname)
                rows["dids_pids"].append(
                    {
                        "kind": "odx_comparam",
                        "identifier": ident,
                        "name": cname,
                        "description": f"ODX-CS comparam {cname}" + (f" = {value}" if value else ""),
                        "brand": "generic",
                        "scope": scope,
                        "header": "COMPARAM",
                        "ecu": subset_name,
                        "unit": scaling.get("unit"),
                        "formula": scaling.get("formula"),
                        "min_value": scaling.get("min_value"),
                        "max_value": scaling.get("max_value"),
                        "aliases": [cid] if cid and cid != ident else [],
                        "extra": {
                            "format": "odx_cs",
                            "category": "COMPARAM",
                            "comparam_id": cid,
                            "comparam_subset": subset_name,
                            "physical_default_value": value,
                            "cptype": first_attr(comp, "CPTYPE"),
                            "cpusage": first_attr(comp, "CPUSAGE"),
                            "param_class": first_attr(comp, "PARAM-CLASS"),
                            "dop_ref": dop_ref,
                            "compu_category": scaling.get("compu_category"),
                            "value_table": scaling.get("value_table") or [],
                        },
                    }
                )
        return rows

    # COMPARAMs (CAN ids) for ECUs.
    comparams: dict[str, str] = {}
    for comp in descendants_local(root, "COMPARAM"):
        name = child_text(comp, "SHORT-NAME")
        if not name:
            continue
        value = child_text(comp, "PHYSICAL-DEFAULT-VALUE") or child_text(comp, "VALUE")
        if value:
            comparams[name] = value
    tx_default = comparams.get("CP_CanPhysReqId")
    rx_default = comparams.get("CP_CanRespUSDTId")
    if tx_default and not tx_default.lower().startswith("0x"):
        try:
            tx_default = f"0x{int(tx_default):03X}"
        except ValueError:
            pass
    if rx_default and not rx_default.lower().startswith("0x"):
        try:
            rx_default = f"0x{int(rx_default):03X}"
        except ValueError:
            pass

    # Variant / ECU rows.
    seen_ecu: set[str] = set()
    variants = descendants_local(root, "BASE-VARIANT") + descendants_local(root, "ECU-VARIANT")
    for variant in variants:
        vname = child_text(variant, "SHORT-NAME") or first_attr(variant, "ID") or ""
        vid = first_attr(variant, "ID") or vname
        if not vname and not vid:
            continue
        is_base = local_tag(variant.tag) == "BASE-VARIANT"
        ident = make_iter_ident(seen_ecu, vname or vid)
        parent_refs = []
        for pref in descendants_local(variant, "PARENT-REF"):
            ref = first_attr(pref, "ID-REF")
            if ref:
                parent_refs.append(ref)
        vtx = tx_default
        vrx = rx_default
        for comp in descendants_local(variant, "COMPARAM"):
            cname = child_text(comp, "SHORT-NAME")
            cval = child_text(comp, "PHYSICAL-DEFAULT-VALUE") or child_text(comp, "VALUE")
            if cname == "CP_CanPhysReqId" and cval:
                vtx = cval if cval.lower().startswith("0x") else f"0x{int(cval):03X}"
            elif cname == "CP_CanRespUSDTId" and cval:
                vrx = cval if cval.lower().startswith("0x") else f"0x{int(cval):03X}"
        rows["ecus"].append(
            {
                "kind": "odx_ecu",
                "identifier": ident,
                "name": vname or vid,
                "brand": "generic",
                "scope": scope,
                "platform": scope,
                "tx_id": vtx,
                "rx_id": vrx,
                "protocol": "ODX-D",
                "extra": {
                    "format": "odx_d_ecu",
                    "variant_id": vid,
                    "is_base_variant": is_base,
                    "parents": parent_refs,
                },
            }
        )

    # PROTOCOL / FUNCTIONAL-GROUP layers (OpenSOVD protocol ODX-D files etc.).
    for proto in descendants_local(root, "PROTOCOL"):
        pname = child_text(proto, "SHORT-NAME") or first_attr(proto, "ID") or ""
        if not pname:
            continue
        pid = first_attr(proto, "ID") or pname
        ident = make_iter_ident(seen_ecu, pname)
        comp_refs = []
        for cref in list(proto):
            if local_tag(cref.tag) == "COMPARAM-REFS":
                for c in list(cref):
                    if local_tag(c.tag) not in ("COMPARAM-REF", "LINK-COMPARAM-REF"):
                        continue
                    comp_refs.append(
                        {
                            "id_ref": first_attr(c, "ID-REF"),
                            "docref": first_attr(c, "DOCREF"),
                            "doctype": first_attr(c, "DOCTYPE"),
                            "value": child_text(c, "VALUE")
                            or child_text(c, "SIMPLE-VALUE")
                            or child_text(c, "PHYSICAL-DEFAULT-VALUE")
                            or None,
                        }
                    )
        spec_ref_el = child_local(proto, "COMPARAM-SPEC-REF")
        stack_ref_el = child_local(proto, "PROT-STACK-SNREF")
        rows["ecus"].append(
            {
                "kind": "odx_protocol",
                "identifier": ident,
                "name": child_text(proto, "LONG-NAME") or pname,
                "brand": "generic",
                "scope": scope,
                "platform": "ODX-D",
                "protocol": (
                    (first_attr(stack_ref_el, "SHORT-NAME") if stack_ref_el is not None else None)
                    or (first_attr(spec_ref_el, "ID-REF") if spec_ref_el is not None else None)
                    or pname
                ),
                "extra": {
                    "format": "odx_d_protocol",
                    "protocol_id": pid,
                    "comparam_refs": comp_refs,
                    "comparam_spec_ref": _odx_ref_id(spec_ref_el),
                    "prot_stack": (
                        first_attr(stack_ref_el, "SHORT-NAME")
                        if stack_ref_el is not None
                        else None
                    ),
                },
            }
        )

    for group in descendants_local(root, "FUNCTIONAL-GROUP"):
        gname = child_text(group, "SHORT-NAME") or first_attr(group, "ID") or ""
        if not gname:
            continue
        ident = make_iter_ident(seen_ecu, gname)
        parents = [
            first_attr(p, "ID-REF")
            for p in descendants_local(group, "PARENT-REF")
            if first_attr(p, "ID-REF")
        ]
        rows["ecus"].append(
            {
                "kind": "odx_functional_group",
                "identifier": ident,
                "name": child_text(group, "LONG-NAME") or gname,
                "brand": "generic",
                "scope": scope,
                "platform": "ODX-D",
                "protocol": "FUNCTIONAL-GROUP",
                "extra": {
                    "format": "odx_d_functional_group",
                    "functional_group_id": first_attr(group, "ID"),
                    "parents": parents,
                },
            }
        )

    ecu_name = ""
    base_variant = next(iter(descendants_local(root, "BASE-VARIANT")), None)
    if base_variant is not None:
        ecu_name = child_text(base_variant, "SHORT-NAME")

    # Services: request-id -> metadata.
    service_by_request: dict[str, list[dict]] = {}
    services_seen: set[str] = set()
    for svc in descendants_local(root, "DIAG-SERVICE"):
        sid = first_attr(svc, "ID") or child_text(svc, "SHORT-NAME") or ""
        sname = child_text(svc, "SHORT-NAME") or sid
        if not sid and not sname:
            continue
        semantic = first_attr(svc, "SEMANTIC") or ""
        req_ref = ""
        req_el = child_local(svc, "REQUEST-REF")
        if req_el is not None:
            req_ref = first_attr(req_el, "ID-REF") or ""
        resp_refs = []
        for ref in descendants_local(svc, "POS-RESPONSE-REF"):
            rid = first_attr(ref, "ID-REF")
            if rid:
                resp_refs.append(rid)
        meta = {
            "service_id": sid,
            "name": sname,
            "semantic": semantic,
            "request_ref": req_ref,
            "response_refs": resp_refs,
        }
        if req_ref:
            service_by_request.setdefault(req_ref, []).append(meta)

    # Requests -> DIDs, writes, IO control, routines, clear-DTC and long coding.
    seen_rows: dict[str, set[str]] = {
        "odx_did": set(),
        "odx_write_did": set(),
        "odx_routine": set(),
        "odx_io_control": set(),
        "odx_clear_dtc": set(),
    }
    long_coding: dict[str, dict] = {}
    for req in descendants_local(root, "REQUEST"):
        req_id = first_attr(req, "ID") or ""
        req_name = child_text(req, "SHORT-NAME") or req_id
        consts: dict[int, int] = {}
        params_el = child_local(req, "PARAMS")
        if params_el is not None:
            for param in children_local(params_el, "PARAM"):
                ptype = (first_attr(param, "type") or "").upper()
                byte_pos = parse_int_text(child_text(param, "BYTE-POSITION"))
                coded = child_text(param, "CODED-VALUE")
                if byte_pos is None:
                    continue
                val = parse_int_text(coded)
                if val is None and ("CONST" in ptype or "CODED" in ptype):
                    continue
                if val is None:
                    continue
                if not ("CONST" in ptype or "CODED" in ptype or not ptype):
                    continue
                bit_length = parse_int_text(child_text(param, "BIT-LENGTH"))
                if bit_length is None:
                    dct = child_local(param, "DIAG-CODED-TYPE")
                    if dct is not None:
                        bit_length = parse_int_text(child_text(dct, "BIT-LENGTH"))
                if bit_length is None:
                    dop_ref = _odx_dop_ref_id(param)
                    if dop_ref:
                        dop_el = elements_by_id.get(dop_ref)
                        if dop_el is not None:
                            dct = child_local(dop_el, "DIAG-CODED-TYPE")
                            if dct is not None:
                                bit_length = parse_int_text(child_text(dct, "BIT-LENGTH"))
                for offset, byte_val in enumerate(expand_coded_const_bytes(val, bit_length)):
                    consts[byte_pos + offset] = byte_val
        if not consts:
            continue
        sid = consts.get(0)
        metas = service_by_request.get(req_id, [])
        svc_names = [m["name"] for m in metas if m.get("name")] or [req_name]
        semantic = next((m["semantic"] for m in metas if m.get("semantic")), "")
        req_hex = "".join(
            f"{consts.get(i, 0):02X}" for i in range(0, (max(consts) + 1) if consts else 0)
        )
        req_param_summaries = []
        if params_el is not None:
            for param in children_local(params_el, "PARAM"):
                req_param_summaries.append(
                    {
                        "name": child_text(param, "SHORT-NAME") or child_text(param, "LONG-NAME") or None,
                        "type": first_attr(param, "type") or None,
                        "semantic": first_attr(param, "SEMANTIC") or None,
                        "byte_position": parse_int_text(child_text(param, "BYTE-POSITION")),
                        "bit_position": parse_int_text(child_text(param, "BIT-POSITION")),
                        "coded_value": child_text(param, "CODED-VALUE") or None,
                        "dop_ref": _odx_dop_ref_id(param),
                    }
                )
        response_ids = []
        for m in metas:
            response_ids.extend(m.get("response_refs") or [])
        scaling, response_params = _odx_dop_refs_from_response(
            response_ids, elements_by_id, units
        )

        if sid == 0x22 and 1 in consts and 2 in consts:
            did = f"{(consts[1] & 0xFF):02X}{(consts[2] & 0xFF):02X}"
            ident = make_iter_ident(seen_rows["odx_did"], did)
            rows["dids_pids"].append(
                {
                    "kind": "odx_did",
                    "identifier": ident,
                    "name": svc_names[0],
                    "description": f"ODX-D read DID 0x{did} service {svc_names[0]}",
                    "brand": "generic",
                    "scope": scope,
                    "header": "0x22",
                    "ecu": ecu_name or None,
                    "unit": scaling.get("unit"),
                    "formula": scaling.get("formula"),
                    "min_value": scaling.get("min_value"),
                    "max_value": scaling.get("max_value"),
                    "aliases": svc_names,
                    "extra": {
                        "format": "odx_d",
                        "did": did,
                        "did_hex": f"0x{did}",
                        "request_id": req_id,
                        "request_ref": req_id,
                        "service_id": "0x22",
                        "semantic": semantic or None,
                        "services": [m["service_id"] for m in metas],
                        "request_constants_hex": req_hex,
                        "request_parameters": req_param_summaries,
                        "response_parameters": response_params,
                        "unit": scaling.get("unit"),
                        "formula": scaling.get("formula"),
                        "compu_category": scaling.get("compu_category"),
                        "value_table": scaling.get("value_table") or [],
                        "tables": scaling.get("tables") or [],
                        "dop_refs": scaling.get("dop_refs") or [],
                    },
                }
            )
        if sid == 0x2E and 1 in consts and 2 in consts:
            did = f"{(consts[1] & 0xFF):02X}{(consts[2] & 0xFF):02X}"
            ident = make_iter_ident(seen_rows["odx_write_did"], did)
            write_scaling: dict = {}
            if params_el is not None:
                for param in children_local(params_el, "PARAM"):
                    if parse_int_text(child_text(param, "BYTE-POSITION")) is None:
                        continue
                    pref = _odx_dop_ref_id(param)
                    if pref:
                        _odx_merge_scaling(
                            write_scaling,
                            _odx_extract_dop_scaling(pref, elements_by_id, units),
                        )
            rows["dids_pids"].append(
                {
                    "kind": "odx_write_did",
                    "identifier": ident,
                    "name": svc_names[0],
                    "description": f"ODX-D write/adaptation DID 0x{did} service {svc_names[0]}",
                    "brand": "generic",
                    "scope": scope,
                    "header": "0x2E",
                    "ecu": ecu_name or None,
                    "unit": write_scaling.get("unit") or scaling.get("unit"),
                    "formula": write_scaling.get("formula") or scaling.get("formula"),
                    "aliases": svc_names,
                    "extra": {
                        "format": "odx_d",
                        "did": did,
                        "did_hex": f"0x{did}",
                        "direction": "write",
                        "adaptation": True,
                        "request_id": req_id,
                        "request_ref": req_id,
                        "service_id": "0x2E",
                        "semantic": semantic or None,
                        "services": [m["service_id"] for m in metas],
                        "request_constants_hex": req_hex,
                        "request_parameters": req_param_summaries,
                        "write_parameters": write_scaling.get("parameters") or [],
                        "value_table": write_scaling.get("value_table") or [],
                    },
                }
            )
            if did == "0600":
                agg = long_coding.setdefault(did, {"directions": [], "services": [], "requests": []})
                if "write" not in agg["directions"]:
                    agg["directions"].append("write")
                agg["services"].extend(svc_names)
                agg["requests"].append(
                    {
                        "direction": "write",
                        "service_id": "0x2E",
                        "request_id": req_id,
                        "request_name": req_name,
                        "service_name": svc_names[0],
                        "request_constants_hex": req_hex,
                        "semantic": semantic or None,
                    }
                )
        if sid == 0x2F and 1 in consts and 2 in consts:
            did = f"{(consts[1] & 0xFF):02X}{(consts[2] & 0xFF):02X}"
            ctrl = consts.get(3)
            ctrl_int = (ctrl & 0xFF) if ctrl is not None else None
            ctrl_hex = f"0x{ctrl_int:02X}" if ctrl_int is not None else None
            ctrl_name = {
                0x00: "returnControlToECU",
                0x01: "resetToDefault",
                0x02: "freezeCurrentState",
                0x03: "shortTermAdjustment",
            }.get(ctrl_int, "unknown")
            base_ident = f"{did}:{ctrl_int:02X}" if ctrl_int is not None else did
            ident = make_iter_ident(seen_rows["odx_io_control"], base_ident)
            options = json_compact(
                {
                    "did": did,
                    "did_hex": f"0x{did}",
                    "control_parameter": ctrl_hex,
                    "control_parameter_value": ctrl_int,
                    "control_parameter_name": ctrl_name,
                    "service_id": "0x2F",
                }
            )
            rows["routines"].append(
                {
                    "kind": "odx_io_control",
                    "identifier": ident,
                    "name": svc_names[0],
                    "description": (
                        f"ODX-D InputOutputControlByIdentifier DID 0x{did} "
                        f"controlParameter {ctrl_hex or 'dynamic'} ({ctrl_name})"
                    ),
                    "ecu": ecu_name or None,
                    "routine_id": f"0x{did}",
                    "options": options,
                    "brand": "generic",
                    "scope": scope,
                    "extra": {
                        "format": "odx_d",
                        "did": did,
                        "did_hex": f"0x{did}",
                        "control_parameter": ctrl_int,
                        "control_parameter_hex": ctrl_hex,
                        "control_parameter_name": ctrl_name,
                        "service_id": "0x2F",
                        "request_id": req_id,
                        "request_ref": req_id,
                        "semantic": semantic or None,
                        "services": [m["service_id"] for m in metas],
                        "request_constants_hex": req_hex,
                        "response_parameters": response_params,
                    },
                }
            )
        if sid == 0x31 and 2 in consts and 3 in consts:
            rid = f"{(consts[2] & 0xFF):02X}{(consts[3] & 0xFF):02X}"
            raw_sub = consts.get(1)
            raw_sub_int = (raw_sub & 0xFF) if raw_sub is not None else None
            sub_masked = (raw_sub_int & 0x7F) if raw_sub_int is not None else None
            suppress = bool(raw_sub_int is not None and (raw_sub_int & 0x80))
            sub_name = {
                0x01: "startRoutine",
                0x02: "stopRoutine",
                0x03: "requestRoutineResults",
            }.get(sub_masked, "unknown")
            base_ident = f"{rid}:{raw_sub_int:02X}" if raw_sub_int is not None else rid
            ident = make_iter_ident(seen_rows["odx_routine"], base_ident)
            options = json_compact(
                {
                    "subfunction": sub_masked,
                    "subfunction_hex": f"0x{sub_masked:02X}" if sub_masked is not None else None,
                    "subfunction_name": sub_name,
                    "raw_subfunction": raw_sub_int,
                    "raw_subfunction_hex": f"0x{raw_sub_int:02X}" if raw_sub_int is not None else None,
                    "suppress_positive_response": suppress,
                    "routine_id": rid,
                    "routine_id_hex": f"0x{rid}",
                    "service_id": "0x31",
                }
            )
            rows["routines"].append(
                {
                    "kind": "odx_routine",
                    "identifier": ident,
                    "name": svc_names[0],
                    "description": (
                        f"ODX-D RoutineControl routine 0x{rid} "
                        f"subfunction {sub_name}"
                        + (" (suppressPosRsp)" if suppress else "")
                    ),
                    "ecu": ecu_name or None,
                    "routine_id": f"0x{rid}",
                    "options": options,
                    "brand": "generic",
                    "scope": scope,
                    "extra": {
                        "format": "odx_d",
                        "routine_id": rid,
                        "routine_id_hex": f"0x{rid}",
                        "subfunction": sub_masked,
                        "subfunction_name": sub_name,
                        "raw_subfunction": raw_sub_int,
                        "suppress_positive_response": suppress,
                        "request_id": req_id,
                        "request_ref": req_id,
                        "service_id": "0x31",
                        "semantic": semantic or None,
                        "services": [m["service_id"] for m in metas],
                        "request_constants_hex": req_hex,
                        "response_parameters": response_params,
                    },
                }
            )
        if sid == 0x14:
            base_id = (
                metas[0]["service_id"]
                if metas and metas[0].get("service_id")
                else (semantic or "CLEAR_DTC")
            )
            ident = make_iter_ident(seen_rows["odx_clear_dtc"], base_id)
            clear_semantic = "FAULTCLEAR" if (semantic or "").upper() not in ("FAULTCLEAR",) else semantic
            options = json_compact(
                {
                    "service_id": "0x14",
                    "semantic": "FAULTCLEAR",
                    "group_of_dtc": "dynamic",
                    "group_of_dtc_default_hex": "0xFFFFFF",
                    "request_constants_hex": req_hex,
                }
            )
            rows["routines"].append(
                {
                    "kind": "odx_clear_dtc",
                    "identifier": ident,
                    "name": svc_names[0],
                    "description": f"ODX-D ClearDiagnosticInformation 0x14 ({svc_names[0]})",
                    "ecu": ecu_name or None,
                    "routine_id": None,
                    "options": options,
                    "brand": "generic",
                    "scope": scope,
                    "extra": {
                        "format": "odx_d",
                        "service_id": "0x14",
                        "semantic": clear_semantic or "FAULTCLEAR",
                        "odx_semantic": semantic or None,
                        "request_id": req_id,
                        "request_ref": req_id,
                        "services": [m["service_id"] for m in metas],
                        "request_constants_hex": req_hex,
                        "request_parameters": req_param_summaries,
                    },
                }
            )
        if sid == 0x22 and 1 in consts and 2 in consts:
            did = f"{(consts[1] & 0xFF):02X}{(consts[2] & 0xFF):02X}"
            if did == "0600":
                agg = long_coding.setdefault(did, {"directions": [], "services": [], "requests": []})
                if "read" not in agg["directions"]:
                    agg["directions"].append("read")
                agg["services"].extend(svc_names)
                agg["requests"].append(
                    {
                        "direction": "read",
                        "service_id": "0x22",
                        "request_id": req_id,
                        "request_name": req_name,
                        "service_name": svc_names[0],
                        "request_constants_hex": req_hex,
                        "semantic": semantic or None,
                        "response_parameters": response_params,
                    }
                )
        for meta in metas:
            base_id = meta["service_id"] or meta["name"] or req_id
            if not base_id:
                continue
            ident = make_iter_ident(services_seen, base_id)
            rows["dids_pids"].append(
                {
                    "kind": "odx_service",
                    "identifier": ident,
                    "name": meta["name"],
                    "description": f"ODX-D service {meta['name']} ({meta.get('semantic') or 'diagnostic'})",
                    "brand": "generic",
                    "scope": scope,
                    "header": f"0x{sid:02X}" if sid is not None else None,
                    "ecu": ecu_name or None,
                    "aliases": [req_name] if req_name and req_name != meta["name"] else [],
                    "extra": {
                        "format": "odx_d",
                        "service_id": meta["service_id"],
                        "request_ref": meta["request_ref"],
                        "request_name": req_name,
                        "request_constants_hex": req_hex,
                        "response_refs": meta["response_refs"],
                        "semantic": meta.get("semantic") or None,
                    },
                }
            )

    # VAG long coding (0x0600 via 0x22 and/or 0x2E) -> proxi_coding.
    for did, agg in sorted(long_coding.items()):
        feature = next(
            (s for s in agg["services"] if s),
            "VAG long coding",
        )
        rows["proxi_coding"].append(
            {
                "kind": "odx_long_coding",
                "identifier": did,
                "brand": "generic",
                "platform": scope,
                "scope": scope,
                "byte_index": None,
                "bit_mask": None,
                "feature": "VAG long coding 0x0600" if did == "0600" else f"VAG long coding 0x{did}",
                "values_json": {
                    "format": "odx_d_long_coding",
                    "did": did,
                    "did_hex": f"0x{did}",
                    "directions": agg["directions"],
                    "services": agg["services"],
                    "requests": agg["requests"],
                },
                "notes": f"ODX-D long coding DID 0x{did} ({'/'.join(agg['directions'])})",
                "aliases": [s for s in agg["services"] if s],
                "extra": {
                    "format": "odx_d_long_coding",
                    "did": did,
                    "did_hex": f"0x{did}",
                    "directions": agg["directions"],
                    "service_names": agg["services"],
                    "requests": agg["requests"],
                },
            }
        )

    # DTCs (dedupe by code within this document).
    seen_dtcs: set[str] = set()
    for dtc in descendants_local(root, "DTC"):
        # Skip DTC-DOP wrapper references and DTC-REF style nodes (tag DTC only).
        short_name = child_text(dtc, "SHORT-NAME")
        trouble = parse_int_text(child_text(dtc, "TROUBLE-CODE"))
        display = child_text(dtc, "DISPLAY-TROUBLE-CODE")
        if display:
            code = display.upper()
        elif trouble is not None:
            if 0 <= trouble <= 0xFFFF:
                hi = (trouble >> 8) & 0xFF
                lo = trouble & 0xFF
                prefix = "PCBU"[(hi >> 6) & 0x3]
                d0 = (hi >> 4) & 0x03
                d1 = hi & 0x0F
                d2 = (lo >> 4) & 0x0F
                d3 = lo & 0x0F
                code = f"{prefix}{d0}{d1:X}{d2:X}{d3:X}"
            else:
                code = f"0x{trouble:06X}"
        else:
            code = (short_name or first_attr(dtc, "ID") or "").upper()
        if not code:
            continue
        if code in seen_dtcs:
            continue
        seen_dtcs.add(code)
        text_val = child_text(dtc, "TEXT") or child_text(dtc, "DESC") or child_text(dtc, "LONG-NAME")
        level = parse_int_text(child_text(dtc, "LEVEL"))
        temp_attr = first_attr(dtc, "IS-TEMPORARY")
        temp_child = child_text(dtc, "IS-TEMPORARY")
        is_temp = str(temp_attr or temp_child).strip().lower() in ("true", "1", "yes")
        rows["dtcs"].append(
            {
                "code": code,
                "brand": "generic",
                "scope": scope,
                "title": short_name or code,
                "description": clean_text(text_val, 4000) or f"ODX-D DTC {code}",
                "aliases": [short_name] if short_name and short_name.upper() != code else [],
                "extra": {
                    "format": "odx_d",
                    "dtc_id": first_attr(dtc, "ID"),
                    "short_name": short_name or None,
                    "trouble_code": trouble,
                    "display_code": display or None,
                    "level": level,
                    "is_temporary": is_temp,
                    "ecu": ecu_name or None,
                },
            }
        )
    return rows


def _parse_odx_xml_text(text: str, source: str, scope: str) -> dict[str, list[dict]]:
    try:
        root = ET.fromstring(text)
    except ET.ParseError as exc:
        raise ByoError(f"invalid ODX XML: {exc}") from exc
    return _parse_odx_root(root, source, scope)


def parse_odx_file(path: Path, source: str) -> dict[str, list[dict]]:
    text = Path(path).read_text(encoding="utf-8", errors="replace")
    scope = source
    return _parse_odx_xml_text(text, source, scope)


def parse_pdx_file(path: Path, source: str) -> dict[str, list[dict]]:
    rows: dict[str, list[dict]] = {t: [] for t in TABLES}
    scope = source
    try:
        with zipfile.ZipFile(path, "r") as zf:
            names = sorted(
                n
                for n in zf.namelist()
                if n.lower().endswith(ODX_PDX_ENTRY_EXTS)
            )
            if not names:
                raise ByoError("PDX archive contains no ODX XML entries")
            parsed_any = False
            last_err = None
            for name in names:
                try:
                    text = zf.read(name).decode("utf-8", errors="replace")
                    part = _parse_odx_xml_text(text, source, scope)
                    parsed_any = True
                except ByoQuarantine as exc:
                    last_err = exc
                    continue
                except Exception as exc:  # noqa: BLE001
                    last_err = exc
                    continue
                for table in TABLES:
                    rows[table].extend(part.get(table, []))
            if not parsed_any:
                raise last_err if isinstance(last_err, ByoQuarantine) else ByoError(
                    f"PDX entries failed to parse: {last_err}"
                )
    except zipfile.BadZipFile as exc:
        raise ByoError(f"invalid PDX zip archive: {exc}") from exc
    return rows


# ---------------------------------------------------------------------------
# VCDS .lbl
# ---------------------------------------------------------------------------
def parse_lbl_file(path: Path, source: str) -> dict[str, list[dict]]:
    text = path.read_text(encoding="utf-8", errors="replace")
    blocks: dict[tuple[int, bool], dict] = {}
    malformed = 0
    redirects = 0
    for raw in text.splitlines():
        line = raw.lstrip("\ufeff")
        if ";" in line:
            line = line.split(";", 1)[0]
        line = line.strip()
        if not line:
            continue
        if line[:8].lower() == "redirect":
            parts = [p.strip() for p in line.split(",")]
            if len(parts) < 3 or not parts[1]:
                raise ByoError("malformed REDIRECT line in .lbl")
            redirects += 1
            continue
        first = line[0]
        starts_digit = first.isdigit() or (
            first in ("A", "a") and len(line) > 1 and line[1].isdigit()
        )
        if not starts_digit:
            continue
        parts = [p.strip() for p in line.split(",")]
        block_str = parts[0]
        adaptation = block_str[:1].upper() == "A"
        digits = block_str[1:] if adaptation else block_str
        try:
            block_no = int(digits, 10)
        except ValueError:
            malformed += 1
            continue
        try:
            field_no = int(parts[1], 10)
        except (ValueError, IndexError):
            malformed += 1
            continue
        if len(parts) < 3:
            malformed += 1
            continue
        extra = parts[3:]
        while extra and extra[-1] == "":
            extra.pop()
        key = (block_no, adaptation)
        block = blocks.setdefault(
            key,
            {
                "block": block_no,
                "adaptation": adaptation,
                "fields": {},
                "order": [],
            },
        )
        if field_no not in block["fields"]:
            block["order"].append(field_no)
        block["fields"][field_no] = {"field": field_no, "text": parts[2], "extra": extra}
    if not blocks and malformed:
        raise ByoError(f".lbl has no valid blocks ({malformed} malformed line(s))")

    rows: dict[str, list[dict]] = {t: [] for t in TABLES}
    scope = source
    platform = Path(path).stem
    for (block_no, adaptation), block in sorted(blocks.items(), key=lambda kv: (kv[0][1], kv[0][0])):
        fields = [block["fields"][f] for f in block["order"]]
        title = next((f["text"] for f in fields if f["field"] == 0), "")
        labels = [f["text"] for f in fields if f["field"] != 0 and f["text"]]
        summary = " | ".join(labels)
        if adaptation:
            rows["proxi_coding"].append(
                {
                    "kind": "lbl_adaptation_block",
                    "identifier": f"A{block_no:03d}",
                    "brand": "generic",
                    "platform": platform,
                    "scope": scope,
                    "byte_index": block_no,
                    "feature": title or (labels[0] if labels else f"Adaptation block {block_no}"),
                    "values_json": {
                        "format": "vcds_lbl_adaptation",
                        "block": block_no,
                        "title": title or None,
                        "fields": fields,
                    },
                    "notes": summary or title or None,
                    "aliases": labels[:8] + ([title] if title else []),
                    "extra": {
                        "format": "vcds_lbl",
                        "block": block_no,
                        "adaptation": True,
                        "file": Path(path).name,
                        "redirects": redirects,
                        "fields": fields,
                    },
                }
            )
        else:
            rows["dids_pids"].append(
                {
                    "kind": "lbl_measurement_block",
                    "identifier": f"{block_no:03d}",
                    "name": title or (labels[0] if labels else f"Measurement block {block_no}"),
                    "description": summary or title or None,
                    "brand": "generic",
                    "scope": scope,
                    "ecu": platform,
                    "aliases": labels[:12] + ([title] if title else []),
                    "extra": {
                        "format": "vcds_lbl",
                        "block": block_no,
                        "adaptation": False,
                        "file": Path(path).name,
                        "redirects": redirects,
                        "fields": fields,
                    },
                }
            )
    return rows


# ---------------------------------------------------------------------------
# Mercedes CBF / OVD JSON
# ---------------------------------------------------------------------------
def _ovd_protocol(service_lists: list[list[dict]]) -> str:
    uds = 0
    kwp = 0
    for services in service_lists:
        for svc in services:
            if not isinstance(svc, dict):
                continue
            req = re.sub(r"[^0-9A-Fa-f]", "", str(svc.get("request_bytes") or svc.get("request") or ""))
            if len(req) < 2:
                continue
            try:
                b0 = int(req[:2], 16)
            except ValueError:
                continue
            if b0 in (0x22, 0x2E, 0x31, 0x19, 0x10, 0x27, 0x3E, 0x2F):
                uds += 1
            elif b0 in (0x21, 0x1A, 0x30, 0x34, 0x3B):
                kwp += 1
    if uds and kwp:
        return "UDS+KWP2000"
    if uds:
        return "UDS"
    if kwp:
        return "KWP2000"
    return "CBF"


def _extract_ovd_ecus(doc: dict) -> list[dict]:
    ecus = doc.get("ecus")
    if isinstance(ecus, list):
        return [e for e in ecus if isinstance(e, dict)]
    # Older CBFParser output: a single ECU object at the top level.
    if any(k in doc for k in ("qualifier", "name", "variants", "connections", "services")):
        return [doc]
    return []


def parse_ovd_json_doc(doc: dict, source: str, scope: str, *, platform: str, bridge: str) -> dict[str, list[dict]]:
    if not isinstance(doc, dict):
        raise ByoError("OVD JSON root is not an object")
    rows: dict[str, list[dict]] = {t: [] for t in TABLES}
    seen_ecu: set[str] = set()
    seen_did_kind: set[str] = set()
    seen_service: set[str] = set()
    seen_pattern: set[str] = set()
    seen_conn: set[str] = set()
    seen_dtc: set[str] = set()
    seen_proxi: set[str] = set()
    model_info = {
        "format": "ovd_json",
        "bridge": bridge,
        "schema": doc.get("schema"),
        "file": doc.get("file"),
        "cbf_file": doc.get("file"),
        "header": doc.get("header") or {},
        "languages": doc.get("languages") or [],
    }

    def add_dtc(item, ecu_q: str, idx: int) -> None:
        if isinstance(item, str):
            code = item.strip().upper()
            desc = None
            extra_raw = {}
        elif isinstance(item, dict):
            raw_code = (
                item.get("qualifier")
                or item.get("code")
                or item.get("error_code")
                or item.get("error_name")
                or item.get("id")
                or ""
            )
            code = str(raw_code).strip().upper()
            desc = clean_text(
                item.get("description") or item.get("text") or item.get("name"), 4000
            )
            extra_raw = item
        else:
            return
        if not code:
            return
        if code in seen_dtc:
            # Same DTC code appearing in multiple ECUs in one file: keep one row.
            return
        seen_dtc.add(code)
        description = desc or clean_text(
            (extra_raw.get("reference") if isinstance(extra_raw, dict) else None), 4000
        ) or f"CBF/OVD DTC {code}"
        rows["dtcs"].append(
            {
                "code": code,
                "brand": "mercedes",
                "scope": scope,
                "title": clean_text(
                    (extra_raw.get("error_name") if isinstance(extra_raw, dict) else None)
                    or (extra_raw.get("qualifier") if isinstance(extra_raw, dict) else None)
                    or code,
                    300,
                )
                or code,
                "description": description,
                "aliases": [str(extra_raw.get("qualifier"))] if isinstance(extra_raw, dict) and extra_raw.get("qualifier") and str(extra_raw.get("qualifier")).upper() != code else [],
                "extra": {
                    "format": "ovd_json_dtc",
                    "bridge": bridge,
                    "ecu": ecu_q or None,
                    "index": idx,
                    "qualifier": extra_raw.get("qualifier") if isinstance(extra_raw, dict) else None,
                    "error_name": extra_raw.get("error_name") if isinstance(extra_raw, dict) else None,
                    "reference": clean_text(extra_raw.get("reference"), 2000) if isinstance(extra_raw, dict) else None,
                    "model": model_info,
                },
            }
        )

    def add_service(svc, ecu_q: str, role: str, idx: int, did_agg: dict[str, dict]) -> None:
        if not isinstance(svc, dict):
            return
        qual = str(svc.get("qualifier") or svc.get("id") or svc.get("name") or f"{role}_{idx}")
        name = clean_text(svc.get("name") or svc.get("description") or qual, 300) or qual
        ident = make_iter_ident(
            seen_service, qual if role != "environment" else f"{qual}[env]"
        )
        req_raw = str(svc.get("request_bytes") or svc.get("request") or svc.get("payload") or "")
        req_hex = re.sub(r"[^0-9A-Fa-f]", "", req_raw).upper()
        params = []
        for direction, key in (("input", "input_preparations"), ("output", "output_preparations")):
            for p in svc.get(key) or []:
                if isinstance(p, dict):
                    params.append(
                        {
                            "direction": direction,
                            "qualifier": p.get("qualifier"),
                            "name": p.get("name"),
                            "bit_position": p.get("bit_position"),
                            "mode_config": p.get("mode_config"),
                            "system_param": p.get("system_param"),
                            "dump": clean_text(p.get("dump"), 400),
                        }
                    )
        rows["dids_pids"].append(
            {
                "kind": "cbf_service" if bridge != "cbf_parser_bin" else "cbf_service",
                "identifier": ident,
                "name": name,
                "description": clean_text(svc.get("description"), 4000),
                "brand": "mercedes",
                "scope": scope,
                "header": f"0x{int(req_hex[:2], 16):02X}" if len(req_hex) >= 2 else None,
                "ecu": ecu_q or None,
                "aliases": [req_hex] if req_hex else [],
                "extra": {
                    "format": "ovd_json_service",
                    "bridge": bridge,
                    "role": role,
                    "cbf_model": model_info,
                    "service_type": svc.get("service_type"),
                    "is_executable": svc.get("is_executable"),
                    "client_access_level": svc.get("client_access_level"),
                    "security_access_level": svc.get("security_access_level"),
                    "input_ref_name": svc.get("input_ref_name"),
                    "request_bytes": req_hex,
                    "field50": svc.get("field50"),
                    "negative_response_name": svc.get("negative_response_name"),
                    "params": params,
                    "variants": svc.get("variants") if isinstance(svc.get("variants"), list) else [],
                },
            }
        )
        if role != "environment" and req_hex:
            did, mode = did_identifier_from_request(req_hex)
            if did and mode:
                agg = did_agg.setdefault(
                    did,
                    {"modes": set(), "services": [], "requests": set(), "names": []},
                )
                agg["modes"].add(mode)
                agg["services"].append(qual)
                agg["requests"].add(req_hex)
                nm = clean_text(svc.get("name"), 300)
                if nm and nm not in agg["names"]:
                    agg["names"].append(nm)

    def add_pattern(item, ecu_q: str, idx: int, kind: str) -> None:
        if isinstance(item, str):
            ident_base = item or f"{kind}_{idx}"
            name = item
            raw = {"name": item}
        elif isinstance(item, dict):
            ident_base = str(
                item.get("qualifier") or item.get("name") or item.get("id") or f"{kind}_{idx}"
            )
            name = clean_text(item.get("name") or item.get("qualifier") or item.get("id"), 300) or ident_base
            raw = item
        else:
            return
        ident = make_iter_ident(seen_pattern if kind == "pattern" else seen_conn, ident_base)
        tx_raw = raw.get("send_id") if isinstance(raw, dict) else None
        rx_raw = raw.get("recv_id") if isinstance(raw, dict) else None
        tx_id = f"0x{int(tx_raw):03X}" if isinstance(tx_raw, int) else (str(tx_raw) if tx_raw else None)
        rx_id = f"0x{int(rx_raw):03X}" if isinstance(rx_raw, int) else (str(rx_raw) if rx_raw else None)
        conn_type = raw.get("connection_type") if isinstance(raw, dict) else None
        server_type = raw.get("server_type") if isinstance(raw, dict) else None
        protocol = None
        if isinstance(conn_type, str):
            protocol = conn_type
        elif isinstance(server_type, str):
            protocol = server_type
        rows["ecus"].append(
            {
                "kind": f"cbf_{kind}",
                "identifier": ident,
                "name": name,
                "brand": "mercedes",
                "scope": scope,
                "platform": platform,
                "tx_id": tx_id,
                "rx_id": rx_id,
                "protocol": protocol,
                "aliases": [ecu_q] if ecu_q else [],
                "extra": {
                    "format": f"ovd_json_{kind}",
                    "bridge": bridge,
                    "ecu": ecu_q or None,
                    "index": idx,
                    "raw": raw if isinstance(raw, dict) else {"value": raw},
                    "model": model_info,
                },
            }
        )

    ecus = _extract_ovd_ecus(doc)
    top_patterns = doc.get("patterns") if isinstance(doc.get("patterns"), list) else []
    top_connections = doc.get("connections") if isinstance(doc.get("connections"), list) else []
    top_errors = doc.get("errors") if isinstance(doc.get("errors"), list) else []
    top_dtcs = doc.get("dtcs") if isinstance(doc.get("dtcs"), list) else []
    top_parameters = doc.get("parameters") if isinstance(doc.get("parameters"), list) else []
    for idx, p in enumerate(top_patterns):
        add_pattern(p, "", idx, "pattern")
    for idx, c in enumerate(top_connections):
        add_pattern(c, "", idx, "connection")
    for idx, e in enumerate(top_errors):
        add_dtc(e, "", idx)
    for idx, d in enumerate(top_dtcs):
        add_dtc(d, "", idx)
    for idx, p in enumerate(top_parameters):
        if isinstance(p, dict):
            param_id = str(p.get("did") or p.get("identifier") or p.get("qualifier") or p.get("name") or f"param_{idx}")
            name = clean_text(p.get("name") or p.get("qualifier") or param_id, 300) or param_id
            did_norm = normalize_hex_identifier(param_id) or param_id
            ident = make_iter_ident(seen_did_kind, f"param:{did_norm}")
            rows["dids_pids"].append(
                {
                    "kind": "cbf_parameter",
                    "identifier": ident,
                    "name": name,
                    "description": clean_text(p.get("description"), 4000),
                    "brand": "mercedes",
                    "scope": scope,
                    "header": clean_text(p.get("header") or p.get("service"), 60),
                    "ecu": "",
                    "unit": clean_text(p.get("unit"), 80),
                    "formula": clean_text(p.get("formula"), 300),
                    "aliases": [str(param_id)] if param_id else [],
                    "extra": {
                        "format": "ovd_json_parameter",
                        "bridge": bridge,
                        "raw": p,
                        "model": model_info,
                    },
                }
            )

    for ecu_idx, ecu in enumerate(ecus):
        ecu_q = str(ecu.get("qualifier") or ecu.get("name") or ecu.get("id") or f"ecu_{ecu_idx}")
        ecu_name = clean_text(ecu.get("name") or ecu_q, 300) or ecu_q
        services = [s for s in (ecu.get("services") or []) if isinstance(s, dict)]
        env_services = [s for s in (ecu.get("env_services") or []) if isinstance(s, dict)]
        variants = [v for v in (ecu.get("variants") or []) if isinstance(v, dict)]
        dtc_list = [d for d in (ecu.get("dtcs") or []) if isinstance(d, dict)]
        errors = [e for e in (ecu.get("errors") or []) if isinstance(e, dict)]
        domains = [d for d in (ecu.get("coding_domains") or []) if isinstance(d, dict)]
        patterns = [p for p in (ecu.get("patterns") or []) if isinstance(p, (dict, str))]
        connections = [c for c in (ecu.get("connections") or []) if isinstance(c, (dict, str))]
        protocol = _ovd_protocol([services, env_services])
        variants_summary = [
            {
                "qualifier": v.get("qualifier") or "",
                "name": v.get("name") or "",
                "description": clean_text(v.get("description"), 500),
                "service_count": len(v.get("service_indices") or []),
                "dtc_count": len(v.get("dtc_indices") or []),
                "domain_refs": v.get("domain_refs") or [],
            }
            for v in variants
        ]
        ecu_scope = f"{scope}::{ecu_q}"
        ident_ecu = make_iter_ident(seen_ecu, ecu_q)
        rows["ecus"].append(
            {
                "kind": "cbf_ecu",
                "identifier": ident_ecu,
                "name": ecu_name,
                "brand": "mercedes",
                "scope": ecu_scope,
                "platform": platform,
                "protocol": protocol,
                "aliases": [v.get("qualifier") for v in variants if v.get("qualifier")],
                "extra": {
                    "format": "ovd_json_ecu",
                    "bridge": bridge,
                    "cbf_model": model_info,
                    "description": clean_text(ecu.get("description"), 2000),
                    "variants": variants_summary,
                    "service_count": len(services),
                    "environment_context_count": len(env_services),
                    "dtc_count": len(dtc_list) + len(errors),
                    "coding_domain_count": len(domains),
                    "patterns_count": len(patterns),
                    "connections_count": len(connections),
                    "presentation_count": len(ecu.get("presentations") or []),
                    "warnings": doc.get("warnings") or [],
                },
            }
        )
        did_agg: dict[str, dict] = {}
        for vi, v in enumerate(variants):
            vq = str(v.get("qualifier") or v.get("name") or f"variant_{vi}")
            vname = clean_text(v.get("name") or vq, 300) or vq
            ident_v = make_iter_ident(seen_ecu, f"{ecu_q}:{vq}")
            rows["ecus"].append(
                {
                    "kind": "cbf_variant",
                    "identifier": ident_v,
                    "name": vname,
                    "brand": "mercedes",
                    "scope": ecu_scope,
                    "platform": platform,
                    "aliases": [ecu_q],
                    "extra": {
                        "format": "ovd_json_variant",
                        "bridge": bridge,
                        "parent_ecu": ecu_q,
                        "variant": variants_summary[vi],
                        "cbf_model": model_info,
                    },
                }
            )
            for pi, p in enumerate(v.get("patterns") or []):
                add_pattern(p, ecu_q, pi, "pattern")
            for ci, c in enumerate(v.get("connections") or []):
                add_pattern(c, ecu_q, ci, "connection")
            for di, e in enumerate(v.get("errors") or []):
                add_dtc(e, ecu_q, di)
            for di, d in enumerate(v.get("dtcs") or []):
                add_dtc(d, ecu_q, di)
            for si, svc in enumerate(v.get("services") or []):
                add_service(svc, ecu_q, "variant_service", si, did_agg)

        for si, svc in enumerate(services):
            add_service(svc, ecu_q, "service", si, did_agg)
        for si, svc in enumerate(env_services):
            add_service(svc, ecu_q, "environment", si, did_agg)
        for did, agg in sorted(did_agg.items()):
            ident_did = make_iter_ident(seen_did_kind, did)
            rows["dids_pids"].append(
                {
                    "kind": "cbf_did",
                    "identifier": ident_did,
                    "name": agg["names"][0] if agg["names"] else f"DID {did}",
                    "description": f"CBF/OVD identifier {did} ({', '.join(sorted(agg['modes']))})",
                    "brand": "mercedes",
                    "scope": ecu_scope,
                    "header": ",".join(sorted(agg["modes"])),
                    "ecu": ecu_q,
                    "aliases": agg["services"][:8],
                    "extra": {
                        "format": "ovd_json_did",
                        "bridge": bridge,
                        "did": did,
                        "modes": sorted(agg["modes"]),
                        "services": agg["services"],
                        "request_bytes": sorted(agg["requests"]),
                        "ecu": ecu_q,
                        "cbf_model": model_info,
                    },
                }
            )
        for pi, p in enumerate(patterns):
            add_pattern(p, ecu_q, pi, "pattern")
        for ci, c in enumerate(connections):
            add_pattern(c, ecu_q, ci, "connection")
        for di, d in enumerate(dtc_list):
            add_dtc(d, ecu_q, di)
        for ei, e in enumerate(errors):
            add_dtc(e, ecu_q, ei)
        # Parameters at ECU level (some OVD variants place them here).
        for pi, p in enumerate(ecu.get("parameters") or []):
            if not isinstance(p, dict):
                continue
            param_id = str(p.get("did") or p.get("identifier") or p.get("qualifier") or p.get("name") or f"param_{pi}")
            did_norm = normalize_hex_identifier(param_id) or param_id
            ident = make_iter_ident(seen_did_kind, f"param:{did_norm}")
            rows["dids_pids"].append(
                {
                    "kind": "cbf_parameter",
                    "identifier": ident,
                    "name": clean_text(p.get("name") or p.get("qualifier") or param_id, 300) or param_id,
                    "description": clean_text(p.get("description"), 4000),
                    "brand": "mercedes",
                    "scope": ecu_scope,
                    "header": clean_text(p.get("header") or p.get("service"), 60),
                    "ecu": ecu_q,
                    "unit": clean_text(p.get("unit"), 80),
                    "formula": clean_text(p.get("formula"), 300),
                    "aliases": [param_id] if param_id else [],
                    "extra": {
                        "format": "ovd_json_parameter",
                        "bridge": bridge,
                        "raw": p,
                        "cbf_model": model_info,
                    },
                }
            )
        # Coding domain fragments -> proxi_coding.
        for di, dom in enumerate(domains):
            dq = str(dom.get("qualifier") or f"domain_{di}")
            for fi, frag in enumerate(dom.get("fragments") or []):
                if not isinstance(frag, dict):
                    continue
                fq = str(frag.get("qualifier") or frag.get("name") or f"fragment_{fi}")
                ident_f = make_iter_ident(seen_proxi, f"{dq}:{fq}")
                bit_pos = frag.get("bit_pos")
                byte_index = bit_pos // 8 if isinstance(bit_pos, int) and bit_pos >= 0 else None
                rows["proxi_coding"].append(
                    {
                        "kind": "cbf_coding",
                        "identifier": ident_f,
                        "brand": "mercedes",
                        "platform": platform,
                        "scope": ecu_scope,
                        "byte_index": byte_index,
                        "feature": clean_text(frag.get("name") or fq, 300) or fq,
                        "values_json": {
                            "format": "ovd_json_coding",
                            "bridge": bridge,
                            "domain": dq,
                            "fragment": {
                                "qualifier": frag.get("qualifier"),
                                "name": frag.get("name"),
                                "bit_pos": bit_pos,
                                "bit_len": frag.get("bit_len"),
                                "subfragments": [
                                    {
                                        "label": sf.get("label"),
                                        "name": sf.get("name"),
                                        "qualifier": sf.get("qualifier"),
                                    }
                                    for sf in (frag.get("subfragments") or [])
                                    if isinstance(sf, dict)
                                ],
                            },
                            "cbf_model": model_info,
                        },
                        "notes": clean_text(frag.get("description") or dom.get("description"), 1500),
                        "aliases": [fq, dq],
                        "extra": {
                            "format": "ovd_json_coding",
                            "bridge": bridge,
                            "domain_index": di,
                            "fragment_index": fi,
                            "ecu": ecu_q,
                            "domain_qualifier": dq,
                            "bit_pos": bit_pos,
                            "bit_len": frag.get("bit_len"),
                        },
                    }
                )
    return rows


def _find_cbf_binary() -> Path | None:
    env_bin = os.environ.get("CBFPARSER_BIN", "").strip()
    if env_bin:
        p = Path(env_bin)
        if p.is_file() and os.access(p, os.X_OK):
            return p
        found = shutil.which(env_bin)
        if found:
            return Path(found)
        return None
    for name in ("cbf_parser", "CBFParser", "cbf-parser", "CBFParser.exe", "cbf_parser.exe"):
        found = shutil.which(name)
        if found:
            return Path(found)
    for base in (CBFPARSER_SRC_DIR, ROOT / "data" / "mercedes" / "open-vehicle-diag" / "CBFParser"):
        for profile in ("release", "debug"):
            for exe in ("cbf_parser", "CBFParser", "cbf_parser.exe", "CBFParser.exe"):
                candidate = base / "target" / profile / exe
                if candidate.is_file() and os.access(candidate, os.X_OK):
                    return candidate
    return None


def _cbf_preparsed_candidates(path: Path) -> list[Path]:
    cands = [
        path.with_suffix(".json"),
        Path(str(path) + ".json"),
    ]
    stem = path.stem
    for base in (CBF_PARSED_DIR, ROOT / "data" / "mercedes" / "cbf_parsed"):
        cands.extend(
            [
                base / f"{stem}.json",
                base / f"{stem.lower()}.json",
                base / f"{stem.upper()}.json",
            ]
        )
    # Deduplicate while preserving order.
    out: list[Path] = []
    seen: set[str] = set()
    for c in cands:
        key = str(c)
        if key not in seen:
            seen.add(key)
            out.append(c)
    return out


def _parse_ovd_file(json_path: Path, source: str, scope: str, *, platform: str, bridge: str) -> dict[str, list[dict]]:
    try:
        doc = json.loads(json_path.read_text(encoding="utf-8", errors="replace"))
    except Exception as exc:  # noqa: BLE001
        raise ByoError(f"invalid pre-parsed OVD JSON {json_path.name}: {exc}") from exc
    return parse_ovd_json_doc(doc, source, scope, platform=platform, bridge=bridge)


def bridge_cbf_file(path: Path, source: str) -> dict[str, list[dict]]:
    platform = path.stem
    scope = source
    errors: list[str] = []
    binary = _find_cbf_binary()
    if binary is not None:
        try:
            with tempfile.TemporaryDirectory(prefix="openlaunch-cbf-", dir=_tmp_base()) as tmp:
                proc = subprocess.run(
                    [str(binary), str(path.resolve())],
                    cwd=tmp,
                    capture_output=True,
                    text=True,
                    timeout=120,
                    check=False,
                )
                if proc.returncode == 0:
                    produced = sorted(Path(tmp).glob("*.json"))
                    if not produced:
                        produced = sorted(Path(tmp).rglob("*.json"))
                    if produced:
                        first = produced[0]
                        return _parse_ovd_file(
                            first,
                            source,
                            scope,
                            platform=platform,
                            bridge=f"cbf_parser_bin:{binary.name}",
                        )
                    # Some wrappers emit JSON on stdout instead of a file.
                    out = proc.stdout
                    start = out.find("{")
                    if start >= 0:
                        try:
                            doc = json.loads(out[start:])
                            return parse_ovd_json_doc(
                                doc,
                                source,
                                scope,
                                platform=platform,
                                bridge=f"cbf_parser_bin:{binary.name}",
                            )
                        except Exception as exc:  # noqa: BLE001
                            errors.append(f"binary stdout JSON invalid: {exc}")
                    else:
                        errors.append("CBFParser produced no JSON output")
                else:
                    errors.append(
                        f"CBFParser exited {proc.returncode}: "
                        f"{(proc.stderr or proc.stdout or '').strip()[:200]}"
                    )
        except Exception as exc:  # noqa: BLE001
            errors.append(f"CBFParser invocation failed: {exc}")
    else:
        errors.append("no CBFParser binary (set CBFPARSER_BIN or build cbf_parser)")

    for cand in _cbf_preparsed_candidates(path):
        if cand.is_file():
            try:
                return _parse_ovd_file(
                    cand,
                    source,
                    scope,
                    platform=platform,
                    bridge="preparsed_ovd_json",
                )
            except ByoError as exc:
                errors.append(str(exc))
    raise ByoError(
        "no CBFParser binary and no pre-parsed OVD JSON found (checked sibling "
        f"<stem>.json and data/mercedes/cbf_parsed/<stem>.json): {'; '.join(errors)}"
    )


# ---------------------------------------------------------------------------
# Toyota Techstream .ddb -> ddb2cat catalog bridge
# ---------------------------------------------------------------------------
def _tmp_base() -> str | None:
    return "/tmp/opencode" if Path("/tmp/opencode").is_dir() else None


def parse_ddb2cat_catalog(text: str, source: str, *, parser_note: str = "ddb2cat") -> dict[str, list[dict]]:
    rows: dict[str, list[dict]] = {t: [] for t in TABLES}
    catalog_meta: dict[str, str | None] = {
        "format": "ddb2cat_catalog_v2",
        "parser": parser_note,
        "vehicle": None,
        "region": None,
        "model": None,
    }
    current_ecu = ""
    seen_ecu: set[str] = set()
    seen_did: set[str] = set()
    seen_dtc: set[str] = set()
    for raw in text.splitlines():
        line = raw.rstrip("\r\n")
        if not line or line.startswith("#catalog"):
            if line.startswith("#catalog"):
                parts = line.split("|")
                for part in parts[2:]:
                    if part.startswith("vehicle="):
                        catalog_meta["vehicle"] = part.split("=", 1)[1]
                    elif part.startswith("region="):
                        catalog_meta["region"] = part.split("=", 1)[1]
                    elif part.startswith("model="):
                        catalog_meta["model"] = part.split("=", 1)[1]
            continue
        if line.startswith("L|"):
            continue
        fields = line.split("|")
        tag = fields[0]
        if tag == "B" and len(fields) >= 6:
            _, bid, name, address, probes, protocol = fields[:6]
            bid = bid.strip()
            if not bid:
                continue
            ident = make_iter_ident(seen_ecu, bid)
            address = address.strip()
            tx_id = None
            rx_id = None
            ext_addr = None
            if "/" in address:
                base, ext_addr = address.split("/", 1)
                try:
                    tx_id = f"0x{int(base, 16):03X}"
                    rx_id = f"0x{int(base, 16) + 8:03X}"
                except ValueError:
                    tx_id = base
            elif address:
                try:
                    tx_id = f"0x{int(address, 16):03X}"
                    rx_id = f"0x{int(address, 16) + 8:03X}"
                except ValueError:
                    tx_id = address
            current_ecu = bid
            rows["ecus"].append(
                {
                    "kind": "ddb_ecu",
                    "identifier": ident,
                    "name": name.strip() or bid,
                    "brand": "toyota",
                    "scope": f"{source}::{catalog_meta['region'] or ''}:{catalog_meta['vehicle'] or ''}",
                    "platform": catalog_meta["model"],
                    "vehicle": catalog_meta["vehicle"],
                    "tx_id": tx_id,
                    "rx_id": rx_id,
                    "protocol": protocol.strip(),
                    "aliases": [address] if address else [],
                    "extra": {
                        "format": "ddb2cat_catalog",
                        "parser": parser_note,
                        "ecu_id": bid,
                        "address": address,
                        "extended_address": ext_addr,
                        "probes": [p for p in probes.split(",") if p],
                        "protocol": protocol.strip(),
                        "vehicle": catalog_meta["vehicle"],
                        "region": catalog_meta["region"],
                        "model": catalog_meta["model"],
                    },
                }
            )
        elif tag == "P" and len(fields) >= 14:
            _, section, name, db_name, request, bit1, bit2, signed, mul, div, add, dec, unit, values = fields[:14]
            request = request.strip().upper()
            if not request:
                continue
            sid = request[:2]
            if sid == "22" and len(request) >= 6:
                ident_base = request[2:6]
                kind = "ddb_did"
            elif sid == "21" and len(request) >= 4:
                ident_base = request[2:]
                kind = "ddb_pid"
            else:
                ident_base = request
                kind = "ddb_parameter"
            ident = make_iter_ident(seen_did, f"{kind}:{ident_base}")
            try:
                byte1 = int(bit1)
                byte2 = int(bit2)
            except ValueError:
                byte1 = bit1
                byte2 = bit2
            formula = f"(raw * {mul or 1} / {div or 1} + {add or 0}) / 10^{dec or 0}"
            rows["dids_pids"].append(
                {
                    "kind": kind,
                    "identifier": ident_base,
                    "name": name.strip() or ident_base,
                    "description": clean_text(section, 500) or f"ddb2cat parameter {name.strip()} ({request})",
                    "brand": "toyota",
                    "scope": f"{source}::{catalog_meta['region'] or ''}:{catalog_meta['vehicle'] or ''}",
                    "header": request,
                    "ecu": current_ecu or None,
                    "unit": unit.strip() or None,
                    "formula": formula,
                    "aliases": [request] if request != ident_base else [],
                    "extra": {
                        "format": "ddb2cat_catalog",
                        "parser": parser_note,
                        "section": section,
                        "database_name": db_name,
                        "request": request,
                        "bit1": byte1,
                        "bit2": byte2,
                        "signed": signed,
                        "mul": mul,
                        "div": div,
                        "add": add,
                        "dec": dec,
                        "unit": unit,
                        "values": values,
                        "ecu": current_ecu or None,
                        "vehicle": catalog_meta["vehicle"],
                        "region": catalog_meta["region"],
                        "model": catalog_meta["model"],
                    },
                }
            )
            _ = ident  # ident uniqueness is enforced by table UNIQUE(kind,identifier,brand,scope)
        elif tag == "D" and len(fields) >= 3:
            _, code, description = fields[:3]
            code = code.strip().upper()
            if not code or code in seen_dtc:
                continue
            seen_dtc.add(code)
            rows["dtcs"].append(
                {
                    "code": code,
                    "brand": "toyota",
                    "scope": f"{source}::{catalog_meta['region'] or ''}:{catalog_meta['vehicle'] or ''}",
                    "title": code,
                    "description": clean_text(description, 4000) or f"ddb2cat DTC {code}",
                    "extra": {
                        "format": "ddb2cat_catalog",
                        "parser": parser_note,
                        "ecu": current_ecu or None,
                        "vehicle": catalog_meta["vehicle"],
                        "region": catalog_meta["region"],
                        "model": catalog_meta["model"],
                    },
                }
            )
    return rows


def classify_ddb_path(path: Path) -> tuple[str, Path | None, str | None]:
    """Return ("techstream", root, region) or ("standalone", None, reason)."""
    p = path.resolve()
    parent = p.parent
    if parent.name.upper() != "DB":
        return (
            "standalone",
            None,
            "standalone .ddb is not inside a Techstream <region>/DB/ layout; "
            "quarantined (use ddb2cat on your own Techstream install folder)",
        )
    region_dir = parent.parent
    root = region_dir.parent
    region = region_dir.name or None
    if not (root / region_dir.name / "DB" / "Toyota.ddb").is_file():
        return (
            "standalone",
            None,
            "standalone .ddb is not inside a valid Techstream <region>/DB/ folder "
            "(missing Toyota.ddb); quarantined",
        )
    return ("techstream", root, region)


def _ddb2cat_path() -> Path | None:
    for candidate in (
        DDB2CAT_PARSER,
        ROOT / "data" / "toyota" / "ddb2cat" / "ddb2cat.py",
    ):
        if candidate.is_file():
            return candidate
    return None


def process_ddb_techstream(
    root: Path, region: str | None, source: str
) -> tuple[dict[str, list[dict]], dict]:
    parser = _ddb2cat_path()
    if parser is None:
        raise ByoError("ddb2cat.py not found under data/toyota/ddb2cat")
    base_cmd = [sys.executable, "-B", str(parser)]
    root_args = [str(root)]
    region_args = ["--region", region] if region else []
    try:
        listing = subprocess.run(
            base_cmd + ["vehicles", *root_args, *region_args],
            capture_output=True,
            text=True,
            timeout=120,
            check=False,
        )
    except Exception as exc:  # noqa: BLE001
        raise ByoError(f"failed to launch ddb2cat vehicles: {exc}") from exc
    if listing.returncode != 0:
        raise ByoError(
            f"ddb2cat vehicles failed (exit {listing.returncode}): "
            f"{(listing.stderr or listing.stdout).strip()[:300]}"
        )
    vehicles: list[tuple[str, str]] = []
    for line in listing.stdout.splitlines():
        m = re.match(r"^\s*(\S+)\s+([0-9A-Fa-f]{2,8})\s+", line)
        if m:
            reg, vid = m.group(1), m.group(2)
            if reg.lower() in ("model", "region"):
                continue
            vehicles.append((reg, vid))
    rows: dict[str, list[dict]] = {t: [] for t in TABLES}
    built = 0
    catalogs = 0
    failures: list[str] = []
    for reg, vid in vehicles:
        cmd = base_cmd + ["build", *root_args, "--vehicle", vid]
        if region:
            cmd += ["--region", region]
        elif reg and reg not in ("", "stdout"):
            cmd += ["--region", reg]
        try:
            proc = subprocess.run(
                cmd, capture_output=True, text=True, timeout=120, check=False
            )
        except Exception as exc:  # noqa: BLE001
            failures.append(f"{reg}/{vid}: {exc}")
            continue
        if proc.returncode != 0 or not proc.stdout.strip():
            failures.append(
                f"{reg}/{vid}: exit {proc.returncode} "
                f"{(proc.stderr or proc.stdout).strip()[:120]}"
            )
            continue
        built += 1
        part = parse_ddb2cat_catalog(proc.stdout, source, parser_note="ddb2cat.py")
        catalogs += 1
        for table in TABLES:
            rows[table].extend(part.get(table, []))
    if built == 0:
        detail = "; ".join(failures[:3]) if failures else "no vehicles found"
        raise ByoError(f"ddb2cat built no catalogs: {detail}")
    return rows, {
        "vehicles_listed": len(vehicles),
        "catalogs_built": catalogs,
        "failures": failures[:10],
    }


# ---------------------------------------------------------------------------
# ASAM MCD-JSON (bri3d/mcd-diag-rs mcd-extract output) bridge
# ---------------------------------------------------------------------------
def _mcd_strip_html(value) -> str | None:
    text = clean_text(value)
    if not text:
        return None
    if "<" in text and ">" in text:
        text = re.sub(r"<br\s*/?>", "\n", text, flags=re.IGNORECASE)
        text = re.sub(r"</p\s*>", "\n", text, flags=re.IGNORECASE)
        text = re.sub(r"<[^>]+>", "", text)
        text = html_lib.unescape(text)
        text = clean_text(text)
    return text


def _mcd_display_name(item: dict, *, fallback: str | None = None) -> str | None:
    if not isinstance(item, dict):
        return fallback
    for key in ("translated_name", "long_name", "name", "long_name_id", "short_name"):
        val = clean_text(item.get(key))
        if val:
            return val
    return fallback


def _mcd_identifier_int(value) -> int | None:
    if value is None or isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value
    if isinstance(value, float):
        return int(value)
    text = str(value).strip()
    if not text:
        return None
    try:
        return int(text, 0)
    except ValueError:
        pass
    if all(ch in "0123456789abcdefABCDEF" for ch in text):
        try:
            return int(text, 16)
        except ValueError:
            pass
    return None


def _mcd_hex_id(value, width: int = 2) -> str | None:
    if value is None:
        return None
    if isinstance(value, int) and not isinstance(value, bool):
        return f"0x{value:0{width}X}"
    text = str(value).strip()
    if not text:
        return None
    return text


def _mcd_can_id(value) -> str | None:
    if value is None:
        return None
    if isinstance(value, int) and not isinstance(value, bool):
        return f"0x{value:X}"
    text = str(value).strip()
    if not text:
        return None
    try:
        return f"0x{int(text, 0):X}"
    except ValueError:
        return text


def _mcd_hex_payload(value) -> str | None:
    if value is None:
        return None
    if isinstance(value, list):
        try:
            return "".join(f"{int(b) & 0xFF:02X}" for b in value)
        except (TypeError, ValueError):
            return None
    text = re.sub(r"[^0-9A-Fa-f]", "", str(value)).upper()
    return text or None


def _mcd_limit_value(limit):
    if isinstance(limit, dict):
        if "value" in limit:
            return limit.get("value")
        if any(k in limit for k in ("short_label", "validity")):
            return limit.get("short_label") or limit.get("validity")
    return limit


def _mcd_dop_summary(dop, depth: int = 0) -> dict | None:
    if not isinstance(dop, dict) or depth > 12:
        return None
    if "#error" in dop:
        return {"error": clean_text(dop.get("#error"), 500)}
    dtype = str(dop.get("type") or "").upper()
    if dtype == "DOP" or (not dtype and "coded_base_data_type" in dop):
        out: dict = {
            "type": "DOP",
            "coded_base_data_type": dop.get("coded_base_data_type"),
            "diag_coded_type": dop.get("diag_coded_type"),
            "bit_length": dop.get("bit_length"),
            "bit_mask": dop.get("bit_mask"),
            "encoding": dop.get("encoding"),
            "endianness": dop.get("endianness"),
            "physical_base_data_type": dop.get("physical_base_data_type"),
            "display_radix": dop.get("display_radix"),
            "precision": dop.get("precision"),
            "min_length": dop.get("min_length"),
            "max_length": dop.get("max_length"),
            "termination": dop.get("termination"),
            "compu_category": dop.get("compu_category"),
            "compu_default_value": dop.get("compu_default_value"),
            "length_key_short_name": dop.get("length_key_short_name"),
        }
        units = dop.get("units")
        if isinstance(units, dict):
            out["units"] = {
                "display_name": clean_text(units.get("display_name")),
                "long_name": clean_text(units.get("long_name")),
                "long_name_id": clean_text(units.get("long_name_id")),
                "translated_name": clean_text(units.get("translated_name")),
                "description": _mcd_strip_html(units.get("description")),
                "factor_si_to_unit": units.get("factor_si_to_unit"),
                "offset_si_to_unit": units.get("offset_si_to_unit"),
                "label": clean_text(units.get("display_name"))
                or clean_text(units.get("long_name"))
                or clean_text(units.get("translated_name")),
            }
        compu_scale = dop.get("compu_scale")
        if isinstance(compu_scale, dict):
            out["compu_scale"] = {
                "formula": clean_text(compu_scale.get("formula")),
                "coded_lower_limit": _mcd_limit_value(compu_scale.get("coded_lower_limit")),
                "coded_upper_limit": _mcd_limit_value(compu_scale.get("coded_upper_limit")),
                "physical_lower_limit": _mcd_limit_value(compu_scale.get("physical_lower_limit")),
                "physical_upper_limit": _mcd_limit_value(compu_scale.get("physical_upper_limit")),
            }
        scales = dop.get("compu_scales")
        if isinstance(scales, list) and scales:
            out["compu_scales"] = [
                {
                    "lower_limit": _mcd_limit_value(s.get("lower_limit")),
                    "upper_limit": _mcd_limit_value(s.get("upper_limit")),
                    "long_name": clean_text(s.get("long_name")),
                    "long_name_id": clean_text(s.get("long_name_id")),
                    "translated_name": clean_text(s.get("translated_name")),
                    "label": clean_text(s.get("translated_name"))
                    or clean_text(s.get("long_name")),
                    "formula": clean_text(s.get("formula")),
                    "coded_lower_limit": _mcd_limit_value(s.get("coded_lower_limit")),
                    "coded_upper_limit": _mcd_limit_value(s.get("coded_upper_limit")),
                    "physical_lower_limit": _mcd_limit_value(s.get("physical_lower_limit")),
                    "physical_upper_limit": _mcd_limit_value(s.get("physical_upper_limit")),
                }
                for s in scales
                if isinstance(s, dict)
            ]
        constraint = dop.get("internal_constraint")
        if isinstance(constraint, dict):
            out["internal_constraint"] = {
                "lower_limit": _mcd_limit_value(constraint.get("lower_limit")),
                "upper_limit": _mcd_limit_value(constraint.get("upper_limit")),
            }
        return out
    if dtype == "STRUCTURE" or ("parameters" in dop and "structure" not in dop):
        return _mcd_structure_summary(dop, depth + 1)
    out = {"type": dtype or None}
    structure = dop.get("structure") or dop.get("basic_structure")
    if isinstance(structure, dict):
        out["structure"] = _mcd_structure_summary(structure, depth + 1)
    if "switch_key" in dop and isinstance(dop.get("switch_key"), dict):
        out["switch_key"] = _mcd_dop_summary(dop.get("switch_key"), depth + 1)
    cases = dop.get("cases")
    if isinstance(cases, list) and cases:
        out["cases"] = [
            {
                "short_name": c.get("short_name"),
                "long_name": c.get("long_name"),
                "lower_limit": _mcd_limit_value(c.get("lower_limit")),
                "upper_limit": _mcd_limit_value(c.get("upper_limit")),
                "structure": _mcd_structure_summary(c.get("structure"), depth + 1),
            }
            for c in cases
            if isinstance(c, dict)
        ]
    default_case = dop.get("default_case")
    if isinstance(default_case, dict):
        out["default_case"] = {
            "short_name": default_case.get("short_name"),
            "long_name": default_case.get("long_name"),
            "structure": _mcd_structure_summary(default_case.get("structure"), depth + 1),
        }
    for key in (
        "fixed_number_of_items",
        "item_byte_size",
        "min_repeats",
        "max_repeats",
        "termination_value",
    ):
        if key in dop:
            out[key] = dop.get(key)
    return out


def _mcd_structure_summary(structure, depth: int = 0) -> dict | None:
    if not isinstance(structure, dict) or depth > 12:
        return None
    params = []
    for p in structure.get("parameters") or []:
        if not isinstance(p, dict):
            continue
        params.append(
            {
                "long_name": clean_text(p.get("long_name")),
                "translated_name": clean_text(p.get("translated_name")),
                "long_name_id": clean_text(p.get("long_name_id")),
                "short_name": clean_text(p.get("short_name")),
                "byte_position": p.get("byte_position"),
                "bit_position": p.get("bit_position"),
                "parameter_type": p.get("parameter_type"),
                "default_value": p.get("default_value"),
                "constant": p.get("constant"),
                "sysparam": clean_text(p.get("sysparam")),
                "dop": _mcd_dop_summary(p.get("dop"), depth + 1),
            }
        )
    return {
        "long_name": clean_text(structure.get("long_name")),
        "description": _mcd_strip_html(structure.get("description")),
        "byte_size": structure.get("byte_size"),
        "parameters": params,
    }


def _mcd_iter_leaf_dops(dop):
    if not isinstance(dop, dict):
        return
    if "#error" in dop:
        return
    dtype = str(dop.get("type") or "").upper()
    if dtype == "DOP" or (not dtype and "coded_base_data_type" in dop):
        yield dop
        return
    for key in ("structure", "basic_structure"):
        sub = dop.get(key)
        if isinstance(sub, dict):
            for p in sub.get("parameters") or []:
                if isinstance(p, dict):
                    yield from _mcd_iter_leaf_dops(p.get("dop"))
    for case_key in ("cases",):
        for case in dop.get(case_key) or []:
            if isinstance(case, dict):
                sub = case.get("structure")
                if isinstance(sub, dict):
                    for p in sub.get("parameters") or []:
                        if isinstance(p, dict):
                            yield from _mcd_iter_leaf_dops(p.get("dop"))
    default_case = dop.get("default_case")
    if isinstance(default_case, dict):
        sub = default_case.get("structure")
        if isinstance(sub, dict):
            for p in sub.get("parameters") or []:
                if isinstance(p, dict):
                    yield from _mcd_iter_leaf_dops(p.get("dop"))


def _mcd_structure_scaling(structure) -> dict:
    out: dict = {
        "unit": None,
        "formula": None,
        "compu_category": None,
        "value_table": [],
        "min_value": None,
        "max_value": None,
        "dop_refs": [],
    }
    if not isinstance(structure, dict):
        return out
    for p in structure.get("parameters") or []:
        if not isinstance(p, dict):
            continue
        for leaf in _mcd_iter_leaf_dops(p.get("dop")):
            units = leaf.get("units")
            if out["unit"] is None and isinstance(units, dict):
                out["unit"] = (
                    clean_text(units.get("display_name"))
                    or clean_text(units.get("long_name"))
                    or clean_text(units.get("translated_name"))
                )
            compu_scale = leaf.get("compu_scale")
            if out["formula"] is None and isinstance(compu_scale, dict):
                out["formula"] = clean_text(compu_scale.get("formula"))
            if out["compu_category"] is None and leaf.get("compu_category"):
                out["compu_category"] = clean_text(leaf.get("compu_category"))
            scales = leaf.get("compu_scales")
            if isinstance(scales, list):
                for s in scales:
                    if not isinstance(s, dict):
                        continue
                    label = clean_text(s.get("translated_name")) or clean_text(s.get("long_name"))
                    if label is not None:
                        out["value_table"].append(
                            {
                                "lower_limit": _mcd_limit_value(s.get("lower_limit")),
                                "upper_limit": _mcd_limit_value(s.get("upper_limit")),
                                "label": label,
                            }
                        )
                    if out["formula"] is None and clean_text(s.get("formula")):
                        out["formula"] = clean_text(s.get("formula"))
            constraint = leaf.get("internal_constraint")
            if isinstance(constraint, dict):
                lower = _mcd_limit_value(constraint.get("lower_limit"))
                upper = _mcd_limit_value(constraint.get("upper_limit"))
                if out["min_value"] is None and lower is not None:
                    out["min_value"] = str(lower)
                if out["max_value"] is None and upper is not None:
                    out["max_value"] = str(upper)
            if leaf.get("coded_base_data_type"):
                out["dop_refs"].append(
                    {
                        "coded_base_data_type": leaf.get("coded_base_data_type"),
                        "bit_length": leaf.get("bit_length"),
                        "bit_mask": leaf.get("bit_mask"),
                        "compu_category": leaf.get("compu_category"),
                    }
                )
    return out


def _mcd_structure_parameters(structure) -> list[dict]:
    if not isinstance(structure, dict):
        return []
    out = []
    for p in structure.get("parameters") or []:
        if not isinstance(p, dict):
            continue
        leaf = next(iter(_mcd_iter_leaf_dops(p.get("dop"))), {})
        units = leaf.get("units")
        unit = None
        if isinstance(units, dict):
            unit = (
                clean_text(units.get("display_name"))
                or clean_text(units.get("long_name"))
                or clean_text(units.get("translated_name"))
            )
        formula = None
        compu_scale = leaf.get("compu_scale")
        if isinstance(compu_scale, dict):
            formula = clean_text(compu_scale.get("formula"))
        value_table = []
        scales = leaf.get("compu_scales")
        if isinstance(scales, list):
            for s in scales:
                if not isinstance(s, dict):
                    continue
                label = clean_text(s.get("translated_name")) or clean_text(s.get("long_name"))
                if label is not None:
                    value_table.append(
                        {
                            "lower_limit": _mcd_limit_value(s.get("lower_limit")),
                            "upper_limit": _mcd_limit_value(s.get("upper_limit")),
                            "label": label,
                        }
                    )
                if formula is None and clean_text(s.get("formula")):
                    formula = clean_text(s.get("formula"))
        out.append(
            {
                "name": _mcd_display_name(p),
                "long_name": clean_text(p.get("long_name")),
                "translated_name": clean_text(p.get("translated_name")),
                "long_name_id": clean_text(p.get("long_name_id")),
                "short_name": clean_text(p.get("short_name")),
                "byte_position": p.get("byte_position"),
                "bit_position": p.get("bit_position"),
                "parameter_type": p.get("parameter_type"),
                "bit_length": leaf.get("bit_length"),
                "bit_mask": leaf.get("bit_mask"),
                "coded_base_data_type": leaf.get("coded_base_data_type"),
                "compu_category": leaf.get("compu_category"),
                "unit": unit,
                "formula": formula,
                "value_table": value_table,
            }
        )
    return out


def _mcd_did_list(doc, path: Path) -> list:
    if isinstance(doc, list):
        return doc
    if isinstance(doc, dict):
        for key in ("dids", "definitions", "items", "entries"):
            if isinstance(doc.get(key), list):
                return doc[key]
        if "did" in doc:
            return [doc]
    raise ByoError(f"invalid MCD JSON {path.name}: expected an array of DID definitions")


def _mcd_did_rows(
    items: list,
    source: str,
    scope: str,
    *,
    kind: str,
    category: str,
    header: str,
    service: str,
) -> list[dict]:
    rows: list[dict] = []
    seen: set[str] = set()
    for item in items:
        if not isinstance(item, dict):
            continue
        did_val = _mcd_identifier_int(item.get("did"))
        if did_val is None:
            continue
        did_hex = f"{did_val:04X}" if did_val <= 0xFFFF else f"{did_val:08X}"
        ident = make_iter_ident(seen, did_hex)
        name = _mcd_display_name(item, fallback=f"DID 0x{did_hex}")
        structure = item.get("structure")
        scaling = _mcd_structure_scaling(structure)
        params = _mcd_structure_parameters(structure)
        description = _mcd_strip_html(item.get("description"))
        if description is None and category == "ADP":
            description = f"MCD adaptation DID 0x{did_hex} ({service})"
        elif description is None:
            description = f"MCD DID 0x{did_hex} ({service})"
        rows.append(
            {
                "kind": kind,
                "identifier": ident,
                "name": name,
                "description": description,
                "brand": "vag",
                "scope": scope,
                "header": header,
                "ecu": None,
                "unit": scaling.get("unit"),
                "formula": scaling.get("formula"),
                "min_value": scaling.get("min_value"),
                "max_value": scaling.get("max_value"),
                "aliases": [
                    x
                    for x in (
                        clean_text(item.get("long_name_id")),
                        clean_text(item.get("long_name")),
                    )
                    if x and x != name
                ],
                "extra": {
                    "format": "mcd_json",
                    "category": category,
                    "file": Path(source).name,
                    "did": did_val,
                    "did_hex": f"0x{did_hex}",
                    "long_name": clean_text(item.get("long_name")),
                    "long_name_id": clean_text(item.get("long_name_id")),
                    "translated_name": clean_text(item.get("translated_name")),
                    "services": [service],
                    "direction": "read" if category == "MWB" else "read/write",
                    "adaptation": category == "ADP",
                    "byte_position": item.get("byte_position"),
                    "bit_position": item.get("bit_position"),
                    "byte_size": (structure or {}).get("byte_size")
                    if isinstance(structure, dict)
                    else None,
                    "unit": scaling.get("unit"),
                    "formula": scaling.get("formula"),
                    "compu_category": scaling.get("compu_category"),
                    "value_table": scaling.get("value_table") or [],
                    "dop_refs": scaling.get("dop_refs") or [],
                    "parameters": params,
                    "structure": _mcd_structure_summary(structure),
                },
            }
        )
    return rows


def _mcd_routing_rows(doc, source: str, scope: str) -> dict[str, list[dict]]:
    rows: dict[str, list[dict]] = {t: [] for t in TABLES}
    if not isinstance(doc, dict):
        raise ByoError("invalid MCD routing.json: root must be an object")
    platform = clean_text(doc.get("platform")) or "unknown"
    addresses = doc.get("addresses") if isinstance(doc.get("addresses"), dict) else {}
    links = doc.get("links") if isinstance(doc.get("links"), dict) else {}
    seen_ecu: set[str] = set()
    for bv, addr in sorted(addresses.items()):
        if not isinstance(addr, dict):
            continue
        link = links.get(bv) if isinstance(links.get(bv), dict) else {}
        raw_proto = addr.get("protocol")
        proto_norm = "KWP2000_TP2.0" if str(raw_proto or "").lower().startswith("kwp") else (
            "UDS" if not raw_proto or str(raw_proto).lower() == "uds" else str(raw_proto)
        )
        tx = _mcd_can_id(addr.get("tx"))
        rx = _mcd_can_id(addr.get("rx"))
        func_tx = _mcd_can_id(addr.get("func_tx"))
        link_name = (
            clean_text(link.get("translated_name"))
            or clean_text(link.get("long_name"))
            or clean_text(link.get("short_name"))
        )
        ident = make_iter_ident(seen_ecu, str(bv))
        rows["ecus"].append(
            {
                "kind": "mcd_base_variant",
                "identifier": ident,
                "name": link_name or str(bv),
                "brand": "vag",
                "scope": scope,
                "platform": platform,
                "vehicle": platform,
                "tx_id": tx,
                "rx_id": rx,
                "protocol": proto_norm,
                "keys": {
                    "address": addr,
                    "protocol": raw_proto,
                    "tp20": addr.get("tp20"),
                    "doip": addr.get("doip"),
                    "func_tx": func_tx,
                    "logical_link": link or None,
                },
                "aliases": [
                    x
                    for x in (
                        str(bv),
                        clean_text(link.get("short_name")),
                        clean_text(link.get("long_name")),
                    )
                    if x and x != (link_name or str(bv))
                ],
                "extra": {
                    "format": "mcd_json_routing",
                    "category": "routing",
                    "file": Path(source).name,
                    "platform": platform,
                    "bv_short_name": str(bv),
                    "address": addr,
                    "tx": tx,
                    "rx": rx,
                    "func_tx": func_tx,
                    "protocol": raw_proto or "Uds",
                    "tp20": addr.get("tp20"),
                    "doip": addr.get("doip"),
                    "logical_link": link or None,
                },
            }
        )
    for bv, link in sorted(links.items()):
        if not isinstance(link, dict):
            continue
        lname = (
            clean_text(link.get("translated_name"))
            or clean_text(link.get("long_name"))
            or clean_text(link.get("short_name"))
            or str(bv)
        )
        ident = make_iter_ident(seen_ecu, f"{bv}:link")
        rows["ecus"].append(
            {
                "kind": "mcd_logical_link",
                "identifier": ident,
                "name": lname,
                "brand": "vag",
                "scope": scope,
                "platform": platform,
                "vehicle": platform,
                "protocol": "MCD_VI",
                "keys": {
                    "bv_short_name": str(bv),
                    "logical_link": link,
                    "address": addresses.get(bv) if isinstance(addresses.get(bv), dict) else None,
                },
                "aliases": [
                    x
                    for x in (
                        str(bv),
                        clean_text(link.get("short_name")),
                        clean_text(link.get("long_name")),
                        clean_text(link.get("long_name_id")),
                    )
                    if x and x != lname
                ],
                "extra": {
                    "format": "mcd_json_routing",
                    "category": "routing_link",
                    "file": Path(source).name,
                    "platform": platform,
                    "bv_short_name": str(bv),
                    "logical_link": link,
                    "address": addresses.get(bv)
                    if isinstance(addresses.get(bv), dict)
                    else None,
                },
            }
        )
    return rows


def parse_mcd_json_file(
    path: Path, source: str | None = None, scope: str | None = None
) -> dict[str, list[dict]]:
    """Parse one ASAM MCD-JSON (mcd-extract) file into unified-schema rows.

    File prefixes follow ``mcd-schema``'s ``dispatch_section!`` mapping:
    ``MWB_`` / ``ADP_`` / ``VRC_`` (arrays of ``DidDef``), ``BS_``
    (``BasicSettingsFile``), ``OT_`` (``OutputTestsFile``), ``SVC_``
    (``ServicesFile``), ``DTCDOP_`` (array of ``Dtc``), ``FF_``, ``PAT_``,
    and ``routing.json`` (``RoutingTable``).
    """
    path = Path(path)
    source = source or display_source(path)
    scope = scope or source
    try:
        doc = json.loads(path.read_text(encoding="utf-8", errors="replace"))
    except Exception as exc:  # noqa: BLE001
        raise ByoError(f"invalid MCD JSON {path.name}: {exc}") from exc

    rows: dict[str, list[dict]] = {t: [] for t in TABLES}
    stem = path.stem
    name_upper = path.name.upper()
    if path.name.lower() == "routing.json" or stem.lower() == "routing":
        return _mcd_routing_rows(doc, source, scope)

    if name_upper.startswith("MWB_"):
        items = _mcd_did_list(doc, path)
        rows["dids_pids"].extend(
            _mcd_did_rows(
                items,
                source,
                scope,
                kind="mcd_did",
                category="MWB",
                header="0x22",
                service="0x22",
            )
        )
        return rows
    if name_upper.startswith("ADP_"):
        items = _mcd_did_list(doc, path)
        rows["dids_pids"].extend(
            _mcd_did_rows(
                items,
                source,
                scope,
                kind="mcd_adaptation",
                category="ADP",
                header="0x22/0x2E",
                service="0x22/0x2E",
            )
        )
        return rows
    if name_upper.startswith("VRC_"):
        items = _mcd_did_list(doc, path)
        seen: set[str] = set()
        for item in items:
            if not isinstance(item, dict):
                continue
            did_val = _mcd_identifier_int(item.get("did"))
            if did_val is None:
                continue
            did_hex = f"{did_val:04X}" if did_val <= 0xFFFF else f"{did_val:08X}"
            ident = make_iter_ident(seen, did_hex)
            name = _mcd_display_name(item, fallback=f"VAG coding 0x{did_hex}")
            structure = item.get("structure")
            params = _mcd_structure_parameters(structure)
            scaling = _mcd_structure_scaling(structure)
            description = _mcd_strip_html(item.get("description"))
            rows["proxi_coding"].append(
                {
                    "kind": "mcd_long_coding",
                    "identifier": ident,
                    "brand": "vag",
                    "platform": stem,
                    "scope": scope,
                    "byte_index": None,
                    "bit_mask": None,
                    "feature": name or f"VAG coding 0x{did_hex}",
                    "values_json": {
                        "format": "mcd_json_vrc",
                        "category": "VRC",
                        "did": did_val,
                        "did_hex": f"0x{did_hex}",
                        "service": "0x22/0x2E",
                        "long_name": clean_text(item.get("long_name")),
                        "long_name_id": clean_text(item.get("long_name_id")),
                        "translated_name": clean_text(item.get("translated_name")),
                        "description": description,
                        "byte_size": (structure or {}).get("byte_size")
                        if isinstance(structure, dict)
                        else None,
                        "parameters": params,
                        "structure": _mcd_structure_summary(structure),
                    },
                    "notes": description or clean_text(item.get("long_name")) or f"VAG long coding 0x{did_hex}",
                    "aliases": [
                        x
                        for x in (
                            clean_text(item.get("long_name_id")),
                            clean_text(item.get("long_name")),
                        )
                        if x and x != (name or "")
                    ],
                    "extra": {
                        "format": "mcd_json",
                        "category": "VRC",
                        "file": path.name,
                        "did": did_val,
                        "did_hex": f"0x{did_hex}",
                        "services": ["0x22", "0x2E"],
                        "long_coding": did_val == 0x0600,
                        "unit": scaling.get("unit"),
                        "formula": scaling.get("formula"),
                        "value_table": scaling.get("value_table") or [],
                        "parameters": params,
                    },
                }
            )
        return rows

    if name_upper.startswith("BS_"):
        if not isinstance(doc, dict):
            raise ByoError(f"invalid MCD JSON {path.name}: expected BasicSettingsFile object")
        ev_short = clean_text(doc.get("ev_short_name")) or stem
        seen_r: set[str] = set()
        for idx, routine in enumerate(doc.get("routines") or []):
            if not isinstance(routine, dict):
                continue
            rid_val = _mcd_identifier_int(routine.get("rid"))
            rid_hex = f"{rid_val:04X}" if rid_val is not None else f"routine_{idx}"
            ident = make_iter_ident(seen_r, rid_hex)
            name = clean_text(routine.get("name")) or clean_text(routine.get("long_name")) or f"Routine {rid_hex}"
            request_summary = _mcd_structure_summary(routine.get("request"))
            result_summary = _mcd_structure_summary(routine.get("result"))
            routine_long = clean_text(routine.get("long_name"))
            options = json_compact(
                {
                    "service_id": "0x31",
                    "subfunctions": ["0x01", "0x02", "0x03"],
                    "routine_id": f"0x{rid_hex}",
                    "request": request_summary,
                }
            )
            rows["routines"].append(
                {
                    "kind": "mcd_basic_setting",
                    "identifier": ident,
                    "name": name,
                    "description": routine_long or f"MCD basic settings routine 0x{rid_hex}",
                    "ecu": ev_short,
                    "routine_id": f"0x{rid_hex}" if rid_val is not None else None,
                    "options": options,
                    "brand": "vag",
                    "scope": scope,
                    "extra": {
                        "format": "mcd_json",
                        "category": "BS",
                        "file": path.name,
                        "ev_short_name": ev_short,
                        "long_name": routine_long,
                        "rid": rid_val,
                        "rid_hex": f"0x{rid_hex}" if rid_val is not None else None,
                        "services": ["0x31 0x01", "0x31 0x02", "0x31 0x03"],
                        "request": request_summary,
                        "result": result_summary,
                    },
                }
            )
        return rows

    if name_upper.startswith("OT_"):
        if not isinstance(doc, dict):
            raise ByoError(f"invalid MCD JSON {path.name}: expected OutputTestsFile object")
        ev_short = clean_text(doc.get("ev_short_name")) or stem
        seen_t: set[str] = set()
        for idx, test in enumerate(doc.get("tests") or []):
            if not isinstance(test, dict):
                continue
            did_val = _mcd_identifier_int(test.get("did"))
            did_hex = f"{did_val:04X}" if did_val is not None else f"test_{idx}"
            ident = make_iter_ident(seen_t, did_hex)
            name = clean_text(test.get("name")) or clean_text(test.get("long_name")) or f"Output test 0x{did_hex}"
            embeds = bool(test.get("embeds_control_parameter"))
            control_summary = _mcd_structure_summary(test.get("control_data"))
            ctrl_val = 0x03
            ctrl_source = "prepend_default"
            control_struct = test.get("control_data")
            if isinstance(control_struct, dict):
                first_param = next(
                    (p for p in control_struct.get("parameters") or [] if isinstance(p, dict)),
                    None,
                )
                if first_param is not None:
                    const = first_param.get("constant") or first_param.get("default_value")
                    if isinstance(const, dict):
                        const = const.get("value")
                    candidate = _mcd_identifier_int(const)
                    if candidate is not None and 0 <= candidate <= 3:
                        ctrl_val = candidate
                        ctrl_source = "embedded_constant" if embeds else "first_param_constant"
            ctrl_hex = f"0x{ctrl_val:02X}"
            options = json_compact(
                {
                    "service_id": "0x2F",
                    "did": did_hex,
                    "did_hex": f"0x{did_hex}",
                    "control_parameter": ctrl_hex,
                    "control_parameter_value": ctrl_val,
                    "embeds_control_parameter": embeds,
                }
            )
            rows["routines"].append(
                {
                    "kind": "mcd_io_control",
                    "identifier": ident,
                    "name": name,
                    "description": clean_text(test.get("long_name")) or f"MCD output test 0x{did_hex}",
                    "ecu": ev_short,
                    "routine_id": f"0x{did_hex}" if did_val is not None else None,
                    "options": options,
                    "brand": "vag",
                    "scope": scope,
                    "extra": {
                        "format": "mcd_json",
                        "category": "OT",
                        "file": path.name,
                        "ev_short_name": ev_short,
                        "did": did_val,
                        "did_hex": f"0x{did_hex}",
                        "embeds_control_parameter": embeds,
                        "control_parameter": ctrl_hex,
                        "control_parameter_value": ctrl_val,
                        "control_parameter_source": ctrl_source,
                        "service_id": "0x2F",
                        "control_data": control_summary,
                    },
                }
            )
        return rows

    if name_upper.startswith("SVC_"):
        if not isinstance(doc, dict):
            raise ByoError(f"invalid MCD JSON {path.name}: expected ServicesFile object")
        bv_short = clean_text(doc.get("bv_short_name")) or stem
        seen_svc: set[str] = set()
        seen_clear: set[str] = set()
        for idx, svc in enumerate(doc.get("services") or []):
            if not isinstance(svc, dict):
                continue
            short = clean_text(svc.get("short_name")) or f"service_{idx}"
            name = (
                clean_text(svc.get("translated_name"))
                or clean_text(svc.get("long_name"))
                or short
            )
            semantic = clean_text(svc.get("semantic")) or ""
            req_hex = _mcd_hex_payload(svc.get("request_bytes"))
            header = f"0x{int(req_hex[:2], 16):02X}" if req_hex and len(req_hex) >= 2 else None
            ident = make_iter_ident(seen_svc, short)
            request_summary = _mcd_structure_summary(svc.get("request"))
            response_summary = _mcd_structure_summary(svc.get("pos_response"))
            rows["dids_pids"].append(
                {
                    "kind": "mcd_service",
                    "identifier": ident,
                    "name": name,
                    "description": clean_text(svc.get("long_name")) or f"MCD service {short}",
                    "brand": "vag",
                    "scope": scope,
                    "header": header,
                    "ecu": bv_short,
                    "aliases": [short] if short and short != name else [],
                    "extra": {
                        "format": "mcd_json",
                        "category": "SVC",
                        "file": path.name,
                        "bv_short_name": bv_short,
                        "service_id": header,
                        "short_name": short,
                        "long_name": clean_text(svc.get("long_name")),
                        "long_name_id": clean_text(svc.get("long_name_id")),
                        "translated_name": clean_text(svc.get("translated_name")),
                        "semantic": semantic or None,
                        "addressing": svc.get("addressing"),
                        "source_layer": clean_text(svc.get("source_layer")),
                        "request_bytes": req_hex,
                        "request": request_summary,
                        "pos_response": response_summary,
                    },
                }
            )
            if semantic.upper() == "FAULTCLEAR" or header == "0x14":
                clear_ident = make_iter_ident(seen_clear, short or "FAULTCLEAR")
                options = json_compact(
                    {
                        "service_id": "0x14",
                        "semantic": "FAULTCLEAR",
                        "request_bytes": req_hex,
                        "addressing": svc.get("addressing"),
                        "bv_short_name": bv_short,
                    }
                )
                rows["routines"].append(
                    {
                        "kind": "mcd_clear_dtc",
                        "identifier": clear_ident,
                        "name": name,
                        "description": clean_text(svc.get("long_name"))
                        or "MCD FAULTCLEAR ClearDiagnosticInformation (0x14)",
                        "ecu": bv_short,
                        "routine_id": None,
                        "options": options,
                        "brand": "vag",
                        "scope": scope,
                        "extra": {
                            "format": "mcd_json",
                            "category": "SVC",
                            "file": path.name,
                            "bv_short_name": bv_short,
                            "short_name": short,
                            "semantic": "FAULTCLEAR",
                            "odx_semantic": semantic or None,
                            "service_id": "0x14",
                            "request_bytes": req_hex,
                            "addressing": svc.get("addressing"),
                            "source_layer": clean_text(svc.get("source_layer")),
                        },
                    }
                )
        return rows

    if name_upper.startswith("DTCDOP_"):
        if not isinstance(doc, list):
            raise ByoError(f"invalid MCD JSON {path.name}: expected array of DTCs")
        seen_codes: set[str] = set()
        for idx, item in enumerate(doc):
            if not isinstance(item, dict):
                continue
            code_raw = clean_text(item.get("dtc"))
            if not code_raw:
                continue
            code = code_raw.upper()
            if code in seen_codes:
                continue
            seen_codes.add(code)
            desc = _mcd_strip_html(item.get("translated_description")) or _mcd_strip_html(
                item.get("raw_description")
            )
            rows["dtcs"].append(
                {
                    "code": code,
                    "brand": "vag",
                    "scope": scope,
                    "title": code,
                    "description": desc or f"MCD DTC {code}",
                    "aliases": [],
                    "extra": {
                        "format": "mcd_json",
                        "category": "DTCDOP",
                        "file": path.name,
                        "trouble_code": item.get("trouble_code"),
                        "level": item.get("level"),
                        "raw_description": _mcd_strip_html(item.get("raw_description")),
                        "translated_description": _mcd_strip_html(
                            item.get("translated_description")
                        ),
                    },
                }
            )
        return rows

    if name_upper.startswith("FF_"):
        if not isinstance(doc, list):
            raise ByoError(f"invalid MCD JSON {path.name}: expected array of freeze-frame records")
        seen_ff: set[str] = set()
        for idx, item in enumerate(doc):
            if not isinstance(item, dict):
                continue
            name = clean_text(item.get("name")) or f"Freeze frame {idx}"
            ident = make_iter_ident(seen_ff, name)
            struct = item.get("obj") or item.get("structure")
            rows["dids_pids"].append(
                {
                    "kind": "mcd_freeze_frame",
                    "identifier": ident,
                    "name": name,
                    "description": _mcd_strip_html(item.get("description"))
                    or f"MCD freeze-frame record {name}",
                    "brand": "vag",
                    "scope": scope,
                    "header": "0x19 0x06",
                    "aliases": [],
                    "extra": {
                        "format": "mcd_json",
                        "category": "FF",
                        "file": path.name,
                        "lower_limit": _mcd_limit_value(item.get("lower_limit")),
                        "upper_limit": _mcd_limit_value(item.get("upper_limit")),
                        "data_offset": item.get("data_offset"),
                        "structure": _mcd_structure_summary(struct),
                        "parameters": _mcd_structure_parameters(struct),
                    },
                }
            )
        return rows

    if name_upper.startswith("PAT_"):
        if not isinstance(doc, dict):
            raise ByoError(f"invalid MCD JSON {path.name}: expected EcuVariantPattern object")
        short = clean_text(doc.get("short_name")) or stem
        name = clean_text(doc.get("name")) or short
        matching = []
        for m in doc.get("matching_patterns") or []:
            if isinstance(m, dict):
                matching.append(
                    {
                        "odx_file_identifier": clean_text(m.get("odx_file_identifier")) or "",
                        "odx_file_version": clean_text(m.get("odx_file_version")) or "",
                        "subsystem_part_number": clean_text(m.get("subsystem_part_number")),
                    }
                )
        rows["ecus"].append(
            {
                "kind": "mcd_pattern",
                "identifier": short,
                "name": name,
                "brand": "vag",
                "scope": scope,
                "platform": stem,
                "part_number": matching[0].get("subsystem_part_number") if matching else None,
                "aliases": [m["odx_file_identifier"] for m in matching if m.get("odx_file_identifier")],
                "extra": {
                    "format": "mcd_json",
                    "category": "PAT",
                    "file": path.name,
                    "short_name": short,
                    "description": _mcd_strip_html(doc.get("description")),
                    "matching_patterns": matching,
                },
            }
        )
        return rows

    raise ByoError(f"unrecognized MCD JSON section file: {path.name}")


def collect_mcd_json_files(input_path: Path) -> list[Path]:
    input_path = Path(input_path)
    if input_path.is_file():
        return [input_path] if input_path.suffix.lower() == ".json" else []
    files: list[Path] = []
    for root, dirs, names in os.walk(input_path, followlinks=False):
        dirs[:] = sorted(d for d in dirs if d not in (".git", "__pycache__", "target"))
        for name in sorted(names):
            p = Path(root) / name
            if not p.is_file() or p.suffix.lower() != ".json":
                continue
            upper = p.name.upper()
            if upper == "ROUTING.JSON" or any(upper.startswith(pref) for pref in MCD_JSON_PREFIXES):
                files.append(p)
    return files


def _looks_like_mcd_json_input(input_path: Path) -> bool:
    input_path = Path(input_path)
    if input_path.is_file():
        upper = input_path.name.upper()
        return input_path.suffix.lower() == ".json" and (
            upper == "ROUTING.JSON" or any(upper.startswith(pref) for pref in MCD_JSON_PREFIXES)
        )
    if not input_path.is_dir():
        return False
    if collect_target_files(input_path):
        return False
    return bool(collect_mcd_json_files(input_path))


def parse_mcd_json_dir(
    path: Path, source: str | None = None, scope: str | None = None
) -> dict[str, list[dict]]:
    """Parse every recognized ASAM MCD-JSON section file under ``path``."""
    path = Path(path)
    if not path.is_dir():
        raise ByoError(f"MCD-JSON input is not a directory: {path}")
    rows: dict[str, list[dict]] = {t: [] for t in TABLES}
    files = collect_mcd_json_files(path)
    if not files:
        raise ByoError(f"no recognized MCD-JSON section files under {path}")
    for fp in files:
        fsource = display_source(fp) if source is None else source
        fscope = scope if scope is not None else fsource
        part = parse_mcd_json_file(fp, fsource, fscope)
        for table in TABLES:
            rows[table].extend(part.get(table, []))
    return rows


# ---------------------------------------------------------------------------
# Import orchestration
# ---------------------------------------------------------------------------
def _new_counts() -> dict[str, int]:
    return {t: 0 for t in TABLES}


def _accumulate(target: dict[str, int], added: dict[str, int]) -> None:
    for k, v in added.items():
        target[k] = target.get(k, 0) + v


def collect_target_files(input_path: Path) -> list[Path]:
    if input_path.is_file():
        return [input_path]
    files: list[Path] = []
    for root, dirs, names in os.walk(input_path, followlinks=False):
        dirs[:] = sorted(d for d in dirs if d not in (".git", "__pycache__", "target"))
        for name in sorted(names):
            p = Path(root) / name
            if p.is_file() and p.suffix.lower() in SUPPORTED_EXTS:
                files.append(p)
    return files


def run_import(
    input_path: Path,
    db_path: Path,
    *,
    selftest_mode: bool = False,
    import_format: str = "auto",
) -> dict:
    input_path = Path(input_path)
    db_path = Path(db_path)
    if not input_path.exists():
        raise ByoError(f"input path not found: {input_path}")
    fmt = (import_format or "auto").strip().lower().replace("_", "-")
    if fmt in ("mcd", "mcd-json", "mcdjson", "json"):
        fmt = "mcd-json"
    elif fmt not in ("auto", "odx"):
        raise ByoError(f"unsupported --format '{import_format}' (use auto, odx or mcd-json)")
    mcd_mode = fmt == "mcd-json" or (
        fmt == "auto" and _looks_like_mcd_json_input(input_path)
    )
    targets = (
        collect_mcd_json_files(input_path)
        if mcd_mode
        else collect_target_files(input_path)
    )
    summary: dict = {
        "command": "byo-import",
        "mode": "selftest" if selftest_mode else "import",
        "format_mode": "mcd-json" if mcd_mode else "odx",
        "ok": True,
        "input": str(input_path),
        "db": str(db_path),
        "vehicle_verified": False,
        "files": {"total": len(targets), "imported": 0, "skipped": 0, "errors": 0},
        "by_ext": {},
        "inserted_rows": _new_counts(),
        "skipped": [],
        "errors": [],
        "files_detail": [],
    }
    for p in targets:
        ext = p.suffix.lower()
        entry = summary["by_ext"].setdefault(
            ext, {"files": 0, "imported": 0, "skipped": 0, "errors": 0, "rows": _new_counts()}
        )
        entry["files"] += 1

    if not targets:
        summary["db_counts"] = {}
        return summary

    db_path.parent.mkdir(parents=True, exist_ok=True)
    con = sqlite3.connect(str(db_path))
    con.execute("PRAGMA busy_timeout = 5000")
    ensure_schema(con)
    touched_tables: set[str] = set()
    ddb_groups: dict[tuple[str, str | None], dict] = {}
    ordered_actions: list[tuple[str, object]] = []

    def note_skip(path: Path, ext: str, reason: str) -> None:
        summary["files"]["skipped"] += 1
        summary["by_ext"][ext]["skipped"] += 1
        summary["skipped"].append({"file": display_source(path), "ext": ext, "reason": reason})
        summary["files_detail"].append(
            {"file": display_source(path), "ext": ext, "status": "skipped", "reason": reason}
        )

    for path in targets:
        ext = path.suffix.lower()
        if ext == ".ddb":
            kind, root, info = classify_ddb_path(path)
            if kind == "standalone":
                note_skip(path, ext, info or "standalone .ddb quarantined")
                continue
            key = (str(root), info or "")
            group = ddb_groups.setdefault(
                key,
                {"root": root, "region": info or None, "paths": [], "first": path},
            )
            group["paths"].append(path)
            if len(group["paths"]) == 1:
                ordered_actions.append(("ddb_group", group))
        else:
            ordered_actions.append(("file", path))

    def record_success(
        path: Path,
        ext: str,
        per_table: dict[str, list[dict]],
        source: str,
        *,
        license_value: str = DEFAULT_LICENSE,
        extra_detail: dict | None = None,
    ) -> None:
        rows_written = _new_counts()
        for table in TABLES:
            table_rows = per_table.get(table) or []
            if not table_rows:
                continue
            written = write_rows(con, table, table_rows, source, license_value=license_value)
            if written:
                rows_written[table] = written
                touched_tables.add(table)
        con.commit()
        total_rows = sum(rows_written.values())
        if total_rows == 0:
            note_skip(path, ext, "no extractable records")
            return
        summary["files"]["imported"] += 1
        summary["by_ext"][ext]["imported"] += 1
        _accumulate(summary["by_ext"][ext]["rows"], rows_written)
        _accumulate(summary["inserted_rows"], rows_written)
        detail = {
            "file": display_source(path),
            "ext": ext,
            "status": "imported",
            "source": source,
            "rows": rows_written,
        }
        if extra_detail:
            detail.update(extra_detail)
        summary["files_detail"].append(detail)

    def note_error(path: Path, ext: str, reason: str) -> None:
        summary["files"]["errors"] += 1
        summary["by_ext"][ext]["errors"] += 1
        summary["errors"].append({"file": display_source(path), "ext": ext, "reason": reason})
        summary["files_detail"].append(
            {"file": display_source(path), "ext": ext, "status": "error", "reason": reason}
        )

    try:
        for action, obj in ordered_actions:
            if action == "ddb_group":
                group = obj
                paths: list[Path] = group["paths"]
                ext = ".ddb"
                source = display_source(group["first"])
                try:
                    per_table, meta = process_ddb_techstream(
                        group["root"], group["region"], source
                    )
                except Exception as exc:  # noqa: BLE001
                    reason = str(exc)
                    for p in paths:
                        summary["files"]["errors"] += 1
                        summary["by_ext"][ext]["errors"] += 1
                        summary["errors"].append(
                            {"file": display_source(p), "ext": ext, "reason": reason}
                        )
                        summary["files_detail"].append(
                            {"file": display_source(p), "ext": ext, "status": "error", "reason": reason}
                        )
                    continue
                # Write all rows under the first ddb source, count group as imported files.
                rows_written = _new_counts()
                for table in TABLES:
                    table_rows = per_table.get(table) or []
                    if not table_rows:
                        continue
                    written = write_rows(con, table, table_rows, source)
                    if written:
                        rows_written[table] = written
                        touched_tables.add(table)
                con.commit()
                total_rows = sum(rows_written.values())
                if total_rows == 0:
                    for p in paths:
                        note_skip(p, ext, "ddb2cat catalog produced no rows")
                    continue
                for p in paths:
                    summary["files"]["imported"] += 1
                    summary["by_ext"][ext]["imported"] += 1
                    summary["files_detail"].append(
                        {
                            "file": display_source(p),
                            "ext": ext,
                            "status": "imported",
                            "source": source,
                            "rows": rows_written,
                            "ddb2cat": meta,
                        }
                    )
                _accumulate(summary["inserted_rows"], rows_written)
                # Count rows once in by_ext rows.
                _accumulate(summary["by_ext"][ext]["rows"], rows_written)
                continue
            path = obj
            ext = path.suffix.lower()
            source = display_source(path)
            try:
                if mcd_mode and ext == ".json":
                    per_table = parse_mcd_json_file(path, source, source)
                elif ext in ODX_EXTS:
                    per_table = parse_odx_file(path, source)
                elif ext == ".pdx":
                    per_table = parse_pdx_file(path, source)
                elif ext == ".lbl":
                    per_table = parse_lbl_file(path, source)
                elif ext == ".cbf":
                    per_table = bridge_cbf_file(path, source)
                else:
                    raise ByoError(f"unsupported file extension '{ext}'")
            except ByoQuarantine as exc:
                note_skip(path, ext, str(exc))
                continue
            except Exception as exc:  # noqa: BLE001
                reason = f"{type(exc).__name__}: {exc}" if not isinstance(exc, ByoError) else str(exc)
                note_error(path, ext, reason)
                continue
            record_success(path, ext, per_table, source)
        con.commit()
        refresh_fts(con, touched_tables)
        db_counts = {}
        for table in TABLES:
            try:
                db_counts[table] = int(
                    con.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
                )
            except sqlite3.Error:
                db_counts[table] = 0
        summary["db_counts"] = db_counts
        try:
            nonzero = 0
            for table in TABLES:
                try:
                    nonzero += int(
                        con.execute(
                            f"SELECT COUNT(*) FROM {table} WHERE vehicle_verified <> 0"
                        ).fetchone()[0]
                    )
                except sqlite3.Error:
                    pass
            summary["rows_vehicle_verified_nonzero"] = nonzero
        except sqlite3.Error:
            summary["rows_vehicle_verified_nonzero"] = None
    finally:
        con.close()
    return summary


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
SELFTEST_ODX = r"""<?xml version="1.0" encoding="UTF-8"?>
<ODX MODEL-VERSION="2.2.0" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
 <DIAG-LAYER-CONTAINER ID="byo.odx">
  <BASE-VARIANTS>
   <BASE-VARIANT ID="byo.base">
    <SHORT-NAME>BYO_EMS</SHORT-NAME>
    <COMPARAMS>
     <COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanPhysReqId</SHORT-NAME><PHYSICAL-DEFAULT-VALUE>0x7E0</PHYSICAL-DEFAULT-VALUE></COMPARAM>
     <COMPARAM xsi:type="COMPARAM-TYPE"><SHORT-NAME>CP_CanRespUSDTId</SHORT-NAME><PHYSICAL-DEFAULT-VALUE>0x7E8</PHYSICAL-DEFAULT-VALUE></COMPARAM>
    </COMPARAMS>
    <DIAG-DATA-DICTIONARY-SPEC>
     <DTC-DOPS>
      <DTC-DOP ID="byo.dop.dtcs">
       <SHORT-NAME>EngineDTCs</SHORT-NAME>
       <DTCS>
        <DTC ID="byo.dtc.p0301"><SHORT-NAME>P0301</SHORT-NAME><TROUBLE-CODE>769</TROUBLE-CODE><DISPLAY-TROUBLE-CODE>P0301</DISPLAY-TROUBLE-CODE><TEXT>Cylinder 1 misfire detected</TEXT><LEVEL>2</LEVEL></DTC>
       </DTCS>
      </DTC-DOP>
     </DTC-DOPS>
    </DIAG-DATA-DICTIONARY-SPEC>
    <REQUESTS>
     <REQUEST ID="byo.rq.read_vin">
      <SHORT-NAME>read_vin</SHORT-NAME>
      <PARAMS>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>241</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>144</CODED-VALUE></PARAM>
      </PARAMS>
     </REQUEST>
     <REQUEST ID="byo.rq.oil_reset">
      <SHORT-NAME>oil_reset</SHORT-NAME>
      <PARAMS>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>49</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>sub</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>1</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>rid_hi</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>255</CODED-VALUE></PARAM>
       <PARAM xsi:type="CODED-CONST"><SHORT-NAME>rid_lo</SHORT-NAME><BYTE-POSITION>3</BYTE-POSITION><CODED-VALUE>0</CODED-VALUE></PARAM>
      </PARAMS>
     </REQUEST>
    </REQUESTS>
    <POS-RESPONSES>
     <POS-RESPONSE ID="byo.pr.read_vin"><SHORT-NAME>read_vin</SHORT-NAME><PARAMS><PARAM xsi:type="CODED-CONST"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>98</CODED-VALUE></PARAM></PARAMS></POS-RESPONSE>
    </POS-RESPONSES>
    <DIAG-SERVICES>
     <DIAG-SERVICE ID="byo.svc.read_vin" SEMANTIC="READ"><SHORT-NAME>read_vin</SHORT-NAME><REQUEST-REF ID-REF="byo.rq.read_vin"/><POS-RESPONSE-REFS><POS-RESPONSE-REF ID-REF="byo.pr.read_vin"/></POS-RESPONSE-REFS></DIAG-SERVICE>
     <DIAG-SERVICE ID="byo.svc.oil_reset" SEMANTIC="ROUTINE"><SHORT-NAME>oil_reset</SHORT-NAME><REQUEST-REF ID-REF="byo.rq.oil_reset"/></DIAG-SERVICE>
    </DIAG-SERVICES>
   </BASE-VARIANT>
  </BASE-VARIANTS>
 </DIAG-LAYER-CONTAINER>
</ODX>
"""

SELFTEST_PDX_ODX = r"""<ODX><DIAG-LAYER-CONTAINER><BASE-VARIANTS><BASE-VARIANT ID="pdx.base">
<SHORT-NAME>PDX_ABS</SHORT-NAME>
<DIAG-DATA-DICTIONARY-SPEC><DTC-DOPS><DTC-DOP ID="pdx.dop.dtc"><SHORT-NAME>AbsDTCs</SHORT-NAME><DTCS>
<DTC ID="pdx.dtc.p0420"><SHORT-NAME>P0420</SHORT-NAME><TROUBLE-CODE>1056</TROUBLE-CODE><TEXT>Catalyst efficiency below threshold</TEXT></DTC>
</DTCS></DTC-DOP></DTC-DOPS></DIAG-DATA-DICTIONARY-SPEC>
<REQUESTS><REQUEST ID="pdx.rq.read"><SHORT-NAME>read_pdx</SHORT-NAME><PARAMS>
<PARAM xsi:type="CODED-CONST" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><SHORT-NAME>sid</SHORT-NAME><BYTE-POSITION>0</BYTE-POSITION><CODED-VALUE>34</CODED-VALUE></PARAM>
<PARAM xsi:type="CODED-CONST" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><SHORT-NAME>did_hi</SHORT-NAME><BYTE-POSITION>1</BYTE-POSITION><CODED-VALUE>18</CODED-VALUE></PARAM>
<PARAM xsi:type="CODED-CONST" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><SHORT-NAME>did_lo</SHORT-NAME><BYTE-POSITION>2</BYTE-POSITION><CODED-VALUE>52</CODED-VALUE></PARAM>
</PARAMS></REQUEST></REQUESTS>
<DIAG-SERVICES><DIAG-SERVICE ID="pdx.svc.read" SEMANTIC="READ"><SHORT-NAME>read_pdx</SHORT-NAME><REQUEST-REF ID-REF="pdx.rq.read"/></DIAG-SERVICE></DIAG-SERVICES>
</BASE-VARIANT></BASE-VARIANTS></DIAG-LAYER-CONTAINER></ODX>
"""

SELFTEST_LBL = """001,0,Engine
001,1,Engine Speed,(G28),Range: 0...6800 RPM
001,2,Coolant Temp
A001,0,Coding adaptation
A001,1,Injection Quantity
"""

SELFTEST_OVD = {
    "schema": "mercedes_cbf_parsed/v1",
    "file": "cbf_fixture.cbf",
    "ecus": [
        {
            "qualifier": "BYO_ECU",
            "name": "BYO ECU",
            "description": "Synthetic BYO CBF ECU",
            "variants": [{"qualifier": "BYO_ECU", "name": "BYO ECU", "service_indices": [0], "dtc_indices": [0]}],
            "services": [
                {
                    "qualifier": "DJ_ReadDid",
                    "name": "Read DID",
                    "description": "Synthetic read service",
                    "service_type": 19,
                    "is_executable": True,
                    "request_bytes": "22F190",
                    "input_preparations": [],
                    "output_preparations": [],
                }
            ],
            "env_services": [],
            "dtcs": [
                {
                    "qualifier": "C100200",
                    "description": "Synthetic CBF DTC",
                    "reference": "OCCURRENCE_FAULT: Failure",
                }
            ],
            "patterns": [{"qualifier": "PAT_ONE", "name": "Pattern One"}],
            "connections": [
                {
                    "qualifier": "CAN_HS",
                    "send_id": 1792,
                    "recv_id": 1800,
                    "server_type": "UDS",
                }
            ],
            "coding_domains": [],
            "presentations": [],
        }
    ],
    "warnings": [],
}

SELFTEST_DDB_CATALOG = """#catalog|2|vehicle=6A9D|region=JP|model=PASSO
B|BYO_EMS|Engine ECU|7E0|2101,2201|UDS
L|01|8
P|Engine|Engine Speed||221F0C|0|15|0|1|4|0|0|rpm|
D|P0100|Mass air flow sensor circuit
"""


def selftest() -> dict:
    tmp_base = _tmp_base()
    details: dict = {}
    default_db = DEFAULT_DB
    before_stat = None
    if default_db.exists():
        st = default_db.stat()
        before_stat = (st.st_size, st.st_mtime_ns)
    with tempfile.TemporaryDirectory(
        prefix="openlaunch-byo-selftest-", dir=tmp_base
    ) as tmp_raw:
        tmp = Path(tmp_raw)
        fixtures = tmp / "fixtures"
        fixtures.mkdir()
        # .odx fixture
        (fixtures / "byo_sample.odx").write_text(SELFTEST_ODX, encoding="utf-8")
        # .pdx fixture (zip with .odx-d)
        pdx = fixtures / "byo_sample.pdx"
        with zipfile.ZipFile(pdx, "w", compression=zipfile.ZIP_DEFLATED) as zf:
            zf.writestr("layer/byo_diag.odx-d", SELFTEST_PDX_ODX)
            zf.writestr("layer/readme.txt", "not xml")
        # .lbl fixture
        (fixtures / "byo_sample.lbl").write_text(SELFTEST_LBL, encoding="utf-8")
        # .cbf fixture + sibling pre-parsed OVD JSON
        (fixtures / "cbf_fixture.cbf").write_bytes(b"CBF-SYNTHETIC-NOT-REAL-OEM-DATA")
        (fixtures / "cbf_fixture.json").write_text(
            json.dumps(SELFTEST_OVD), encoding="utf-8"
        )
        # standalone .ddb fixture (must be quarantined cleanly)
        (fixtures / "standalone.ddb").write_bytes(b"NOT-A-TECHSTREAM-LAYOUT")

        db_path = tmp / "byo_selftest.sqlite"
        env_backup = {k: os.environ.get(k) for k in ("CBFPARSER_BIN",)}
        # Ensure a stray local binary does not break the expected pre-parsed path.
        os.environ.pop("CBFPARSER_BIN", None)
        try:
            first = run_import(fixtures, db_path, selftest_mode=True)
            second = run_import(fixtures, db_path, selftest_mode=True)
        finally:
            for k, v in env_backup.items():
                if v is None:
                    os.environ.pop(k, None)
                else:
                    os.environ[k] = v

        assert first["files"]["total"] == 5, first
        assert first["files"]["imported"] == 4, first
        assert first["files"]["skipped"] == 1, first
        assert first["files"]["errors"] == 0, first
        assert first["skipped"] and "standalone .ddb" in first["skipped"][0]["reason"], first
        for table in ("dids_pids", "dtcs", "ecus", "routines", "proxi_coding"):
            assert first["inserted_rows"].get(table, 0) > 0, (
                f"expected rows in {table}: {first['inserted_rows']}"
            )
        assert first["inserted_rows"] == second["inserted_rows"], (first, second)
        assert first["db_counts"] == second["db_counts"], (first, second)
        assert first.get("rows_vehicle_verified_nonzero") == 0, first
        assert first["vehicle_verified"] is False, first

        # Inspect temp SQLite directly: provenance + idempotence invariants.
        con = sqlite3.connect(str(db_path))
        try:
            for table in TABLES:
                count = con.execute(f"SELECT COUNT(*) FROM {table}").fetchone()[0]
                assert count == first["db_counts"][table], (table, count)
                assert count > 0, table
                bad = con.execute(
                    f"SELECT COUNT(*) FROM {table} WHERE vehicle_verified <> 0 "
                    "OR confidence <> 'imported_unverified' OR source = '' OR license = ''"
                ).fetchone()[0]
                assert bad == 0, f"{table} has {bad} provenance-violating rows"
            # Expected format-specific rows exist.
            assert con.execute(
                "SELECT COUNT(*) FROM dids_pids WHERE kind='odx_did' AND identifier='F190'"
            ).fetchone()[0] >= 1
            assert con.execute(
                "SELECT COUNT(*) FROM dids_pids WHERE kind='lbl_measurement_block'"
            ).fetchone()[0] >= 1
            assert con.execute(
                "SELECT COUNT(*) FROM proxi_coding WHERE kind='lbl_adaptation_block'"
            ).fetchone()[0] >= 1
            assert con.execute(
                "SELECT COUNT(*) FROM dids_pids WHERE kind='cbf_did' AND identifier='F190'"
            ).fetchone()[0] >= 1
            assert con.execute(
                "SELECT COUNT(*) FROM dtcs WHERE code IN ('P0301','P0420','C100200')"
            ).fetchone()[0] == 3
            assert con.execute(
                "SELECT COUNT(*) FROM routines WHERE kind='odx_routine' AND routine_id='0xFF00'"
            ).fetchone()[0] >= 1
            assert con.execute(
                "SELECT COUNT(*) FROM ecus WHERE kind IN ('cbf_pattern','cbf_connection')"
            ).fetchone()[0] >= 2

            # Synthetic ddb2cat catalog parsed and inserted idempotently.
            catalog_rows = parse_ddb2cat_catalog(
                SELFTEST_DDB_CATALOG,
                "selftest/ddb_catalog.txt",
                parser_note="ddb2cat.py",
            )
            ddb_counts = _new_counts()
            for table in TABLES:
                rows = catalog_rows.get(table) or []
                if not rows:
                    continue
                ensure_schema(con)
                written = write_rows(con, table, rows, "selftest/ddb_catalog.txt")
                ddb_counts[table] = written
                # re-write (idempotence)
                write_rows(con, table, rows, "selftest/ddb_catalog.txt")
            con.commit()
            assert ddb_counts["ecus"] >= 1 and ddb_counts["dids_pids"] >= 1 and ddb_counts["dtcs"] >= 1, ddb_counts
            assert con.execute(
                "SELECT COUNT(*) FROM dids_pids WHERE kind='ddb_did' AND identifier='1F0C'"
            ).fetchone()[0] == 1
            assert con.execute(
                "SELECT COUNT(*) FROM ecus WHERE kind='ddb_ecu' AND tx_id='0x7E0'"
            ).fetchone()[0] == 1
            assert con.execute(
                "SELECT COUNT(*) FROM dtcs WHERE code='P0100' AND brand='toyota'"
            ).fetchone()[0] == 1
            # Ensure source/vehicle provenance on ddb-imported rows too.
            assert con.execute(
                "SELECT COUNT(*) FROM dids_pids WHERE source='selftest/ddb_catalog.txt' "
                "AND vehicle_verified=0 AND confidence='imported_unverified'"
            ).fetchone()[0] >= 1
        finally:
            con.close()

        details["ddb_catalog_rows"] = ddb_counts

        # The optional MIT ddb2cat helper lives in gitignored local data/ and
        # is not bundled in clean checkouts/CI. Verify it when present; the
        # .ddb catalog bridge already has synthetic self-test coverage above.
        parser_path = _ddb2cat_path()
        if parser_path is not None and parser_path.is_file():
            source_text = parser_path.read_text(encoding="utf-8")
            compile(source_text, str(parser_path), "exec")
            details["ddb2cat_parser"] = {
                "path": display_source(parser_path),
                "exists": True,
                "compiles": True,
                "optional": True,
            }
        else:
            details["ddb2cat_parser"] = {
                "path": str(DDB2CAT_PARSER),
                "exists": False,
                "compiles": False,
                "optional": True,
                "note": "optional local data/toyota/ddb2cat/ddb2cat.py not present; .ddb bridge uses it only when available",
            }
        # Shared/default DB must not be touched by selftest.
        if before_stat is not None:
            st = default_db.stat()
            assert (st.st_size, st.st_mtime_ns) == before_stat, (
                "selftest modified the default shared SQLite DB"
            )
        details["shared_db_untouched"] = True
        details["fixtures_dir_cleaned"] = True
        details["first"] = {
            "files": first["files"],
            "inserted_rows": first["inserted_rows"],
            "db_counts": first["db_counts"],
            "skipped": first["skipped"],
        }
        details["second"] = {
            "files": second["files"],
            "inserted_rows": second["inserted_rows"],
            "db_counts": second["db_counts"],
        }
    return {
        "command": "byo-import",
        "mode": "selftest",
        "ok": True,
        "vehicle_verified": False,
        "selftest": True,
        "details": details,
    }


def main(argv: list[str] | None = None) -> int:
    raw_argv = list(sys.argv[1:] if argv is None else argv)
    mcd_subcommand = False
    if raw_argv and raw_argv[0] == "mcd-extract":
        mcd_subcommand = True
        raw_argv = raw_argv[1:]
    parser = argparse.ArgumentParser(
        prog="byo_import.py",
        description=(
            "Import local BYO .odx/.odx-d/.odx-c/.odx-cs/.odx-v/.pdx/.cbf/"
            ".ddb/.lbl files or ASAM MCD-JSON directories into unified SQLite"
        ),
    )
    parser.add_argument("input", nargs="?", help="file or directory to import")
    parser.add_argument(
        "--db",
        default=None,
        help=f"target unified SQLite path (default: {DEFAULT_DB})",
    )
    parser.add_argument(
        "--format",
        choices=("auto", "odx", "mcd-json"),
        default=None,
        help="input format (default: auto-detect; use mcd-json for mcd-extract JSON dirs)",
    )
    parser.add_argument(
        "--mcd-json",
        action="store_true",
        help="alias for --format mcd-json (ASAM MCD-JSON / mcd-extract directory)",
    )
    parser.add_argument(
        "--selftest",
        action="store_true",
        help="run temp-dir self-test (never writes the shared DB)",
    )
    args = parser.parse_args(raw_argv)
    if mcd_subcommand or args.mcd_json:
        import_format = "mcd-json"
    else:
        import_format = args.format or "auto"

    if args.selftest:
        try:
            result = selftest()
        except Exception as exc:  # noqa: BLE001
            result = {
                "command": "byo-import",
                "mode": "selftest",
                "ok": False,
                "vehicle_verified": False,
                "selftest": True,
                "error": f"{type(exc).__name__}: {exc}",
            }
            print(json_compact(result))
            return 1
        print(json_compact(result))
        return 0

    if not args.input:
        result = {
            "command": "byo-import",
            "mode": "import",
            "ok": False,
            "vehicle_verified": False,
            "error": "missing input file or directory (use --selftest for the temporary self-test)",
        }
        print(json_compact(result))
        return 2
    db_path = Path(args.db) if args.db else DEFAULT_DB
    try:
        result = run_import(Path(args.input), db_path, import_format=import_format)
    except Exception as exc:  # noqa: BLE001
        result = {
            "command": "byo-import",
            "mode": "import",
            "ok": False,
            "vehicle_verified": False,
            "input": args.input,
            "db": str(db_path),
            "error": f"{type(exc).__name__}: {exc}",
        }
        print(json_compact(result))
        return 1
    print(json_compact(result))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
