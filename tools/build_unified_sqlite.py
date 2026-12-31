#!/usr/bin/env python3
"""Build the unified, provenance-tagged SQLite index for OpenLaunch (WP10).

Standard-library only (sqlite3 + FTS5, json, csv, pathlib, re, time, hashlib).
Run from anywhere; paths are resolved relative to the repository root:

    python3 tools/build_unified_sqlite.py

Output: data/openlaunch_unified.sqlite (built in a temp file and atomically
renamed). Every data row carries source / sources / license / tier /
confidence / vehicle_verified (always 0: no record has been verified on a
physical vehicle).
"""

from __future__ import annotations

import csv
import hashlib
import importlib.util
import io
import json
import os
import re
import sqlite3
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from xml.etree import ElementTree as ET

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
DB_PATH = DATA / "openlaunch_unified.sqlite"

# Confidence merge precedence (used with RowMerger max(CONF_RANK)): the
# pre-existing non-glossary relative order stays oem_manual <
# forum_reported < imported_unverified; generic_sae_tr_backfill is the
# generic SAE Turkish DTC fallback tier; auto_glossary_tr and
# multi_source_confirmed are above imported_unverified so TR glossary rows
# survive merging with pre-existing imported rows, with
# multi_source_confirmed highest.
ALLOWED_CONFIDENCE = (
    "oem_manual",
    "forum_reported",
    "imported_unverified",
    "generic_sae_tr_backfill",
    "auto_glossary_tr",
    "multi_source_confirmed",
)
CONF_RANK = {c: i for i, c in enumerate(ALLOWED_CONFIDENCE)}


class BuildError(RuntimeError):
    pass


def log(msg: str) -> None:
    print(msg, flush=True)


def dir_manifest_digest(path: Path) -> tuple[str, int]:
    """Deterministic manifest SHA-256 + total bytes for a directory source.

    Directory-level ingestors (e.g. GDS4ALL XML trees, CSS DBC/JSON trees)
    register a folder as their source_key. Reading and hashing every byte of a
    multi-GB corpus on every build is wasteful, so we hash the sorted
    repo-relative file list + sizes as a stable directory manifest digest.
    """
    import hashlib as _hashlib

    digest = _hashlib.sha256()
    total = 0
    entries: list[tuple[str, int]] = []
    for root_dir, dirnames, filenames in os.walk(path, followlinks=False):
        dirnames[:] = sorted(
            d for d in dirnames if not os.path.islink(os.path.join(root_dir, d)) and d != ".git"
        )
        for filename in filenames:
            full = os.path.join(root_dir, filename)
            try:
                st = os.lstat(full)
            except OSError:
                continue
            rel = os.path.relpath(full, path).replace(os.sep, "/")
            entries.append((rel, st.st_size))
            total += st.st_size
    for rel, size in sorted(entries):
        digest.update(rel.encode("utf-8", "surrogateescape"))
        digest.update(b"\0")
        digest.update(str(size).encode("ascii"))
        digest.update(b"\n")
    return digest.hexdigest(), total


def relpath(path: Path) -> str:
    p = Path(path)
    try:
        return p.relative_to(ROOT).as_posix()
    except ValueError:
        return p.as_posix()


def read_text(path: Path) -> str:
    try:
        return Path(path).read_text(encoding="utf-8")
    except UnicodeDecodeError:
        return Path(path).read_text(encoding="utf-8", errors="replace")


def read_json(path: Path):
    return json.loads(read_text(path))


def clean_text(value) -> str | None:
    if value is None:
        return None
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (dict, list)):
        return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    s = str(value).strip()
    return s if s else None


def norm_key(value) -> str:
    if value is None:
        return ""
    return re.sub(r"\s+", " ", str(value).strip()).upper()


def canonical_code(value) -> str:
    s = norm_key(value)
    if s.startswith("0X"):
        s = s[2:].strip()
    return s


def canon_hex(value) -> str:
    s = norm_key(value)
    if s.startswith("0X"):
        s = s[2:]
    s = s.replace(" ", "").replace("_", "")
    return s


GENERIC_BRANDS = {
    "",
    "generic",
    "generic/pt",
    "other",
    "unknown",
    "dtcp",
    "universal",
    "obd",
    "obd2",
    "obdii",
    "standard",
    "all",
}
BRAND_ALIASES = {
    "vw": "volkswagen",
    "v w": "volkswagen",
    "alfa romeo": "alfaromeo",
    "alfaromeo": "alfaromeo",
    "mercedes benz": "mercedes",
    "mercedes-benz": "mercedes",
    "chevy": "chevrolet",
    "chevorlet": "chevrolet",
    "rolls royce": "rollsroyce",
    "aston martin": "astonmartin",
    "land rover": "landrover",
    "alfa": "alfa",
    # WP33 brand-label canonicalization for Delphi/UnlockECU/PSA-RE short slugs
    "stla": "stellantis",
    "mitsu": "mitsubishi",
    "volvotr": "volvotrucks",
    "ddc": "detroit",
    "rnlt": "renault",
}


def norm_brand(value, default: str = "generic") -> str:
    if value is None:
        return default
    raw = str(value).strip().lower()
    if not raw:
        return default
    if raw in GENERIC_BRANDS:
        return default
    if raw in BRAND_ALIASES:
        return BRAND_ALIASES[raw]
    s = re.sub(r"[^a-z0-9]+", "", raw)
    if not s:
        return default
    if s in ("generic", "other", "unknown", "dtcp", "universal"):
        return default
    if s in BRAND_ALIASES:
        return BRAND_ALIASES[s]
    return s


def json_compact(obj) -> str:
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


# ---------------------------------------------------------------------------
# Licence metadata (from local LICENSE files / crate docs / SOURCES.md)
# ---------------------------------------------------------------------------
LICENSE_PREFIXES = [
    ("data/obdex/", "CC0-1.0"),
    ("data/global/lucasveneno-dtc/", "MIT"),
    ("data/global/sensei-caruspex/", "MIT"),
    ("data/global/wal33d-dtc-database/", "MIT"),
    ("data/global/erdesigns-delphi-obd/", "Delphi-OBD Proprietary License 1.0"),
    ("data/stellantis/pypsadiag/", "GPL-2.0"),
    ("data/staged/seedkey_and_routines/unlock-ecu/", "MIT"),
    ("data/staged/seedkey_and_routines/psa-seedkey-algorithm/", "GPL-3.0"),
    ("data/staged/seedkey_and_routines/beemuu/", "GPL-3.0"),
    ("data/staged/seedkey_and_routines/vag-sa2-seed-key/", "MIT"),
    ("data/renault/renault-5-e-tech-obd/", "CC-BY-SA-4.0"),
    ("data/renault/k9k-pids/", "MIT"),
    ("data/renault/canze-plus/", "CanZE license (see LICENSE.md)"),
    ("data/ev/mg-ev-obd-pid/", "Apache-2.0"),
    ("data/global/meatpi-wican-fw/", "GPL-3.0"),
    ("crates/openlaunch-core/src/dtc.rs", "GPL-3.0"),
]

DELPHI_FIXED_LICENSES = {
    "catalogs/vin/wmi.json": "CC BY-SA 4.0; BSD-3-Clause",
    "catalogs/obd2/pids-mode01.json": "CC BY-SA 4.0",
    "catalogs/obd2/wwhobd-dids.json": "CC BY-SA 4.0",
    "catalogs/obd2-pids.json": "CC BY-SA 4.0",
    "catalogs/uds-standard.json": "CC BY-SA 4.0",
    "catalogs/j1939/pgns.json": "MIT",
    "catalogs/j1939-pgns.json": "MIT",
    "catalogs/j1939/spns.json": "MIT",
    "catalogs/j1939/fmis.json": "MIT",
}


def license_for(rel: str, hint: str | None = None) -> str:
    rel = rel.replace("\\", "/")
    if hint:
        return hint
    if rel.startswith("data/global/erdesigns-delphi-obd/"):
        tail = rel[len("data/global/erdesigns-delphi-obd/") :]
        if tail in DELPHI_FIXED_LICENSES:
            return DELPHI_FIXED_LICENSES[tail]
    for prefix, lic in LICENSE_PREFIXES:
        if rel == prefix or rel.startswith(prefix):
            return lic
    return "unspecified"


def license_for_entry(rel: str, text: str | None) -> str:
    if rel.startswith("data/global/erdesigns-delphi-obd/") and text:
        low = text.lower()
        parts = []
        if "obdb" in low:
            parts.append("CC BY-SA 4.0")
        if "python-obd" in low or "python_obd" in low:
            parts.append("GPL-2.0-or-later")
        if "wal33d" in low:
            parts.append("MIT")
        if "vininfo" in low:
            parts.append("BSD-3-Clause")
        if parts:
            return "; ".join(sorted(set(parts)))
    return license_for(rel)


class SourceRegistry:
    def __init__(self):
        self.docs: dict[str, dict] = {}

    def add(
        self,
        rel: str,
        *,
        kind: str,
        title: str | None = None,
        confidence: str = "imported_unverified",
        license: str | None = None,
        tier: str | None = None,
        url: str | None = None,
        notes: str | None = None,
        records: int = 0,
    ) -> None:
        if confidence not in ALLOWED_CONFIDENCE:
            raise BuildError(f"invalid confidence {confidence!r} for {rel}")
        path = ROOT / rel
        if not path.exists():
            raise BuildError(f"source path does not exist: {rel}")
        lic = license or license_for(rel)
        d = self.docs.get(rel)
        if d is None:
            self.docs[rel] = {
                "source_key": rel,
                "path": rel,
                "kind": kind,
                "title": title or Path(rel).name,
                "license": lic,
                "tier": tier,
                "confidence": confidence,
                "url": url,
                "notes": notes,
                "records": int(records),
            }
        else:
            if title and (d["title"] == Path(rel).name or not d["title"]):
                d["title"] = title
            if url and not d["url"]:
                d["url"] = url
            if notes and not d["notes"]:
                d["notes"] = notes
            if lic and d["license"] == "unspecified":
                d["license"] = lic
            if tier and not d["tier"]:
                d["tier"] = tier
            d["records"] += int(records)

    def add_records(self, rel: str, n: int) -> None:
        if rel not in self.docs:
            raise BuildError(f"add_records before register: {rel}")
        self.docs[rel]["records"] += int(n)


class RowMerger:
    """Deduplicating accumulator preserving provenance, aliases and conflicts."""

    def __init__(
        self,
        table: str,
        key_fields: tuple[str, ...],
        scalar_fields: tuple[str, ...] | list[str],
        list_fields: tuple[str, ...] | list[str] = (),
        conflict_fields: tuple[str, ...] | list[str] = (),
    ):
        self.table = table
        self.key_fields = tuple(key_fields)
        self.scalar_fields = tuple(scalar_fields)
        self.list_fields = tuple(list_fields)
        self.conflict_fields = set(conflict_fields)
        self.rows: dict[tuple, dict] = {}
        self.raw = 0
        self.skipped = 0

    def add(
        self,
        key: tuple,
        values: dict,
        *,
        source: str,
        confidence: str,
        license: str = "unspecified",
        tier: str | None = None,
        priority: int = 100,
    ) -> None:
        if confidence not in ALLOWED_CONFIDENCE:
            raise BuildError(f"{self.table}: bad confidence {confidence!r}")
        if len(key) != len(self.key_fields):
            raise BuildError(f"{self.table}: bad key length")
        k = tuple("" if v is None else str(v) for v in key)
        if not any(k):
            self.skipped += 1
            return
        self.raw += 1
        st = self.rows.get(k)
        if st is None:
            st = {
                "fields": {},
                "lists": {f: set() for f in self.list_fields},
                "conflicts": {f: {} for f in self.conflict_fields},
                "sources": set(),
                "licenses": set(),
                "confidences": set(),
                "tier": None,
                "best_source": None,
            }
            self.rows[k] = st
        st["sources"].add(source)
        st["licenses"].add(license or "unspecified")
        st["confidences"].add(confidence)
        src_rank = (priority, source)
        if st["best_source"] is None or src_rank < st["best_source"]:
            st["best_source"] = src_rank
        if tier:
            tier_rank = (priority, source, str(tier))
            if st["tier"] is None or tier_rank < st["tier"][0]:
                st["tier"] = (tier_rank, str(tier))
        for field in self.scalar_fields:
            val = clean_text(values.get(field))
            if val is None:
                continue
            if field in self.conflict_fields:
                cm = st["conflicts"][field]
                cm.setdefault(val, set()).add(source)
            prev = st["fields"].get(field)
            if prev is None or src_rank < (prev[0], prev[2]):
                st["fields"][field] = (priority, val, source)
        for field in self.list_fields:
            raw_items = values.get(field)
            if not raw_items:
                continue
            if isinstance(raw_items, str):
                try:
                    raw_items = json.loads(raw_items)
                except Exception:
                    raw_items = [raw_items]
            if not isinstance(raw_items, (list, tuple, set)):
                raw_items = [raw_items]
            for item in raw_items:
                item_v = clean_text(item)
                if item_v:
                    st["lists"][field].add(item_v)

    def rows_for_insert(self) -> list[dict]:
        out: list[dict] = []
        for key in sorted(self.rows):
            st = self.rows[key]
            row: dict = dict(zip(self.key_fields, key))
            for field in self.scalar_fields:
                item = st["fields"].get(field)
                row[field] = item[1] if item else None
            for field in self.list_fields:
                row[field] = json_compact(sorted(st["lists"][field]))
            conflicts = []
            for field in sorted(self.conflict_fields):
                chosen = row.get(field)
                for val, srcs in sorted(st["conflicts"][field].items()):
                    if val != chosen:
                        conflicts.append(
                            {
                                "field": field,
                                "value": val,
                                "sources": sorted(srcs),
                            }
                        )
            row["conflicts"] = json_compact(conflicts)
            row["sources"] = json_compact(sorted(st["sources"]))
            if row.get("extra") is None and "extra" in row:
                row["extra"] = "{}"
            if "keys" in row and row.get("keys") is None:
                row["keys"] = "{}" if self.table == "ecus" else "[]"
            if "values_json" in row and row.get("values_json") is None:
                row["values_json"] = "{}"
            if "fields_json" in row and row.get("fields_json") is None:
                row["fields_json"] = "{}"
            if "keywords" in row and row.get("keywords") is None:
                row["keywords"] = "{}"
            if "brand" in row and row.get("brand") is None:
                row["brand"] = "generic"
            if "scope" in row and row.get("scope") is None:
                row["scope"] = ""
            if "protocol" in row and row.get("protocol") is None:
                row["protocol"] = ""
            if "bus" in row and row.get("bus") is None:
                row["bus"] = ""
            if "addressing" in row and row.get("addressing") is None:
                row["addressing"] = "11bit"
            if "kind" in row and row.get("kind") is None:
                row["kind"] = "ingested"
            lics = sorted(st["licenses"])
            row["license"] = "; ".join(lics) if lics else "unspecified"
            row["confidence"] = max(st["confidences"], key=lambda c: CONF_RANK[c])
            row["tier"] = st["tier"][1] if st["tier"] else None
            row["source"] = st["best_source"][1] if st["best_source"] else sorted(st["sources"])[0]
            row["vehicle_verified"] = 0
            out.append(row)
        return out


PROV_COLUMNS = [
    "source",
    "sources",
    "license",
    "tier",
    "confidence",
    "vehicle_verified",
]

PROV_DDL = """
    source TEXT NOT NULL,
    sources TEXT NOT NULL DEFAULT '[]',
    license TEXT NOT NULL DEFAULT 'unspecified',
    tier TEXT,
    confidence TEXT NOT NULL CHECK (confidence IN ('oem_manual','multi_source_confirmed','forum_reported','imported_unverified','auto_glossary_tr','generic_sae_tr_backfill')),
    vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK (vehicle_verified = 0)
"""

SCHEMA: dict[str, str] = {
    "dtcs": f"""
        CREATE TABLE dtcs (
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
        CREATE TABLE dids_pids (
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
        CREATE TABLE proxi_coding (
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
        CREATE TABLE ecus (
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
    "seedkey_refs": f"""
        CREATE TABLE seedkey_refs (
            id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL,
            identifier TEXT NOT NULL,
            name TEXT,
            provider TEXT NOT NULL DEFAULT '',
            access_level TEXT,
            seed_length INTEGER,
            key_length INTEGER,
            brand TEXT NOT NULL DEFAULT 'generic',
            scope TEXT NOT NULL DEFAULT '',
            keys TEXT NOT NULL DEFAULT '[]',
            aliases TEXT NOT NULL DEFAULT '[]',
            extra TEXT NOT NULL DEFAULT '{{}}',
            conflicts TEXT NOT NULL DEFAULT '[]',
            {PROV_DDL},
            UNIQUE (kind, identifier, provider, scope)
        )
    """,
    "routines": f"""
        CREATE TABLE routines (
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
    "can_messages": f"""
        CREATE TABLE can_messages (
            id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL,
            identifier TEXT NOT NULL,
            name TEXT,
            bus TEXT,
            dlc TEXT,
            period_ms TEXT,
            content TEXT,
            fields_json TEXT NOT NULL DEFAULT '{{}}',
            brand TEXT NOT NULL DEFAULT 'generic',
            vehicle TEXT,
            scope TEXT NOT NULL DEFAULT '',
            extra TEXT NOT NULL DEFAULT '{{}}',
            conflicts TEXT NOT NULL DEFAULT '[]',
            {PROV_DDL},
            UNIQUE (kind, identifier, scope)
        )
    """,
    "manuals": f"""
        CREATE TABLE manuals (
            id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL,
            identifier TEXT NOT NULL,
            title TEXT,
            path TEXT,
            url TEXT,
            chars INTEGER,
            keywords TEXT NOT NULL DEFAULT '{{}}',
            content TEXT,
            brand TEXT NOT NULL DEFAULT 'generic',
            scope TEXT NOT NULL DEFAULT '',
            extra TEXT NOT NULL DEFAULT '{{}}',
            conflicts TEXT NOT NULL DEFAULT '[]',
            {PROV_DDL},
            UNIQUE (kind, identifier)
        )
    """,
    "translations": f"""
        CREATE TABLE translations (
            id INTEGER PRIMARY KEY,
            locale TEXT NOT NULL,
            context TEXT NOT NULL,
            key TEXT NOT NULL,
            value TEXT,
            scope TEXT NOT NULL DEFAULT '',
            extra TEXT NOT NULL DEFAULT '{{}}',
            conflicts TEXT NOT NULL DEFAULT '[]',
            {PROV_DDL},
            UNIQUE (locale, context, key, scope)
        )
    """,
    "wmi": f"""
        CREATE TABLE wmi (
            id INTEGER PRIMARY KEY,
            kind TEXT NOT NULL,
            code TEXT NOT NULL,
            name TEXT,
            scope TEXT NOT NULL DEFAULT '',
            extra TEXT NOT NULL DEFAULT '{{}}',
            source TEXT NOT NULL,
            sources TEXT NOT NULL DEFAULT '[]',
            license TEXT NOT NULL DEFAULT 'unspecified',
            tier TEXT,
            confidence TEXT NOT NULL CHECK (confidence IN ('oem_manual','multi_source_confirmed','forum_reported','imported_unverified','auto_glossary_tr','generic_sae_tr_backfill')),
            vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK (vehicle_verified = 0),
            UNIQUE (kind, code, scope)
        )
    """,
    "sources": f"""
        CREATE TABLE sources (
            id INTEGER PRIMARY KEY,
            source_key TEXT NOT NULL UNIQUE,
            path TEXT NOT NULL,
            title TEXT,
            kind TEXT,
            license TEXT NOT NULL DEFAULT 'unspecified',
            tier TEXT,
            confidence TEXT NOT NULL CHECK (confidence IN ('oem_manual','multi_source_confirmed','forum_reported','imported_unverified','auto_glossary_tr','generic_sae_tr_backfill')),
            vehicle_verified INTEGER NOT NULL DEFAULT 0 CHECK (vehicle_verified = 0),
            sha256 TEXT,
            bytes INTEGER,
            records INTEGER NOT NULL DEFAULT 0,
            url TEXT,
            notes TEXT,
            source TEXT NOT NULL,
            sources TEXT NOT NULL DEFAULT '[]'
        )
    """,
    "ecu_topology": f"""
        CREATE TABLE ecu_topology (
            id INTEGER PRIMARY KEY,
            brand TEXT NOT NULL,
            ecu_name TEXT NOT NULL,
            protocol TEXT NOT NULL,
            tx_id INTEGER NOT NULL,
            rx_id INTEGER NOT NULL,
            addressing TEXT NOT NULL CHECK (addressing IN ('11bit','29bit','bmw_ext')),
            bus TEXT NOT NULL DEFAULT '',
            scope TEXT NOT NULL DEFAULT '',
            extra TEXT NOT NULL DEFAULT '{{}}',
            conflicts TEXT NOT NULL DEFAULT '[]',
            {PROV_DDL},
            UNIQUE (brand, ecu_name, addressing, tx_id, rx_id)
        )
    """,
    "dataset_ledger": """
        CREATE TABLE dataset_ledger (
            dataset TEXT PRIMARY KEY,
            status TEXT NOT NULL CHECK (status IN ('IN_SQLITE','ATTACHED_SQLITE','EXTERNAL_TOOL','NO_USABLE_DATA','UNLINKED_DATA')),
            ingestor TEXT,
            file_count INTEGER NOT NULL DEFAULT 0,
            total_bytes INTEGER NOT NULL DEFAULT 0,
            latest_mtime_ns INTEGER,
            sqlite_rows INTEGER NOT NULL DEFAULT 0,
            license TEXT,
            reason TEXT NOT NULL DEFAULT '',
            synced_at TEXT NOT NULL
        )
    """,
    "file_ledger": """
        CREATE TABLE file_ledger (
            rel_path TEXT PRIMARY KEY,
            dataset TEXT NOT NULL,
            ext TEXT NOT NULL,
            size_bytes INTEGER NOT NULL DEFAULT 0,
            status TEXT NOT NULL CHECK (
                status IN ('INGESTED','NON_DATA_CODE','RAW_TRACE','QUARANTINED')
                OR (status LIKE 'DUPLICATE_OF:%' AND length(status) > 13)
            ),
            sqlite_rows INTEGER NOT NULL DEFAULT 0,
            ingestor TEXT,
            reason TEXT NOT NULL DEFAULT '',
            synced_at TEXT NOT NULL
        )
    """,
}

SCHEMA["web_url_ledger"] = """
CREATE TABLE web_url_ledger (
            canonical_url TEXT PRIMARY KEY,
            domain TEXT NOT NULL DEFAULT '',
            repo_slug TEXT NOT NULL DEFAULT '',
            source_type TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL CHECK (status IN (
                'DOWNLOADED_INGESTED','DOWNLOADED_TOOL_OR_REF','CHECKED_NO_DATA',
                'REJECTED_POLICY','DEAD_END_HTTP_OR_PAYWALL'
            )),
            local_path TEXT,
            sqlite_rows INTEGER NOT NULL DEFAULT 0,
            first_seen_in TEXT NOT NULL DEFAULT '',
            notes TEXT NOT NULL DEFAULT '',
            updated_at TEXT NOT NULL
        )
"""


TABLE_COLUMNS: dict[str, list[str]] = {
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
    ]
    + PROV_COLUMNS,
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
    ]
    + PROV_COLUMNS,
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
    ]
    + PROV_COLUMNS,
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
    ]
    + PROV_COLUMNS,
    "seedkey_refs": [
        "kind",
        "identifier",
        "name",
        "provider",
        "access_level",
        "seed_length",
        "key_length",
        "brand",
        "scope",
        "keys",
        "aliases",
        "extra",
        "conflicts",
    ]
    + PROV_COLUMNS,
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
    ]
    + PROV_COLUMNS,
    "can_messages": [
        "kind",
        "identifier",
        "name",
        "bus",
        "dlc",
        "period_ms",
        "content",
        "fields_json",
        "brand",
        "vehicle",
        "scope",
        "extra",
        "conflicts",
    ]
    + PROV_COLUMNS,
    "manuals": [
        "kind",
        "identifier",
        "title",
        "path",
        "url",
        "chars",
        "keywords",
        "content",
        "brand",
        "scope",
        "extra",
        "conflicts",
    ]
    + PROV_COLUMNS,
    "translations": [
        "locale",
        "context",
        "key",
        "value",
        "scope",
        "extra",
        "conflicts",
    ]
    + PROV_COLUMNS,
    "wmi": ["kind", "code", "name", "scope", "extra"] + PROV_COLUMNS,
    "ecu_topology": [
        "brand",
        "ecu_name",
        "protocol",
        "tx_id",
        "rx_id",
        "addressing",
        "bus",
        "scope",
        "extra",
        "conflicts",
    ]
    + PROV_COLUMNS,
}

FTS_SPECS = [
    (
        "dtcs_fts",
        "dtcs",
        "code, title, title_tr, description, description_tr, brand, aliases",
    ),
    (
        "dids_pids_fts",
        "dids_pids",
        "identifier, name, description, aliases, brand, formula, header, ecu, unit",
    ),
    (
        "proxi_coding_fts",
        "proxi_coding",
        "identifier, feature, platform, values_json, notes, brand",
    ),
    (
        "ecus_fts",
        "ecus",
        "identifier, name, brand, platform, part_number, engine, vehicle, aliases",
    ),
    (
        "seedkey_refs_fts",
        "seedkey_refs",
        "identifier, name, provider, aliases, keys, extra, brand",
    ),
    (
        "manuals_fts",
        "manuals",
        "identifier, title, content, keywords, brand",
    ),
    (
        "can_messages_fts",
        "can_messages",
        "identifier, name, content, bus, vehicle",
    ),
]

INDEXES = [
    "CREATE INDEX idx_dtcs_code ON dtcs(code)",
    "CREATE INDEX idx_dtcs_brand_code ON dtcs(brand, code)",
    "CREATE INDEX idx_dtcs_scope ON dtcs(scope)",
    "CREATE INDEX idx_dids_identifier ON dids_pids(identifier)",
    "CREATE INDEX idx_dids_kind_identifier ON dids_pids(kind, identifier)",
    "CREATE INDEX idx_proxi_byte ON proxi_coding(byte_index)",
    "CREATE INDEX idx_proxi_kind ON proxi_coding(kind)",
    "CREATE INDEX idx_ecus_identifier ON ecus(identifier)",
    "CREATE INDEX idx_ecus_kind ON ecus(kind)",
    "CREATE INDEX idx_seed_identifier ON seedkey_refs(identifier)",
    "CREATE INDEX idx_seed_kind ON seedkey_refs(kind)",
    "CREATE INDEX idx_routines_identifier ON routines(identifier)",
    "CREATE INDEX idx_can_identifier ON can_messages(identifier)",
    "CREATE INDEX idx_manuals_identifier ON manuals(identifier)",
    "CREATE INDEX idx_translations_key ON translations(key)",
    "CREATE INDEX idx_wmi_code ON wmi(code)",
    "CREATE INDEX idx_ecu_topology_brand ON ecu_topology(brand)",
    "CREATE INDEX idx_ecu_topology_tx ON ecu_topology(tx_id)",
    "CREATE INDEX idx_dataset_ledger_status ON dataset_ledger(status)",
    "CREATE INDEX idx_file_ledger_dataset ON file_ledger(dataset)",
    "CREATE INDEX idx_file_ledger_status ON file_ledger(status)",
    "CREATE INDEX idx_file_ledger_ext ON file_ledger(ext)",
    "CREATE INDEX idx_web_url_repo ON web_url_ledger(repo_slug)",
    "CREATE INDEX idx_web_url_domain ON web_url_ledger(domain)",
    "CREATE INDEX idx_web_url_status ON web_url_ledger(status)",
]


# ---------------------------------------------------------------------------
# WP18-B ingestor integration + dataset ledger
# ---------------------------------------------------------------------------
INGESTOR_DIR = ROOT / "tools" / "ingestors"
INGESTOR_MODULES = (
    "vag",
    "bmw_mb",
    "honda_hkmc",
    "suzuki_fiat_ford_toyota",
    "global_ev_auto",
    "wp32_ingest",
    "wp34_ingest",
    "wp35_ingest",
)

INGESTOR_KEY_FIELDS: dict[str, tuple[str, ...]] = {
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
    "ecu_topology": ("brand", "ecu_name", "addressing", "tx_id", "rx_id"),
}

UPPERCASE_IDENTIFIER_TABLES = {
    "dtcs": "code",
    "dids_pids": "identifier",
    "proxi_coding": "identifier",
    "ecus": "identifier",
    "seedkey_refs": "identifier",
    "can_messages": "identifier",
    "manuals": "identifier",
}


def dataset_of_path(rel: str | None) -> str | None:
    """Mirror data_inventory.dataset_of for a repo-relative source path."""
    if not rel:
        return None
    p = str(rel).replace("\\", "/")
    if p.startswith("./"):
        p = p[2:]
    if p.startswith("data/"):
        p = p[5:]
    elif not p.startswith("data/"):
        # Sources outside data/ (e.g. crates/.../dtc.rs) are not datasets.
        return None
    parts = [part for part in p.split("/") if part]
    if not parts:
        return None
    if len(parts) >= 3:
        return parts[0] + "/" + parts[1]
    if len(parts) == 2:
        # A source key that is itself a depth-2 dataset directory (e.g.
        # data/ddt4all/ecu-json or data/hyundai/jejusoul-hkmc-evs) belongs to
        # that dataset, whereas a direct file under a top-level folder (e.g.
        # data/vag/vw_eup_carscanner.csv) belongs to the top-level dataset.
        candidate = DATA / parts[0] / parts[1]
        if candidate.is_dir():
            return parts[0] + "/" + parts[1]
        return parts[0]
    return "(root)"


def discover_dataset_keys(data_root: Path) -> set[str]:
    """Mirror tools/data_inventory.py discover_dataset_dirs."""
    keys: set[str] = set()
    try:
        top_entries = sorted(os.scandir(data_root), key=lambda e: e.name)
    except OSError:
        return keys
    has_root_files = False
    for top in top_entries:
        try:
            if not top.is_dir(follow_symlinks=False):
                if is_runtime_overlay_filename(top.name):
                    continue
                if top.is_file(follow_symlinks=False) or top.is_symlink():
                    has_root_files = True
                continue
        except OSError:
            continue
        has_subdirs = False
        has_direct_files = False
        try:
            children = sorted(os.scandir(top.path), key=lambda e: e.name)
        except OSError:
            children = []
        for child in children:
            try:
                if child.is_dir(follow_symlinks=False):
                    has_subdirs = True
                    keys.add(f"{top.name}/{child.name}")
                elif child.is_file(follow_symlinks=False) or child.is_symlink():
                    has_direct_files = True
            except OSError:
                continue
        if has_direct_files or not has_subdirs:
            keys.add(top.name)
    if has_root_files:
        keys.add("(root)")
    return keys


def scan_dataset_meta(data_root: Path, dataset: str) -> tuple[int, int, int | None]:
    """Return (file_count, total_bytes, latest_mtime_ns) for one dataset key."""
    files = 0
    total = 0
    latest = 0
    if dataset == "(root)":
        try:
            entries = list(os.scandir(data_root))
        except OSError:
            entries = []
        for entry in entries:
            name = entry.name
            if name.startswith(".openlaunch_unified.sqlite.tmp"):
                continue
            if is_runtime_overlay_filename(name):
                continue
            try:
                if entry.is_file(follow_symlinks=False):
                    st = entry.stat(follow_symlinks=False)
                    files += 1
                    total += st.st_size
                    latest = max(latest, st.st_mtime_ns)
                elif entry.is_symlink():
                    files += 1
                    latest = max(latest, entry.stat(follow_symlinks=False).st_mtime_ns)
            except OSError:
                continue
        return files, total, (latest or None)

    if "/" in dataset:
        base = data_root / dataset
        recursive = True
    else:
        base = data_root / dataset
        recursive = False
    if not base.is_dir():
        return 0, 0, None
    if not recursive:
        try:
            entries = list(os.scandir(base))
        except OSError:
            entries = []
        for entry in entries:
            try:
                if entry.is_file(follow_symlinks=False):
                    st = entry.stat(follow_symlinks=False)
                    files += 1
                    total += st.st_size
                    latest = max(latest, st.st_mtime_ns)
                elif entry.is_symlink():
                    files += 1
                    latest = max(latest, entry.stat(follow_symlinks=False).st_mtime_ns)
            except OSError:
                continue
        try:
            latest = max(latest, base.stat().st_mtime_ns)
        except OSError:
            pass
        return files, total, (latest or None)
    for root_dir, dirnames, filenames in os.walk(base, followlinks=False):
        dirnames[:] = [d for d in dirnames if not os.path.islink(os.path.join(root_dir, d))]
        try:
            latest = max(latest, os.stat(root_dir).st_mtime_ns)
        except OSError:
            pass
        for filename in filenames:
            if filename.startswith(".openlaunch_unified.sqlite.tmp"):
                continue
            path = os.path.join(root_dir, filename)
            try:
                st = os.lstat(path)
            except OSError:
                continue
            files += 1
            total += st.st_size
            latest = max(latest, st.st_mtime_ns)
    return files, total, (latest or None)


