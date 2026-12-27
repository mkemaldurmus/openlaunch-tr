#!/usr/bin/env python3
"""Local bring-your-own (BYO) diagnostic file bridge for OpenLaunch.

Imports user-supplied local ``.odx`` / ``.pdx`` / ``.cbf`` / ``.ddb`` /
``.lbl`` files into a unified-schema SQLite database.  Every row written is
provenance-tagged with the local file path (``source``), a license tag
(``user-supplied-local`` by default), ``confidence='imported_unverified'`` and
``vehicle_verified=0``.

Usage::

    python3 -B tools/byo_import.py <file|dir> [--db <sqlite>]
    python3 -B tools/byo_import.py --selftest

Bridges:

* ``.odx`` / ``.pdx`` -> ODX-D XML (stdlib ``xml.etree`` / ``zipfile``):
  services/DIDs -> ``dids_pids``, routines -> ``routines``, DTCs -> ``dtcs``,
  variants -> ``ecus``.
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
SUPPORTED_EXTS = (".odx", ".pdx", ".cbf", ".ddb", ".lbl")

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
def _parse_odx_root(root: ET.Element, source: str, scope: str) -> dict[str, list[dict]]:
    rows: dict[str, list[dict]] = {t: [] for t in TABLES}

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

    ecu_name = ""
    base_variant = next(iter(descendants_local(root, "BASE-VARIANT")), None)
    if base_variant is not None:
        ecu_name = child_text(base_variant, "SHORT-NAME")

    # Services: request-id -> metadata.
    service_by_request: dict[str, list[dict]] = {}
    services_seen: set[str] = set()
    service_rows: list[dict] = []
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

    # Requests -> DIDs and routines (and constant service byte).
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
                if val is not None and ("CONST" in ptype or "CODED" in ptype or not ptype):
                    consts[byte_pos] = val & 0xFF
        if not consts:
            continue
        sid = consts.get(0)
        metas = service_by_request.get(req_id, [])
        svc_names = [m["name"] for m in metas if m.get("name")] or [req_name]
        semantic = next((m["semantic"] for m in metas if m.get("semantic")), "")
        if sid == 0x22 and 1 in consts and 2 in consts:
            did = f"{(consts[1] & 0xFF):02X}{(consts[2] & 0xFF):02X}"
            rows["dids_pids"].append(
                {
                    "kind": "odx_did",
                    "identifier": did,
                    "name": svc_names[0],
                    "description": f"ODX-D read DID 0x{did} service {svc_names[0]}",
                    "brand": "generic",
                    "scope": scope,
                    "header": "0x22",
                    "ecu": ecu_name or None,
                    "aliases": svc_names,
                    "extra": {
                        "format": "odx_d",
                        "did": did,
                        "request_id": req_id,
                        "request_ref": req_id,
                        "service_id": "0x22",
                        "semantic": semantic or None,
                        "services": [m["service_id"] for m in metas],
                    },
                }
            )
        if sid == 0x31 and 2 in consts and 3 in consts:
            rid = f"{(consts[2] & 0xFF):02X}{(consts[3] & 0xFF):02X}"
            rows["routines"].append(
                {
                    "kind": "odx_routine",
                    "identifier": rid,
                    "name": svc_names[0],
                    "description": f"ODX-D RoutineControl routine 0x{rid}",
                    "ecu": ecu_name or None,
                    "routine_id": f"0x{rid}",
                    "brand": "generic",
                    "scope": scope,
                    "extra": {
                        "format": "odx_d",
                        "routine_id": rid,
                        "request_id": req_id,
                        "request_ref": req_id,
                        "service_id": "0x31",
                        "semantic": semantic or None,
                        "services": [m["service_id"] for m in metas],
                    },
                }
            )
        for meta in metas:
            base_id = meta["service_id"] or meta["name"] or req_id
            if not base_id:
                continue
            ident = make_iter_ident(services_seen, base_id)
            req_bytes = "".join(f"{consts.get(i, 0):02X}" for i in sorted(consts))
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
                        "request_constants_hex": req_bytes,
                        "response_refs": meta["response_refs"],
                        "semantic": meta.get("semantic") or None,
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
                if n.lower().endswith(".odx-d") or n.lower().endswith(".odx")
            )
            if not names:
                raise ByoError("PDX archive contains no .odx-d XML entries")
            parsed_any = False
            last_err = None
            for name in names:
                try:
                    text = zf.read(name).decode("utf-8", errors="replace")
                    part = _parse_odx_xml_text(text, source, scope)
                    parsed_any = True
                except Exception as exc:  # noqa: BLE001
                    last_err = exc
                    continue
                for table in TABLES:
                    rows[table].extend(part.get(table, []))
            if not parsed_any:
                raise ByoError(f"PDX entries failed to parse: {last_err}")
    except zipfile.BadZipFile as exc:
        raise ByoError(f"invalid PDX zip archive: {exc}") from exc
    # Dedupe rows by table unique-ish key (kind+identifier / code).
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


def run_import(input_path: Path, db_path: Path, *, selftest_mode: bool = False) -> dict:
    input_path = Path(input_path)
    db_path = Path(db_path)
    if not input_path.exists():
        raise ByoError(f"input path not found: {input_path}")
    targets = collect_target_files(input_path)
    summary: dict = {
        "command": "byo-import",
        "mode": "selftest" if selftest_mode else "import",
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
                if ext == ".odx":
                    per_table = parse_odx_file(path, source)
                elif ext == ".pdx":
                    per_table = parse_pdx_file(path, source)
                elif ext == ".lbl":
                    per_table = parse_lbl_file(path, source)
                elif ext == ".cbf":
                    per_table = bridge_cbf_file(path, source)
                else:
                    raise ByoError(f"unsupported file extension '{ext}'")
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

        # Verify bundled MIT ddb2cat parser exists and compiles (no OEM data needed).
        parser_path = _ddb2cat_path()
        assert parser_path is not None and parser_path.is_file(), (
            f"ddb2cat.py missing at {DDB2CAT_PARSER}"
        )
        source_text = parser_path.read_text(encoding="utf-8")
        compile(source_text, str(parser_path), "exec")
        details["ddb2cat_parser"] = {
            "path": display_source(parser_path),
            "exists": True,
            "compiles": True,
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
    parser = argparse.ArgumentParser(
        prog="byo_import.py",
        description="Import local BYO .odx/.pdx/.cbf/.ddb/.lbl files into unified SQLite",
    )
    parser.add_argument("input", nargs="?", help="file or directory to import")
    parser.add_argument(
        "--db",
        default=None,
        help=f"target unified SQLite path (default: {DEFAULT_DB})",
    )
    parser.add_argument(
        "--selftest",
        action="store_true",
        help="run temp-dir self-test (never writes the shared DB)",
    )
    args = parser.parse_args(argv)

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
        result = run_import(Path(args.input), db_path)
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