def load_ingestor_helper(module_name: str, attr: str):
    """Load a callable helper from ``tools/ingestors/<module_name>.py``."""
    path = INGESTOR_DIR / f"{module_name}.py"
    if not path.is_file():
        raise BuildError(f"ingestor helper module missing: {path}")
    spec = importlib.util.spec_from_file_location(
        f"openlaunch_ingestor_helper_{module_name}", path
    )
    if spec is None or spec.loader is None:
        raise BuildError(f"cannot load ingestor helper {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    fn = getattr(module, attr, None)
    if not callable(fn):
        raise BuildError(f"ingestor helper {path} missing callable {attr}")
    return fn


def load_ingestor_batches() -> list[dict]:
    """Import and run every tools/ingestors/*.py module (WP18-B)."""
    batches: list[dict] = []
    if not INGESTOR_DIR.is_dir():
        return batches
    module_names = list(INGESTOR_MODULES)
    for path in sorted(INGESTOR_DIR.glob("*.py")):
        if path.name.startswith("_") or path.stem == "common":
            continue
        if path.stem not in module_names:
            module_names.append(path.stem)
    for name in module_names:
        path = INGESTOR_DIR / f"{name}.py"
        if not path.is_file():
            continue
        start = time.perf_counter()
        spec = importlib.util.spec_from_file_location(f"openlaunch_ingestor_{name}", path)
        if spec is None or spec.loader is None:
            raise BuildError(f"cannot load ingestor module {path}")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        ingest_fn = getattr(module, "ingest", None)
        if not callable(ingest_fn):
            raise BuildError(f"ingestor {name} does not expose ingest(data_root)")
        try:
            batch = ingest_fn(DATA)
        except Exception as exc:  # noqa: BLE001
            raise BuildError(f"ingestor {name} failed: {exc}") from exc
        if hasattr(batch, "to_dict"):
            payload = batch.to_dict()
        elif isinstance(batch, dict):
            payload = batch
        else:
            raise BuildError(f"ingestor {name} returned unsupported batch type {type(batch)!r}")
        rows = payload.get("rows") or {}
        sources = payload.get("sources") or []
        quarantined = payload.get("quarantined") or []
        counts = {t: len(v) for t, v in rows.items() if v}
        total_rows = sum(counts.values())
        batches.append(
            {
                "module": name,
                "rows": rows,
                "sources": sources,
                "quarantined": quarantined,
                "stats": payload.get("stats") or {},
            }
        )
        elapsed = time.perf_counter() - start
        log(
            f"  ingestor {name:<24} rows={total_rows:>8} sources={len(sources):>4} "
            f"quarantined={len(quarantined):>3} ({elapsed:.2f}s)"
        )
    return batches


def register_ingestor_sources(reg: SourceRegistry, batches: list[dict]) -> None:
    """Register every ingestor source file in the provenance registry."""
    invalid: list[str] = []
    for batch in batches:
        module = batch["module"]
        for entry in batch.get("sources") or []:
            rel = entry.get("path") if isinstance(entry, dict) else None
            if not rel:
                invalid.append(f"{module}: source entry missing path")
                continue
            rel = str(rel).replace("\\", "/")
            while rel.startswith("./"):
                rel = rel[2:]
            path = ROOT / rel
            if not path.exists():
                invalid.append(f"{module}: {rel} (does not exist)")
                continue
            confidence = entry.get("confidence") or "imported_unverified"
            if confidence not in CONF_RANK:
                confidence = "imported_unverified"
            reg.add(
                rel,
                kind=entry.get("kind") or f"ingestor_{module}",
                title=entry.get("title"),
                confidence=confidence,
                license=entry.get("license") or license_for(rel),
                tier=entry.get("tier"),
                url=entry.get("url"),
                notes=entry.get("notes"),
                records=int(entry.get("records") or 0),
            )
    if invalid:
        preview = "\n  ".join(invalid[:25])
        raise BuildError(
            f"ingestor sources must be existing repo-relative files ({len(invalid)} invalid):\n  {preview}"
        )


def merge_ingestor_rows(
    m: RowMerger,
    table: str,
    batches: list[dict],
    reg: SourceRegistry,
    dataset_rows: dict[str, int],
    ingestor_touch: dict[str, dict[str, int]],
) -> None:
    """Merge normalized ingestor rows into the table's RowMerger."""
    key_fields = INGESTOR_KEY_FIELDS[table]
    known_cols = TABLE_COLUMNS[table]
    ident_col = UPPERCASE_IDENTIFIER_TABLES.get(table)
    for batch in batches:
        module = batch["module"]
        rows = (batch.get("rows") or {}).get(table) or []
        for row in rows:
            if not isinstance(row, dict):
                continue
            src = clean_text(row.get("source"))
            if not src:
                raise BuildError(f"{module}.{table}: row missing source")
            if src not in reg.docs:
                raise BuildError(f"{module}.{table}: unregistered source {src!r}")
            normalized: dict = {}
            for field in key_fields:
                val = clean_text(row.get(field))
                normalized[field] = val or ""
            if table == "ecu_topology":
                normalized["brand"] = norm_brand(normalized.get("brand"))
                normalized["ecu_name"] = (normalized.get("ecu_name") or "").strip()
                normalized["addressing"] = (normalized.get("addressing") or "").strip().lower()
                for int_field in ("tx_id", "rx_id"):
                    raw_val = normalized.get(int_field) or "0"
                    try:
                        parsed_int = int(str(raw_val), 0)
                    except ValueError:
                        try:
                            parsed_int = int(str(raw_val), 16)
                        except ValueError:
                            parsed_int = 0
                    normalized[int_field] = parsed_int
            elif table == "dtcs":
                normalized["code"] = canonical_code(normalized.get("code"))
                normalized["brand"] = norm_brand(normalized.get("brand"))
                normalized["scope"] = normalized.get("scope") or ""
            elif table == "proxi_coding":
                normalized["kind"] = normalized.get("kind") or "ingested"
                normalized["identifier"] = (normalized.get("identifier") or "").upper()
                normalized["platform"] = normalized.get("platform") or ""
                normalized["scope"] = normalized.get("scope") or ""
            elif table == "can_messages":
                normalized["kind"] = normalized.get("kind") or "ingested"
                normalized["identifier"] = (normalized.get("identifier") or "").upper()
                normalized["scope"] = normalized.get("scope") or ""
            elif table == "manuals":
                normalized["kind"] = normalized.get("kind") or "ingested"
                normalized["identifier"] = (normalized.get("identifier") or "").upper()
            elif table == "translations":
                normalized["locale"] = normalized.get("locale") or "tr"
                normalized["context"] = (normalized.get("context") or "").upper()
                normalized["scope"] = normalized.get("scope") or ""
            elif table == "wmi":
                normalized["kind"] = normalized.get("kind") or "wmi"
                normalized["code"] = (normalized.get("code") or "").upper()
                normalized["scope"] = normalized.get("scope") or ""
            else:
                normalized["kind"] = normalized.get("kind") or "ingested"
                normalized["identifier"] = (normalized.get("identifier") or "").upper()
                normalized["brand"] = norm_brand(normalized.get("brand"))
                normalized["scope"] = normalized.get("scope") or ""
                if table == "seedkey_refs":
                    normalized["provider"] = normalized.get("provider") or ""
            if ident_col and not normalized.get(ident_col):
                continue
            if table == "ecu_topology" and (
                not normalized.get("ecu_name")
                or not normalized.get("tx_id")
                or not normalized.get("rx_id")
            ):
                continue
            if table == "dtcs" and not normalized.get("code"):
                continue
            key = tuple(normalized[f] for f in key_fields)
            values: dict = {}
            for col in known_cols:
                if col in key_fields or col in PROV_COLUMNS or col == "conflicts":
                    continue
                values[col] = row.get(col)
            if "brand" in values:
                values["brand"] = norm_brand(row.get("brand"))
            if table == "proxi_coding" and "byte_index" in values:
                raw_bi = values.get("byte_index")
                bi: int | None = None
                if isinstance(raw_bi, bool):
                    bi = None
                elif isinstance(raw_bi, int):
                    bi = raw_bi
                elif isinstance(raw_bi, str):
                    try:
                        bi = int(raw_bi.strip(), 0)
                    except ValueError:
                        bi = None
                if bi is not None and not (0 <= bi <= 255):
                    bi = None
                values["byte_index"] = bi
            confidence = row.get("confidence") or "imported_unverified"
            if confidence not in CONF_RANK:
                confidence = "imported_unverified"
            license_name = clean_text(row.get("license")) or reg.docs[src].get("license") or "unspecified"
            tier = clean_text(row.get("tier")) or reg.docs[src].get("tier")
            if (
                module == "wp34_ingest"
                and table == "routines"
                and row.get("kind") == "gds4all_addfunction"
            ):
                # WP34 enriches existing gds4all_addfunction rows with decoded
                # ADD-ENG/ADD-TUR label metadata in name/description/options
                # while preserving the WP23 full-step extra JSON untouched.
                values.pop("extra", None)
            if module == "wp35_ingest":
                priority = 75
            elif module == "wp34_ingest":
                priority = 70
            else:
                priority = 80
            m.add(
                key,
                values,
                source=src,
                confidence=confidence,
                license=license_name,
                tier=tier,
                priority=priority,
            )
            ds = dataset_of_path(src)
            if ds:
                ingestor_touch.setdefault(ds, {})
                ingestor_touch[ds][module] = ingestor_touch[ds].get(module, 0) + 1


def load_data_tags_file() -> dict:
    path = ROOT / "tools" / "data_tags.json"
    try:
        raw = json.loads(path.read_text(encoding="utf-8"))
    except Exception:
        return {}
    tags = raw.get("tags") if isinstance(raw, dict) else None
    if not isinstance(tags, dict):
        return {}
    out = {}
    for key, value in tags.items():
        if isinstance(value, dict):
            out[key] = value
    return out


def write_dataset_ledger(
    con: sqlite3.Connection,
    reg: SourceRegistry,
    dataset_counts: dict[str, int],
    ingestor_touch: dict[str, dict[str, int]],
) -> int:
    """Populate dataset_ledger with exact disk-dataset reconciliation."""
    synced_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    disk_keys = discover_dataset_keys(DATA)
    tags = load_data_tags_file()
    # Collect known licenses per dataset from ingestor sources + registry docs.
    ds_licenses: dict[str, str] = {}
    for rel, doc in reg.docs.items():
        ds = dataset_of_path(rel)
        if not ds:
            continue
        lic = (doc.get("license") or "").strip()
        if lic and lic != "unspecified" and ds not in ds_licenses:
            ds_licenses[ds] = lic
    rows = []
    for ds in sorted(disk_keys):
        file_count, total_bytes, latest = scan_dataset_meta(DATA, ds)
        sqlite_rows = int(dataset_counts.get(ds, 0))
        tag = tags.get(ds) or {}
        tag_name = tag.get("tag") if isinstance(tag, dict) else None
        tag_reason = (tag.get("reason") if isinstance(tag, dict) else None) or None
        if ds == "bmw/bmw-unified-db":
            status = "ATTACHED_SQLITE"
            ingestor = "bmw_mb+attach"
            reason = (
                "External 653 MB bmw.sqlite indexed summary rows in unified DB and "
                "read-only ATTACHed by UnifiedDb for deep job/coding queries."
            )
        elif sqlite_rows > 0:
            status = "IN_SQLITE"
            touch = ingestor_touch.get(ds) or {}
            if touch:
                ingestor = max(sorted(touch), key=lambda k: touch[k])
            else:
                ingestor = "build_unified_sqlite"
            reason = tag_reason or f"Indexed into openlaunch_unified.sqlite ({sqlite_rows} rows)"
        elif tag_name == "EXTERNAL_TOOL":
            status = "EXTERNAL_TOOL"
            ingestor = "tags:external_tool"
            reason = tag_reason or "External tool/reference; not runtime vehicle data."
        elif tag_name == "NO_USABLE_DATA":
            status = "NO_USABLE_DATA"
            ingestor = "tags:no_usable_data"
            reason = tag_reason or "Inspected; no usable diagnostic data."
        elif ds == "(root)":
            status = "NO_USABLE_DATA"
            ingestor = "generated"
            reason = "Generated unified SQLite output only; not an input dataset."
        else:
            status = "UNLINKED_DATA"
            ingestor = "unlinked"
            reason = tag_reason or "No rows indexed and no EXTERNAL_TOOL/NO_USABLE_DATA tag reason."
        license_name = ds_licenses.get(ds) or license_for(f"data/{ds}/x")
        if not license_name:
            license_name = "unspecified"
        rows.append(
            (
                ds,
                status,
                ingestor,
                file_count,
                total_bytes,
                latest,
                sqlite_rows,
                license_name,
                reason,
                synced_at,
            )
        )
    con.executemany(
        """INSERT INTO dataset_ledger
           (dataset, status, ingestor, file_count, total_bytes, latest_mtime_ns,
            sqlite_rows, license, reason, synced_at)
           VALUES (?,?,?,?,?,?,?,?,?,?)""",
        rows,
    )
    status_counts: dict[str, int] = {}
    for row in rows:
        status_counts[row[1]] = status_counts.get(row[1], 0) + 1
    log(
        "  dataset_ledger "
        + " ".join(f"{k}={v}" for k, v in sorted(status_counts.items()))
    )
    return len(rows)


# ---------------------------------------------------------------------------
# WP22-B file-level proof ledger (file_ledger)
# ---------------------------------------------------------------------------
# Structured data file extensions covered by the file-level gate (lowercase).
STRUCTURED_EXTENSIONS = frozenset(
    {
        "dbc",
        "csv",
        "tsv",
        "json",
        "xml",
        "xlsx",
        "lbl",
        "xpl",
        "cbf",
        "odx",
        "pdx",
        "sqlite",
        "sql",
    }
)

_FILE_LEDGER_NON_DATA_BASENAMES = {
    "package.json",
    "package-lock.json",
    "composer.json",
    "manifest.json",
    "angular.json",
    "nx.json",
    "lerna.json",
    "cmakepresets.json",
    "jsconfig.json",
    "androidmanifest.xml",
    "pom.xml",
    "license.xml",
}
_FILE_LEDGER_NON_DATA_DIRS = {
    ".vscode",
    ".idea",
    ".github",
    ".devcontainer",
    ".metadata",
    ".cursor",
    ".claude",
    ".planning",
    ".trust-lsp",
    "node_modules",
    ".venv",
    "site-packages",
    ".settings",
    ".cache",
}
_FILE_LEDGER_I18N_DIRS = {
    "translations",
    "i18n",
    "strings",
    "languages",
    "localization",
    "locales",
}
_FILE_LEDGER_DOC_DIRS = {"docs", "doc", "site", "wiki", "website", "www"}
_FILE_LEDGER_CONFIG_BASENAMES = {
    "launchsettings.json",
    "servicedependencies.local.json",
    "extensions.json",
    "settings.json",
    "launch.json",
    "tasks.json",
    "arduino.json",
    "c_cpp_properties.json",
    "appsettings.json",
    "tauri.conf.json",
    "appsscript.json",
    "clasp.json",
    ".prettierrc.json",
    ".eslintrc.json",
    "renovate.json",
    "release-candidate.json",
    "updater.json",
    "hardware.json",
    "version.json",
    "library.json",
    "typedoc.json",
    ".mcp.json",
    "configjson.json",
    "capacitor.config.json",
    "capacitor.plugins.json",
    "allowed-licenses.json",
}
_FILE_LEDGER_MANIFEST_BASENAMES = {
    "releases.json",
    "sources.lock.json",
    "sources.json",
    "build-manifest.json",
    "project_manifest.json",
}

_FILE_LEDGER_CACHES: dict[tuple, object] = {}

# Runtime real-vehicle verification overlay written by `verify-session
# --promote`; never an input dataset and never part of file_ledger/dataset
# counts. Sync/rebuild must preserve it untouched.
VERIFIED_OVERLAY_FILENAME = "verified_overlay.sqlite"
VERIFIED_OVERLAY_SIDECAR_SUFFIXES = ("-wal", "-shm", "-journal")


def is_runtime_overlay_filename(name: str) -> bool:
    """True for the runtime verified overlay SQLite file and its sidecars."""
    base = str(name).replace("\\", "/").rsplit("/", 1)[-1]
    if base == VERIFIED_OVERLAY_FILENAME:
        return True
    return any(
        base == VERIFIED_OVERLAY_FILENAME + suffix
        for suffix in VERIFIED_OVERLAY_SIDECAR_SUFFIXES
    )


def structured_extension(rel: str) -> str:
    """Return lowercase file extension (without dot) for a path."""
    name = str(rel).replace("\\", "/").rsplit("/", 1)[-1]
    if "." not in name or name.startswith(".") and name.count(".") == 1:
        return ""
    return name.rsplit(".", 1)[-1].lower()


def is_structured_data_path(rel: str) -> bool:
    """True when rel has one of the WP22-B structured data extensions."""
    return structured_extension(rel) in STRUCTURED_EXTENSIONS


def iter_structured_data_files(
    data_root: Path | None = None, *, refresh: bool = False
) -> list[tuple[str, Path]]:
    """Enumerate every structured data file under ``data_root`` deterministically.

    Returns ``(repo_rel_path, absolute_path)`` sorted by ``rel_path``; rel_path
    always starts with ``data/`` (matching sources/file_ledger conventions).
    Excludes ``.git`` metadata trees, symlinks, the generated unified SQLite DB
    and its ``.openlaunch_unified.sqlite.tmp*`` temporary files.
    """
    data_dir = Path(data_root) if data_root is not None else DATA
    cache_key = ("scan", os.path.abspath(str(data_dir)))
    cached = None if refresh else _FILE_LEDGER_CACHES.get(cache_key)
    if cached is not None:
        return cached  # type: ignore[return-value]
    out: list[tuple[str, Path]] = []
    if not data_dir.is_dir():
        _FILE_LEDGER_CACHES[cache_key] = out
        return out
    abs_data = os.path.abspath(str(data_dir))
    for root_dir, dirnames, filenames in os.walk(data_dir, followlinks=False):
        dirnames[:] = sorted(
            d
            for d in dirnames
            if d != ".git" and not os.path.islink(os.path.join(root_dir, d))
        )
        for filename in sorted(filenames):
            if filename.startswith(".openlaunch_unified.sqlite.tmp"):
                continue
            if is_runtime_overlay_filename(filename):
                continue
            full = os.path.join(root_dir, filename)
            if os.path.islink(full) or not os.path.isfile(full):
                continue
            if os.path.abspath(root_dir) == abs_data and filename == "openlaunch_unified.sqlite":
                continue
            rel = "data/" + os.path.relpath(full, data_dir).replace(os.sep, "/")
            if not is_structured_data_path(rel):
                continue
            out.append((rel, Path(full)))
    out.sort(key=lambda item: item[0])
    _FILE_LEDGER_CACHES[cache_key] = out
    return out


def _file_ledger_sha256(path: Path) -> str | None:
    try:
        digest = hashlib.sha256()
        with open(path, "rb") as handle:
            for chunk in iter(lambda: handle.read(1 << 20), b""):
                digest.update(chunk)
        return digest.hexdigest()
    except OSError:
        return None


def _file_ledger_norm_registry(source_records) -> dict[str, dict]:
    """Normalize {path: records|(kind,records)|{kind,records}} to dicts."""
    if not source_records:
        return {}
    cache_key = ("file_ledger_src", id(source_records), len(source_records))
    cached = _FILE_LEDGER_CACHES.get(cache_key)
    if cached is not None:
        return cached[1]  # type: ignore[return-value]
    normalized = True
    out: dict[str, dict] = {}
    for key, value in source_records.items():
        if isinstance(value, dict) and "kind" in value and "records" in value:
            out[key] = value
            continue
        normalized = False
        if isinstance(value, dict):
            out[key] = {
                "kind": value.get("kind") or "source",
                "records": int(value.get("records") or 0),
            }
        elif isinstance(value, (tuple, list)):
            out[key] = {
                "kind": str(value[0]) if value else "source",
                "records": int(value[1]) if len(value) > 1 else 0,
            }
        elif isinstance(value, int):
            out[key] = {"kind": "source", "records": value}
        else:
            out[key] = {"kind": str(value), "records": 0}
    if normalized:
        out = source_records
    _FILE_LEDGER_CACHES[cache_key] = (source_records, out)
    return out


def _file_ledger_resolve(rel: str, root: Path, data_root: Path | None) -> Path:
    if data_root is not None:
        if rel.startswith("data/"):
            return Path(data_root) / rel[len("data/") :]
        return Path(root) / rel
    return Path(root) / rel


def _file_ledger_hash_index(
    source_map: dict[str, dict], root: Path, data_root: Path | None
) -> dict:
    cache_key = (
        "file_ledger_hashidx",
        os.path.abspath(str(root)),
        os.path.abspath(str(data_root)) if data_root is not None else "",
        id(source_map),
    )
    cached = _FILE_LEDGER_CACHES.get(cache_key)
    if cached is not None:
        return cached[1]  # type: ignore[return-value]
    by_size: dict[int, list[str]] = {}
    for rel, info in source_map.items():
        if info["records"] <= 0 or not rel.startswith("data/"):
            continue
        if not is_structured_data_path(rel):
            continue
        path = _file_ledger_resolve(rel, root, data_root)
        try:
            if not path.is_file():
                continue
            size = path.stat().st_size
        except OSError:
            continue
        if size <= 0 or size > 8_000_000:
            continue
        by_size.setdefault(size, []).append(rel)
    index = {"by_size": by_size, "hash_map": {}}
    _FILE_LEDGER_CACHES[cache_key] = (source_map, index)
    return index


def _file_ledger_find_duplicate_target(
    rel: str, source_map: dict[str, dict], root: Path, data_root: Path | None
) -> str | None:
    if not rel.startswith("data/") or not is_structured_data_path(rel):
        return None
    path = _file_ledger_resolve(rel, root, data_root)
    try:
        size = path.stat().st_size
    except OSError:
        return None
    if size <= 0 or size > 8_000_000:
        return None
    index = _file_ledger_hash_index(source_map, root, data_root)
    candidates = index["by_size"].get(size)
    if not candidates:
        return None
    hash_map = index["hash_map"]
    if size not in hash_map:
        mapping: dict[str, list[str]] = {}
        for source_rel in candidates:
            digest = _file_ledger_sha256(
                _file_ledger_resolve(source_rel, root, data_root)
            )
            if digest:
                mapping.setdefault(digest, []).append(source_rel)
        hash_map[size] = mapping
    digest = _file_ledger_sha256(path)
    if not digest:
        return None
    matches = [item for item in hash_map[size].get(digest, []) if item != rel]
    return sorted(matches)[0] if matches else None


def _file_ledger_empty_canze_csv(path: Path) -> bool:
    try:
        size = path.stat().st_size
    except OSError:
        return False
    if size <= 2:
        return True
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return False
    meaningful = [
        line.strip()
        for line in text.splitlines()
        if line.strip() and not line.lstrip().startswith("#")
    ]
    return not meaningful


def _file_ledger_count_structured_under(
    drel: str, root: Path, data_root: Path | None
) -> int:
    data_dir = Path(data_root) if data_root is not None else Path(root) / "data"
    cache_key = ("file_ledger_count", os.path.abspath(str(data_dir)), drel)
    cached = _FILE_LEDGER_CACHES.get(cache_key)
    if cached is not None:
        return cached[1]  # type: ignore[return-value]
    prefix = drel.rstrip("/") + "/"
    count = sum(
        1 for rel, _ in iter_structured_data_files(data_dir) if rel.startswith(prefix)
    )
    _FILE_LEDGER_CACHES[cache_key] = (data_dir, count)
    return count


def _file_ledger_read_json(path: Path):
    try:
        return json.loads(path.read_text(encoding="utf-8-sig"))
    except Exception:
        return None


def classify_file_ledger_path(
    rel: str,
    source_records=None,
    dir_source_records=None,
    *,
    root: Path | None = None,
    data_root: Path | None = None,
) -> dict | None:
    """Classify one structured file for ``file_ledger`` (pure/file-level).

    Returns ``None`` for unaccounted paths (caller must not insert a row).
    ``source_records`` / ``dir_source_records`` accept ``{path: records}``,
    ``{path: (kind, records)}`` or ``{path: {kind, records}}`` maps.  The
    optional ``root`` / ``data_root`` keywords allow offline temp fixtures.
    """
    root = Path(root) if root is not None else ROOT
    data_dir = Path(data_root) if data_root is not None else None
    rel = str(rel).replace("\\", "/")
    while rel.startswith("./"):
        rel = rel[2:]
    ext = structured_extension(rel)
    if ext not in STRUCTURED_EXTENSIONS:
        return None
    parts = rel.split("/")
    lowparts = [part.lower() for part in parts]
    basename = parts[-1]
    lowbase = basename.lower()
    source_map = _file_ledger_norm_registry(source_records)
    dir_map = _file_ledger_norm_registry(dir_source_records)
    path = _file_ledger_resolve(rel, root, data_dir)
    exists = path.exists()

    def out(status: str, rows: int = 0, ingestor: str | None = None, reason: str = "") -> dict:
        return {
            "status": status,
            "sqlite_rows": int(rows),
            "ingestor": ingestor,
            "reason": reason,
        }

    # e0) WP29 explicit raw-trace captures and non-diagnostic UI/hardware files
    if (
        "/documents/vehicle-logs/" in rel
        or "/captures/" in rel
        or "/canlogs/" in rel
        or "/candump" in lowbase
    ) and ext in ("csv", "json", "txt", "log"):
        return out(
            "RAW_TRACE",
            0,
            "raw_trace",
            "vehicle log/capture raw trace (measured data, not a static diagnostic table)",
        )
    if (
        rel.endswith("/dashboard_layout.json")
        or rel.endswith("/esp32-c6-mini-1-n4.json")
        or "/hardware/production/" in rel
        or rel.endswith("/fabrication-toolkit-options.json")
        or "/boards/" in rel and ext == "json"
        or "/archive_org_discovery.json" in rel
        or "/archive_org_title_hits.json" in rel
        or lowbase == "release-please-config.json"
    ):
        return out(
            "NON_DATA_CODE",
            0,
            "non_data_code",
            "UI/hardware BOM/board config or web-discovery metadata (non-diagnostic code/config)",
        )

    # e) OBDb hollow placeholder signalsets are never INGESTED even when a
    # directory source lumps the parent folder (0 commands/signals = no data).
    if (
        ext == "json"
        and lowbase == "default.json"
        and exists
        and any(seg in ("obdb", "signalsets") for seg in lowparts)
    ):
        data = _file_ledger_read_json(path)
        if isinstance(data, dict):
            commands = data.get("commands") if isinstance(data.get("commands"), list) else []
            signals = data.get("signals") if isinstance(data.get("signals"), list) else []
            if not commands and not signals:
                return out(
                    "QUARANTINED",
                    0,
                    "obdb",
                    "OBDb signalset placeholder with 0 commands/signals (hollow model metadata only)",
                )

    # a) exact file source registered by loaders/ingestors
    src = source_map.get(rel)
    if src is not None:
        if src["records"] > 0:
            return out(
                "INGESTED",
                src["records"],
                src["kind"],
                f'read by {src["kind"]} (file source, {src["records"]} SQLite rows)',
            )
        if ext == "lbl" or src["kind"] == "vag_lbl":
            return out(
                "QUARANTINED",
                0,
                src["kind"],
                f'registered VAG .lbl label source {src["kind"]} produced 0 SQLite rows '
                "(empty/unsupported label encoding)",
            )
        return out(
            "QUARANTINED",
            0,
            src["kind"],
            f'registered source {src["kind"]} produced 0 SQLite rows (empty/unsupported format)',
        )

    # a) directory source registered by loaders/ingestors
    dir_src = None
    for drel, dinfo in sorted(dir_map.items(), key=lambda kv: -len(kv[0])):
        if rel.startswith(drel.rstrip("/") + "/"):
            dir_src = (drel, dinfo)
            break
    if dir_src is not None:
        drel, dinfo = dir_src
        if dinfo["records"] > 0:
            count = _file_ledger_count_structured_under(drel, root, data_dir)
            rows = max(1, int(dinfo["records"]) // max(1, count))
            return out(
                "INGESTED",
                rows,
                dinfo["kind"],
                f'read by {dinfo["kind"]} via directory source {drel} '
                f'({dinfo["records"]} rows shared across {count} structured files)',
            )
        return out(
            "QUARANTINED",
            0,
            dinfo["kind"],
            f'registered directory source {drel} ({dinfo["kind"]}) produced 0 SQLite rows '
            "(empty/unsupported format)",
        )

    # b) known semantic duplicate rules
    lucas_merged = (
        "data/global/lucasveneno-dtc/data/processed/merged_total_v2.json"
    )
    if rel.startswith("data/global/lucasveneno-dtc/docs/api/dtc/") and ext == "json":
        return out(
            f"DUPLICATE_OF:{lucas_merged}",
            0,
            "lucasveneno_dtc",
            f"static per-code docs/api/dtc shard already merged into {lucas_merged}",
        )
    if (
        rel.startswith("data/global/lucasveneno-dtc/data/raw/batches/")
        and ext == "json"
        and lowbase != "manufacturers.json"
    ):
        return out(
            f"DUPLICATE_OF:{lucas_merged}",
            0,
            "lucasveneno_dtc",
            f"raw DTC input batch already merged into {lucas_merged} (archive reference)",
        )
    if rel.startswith("data/global/meatpi-wican-fw/vehicle_profiles/") and ext == "json":
        target = "data/global/meatpi-wican-fw/vehicle_profiles.json"
        return out(
            f"DUPLICATE_OF:{target}",
            0,
            "meatpi_wican_fw",
            f"individual vehicle_profiles JSON shard already combined into {target}",
        )
    if rel.startswith("data/bmw/bmw-f/cheats/") and ext == "xml":
        target = "data/bmw/bmw-unified-db/bmw.sqlite"
        return out(
            f"DUPLICATE_OF:{target}",
            0,
            "bmw_fdl_cheats",
            f"FDL cheat sheet XML already represented in attached bmw.sqlite fdl_code table ({target})",
        )
    if rel == "data/bmw/node-bmw-ref/ibus/fmt-bus-lib.csv":
        target = "data/bmw/node-bmw-ref/ibus/fmt-bus-lib-clean.csv"
        return out(
            f"DUPLICATE_OF:{target}",
            0,
            "bmw_ibus",
            f"uncleaned source CSV already normalized into ingested {target} "
            "(checksum/length columns stripped)",
        )
    if rel.startswith("data/stellantis/psa-ecu/pypsadiag/") and ext == "json":
        tail = rel[len("data/stellantis/psa-ecu/pypsadiag/") :]
        target = f"data/stellantis/pypsadiag/{tail}"
        target_path = _file_ledger_resolve(target, root, data_dir)
        if (
            target_path.is_file()
            and _file_ledger_sha256(path) == _file_ledger_sha256(target_path)
        ):
            return out(
                f"DUPLICATE_OF:{target}",
                0,
                "psa_ecu_copy",
                f"byte-identical copy (sha256 verified) of {target}",
            )
    if rel.startswith("data/global/automotive9-dtc-codes/") and ext == "json":
        target = f"data/automotive9/{basename}"
        target_path = _file_ledger_resolve(target, root, data_dir)
        if (
            target_path.is_file()
            and _file_ledger_sha256(path) == _file_ledger_sha256(target_path)
        ):
            return out(
                f"DUPLICATE_OF:{target}",
                0,
                "automotive9",
                f"byte-identical raw copy (sha256 verified) of {target}",
            )

    # b) generic verified byte-identical duplicate of an ingested file source
    dup = _file_ledger_find_duplicate_target(rel, source_map, root, data_dir)
    if dup and dup != rel:
        return out(
            f"DUPLICATE_OF:{dup}",
            0,
            "duplicate_copy",
            f"byte-identical duplicate (sha256 verified) of ingested source {dup}",
        )

    # e) malformed / empty / placeholder files
    size = 0
    if exists:
        try:
            size = path.stat().st_size
        except OSError:
            size = 0
    if size == 0 and ext != "sql":
        return out(
            "QUARANTINED",
            0,
            "file_audit",
            f"empty zero-byte {ext.upper()} file (no parseable data)",
        )
    if ext in ("json", "xml") and exists:
        if rel == "data/mitsubishi/refs/libmut/requestID.xml":
            return out(
                "QUARANTINED",
                0,
                "file_audit",
                "malformed XML: not well-formed (invalid token) in libmut requestID.xml",
            )
        if (
            ext == "json"
            and lowbase == "default.json"
            and any(seg == "obdb" for seg in lowparts)
        ):
            data = _file_ledger_read_json(path)
            if isinstance(data, dict):
                commands = (
                    data.get("commands") if isinstance(data.get("commands"), list) else []
                )
                signals = (
                    data.get("signals") if isinstance(data.get("signals"), list) else []
                )
                nested_commands = any(
                    isinstance(cmd, dict) and (cmd.get("signals") or cmd.get("commands"))
                    for cmd in commands
                )
                if not commands and not signals:
                    return out(
                        "QUARANTINED",
                        0,
                        "obdb",
                        "OBDb signalset placeholder with 0 commands/signals (hollow model metadata only)",
                    )
                if "/signalsets/v3/" not in rel:
                    if not nested_commands:
                        return out(
                            "QUARANTINED",
                            0,
                            "obdb",
                            "OBDb placeholder signalset with empty command entries (0 signals)",
                        )
                    return out(
                        "QUARANTINED",
                        0,
                        "obdb",
                        "OBDb legacy flat default.json signalset (not signalsets/v3 layout) "
                        "present but without a matching unified SQLite importer "
                        "(unclassified source requiring importer review)",
                    )
        if rel == "data/bmw/pids/parhipov_cars_bmw.json":
            data = _file_ledger_read_json(path)
            if isinstance(data, dict) and not data.get("commands") and not data.get("signals"):
                return out(
                    "QUARANTINED",
                    0,
                    "bmw_pids",
                    "BMW PID JSON has commands=[] and no signals "
                    "(vehicle metadata only, 0 PID rows)",
                )
        if rel in (
            "data/bmw/ms42_can_bus.json",
            "data/bmw/ms43_can_bus.json",
            "data/vag/goingelectric_obd2_pids.json",
        ):
            if size <= 4:
                return out(
                    "QUARANTINED",
                    0,
                    "stub_placeholder",
                    "placeholder JSON stub `{}` (no diagnostic content; "
                    "data lives in sibling TXT/wiki files)",
                )

    # c) raw CAN/vehicle logs and measurement time-series traces
    if (
        any(seg in ("canlogs", "can logs", "can_logs") for seg in lowparts[:-1])
        or (rel.startswith("data/vag/q8-flexray-dumps/") and ext == "csv")
        or (rel.startswith("data/ev/dalathegreat-ev-canlogs/") and ext == "csv")
        or (rel.startswith("data/bmw/bmw-e65-canbus/") and ext == "csv")
        or (
            rel.startswith("data/vag/wp18_deep_hunt/tumftm-ev-uds-dataset/data/json/")
            and ext == "json"
        )
        or (rel.startswith("data/nissan/howroyd-elevate/") and ext in ("csv", "tsv"))
        or (
            rel.startswith(
                "data/ford/wp19_deep_hunt/openRS_/web/src/lib/__fixtures__/"
            )
            and ext == "csv"
        )
        or (rel.startswith("data/vag/vw-flash/logs/") and ext == "csv")
        or (
            rel.startswith("data/rising/wp23_deep_hunt/byd-h-sma-can/CAN logs/")
            and ext == "csv"
        )
        or (
            rel.startswith(
                "data/vag/wp23_deep_hunt/pashokitsme-vagcan/research/captures/"
            )
            and ext == "csv"
        )
        or (
            rel.startswith(
                "data/vag/wp23_deep_hunt/pashokitsme-vagcan/tests/e2e/demo/"
            )
            and ext == "csv"
        )
        or (
            rel.startswith(
                "data/stellantis/wp23_deep_hunt/ferrarijonas__doblo-obd/analise/capturas/"
            )
            and ext == "json"
        )
        or rel
        in (
            "data/staged/seedkey_and_routines/beemuu/beeemuu_log_n54_demo.csv",
            "data/staged/seedkey_and_routines/beemuu/community/fixtures/can-broadcast-sample.csv",
            "data/toyota/yaris-xp90-repair/diag/examples/sample_drive.csv",
            "data/mercedes/7226ctrl/dataviz/backend/ajo.csv",
            "data/global/provrb-obdium/backend/data/requests.json",
            "data/global/provrb-obdium/backend/dtc_log.json",
        )
        or (
            rel.startswith(
                "data/test_tools/uds_emulators/EcuBus-Pro/resources/examples/os_trace/"
            )
            and ext == "csv"
        )
    ):
        return out(
            "RAW_TRACE",
            0,
            "raw_trace",
            "raw CAN/vehicle log or measurement time-series trace (not a diagnostic catalog)",
        )

    # d) NON_DATA_CODE rules (explicit non-diagnostic code/config/UI/i18n/
    # schema/manifests/test fixtures)
    def non_data(reason: str) -> dict:
        return out("NON_DATA_CODE", 0, "non_data", reason)

    if ext == "sql":
        return non_data("SQL schema/migration/export script (non-diagnostic code)")
    if rel == "data/vag/mqb-steering-controller/Installation Pins.xlsx":
        return non_data(
            "hardware installation pinout spreadsheet (non-diagnostic external tool metadata)"
        )
    if rel.startswith("data/toyota/gon7187-techstream/"):
        return non_data(
            "external techstream tool operation/example/graph metadata JSON (non-diagnostic)"
        )
    if rel.startswith("data/ev/byd-dolphin-hacking/"):
        if ext == "json" and (
            "/apk-analysis/" in rel or ("/apks/" in rel and "/assets/" in rel)
        ):
            return non_data(
                "Android APK extracted resource/config JSON "
                "(reverse-engineering metadata, non-diagnostic)"
            )
        if ext == "xml" and "/audio-config/" in rel:
            return non_data(
                "Android audio policy/config XML extracted from APK (non-diagnostic)"
            )
        if ext == "json" and (
            "/data/chromium_flags" in rel or "/tools/browser-exploit/" in rel
        ):
            return non_data(
                "external-tool browser recon/audit metadata JSON (non-diagnostic)"
            )
    if rel.startswith("data/test_tools/") and not any(
        seg in _FILE_LEDGER_NON_DATA_DIRS for seg in lowparts[:-1]
    ):
        if "last_cross_test_report.json" in lowbase:
            return non_data("test harness report metadata JSON (non-diagnostic)")
        if (
            any(
                seg in ("__fixtures__", "fixtures", "tests", "test", "scenarios")
                for seg in lowparts[:-1]
            )
            or "conformance/corpus" in rel
            or "/examples/" in rel
        ):
            return non_data(
                "external test-tool test fixture/example/corpus file (non-diagnostic)"
            )
        return non_data(
            "external test-tool source/config/metadata file "
            "(test harness only, not diagnostic dataset)"
        )
    if (
        lowbase in _FILE_LEDGER_NON_DATA_BASENAMES
        or re.match(r"^tsconfig.*\.json$", lowbase)
        or re.match(r"^deno\..*$", lowbase)
        or lowbase.endswith(".resx")
    ):
        return non_data(
            f"project/package/build config or manifest file {basename} (non-diagnostic)"
        )
    if (
        lowbase.endswith(".schema.json")
        or lowbase == "schema.json"
        or lowbase.endswith("-schema.json")
    ):
        return non_data("JSON Schema definition (non-diagnostic schema)")
    if "_schema" in lowparts or "schemas" in lowparts:
        return non_data(
            "JSON Schema/schema definition directory (non-diagnostic schema)"
        )
    if any(seg in _FILE_LEDGER_NON_DATA_DIRS for seg in lowparts[:-1]):
        seg = next(s for s in lowparts[:-1] if s in _FILE_LEDGER_NON_DATA_DIRS)
        if seg in (".venv", "site-packages", "node_modules"):
            return non_data(
                f"third-party venv/site-packages/node_modules metadata inside {seg} "
                "(non-diagnostic code/config)"
            )
        if seg == ".cache":
            return non_data(
                "external tool cache/embedded metadata JSON (non-diagnostic)"
            )
        if seg == ".settings":
            return non_data("IDE project settings XML (non-diagnostic config)")
        return non_data(
            f"IDE/editor/tooling metadata directory {seg} (non-diagnostic config)"
        )
    if ext == "json" and "capabilities" in lowparts[:-1]:
        return non_data("app/Tauri capability config JSON (non-diagnostic config)")
    if ext in ("json", "xml"):
        if lowbase == "androidmanifest.xml":
            return non_data("Android manifest XML (UI app metadata, non-diagnostic)")
        if lowbase == "dtc_codes.json" and "/pyobd/" in rel:
            return out(
                "QUARANTINED",
                0,
                "pyobd",
                "bundled mobile-app DTC dictionary JSON present but unclassified into "
                "unified SQLite importer (unclassified source requiring importer review)",
            )
        if any(
            seg == "xcassets" or seg.endswith(".xcassets") for seg in lowparts
        ) or any(seg in ("res", "resources") for seg in lowparts[:-1]):
            return non_data(
                "Android/Xcode UI resource metadata file (non-diagnostic UI config)"
            )
        if any(
            seg.startswith("values")
            or seg.startswith("drawable")
            or seg.startswith("mipmap")
            or seg.startswith("layout")
            for seg in lowparts
        ):
            return non_data("Android UI resource file (non-diagnostic UI config)")
        if (
            any(seg in ("nbproject",) for seg in lowparts)
            or lowbase
            in (
                "log4net_config.xml",
                "spp_uart_vmprops.xml",
                "detekt-baseline.xml",
            )
            or lowbase.endswith("localization.xml")
        ):
            return non_data(
                "IDE/build/logging/localization config XML (non-diagnostic code/config)"
            )
        if lowbase in ("sitemap.xml", "turbo-feed.xml", "feed.xml", "rss.xml", "atom.xml"):
            return non_data(
                "website feed/sitemap XML (documentation/site metadata)"
            )
        if "/androidnetbindings/" in rel.lower() and ext == "xml":
            return non_data(
                "Xamarin Android binding transform XML (build metadata)"
            )
    if (
        ext == "xml"
        and rel.startswith("data/bmw/ediabaslib/")
        and ("/test/" in rel.lower() or lowbase == "license.xml")
    ):
        return non_data("external library license/test fixture XML (non-diagnostic)")
    if ext == "xml" and lowbase in ("cdf_vw.xml", "mdf_vw.xml"):
        return non_data(
            "VW PDU API XML configuration document (non-diagnostic config)"
        )
    if ext == "xml" and ("metainfo.xml" in lowbase or "/packaging/" in rel):
        return non_data("packaging/AppStream metadata XML (non-diagnostic)")
    if ext == "json":
        if any(seg in ("__fixtures__", "fixtures") for seg in lowparts[:-1]):
            return non_data("test fixture JSON (non-diagnostic test fixture)")
        if any(seg in ("tests", "test") for seg in lowparts[:-1]):
            return non_data("test JSON fixture/vector (non-diagnostic test fixture)")
        if any(seg in _FILE_LEDGER_DOC_DIRS for seg in lowparts[:-1]):
            return non_data(
                "documentation/site/wiki JSON (non-diagnostic docs metadata)"
            )
        if any(seg in _FILE_LEDGER_I18N_DIRS for seg in lowparts[:-1]):
            return non_data(
                "UI i18n/translation bundle outside registered ingested translation trees "
                "(non-diagnostic text)"
            )
        if any(seg in ("examples", "example") for seg in lowparts[:-1]) and ext in (
            "json",
            "xml",
            "pdx",
            "odx",
        ):
            return non_data("example config/fixture JSON (non-diagnostic)")
        if lowbase in _FILE_LEDGER_CONFIG_BASENAMES or ".example." in lowbase:
            return non_data(
                f"tool/project config or example JSON {lowbase} (non-diagnostic code/config)"
            )
        if (
            lowbase in _FILE_LEDGER_MANIFEST_BASENAMES
            or lowbase.startswith("build_manifest")
            or lowbase.startswith("output-metadata")
            or lowbase.endswith("-manifest.json")
        ):
            return non_data(
                f"build/release/source manifest JSON {lowbase} (non-diagnostic metadata)"
            )
    if any(seg in ("examples", "example") for seg in lowparts[:-1]) and ext in (
        "pdx",
        "odx",
    ):
        return non_data(f"example ODX fixture {ext.upper()} (non-diagnostic)")
    if ext in ("csv", "tsv", "xml", "pdx", "odx") and any(
        seg in ("__fixtures__", "fixtures", "tests", "test")
        for seg in lowparts[:-1]
    ):
        return non_data(
            f"test fixture {ext.upper()} (non-diagnostic test fixture)"
        )
    if ext == "xml" and any(
        seg in _FILE_LEDGER_DOC_DIRS for seg in lowparts[:-1]
    ):
        return non_data(
            "documentation/site/wiki XML (non-diagnostic docs metadata)"
        )

    # explicit NON_DATA_CODE project/tool/config files
    if rel == "data/ddt4all/.oem-index.cache.json":
        return non_data("generated OEM index cache JSON (non-diagnostic tool metadata)")
    if rel.startswith("data/bmw/bimmer-json/assets/example/"):
        return non_data(
            "application example/reduced output asset JSON (non-diagnostic)"
        )
    if rel.startswith("data/ford/wp18_deep_hunt/synemu3/"):
        return non_data(
            "external emulator firmware/OID map metadata JSON (non-diagnostic)"
        )
    if rel.startswith("data/ev/battery-emulator/") and ext == "csv":
        return non_data(
            "external firmware SPIFFS/partition layout CSV (non-diagnostic config)"
        )
    if rel.startswith("data/mercedes/mblink/data/mercedes/public-github-sources.json"):
        return non_data("source catalog metadata JSON (non-diagnostic)")
    if rel.startswith("data/nissan/wp19_deep_hunt/PiConsult/dependencies/config/"):
        return non_data("external tool config JSON (non-diagnostic)")
    if rel == "data/renault/canze-plus/NEWS.json":
        return non_data("app news/changelog JSON (non-diagnostic)")
    if rel.startswith("data/vag/ross-tech/") and lowbase.endswith("_index.json"):
        return non_data(
            "Ross-Tech wiki scrape index metadata JSON (non-diagnostic)"
        )
    if rel == "data/global/lucasveneno-dtc/data/raw/batches/manufacturers.json":
        return non_data(
            "DTC pipeline manufacturer alias lookup JSON (non-diagnostic build metadata)"
        )
    if rel.startswith("data/global/meatpi-wican-fw/.vehicle_profiles/"):
        return non_data(
            "WiCAN profile tooling params/schema config (non-diagnostic)"
        )
    if (
        (lowbase.startswith("partition") and ext == "csv")
        or lowbase in ("ptable.csv", "wican_partitions_table.csv")
    ):
        return non_data(
            "firmware partition table CSV (non-diagnostic firmware build config)"
        )
    if (
        ext == "json"
        and rel.startswith("data/global/provrb-obdium/backend/capabilities/")
    ):
        return non_data("app/Tauri capability config JSON (non-diagnostic config)")
    if rel.startswith("data/global/erdesigns-delphi-obd/"):
        if rel.startswith("data/global/erdesigns-delphi-obd/assets/designtime/"):
            return non_data("design-time UI resource metadata JSON (non-diagnostic)")
        if rel.startswith("data/global/erdesigns-delphi-obd/tools/baselines/"):
            return non_data(
                "tool performance benchmark baseline JSON (non-diagnostic metadata)"
            )
        if rel in (
            "data/global/erdesigns-delphi-obd/catalogs/adapter-capabilities.json",
            "data/global/erdesigns-delphi-obd/catalogs/adapter/init-sequences.json",
        ):
            return non_data(
                "adapter capability/init config metadata JSON (non-diagnostic tool config)"
            )
        if rel == "data/global/erdesigns-delphi-obd/catalogs/test-schema-v2.json":
            return non_data(
                "catalog schema v2 test fixture JSON (non-diagnostic test fixture)"
            )
    if rel == "data/global/css-vehicle-can-dbc-files/dist/index.json":
        return non_data(
            "generated dist catalog index JSON (build artifact metadata)"
        )
    if rel.startswith("data/global/sensei-caruspex/"):
        if rel.startswith("data/global/sensei-caruspex/app/bench/"):
            return non_data("UI benchmark/model asset JSON (non-diagnostic)")
        if rel.startswith("data/global/sensei-caruspex/app/src/api/mock/"):
            return non_data("UI mock/sample data JSON (non-diagnostic)")
        if rel == "data/global/sensei-caruspex/tools/readme_blocks.json":
            return non_data(
                "README generator metadata JSON (non-diagnostic docs metadata)"
            )
    if rel.startswith("data/staged/seedkey_and_routines/beemuu/"):
        if "/community/forum/index.json" in rel:
            return non_data(
                "community forum seed/index metadata JSON (non-diagnostic)"
            )
        if "/community/oracle/" in rel:
            return non_data(
                "beemuu community demo/oracle fixture JSON (non-diagnostic sample data)"
            )
        if "/src/plugins/" in rel:
            return non_data(
                "app plugin catalog/registry JSON (non-diagnostic config)"
            )
        if "/templates/" in rel:
            return non_data("contribution template JSON (non-diagnostic template)")
    if rel.startswith("data/stellantis/esco-ev-obd-scanner/"):
        if (
            rel
            == "data/stellantis/esco-ev-obd-scanner/EscoEvObdScanner.App/ble-adapters.json"
        ):
            return non_data("app BLE adapter config JSON (non-diagnostic config)")
        if rel == "data/stellantis/esco-ev-obd-scanner/global.json":
            return non_data("test runner config JSON (non-diagnostic config)")
    if rel == "data/global/pyobd/pyobd_app/resources/trusted_pack_keys.json":
        return non_data("signing trust-store key config JSON (non-diagnostic config)")

    # e) QUARANTINED valid-but-unwired structured datasets
    def quarantine(ingestor: str, reason: str, rows: int = 0) -> dict:
        return out("QUARANTINED", rows, ingestor, reason)

    if (
        "/zoeweb/assets/" in rel
        or "/canze/" in rel
        or rel.startswith("data/renault/canze-plus/app/src/main/assets/")
    ) and ext == "csv":
        if _file_ledger_empty_canze_csv(path):
            return quarantine(
                "canze_empty",
                "empty/header-only CanZE CSV (0 DTC/field rows)",
            )
    if rel.startswith("data/renault/canze-plus/app/src/main/assets/"):
        return quarantine(
            "canze_plus",
            "CanZE+ Spring asset CSV present but without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    if (
        any(seg in ("ecus", "shapes", "vehicles") for seg in lowparts[:-1])
        and "/caruspex/" in rel
        and ext == "csv"
    ):
        return quarantine(
            "caruspex",
            "Caruspex vehicle/ECU topology CSV present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel in (
        "data/vag/caruspex/vag.csv",
        "data/vag/caruspex/porsche.csv",
        "data/renault/caruspex/renault.csv",
        "data/ev/caruspex/nissan-ecus.csv",
        "data/ev/caruspex/renault-ecus.csv",
    ):
        return quarantine(
            "caruspex",
            "Caruspex vehicle/ECU topology CSV present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/ev/ovms-vehicles/"):
        return quarantine(
            "ovms",
            "OVMS vehicle component JSON definitions present without a matching unified "
            "SQLite importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/renault/wp19_deep_hunt/Renault_Studio/"):
        return quarantine(
            "renault_studio",
            "Renault Studio app/ECU capability JSON present without a matching unified "
            "SQLite importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/global/sensei-caruspex/data/"):
        return quarantine(
            "sensei_caruspex",
            "sensei-caruspex data CSV/JSON present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/global/sensei-caruspex/tools/dtc/"):
        return quarantine(
            "sensei_caruspex",
            "sensei-caruspex DTC support CSV present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/global/erdesigns-delphi-obd/catalogs/"):
        return quarantine(
            "delphi_catalog",
            "Delphi catalog JSON present but without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    if rel.startswith("data/global/subaru-dit-defs/extras/can/"):
        return quarantine(
            "subaru_dit",
            "Subaru DIT CAN definition JSON/CSV present without a matching unified "
            "SQLite importer (unclassified source requiring importer review)",
        )
    if rel in (
        "data/global/mytrile-obd-dtc/obd-trouble-codes.json",
        "data/global/mytrile-obd-dtc/obd-trouble-codes.sqlite",
    ):
        return quarantine(
            "mytrile",
            "MyTriLe OBD DTC JSON/SQLite dataset present without a matching unified "
            "SQLite importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/global/lucasveneno-dtc/data/raw/j1939_master.json"):
        return quarantine(
            "lucasveneno_dtc",
            "raw J1939 master dictionary JSON present without a matching unified "
            "SQLite importer (unclassified source requiring importer review)",
        )
    if rel == "data/global/css-vehicle-can-dbc-files/dist/obd2-pids.json":
        return quarantine(
            "css_dbc",
            "OBD2 PID description catalog JSON present without a matching unified "
            "SQLite importer (unclassified source requiring importer review)",
        )
    if rel == "data/bmw/wp19_bmw_esys_cheat_sheet/Kadir Ravshanov BMW cheat sheet.xml":
        return quarantine(
            "bmw_esys",
            "BMW E-Sys FDL cheat sheet XML present without a matching unified SQLite "
            "importer (aggregated CSV ingested separately; unclassified source requiring importer review)",
        )
    if rel == "data/ev/iternio-ev-obd-pids/obdble_cars.json":
        return quarantine(
            "iternio",
            "vehicle-to-PID-pack index JSON present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel == "data/ev/nexon/data/corrections.json":
        return quarantine(
            "nexon",
            "Nexon EV PID correction overlay JSON present without a matching unified "
            "SQLite importer (unclassified source requiring importer review)",
        )
    if rel == "data/ford/wp19_deep_hunt/openRS_/android/docs/forscan-available-pids.csv":
        return quarantine(
            "openrs",
            "openRS FORScan PID table CSV present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel == "data/gm/wp19_deep_hunt/maxpfeif-GMLAN/decodeData.csv":
        return quarantine(
            "gm_gmlan",
            "GMLAN decode table CSV present but without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    if rel.startswith("data/honda/wp18_deep_hunt/wican-profiles/"):
        return quarantine(
            "wican",
            "WiCAN vehicle profile JSON present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/mitsubishi/refs/obd-profile-logger/"):
        return quarantine(
            "obd_profile",
            "OBD profile logger JSON present but without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    if rel.startswith("data/rising/refs/jaecoo-j5-wican/"):
        return quarantine(
            "wican",
            "WiCAN vehicle profile JSON present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel == "data/stellantis/alfa-giulia-stelvio-pids/dashboardv2.json":
        return quarantine(
            "pypsadiag",
            "Alfa dashboard layout JSON present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/stellantis/fiat_tr/blackflag-ecu/data/"):
        return quarantine(
            "fiat_tr",
            "BlackFlag vehicle list JSON present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/stellantis/fiat_tr/wp18_deep_hunt/"):
        return quarantine(
            "fiat_tr",
            "EDC16 ECU map definition JSON present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/stellantis/psa-re-parsed/"):
        return quarantine(
            "psa_re",
            "derived PSA-RE summary/DTC JSON present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/stellantis/pypsadiag/"):
        return quarantine(
            "pypsadiag",
            "PyPSADiag bench/simulation/metadata CSV/JSON present but unclassified into "
            "unified SQLite importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/staged/manuals_pipeline/"):
        return quarantine(
            "manuals_pipeline",
            "manual discovery/parsed JSON present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if rel.startswith("data/staged/troublecodes_net/"):
        return quarantine(
            "troublecodes",
            "troublecodes.net dataset present but without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    if rel == "data/vag/pyvcds/blocks.json":
        return quarantine(
            "pyvcds",
            "VAG control-module block name map present without a matching unified "
            "SQLite importer (unclassified source requiring importer review)",
        )
    if any(seg in ("dtc", "pids") for seg in lowparts[:-1]) and ext in (
        "json",
        "csv",
        "tsv",
    ):
        return quarantine(
            "dataset_pending_review",
            "diagnostic DTC/PID dataset present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if ext in ("dbc", "odx", "lbl", "xpl", "cbf", "pdx", "xlsx"):
        return quarantine(
            "structured_data",
            f"valid .{ext} diagnostic dataset present without a matching unified SQLite "
            "importer (unclassified source requiring importer review)",
        )
    if ext == "sqlite":
        return quarantine(
            "sqlite_data",
            "SQLite database present but without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    if re.search(r"/wp\d+_deep_hunt/", rel):
        return quarantine(
            "deep_hunt_pending_review",
            "structured dataset present but without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    if re.search(r"/wp\d+_(?:remaining_gaps|v\d+_[^/]+)/", rel):
        return quarantine(
            "wp_hunt_pending_review",
            "structured dataset present but without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    if (
        rel.startswith("data/staged/wp28_write_routines/")
        or rel.startswith("data/stellantis/wp28_proxi_hunt/")
        or rel.startswith("data/vag/wp28_sfd_ref/")
        or rel.startswith("data/vag/wp28_odx_hunt/")
    ):
        return quarantine(
            "wp28_hunt_pending_review",
            "WP28 hunt research data present but without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    if "/wp29_" in rel or rel.startswith("data/staged/wp29_"):
        return quarantine(
            "wp29_hunt_pending_review",
            "WP29 hunt research data present but without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    # WP34 research package explicit accounting. The ingested WP34 structured
    # files are matched earlier by exact file sources; these rules cover
    # reference/audit metadata plus the deliberately unlicensed Smart69 DTC
    # lists that must NOT be bulk-imported into SQLite.
    if rel in (
        "data/staged/wp34_fiat_proxi/extracted/local_psa_re_proxi_config_maps.json",
        "data/staged/wp34_fiat_proxi/extracted/web_proxi_findings_wp34.json",
    ):
        return quarantine(
            "wp34_fiat_proxi_components",
            "component WP34 Fiat PROXI extract consolidated into ingested "
            "data/staged/wp34_fiat_proxi/extracted/wp34_proxi_deduped.json "
            "(552 local PSA-RE + 50 web = 602 rows); retained as extraction evidence only",
        )
    if rel in (
        "data/staged/wp34_vag/extracted/05_smart69_skoda_dtcs.json",
        "data/staged/wp34_vag/extracted/06_smart69_seat_dtcs.json",
    ):
        return quarantine(
            "wp34_smart69_license",
            "Smart69 Seat/Skoda DTC lists are all rights reserved (© Smart69 2007-2026) "
            "with no open license; retained as local gitignored research reference only "
            "and intentionally NOT bulk-imported into SQLite (1,267 Skoda + 578 Seat codes)",
        )
    if rel == "data/staged/wp34_vag/raw/autodiag2_ad_database.sqlite":
        return quarantine(
            "wp34_autodiag2_reference",
            "audited ODbL/GPL Autodiag2 SQLite DB contains 0 Seat/Skoda-linked DTC rows "
            "(635 Seat text matches are power-seat component codes); local reference only, not imported",
        )
    if rel == "data/staged/wp34_vag/repos/typhoniks-can-bus-fault-codes/data/fault-codes.csv":
        return out(
            "DUPLICATE_OF:data/staged/wp34_vag/repos/typhoniks-can-bus-fault-codes/data/fault-codes.json",
            0,
            "wp34_vag_typhoniks",
            "CSV mirror of the same 56 CAN/U codes ingested from fault-codes.json",
        )
    if rel in (
        "data/staged/wp34_fiat_proxi/extracted/wp34_sources_and_dead_ends.json",
        "data/staged/wp34_fiat_proxi/extracted/wp34_manifest.json",
        "data/staged/wp34_opel/extracted/baseline_counts.json",
        "data/staged/wp34_opel/extracted/dead_ends.json",
        "data/staged/wp34_vag/extracted/00_staged_manifest_and_hashes.json",
        "data/staged/wp34_vag/extracted/01_sqlite_baseline_audit.json",
        "data/staged/wp34_vag/extracted/07_other_dtc_sources_audit.json",
        "data/staged/wp34_vag/extracted/08_new_urls_and_dead_ends.json",
        "data/staged/wp34_hkmc_coding/extracted/gds4all_target_model_mapping.json",
        "data/staged/wp34_hkmc_coding/extracted/local_sqlite_hkmc_coverage.json",
        "data/staged/wp34_hkmc_coding/extracted/gds4all_category_summary.json",
        "data/staged/wp34_hkmc_coding/extracted/hkmc_web_findings_and_dead_ends.json",
    ):
        return out(
            "NON_DATA_CODE",
            0,
            "wp34_research_metadata",
            "WP34 research audit/manifest/dead-end/coverage metadata JSON "
            "(URLs synced to web_url_ledger; no standalone diagnostic rows; "
            "underlying diagnostic data is ingested from dedicated WP34 extract files)",
        )
    # WP35 research package explicit accounting. Ingested WP35 extract JSONs
    # are matched earlier by exact file sources; the rules below cover audit/
    # manifest/dead-end metadata plus downloaded/raw/reference staging trees.
    wp35_metadata = {
        "data/staged/wp35_euro_core/extracted/00_manifest.json":
            "WP35 Euro core manifest metadata (files/hashes/sources; diagnostic rows ingested from dedicated extracts)",
        "data/staged/wp35_euro_core/extracted/01_uncovered_363_classified.json":
            "WP35 363-uncovered audit classification ledger (146 genuine commands ingested from 02_*; 140 false positives + 1 synthetic + 2 ambiguous deliberately kept out of diagnostic tables)",
        "data/staged/wp35_euro_core/extracted/03_uncovered_false_positives_and_ambiguous.json":
            "WP35 false-positive/synthetic/ambiguous audit evidence deliberately NOT imported into diagnostic tables (140 FP kept out of DB)",
        "data/staged/wp35_euro_core/extracted/08_url_ledger_and_dead_ends.json":
            "WP35 URL checks/dead-end metadata (URLs synced to web_url_ledger; no diagnostic rows)",
        "data/staged/wp35_hkmc_cn/extracted/baseline_sqlite_counts.json":
            "WP35 HKMC/CN read-only SQLite baseline audit metadata (no diagnostic rows)",
        "data/staged/wp35_hkmc_cn/extracted/extraction_summary.json":
            "WP35 HKMC/CN extraction summary metadata (diagnostic rows ingested from dedicated extracts)",
        "data/staged/wp35_hkmc_cn/extracted/mg_byd_source_notes_and_dead_ends.json":
            "WP35 MG/BYD source notes and dead ends metadata (findings ingested from dedicated extracts)",
        "data/staged/wp35_hkmc_cn/extracted/web_findings_and_dead_ends.json":
            "WP35 HKMC/CN web findings and dead-end metadata (URLs synced to web_url_ledger; findings ingested from extracts)",
        "data/staged/wp35_hkmc_cn/manifest.json":
            "WP35 HKMC/CN staging manifest (downloads/repos/extracted hashes; no standalone diagnostic rows)",
        "data/staged/wp35_jp_lcv/extracted/baseline_counts.json":
            "WP35 JP/Volvo/LCV read-only SQLite baseline audit metadata (no diagnostic rows)",
        "data/staged/wp35_jp_lcv/extracted/dead_ends.json":
            "WP35 JP/Volvo/LCV dead-end/policy metadata (URLs synced to web_url_ledger; no diagnostic rows)",
        "data/staged/wp35_jp_lcv/extracted/manifest.json":
            "WP35 JP/Volvo/LCV staging manifest (hashes/sources; diagnostic rows ingested from dedicated extracts)",
        "data/staged/wp35_jp_lcv/raw/iveco/wican_issue_1131.json":
            "WP35 Iveco WiCAN issue raw API capture archived under gitignored staging; extracted topology/DIDs ingested from iveco_findings.json",
        "data/staged/wp35_jp_lcv/raw/iveco/wican_issue_1131_comments.json":
            "WP35 Iveco WiCAN issue comments raw API capture archived under gitignored staging; reference only",
    }
    if rel in wp35_metadata:
        return out(
            "NON_DATA_CODE",
            0,
            "wp35_research_metadata",
            wp35_metadata[rel],
        )
    if rel.startswith("data/staged/wp35_"):
        if "/downloads/" in rel:
            return out(
                "NON_DATA_CODE",
                0,
                "wp35_staging_reference",
                "WP35 downloaded external tool/source reference under gitignored staging "
                "(e.g. SimosTools GPL repo/assets); extracted diagnostic facts are ingested "
                "from dedicated extracted JSONs; reference material not imported byte-for-byte",
            )
        if "/repos/" in rel:
            return out(
                "NON_DATA_CODE",
                0,
                "wp35_staging_reference",
                "WP35 cloned external reference/tool repository file under gitignored staging; "
                "extracted diagnostic rows are ingested from dedicated extracted JSONs; "
                "repo tracked as tool/reference in url_ledger_tool_refs",
            )
        if "/raw/" in rel:
            return out(
                "NON_DATA_CODE",
                0,
                "wp35_staging_reference",
                "WP35 raw fetched source/document/capture archived under gitignored staging; "
                "extracted diagnostic rows are ingested from dedicated extracted JSONs",
            )
        if "/extracted/" in rel:
            return out(
                "NON_DATA_CODE",
                0,
                "wp35_research_metadata",
                "WP35 extracted audit/metadata JSON retained for provenance; no standalone "
                "diagnostic rows (underlying rows are ingested from dedicated WP35 extracts)",
            )
        return out(
            "NON_DATA_CODE",
            0,
            "wp35_staging_reference",
            "WP35 staging reference/archive file under gitignored staging; not a runtime diagnostic table",
        )
    if rel.startswith("data/staged/"):
        return quarantine(
            "staged_pending_review",
            "staged research data present without a matching unified SQLite importer "
            "(unclassified source requiring importer review)",
        )
    return None


def file_ledger_row_for_path(
    rel: str,
    source_records=None,
    dir_source_records=None,
    *,
    root: Path | None = None,
    data_root: Path | None = None,
    synced_at: str | None = None,
) -> dict | None:
    """Return a complete file_ledger row dict for ``rel`` (or None)."""
    root = Path(root) if root is not None else ROOT
    data_dir = Path(data_root) if data_root is not None else None
    rel = str(rel).replace("\\", "/")
    while rel.startswith("./"):
        rel = rel[2:]
    if not rel.startswith("data/"):
        candidate = _file_ledger_resolve(rel, root, data_dir)
        if candidate.exists():
            rel = "data/" + rel
    classified = classify_file_ledger_path(
        rel, source_records, dir_source_records, root=root, data_root=data_dir
    )
    if classified is None:
        return None
    full = _file_ledger_resolve(rel, root, data_dir)
    try:
        size_bytes = full.lstat().st_size
    except OSError:
        size_bytes = 0
    return {
        "rel_path": rel,
        "dataset": dataset_of_path(rel) or "(root)",
        "ext": structured_extension(rel),
        "size_bytes": int(size_bytes),
        "status": classified["status"],
        "sqlite_rows": int(classified["sqlite_rows"]),
        "ingestor": classified["ingestor"],
        "reason": classified["reason"],
        "synced_at": synced_at
        or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }


def write_file_ledger(con: sqlite3.Connection, reg: SourceRegistry) -> int:
    """Populate file_ledger for every structured file under data/."""
    synced_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    source_map: dict[str, dict] = {}
    dir_map: dict[str, dict] = {}
    for rel, doc in reg.docs.items():
        if not str(rel).startswith("data/"):
            continue
        path = ROOT / rel
        info = {"kind": doc.get("kind") or "source", "records": int(doc.get("records") or 0)}
        if path.is_dir():
            dir_map[rel] = info
        elif path.is_file():
            source_map[rel] = info
    rows: list[tuple] = []
    unaccounted: list[str] = []
    bucket_counts: dict[str, int] = {}
    for rel, full_path in iter_structured_data_files(DATA):
        classified = classify_file_ledger_path(
            rel, source_map, dir_map, root=ROOT, data_root=DATA
        )
        if classified is None:
            unaccounted.append(rel)
            continue
        try:
            size_bytes = full_path.lstat().st_size
        except OSError:
            size_bytes = 0
        status = classified["status"]
        bucket = "DUPLICATE_OF" if status.startswith("DUPLICATE_OF:") else status
        bucket_counts[bucket] = bucket_counts.get(bucket, 0) + 1
        rows.append(
            (
                rel,
                dataset_of_path(rel) or "(root)",
                structured_extension(rel),
                int(size_bytes),
                status,
                int(classified["sqlite_rows"]),
                classified["ingestor"],
                classified["reason"],
                synced_at,
            )
        )
    con.executemany(
        """INSERT INTO file_ledger
           (rel_path, dataset, ext, size_bytes, status, sqlite_rows, ingestor, reason, synced_at)
           VALUES (?,?,?,?,?,?,?,?,?)""",
        rows,
    )
    log(
        "  file_ledger "
        + " ".join(f"{k}={v}" for k, v in sorted(bucket_counts.items()))
        + f" total={len(rows)} unaccounted={len(unaccounted)}"
    )
    if unaccounted:
        log(
            f"  file_ledger unaccounted structured files: {len(unaccounted)} "
            "(first 20):"
        )
        for rel in unaccounted[:20]:
            log(f"    {rel}")
    return len(rows)


# ---------------------------------------------------------------------------
# Loaders: dtcs
# ---------------------------------------------------------------------------
def unquote_scalar(v: str) -> str:
    v = v.strip()
    if len(v) >= 2 and v[0] == v[-1] and v[0] in "\"'":
        inner = v[1:-1]
        if v[0] == '"':
            try:
                return json.loads(v)
            except Exception:
                return inner
        return inner.replace("''", "'")
    return v


def parse_flow_list(v: str) -> list[str]:
    v = v.strip()
    if v.startswith("[") and v.endswith("]"):
        v = v[1:-1]
    out = []
    for part in v.split(","):
        p = part.strip()
        if p:
            out.append(unquote_scalar(p))
    return out


def parse_obdex_yaml(path: Path) -> list[dict]:
    entries = []
    cur = None
    section = None
    for raw in read_text(path).splitlines():
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        indent = len(raw) - len(raw.lstrip())
        s = raw.strip()
        if indent == 0 and s.startswith("- code:"):
            if cur is not None:
                entries.append(cur)
            cur = {
                "code": canonical_code(s.split(":", 1)[1]),
                "title": "",
                "description": "",
                "title_tr": "",
                "description_tr": "",
                "category": "",
                "related_codes": [],
            }
            section = None
            continue
        if cur is None:
            continue
        if indent == 2:
            key, _, val = s.partition(":")
            key = key.strip()
            val = val.strip()
            if key == "category":
                cur["category"] = unquote_scalar(val)
                section = None
            elif key == "title":
                section = "title"
            elif key == "description":
                section = "description"
            elif key == "related_codes":
                section = "related"
                if val.startswith("["):
                    cur["related_codes"] = [canonical_code(x) for x in parse_flow_list(val) if x]
            else:
                section = None
        elif indent == 4:
            key, _, val = s.partition(":")
            key = key.strip()
            val = val.strip()
            if section == "title":
                if key == "en":
                    cur["title"] = unquote_scalar(val)
                elif key == "tr":
                    cur["title_tr"] = unquote_scalar(val)
            elif section == "description":
                if key == "en":
                    cur["description"] = unquote_scalar(val)
                elif key == "tr":
                    cur["description_tr"] = unquote_scalar(val)
            elif section == "related" and s.startswith("- "):
                c = canonical_code(unquote_scalar(s[2:]))
                if c:
                    cur["related_codes"].append(c)
    if cur is not None:
        entries.append(cur)
    return [e for e in entries if e["code"]]


def load_obdex(m: RowMerger, reg: SourceRegistry) -> None:
    for path in sorted((DATA / "obdex").glob("*_enriched.yaml")):
        rel = relpath(path)
        entries = parse_obdex_yaml(path)
        for e in entries:
            m.add(
                (e["code"], "generic", ""),
                {
                    "title": e["title"],
                    "description": e["description"],
                    "title_tr": e["title_tr"] or None,
                    "description_tr": e["description_tr"] or None,
                    "system": e["category"] or None,
                    "category": e["category"] or None,
                    "related_codes": e["related_codes"],
                    "extra": json_compact({"format": "obdex_enriched_yaml"}),
                },
                source=rel,
                confidence="imported_unverified",
                license="CC0-1.0",
                tier="generic",
                priority=10,
            )
        reg.add(rel, kind="obdex_yaml", title=f"OBDex {path.name}", confidence="imported_unverified", license="CC0-1.0", records=len(entries))


def parse_rust_str_table(text: str, name: str) -> list[tuple[str, str]]:
    marker = "const " + name
    i = text.find(marker)
    if i < 0:
        raise BuildError(f"missing {marker} in dtc.rs")
    j = text.find("];", i)
    if j < 0:
        raise BuildError(f"unterminated {marker}")
    block = text[i:j]
    pat = re.compile(r'\(\s*"([^"]+)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*\)')
    out = []
    for match in pat.finditer(block):
        raw = match.group(2)
        try:
            val = json.loads('"' + raw + '"')
        except Exception:
            val = raw.replace('\\"', '"').replace("\\\\", "\\")
        out.append((match.group(1).strip().upper(), val))
    return out


def load_builtin_dtc_rs(m: RowMerger, reg: SourceRegistry) -> None:
    path = ROOT / "crates/openlaunch-core/src/dtc.rs"
    rel = relpath(path)
    text = read_text(path)
    en = dict(parse_rust_str_table(text, "DTC_DESCRIPTIONS"))
    tr = dict(parse_rust_str_table(text, "DTC_TR_DESCRIPTIONS"))
    all_codes = sorted(set(en) | set(tr))
    for code in all_codes:
        m.add(
            (code, "generic", ""),
            {
                "title": en.get(code),
                "title_tr": tr.get(code),
                "description_tr": tr.get(code),
                "extra": json_compact({"format": "builtin_dtc_rs"}),
            },
            source=rel,
            confidence="imported_unverified",
            license=license_for(rel),
            tier="builtin",
            priority=11,
        )
    reg.add(
        rel,
        kind="builtin_rust_table",
        title="Built-in DTC EN/TR tables in dtc.rs (OBDex TR translations)",
        confidence="imported_unverified",
        license=license_for(rel),
        records=len(en),
    )


def load_automotive9(m: RowMerger, reg: SourceRegistry) -> None:
    for path in sorted((DATA / "automotive9").glob("*.json")):
        rel = relpath(path)
        data = read_json(path)
        if not isinstance(data, dict):
            raise BuildError(f"automotive9 {rel}: expected dict")
        brand = norm_brand(path.stem)
        n = 0
        for raw_code, desc in sorted(data.items()):
            code = canonical_code(raw_code)
            if not code:
                continue
            m.add(
                (code, brand, ""),
                {"description": desc, "extra": json_compact({"format": "automotive9"})},
                source=rel,
                confidence="imported_unverified",
                tier="automotive9",
                priority=45,
            )
            n += 1
        reg.add(rel, kind="automotive9_json", title=f"automotive9 {path.stem}", confidence="imported_unverified", records=n)


def load_lucasveneno(m: RowMerger, reg: SourceRegistry) -> None:
    base = DATA / "global/lucasveneno-dtc/data/processed"
    for name, priority in (
        ("merged_total_v2.json", 40),
        ("generic.json", 41),
        ("manufacturer.json", 42),
    ):
        path = base / name
        rel = relpath(path)
        rows = read_json(path)
        if not isinstance(rows, list):
            raise BuildError(f"{rel}: expected list")
        n = 0
        for row in rows:
            if not isinstance(row, dict):
                continue
            code = canonical_code(row.get("code"))
            if not code:
                continue
            brand = norm_brand(row.get("manufacturer"))
            title = row.get("title")
            if title and str(title).strip().lower() == "no title":
                title = None
            aliases = [canonical_code(a) for a in (row.get("aliases") or []) if canonical_code(a)]
            related = [canonical_code(a) for a in (row.get("related_codes") or []) if canonical_code(a)]
            m.add(
                (code, brand, ""),
                {
                    "title": title,
                    "description": row.get("description"),
                    "system": row.get("system"),
                    "severity": row.get("severity"),
                    "aliases": aliases,
                    "related_codes": related,
                    "extra": json_compact({"format": "lucasveneno", "file": name}),
                },
                source=rel,
                confidence="imported_unverified",
                license="MIT",
                tier="lucasveneno",
                priority=priority,
            )
            n += 1
        reg.add(rel, kind="lucasveneno_processed_json", title=f"lucasveneno-dtc {name}", confidence="imported_unverified", license="MIT", records=n)


def iter_semicolon_csv(path: Path):
    for line in read_text(path).splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        try:
            yield next(csv.reader([line], delimiter=";"))
        except Exception:
            continue


def load_sensei(m: RowMerger, reg: SourceRegistry) -> None:
    base = DATA / "global/sensei-caruspex/tools/dtc"
    path = base / "brand_codes.csv"
    rel = relpath(path)
    n = 0
    for fields in iter_semicolon_csv(path):
        if len(fields) < 11:
            m.skipped += 1
            continue
        family, code, part, args, fault, form, severity, system, detail, tier, src = fields[:11]
        code_c = canonical_code(code)
        if not code_c:
            m.skipped += 1
            continue
        tier_l = (tier or "").strip().lower()
        conf = "multi_source_confirmed" if tier_l == "confirmed" else "imported_unverified"
        m.add(
            (code_c, norm_brand(family), ""),
            {
                "description": part if part and part != "-" else None,
                "system": system or None,
                "severity": severity or None,
                "extra": json_compact(
                    {
                        "family": family,
                        "part": part,
                        "args": args,
                        "fault": fault,
                        "form": form,
                        "detail": detail,
                        "source_codes": src,
                    }
                ),
            },
            source=rel,
            confidence=conf,
            license="MIT",
            tier=tier or None,
            priority=35,
        )
        n += 1
    reg.add(rel, kind="sensei_caruspex_csv", title="sensei-caruspex brand_codes.csv", confidence="imported_unverified", license="MIT", records=n)

    path = base / "extended.csv"
    rel = relpath(path)
    n = 0
    for fields in iter_semicolon_csv(path):
        if len(fields) < 9:
            m.skipped += 1
            continue
        code, part, args, fault, form, severity, system, detail, tier = fields[:9]
        code_c = canonical_code(code)
        if not code_c:
            m.skipped += 1
            continue
        tier_l = (tier or "").strip().lower()
        conf = "multi_source_confirmed" if tier_l == "confirmed" else "imported_unverified"
        m.add(
            (code_c, "generic", ""),
            {
                "description": part if part and part != "-" else None,
                "system": system or None,
                "severity": severity or None,
                "extra": json_compact(
                    {
                        "part": part,
                        "args": args,
                        "fault": fault,
                        "form": form,
                        "detail": detail,
                    }
                ),
            },
            source=rel,
            confidence=conf,
            license="MIT",
            tier=tier or None,
            priority=36,
        )
        n += 1
    reg.add(rel, kind="sensei_caruspex_csv", title="sensei-caruspex extended.csv", confidence="imported_unverified", license="MIT", records=n)


def load_wal33d(m: RowMerger, reg: SourceRegistry) -> None:
    base = DATA / "global/wal33d-dtc-database/data/source-data"
    for path in sorted(base.glob("*.txt")):
        rel = relpath(path)
        stem = path.stem
        if stem.endswith("_codes"):
            stem = stem[: -len("_codes")]
        if stem in ("p", "b", "c", "u", "other"):
            brand = "generic"
        else:
            brand = norm_brand(stem)
        n = 0
        for raw in read_text(path).splitlines():
            line = raw.strip()
            if not line:
                continue
            match = re.match(r"^(.+?)\s+-\s+(.*)$", line)
            if not match:
                m.skipped += 1
                continue
            code = canonical_code(match.group(1))
            desc = clean_text(match.group(2))
            if not code or not desc:
                m.skipped += 1
                continue
            m.add(
                (code, brand, ""),
                {"description": desc, "extra": json_compact({"format": "wal33d_txt", "file": path.name})},
                source=rel,
                confidence="imported_unverified",
                license="MIT",
                tier="wal33d",
                priority=50,
            )
            n += 1
        reg.add(rel, kind="wal33d_txt", title=f"wal33d {path.name}", confidence="imported_unverified", license="MIT", records=n)


def delphi_brand_catalog_paths() -> list[tuple[Path, dict]]:
    base = DATA / "global/erdesigns-delphi-obd/catalogs"
    out: list[tuple[Path, dict]] = []
    for path in sorted(base.glob("*.json")):
        if path.name.startswith("test-"):
            continue
        data = read_json(path)
        if not isinstance(data, dict):
            continue
        mk = data.get("manufacturer_key")
        if not mk:
            continue
        if mk == "SCHEMA_V2_FIXTURE":
            continue
        if any(k in data for k in ("ecus", "dids", "routines", "coding_blocks", "live_pids", "adaptations", "actuator_tests")):
            out.append((path, data))
    for sub in ("agricultural", "marine", "motorcycle", "powersports"):
        subdir = base / sub
        if not subdir.is_dir():
            continue
        for path in sorted(subdir.glob("*.json")):
            data = read_json(path)
            if isinstance(data, dict) and data.get("manufacturer_key"):
                out.append((path, data))
    return out


def load_delphi_dtcs(m: RowMerger, reg: SourceRegistry) -> None:
    base = DATA / "global/erdesigns-delphi-obd/catalogs"
    for path in sorted(base.glob("dtc-*.json")):
        rel = relpath(path)
        data = read_json(path)
        if not isinstance(data, dict):
            continue
        key = path.stem[len("dtc-") :]
        brand = "generic" if key == "iso-15031" else norm_brand(key)
        default_source = data.get("default_source") or ""
        n = 0
        for entry in data.get("dtcs") or []:
            if not isinstance(entry, dict):
                continue
            code = canonical_code(entry.get("code"))
            if not code:
                m.skipped += 1
                continue
            verified = bool(entry.get("verified"))
            extra = {
                "format": "erdesigns_dtc_catalog",
                "catalog": path.name,
                "default_source": default_source,
                "verified": verified,
            }
            for k in ("possible_causes", "symptoms", "repair_guidance", "source", "severity"):
                if entry.get(k) not in (None, "", []):
                    extra[k] = entry.get(k)
            m.add(
                (code, brand, ""),
                {
                    "description": entry.get("description"),
                    "severity": entry.get("severity"),
                    "extra": json_compact(extra),
                },
                source=rel,
                confidence="multi_source_confirmed" if verified else "imported_unverified",
                license=license_for_entry(rel, " ".join(str(entry.get(k, "")) for k in ("source", "default_source")) + " " + default_source),
                tier="verified" if verified else "unverified",
                priority=25,
            )
            n += 1
        reg.add(rel, kind="delphi_dtc_catalog", title=str(data.get("name") or path.name), confidence="imported_unverified", records=n)

    for path in sorted((base / "oem").glob("*/dtcs.json")):
        rel = relpath(path)
        data = read_json(path)
        if not isinstance(data, dict):
            continue
        brand = norm_brand(path.parent.name)
        entries = data.get("entries") or []
        n = 0
        for entry in entries:
            if not isinstance(entry, dict):
                continue
            code = canonical_code(entry.get("code"))
            if not code:
                continue
            m.add(
                (code, brand, ""),
                {
                    "description": entry.get("text") or entry.get("description"),
                    "extra": json_compact({"format": "erdesigns_oem_dtc_overlay", "file": rel}),
                },
                source=rel,
                confidence="imported_unverified",
                license=license_for(rel),
                tier="overlay",
                priority=30,
            )
            n += 1
        reg.add(rel, kind="delphi_oem_dtc_overlay", title=f"oem/{path.parent.name} DTC overlay", confidence="imported_unverified", records=n)

    path = base / "obd2" / "dtcs.json"
    rel = relpath(path)
    data = read_json(path)
    entries = data.get("entries") or []
    n = 0
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        code = canonical_code(entry.get("code"))
        if not code:
            continue
        m.add(
            (code, "generic", "obd2_hex"),
            {
                "description": entry.get("text") or entry.get("description"),
                "extra": json_compact({"format": "erdesigns_obd2_dtcs"}),
            },
            source=rel,
            confidence="imported_unverified",
            license=license_for_entry(rel, "python-obd Wal33D"),
            tier="obd2_hex",
            priority=55,
        )
        n += 1
    reg.add(rel, kind="delphi_obd2_dtcs", title="OBD-II DTC text catalog", confidence="imported_unverified", records=n)


def load_pypsadiag_dtcs(m: RowMerger, reg: SourceRegistry) -> None:
    base = DATA / "stellantis/pypsadiag/data/dtc"
    for path in sorted(base.glob("*.json")):
        rel = relpath(path)
        data = read_json(path)
        if not isinstance(data, dict):
            continue
        module = path.stem
        n = 0
        for code_raw, entry in sorted(data.items()):
            if code_raw.startswith("_") or not isinstance(entry, dict):
                continue
            code = canonical_code(code_raw)
            if not code:
                continue
            m.add(
                (code, "stellantis", module),
                {
                    "description": entry.get("name"),
                    "extra": json_compact({"module": module, "format": "pypsadiag_diagbox_dtc"}),
                },
                source=rel,
                confidence="imported_unverified",
                license="GPL-2.0",
                tier="diagbox",
                priority=30,
            )
            n += 1
        reg.add(rel, kind="pypsadiag_dtc", title=f"PyPSADiag {module} DTCs", confidence="imported_unverified", license="GPL-2.0", records=n)


def load_bimmercode(m: RowMerger, reg: SourceRegistry) -> None:
    base = DATA / "bmw/gtsulaia-bimmercode/data"
    for name, priority in (("codes.json", 20), ("data.json", 21)):
        path = base / name
        rel = relpath(path)
        data = read_json(path)
        entries = data.get("codes") if isinstance(data, dict) else None
        if not isinstance(entries, list):
            raise BuildError(f"{rel}: missing codes list")
        n = 0
        for entry in entries:
            if not isinstance(entry, dict):
                continue
            code = canonical_code(entry.get("code"))
            if not code:
                continue
            title = entry.get("title")
            desc = entry.get("description")
            if isinstance(title, dict):
                title = title.get("en") or next((v for v in title.values() if v), None)
            if isinstance(desc, dict):
                desc = desc.get("en") or next((v for v in desc.values() if v), None)
            extra = {}
            for k in ("solutions", "applicableModels", "engineCodes", "software"):
                if entry.get(k):
                    extra[k] = entry.get(k)
            m.add(
                (code, "bmw", ""),
                {
                    "title": title,
                    "description": desc,
                    "system": entry.get("category"),
                    "severity": entry.get("severity"),
                    "extra": json_compact(extra) if extra else json_compact({"format": "bimmercode"}),
                },
                source=rel,
                confidence="imported_unverified",
                tier="bimmercode",
                priority=priority,
            )
            n += 1
        reg.add(rel, kind="bimmercode_json", title=f"BimmerCode {name}", confidence="imported_unverified", records=n)


def load_fiat_manual_dtcs(m: RowMerger, reg: SourceRegistry) -> None:
    path = DATA / "staged/manuals_pipeline/parsed/fiat_ducato_edc16c39_manual.json"
    rel = relpath(path)
    data = read_json(path)
    dtcs = data.get("dtcs") or {}
    n = 0
    for raw_code, desc in sorted(dtcs.items()):
        code = canonical_code(raw_code)
        if not code:
            continue
        m.add(
            (code, "fiat", "edc16c39"),
            {
                "description": desc,
                "extra": json_compact(
                    {
                        "format": "fiat_ducato_edc16c39_manual",
                        "ecu": data.get("ecu"),
                        "manual_source": data.get("source"),
                    }
                ),
            },
            source=rel,
            confidence="oem_manual",
            tier="manual",
            priority=5,
        )
        n += 1
    reg.add(rel, kind="fiat_edc16c39_manual_json", title="Fiat Ducato EDC16C39 manual (110 DTC)", confidence="oem_manual", records=n)

    # Diagnostic report observed codes (parsed JSON sidecar of 49 reports)
    path = DATA / "staged/manuals_pipeline/parsed/archive_diag_reports_dtcs.json"
    rel = relpath(path)
    data = read_json(path)
    reports = data.get("reports") or []
    grouped: dict[tuple[str, str], dict] = {}
    total_hits = 0
    for report in reports:
        if not isinstance(report, dict):
            continue
        fname = str(report.get("file") or "")
        prefix = fname.split("_", 1)[0].lower()
        if prefix in ("dacia", "renault", "peugeot", "vw", "volkswagen", "volvo"):
            brand = norm_brand(prefix)
        else:
            brand = "generic"
        codes = []
        for key in ("df_codes", "obd_codes"):
            for c in report.get(key) or []:
                codes.append(canonical_code(c))
        for code in codes:
            if not code:
                continue
            total_hits += 1
            g = grouped.setdefault((code, brand), {"reports": set(), "df": set(), "obd": set()})
            if fname:
                g["reports"].add(fname)
            for c in report.get("df_codes") or []:
                if canonical_code(c) == code:
                    g["df"].add(code)
            for c in report.get("obd_codes") or []:
                if canonical_code(c) == code:
                    g["obd"].add(code)
    for (code, brand), g in sorted(grouped.items()):
        m.add(
            (code, brand, "diag_report"),
            {
                "extra": json_compact(
                    {
                        "format": "archive_diag_reports",
                        "report_count": len(g["reports"]),
                        "reports": sorted(g["reports"]),
                    }
                )
            },
            source=rel,
            confidence="imported_unverified",
            tier="report_observed",
            priority=90,
        )
    reg.add(rel, kind="diag_reports_dtcs_json", title="Archive diagnostic report observed DTCs", confidence="imported_unverified", records=total_hits)


def load_beemuu_dtcs(m: RowMerger, reg: SourceRegistry) -> None:
    path = DATA / "staged/seedkey_and_routines/beemuu/research/bmw_diag_dim01_dtcs.md"
    rel = relpath(path)
    text = read_text(path)
    lines = text.splitlines()
    entries = []
    cur = None
    for line in lines:
        match = re.match(r"^####\s+([0-9A-Fa-f]{2,8})\s*$", line)
        if match:
            if cur:
                entries.append(cur)
            cur = {"code": match.group(1).upper(), "fields": {}}
            continue
        if line.startswith("### ") or line.startswith("## "):
            if cur:
                entries.append(cur)
                cur = None
            continue
        if cur is None:
            continue
        fm = re.match(r"^-\s+\*\*(.+?):\*\*\s*(.*)$", line.strip())
        if fm:
            cur["fields"][fm.group(1).strip().lower()] = fm.group(2).strip()
    if cur:
        entries.append(cur)
    for e in entries:
        fields = e["fields"]
        desc = fields.get("description") or None
        tier = fields.get("confidence") or None
        extra = {
            "format": "beemuu_dim01_research",
            "source": fields.get("source"),
            "url": fields.get("url"),
        }
        m.add(
            (e["code"], "bmw", ""),
            {
                "title": desc,
                "description": desc,
                "system": fields.get("category"),
                "extra": json_compact(extra),
            },
            source=rel,
            confidence="forum_reported",
            tier=tier,
            priority=22,
        )
    reg.add(rel, kind="beemuu_research_md", title="BeeEmUu BMW Dim01 DTC research", confidence="forum_reported", records=len(entries))


def load_renault_dtcs(m: RowMerger, reg: SourceRegistry) -> None:
    path = DATA / "renault/renault_df_dtc_pcode_leverandco.json"
    rel = relpath(path)
    rows = read_json(path)
    if not isinstance(rows, list):
        raise BuildError(f"{rel}: expected list")
    for row in rows:
        if not isinstance(row, list) or len(row) < 3:
            continue
        code = canonical_code(row[0])
        if not code:
            continue
        label = str(row[1] or "").strip()
        aliases = []
        for tok in re.split(r"[/,]", label):
            t = canonical_code(tok)
            if t and t not in ("—", "-", "–"):
                aliases.append(t)
        m.add(
            (code, "renault", "df_map"),
            {
                "description": row[2],
                "aliases": aliases,
                "extra": json_compact({"format": "renault_df_pcode_map", "obd_label": label}),
            },
            source=rel,
            confidence="imported_unverified",
            tier="df_map",
            priority=30,
        )
    reg.add(rel, kind="renault_df_map_json", title="Renault DF / OBD DTC map (leverandco)", confidence="imported_unverified", records=len(rows))

    spring = DATA / "renault/canze-plus/app/src/main/assets/Spring"
    for path in sorted(spring.glob("*_Dtcs.csv")):
        rel = relpath(path)
        stem = path.name[: -len("_Dtcs.csv")]
        n = 0
        skipped = 0
        for raw in read_text(path).splitlines():
            line = raw.lstrip("\ufeff").strip()
            if not line or line.startswith("#"):
                continue
            content = line.split("#", 1)[0].strip()
            if not content:
                skipped += 1
                continue
            try:
                fields = next(csv.reader([content]))
            except Exception:
                fields = content.split(",", 1)
            if len(fields) < 2:
                skipped += 1
                continue
            code = canonical_code(fields[0])
            desc = clean_text(fields[1])
            if not code or not desc:
                skipped += 1
                continue
            m.add(
                (code, "dacia", f"canze_spring:{stem}"),
                {
                    "description": desc,
                    "extra": json_compact({"format": "canze_spring_dtc", "module": stem}),
                },
                source=rel,
                confidence="imported_unverified",
                license=license_for(rel),
                tier="canze_spring",
                priority=60,
            )
            n += 1
        m.skipped += skipped
        reg.add(rel, kind="canze_spring_dtc", title=f"CanZE Spring {stem} DTCs", confidence="imported_unverified", license=license_for(rel), records=n)


# ---------------------------------------------------------------------------
# Loaders: dids_pids
# ---------------------------------------------------------------------------
def load_fiat_tr_dids(m: RowMerger, reg: SourceRegistry) -> None:
    parsed = DATA / "stellantis/fiat_tr/parsed"
    path = parsed / "fiat_fca_29bit_uds_pids.json"
    rel = relpath(path)
    data = read_json(path)
    n = 0
    for entry in data.get("danardi78_pids") or []:
        if not isinstance(entry, dict):
            continue
        command = canon_hex(entry.get("command"))
        if not command:
            continue
        name = entry.get("name") or entry.get("short")
        m.add(
            ("fiat_uds_pid", command, "alfaromeo", f"danardi78|{entry.get('header','')}|{entry.get('name','')}"),
            {
                "name": name,
                "description": entry.get("short"),
                "header": entry.get("header"),
                "formula": entry.get("formula"),
                "unit": entry.get("unit"),
                "min_value": clean_text(entry.get("min")),
                "max_value": clean_text(entry.get("max")),
                "aliases": [entry.get("short")] if entry.get("short") else [],
                "extra": json_compact({"format": "fiat_fca_29bit_uds_pid", "fuel": "multi", "original_source": entry.get("source")}),
            },
            source=rel,
            confidence="imported_unverified",
            tier="fca_29bit_uds",
            priority=20,
        )
        n += 1
    for entry in data.get("dpf_monitor_pids") or []:
        if not isinstance(entry, dict):
            continue
        did = canon_hex(entry.get("did"))
        if not did:
            continue
        m.add(
            (
                "fiat_dpf_pid",
                did,
                "alfaromeo",
                f"dpf_monitor|{entry.get('group','')}|{entry.get('header','')}|{entry.get('name','')}",
            ),
            {
                "name": entry.get("name"),
                "description": f"{entry.get('service','')} {entry.get('did','')} bytes={entry.get('bytes','')} scale={entry.get('scale','')} offset={entry.get('offset','')}",
                "header": entry.get("header"),
                "formula": f"service={entry.get('service')}; scale={entry.get('scale')}; offset={entry.get('offset')}",
                "extra": json_compact(
                    {
                        "format": "fiat_dpf_monitor_pid",
                        "group": entry.get("group"),
                        "active_default": entry.get("active_default"),
                        "bytes": entry.get("bytes"),
                        "original_source": entry.get("source"),
                    }
                ),
            },
            source=rel,
            confidence="imported_unverified",
            tier="fiat_dpf_monitor",
            priority=21,
        )
        n += 1
    reg.add(rel, kind="fiat_parsed_json", title="FCA 29-bit UDS PIDs (danardi78 + DPF monitor)", confidence="imported_unverified", records=n)

    path = parsed / "clubalfa_obd2_pids_raw.json"
    rel = relpath(path)
    data = read_json(path)
    contexts = data.get("contexts") or []
    n = 0
    for pid_raw in data.get("unique_pids") or []:
        pid = canon_hex(pid_raw)
        if not pid:
            continue
        matched = []
        low = str(pid_raw).lower()
        for ctx in contexts:
            txt = str(ctx.get("text") if isinstance(ctx, dict) else ctx)
            if low in txt.lower():
                matched.append(txt)
        m.add(
            ("clubalfa_forum_pid", pid, "alfaromeo", "clubalfa"),
            {
                "description": (matched[0] if matched else None),
                "extra": json_compact({"format": "clubalfa_forum_pid", "contexts": matched[:10]}),
            },
            source=rel,
            confidence="forum_reported",
            tier="forum",
            priority=25,
        )
        n += 1
    reg.add(rel, kind="fiat_forum_pids_json", title="forum.clubalfa.it raw 22xxxx PID contexts", confidence="forum_reported", records=n)

    path = parsed / "opel_diesel_dpf_pids.json"
    rel = relpath(path)
    data = read_json(path)
    n = 0
    for entry in data.get("pids") or []:
        if not isinstance(entry, dict):
            continue
        command = canon_hex(entry.get("command"))
        if not command:
            continue
        m.add(
            ("opel_dpf_pid", command, "opel", "opel_dpf_monitor"),
            {
                "name": entry.get("name"),
                "description": entry.get("name"),
                "header": data.get("header"),
                "unit": entry.get("unit"),
                "extra": json_compact(
                    {
                        "format": "opel_diesel_dpf_pid",
                        "original_source": data.get("source"),
                        "raw_tokens": data.get("raw_22_tokens_in_code"),
                    }
                ),
            },
            source=rel,
            confidence="imported_unverified",
            tier="opel_dpf_monitor",
            priority=20,
        )
        n += 1
    reg.add(rel, kind="opel_dpf_pids_json", title="Opel diesel DPF PIDs (miery)", confidence="imported_unverified", records=n)


def load_delphi_dids(m: RowMerger, reg: SourceRegistry) -> None:
    for path, data in delphi_brand_catalog_paths():
        rel = relpath(path)
        mk = data.get("manufacturer_key") or ""
        brand = norm_brand(mk)
        display = data.get("display_name") or mk
        default_source = data.get("default_source") or ""
        counts = {"dids": 0, "live": 0, "adapt": 0}

        for entry in data.get("dids") or []:
            if not isinstance(entry, dict):
                continue
            ident = canon_hex(entry.get("did"))
            if not ident:
                counts["dids"] += 1
                m.skipped += 1
                continue
            decoder = entry.get("decoder")
            unit = decoder.get("unit") if isinstance(decoder, dict) else None
            ecu_addr = entry.get("ecu_address")
            verified = bool(entry.get("verified"))
            src_txt = str(entry.get("source") or default_source)
            m.add(
                ("delphi_did", ident, brand, str(ecu_addr or "")),
                {
                    "name": entry.get("name"),
                    "description": entry.get("description"),
                    "ecu": ecu_addr,
                    "unit": unit,
                    "formula": json_compact(decoder) if decoder is not None else None,
                    "extra": json_compact(
                        {
                            "format": "erdesigns_did",
                            "catalog": path.name,
                            "display_name": display,
                            "verified": verified,
                            "entry_source": entry.get("source") or default_source,
                        }
                    ),
                },
                source=rel,
                confidence="multi_source_confirmed" if verified else "imported_unverified",
                license=license_for_entry(rel, src_txt),
                tier="verified" if verified else "unverified",
                priority=30,
            )
            counts["dids"] += 1

        for entry in data.get("live_pids") or []:
            if not isinstance(entry, dict):
                continue
            ident = canon_hex(entry.get("pid"))
            if not ident:
                m.skipped += 1
                continue
            decoder = entry.get("decoder")
            m.add(
                ("delphi_live_pid", ident, brand, str(entry.get("ecu_address") or "")),
                {
                    "name": entry.get("name"),
                    "description": entry.get("description"),
                    "ecu": entry.get("ecu_address"),
                    "unit": decoder.get("unit") if isinstance(decoder, dict) else None,
                    "formula": json_compact(decoder) if decoder is not None else None,
                    "extra": json_compact(
                        {
                            "format": "erdesigns_live_pid",
                            "catalog": path.name,
                            "mode": entry.get("mode"),
                            "frame_offset": entry.get("frame_offset"),
                            "display_name": display,
                        }
                    ),
                },
                source=rel,
                confidence="imported_unverified",
                license=license_for_entry(rel, str(entry.get("source") or default_source)),
                tier="unverified",
                priority=30,
            )
            counts["live"] += 1

        for entry in data.get("adaptations") or []:
            if not isinstance(entry, dict):
                continue
            ident = canon_hex(entry.get("channel")) or norm_key(entry.get("name"))
            if not ident:
                m.skipped += 1
                continue
            extra = {
                "format": "erdesigns_adaptation",
                "catalog": path.name,
                "kind": entry.get("kind"),
                "default": entry.get("default"),
                "values": entry.get("values"),
                "entry_source": entry.get("source") or default_source,
                "verified": bool(entry.get("verified")),
            }
            m.add(
                ("delphi_adaptation", ident, brand, str(entry.get("ecu_address") or "")),
                {
                    "name": entry.get("name"),
                    "description": entry.get("description"),
                    "ecu": entry.get("ecu_address"),
                    "unit": entry.get("unit"),
                    "formula": entry.get("kind"),
                    "min_value": clean_text(entry.get("min")),
                    "max_value": clean_text(entry.get("max")),
                    "extra": json_compact(extra),
                },
                source=rel,
                confidence="imported_unverified",
                license=license_for_entry(rel, str(entry.get("source") or default_source)),
                tier="unverified",
                priority=30,
            )
            counts["adapt"] += 1

        total = counts["dids"] + counts["live"] + counts["adapt"]
        if total:
            reg.add(
                rel,
                kind="delphi_brand_catalog",
                title=f"Delphi-OBD {display} catalog",
                confidence="imported_unverified",
                records=total,
            )

    base = DATA / "global/erdesigns-delphi-obd/catalogs"
    # Universal OBD-II Mode 01 PIDs
    path = base / "obd2/pids-mode01.json"
    rel = relpath(path)
    data = read_json(path)
    entries = data.get("entries") or []
    n = 0
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        ident = canon_hex(entry.get("id"))
        if not ident:
            continue
        m.add(
            ("obd2_pid", ident, "generic", "mode01"),
            {
                "name": entry.get("name"),
                "description": entry.get("description"),
                "formula": entry.get("decoder"),
                "extra": json_compact({"format": "obd2_mode01_pid", "length": entry.get("length"), "mode": data.get("mode")}),
            },
            source=rel,
            confidence="imported_unverified",
            license="CC BY-SA 4.0",
            tier="mode01",
            priority=20,
        )
        n += 1
    reg.add(rel, kind="delphi_obd2_pids", title="OBD-II Mode 01 PIDs", confidence="imported_unverified", license="CC BY-SA 4.0", records=n)

    # Generic UDS DIDs
    path = base / "uds/dids-generic.json"
    rel = relpath(path)
    data = read_json(path)
    entries = data.get("entries") or []
    n = 0
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        ident = canon_hex(entry.get("id"))
        if not ident:
            continue
        m.add(
            ("uds_generic_did", ident, "generic", ""),
            {
                "name": entry.get("name"),
                "description": entry.get("description"),
                "unit": entry.get("unit"),
                "formula": entry.get("decoder"),
                "extra": json_compact(
                    {
                        "format": "uds_generic_did",
                        "length": entry.get("length"),
                        "scale": entry.get("scale"),
                        "offset": entry.get("offset"),
                    }
                ),
            },
            source=rel,
            confidence="imported_unverified",
            tier="uds_generic",
            priority=30,
        )
        n += 1
    reg.add(rel, kind="delphi_uds_dids", title="Generic UDS DIDs", confidence="imported_unverified", records=n)

    # KWP common identifiers
    path = base / "kwp/common-ids.json"
    rel = relpath(path)
    data = read_json(path)
    n = 0
    for scope_key in ("ecu_identification", "common_identifiers"):
        for entry in data.get(scope_key) or []:
            if not isinstance(entry, dict):
                continue
            ident = canon_hex(entry.get("id"))
            if not ident:
                continue
            m.add(
                ("kwp_identifier", ident, "generic", scope_key),
                {
                    "name": entry.get("name"),
                    "description": entry.get("notes"),
                    "formula": entry.get("service"),
                    "extra": json_compact({"format": "kwp_common_id", "length": entry.get("length"), "source": data.get("source")}),
                },
                source=rel,
                confidence="imported_unverified",
                tier="kwp",
                priority=30,
            )
            n += 1
    reg.add(rel, kind="delphi_kwp_ids", title="KWP2000 common identifiers", confidence="imported_unverified", records=n)

    # J1939 PGNs / SPNs
    path = base / "j1939/pgns.json"
    rel = relpath(path)
    data = read_json(path)
    entries = data.get("entries") or []
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        code = canon_hex(entry.get("code"))
        if not code:
            continue
        m.add(
            ("j1939_pgn", code, "generic", ""),
            {
                "name": entry.get("text") or entry.get("name"),
                "description": entry.get("text") or entry.get("name"),
                "extra": json_compact({"format": "j1939_pgn", "source": data.get("source")}),
            },
            source=rel,
            confidence="imported_unverified",
            license="MIT",
            tier="j1939",
            priority=40,
        )
    reg.add(rel, kind="delphi_j1939_pgns", title="J1939 PGN catalog", confidence="imported_unverified", license="MIT", records=len(entries))

    path = base / "j1939/spns.json"
    rel = relpath(path)
    data = read_json(path)
    entries = data.get("entries") or []
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        spn = entry.get("spn")
        if spn is None:
            continue
        m.add(
            ("j1939_spn", str(spn), "generic", ""),
            {
                "name": entry.get("name"),
                "description": entry.get("name"),
                "unit": entry.get("unit"),
                "extra": json_compact({"format": "j1939_spn", "category": entry.get("category")}),
            },
            source=rel,
            confidence="imported_unverified",
            license="MIT",
            tier="j1939",
            priority=40,
        )
    reg.add(rel, kind="delphi_j1939_spns", title="J1939 SPN catalog", confidence="imported_unverified", license="MIT", records=len(entries))

    # EV battery fields
    ev_base = base / "ev-battery"
    for path in sorted(ev_base.glob("*.json")):
        if path.name.startswith("_"):
            continue
        rel = relpath(path)
        data = read_json(path)
        if not isinstance(data, dict):
            continue
        vendor = norm_brand(data.get("vendor") or path.stem)
        ecu = data.get("ecu")
        ecu_name = ecu.get("name") if isinstance(ecu, dict) else str(ecu or "")
        request_id = None
        if isinstance(ecu, dict):
            request_id = ecu.get("request_id_hex")
        n = 0
        for field in data.get("fields") or []:
            if not isinstance(field, dict):
                continue
            fname = field.get("field")
            did = canon_hex(field.get("did_hex"))
            ident = did or norm_key(fname)
            if not ident:
                continue
            src_txt = str(field.get("source") or "")
            extra = {k: v for k, v in field.items() if k not in ("field", "notes")}
            extra["format"] = "erdesigns_ev_battery_field"
            extra["vendor"] = vendor
            extra["ecu_name"] = ecu_name
            variant = "|".join(
                str(field.get(k, ""))
                for k in ("min_model_year", "max_model_year", "scale", "offset", "length", "offset_value", "array", "element_size")
            )
            m.add(
                ("ev_battery_field", ident, vendor, f"{path.name}|{fname}|{variant}"),
                {
                    "name": fname,
                    "description": field.get("notes"),
                    "header": request_id,
                    "ecu": ecu_name,
                    "unit": field.get("unit"),
                    "formula": json_compact({k: field.get(k) for k in ("service_hex", "offset", "length", "scale", "offset_value")}),
                    "extra": json_compact(extra),
                },
                source=rel,
                confidence="imported_unverified",
                license=license_for_entry(rel, src_txt or "OBDb"),
                tier="ev_battery",
                priority=35,
            )
            n += 1
        reg.add(rel, kind="delphi_ev_battery", title=f"EV battery decoders {path.stem}", confidence="imported_unverified", records=n)


def load_renault_dids(m: RowMerger, reg: SourceRegistry) -> None:
    # K9K Torque CSVs
    k9k_base = DATA / "renault/k9k-pids"
    for path in sorted(k9k_base.rglob("*.csv")):
        rel = relpath(path)
        text = read_text(path).lstrip("\ufeff")
        reader = csv.DictReader(io.StringIO(text))
        if not reader.fieldnames:
            continue
        norm_fields = {re.sub(r"\s+", "", f.strip().lower()): f for f in reader.fieldnames}
        name_col = norm_fields.get("name")
        pid_col = norm_fields.get("modeandpid") or norm_fields.get("pid")
        if not name_col or not pid_col:
            continue
        n = 0
        skipped = 0
        for row in reader:
            name = clean_text(row.get(name_col))
            pid = canon_hex(row.get(pid_col))
            if not name or not pid or pid in ("-", "NA", "N/A"):
                skipped += 1
                continue
            m.add(
                ("renault_k9k_pid", pid, "renault", f"{relpath(path)}|{name}"),
                {
                    "name": name,
                    "description": clean_text(row.get(norm_fields.get("shortname"))),
                    "header": clean_text(row.get(norm_fields.get("header"))),
                    "unit": clean_text(row.get(norm_fields.get("units"))),
                    "formula": clean_text(row.get(norm_fields.get("equation"))),
                    "min_value": clean_text(row.get(norm_fields.get("minvalue"))),
                    "max_value": clean_text(row.get(norm_fields.get("maxvalue"))),
                    "extra": json_compact({"format": "renault_k9k_torque_pid", "file": path.name}),
                },
                source=rel,
                confidence="imported_unverified",
                tier="torque",
                priority=40,
            )
            n += 1
        m.skipped += skipped
        reg.add(rel, kind="renault_k9k_pid_csv", title=f"Renault K9K Torque PIDs ({path.name})", confidence="imported_unverified", records=n)

    # Renault 5 E-Tech 29-bit DIDs
    path = DATA / "renault/renault-5-e-tech-obd/data/pids-29bit.csv"
    rel = relpath(path)
    text = read_text(path).lstrip("\ufeff")
    reader = csv.DictReader(io.StringIO(text))
    n = 0
    for row in reader:
        eu = (row.get("ecu") or "").strip()
        request_id = (row.get("request_id") or "").strip().upper()
        did = canon_hex(row.get("did"))
        if not eu or not did:
            m.skipped += 1
            continue
        m.add(
            ("renault_r5_did", did, "renault", f"r5:{eu}@{request_id}"),
            {
                "name": clean_text(row.get("meaning_en")) or clean_text(row.get("meaning_fr")),
                "description": clean_text(row.get("notes_en")) or clean_text(row.get("notes_fr")),
                "header": request_id,
                "ecu": eu,
                "formula": clean_text(row.get("decoding_en")),
                "extra": json_compact(
                    {
                        "format": "renault_r5_29bit_did",
                        "length_bytes": row.get("length_bytes"),
                        "status": row.get("status"),
                        "confidence": row.get("confidence"),
                        "evidence": row.get("evidence"),
                        "meaning_fr": row.get("meaning_fr"),
                        "decoding_fr": row.get("decoding_fr"),
                        "example": row.get("example"),
                        "notes_fr": row.get("notes_fr"),
                    }
                ),
            },
            source=rel,
            confidence="imported_unverified",
            license="CC-BY-SA-4.0",
            tier="renault_r5",
            priority=25,
        )
        n += 1
    reg.add(rel, kind="renault_r5_pids_csv", title="Renault 5 E-Tech 29-bit DIDs", confidence="imported_unverified", license="CC-BY-SA-4.0", records=n)


def load_psa_re_buses(m: RowMerger, reg: SourceRegistry) -> None:
    """PSA-RE CAN/VAN/LIN bus frame + signal dictionaries (generated JSON)."""
    base = DATA / "stellantis/psa-re-parsed/buses"
    if not base.is_dir():
        return
    for path in sorted(base.glob("*.json")):
        rel = relpath(path)
        data = read_json(path)
        frames = data.get("frames") if isinstance(data, dict) else data
        if not isinstance(frames, list):
            raise BuildError(f"{rel}: expected frames list")
        n = 0
        for f in frames:
            if not isinstance(f, dict):
                continue
            platform = str(f.get("platform") or (data.get("platform") if isinstance(data, dict) else "") or "")
            bus = str(f.get("bus") or "")
            ident = canon_hex(f.get("id"))
            if not ident or not platform:
                m.skipped += 1
                continue
            source_file = str(f.get("source_file") or "")
            stem = Path(source_file).stem
            scope = f"{platform}/{bus}#{stem}" if stem else f"{platform}/{bus}"
            comment = f.get("comment") or {}
            en = comment.get("en") if isinstance(comment, dict) else None
            period = f.get("periodicity") or []
            signals = f.get("signals") or {}
            content = " ".join(
                [
                    str(f.get("name") or ""),
                    str(en or ""),
                    " ".join(signals.keys()) if isinstance(signals, dict) else "",
                ]
            ).strip()
            m.add(
                ("psa_re_can_frame", ident, scope),
                {
                    "name": clean_text(f.get("name")),
                    "bus": clean_text(bus),
                    "dlc": str(f.get("length")) if f.get("length") is not None else None,
                    "period_ms": ",".join(str(p) for p in period) if isinstance(period, list) else clean_text(period),
                    "content": content[:8000] or None,
                    "fields_json": json_compact({
                        "signals": signals if isinstance(signals, dict) else {},
                        "senders": f.get("senders") or [],
                        "receivers": f.get("receivers") or [],
                        "type": f.get("type"),
                        "comment_fr": comment.get("fr") if isinstance(comment, dict) else None,
                        "source_file": source_file,
                    }),
                    "brand": _psa_re_brand(platform),
                    "vehicle": platform,
                    "extra": json_compact({
                        "format": "psa_re_bus_frame",
                        "platform": platform,
                        "bus": bus,
                        "type": f.get("type"),
                        "source_file": source_file,
                        "license": "Apache-2.0",
                    }),
                },
                source=rel,
                confidence="imported_unverified",
                license="Apache-2.0",
                tier="psa_re",
                priority=35,
            )
            n += 1
        reg.add(
            rel,
            kind="psa_re_buses_json",
            title=f"PSA-RE bus frames ({path.stem})",
            confidence="imported_unverified",
            license="Apache-2.0",
            records=n,
        )


def load_psa_re_topology_nodes(m: RowMerger, reg: SourceRegistry) -> None:
    """PSA-RE topology nodes (ECU acronyms per platform/bus, generated JSON)."""
    path = DATA / "stellantis/psa-re-parsed/topology.json"
    if not path.is_file():
        return
    rel = relpath(path)
    data = read_json(path)
    nodes = data.get("nodes") if isinstance(data, dict) else {}
    if not isinstance(nodes, dict):
        raise BuildError(f"{rel}: expected nodes mapping")
    n = 0
    for platform, node_map in sorted(nodes.items()):
        if not isinstance(node_map, dict):
            continue
        for node, info in sorted(node_map.items()):
            if not isinstance(info, dict):
                continue
            ident = f"{platform}/{node}".upper()
            nm = info.get("name") or {}
            if not isinstance(nm, dict):
                nm = {}
            en = clean_text(nm.get("en")) or clean_text(nm.get("fr")) or str(node)
            ids = info.get("id") or {}
            m.add(
                ("psa_re_node", ident, _psa_re_brand(platform), platform),
                {
                    "name": en,
                    "brand": _psa_re_brand(platform),
                    "platform": platform,
                    "keys": json_compact({
                        "node": node,
                        "bus": info.get("bus") or [],
                        "id": ids,
                        "alt": info.get("alt") or [],
                        "name": nm,
                        "comment": info.get("comment") or {},
                        "source_file": info.get("source_file"),
                        "license": "Apache-2.0",
                    }),
                    "extra": json_compact({
                        "format": "psa_re_topology_node",
                        "platform": platform,
                        "node": node,
                        "source_file": info.get("source_file"),
                        "license": "Apache-2.0",
                    }),
                },
                source=rel,
                confidence="imported_unverified",
                license="Apache-2.0",
                tier="psa_re",
                priority=35,
            )
            n += 1
    reg.add(
        rel,
        kind="psa_re_topology_json",
        title="PSA-RE topology (architectures/nodes/cars)",
        confidence="imported_unverified",
        license="Apache-2.0",
        records=n,
    )


def load_subaru_dit_dtcs(m: RowMerger, reg: SourceRegistry) -> None:
    """Subaru DIT RomRaider logger trouble-code tables (GPL-3.0 XML)."""
    base = DATA / "global/subaru-dit-defs/logger"
    if not base.is_dir():
        return
    pat = re.compile(r"\b([PBCU][0-9A-F]{4})\b", re.IGNORECASE)
    for path in sorted(base.glob("*.xml")):
        rel = relpath(path)
        try:
            root = ET.parse(path).getroot()
        except ET.ParseError as exc:
            raise BuildError(f"{rel}: XML parse error: {exc}") from exc
        n = 0
        for el in root.iter("dtcode"):
            name = clean_text(el.attrib.get("name")) or ""
            desc_raw = clean_text(el.attrib.get("desc")) or ""
            m_code = pat.search(desc_raw) or pat.search(name)
            if not m_code:
                m.skipped += 1
                continue
            code = m_code.group(1).upper()
            title = re.sub(r"^\s*" + re.escape(code) + r"\b[\s:,-]*", "", name, flags=re.I).strip()
            m.add(
                (code, "subaru", "subaru_dit"),
                {
                    "title": title or name or code,
                    "description": title or name or None,
                    "extra": json_compact({
                        "format": "subaru_dit_logger_dtcode",
                        "profile_file": path.name,
                        "id": el.attrib.get("id"),
                        "raw_name": name,
                        "raw_desc": desc_raw,
                        "tmpaddr": el.attrib.get("tmpaddr"),
                        "memaddr": el.attrib.get("memaddr"),
                        "bit": el.attrib.get("bit"),
                        "source_file": rel,
                        "license": "GPL-3.0",
                    }),
                },
                source=rel,
                confidence="imported_unverified",
                license="GPL-3.0",
                tier="subaru_dit",
                priority=35,
            )
            n += 1
        reg.add(
            rel,
            kind="subaru_dit_logger_xml",
            title=f"Subaru DIT logger {path.name}",
            confidence="imported_unverified",
            license="GPL-3.0",
            records=n,
        )


def _parse_dbc_signals(text: str) -> dict[str, list[dict]]:
    """Minimal DBC BO_/SG_ extraction for Subaru DIT CAN dictionaries."""
    messages: dict[str, list[dict]] = {}
    current: str | None = None
    bo_re = re.compile(r"^BO_\s+(\d+)\s+(\w+)\s*:\s*(\d+)\s+(\w+)")
    sg_re = re.compile(
        r"^\s*SG_\s+(\w+)\s*(?:\w+)?\s*:\s*(\d+)\|(\d+)@([01])([+-])\s*\(([^,]+),([^)]+)\)\s*\[([^|]+)\|([^\]]+)\]\s*\"([^\"]*)\"\s*(.*)$"
    )
    for line in text.splitlines():
        m = bo_re.match(line)
        if m:
            current = f"{m.group(1)}:{m.group(2)}"
            messages[current] = []
            continue
        if current is not None:
            g = sg_re.match(line)
            if g:
                messages[current].append({
                    "name": g.group(1),
                    "start_bit": int(g.group(2)),
                    "length": int(g.group(3)),
                    "little_endian": g.group(4) == "1",
                    "signed": g.group(5) == "-",
                    "scale": g.group(6).strip(),
                    "offset": g.group(7).strip(),
                    "min": g.group(8).strip(),
                    "max": g.group(9).strip(),
                    "unit": g.group(10),
                    "receivers": [r.strip() for r in g.group(11).split(",") if r.strip()],
                })
    return messages


def load_subaru_dit_can(m: RowMerger, reg: SourceRegistry) -> None:
    """Subaru DIT DBC message/signal dictionaries -> can_messages."""
    base = DATA / "global/subaru-dit-defs/extras/can"
    if not base.is_dir():
        return
    for path in sorted(base.glob("*.dbc")):
        rel = relpath(path)
        text = read_text(path)
        sigs_by_msg = _parse_dbc_signals(text)
        n = 0
        for line in text.splitlines():
            mm = re.match(r"^BO_\s+(\d+)\s+(\w+)\s*:\s*(\d+)\s+(\w+)", line)
            if not mm:
                continue
            raw_id = int(mm.group(1))
            ext = bool(raw_id & 0x80000000)
            mid = raw_id & 0x1FFFFFFF if ext else raw_id & 0x7FF
            ident = f"0X{mid:X}" if ext else f"0X{mid:X}"
            msg_name = mm.group(2)
            dlc = int(mm.group(3))
            sender = mm.group(4)
            sigs = sigs_by_msg.get(f"{mm.group(1)}:{msg_name}", [])
            scope = f"subaru_dit/{path.name}"
            m.add(
                ("subaru_dit_dbc_message", ident, scope),
                {
                    "name": msg_name,
                    "bus": "CAN",
                    "dlc": str(dlc),
                    "content": f"{msg_name} ({sender}) signals={len(sigs)}: "
                    + ", ".join(sg["name"] for sg in sigs),
                    "fields_json": json_compact({"sender": sender, "extended": ext, "signals": sigs}),
                    "brand": "subaru",
                    "vehicle": path.stem,
                    "extra": json_compact({
                        "format": "subaru_dit_dbc",
                        "file": path.name,
                        "source_file": rel,
                        "license": "GPL-3.0",
                    }),
                },
                source=rel,
                confidence="imported_unverified",
                license="GPL-3.0",
                tier="subaru_dit",
                priority=35,
            )
            n += 1
        reg.add(
            rel,
            kind="subaru_dit_dbc",
            title=f"Subaru DIT CAN DBC {path.name}",
            confidence="imported_unverified",
            license="GPL-3.0",
            records=n,
        )


def _psa_re_brand(platform: str) -> str:
    if platform.startswith("AEE") or platform.startswith("NEA"):
        return "psa"
    mapping = {"FIAT.full": "fiat", "MMC.full": "mitsubishi", "TOYOTA.full": "toyota"}
    return mapping.get(platform, norm_brand(platform, "psa"))


def _psa_re_formula_unit(r: dict) -> tuple[str | None, str | None]:
    """Build a real formula/unit string from PSA-RE params/results metadata."""
    blocks = []
    for field in ("params", "results"):
        block = r.get(field)
        if isinstance(block, dict):
            for name, item in block.items():
                if isinstance(item, dict):
                    blocks.append((field, str(name), item))
    if not blocks:
        return None, None
    unit = None
    formulas = []
    for field, name, item in blocks:
        bits = item.get("bits")
        typ = item.get("type")
        mul = item.get("factor", item.get("scale", item.get("mul")))
        div = item.get("divideby", item.get("div"))
        add = item.get("offset", item.get("add"))
        vals = item.get("values")
        expr = f"{name}"
        if bits is not None:
            expr += f"[bits={bits}]"
        if typ:
            expr += f"<{typ}>"
        if mul is not None:
            expr += f"*{mul}"
        if div is not None:
            expr += f"/{div}"
        if add is not None:
            expr += f"{'+' if not str(add).startswith('-') else ''}{add}"
        if isinstance(vals, dict) and vals:
            # compact enum summary: keep all keys/values (bounded)
            items = list(vals.items())
            summary = ", ".join(f"{k}={v}" for k, v in items[:64])
            expr += f" enum{{{summary}}}"
        if unit is None:
            u = item.get("units") or item.get("unit")
            if isinstance(u, str) and u.strip():
                unit = u.strip()
        formulas.append(f"{field}.{expr}")
    return ("; ".join(formulas) or None), unit


def load_psa_re_diag(m: RowMerger, reg: SourceRegistry) -> None:
    """PSA-RE DID/LID/ioctl catalog (generated JSON, Apache-2.0)."""
    base = DATA / "stellantis/psa-re-parsed/diag"
    for cat, kind in (("dids", "psa_re_did"), ("lids", "psa_re_lid"), ("ioctls", "psa_re_ioctl")):
        path = base / f"{cat}.json"
        if not path.is_file():
            continue
        rel = relpath(path)
        data = read_json(path)
        records = data.get("records") if isinstance(data, dict) else data
        if not isinstance(records, list):
            raise BuildError(f"{rel}: expected records list")
        n = 0
        for r in records:
            if not isinstance(r, dict):
                continue
            code = canon_hex(r.get("code"))
            platform = str(r.get("platform") or "")
            if not code or not platform:
                m.skipped += 1
                continue
            name = clean_text(r.get("display_name_en")) or clean_text(r.get("name"))
            desc = clean_text(r.get("display_name_fr"))
            controls = r.get("control") or []
            if not isinstance(controls, list):
                controls = [controls]
            scope = str(r.get("path") or f"{platform}/{r.get('node','')}/{r.get('model','')}")
            source_file = str(r.get("source_file") or "")
            if cat == "lids" and source_file:
                # Some ECUs define two LIDs with the same id (e.g. 80.yml and
                # 80_IDENT.yml); keep the source record distinct in the scope.
                scope = f"{scope}#{Path(source_file).stem}"
            formula, unit = _psa_re_formula_unit(r)
            if formula is None and controls:
                formula = "controls=" + ",".join(str(c) for c in controls)
            m.add(
                (kind, code, _psa_re_brand(platform), scope),
                {
                    "name": name,
                    "description": desc,
                    "header": clean_text(r.get("kind")),
                    "ecu": f"{r.get('node','')}/{r.get('model','')}".strip("/"),
                    "formula": formula,
                    "unit": unit,
                    "extra": json_compact({
                        "format": "psa_re_diag",
                        "updated_unit": unit,
                        "params": r.get("params") or {},
                        "results": r.get("results") or {},
                        "category": cat,
                        "platform": platform,
                        "node": r.get("node"),
                        "model": r.get("model"),
                        "kind": r.get("kind"),
                        "access": r.get("access"),
                        "length": r.get("length"),
                        "display_name_en": r.get("display_name_en"),
                        "display_name_fr": r.get("display_name_fr"),
                        "param_count": r.get("param_count"),
                        "result_count": r.get("result_count"),
                        "value_count": r.get("value_count"),
                        "test_count": r.get("test_count"),
                        "controls": r.get("controls") or [],
                        "source_file": r.get("source_file"),
                        "license": "Apache-2.0",
                    }),
                },
                source=rel,
                confidence="imported_unverified",
                license="Apache-2.0",
                tier="psa_re",
                priority=35,
            )
            n += 1
        reg.add(
            rel,
            kind="psa_re_diag_json",
            title=f"PSA-RE {cat} catalog",
            confidence="imported_unverified",
            license="Apache-2.0",
            records=n,
        )


def load_psa_re_routines(m: RowMerger, reg: SourceRegistry) -> None:
    """PSA-RE routine catalog (generated JSON, Apache-2.0)."""
    path = DATA / "stellantis/psa-re-parsed/diag/routines.json"
    if not path.is_file():
        return
    rel = relpath(path)
    data = read_json(path)
    records = data.get("records") if isinstance(data, dict) else data
    if not isinstance(records, list):
        raise BuildError(f"{rel}: expected records list")
    n = 0
    for r in records:
        if not isinstance(r, dict):
            continue
        code = canon_hex(r.get("code"))
        platform = str(r.get("platform") or "")
        if not code or not platform:
            m.skipped += 1
            continue
        controls = r.get("control") or []
        if not isinstance(controls, list):
            controls = [controls]
        scope = str(r.get("path") or f"{platform}/{r.get('node','')}/{r.get('model','')}")
        m.add(
            ("psa_re_routine", code, _psa_re_brand(platform), scope),
            {
                "name": clean_text(r.get("display_name_en")) or clean_text(r.get("name")),
                "description": clean_text(r.get("display_name_fr")),
                "ecu": f"{r.get('node','')}/{r.get('model','')}".strip("/"),
                "routine_id": clean_text(r.get("code")),
                "options": ",".join(str(c) for c in controls) or None,
                "brand": _psa_re_brand(platform),
                "extra": json_compact({
                    "format": "psa_re_routine",
                    "platform": platform,
                    "node": r.get("node"),
                    "model": r.get("model"),
                    "name": r.get("name"),
                    "display_name_en": r.get("display_name_en"),
                    "display_name_fr": r.get("display_name_fr"),
                    "control": controls,
                    "param_count": r.get("param_count"),
                    "result_count": r.get("result_count"),
                    "value_count": r.get("value_count"),
                    "test_count": r.get("test_count"),
                    "source_file": r.get("source_file"),
                    "license": "Apache-2.0",
                }),
            },
            source=rel,
            confidence="imported_unverified",
            license="Apache-2.0",
            tier="psa_re",
            priority=35,
        )
        n += 1
    reg.add(
        rel,
        kind="psa_re_diag_json",
        title="PSA-RE routines catalog",
        confidence="imported_unverified",
        license="Apache-2.0",
        records=n,
    )
    # Route PSA-RE ioctl actuator tests (0x2F/0x30) into routines with
    # category='actuator' (they previously only lived in dids_pids).
    ioctls_path = DATA / "stellantis/psa-re-parsed/diag/ioctls.json"
    if ioctls_path.is_file():
        ioctls_rel = relpath(ioctls_path)
        ioctls_data = read_json(ioctls_path)
        ioctls = ioctls_data.get("records") if isinstance(ioctls_data, dict) else ioctls_data
        ni = 0
        if isinstance(ioctls, list):
            for r in ioctls:
                if not isinstance(r, dict):
                    continue
                code = canon_hex(r.get("code"))
                platform = str(r.get("platform") or "")
                if not code or not platform:
                    continue
                controls = r.get("controls")
                opts = []
                if isinstance(controls, dict):
                    opts = sorted(str(k) for k in controls)
                scope = str(r.get("path") or f"{platform}/{r.get('node','')}/{r.get('model','')}")
                formula, unit = _psa_re_formula_unit(r)
                m.add(
                    ("psa_re_ioctl_routine", code, _psa_re_brand(platform), scope),
                    {
                        "name": clean_text(r.get("display_name_en")) or clean_text(r.get("name")),
                        "description": clean_text(r.get("display_name_fr")),
                        "ecu": f"{r.get('node','')}/{r.get('model','')}".strip("/"),
                        "routine_id": code,
                        "options": ",".join(opts) or None,
                        "procedure": formula,
                        "extra": json_compact({
                            "format": "psa_re_ioctl_routine",
                            "category": "actuator",
                            "service_id": "0x2F/0x30",
                            "actuator": True,
                            "platform": platform,
                            "node": r.get("node"),
                            "model": r.get("model"),
                            "name": r.get("name"),
                            "controls": controls or {},
                            "params": r.get("params") or {},
                            "results": r.get("results") or {},
                            "unit": unit,
                            "param_count": r.get("param_count"),
                            "result_count": r.get("result_count"),
                            "value_count": r.get("value_count"),
                            "test_count": r.get("test_count"),
                            "source_file": r.get("source_file"),
                            "license": "Apache-2.0",
                        }),
                    },
                    source=ioctls_rel,
                    confidence="imported_unverified",
                    license="Apache-2.0",
                    tier="psa_re",
                    priority=35,
                )
                ni += 1
        reg.add(
            ioctls_rel,
            kind="psa_re_diag_json",
            title="PSA-RE ioctls actuator catalog",
            confidence="imported_unverified",
            license="Apache-2.0",
            records=ni,
        )


def load_psa_re_ecus(m: RowMerger, reg: SourceRegistry) -> None:
    """PSA-RE ECU metadata (generated per-platform JSON, Apache-2.0)."""
    base = DATA / "stellantis/psa-re-parsed/ecu"
    if not base.is_dir():
        return
    for path in sorted(base.glob("*.json")):
        rel = relpath(path)
        data = read_json(path)
        ecus = data.get("ecus") if isinstance(data, dict) else data
        if not isinstance(ecus, list):
            raise BuildError(f"{rel}: expected ecus list")
        n = 0
        for e in ecus:
            if not isinstance(e, dict):
                continue
            platform = str(e.get("platform") or path.stem)
            ident = str(e.get("path") or f"{platform}/{e.get('node','')}/{e.get('model','')}").upper()
            if not ident:
                m.skipped += 1
                continue
            dn = e.get("display_name") or {}
            name = None
            if isinstance(dn, dict):
                name = clean_text(dn.get("en")) or clean_text(dn.get("fr"))
            addr = e.get("addressing") or []
            tx = rx = None
            if isinstance(addr, list) and addr and isinstance(addr[0], dict):
                tx = clean_text(addr[0].get("request_id"))
                rx = clean_text(addr[0].get("response_id"))
            protocols = e.get("protocols") or []
            cars = e.get("cars") or []
            variants = e.get("variants") or {}
            parts = []
            if isinstance(variants, dict):
                for v in variants.values():
                    if isinstance(v, dict):
                        for part in v.get("parts") or []:
                            if part and str(part) not in parts:
                                parts.append(str(part))
            m.add(
                ("psa_re_ecu", ident, _psa_re_brand(platform), platform),
                {
                    "name": name,
                    "brand": _psa_re_brand(platform),
                    "platform": platform,
                    "tx_id": tx,
                    "rx_id": rx,
                    "protocol": ",".join(str(p) for p in protocols) or None,
                    "vehicle": ",".join(str(c) for c in cars) or None,
                    "part_number": ",".join(parts) or None,
                    "keys": json_compact({
                        "node": e.get("node"),
                        "model": e.get("model"),
                        "display_name": dn,
                        "protocols": protocols,
                        "cars": cars,
                        "addressing": addr,
                        "services": e.get("services") or [],
                        "sessions": e.get("sessions") or [],
                        "resets": e.get("resets") or [],
                        "security_access": e.get("security_access") or [],
                        "identification": e.get("identification"),
                        "tester_present": e.get("tester_present"),
                        "variants_total": len(variants) if isinstance(variants, dict) else 0,
                        "parts_unique": len(parts),
                        "source_file": e.get("source_file"),
                        "license": "Apache-2.0",
                    }),
                    "extra": json_compact({
                        "format": "psa_re_ecu",
                        "node": e.get("node"),
                        "model": e.get("model"),
                        "display_name_fr": dn.get("fr") if isinstance(dn, dict) else None,
                        "source_file": e.get("source_file"),
                        "license": "Apache-2.0",
                    }),
                },
                source=rel,
                confidence="imported_unverified",
                license="Apache-2.0",
                tier="psa_re",
                priority=30,
            )
            n += 1
        reg.add(
            rel,
            kind="psa_re_ecu_json",
            title=f"PSA-RE ECU metadata ({path.stem})",
            confidence="imported_unverified",
            license="Apache-2.0",
            records=n,
        )


def load_beemuu_dids(m: RowMerger, reg: SourceRegistry) -> None:
    path = DATA / "staged/seedkey_and_routines/beemuu/src/js/signal_index.json"
    rel = relpath(path)
    data = read_json(path)
    profiles = data.get("profiles") if isinstance(data, dict) else None
    if not isinstance(profiles, list):
        raise BuildError(f"{rel}: missing profiles")
    n = 0
    for profile in profiles:
        if not isinstance(profile, dict):
            continue
        pid = profile.get("id") or ""
        for param in profile.get("param") or []:
            if not isinstance(param, dict):
                continue
            ident = norm_key(param.get("id"))
            if not ident:
                continue
            m.add(
                ("beemuu_signal", ident, "bmw", str(pid)),
                {
                    "name": param.get("label"),
                    "description": param.get("decode"),
                    "formula": param.get("query"),
                    "unit": param.get("unit"),
                    "min_value": clean_text(param.get("min")),
                    "max_value": clean_text(param.get("max")),
                    "extra": json_compact(
                        {
                            "format": "beemuu_signal",
                            "profile": pid,
                            "target": param.get("target"),
                            "decode": param.get("decode"),
                        }
                    ),
                },
                source=rel,
                confidence="forum_reported",
                license="GPL-3.0",
                tier="community",
                priority=35,
            )
            n += 1
    reg.add(rel, kind="beemuu_signal_index", title="BeeEmUu BMW signal index", confidence="forum_reported", license="GPL-3.0", records=n)

    path = DATA / "staged/seedkey_and_routines/beemuu/research/bmw_diag_dim04_uds_dids.md"
    rel = relpath(path)
    text = read_text(path)
    lines = text.splitlines()
    sections = []
    cur = None
    for line in lines:
        if line.startswith("## "):
            if cur:
                sections.append(cur)
            cur = {"heading": line[3:].strip(), "lines": []}
        elif cur is not None:
            cur["lines"].append(line)
    if cur:
        sections.append(cur)
    n = 0
    for sec in sections:
        match = re.match(r"^Verified DID:\s*did:([0-9A-Fa-f]{2,8})(?:\s*\(Target:\s*(0x[0-9A-Fa-f]+)\s*[—-]\s*([^)]*)\))?", sec["heading"])
        if not match:
            continue
        did = canonical_code(match.group(1))
        target = match.group(2) or ""
        target_name = (match.group(3) or "").strip()
        fields = {}
        for line in sec["lines"]:
            fm = re.match(r"^\*\*(.+?)\*\*:\s*(.*)$", line.strip())
            if fm:
                fields[fm.group(1).strip().lower()] = fm.group(2).strip()
        name = fields.get("parameter") or sec["heading"]
        m.add(
            ("beemuu_uds_did", did, "bmw", f"target:{target}:{target_name}"),
            {
                "name": name,
                "description": fields.get("decode"),
                "header": target,
                "formula": fields.get("decode"),
                "extra": json_compact(
                    {
                        "format": "beemuu_dim04_uds_did",
                        "heading": sec["heading"],
                        "year_coverage": fields.get("year coverage"),
                        "obdb_source": fields.get("obdb source"),
                        "confidence_note": fields.get("confidence"),
                    }
                ),
            },
            source=rel,
            confidence="forum_reported",
            license="GPL-3.0",
            tier="community",
            priority=35,
        )
        n += 1
    reg.add(rel, kind="beemuu_research_md", title="BeeEmUu BMW Dim04 UDS DID research", confidence="forum_reported", license="GPL-3.0", records=n)


WICAN_BRAND_PREFIXES = [
    ("hyundai", "hyundai"),
    ("kia", "kia"),
    ("genesis", "genesis"),
    ("ford", "ford"),
    ("lincoln", "lincoln"),
    ("toyota", "toyota"),
    ("lexus", "lexus"),
    ("honda", "honda"),
    ("acura", "acura"),
    ("bmw", "bmw"),
    ("mini", "mini"),
    ("volkswagen", "volkswagen"),
    ("vw", "volkswagen"),
    ("audi", "audi"),
    ("skoda", "skoda"),
    ("seat", "seat"),
    ("renault", "renault"),
    ("dacia", "dacia"),
    ("nissan", "nissan"),
    ("byd", "byd"),
    ("mg", "mg"),
    ("chery", "chery"),
    ("geely", "geely"),
    ("peugeot", "peugeot"),
    ("citroen", "citroen"),
    ("opel", "opel"),
    ("vauxhall", "opel"),
    ("fiat", "fiat"),
    ("jeep", "jeep"),
    ("alfa", "alfa_romeo"),
    ("mercedes", "mercedes"),
    ("benz", "mercedes"),
    ("mazda", "mazda"),
    ("mitsubishi", "mitsubishi"),
    ("subaru", "subaru"),
    ("suzuki", "suzuki"),
    ("volvo", "volvo"),
    ("tesla", "tesla"),
    ("porsche", "porsche"),
    ("chevrolet", "chevrolet"),
    ("gm", "gm"),
    ("gmc", "gmc"),
    ("cadillac", "cadillac"),
    ("dodge", "dodge"),
    ("chrysler", "chrysler"),
    ("ram", "ram"),
    ("lada", "lada"),
    ("togg", "togg"),
    ("isuzu", "isuzu"),
    ("daihatsu", "daihatsu"),
    ("ssangyong", "ssangyong"),
    ("byd", "byd"),
    ("ora", "ora"),
    ("gwm", "gwm"),
    ("haval", "haval"),
    ("tank", "tank"),
    ("baw", "baw"),
    ("jac", "jac"),
    ("dongfeng", "dongfeng"),
    ("changan", "changan"),
    ("hongqi", "hongqi"),
    ("xpeng", "xpeng"),
    ("nio", "nio"),
    ("li auto", "li_auto"),
    ("polestar", "polestar"),
    ("jaguar", "jaguar"),
    ("land rover", "land_rover"),
    ("landrover", "land_rover"),
    ("saab", "saab"),
    ("smart", "smart"),
    ("caterham", "caterham"),
    ("lotus", "lotus"),
]


def wican_brand_for_model(model: str | None) -> str:
    text = str(model or "").strip().lower()
    if not text:
        return "generic"
    for prefix, brand in WICAN_BRAND_PREFIXES:
        if text.startswith(prefix) or f" {prefix}" in text or f"_{prefix}" in text or f"-{prefix}" in text:
            return brand
    return "generic"


def load_wican_dids(m: RowMerger, reg: SourceRegistry) -> None:
    path = DATA / "global/meatpi-wican-fw/vehicle_profiles.json"
    rel = relpath(path)
    data = read_json(path)
    cars = data.get("cars") if isinstance(data, dict) else None
    if not isinstance(cars, list):
        raise BuildError(f"{rel}: missing cars list")
    n = 0
    for car in cars:
        if not isinstance(car, dict):
            continue
        model = car.get("car_model") or ""
        brand = wican_brand_for_model(model)
        for pid in car.get("pids") or []:
            if not isinstance(pid, dict):
                continue
            pid_code = pid.get("pid") or ""
            for param in pid.get("parameters") or []:
                if not isinstance(param, dict):
                    continue
                name = clean_text(param.get("name"))
                if not name:
                    continue
                m.add(
                    ("wican_param", norm_key(name), brand, f"wican:{model}|{pid_code}"),
                    {
                        "name": name,
                        "description": clean_text(param.get("class")),
                        "header": clean_text(pid_code),
                        "formula": clean_text(param.get("expression")),
                        "unit": clean_text(param.get("unit")),
                        "min_value": clean_text(param.get("min")),
                        "max_value": clean_text(param.get("max")),
                        "extra": json_compact(
                            {
                                "format": "wican_vehicle_profile",
                                "car_model": model,
                                "brand_inferred": brand,
                                "pid": pid_code,
                                "pid_init": pid.get("pid_init"),
                                "class": param.get("class"),
                                "type": param.get("type"),
                                "init": car.get("init"),
                            }
                        ),
                    },
                    source=rel,
                    confidence="imported_unverified",
                    license="GPL-3.0",
                    tier="wican",
                    priority=60,
                )
                n += 1
    reg.add(rel, kind="wican_vehicle_profiles_json", title="WiCAN vehicle profiles (90 vehicles)", confidence="imported_unverified", license="GPL-3.0", records=n)


def parse_torque_csv(
    m: RowMerger,
    reg: SourceRegistry,
    rel: str,
    *,
    kind: str,
    brand: str,
    scope_prefix: str,
    license: str,
    confidence: str = "imported_unverified",
    tier: str = "torque",
    priority: int = 50,
    title: str | None = None,
) -> int:
    path = ROOT / rel
    text = read_text(path).lstrip("\ufeff")
    try:
        reader = csv.DictReader(io.StringIO(text))
    except Exception:
        return 0
    if not reader.fieldnames:
        return 0
    mapping = {}
    for f in reader.fieldnames:
        cleaned = re.sub(r"\s+", "", str(f).strip().strip('"').lower())
        cleaned = cleaned.replace("minvalue", "minvalue").replace("maxvalue", "maxvalue")
        mapping[cleaned] = f
    def col(row, *names):
        for n in names:
            key = n.lower().replace(" ", "")
            f = mapping.get(key) or mapping.get(key.replace("_", ""))
            if f is not None and f in row:
                return row.get(f)
        return None
    # prefer exact keys
    name_col = mapping.get("name")
    pid_col = mapping.get("modeandpid") or mapping.get("pid")
    if not name_col or not pid_col:
        return 0
    n = 0
    skipped = 0
    for row in reader:
        name = clean_text(row.get(name_col))
        pid = canon_hex(row.get(pid_col))
        if not name or not pid or pid in ("-", "NA", "N/A"):
            skipped += 1
            continue
        short = clean_text(col(row, "shortname"))
        m.add(
            (kind, pid, brand, f"{scope_prefix}:{short or name}"),
            {
                "name": name,
                "description": short,
                "header": clean_text(col(row, "header")),
                "unit": clean_text(col(row, "units")),
                "formula": clean_text(col(row, "equation")),
                "min_value": clean_text(col(row, "minvalue")),
                "max_value": clean_text(col(row, "maxvalue")),
                "aliases": [short] if short else [],
                "extra": json_compact(
                    {
                        "format": "torque_pid_csv",
                        "file": Path(rel).name,
                        "scale": clean_text(col(row, "scale")),
                        "start_diagnostic": clean_text(col(row, "startdiagnostic")),
                        "stop_diagnostic": clean_text(col(row, "stopdiagnostic")),
                    }
                ),
            },
            source=rel,
            confidence=confidence,
            license=license,
            tier=tier,
            priority=priority,
        )
        n += 1
    m.skipped += skipped
    reg.add(rel, kind=kind + "_csv", title=title or f"Torque PID CSV {Path(rel).name}", confidence=confidence, license=license, records=n)
    return n


def load_torque_csvs(m: RowMerger, reg: SourceRegistry) -> None:
    specs = [
        ("data/staged/google_sheets/volvo_p3_pids.csv", "torque_pid", "volvo", "volvo_p3", "community_sheets"),
        ("data/staged/google_sheets/volvo_p3_pids__Книга_1.csv", "torque_pid", "volvo", "volvo_p3", "community_sheets"),
        ("data/hyundai/elantra-cn7-pids/CN7.csv", "torque_pid", "hyundai", "elantra_cn7", "torque"),
        ("data/toyota/pids/prius-gen1-torque/nhw11.csv", "torque_pid", "toyota", "prius_gen1", "torque"),
        ("data/toyota/pids/prius-gen2-torque/nhw20-metric.csv", "torque_pid", "toyota", "prius_gen2", "torque"),
        ("data/toyota/pids/prius-gen2-torque/nhw20-us.csv", "torque_pid", "toyota", "prius_gen2", "torque"),
        ("data/vag/mqb-simos-logs/exportedPIDs.csv", "torque_pid", "volkswagen", "mqb_simos", "torque"),
        ("data/ev/mg-ev-obd-pid/extendedpids/MG5 EV.csv", "torque_pid", "mg", "mg5_ev", "mg_ev"),
        ("data/ev/mg-ev-obd-pid/extendedpids/MG ZS EV.csv", "torque_pid", "mg", "mg_zs_ev", "mg_ev"),
        ("data/ev/mg-ev-obd-pid/extendedpids/MG ZS EV (Imperial).csv", "torque_pid", "mg", "mg_zs_ev_imperial", "mg_ev"),
        ("data/ev/mgzsev-uk-torque-pids/MGZSEV PIDs Ver2a.csv", "torque_pid", "mg", "mg_zs_ev_uk_v2a", "mg_zs_ev_uk"),
        ("data/ev/mgzsev-uk-torque-pids/MGZSEV PIDs Ver 3a.csv", "torque_pid", "mg", "mg_zs_ev_uk_v3a", "mg_zs_ev_uk"),
    ]
    for rel, kind, brand, scope, group in specs:
        path = ROOT / rel
        if not path.exists():
            continue
        lic = license_for(rel)
        parse_torque_csv(
            m,
            reg,
            rel,
            kind=kind,
            brand=brand,
            scope_prefix=f"{group}:{scope}",
            license=lic,
            tier=group,
            priority=50,
            title=f"{group} {path.name}",
        )


# ---------------------------------------------------------------------------
# Loaders: proxi_coding
# ---------------------------------------------------------------------------
def load_fiat_proxi(m: RowMerger, reg: SourceRegistry) -> None:
    parsed = DATA / "stellantis/fiat_tr/parsed"
    path = parsed / "fiat_proxi_bytes_verified.json"
    rel = relpath(path)
    data = read_json(path)
    n = 0
    for entry in data.get("bytes") or []:
        if not isinstance(entry, dict):
            continue
        byte_index = entry.get("byte_index")
        if byte_index is None:
            continue
        try:
            byte_i = int(byte_index)
        except Exception:
            byte_i = None
        platforms = entry.get("platforms") or []
        if isinstance(platforms, str):
            platforms = [platforms]
        conf = entry.get("confidence")
        if conf not in ALLOWED_CONFIDENCE:
            conf = "imported_unverified"
        m.add(
            ("proxi_byte", f"BYTE_{byte_i if byte_i is not None else byte_index}", "; ".join(str(p) for p in platforms) or "fiat", "fiat_tr"),
            {
                "brand": "fiat",
                "platform": "; ".join(str(p) for p in platforms) or "fiat",
                "byte_index": byte_i,
                "feature": entry.get("feature"),
                "values_json": json_compact(entry.get("values") or {}),
                "notes": entry.get("notes"),
                "extra": json_compact({"format": "fiat_proxi_verified", "byte_index": byte_index, "evidence_sources": entry.get("sources") or []}),
            },
            source=rel,
            confidence=conf,
            tier="proxi_verified",
            priority=5,
        )
        n += 1
    reg.add(rel, kind="fiat_proxi_json", title="Fiat PROXI bytes verified (16 sources)", confidence="multi_source_confirmed", records=n)

    path = parsed / "fiat_nuova_tipo_pdf_extracts.md"
    # registered with manuals loader; nothing here

    path = DATA / "stellantis/fiat_tr/forum_proxi_snippets.json"
    rel = relpath(path)
    snippets = read_json(path)
    n = 0
    if isinstance(snippets, list):
        for idx, item in enumerate(snippets):
            if isinstance(item, list) and len(item) >= 2:
                fname, txt = str(item[0]), str(item[1])
            elif isinstance(item, dict):
                fname, txt = str(item.get("file", "")), str(item.get("text", ""))
            else:
                continue
            m.add(
                ("proxi_evidence", f"FORUM_SNIPPET_{idx:03d}", "Fiat Tipo/Egea 356 forums", "forum_proxi_snippets"),
                {
                    "brand": "fiat",
                    "platform": "Fiat Tipo/Egea 356 forums",
                    "feature": txt[:500],
                    "values_json": json_compact({}),
                    "notes": f"{fname}: {txt}",
                    "extra": json_compact({"format": "forum_proxi_snippet", "file": fname}),
                },
                source=rel,
                confidence="forum_reported",
                tier="forum",
                priority=80,
            )
            n += 1
    reg.add(rel, kind="fiat_forum_proxi_json", title="Fiat forum PROXI snippets", confidence="forum_reported", records=n)

    path = DATA / "stellantis/fiat_tr/akhu_proxi_gist.txt"
    rel = relpath(path)
    text = read_text(path)
    m.add(
        ("proxi_evidence", "AKHU_PROXI_GIST", "Fiat Tipo/Egea 356", "akhu_gist"),
        {
            "brand": "fiat",
            "platform": "Fiat Tipo/Egea 356",
            "feature": text.splitlines()[0] if text.splitlines() else "Akhu PROXI gist",
            "values_json": json_compact({}),
            "notes": text,
            "extra": json_compact({"format": "akhu_proxi_gist", "chars": len(text)}),
        },
        source=rel,
        confidence="forum_reported",
        tier="forum",
        priority=80,
    )
    reg.add(rel, kind="fiat_proxi_gist_txt", title="Akhu PROXI gist", confidence="forum_reported", records=1)

    path = DATA / "staged/manuals_pipeline/parsed/vag_pq25_vcds_coding.json"
    rel = relpath(path)
    data = read_json(path)
    entries = data.get("entries") or []
    n = 0
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        component = str(entry.get("component") or "").strip()
        byte_v = entry.get("byte")
        bits = str(entry.get("bits") or "").strip()
        try:
            byte_i = int(byte_v)
        except Exception:
            byte_i = None
        ident = norm_key(f"{component}|BYTE {byte_i if byte_i is not None else byte_v}|BITS {bits}")
        m.add(
            ("vcds_coding", ident, component, "pq25"),
            {
                "brand": "vag",
                "platform": component,
                "byte_index": byte_i,
                "bit_mask": bits,
                "feature": entry.get("purpose"),
                "values_json": json_compact({}),
                "notes": entry.get("purpose"),
                "extra": json_compact({"format": "vag_pq25_vcds", "platforms": data.get("platforms") or []}),
            },
            source=rel,
            confidence="imported_unverified",
            tier="vcds_pq25",
            priority=20,
        )
        n += 1
    reg.add(rel, kind="vag_pq25_vcds_json", title="VAG PQ25 VCDS coding rules (39)", confidence="imported_unverified", records=n)


def collect_pypsadiag_fields(node, path: list[str], out: list[tuple[list[str], dict]]) -> None:
    if isinstance(node, dict):
        if "byte" in node and "mask" in node:
            out.append((path, node))
            return
        for k, v in node.items():
            collect_pypsadiag_fields(v, path + [str(k)], out)
    elif isinstance(node, list):
        for idx, v in enumerate(node):
            collect_pypsadiag_fields(v, path + [str(idx)], out)


def load_pypsadiag_proxi(m: RowMerger, reg: SourceRegistry) -> None:
    base = DATA / "stellantis/pypsadiag/json"
    for path in sorted(base.glob("*/*.json")):
        rel = relpath(path)
        data = read_json(path)
        if not isinstance(data, dict):
            continue
        module = path.parent.name
        fields: list[tuple[list[str], dict]] = []
        collect_pypsadiag_fields(data.get("zones") or {}, [], fields)
        n = 0
        for fpath, node in fields:
            if not fpath:
                continue
            field_key = fpath[-1]
            zone_id = fpath[0] if len(fpath) > 1 else ""
            ident = norm_key(field_key)
            if not ident:
                continue
            try:
                byte_i = int(node.get("byte"))
            except Exception:
                byte_i = None
            params = node.get("params")
            values = json_compact(params if params is not None else {})
            notes = (
                node.get("tooltip")
                or node.get("cfg_tooltip")
                or node.get("alt_name")
                or node.get("comment")
            )
            extra = {
                k: v
                for k, v in node.items()
                if k not in ("name", "byte", "mask", "tooltip", "alt_name", "params", "comment")
            }
            extra["format"] = "pypsadiag_telecoding_field"
            extra["zone_id"] = zone_id
            extra["file"] = path.name
            extra["path"] = "/".join(fpath)
            m.add(
                ("telecoding_field", ident, module, f"{path.parent.name}/{path.name}|{zone_id}|{'/'.join(fpath)}"),
                {
                    "brand": "stellantis",
                    "platform": module,
                    "byte_index": byte_i,
                    "bit_mask": clean_text(node.get("mask")),
                    "feature": node.get("name") or field_key,
                    "values_json": values,
                    "notes": notes,
                    "extra": json_compact(extra),
                },
                source=rel,
                confidence="imported_unverified",
                license="GPL-2.0",
                tier="telecoding",
                priority=30,
            )
            n += 1
        reg.add(rel, kind="pypsadiag_ecu_json", title=f"PyPSADiag telecoding fields {path.name}", confidence="imported_unverified", license="GPL-2.0", records=n)


def load_delphi_proxi(m: RowMerger, reg: SourceRegistry) -> None:
    for path, data in delphi_brand_catalog_paths():
        rel = relpath(path)
        mk = data.get("manufacturer_key") or ""
        brand = norm_brand(mk)
        display = data.get("display_name") or mk
        entries = data.get("coding_blocks") or []
        n = 0
        for entry in entries:
            if not isinstance(entry, dict):
                continue
            did = canon_hex(entry.get("did"))
            name = entry.get("name")
            ident = norm_key(f"{did}:{name}")
            if not ident:
                continue
            verified = bool(entry.get("verified"))
            m.add(
                ("coding_block", ident, display, str(entry.get("ecu_address") or "")),
                {
                    "brand": brand,
                    "platform": display,
                    "feature": name,
                    "values_json": json_compact(entry.get("fields") or []),
                    "notes": entry.get("description"),
                    "extra": json_compact(
                        {
                            "format": "erdesigns_coding_block",
                            "catalog": path.name,
                            "did": did,
                            "ecu_address": entry.get("ecu_address"),
                            "payload_size": entry.get("payload_size"),
                            "entry_source": entry.get("source"),
                            "verified": verified,
                        }
                    ),
                },
                source=rel,
                confidence="multi_source_confirmed" if verified else "imported_unverified",
                license=license_for_entry(rel, str(entry.get("source") or data.get("default_source") or "")),
                tier="verified" if verified else "unverified",
                priority=30,
            )
            n += 1
        if n:
            reg.add(rel, kind="delphi_brand_catalog", title=f"Delphi-OBD {display} catalog", confidence="imported_unverified", records=n)


# ---------------------------------------------------------------------------
# Loaders: ecus
# ---------------------------------------------------------------------------
def load_fiat_ecus(m: RowMerger, reg: SourceRegistry) -> None:
    path = DATA / "stellantis/fiat_tr/parsed/marelli_kalkofen_ecus.txt"
    rel = relpath(path)
    lines = [line.strip() for line in read_text(path).splitlines() if line.strip()]
    n = 0
    marelli_brand_tokens = (
        ("PEUGEOT", "peugeot"), ("CITROEN", "citroen"), ("LANCIA", "lancia"),
        ("RENAULT", "renault"), ("ALFA", "alfaromeo"), ("JEEP", "jeep"),
        ("ABARTH", "abarth"), ("FIAT", "fiat"),
    )
    for raw in lines:
        line = re.sub(r"\s+", " ", raw).strip()
        part_match = re.search(r"\b(\d{12})\b", line)
        part = part_match.group(1) if part_match else None
        ecu_tokens = re.findall(r"\b(?:MJD[0-9A-Z]+|IAW[0-9A-Z./]+)\b", line.upper())
        ecu = ecu_tokens[-1] if ecu_tokens else None
        name = ecu or line[:200]
        upper_line = line.upper()
        line_brand = next(
            (b for tok, b in marelli_brand_tokens if tok in upper_line),
            "fiat",
        )
        m.add(
            ("marelli_catalog", norm_key(line), line_brand, "magneti_marelli_kalkofen"),
            {
                "name": name,
                "platform": "Magneti Marelli MJD/IAW (kalkofen 2010-11)",
                "part_number": part,
                "extra": json_compact({"format": "marelli_kalkofen_line", "raw_line": line, "ecus_found": ecu_tokens}),
            },
            source=rel,
            confidence="imported_unverified",
            tier="catalog_line",
            priority=50,
        )
        n += 1
    reg.add(rel, kind="fiat_marelli_txt", title="Magneti Marelli MJD/IAW catalog extracts (541 lines)", confidence="imported_unverified", records=n)

    path = DATA / "stellantis/fiat_tr/dpf-monitor/compatibile_ecu.txt"
    rel = relpath(path)
    lines = [line.strip() for line in read_text(path).splitlines() if line.strip()]
    n = 0
    skipped = 0
    for line in lines:
        if line.lower().startswith("bosch edc16c39"):
            skipped += 1
            continue
        if "," not in line:
            skipped += 1
            continue
        brand = norm_brand(line.split(",", 1)[0])
        m.add(
            ("edc16_compat", norm_key(line), brand, "bosch_edc16c39"),
            {
                "name": line,
                "engine": "Bosch EDC16C39 CF4/EOBD 1.9/2.4",
                "platform": "Bosch EDC16C39",
                "extra": json_compact({"format": "edc16_compatibility_line", "raw_line": line}),
            },
            source=rel,
            confidence="imported_unverified",
            tier="compatibility",
            priority=50,
        )
        n += 1
    m.skipped += skipped
    reg.add(rel, kind="fiat_edc16_compat_txt", title="Bosch EDC16C39 compatible ECU list", confidence="imported_unverified", records=n)


def load_delphi_ecus(m: RowMerger, reg: SourceRegistry) -> None:
    for path, data in delphi_brand_catalog_paths():
        rel = relpath(path)
        mk = data.get("manufacturer_key") or ""
        brand = norm_brand(mk)
        display = data.get("display_name") or mk
        n = 0
        for entry in data.get("ecus") or []:
            if not isinstance(entry, dict):
                continue
            raw_name = str(entry.get("name") or "").strip()
            address = str(entry.get("address") or "").strip()
            if not raw_name and not address:
                continue
            ident = norm_key(f"{raw_name}@{address}")
            m.add(
                ("delphi_ecu", ident, brand, "catalog"),
                {
                    "name": entry.get("common_name") or raw_name,
                    "platform": display,
                    "tx_id": address or None,
                    "extra": json_compact(
                        {
                            "format": "erdesigns_ecu",
                            "catalog": path.name,
                            "address": address,
                            "raw_name": raw_name,
                            "common_name": entry.get("common_name"),
                        }
                    ),
                },
                source=rel,
                confidence="imported_unverified",
                license=license_for(rel),
                tier="catalog",
                priority=30,
            )
            n += 1
        if n:
            reg.add(rel, kind="delphi_brand_catalog", title=f"Delphi-OBD {display} catalog", confidence="imported_unverified", records=n)


def load_pypsadiag_ecus(m: RowMerger, reg: SourceRegistry) -> None:
    base = DATA / "stellantis/pypsadiag/json"
    for path in sorted(base.glob("*/*.json")):
        rel = relpath(path)
        data = read_json(path)
        if not isinstance(data, dict):
            continue
        module = path.parent.name
        raw_name = clean_text(data.get("name")) or path.stem
        ident = norm_key(raw_name)
        if not ident:
            continue
        keys = data.get("keys")
        m.add(
            ("pypsadiag_ecu", ident, "stellantis", f"{module}/{path.name}"),
            {
                "name": raw_name,
                "platform": module,
                "tx_id": clean_text(data.get("tx_id")),
                "rx_id": clean_text(data.get("rx_id")),
                "protocol": clean_text(data.get("protocol")),
                "keys": json_compact(keys if keys is not None else {}),
                "extra": json_compact(
                    {
                        "format": "pypsadiag_ecu_json",
                        "file": rel,
                        "dtc_lookup": data.get("dtc_lookup"),
                        "key_type": data.get("key_type"),
                        "coding": data.get("coding"),
                        "errors": data.get("errors"),
                        "zone_count": len(data.get("zones") or {}) if isinstance(data.get("zones"), dict) else 0,
                        "tabs": data.get("tabs"),
                    }
                ),
            },
            source=rel,
            confidence="imported_unverified",
            license="GPL-2.0",
            tier="pypsadiag",
            priority=30,
        )
        reg.add(rel, kind="pypsadiag_ecu_json", title=f"PyPSADiag ECU {raw_name}", confidence="imported_unverified", license="GPL-2.0", records=1)


def load_renault_ecus(m: RowMerger, reg: SourceRegistry) -> None:
    spring = DATA / "renault/canze-plus/app/src/main/assets/Spring"
    path = spring / "_Ecus.csv"
    rel = relpath(path)
    n = 0
    skipped = 0
    for raw in read_text(path).splitlines():
        line = raw.lstrip("\ufeff").strip()
        if not line or line.startswith("#"):
            continue
        try:
            fields = next(csv.reader([line]))
        except Exception:
            skipped += 1
            continue
        if len(fields) != 10:
            skipped += 1
            continue
        name, renault_id, net, from_id, to_id, mnemonic, alias_raw, get_dtc, start_diag, session_req = fields
        if not name.strip() or not mnemonic.strip():
            skipped += 1
            continue
        aliases = []
        if alias_raw.strip() and alias_raw.strip() != "-":
            aliases = [x.strip() for x in alias_raw.split(";") if x.strip() and x.strip() != "-"]
        m.add(
            ("canze_spring_ecu", norm_key(mnemonic), "dacia", "spring"),
            {
                "name": name.strip(),
                "platform": "CanZE Spring",
                "vehicle": "Dacia Spring",
                "tx_id": from_id.strip(),
                "rx_id": to_id.strip(),
                "protocol": "CAN",
                "aliases": aliases,
                "extra": json_compact(
                    {
                        "format": "canze_spring_ecu",
                        "renault_id": renault_id.strip(),
                        "network": net.strip(),
                        "networks": [x.strip() for x in net.split(";") if x.strip()],
                        "get_dtc_response_ids": [x.strip() for x in get_dtc.split(";") if x.strip()],
                        "start_diag": start_diag.strip(),
                        "session_required": session_req.strip(),
                    }
                ),
            },
            source=rel,
            confidence="imported_unverified",
            license=license_for(rel),
            tier="canze_spring",
            priority=40,
        )
        n += 1
    m.skipped += skipped
    reg.add(rel, kind="canze_spring_ecus_csv", title="CanZE Spring ECUs", confidence="imported_unverified", license=license_for(rel), records=n)

    path = DATA / "renault/renault-5-e-tech-obd/data/ecus.csv"
    rel = relpath(path)
    text = read_text(path).lstrip("\ufeff")
    reader = csv.DictReader(io.StringIO(text))
    n = 0
    for row in reader:
        request_id = (row.get("request_id") or "").strip().upper()
        response_id = (row.get("response_id") or "").strip().upper()
        address = (row.get("renault_address") or "").strip().upper()
        func_en = clean_text(row.get("function_en"))
        if not request_id and not address:
            continue
        ident = norm_key(f"{address}:{request_id}")
        m.add(
            ("renault_r5_ecu", ident, "renault", "renault-5-e-tech"),
            {
                "name": func_en or clean_text(row.get("ddt_acronym")) or ident,
                "platform": "Renault 5 E-Tech",
                "vehicle": "Renault 5 E-Tech",
                "tx_id": request_id,
                "rx_id": response_id,
                "protocol": "UDS" if "18DA" in request_id else "CAN",
                "part_number": clean_text(row.get("part_number_f187")),
                "aliases": [x for x in [clean_text(row.get("ddt_acronym")), clean_text(row.get("function_fr"))] if x],
                "extra": json_compact(
                    {
                        "format": "renault_r5_ecu",
                        "bus": row.get("bus"),
                        "function_en": row.get("function_en"),
                        "function_fr": row.get("function_fr"),
                        "ddt_acronym": row.get("ddt_acronym"),
                        "supplier": row.get("supplier"),
                        "network_name_f011": row.get("network_name_f011"),
                        "software_number_f188": row.get("software_number_f188"),
                        "hardware_number_f191": row.get("hardware_number_f191"),
                        "vdiag_f1a0": row.get("vdiag_f1a0"),
                        "readable_dids": row.get("readable_dids"),
                        "confidence": row.get("confidence"),
                    }
                ),
            },
            source=rel,
            confidence="imported_unverified",
            license="CC-BY-SA-4.0",
            tier="renault_r5",
            priority=25,
        )
        n += 1
    reg.add(rel, kind="renault_r5_ecus_csv", title="Renault 5 E-Tech ECUs", confidence="imported_unverified", license="CC-BY-SA-4.0", records=n)


def load_wican_ecus(m: RowMerger, reg: SourceRegistry) -> None:
    path = DATA / "global/meatpi-wican-fw/vehicle_profiles.json"
    rel = relpath(path)
    data = read_json(path)
    cars = data.get("cars") if isinstance(data, dict) else []
    n = 0
    for car in cars or []:
        if not isinstance(car, dict):
            continue
        model = clean_text(car.get("car_model"))
        if not model:
            continue
        pids = car.get("pids") or []
        params = sum(len(p.get("parameters") or []) for p in pids if isinstance(p, dict))
        brand = wican_brand_for_model(model)
        m.add(
            ("wican_vehicle", norm_key(model), brand, "wican"),
            {
                "name": model,
                "platform": "WiCAN",
                "vehicle": model,
                "extra": json_compact({"format": "wican_vehicle_profile", "init": car.get("init"), "pid_count": len(pids), "param_count": params, "brand_inferred": brand}),
            },
            source=rel,
            confidence="imported_unverified",
            license="GPL-3.0",
            tier="wican",
            priority=40,
        )
        n += 1
    reg.add(rel, kind="wican_vehicle_profiles_json", title="WiCAN vehicle profiles", confidence="imported_unverified", license="GPL-3.0", records=n)


def load_beemuu_ecus(m: RowMerger, reg: SourceRegistry) -> None:
    path = DATA / "staged/seedkey_and_routines/beemuu/src/js/signal_index.json"
    rel = relpath(path)
    data = read_json(path)
    profiles = data.get("profiles") if isinstance(data, dict) else []
    n = 0
    for profile in profiles or []:
        if not isinstance(profile, dict):
            continue
        pid = clean_text(profile.get("id"))
        if not pid:
            continue
        params = profile.get("param") or []
        m.add(
            ("beemuu_profile", norm_key(pid), "bmw", "beemuu"),
            {
                "name": profile.get("label"),
                "platform": "BeeEmUu",
                "vehicle": "BMW",
                "extra": json_compact({"format": "beemuu_signal_profile", "param_count": len(params)}),
            },
            source=rel,
            confidence="forum_reported",
            license="GPL-3.0",
            tier="community",
            priority=40,
        )
        n += 1
    reg.add(rel, kind="beemuu_signal_index", title="BeeEmUu BMW signal profiles", confidence="forum_reported", license="GPL-3.0", records=n)


# ---------------------------------------------------------------------------
# Loaders: seedkey_refs
# ---------------------------------------------------------------------------
UNLOCKECU_PROVIDER_BRANDS = {
    "HondaAlgo1": "honda",
    "SubaruSecurityAccess2018CY1": "subaru",
    "SecurityAlgorithmRenault": "renault",
    "RenaultRadio": "renault",
    "HyundaiSIMKAlgo": "hyundai",
    "NetaAlgo1": "neta",
}

UNLOCKECU_ALGO_BRANDS = {
    "HondaAlgo1": "honda",
    "SubaruSecurityAccess2018CY1": "subaru",
    "RenaultRadio": "renault",
    "SecurityAlgorithmRenault": "renault",
    "HyundaiSIMKAlgo": "hyundai",
    "NetaAlgo1": "neta",
    "VolkswagenSA2": "volkswagen",
    "DaimlerStandardSecurityAlgo": "mercedes",
    "DaimlerStandardSecurityAlgoMod": "mercedes",
    "DaimlerStandardSecurityAlgoRefG": "mercedes",
}


def _unlockecu_provider_brand(provider: str) -> str:
    return UNLOCKECU_PROVIDER_BRANDS.get(str(provider or "").strip(), "mercedes")


def _unlockecu_algo_brand(stem: str) -> str:
    return UNLOCKECU_ALGO_BRANDS.get(str(stem or "").strip(), "generic")


def load_seedkey_refs(m: RowMerger, reg: SourceRegistry) -> None:
    path = DATA / "staged/seedkey_and_routines/unlock-ecu/UnlockECU/db.json"
    rel = relpath(path)
    rows = read_json(path)
    if not isinstance(rows, list):
        raise BuildError(f"{rel}: expected list")
    groups: dict[tuple[str, str, str], list[dict]] = {}
    for row in rows:
        if not isinstance(row, dict):
            continue
        name = norm_key(row.get("EcuName"))
        if not name:
            continue
        provider = str(row.get("Provider") or "")
        access = "" if row.get("AccessLevel") is None else str(row.get("AccessLevel"))
        groups.setdefault((name, provider, access), []).append(row)
    for (name, provider, access), variants in sorted(groups.items()):
        variants_sorted = sorted(variants, key=lambda r: str(r.get("Origin") or ""))
        first = variants_sorted[0]
        aliases = set()
        for r in variants_sorted:
            for a in r.get("Aliases") or []:
                if str(a).strip():
                    aliases.add(str(a).strip())
        extra = {"format": "unlockecu_db", "origin": first.get("Origin")}
        if len(variants_sorted) > 1:
            extra["variants"] = [
                {
                    "origin": r.get("Origin"),
                    "parameters": r.get("Parameters") or [],
                    "seed_length": r.get("SeedLength"),
                    "key_length": r.get("KeyLength"),
                }
                for r in variants_sorted
            ]
        m.add(
            ("unlockecu_ecu", name, provider, access),
            {
                "name": first.get("EcuName"),
                "brand": _unlockecu_provider_brand(provider),
                "provider": provider,
                "access_level": access or None,
                "seed_length": first.get("SeedLength"),
                "key_length": first.get("KeyLength"),
                "keys": json_compact(first.get("Parameters") or []),
                "aliases": sorted(aliases),
                "extra": json_compact(extra),
            },
            source=rel,
            confidence="imported_unverified",
            license="MIT",
            tier="unlockecu",
            priority=10,
        )
    reg.add(rel, kind="unlockecu_db_json", title="UnlockECU db.json (3039 entries, 2634 merged)", confidence="imported_unverified", license="MIT", records=len(rows))

    sec_dir = DATA / "staged/seedkey_and_routines/unlock-ecu/UnlockECU/UnlockECU/Security"
    for path in sorted(sec_dir.glob("*.cs")):
        rel = relpath(path)
        stem = path.stem
        m.add(
            ("unlockecu_algorithm", norm_key(stem), "UnlockECU", ""),
            {
                "name": stem,
                "brand": _unlockecu_algo_brand(stem),
                "provider": "UnlockECU",
                "keys": json_compact([]),
                "extra": json_compact({"format": "unlockecu_security_cs", "file": rel}),
            },
            source=rel,
            confidence="imported_unverified",
            license="MIT",
            tier="unlockecu",
            priority=10,
        )
        reg.add(rel, kind="unlockecu_security_cs", title=f"UnlockECU Security algorithm {stem}", confidence="imported_unverified", license="MIT", records=1)

    path = DATA / "staged/seedkey_and_routines/psa-seedkey-algorithm/ECU_KEYS.md"
    rel = relpath(path)
    text = read_text(path)
    section = ""
    n = 0
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("#"):
            section = stripped.lstrip("#").strip()
            continue
        if not stripped.startswith("|"):
            continue
        cells = [c.strip() for c in stripped.strip("|").split("|")]
        if len(cells) < 2:
            continue
        ecu, key = cells[0], cells[1]
        if not ecu or not key:
            continue
        if ecu.upper() == "ECU" or key.upper() == "KEY" or set(ecu) <= {"-", ":", " "}:
            continue
        keys_list = [k.strip() for k in re.split(r"[/,]", key) if k.strip()]
        m.add(
            ("psa_ecu_key", norm_key(ecu), "psa-seedkey-algorithm", norm_key(section)),
            {
                "name": ecu,
                "provider": "psa-seedkey-algorithm",
                "brand": "psa",
                "keys": json_compact(keys_list or [key]),
                "extra": json_compact({"format": "psa_ecu_keys_md", "section": section, "raw_key": key}),
            },
            source=rel,
            confidence="imported_unverified",
            license="GPL-3.0",
            tier="psa_ecu_keys",
            priority=20,
        )
        n += 1
    reg.add(rel, kind="psa_ecu_keys_md", title="PSA ECU_KEYS.md", confidence="imported_unverified", license="GPL-3.0", records=n)

    path = DATA / "staged/seedkey_and_routines/ford_seedkey_jjtech_gist.py"
    rel = relpath(path)
    m.add(
        ("seedkey_reference", "FORD_SEEDKEY_JJTECH_GIST", "JJTech0130", ""),
        {
            "name": "Ford JJTech seed-key gist (legacy LFSR + HMAC-SHA1)",
            "brand": "ford",
            "provider": "JJTech0130",
            "keys": json_compact([]),
            "extra": json_compact({"format": "ford_seedkey_gist", "file": rel}),
        },
        source=rel,
        confidence="imported_unverified",
        license=license_for(rel),
        tier="reference",
        priority=20,
    )
    reg.add(rel, kind="seedkey_reference_py", title="Ford JJTech seed-key gist", confidence="imported_unverified", records=1)

    kp_base = DATA / "global/erdesigns-delphi-obd/catalogs"
    for path in sorted(kp_base.glob("key-platforms-*.json")):
        rel = relpath(path)
        data = read_json(path)
        brand = norm_brand(path.stem[len("key-platforms-") :])
        entries = data.get("entries") or []
        n = 0
        for entry in entries:
            if not isinstance(entry, dict):
                continue
            chassis = clean_text(entry.get("chassis_key")) or clean_text(entry.get("platform_key"))
            if not chassis:
                continue
            m.add(
                ("key_platform", norm_key(chassis), brand, ""),
                {
                    "name": entry.get("display_name") or chassis,
                    "provider": "key-platforms",
                    "access_level": clean_text(entry.get("access")),
                    "brand": brand,
                    "keys": json_compact([]),
                    "extra": json_compact({"format": "erdesigns_key_platform", "notes": entry.get("notes"), "access": entry.get("access")}),
                },
                source=rel,
                confidence="imported_unverified",
                license=license_for(rel),
                tier="key_platform",
                priority=20,
            )
            n += 1
        reg.add(rel, kind="delphi_key_platforms", title=f"Key platforms {brand}", confidence="imported_unverified", records=n)


# ---------------------------------------------------------------------------
# Loaders: routines
# ---------------------------------------------------------------------------
def load_routines(m: RowMerger, reg: SourceRegistry) -> None:
    # Fiat EDC16C39 manual service procedure text
    path = DATA / "staged/manuals_pipeline/parsed/fiat_ducato_edc16c39_manual.json"
    rel = relpath(path)
    data = read_json(path)
    proc = data.get("service_commands_extract")
    if proc:
        m.add(
            ("manual_service_procedure", "FIAT_EDC16C39_SERVICE_COMMANDS", "fiat", "edc16c39"),
            {
                "name": "Fiat Ducato EDC16C39 service commands",
                "description": "Teach-in reset / injector codes / lambda sensor procedures",
                "procedure": proc,
                "extra": json_compact({"format": "fiat_edc16c39_manual_service", "ecu": data.get("ecu"), "manual_source": data.get("source")}),
            },
            source=rel,
            confidence="oem_manual",
            tier="manual",
            priority=5,
        )
        reg.add(rel, kind="fiat_edc16c39_manual_json", title="Fiat Ducato EDC16C39 manual service commands", confidence="oem_manual", records=1)

    for path, data in delphi_brand_catalog_paths():
        rel = relpath(path)
        mk = data.get("manufacturer_key") or ""
        brand = norm_brand(mk)
        display = data.get("display_name") or mk
        n = 0
        for entry in data.get("routines") or []:
            if not isinstance(entry, dict):
                continue
            rid = canon_hex(entry.get("id"))
            name = entry.get("name")
            ident = rid or norm_key(name)
            if not ident:
                continue
            verified = bool(entry.get("verified"))
            src_txt = str(entry.get("source") or data.get("default_source") or "")
            m.add(
                ("uds_routine", ident, brand, str(entry.get("ecu_address") or "")),
                {
                    "name": name,
                    "description": entry.get("description"),
                    "ecu": entry.get("ecu_address"),
                    "routine_id": entry.get("id"),
                    "options": None,
                    "brand": brand,
                    "extra": json_compact(
                        {
                            "format": "erdesigns_routine",
                            "catalog": path.name,
                            "display_name": display,
                            "entry_source": entry.get("source") or data.get("default_source"),
                            "verified": verified,
                        }
                    ),
                },
                source=rel,
                confidence="multi_source_confirmed" if verified else "imported_unverified",
                license=license_for_entry(rel, src_txt),
                tier="verified" if verified else "unverified",
                priority=30,
            )
            n += 1
        for entry in data.get("actuator_tests") or []:
            if not isinstance(entry, dict):
                continue
            rid = canon_hex(entry.get("id"))
            name = entry.get("name")
            ident = rid or norm_key(name)
            if not ident:
                continue
            m.add(
                ("actuator_test", ident, brand, str(entry.get("ecu_address") or "")),
                {
                    "name": name,
                    "description": entry.get("description"),
                    "ecu": entry.get("ecu_address"),
                    "routine_id": entry.get("id"),
                    "options": entry.get("response_label"),
                    "brand": brand,
                    "extra": json_compact(
                        {
                            "format": "erdesigns_actuator_test",
                            "catalog": path.name,
                            "display_name": display,
                            "duration_ms": entry.get("duration_ms"),
                            "safety_warning": entry.get("safety_warning"),
                            "response_kind": entry.get("response_kind"),
                        }
                    ),
                },
                source=rel,
                confidence="imported_unverified",
                license=license_for_entry(rel, str(entry.get("source") or data.get("default_source") or "")),
                tier="unverified",
                priority=30,
            )
            n += 1
        if n:
            reg.add(rel, kind="delphi_brand_catalog", title=f"Delphi-OBD {display} catalog", confidence="imported_unverified", records=n)

    base = DATA / "global/erdesigns-delphi-obd/catalogs"
    path = base / "service-routines.json"
    rel = relpath(path)
    data = read_json(path)
    entries = data.get("entries") or []
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        key = clean_text(entry.get("key"))
        if not key:
            continue
        applicability = entry.get("applicability")
        raw_apps = [p.strip() for p in str(applicability or "").split(",") if p.strip()]
        app_brands = []
        for part in raw_apps:
            nb = norm_brand(part)
            if nb != "generic" and nb not in app_brands:
                app_brands.append(nb)
        if len(app_brands) <= 1:
            sr_brand = app_brands[0] if app_brands else "generic"
        else:
            # Applicability spans multiple makes; keep the row generic instead
            # of concatenating brand slugs (e.g. vwaudibmwmercedes).
            sr_brand = "generic"
        m.add(
            ("service_routine", norm_key(key), sr_brand, "workshop"),
            {
                "name": entry.get("display_name") or key,
                "description": " | ".join(
                    x for x in [clean_text(entry.get("pre_conditions")), clean_text(entry.get("post_conditions"))] if x
                )
                or None,
                "routine_id": entry.get("routine_identifier"),
                "options": entry.get("option_record_hex"),
                "procedure": entry.get("citation"),
                "brand": sr_brand,
                "applicability_brands": app_brands,
                "extra": json_compact({"format": "erdesigns_service_routine", **entry}),
            },
            source=rel,
            confidence="imported_unverified",
            license=license_for(rel),
            tier=clean_text(entry.get("category")),
            priority=25,
        )
    reg.add(rel, kind="delphi_service_routines", title="Workshop service routines catalog", confidence="imported_unverified", records=len(entries))

    path = base / "uds/routines-generic.json"
    rel = relpath(path)
    data = read_json(path)
    entries = data.get("entries") or []
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        rid = canon_hex(entry.get("rid"))
        if not rid:
            continue
        m.add(
            ("uds_generic_routine", rid, "generic", "uds"),
            {
                "name": entry.get("name"),
                "description": entry.get("notes"),
                "routine_id": entry.get("rid"),
                "brand": "generic",
                "extra": json_compact({"format": "uds_generic_routine", "category": entry.get("category"), "source": data.get("source")}),
            },
            source=rel,
            confidence="imported_unverified",
            license=license_for(rel),
            tier="uds_generic",
            priority=25,
        )
    reg.add(rel, kind="delphi_uds_routines", title="Generic UDS routines", confidence="imported_unverified", records=len(entries))


# ---------------------------------------------------------------------------
# Loaders: can_messages / manuals / translations / wmi
# ---------------------------------------------------------------------------
def load_can_messages(m: RowMerger, reg: SourceRegistry) -> None:
    docs = [
        ("data/stellantis/fiat_tr/ducato-x250-tr/docs/CAN_MESSAGES.md", "Ducato X250 (2009)"),
        ("data/stellantis/fiat_tr/ducato-2023-tr/docs/CAN_MESSAGES.md", "Ducato (2023)"),
    ]
    for rel, vehicle in docs:
        text = read_text(ROOT / rel)
        sections: list[dict] = []
        cur = None
        for line in text.splitlines():
            if line.startswith("## "):
                if cur is not None:
                    sections.append(cur)
                cur = {"heading": line[3:].strip(), "lines": []}
            elif cur is not None:
                cur["lines"].append(line)
        if cur is not None:
            sections.append(cur)
        n = 0
        for sec in sections:
            heading = sec["heading"]
            content = heading + "\n" + "\n".join(sec["lines"]).strip()
            frame_match = re.match(r"^([0-9A-Fa-f]{2,8})(?:\s|$)", heading)
            if frame_match:
                ident = frame_match.group(1).upper()
                kind = "can_frame"
                name = heading
            else:
                ident = norm_key(heading)
                kind = "can_reference"
                name = heading
            m.add(
                (kind, ident, norm_key(vehicle)),
                {
                    "name": name,
                    "bus": "CAN",
                    "content": content.strip(),
                    "brand": "fiat",
                    "vehicle": vehicle,
                    "fields_json": json_compact({}),
                    "extra": json_compact({"format": "fiat_can_messages_md", "vehicle": vehicle, "heading": heading}),
                },
                source=rel,
                confidence="forum_reported",
                license=license_for(rel),
                tier="bench_observed",
                priority=20,
            )
            n += 1
        reg.add(rel, kind="fiat_can_messages_md", title=f"{vehicle} CAN message reference", confidence="forum_reported", records=n)

    # fiatcan trace summaries (non-decoded .log files)
    for path in sorted((DATA / "stellantis/fiat_tr/fiatcan/Traces").glob("*.log")):
        if path.name.endswith(".decoded.log"):
            continue
        rel = relpath(path)
        counts: dict[str, int] = {}
        total = 0
        for line in read_text(path).splitlines():
            match = re.search(r"\bcan\d+\s+([0-9A-Fa-f]+)#", line)
            if not match:
                continue
            total += 1
            cid = match.group(1).upper()
            counts[cid] = counts.get(cid, 0) + 1
        top = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))[:15]
        m.add(
            ("fiatcan_trace", norm_key(path.stem), "fiatcan_traces"),
            {
                "name": path.stem,
                "bus": "CAN",
                "content": f"frames={total} unique_ids={len(counts)} top={top}",
                "brand": "fiat",
                "vehicle": "Fiat Doblo 263 / Punto / Panda / Qubo (fiatcan)",
                "fields_json": json_compact({"frame_count": total, "unique_ids": len(counts)}),
                "extra": json_compact({"format": "fiatcan_log_summary", "file": rel, "top_ids": top, "all_ids": sorted(counts)}),
            },
            source=rel,
            confidence="imported_unverified",
            license=license_for(rel),
            tier="trace_summary",
            priority=40,
        )
        reg.add(rel, kind="fiatcan_trace_log", title=f"fiatcan trace {path.name}", confidence="imported_unverified", records=1)

    # Community spreadsheet summaries (WP9 community_sheets corpus)
    sheet_base = DATA / "staged/google_sheets"
    for path in sorted(sheet_base.glob("*.csv")):
        rel = relpath(path)
        text = read_text(path)
        rows = []
        row_count = 0
        try:
            reader = csv.reader(io.StringIO(text))
            header = next(reader, [])
            for row in reader:
                row_count += 1
                if len(rows) < 5:
                    rows.append(row)
        except Exception:
            header = []
        content = " | ".join(header) + "\n" + "\n".join(" | ".join(r[:12]) for r in rows)
        m.add(
            ("sheet_tab", norm_key(path.stem), "community_sheets"),
            {
                "name": path.name,
                "bus": "CAN",
                "content": content.strip(),
                "brand": "generic",
                "vehicle": None,
                "fields_json": json_compact({"columns": header}),
                "extra": json_compact(
                    {
                        "format": "google_sheets_csv_summary",
                        "file": rel,
                        "row_count": row_count,
                        "columns": header,
                        "sample_rows": rows,
                    }
                ),
            },
            source=rel,
            confidence="imported_unverified",
            license=license_for(rel),
            tier="sheet_tab",
            priority=60,
        )
        reg.add(rel, kind="community_sheet_csv", title=f"Community sheet {path.name}", confidence="imported_unverified", records=row_count)
        # ---- Full-row parse (never truncate at the first 5 rows) ----
        lname = path.name.lower()
        sheet_brand = (
            "gm" if "gm_gmlan_bible" in lname else
            "nissan" if "nissan_can" in lname else
            "ford" if "ford_fiesta" in lname else
            "volvo" if "volvo_p3" in lname else
            "mercedes" if "mercedes_w203" in lname else
            "generic"
        )
        if "ford_fiesta_mk7_can" in lname:
            seen_frames = set()
            seen_ids = {}
            try:
                freader = csv.reader(io.StringIO(text))
                fheader = next(freader, [])
                for ridx, row in enumerate(freader, start=1):
                    if not row or not row[0].strip():
                        continue
                    msg = row[0].strip()
                    msg_id = msg.split()[0].upper()
                    payload = ",".join(c.strip() for c in row[1:9])
                    key = (msg_id, payload)
                    if key in seen_frames:
                        continue
                    seen_frames.add(key)
                    seen_ids.setdefault(msg_id, []).append(payload)
                    m.add(
                        ("ford_fiesta_can_frame", f"{msg_id}:{payload}".upper(), "google_sheets"),
                        {
                            "name": msg,
                            "bus": "HS-CAN",
                            "dlc": str(max(0, len([c for c in row[1:9] if c.strip()]))),
                            "content": " | ".join(row[:9]),
                            "fields_json": json_compact({"msg_id": msg_id, "bytes": row[1:9], "columns": fheader}),
                            "brand": "ford",
                            "vehicle": "Ford Fiesta Mk7",
                            "extra": json_compact({"format": "google_sheets_ford_fiesta_frame", "file": rel, "source_row": ridx}),
                        },
                        source=rel,
                        confidence="forum_reported",
                        tier="sheet_row",
                        priority=55,
                    )
                for msg_id, payloads in sorted(seen_ids.items()):
                    m.add(
                        ("ford_fiesta_can_id", msg_id, "google_sheets"),
                        {
                            "name": f"Fiesta Mk7 CAN ID {msg_id}",
                            "bus": "HS-CAN",
                            "content": f"unique_payloads={len(payloads)}",
                            "fields_json": json_compact({"msg_id": msg_id, "payloads": payloads[:64]}),
                            "brand": "ford",
                            "vehicle": "Ford Fiesta Mk7",
                            "extra": json_compact({"format": "google_sheets_ford_fiesta_can_id", "file": rel, "unique_payloads": len(payloads)}),
                        },
                        source=rel,
                        confidence="forum_reported",
                        tier="sheet_row",
                        priority=55,
                    )
            except Exception:
                pass
        elif any(tok in lname for tok in ("gm_gmlan_bible", "nissan_can", "mercedes_w203_can")):
            try:
                freader = csv.reader(io.StringIO(text))
                for ridx, row in enumerate(freader, start=1):
                    cells = [str(c).strip() for c in row]
                    if not any(cells):
                        continue
                    ident = f"{norm_key(path.stem)}:{ridx:05d}"
                    m.add(
                        ("google_sheet_row", ident, "google_sheets"),
                        {
                            "name": f"{path.stem} row {ridx}",
                            "bus": "CAN",
                            "content": " | ".join(cells[:32]),
                            "fields_json": json_compact({"row_index": ridx, "cells": cells[:32]}),
                            "brand": sheet_brand,
                            "vehicle": path.stem,
                            "extra": json_compact({"format": "google_sheets_full_row", "file": rel, "row_index": ridx}),
                        },
                        source=rel,
                        confidence="forum_reported",
                        tier="sheet_row",
                        priority=55,
                    )
            except Exception:
                pass


KEYWORD_TERMS = ["CAN", "DPF", "injector", "PROXI", "EDC16", "reset", "DTC", "UDS", "DSG", "KWP", "OBD"]


def keyword_counts(text: str) -> dict[str, int]:
    low = text.lower()
    return {term: low.count(term.lower()) for term in KEYWORD_TERMS}


def load_manuals(m: RowMerger, reg: SourceRegistry) -> None:
    mp = DATA / "staged/manuals_pipeline"
    catalog_path = mp / "volkspage_ssp_catalog.json"
    catalog_rel = relpath(catalog_path)
    catalog = read_json(catalog_path)
    report_path = mp / "pdf_pipeline_report.json"
    report_rel = relpath(report_path)
    report = read_json(report_path) if report_path.exists() else []
    report_by_file = {}
    if isinstance(report, list):
        for item in report:
            if isinstance(item, dict) and item.get("file"):
                report_by_file[item["file"]] = item
    local_ssp: dict[str, tuple[Path, str, str]] = {}
    for path in sorted((mp / "pdfs").glob("*.txt")):
        match = re.search(r"ssp[_-]?(\d+)", path.name, re.IGNORECASE)
        if not match:
            continue
        local_ssp[match.group(1).lstrip("0") or "0"] = (path, read_text(path), relpath(path))
    catalog_numbers = set()
    n = 0
    for entry in catalog:
        if not isinstance(entry, str):
            continue
        match = re.search(r"ssp[_-]?(\d+)", entry, re.IGNORECASE)
        num = (match.group(1).lstrip("0") or "0") if match else re.sub(r"[^A-Za-z0-9]+", "_", entry)
        catalog_numbers.add(num)
        local = local_ssp.get(num)
        local_path = local[2] if local else None
        text = local[1] if local else None
        pdf_name = Path(local_path).name[:-4] if local_path and local_path.endswith(".txt") else None
        rep = report_by_file.get(pdf_name) if pdf_name else None
        keywords = keyword_counts(text) if text else {}
        extra = {
            "format": "volkspage_ssp_catalog",
            "catalog_entry": entry,
            "local_present": bool(local),
            "report": rep,
        }
        m.add(
            ("vw_ssp", f"SSP_{num.upper()}"),
            {
                "title": f"VW Self-Study Programme SSP {num}",
                "path": local_path or entry,
                "url": rep.get("url") if rep else None,
                "chars": len(text) if text else None,
                "keywords": json_compact(keywords) if keywords else json_compact({}),
                "content": text,
                "brand": "volkswagen",
                "extra": json_compact(extra),
            },
            source=local_path or catalog_rel,
            confidence="oem_manual",
            license=license_for(local_path or catalog_rel),
            tier="ssp",
            priority=10,
        )
        if local_path:
            reg.add(local_path, kind="vw_ssp_text", title=f"VW SSP {num} extracted text", confidence="oem_manual", records=1)
        n += 1
    for num, (path, text, rel) in sorted(local_ssp.items()):
        if num in catalog_numbers:
            continue
        keywords = keyword_counts(text)
        m.add(
            ("vw_ssp", f"SSP_{num.upper()}"),
            {
                "title": f"VW Self-Study Programme SSP {num}",
                "path": rel,
                "chars": len(text),
                "keywords": json_compact(keywords),
                "content": text,
                "brand": "volkswagen",
                "extra": json_compact({"format": "volkspage_ssp_local_only", "local_present": True}),
            },
            source=rel,
            confidence="oem_manual",
            license=license_for(rel),
            tier="ssp",
            priority=10,
        )
        reg.add(rel, kind="vw_ssp_text", title=f"VW SSP {num} extracted text", confidence="oem_manual", records=1)
        n += 1
    reg.add(catalog_rel, kind="manuals_catalog_json", title="Volkspage SSP catalog (61 entries)", confidence="imported_unverified", records=len(catalog))
    if report_path.exists():
        reg.add(report_rel, kind="manuals_report_json", title="Manuals pipeline PDF report", confidence="imported_unverified", records=len(report_by_file))

    # Archive PDF text extracts
    for path in sorted((mp / "archive_pdfs").glob("*.txt")):
        rel = relpath(path)
        text = read_text(path)
        keywords = keyword_counts(text)
        lower = path.name.lower()
        if "fiat" in lower:
            brand = "fiat"
        elif "seat" in lower or "vw" in lower:
            brand = "volkswagen"
        elif "renault" in lower or "manualzilla-id-6215982" in lower:
            brand = "renault"
        else:
            brand = "generic"
        m.add(
            ("archive_manual", norm_key(path.stem)),
            {
                "title": path.name[:-4],
                "path": rel,
                "chars": len(text),
                "keywords": json_compact(keywords),
                "content": text,
                "brand": brand,
                "extra": json_compact({"format": "manuals_pipeline_archive_txt", "file": path.name}),
            },
            source=rel,
            confidence="oem_manual",
            license=license_for(rel),
            tier="manual_pdf_text",
            priority=15,
        )
        reg.add(rel, kind="archive_manual_text", title=f"Archive manual text {path.name}", confidence="oem_manual", records=1)
        n += 1

    # Diagnostic report text files
    reports_parsed_path = mp / "parsed" / "archive_diag_reports_dtcs.json"
    reports_parsed = read_json(reports_parsed_path) if reports_parsed_path.exists() else {}
    report_map = {}
    if isinstance(reports_parsed, dict):
        for r in reports_parsed.get("reports") or []:
            if isinstance(r, dict) and r.get("file"):
                report_map[r["file"]] = r
    for path in sorted((mp / "diag_reports_146").glob("*.txt")):
        rel = relpath(path)
        text = read_text(path)
        keywords = keyword_counts(text)
        pdf_name = path.name[:-4]
        rep = report_map.get(pdf_name, {})
        prefix = pdf_name.split("_", 1)[0].lower()
        brand = norm_brand(prefix) if prefix in (
            "dacia", "renault", "peugeot", "vw", "volkswagen", "volvo", "honda",
            "toyota", "ford", "fiat", "opel", "citroen", "nissan", "hyundai", "kia",
            "mazda", "bmw", "mercedes", "audi", "skoda", "seat",
        ) else "generic"
        m.add(
            ("diag_report", norm_key(pdf_name)),
            {
                "title": pdf_name,
                "path": rel,
                "chars": len(text),
                "keywords": json_compact(keywords),
                "content": text,
                "brand": brand,
                "extra": json_compact(
                    {
                        "format": "manuals_pipeline_diag_report",
                        "file": path.name,
                        "report": rep,
                    }
                ),
            },
            source=rel,
            confidence="imported_unverified",
            license=license_for(rel),
            tier="diag_report",
            priority=35,
        )
        reg.add(rel, kind="diag_report_text", title=f"Diagnostic report text {path.name}", confidence="imported_unverified", records=1)
        n += 1

    # WP29: Turkey public owner manuals (9) + OCR schematics (2) + 146 archive reports
    kemal_tm = mp / "parsed" / "turkey_public_manuals.json"
    if kemal_tm.is_file():
        rel = relpath(kemal_tm)
        data = read_json(kemal_tm)
        entries = data.get("manuals") if isinstance(data, dict) else []
        n_tm = 0
        for e in entries or []:
            if not isinstance(e, dict):
                continue
            ident = clean_text(e.get("id"))
            if not ident:
                continue
            text = ""
            tp = clean_text(e.get("text_path"))
            tpath = ROOT / tp if tp else None
            if tpath and tpath.is_file():
                text = read_text(tpath)
                reg.add(tp, kind="manual_text", title=f"Manual text {Path(tp).name}", confidence="oem_manual", license=clean_text(e.get("license")) or license_for(rel), records=1)
            brand = norm_brand(e.get("brand"))
            m.add(
                ("owner_manual", norm_key(ident)),
                {
                    "title": clean_text(e.get("title")) or ident,
                    "path": tp or clean_text(e.get("local_pdf")),
                    "url": clean_text(e.get("url")),
                    "chars": int(e.get("chars") or len(text)),
                    "keywords": json_compact(keyword_counts(text)),
                    "content": text or None,
                    "brand": brand,
                    "extra": json_compact({
                        "format": "turkey_public_manual",
                        "model": e.get("model"),
                        "language": e.get("language"),
                        "pages": e.get("pages"),
                        "sha256": e.get("sha256"),
                        "landing": e.get("landing"),
                        "license": e.get("license"),
                        "vehicle_verified": False,
                    }),
                },
                source=rel,
                confidence="oem_manual",
                license=clean_text(e.get("license")) or license_for(rel),
                tier="manual_turkey_public",
                priority=10,
            )
            n_tm += 1
        reg.add(rel, kind="turkey_public_manuals_json", title="Turkey public manuals index (9)", confidence="oem_manual", records=n_tm)

    ocr_json = mp / "parsed" / "ocr_schematics.json"
    if ocr_json.is_file():
        rel = relpath(ocr_json)
        data = read_json(ocr_json)
        entries = data.get("entries") if isinstance(data, dict) else []
        n_ocr = 0
        for e in entries or []:
            if not isinstance(e, dict):
                continue
            ident = clean_text(e.get("id"))
            if not ident:
                continue
            text = ""
            tp = clean_text(e.get("text_path"))
            tpath = ROOT / tp if tp else None
            if tpath and tpath.is_file():
                text = read_text(tpath)
                reg.add(tp, kind="ocr_schematic_text", title=f"OCR schematic {Path(tp).name}", confidence="imported_unverified", license=license_for(rel), records=1)
            ocr_ident_low = (ident + " " + str(e.get("pdf") or "") + " " + str(e.get("source") or "")).lower()
            if "volvo" in ocr_ident_low:
                ocr_brand = "volvo"
            elif any(w in ocr_ident_low for w in ("wican", "wi-can")):
                ocr_brand = "generic"
            else:
                ocr_brand = "generic"
            m.add(
                ("ocr_schematic", norm_key(ident)),
                {
                    "title": Path(str(e.get("pdf") or ident)).name,
                    "path": tp or clean_text(e.get("pdf")),
                    "chars": int(e.get("chars") or len(text)),
                    "keywords": json_compact(keyword_counts(text)),
                    "content": text or None,
                    "brand": ocr_brand,
                    "extra": json_compact({"format": "ocr_schematic", "source": e.get("source"), "ocr_lang": e.get("ocr_lang"), "pages": e.get("pages"), "sha256": e.get("sha256"), "vehicle_verified": False}),
                },
                source=rel,
                confidence="imported_unverified",
                license=license_for(rel),
                tier="ocr_schematic",
                priority=20,
            )
            n_ocr += 1
        reg.add(rel, kind="ocr_schematics_json", title="OCR schematics index (2)", confidence="imported_unverified", records=n_ocr)

    arc146 = mp / "archive_146_diag_reports.json"
    if arc146.is_file():
        rel = relpath(arc146)
        data = read_json(arc146)
        entries = data if isinstance(data, list) else (data.get("reports") if isinstance(data, dict) else [])
        n_a = 0
        for i, e in enumerate(entries or []):
            name = e if isinstance(e, str) else (e.get("file") if isinstance(e, dict) else None)
            if not name:
                continue
            m.add(
                ("diag_report_index", norm_key(Path(str(name)).stem)),
                {
                    "title": str(name),
                    "path": str(name),
                    "chars": None,
                    "keywords": json_compact({}),
                    "content": None,
                    "brand": norm_brand(str(name).split()[0]) if str(name).split() else "generic",
                    "extra": json_compact({"format": "archive_146_diag_reports", "entry": e, "vehicle_verified": False}),
                },
                source=rel,
                confidence="imported_unverified",
                license=license_for(rel),
                tier="diag_report_index",
                priority=35,
            )
            n_a += 1
        reg.add(rel, kind="archive_146_diag_reports_json", title="Archive 146 diagnostic reports index", confidence="imported_unverified", records=n_a)

    # Fiat TR docs / PDF text extracts
    fiat_docs = [
        ("data/stellantis/fiat_tr/docs/attivazione-aa-carplay-fiat-tipo-2015-v2.txt", "fiat_doc", "imported_unverified"),
        ("data/stellantis/fiat_tr/pdfs/fl_proxi_1.txt", "fiat_document", "oem_manual"),
        ("data/stellantis/fiat_tr/pdfs/nhtsa_proxi.txt", "fiat_document", "oem_manual"),
        ("data/stellantis/fiat_tr/pdfs/kalkofen_marelli.txt", "fiat_document", "oem_manual"),
        ("data/stellantis/fiat_tr/parsed/fiat_nuova_tipo_pdf_extracts.md", "fiat_document", "oem_manual"),
    ]
    for rel, kind, conf in fiat_docs:
        path = ROOT / rel
        if not path.exists():
            continue
        text = read_text(path)
        keywords = keyword_counts(text)
        m.add(
            (kind, norm_key(path.stem)),
            {
                "title": path.name,
                "path": rel,
                "chars": len(text),
                "keywords": json_compact(keywords),
                "content": text,
                "brand": "fiat",
                "extra": json_compact({"format": "fiat_tr_document", "file": path.name}),
            },
            source=rel,
            confidence=conf,
            license=license_for(rel),
            tier="manual_doc",
            priority=15,
        )
        reg.add(rel, kind="fiat_tr_document_text", title=f"Fiat TR document {path.name}", confidence=conf, records=1)
        n += 1


def load_translations(m: RowMerger, reg: SourceRegistry) -> None:
    qt_translated = DATA / "stellantis/pypsadiag/i18n/PyPSADiag_translated_tr.qt.ts"
    qt_untranslated = DATA / "stellantis/pypsadiag/i18n/PyPSADiag_tr.qt.ts"
    for path, is_translated in ((qt_translated, True), (qt_untranslated, False)):
        rel = relpath(path)
        if not is_translated:
            reg.add(rel, kind="qt_ts_untranslated", title="PyPSADiag tr.qt.ts (unfinished GUI translations)", confidence="imported_unverified", license="GPL-2.0", records=0)
            continue
        root = ET.parse(path).getroot()
        rows = 0
        for ctx in root.findall("context"):
            cname = (ctx.findtext("name") or "default").strip() or "default"
            for msg in ctx.findall("message"):
                source = (msg.findtext("source") or "").strip()
                tr_el = msg.find("translation")
                translation = "".join(tr_el.itertext()).strip() if tr_el is not None else ""
                if not source or not translation:
                    continue
                loc = msg.find("location")
                filename = (loc.attrib.get("filename") if loc is not None else "") or ""
                m.add(
                    ("tr", cname, source, filename),
                    {
                        "value": translation,
                        "extra": json_compact({"format": "qt_ts", "location": filename, "line": loc.attrib.get("line") if loc is not None else None}),
                    },
                    source=rel,
                    confidence="imported_unverified",
                    license="GPL-2.0",
                    tier="qt_ts",
                    priority=20,
                )
                rows += 1
        reg.add(rel, kind="qt_ts_translated", title="PyPSADiag Turkish GUI translations (9889 messages)", confidence="imported_unverified", license="GPL-2.0", records=rows)

    path = DATA / "global/erdesigns-delphi-obd/languages/tr.json"
    rel = relpath(path)
    data = read_json(path)
    strings = data.get("strings") if isinstance(data, dict) else {}
    n = 0
    for k, v in sorted((strings or {}).items()):
        if not str(k).strip() or not str(v).strip():
            continue
        m.add(
            ("tr", "erdesigns", str(k), relpath(path)),
            {
                "value": str(v),
                "extra": json_compact({"format": "erdesigns_i18n", "language": data.get("language"), "status": data.get("status")}),
            },
            source=rel,
            confidence="imported_unverified",
            license=license_for(rel),
            tier="i18n",
            priority=20,
        )
        n += 1
    reg.add(rel, kind="erdesigns_i18n_json", title="Delphi-OBD Turkish UI strings", confidence="imported_unverified", records=n)


def load_wmi(m: RowMerger, reg: SourceRegistry) -> None:
    path = DATA / "global/erdesigns-delphi-obd/catalogs/vin/wmi.json"
    rel = relpath(path)
    data = read_json(path)
    entries = data.get("entries") or []
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        code = norm_key(entry.get("wmi"))
        if not code:
            continue
        m.add(
            ("wmi", code, ""),
            {"name": entry.get("name"), "extra": json_compact({"format": "erdesigns_wmi"})},
            source=rel,
            confidence="imported_unverified",
            license="CC BY-SA 4.0; BSD-3-Clause",
            tier="wmi",
            priority=20,
        )
    reg.add(rel, kind="delphi_wmi_json", title="VIN WMI table (914 entries)", confidence="imported_unverified", license="CC BY-SA 4.0; BSD-3-Clause", records=len(entries))


# ---------------------------------------------------------------------------
# Build orchestration
# ---------------------------------------------------------------------------
def check_fts5() -> None:
    con = sqlite3.connect(":memory:")
    try:
        con.execute("CREATE VIRTUAL TABLE _fts5_probe USING fts5(x)")
    except sqlite3.OperationalError as exc:
        raise BuildError(
            "SQLite FTS5 is not available in this Python sqlite3 build: "
            f"{exc}. Install a Python built against SQLite with FTS5."
        ) from exc
    finally:
        con.close()


def ensure_inputs() -> None:
    required = [
        DATA / "obdex",
        DATA / "automotive9",
        DATA / "global/lucasveneno-dtc/data/processed",
        DATA / "global/sensei-caruspex/tools/dtc",
        DATA / "global/wal33d-dtc-database/data/source-data",
        DATA / "global/erdesigns-delphi-obd/catalogs",
        DATA / "stellantis/pypsadiag/data/dtc",
        DATA / "stellantis/pypsadiag/json",
        DATA / "stellantis/pypsadiag/i18n/PyPSADiag_translated_tr.qt.ts",
        DATA / "bmw/gtsulaia-bimmercode/data",
        DATA / "stellantis/fiat_tr/parsed",
        DATA / "staged/manuals_pipeline/parsed",
        DATA / "staged/manuals_pipeline/volkspage_ssp_catalog.json",
        DATA / "staged/seedkey_and_routines/unlock-ecu/UnlockECU/db.json",
        DATA / "staged/seedkey_and_routines/psa-seedkey-algorithm/ECU_KEYS.md",
        DATA / "staged/seedkey_and_routines/beemuu/src/js/signal_index.json",
        DATA / "global/meatpi-wican-fw/vehicle_profiles.json",
        DATA / "renault/renault_df_dtc_pcode_leverandco.json",
        ROOT / "crates/openlaunch-core/src/dtc.rs",
    ]
    missing = [str(p.relative_to(ROOT) if p.is_relative_to(ROOT) else p) for p in required if not p.exists()]
    if missing:
        raise BuildError("missing required corpus paths:\n  " + "\n  ".join(missing))


def create_schema(con: sqlite3.Connection) -> None:
    for name, ddl in SCHEMA.items():
        con.execute(ddl)


def insert_rows(con: sqlite3.Connection, table: str, rows: list[dict]) -> None:
    cols = TABLE_COLUMNS[table]
    placeholders = ",".join("?" for _ in cols)
    sql = f"INSERT INTO {table} ({','.join(cols)}) VALUES ({placeholders})"
    con.executemany(sql, [tuple(row.get(c) for c in cols) for row in rows])


def run_table(
    con: sqlite3.Connection,
    reg: SourceRegistry,
    table: str,
    loader,
    *,
    ingestor_batches: list[dict] | None = None,
    dataset_counts: dict[str, int] | None = None,
    ingestor_touch: dict[str, dict[str, int]] | None = None,
) -> int:
    start = time.perf_counter()
    if table == "dtcs":
        m = RowMerger(
            table,
            ("code", "brand", "scope"),
            (
                "title",
                "title_tr",
                "description",
                "description_tr",
                "system",
                "category",
                "severity",
                "extra",
            ),
            list_fields=("aliases", "related_codes"),
            conflict_fields=("title", "title_tr", "description", "description_tr", "system", "category", "severity"),
        )
    elif table == "dids_pids":
        m = RowMerger(
            table,
            ("kind", "identifier", "brand", "scope"),
            (
                "name",
                "description",
                "header",
                "ecu",
                "unit",
                "formula",
                "min_value",
                "max_value",
                "extra",
            ),
            list_fields=("aliases",),
            conflict_fields=("name", "description", "header", "formula", "unit"),
        )
    elif table == "proxi_coding":
        m = RowMerger(
            table,
            ("kind", "identifier", "platform", "scope"),
            ("brand", "byte_index", "bit_mask", "feature", "values_json", "notes", "extra"),
            list_fields=("aliases",),
            conflict_fields=("feature", "values_json", "notes"),
        )
    elif table == "ecus":
        m = RowMerger(
            table,
            ("kind", "identifier", "brand", "scope"),
            (
                "name",
                "platform",
                "part_number",
                "engine",
                "vehicle",
                "tx_id",
                "rx_id",
                "protocol",
                "keys",
                "extra",
            ),
            list_fields=("aliases",),
            conflict_fields=("name", "platform", "part_number", "engine", "vehicle"),
        )
    elif table == "seedkey_refs":
        m = RowMerger(
            table,
            ("kind", "identifier", "provider", "scope"),
            (
                "name",
                "access_level",
                "seed_length",
                "key_length",
                "brand",
                "keys",
                "extra",
            ),
            list_fields=("aliases",),
            conflict_fields=("name", "keys", "access_level"),
        )
    elif table == "routines":
        m = RowMerger(
            table,
            ("kind", "identifier", "brand", "scope"),
            ("name", "description", "ecu", "routine_id", "options", "procedure", "extra"),
            conflict_fields=("name", "description", "procedure"),
        )
    elif table == "can_messages":
        m = RowMerger(
            table,
            ("kind", "identifier", "scope"),
            ("name", "bus", "dlc", "period_ms", "content", "fields_json", "brand", "vehicle", "extra"),
            conflict_fields=("name", "content"),
        )
    elif table == "manuals":
        m = RowMerger(
            table,
            ("kind", "identifier"),
            ("title", "path", "url", "chars", "keywords", "content", "brand", "scope", "extra"),
            conflict_fields=("title", "content"),
        )
    elif table == "translations":
        m = RowMerger(
            table,
            ("locale", "context", "key", "scope"),
            ("value", "extra"),
            conflict_fields=("value",),
        )
    elif table == "wmi":
        m = RowMerger(
            table,
            ("kind", "code", "scope"),
            ("name", "extra"),
            conflict_fields=("name",),
        )
    elif table == "ecu_topology":
        m = RowMerger(
            table,
            ("brand", "ecu_name", "addressing", "tx_id", "rx_id"),
            ("protocol", "bus", "scope", "extra"),
            conflict_fields=("protocol", "bus"),
        )
    else:
        raise BuildError(f"unknown table {table}")

    loader(m, reg)
    if ingestor_batches:
        merge_ingestor_rows(
            m,
            table,
            ingestor_batches,
            reg,
            dataset_counts if dataset_counts is not None else {},
            ingestor_touch if ingestor_touch is not None else {},
        )
    rows = m.rows_for_insert()
    backfill_stats: dict | None = None
    if table == "dtcs":
        backfill = load_ingestor_helper(
            "tr_dtc_glossary", "backfill_generic_sae_tr"
        )
        rows, backfill_stats = backfill(rows)
    if dataset_counts is not None:
        for row in rows:
            ds = dataset_of_path(row.get("source"))
            if ds:
                dataset_counts[ds] = dataset_counts.get(ds, 0) + 1
    insert_rows(con, table, rows)
    elapsed = time.perf_counter() - start
    log(
        f"  {table:<14} raw={m.raw:>7}  rows={len(rows):>7}  skipped={m.skipped:>5}  {elapsed:5.2f}s"
    )
    if backfill_stats is not None:
        log(
            "  dtcs TR SAE backfill: "
            f"filled={backfill_stats['filled']} "
            f"lookup_codes={backfill_stats['generic_lookup_codes']} "
            f"preserved_existing_tr={backfill_stats['preserved_existing_description_tr']} "
            f"excluded_suzuki_p1={backfill_stats['excluded_suzuki_p1']} "
            f"unmatched={backfill_stats['unmatched']} "
            f"by_brand={json_compact(backfill_stats.get('filled_by_brand', {}))}"
        )
    return len(rows)


def tag_synthetic_placeholders(con: sqlite3.Connection) -> dict:
    """Tag every known synthetic/template placeholder row with tier='synthetic_placeholder'."""
    stats = {}
    stmts = {
        "openrs_0xtbd": (
            "UPDATE dids_pids SET tier='synthetic_placeholder' "
            "WHERE kind='openrs_combined_pid' AND (identifier LIKE 'CAN_0XTBD%' OR description LIKE '%placeholder%' OR description LIKE '%positions TBD%')"
        ),
        "beemuu_placeholder": (
            "UPDATE dids_pids SET tier='synthetic_placeholder' "
            "WHERE kind='beemuu_signal' AND (name LIKE '%placeholder%' OR description LIKE '%placeholder%')"
        ),
        "zoeweb_dummy": (
            "UPDATE dids_pids SET tier='synthetic_placeholder' "
            "WHERE kind IN ('zoeweb_field','zoeweb_read_field','zoeweb_test_row','canze_field') "
            "AND (UPPER(identifier) LIKE '%:DUMMY%' OR LOWER(COALESCE(name,''))='dummy' OR LOWER(COALESCE(description,''))='dummy' OR LOWER(COALESCE(formula,'')) LIKE '%dummy%')"
        ),
        "mazda3_dummy": (
            "UPDATE dids_pids SET tier='synthetic_placeholder' "
            "WHERE source LIKE '%mazda3_uds_pids_gist.csv%' AND (name LIKE '%MZ Dummy%' OR name LIKE '%Dummy%' OR formula='A')"
        ),
        "erdesigns_0301_0305": (
            "UPDATE routines SET tier='synthetic_placeholder' "
            "WHERE kind IN ('uds_routine','actuator_test','erdesigns_catalog_routine','erdesigns_catalog_actuator_test') "
            "AND identifier IN ('0301','0302','0303','0304','0305')"
        ),
        "gds4all_testn0": (
            "UPDATE routines SET tier='synthetic_placeholder' "
            "WHERE identifier LIKE 'TESTN0#%' OR extra LIKE '%TESTN0.xml%'"
        ),
        "erdesigns_catalog_0301_0305": (
            "UPDATE routines SET tier='synthetic_placeholder' "
            "WHERE identifier LIKE '%:0301%' OR identifier LIKE '%:0302%' OR identifier LIKE '%:0303%' OR identifier LIKE '%:0304%' OR identifier LIKE '%:0305%'"
        ),
        # WP32: erdesigns Ford epb_* rows all target 0x749, which is the
        # Passenger Door Module (PDM 0x741/0x749), not the Park Brake Module
        # (PBM/EPB 0x756/0x75E). Quarantine them and attach the warning.
        "erdesigns_ford_epb_pdm_0x749": (
            "UPDATE routines SET tier='synthetic_placeholder', "
            "extra=json_set(COALESCE(NULLIF(extra,''),'{}'),'$.warning',"
            "'0x741/0x749 is PDM, real Ford PBM/EPB is 0x756/0x75E') "
            "WHERE source='data/global/erdesigns-delphi-obd/catalogs/ford.json' "
            "AND LOWER(COALESCE(ecu,'')) IN ('0x749','749') "
            "AND LOWER(COALESCE(name,'')) LIKE 'epb%'"
        ),
        # WP32: erdesigns gm.json / vw.json routine rows are synthetic/placeholder
        # catalogs (sequential IDs, demo names) and must never run on real vehicles.
        "erdesigns_gm_synthetic_placeholder": (
            "UPDATE routines SET tier='synthetic_placeholder' "
            "WHERE source='data/global/erdesigns-delphi-obd/catalogs/gm.json'"
        ),
        "erdesigns_vw_synthetic_placeholder": (
            "UPDATE routines SET tier='synthetic_placeholder' "
            "WHERE source='data/global/erdesigns-delphi-obd/catalogs/vw.json'"
        ),
    }
    for key, sql in stmts.items():
        try:
            cur = con.execute(sql)
            stats[key] = cur.rowcount
        except sqlite3.Error as exc:
            stats[key] = f"error: {exc}"
    return stats


def build() -> dict:
    start = time.perf_counter()
    if not DATA.exists():
        raise BuildError(f"data directory not found: {DATA}")
    ensure_inputs()
    check_fts5()
    tmp_path = DATA / f".openlaunch_unified.sqlite.tmp.{os.getpid()}"
    if tmp_path.exists():
        tmp_path.unlink()
    reg = SourceRegistry()
    counts: dict[str, int] = {}
    con = sqlite3.connect(str(tmp_path))
    try:
        con.execute("PRAGMA page_size = 4096")
        con.execute("PRAGMA journal_mode = DELETE")
        con.execute("PRAGMA synchronous = OFF")
        con.execute("PRAGMA temp_store = MEMORY")
        con.execute("PRAGMA cache_size = -65536")
        create_schema(con)
        con.execute("BEGIN")
        log("WP18-B ingestors:")
        ingestor_batches = load_ingestor_batches()
        register_ingestor_sources(reg, ingestor_batches)
        dataset_counts: dict[str, int] = {}
        ingestor_touch: dict[str, dict[str, int]] = {}
        log("Indexing tables:")
        plan = [
            ("dtcs", lambda m, r: (
                load_obdex(m, r),
                load_builtin_dtc_rs(m, r),
                load_automotive9(m, r),
                load_lucasveneno(m, r),
                load_sensei(m, r),
                load_wal33d(m, r),
                load_delphi_dtcs(m, r),
                load_pypsadiag_dtcs(m, r),
                load_bimmercode(m, r),
                load_fiat_manual_dtcs(m, r),
                load_beemuu_dtcs(m, r),
                load_renault_dtcs(m, r),
                load_subaru_dit_dtcs(m, r),
            )),
            ("dids_pids", lambda m, r: (
                load_fiat_tr_dids(m, r),
                load_delphi_dids(m, r),
                load_renault_dids(m, r),
                load_beemuu_dids(m, r),
                load_wican_dids(m, r),
                load_torque_csvs(m, r),
                load_psa_re_diag(m, r),
            )),
            ("proxi_coding", lambda m, r: (
                load_fiat_proxi(m, r),
                load_pypsadiag_proxi(m, r),
                load_delphi_proxi(m, r),
            )),
            ("ecus", lambda m, r: (
                load_fiat_ecus(m, r),
                load_delphi_ecus(m, r),
                load_pypsadiag_ecus(m, r),
                load_renault_ecus(m, r),
                load_wican_ecus(m, r),
                load_beemuu_ecus(m, r),
                load_psa_re_ecus(m, r),
                load_psa_re_topology_nodes(m, r),
            )),
            ("seedkey_refs", lambda m, r: (load_seedkey_refs(m, r),)),
            ("routines", lambda m, r: (load_routines(m, r), load_psa_re_routines(m, r))),
            ("can_messages", lambda m, r: (load_can_messages(m, r), load_subaru_dit_can(m, r), load_psa_re_buses(m, r))),
            ("manuals", lambda m, r: (load_manuals(m, r),)),
            ("translations", lambda m, r: (load_translations(m, r),)),
            ("wmi", lambda m, r: (load_wmi(m, r),)),
            ("ecu_topology", lambda m, r: ()),
        ]
        for table, loader in plan:
            counts[table] = run_table(
                con,
                reg,
                table,
                loader,
                ingestor_batches=ingestor_batches,
                dataset_counts=dataset_counts,
                ingestor_touch=ingestor_touch,
            )
        counts["sources"] = 0  # filled after the source registry is inserted
        counts["synthetic_placeholder_tagged"] = sum(
            v for v in tag_synthetic_placeholders(con).values() if isinstance(v, int)
        )
        # indexes
        for ddl in INDEXES:
            con.execute(ddl)
        # sources table
        source_rows = []
        for rel in sorted(reg.docs):
            d = reg.docs[rel]
            path = ROOT / rel
            try:
                if path.is_dir():
                    sha, size = dir_manifest_digest(path)
                else:
                    raw = path.read_bytes()
                    sha = hashlib.sha256(raw).hexdigest()
                    size = len(raw)
            except Exception:
                sha = None
                size = None
            source_rows.append(
                {
                    "source_key": d["source_key"],
                    "path": d["path"],
                    "title": d["title"],
                    "kind": d["kind"],
                    "license": d["license"] or "unspecified",
                    "tier": d["tier"],
                    "confidence": d["confidence"] if d["confidence"] in CONF_RANK else "imported_unverified",
                    "vehicle_verified": 0,
                    "sha256": sha,
                    "bytes": size,
                    "records": d["records"],
                    "url": d["url"],
                    "notes": d["notes"],
                    "source": d["source_key"],
                    "sources": json_compact([d["source_key"]]),
                }
            )
        con.executemany(
            """INSERT INTO sources
               (source_key, path, title, kind, license, tier, confidence, vehicle_verified,
                sha256, bytes, records, url, notes, source, sources)
               VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
            [
                (
                    r["source_key"],
                    r["path"],
                    r["title"],
                    r["kind"],
                    r["license"],
                    r["tier"],
                    r["confidence"],
                    r["vehicle_verified"],
                    r["sha256"],
                    r["bytes"],
                    r["records"],
                    r["url"],
                    r["notes"],
                    r["source"],
                    r["sources"],
                )
                for r in source_rows
            ],
        )
        counts["sources"] = len(source_rows)
        log(f"  {'sources':<14} rows={len(source_rows):>7}")
        counts["dataset_ledger"] = write_dataset_ledger(
            con, reg, dataset_counts, ingestor_touch
        )
        counts["file_ledger"] = write_file_ledger(con, reg)
        # FTS5 external-content tables
        log("Building FTS5 indexes:")
        for fts_name, base, cols in FTS_SPECS:
            if fts_name == "dids_pids_fts":
                # dids_pids has no vehicle_models column; index aliases + header/ecu
                cols = "identifier, name, description, aliases, brand, formula, header, ecu, unit"
            con.execute(
                f"CREATE VIRTUAL TABLE {fts_name} USING fts5({cols}, content='{base}', content_rowid='id', tokenize='unicode61 remove_diacritics 2')"
            )
            con.execute(f"INSERT INTO {fts_name}({fts_name}) VALUES('rebuild')")
            log(f"  {fts_name:<18} <- {base}")
        con.commit()
        con.execute("PRAGMA optimize")
        con.commit()
        integrity = con.execute("PRAGMA integrity_check").fetchone()
        if not integrity or integrity[0] != "ok":
            raise BuildError(f"integrity_check failed: {integrity}")
    except Exception:
        con.close()
        if tmp_path.exists():
            try:
                tmp_path.unlink()
            except OSError:
                pass
        raise
    finally:
        try:
            con.close()
        except Exception:
            pass
    os.replace(tmp_path, DB_PATH)
    size = DB_PATH.stat().st_size
    elapsed = time.perf_counter() - start
    log(f"Built {DB_PATH} ({size / (1024 * 1024):.1f} MiB) in {elapsed:.2f}s")
    return counts


def main() -> int:
    try:
        counts = build()
    except BuildError as exc:
        print(f"build_unified_sqlite: error: {exc}", file=sys.stderr)
        return 1
    except Exception as exc:
        print(f"build_unified_sqlite: unexpected error: {exc}", file=sys.stderr)
        return 1
    print("Summary:")
    for table, count in counts.items():
        print(f"  {table:<14} {count}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
