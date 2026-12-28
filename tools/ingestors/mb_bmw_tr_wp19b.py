#!/usr/bin/env python3
"""WP19-B lane 4 ingestor: Mercedes seed-key references, BMW FDL coding
cheat sheet and Turkish OBD-II DTC glossary.

Exposes ``ingest(data_root=None) -> NormalizedBatch`` and ``--selftest``.
Standard library only; every source is read strictly read-only and no
upstream file under ``data/`` is ever modified.

Sources
-------
1. ``data/mercedes/wp19_deep_hunt/unlockecu/UnlockECU/db.json`` (MIT,
   3,039 entries / 2,237 distinct ECU names):
   * 3,039 ``seedkey_refs`` reference-metadata rows
     (``kind='unlockecu_ref'``, ``scope='unlockecu_mercedes_ref'``).
   * 2,237 ``ecus`` catalog rows
     (``kind='unlockecu_ecu_ref'``, ``scope='unlockecu_ecu_catalog'``).
   * SAFETY: ``Parameters`` values (algorithm constants / key material) are
     NEVER copied into any row; only ``parameter_count`` is retained.
     These rows are reference metadata only and must never be auto-executed
     for ``0x27`` in ``--mode real``. Files under ``UnlockECU/Security/`` are
     never opened or registered.
2. ``data/bmw/wp19_bmw_esys_cheat_sheet/BMW coding list.csv`` (GPL-3.0,
   2,372 rows):
   * 1,998 ``proxi_coding`` rows (``kind='bmw_fdl_cheatsheet'``,
     ``scope='bmw_esys_cheat_sheet'``), one per unique
     ``(ECU.upper(), function.upper())`` pair, covering 156 ECUs and 1,314
     distinct FDL function labels.
3. ``data/global/wp19_deep_hunt_tr/nebigoktug/dtc_tr.tsv`` (GPL-3.0 per
   WP19 hunt report; no local LICENSE file):
   * 269 ``translations`` rows (``locale='tr'``,
     ``context='dtc_glossary_nebigoktug'`` -> builder uppercases to
     ``DTC_GLOSSARY_NEBIGOKTUG``, ``scope='wp19_tr_dtc_tsv'``).

Every emitted row keeps repo-relative ``source``, non-empty ``license``,
``confidence='imported_unverified'`` and ``vehicle_verified=0``.
"""

from __future__ import annotations

import csv
import json
import re
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        ROOT,
        json_compact,
        resolve_data_root,
    )
except (ImportError, ValueError):  # direct script execution / builder spec load
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        ROOT,
        json_compact,
        resolve_data_root,
    )

MODULE = "mb_bmw_tr_wp19b"
CONF = "imported_unverified"

DB_REL = "data/mercedes/wp19_deep_hunt/unlockecu/UnlockECU/db.json"
DB_LICENSE_REL = "data/mercedes/wp19_deep_hunt/unlockecu/LICENSE"
BMW_CSV_REL = "data/bmw/wp19_bmw_esys_cheat_sheet/BMW coding list.csv"
BMW_LICENSE_REL = "data/bmw/wp19_bmw_esys_cheat_sheet/LICENSE"
BMW_SOURCES_REL = "data/bmw/wp19_bmw_esys_cheat_sheet/SOURCES.txt"
TR_TSV_REL = "data/global/wp19_deep_hunt_tr/nebigoktug/dtc_tr.tsv"

LIC_UNLOCKECU = "MIT"
LIC_BMW = "GPL-3.0"
LIC_TR_TSV = "GPL-3.0"

SEED_KEY_NOTE = (
    "reference metadata only; algorithm parameters/passwords intentionally "
    "excluded; never auto-execute in --mode real"
)
ECU_CATALOG_NOTE = "reference metadata only"

FORBIDDEN_SOURCE_TOKENS = ("password", "passwords", "gm5byte", "security")

# UnlockECU db.json is a multi-brand corpus.  Map the providers whose brand is
# explicit from the provider/algorithm name; everything else in this file is
# the Daimler/Mercedes instrument/powertrain family.
UNLOCKECU_PROVIDER_BRANDS = {
    "HondaAlgo1": "honda",
    "SubaruSecurityAccess2018CY1": "subaru",
    "SecurityAlgorithmRenault": "renault",
    "RenaultRadio": "renault",
    "HyundaiSIMKAlgo": "hyundai",
    "NetaAlgo1": "neta",
}


def _unlockecu_brand(provider: Any) -> str:
    return UNLOCKECU_PROVIDER_BRANDS.get(str(provider or "").strip(), "mercedes")


def _path(data_root: Path, rel: str) -> Path:
    if rel.startswith("data/"):
        return Path(data_root) / rel[len("data/"):]
    return Path(data_root) / rel


def _as_int(value: Any) -> int | None:
    if isinstance(value, bool) or value is None:
        return None
    try:
        return int(value)
    except (TypeError, ValueError):
        return None


def _uniq_strings(values: list[Any], cap: int | None = None) -> list[str]:
    seen: set[str] = set()
    out: list[str] = []
    for value in values:
        if value is None:
            continue
        s = str(value).strip()
        if not s or s in seen:
            continue
        seen.add(s)
        out.append(s)
        if cap is not None and len(out) >= cap:
            break
    return out


# ---------------------------------------------------------------------------
# 1. Mercedes jglim/UnlockECU db.json -> seedkey_refs + ecus catalog
# ---------------------------------------------------------------------------
def _load_unlockecu(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    path = _path(data_root, DB_REL)
    stats: dict[str, Any] = {
        "path": DB_REL,
        "exists": path.is_file(),
        "entries": 0,
        "seedkey_rows": 0,
        "ecu_catalog_rows": 0,
        "skipped": 0,
    }
    if not path.is_file():
        batch.add_quarantine(DB_REL, "UnlockECU db.json not present")
        return stats
    try:
        entries = json.loads(path.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001
        batch.add_quarantine(DB_REL, f"UnlockECU db.json parse failed: {exc}")
        stats["error"] = str(exc)
        return stats
    if not isinstance(entries, list):
        batch.add_quarantine(DB_REL, "UnlockECU db.json is not a JSON list")
        return stats
    stats["entries"] = len(entries)

    seedkey_rows: list[dict[str, Any]] = []
    # Aggregate catalog metadata per exact EcuName (raw case preserved for
    # name; identifier canonicalized to uppercase with #2 on case collision).
    ecu_aggs: dict[str, dict[str, Any]] = {}
    raw_names_by_upper: dict[str, list[str]] = defaultdict(list)
    skipped = 0

    for idx, entry in enumerate(entries):
        if not isinstance(entry, dict):
            skipped += 1
            continue
        name = str(entry.get("EcuName") or "").strip()
        if not name:
            skipped += 1
            continue
        provider = str(entry.get("Provider") or "")
        access_raw = entry.get("AccessLevel")
        access_level = "" if access_raw is None else str(access_raw)
        seed_length = _as_int(entry.get("SeedLength"))
        key_length = _as_int(entry.get("KeyLength"))
        origin = entry.get("Origin")
        raw_aliases = entry.get("Aliases")
        if not isinstance(raw_aliases, list):
            raw_aliases = []
        aliases = [str(a).strip() for a in raw_aliases if str(a).strip()]
        raw_parameters = entry.get("Parameters")
        parameter_count = len(raw_parameters) if isinstance(raw_parameters, list) else 0

        # CRITICAL: never copy raw_parameters values into any emitted row.
        extra = {
            "format": "unlockecu_db_ref",
            "ecu_name": name,
            "entry_index": idx,
            "origin": origin,
            "aliases_count": len(aliases),
            "parameter_count": parameter_count,
            "note": SEED_KEY_NOTE,
        }
        identifier = name
        seedkey_rows.append(
            {
                "kind": "unlockecu_ref",
                "identifier": identifier,
                "name": name,
                "provider": provider,
                "access_level": access_level or None,
                "seed_length": seed_length,
                "key_length": key_length,
                "brand": _unlockecu_brand(provider),
                "scope": f"unlockecu_mercedes_ref:{idx:04d}",
                "keys": {
                    "seed_length": seed_length,
                    "key_length": key_length,
                    "access_level": access_level,
                },
                "aliases": aliases,
                "extra": extra,
            }
        )

        agg = ecu_aggs.get(name)
        if agg is None:
            agg = {
                "record_count": 0,
                "providers": set(),
                "brands": set(),
                "seed_lengths": set(),
                "key_lengths": set(),
                "access_levels": set(),
                "aliases": set(),
            }
            ecu_aggs[name] = agg
            raw_names_by_upper[name.upper()].append(name)
        agg["record_count"] += 1
        if provider:
            agg["providers"].add(provider)
        agg["brands"].add(_unlockecu_brand(provider))
        if seed_length is not None:
            agg["seed_lengths"].add(seed_length)
        if key_length is not None:
            agg["key_lengths"].add(key_length)
        if access_raw is not None:
            acc_int = _as_int(access_raw)
            agg["access_levels"].add(acc_int if acc_int is not None else access_level)
        for alias in aliases:
            agg["aliases"].add(alias)

    name_to_identifier: dict[str, str] = {}
    for upper, raws in raw_names_by_upper.items():
        ordered = sorted(raws)
        for pos, raw_name in enumerate(ordered, start=1):
            name_to_identifier[raw_name] = upper if pos == 1 else f"{upper}#{pos}"

    ecu_rows: list[dict[str, Any]] = []
    for raw_name in sorted(ecu_aggs, key=lambda n: (name_to_identifier[n], n)):
        agg = ecu_aggs[raw_name]
        # A handful of ECUs (e.g. DummyZkb) are shared across providers; prefer
        # the explicit non-Mercedes brand when a provider identifies one.
        non_mercedes = sorted(b for b in agg["brands"] if b != "mercedes")
        ecu_brand = non_mercedes[0] if non_mercedes else "mercedes"
        extra = {
            "format": "unlockecu_ecu_catalog",
            "record_count": agg["record_count"],
            "providers": sorted(agg["providers"]),
            "brands": sorted(agg["brands"]),
            "seed_lengths": sorted(agg["seed_lengths"]),
            "key_lengths": sorted(agg["key_lengths"]),
            "access_levels": sorted(
                agg["access_levels"], key=lambda x: (isinstance(x, str), x)
            ),
            "note": ECU_CATALOG_NOTE,
        }
        ecu_rows.append(
            {
                "kind": "unlockecu_ecu_ref",
                "identifier": name_to_identifier[raw_name],
                "name": raw_name,
                "brand": ecu_brand,
                "scope": "unlockecu_ecu_catalog",
                "aliases": sorted(agg["aliases"]),
                "extra": extra,
            }
        )

    if seedkey_rows:
        batch.add_rows(
            "seedkey_refs",
            seedkey_rows,
            source=DB_REL,
            license=LIC_UNLOCKECU,
            confidence=CONF,
        )
        batch.add_source(
            DB_REL,
            kind="unlockecu_db_json_reference",
            title=(
                "UnlockECU db.json (3,039 Mercedes seed-key metadata records; "
                "algorithm parameters excluded)"
            ),
            license=LIC_UNLOCKECU,
            confidence=CONF,
            tier="wp19b",
            url="https://github.com/jglim/UnlockECU",
            notes=(
                "Reference metadata only; Parameters values are never stored; "
                "never auto-execute in --mode real. Security/password files are "
                "never opened."
            ),
            records=len(seedkey_rows),
        )
    if ecu_rows:
        batch.add_rows(
            "ecus",
            ecu_rows,
            source=DB_REL,
            license=LIC_UNLOCKECU,
            confidence=CONF,
        )
    if path.is_file() and _path(data_root, DB_LICENSE_REL).is_file():
        batch.add_source(
            DB_LICENSE_REL,
            kind="unlockecu_license",
            title="UnlockECU LICENSE (MIT)",
            license=LIC_UNLOCKECU,
            confidence=CONF,
            tier="wp19b",
            url="https://github.com/jglim/UnlockECU",
            notes="MIT license file for jglim/UnlockECU.",
            records=0,
        )

    stats.update(
        {
            "seedkey_rows": len(seedkey_rows),
            "ecu_catalog_rows": len(ecu_rows),
            "skipped": skipped,
            "case_collisions": sorted(
                upper for upper, raws in raw_names_by_upper.items() if len(raws) > 1
            ),
        }
    )
    return stats


# ---------------------------------------------------------------------------
# 2. BMW kdrcoding/bmw-esys-cheat-sheet CSV -> proxi_coding
# ---------------------------------------------------------------------------
def _load_bmw_cheatsheet(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    path = _path(data_root, BMW_CSV_REL)
    stats: dict[str, Any] = {
        "path": BMW_CSV_REL,
        "exists": path.is_file(),
        "raw_rows": 0,
        "proxi_rows": 0,
        "distinct_identifiers": 0,
        "distinct_platforms": 0,
        "skipped": 0,
    }
    if not path.is_file():
        batch.add_quarantine(BMW_CSV_REL, "BMW E-Sys cheat sheet CSV not present")
        return stats

    groups: dict[tuple[str, str], dict[str, Any]] = {}
    raw_rows = 0
    skipped = 0
    try:
        with path.open("r", encoding="utf-8-sig", newline="") as fh:
            reader = csv.DictReader(fh)
            fields = set(reader.fieldnames or [])
            required = {"ECU", "function", "value", "description", "series", "source"}
            if not required.issubset(fields):
                batch.add_quarantine(
                    BMW_CSV_REL,
                    f"missing CSV columns: {sorted(required - fields)}",
                )
                return stats
            for row in reader:
                raw_rows += 1
                ecu = str(row.get("ECU") or "").strip()
                function = str(row.get("function") or "").strip()
                if not ecu or not function:
                    skipped += 1
                    continue
                key = (ecu.upper(), function.upper())
                group = groups.get(key)
                if group is None:
                    group = {
                        "ecu": ecu,
                        "function": function,
                        "rows": [],
                    }
                    groups[key] = group
                group["rows"].append(
                    {
                        "value": row.get("value") or "",
                        "description": row.get("description") or "",
                        "series": row.get("series") or "",
                        "source": row.get("source") or "",
                    }
                )
    except Exception as exc:  # noqa: BLE001
        batch.add_quarantine(BMW_CSV_REL, f"CSV read failed: {exc}")
        stats["error"] = str(exc)
        return stats

    proxi_rows: list[dict[str, Any]] = []
    for key in sorted(groups):
        group = groups[key]
        rows = group["rows"]
        values = _uniq_strings([r["value"] for r in rows], cap=20)
        descriptions = _uniq_strings([r["description"] for r in rows], cap=20)
        series_tokens = _uniq_strings(
            [tok for r in rows for tok in re.split(r"[,;]", str(r["series"]))]
        )
        sources = _uniq_strings([r["source"] for r in rows], cap=20)
        notes = descriptions[0][:1000] if descriptions else None

        extra = {
            "format": "bmw_esys_cheat_sheet_csv",
            "ecu": group["ecu"],
            "function": group["function"],
            "row_count": len(rows),
        }
        proxi_rows.append(
            {
                "kind": "bmw_fdl_cheatsheet",
                "identifier": key[1],
                "brand": "bmw",
                "platform": key[0],
                "scope": "bmw_esys_cheat_sheet",
                "feature": group["function"],
                "values_json": {
                    "values": values,
                    "descriptions": descriptions,
                    "series": series_tokens,
                    "sources": sources,
                },
                "notes": notes,
                "aliases": [],
                "extra": extra,
            }
        )

    if proxi_rows:
        batch.add_rows(
            "proxi_coding",
            proxi_rows,
            source=BMW_CSV_REL,
            license=LIC_BMW,
            confidence=CONF,
        )
        batch.add_source(
            BMW_CSV_REL,
            kind="bmw_esys_cheat_sheet_csv",
            title=(
                "BMW E-Sys coding cheat sheet CSV "
                f"({raw_rows} rows -> {len(proxi_rows)} ECU/function pairs)"
            ),
            license=LIC_BMW,
            confidence=CONF,
            tier="wp19b",
            url="https://github.com/kdrcoding/bmw-esys-cheat-sheet",
            notes=(
                "Community E-Sys FDL coding cheat sheets merged by kdrcoding; "
                "GPL-3.0 repository license (aggregates mixed community sources, "
                "see SOURCES.txt); unverified on hardware."
            ),
            records=len(proxi_rows),
        )
    if _path(data_root, BMW_LICENSE_REL).is_file():
        batch.add_source(
            BMW_LICENSE_REL,
            kind="bmw_esys_cheat_sheet_license",
            title="BMW E-Sys cheat sheet LICENSE (GPL-3.0)",
            license=LIC_BMW,
            confidence=CONF,
            tier="wp19b",
            url="https://github.com/kdrcoding/bmw-esys-cheat-sheet",
            notes="Repository LICENSE file (GPL-3.0).",
            records=0,
        )
    if _path(data_root, BMW_SOURCES_REL).is_file():
        batch.add_source(
            BMW_SOURCES_REL,
            kind="bmw_esys_cheat_sheet_sources",
            title="BMW E-Sys cheat sheet SOURCES.txt",
            license=LIC_BMW,
            confidence=CONF,
            tier="wp19b",
            url="https://github.com/kdrcoding/bmw-esys-cheat-sheet",
            notes="Per-source provenance notes for the aggregated cheat sheets.",
            records=0,
        )

    stats.update(
        {
            "raw_rows": raw_rows,
            "proxi_rows": len(proxi_rows),
            "distinct_identifiers": len({r["identifier"] for r in proxi_rows}),
            "distinct_platforms": len({r["platform"] for r in proxi_rows}),
            "skipped": skipped,
        }
    )
    return stats


# ---------------------------------------------------------------------------
# 3. nebigoktug/dtc_tr.tsv -> translations (tr DTC glossary)
# ---------------------------------------------------------------------------
def _load_tr_tsv(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    path = _path(data_root, TR_TSV_REL)
    stats: dict[str, Any] = {
        "path": TR_TSV_REL,
        "exists": path.is_file(),
        "raw_lines": 0,
        "translations_rows": 0,
        "skipped": 0,
    }
    if not path.is_file():
        batch.add_quarantine(TR_TSV_REL, "nebigoktug dtc_tr.tsv not present")
        return stats
    try:
        text = path.read_text(encoding="utf-8-sig")
    except Exception as exc:  # noqa: BLE001
        batch.add_quarantine(TR_TSV_REL, f"TSV read failed: {exc}")
        stats["error"] = str(exc)
        return stats

    lines = text.splitlines()
    stats["raw_lines"] = len(lines)
    rows: list[dict[str, Any]] = []
    seen_codes: set[str] = set()
    skipped = 0
    for line in lines:
        if not line.strip() or "\t" not in line:
            skipped += 1
            continue
        raw_code, raw_desc = line.split("\t", 1)
        code = raw_code.strip().upper()
        if code.startswith("0X"):
            code = code[2:].strip()
        value = raw_desc.strip()
        if not code or not value or code in seen_codes:
            skipped += 1
            continue
        seen_codes.add(code)
        rows.append(
            {
                "locale": "tr",
                "context": "dtc_glossary_nebigoktug",
                "key": code,
                "value": value,
                "scope": "wp19_tr_dtc_tsv",
                "extra": {
                    "format": "dtc_tr_tsv_nebigoktug",
                    "source_file": TR_TSV_REL,
                    "natural_tr": True,
                },
            }
        )

    if rows:
        batch.add_rows(
            "translations",
            rows,
            source=TR_TSV_REL,
            license=LIC_TR_TSV,
            confidence=CONF,
        )
        batch.add_source(
            TR_TSV_REL,
            kind="wp19_tr_dtc_tsv",
            title=f"nebigoktug obd-dashboard Turkish DTC TSV ({len(rows)} rows)",
            license=LIC_TR_TSV,
            confidence=CONF,
            tier="wp19b",
            url="https://github.com/nebigoktug/obd-dashboard",
            notes=(
                "Natural Turkish OBD-II DTC descriptions (269 CODE<TAB>DESC rows); "
                "GPL-3.0 per WP19 hunt report (no local LICENSE file in snapshot)."
            ),
            records=len(rows),
        )
    stats.update({"translations_rows": len(rows), "skipped": skipped})
    return stats


# ---------------------------------------------------------------------------
# Public ingest entry point
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    unlockecu_stats = _load_unlockecu(batch, root)
    bmw_stats = _load_bmw_cheatsheet(batch, root)
    tr_stats = _load_tr_tsv(batch, root)
    batch.stats[MODULE] = {
        "unlockecu_db": unlockecu_stats,
        "bmw_esys_cheat_sheet": bmw_stats,
        "nebigoktug_dtc_tr_tsv": tr_stats,
    }
    return batch


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _check_common_invariants(batch: NormalizedBatch) -> None:
    assert isinstance(batch, NormalizedBatch), "ingest() must return NormalizedBatch"
    assert batch.sources, "no sources registered"
    for key, entry in batch.sources.items():
        assert (ROOT / key).exists(), f"registered source path missing: {key}"
        assert str(entry.get("license") or "").strip(), f"source {key} missing license"
        assert entry.get("confidence") in ALLOWED_CONFIDENCE, (
            f"source {key} bad confidence {entry.get('confidence')!r}"
        )
        low = key.lower()
        for token in FORBIDDEN_SOURCE_TOKENS:
            assert token not in low, f"forbidden source token {token!r} in {key}"
    for table, rows in batch.rows.items():
        for row in rows:
            assert row.get("vehicle_verified") == 0, f"{table}: vehicle_verified != 0"
            assert str(row.get("source") or "").strip(), f"{table}: missing source"
            assert row["source"] in batch.sources, (
                f"{table}: source not registered: {row['source']!r}"
            )
            assert str(row.get("license") or "").strip(), f"{table}: missing license"
            assert row.get("confidence") == CONF, (
                f"{table}: confidence != {CONF}: {row.get('confidence')!r}"
            )
            assert row.get("confidence") in ALLOWED_CONFIDENCE


def selftest() -> int:
    batch = ingest(DEFAULT_DATA_ROOT)
    _check_common_invariants(batch)

    # ---- Required sources registered ------------------------------------
    expected_sources = {
        DB_REL,
        DB_LICENSE_REL,
        BMW_CSV_REL,
        BMW_LICENSE_REL,
        BMW_SOURCES_REL,
        TR_TSV_REL,
    }
    assert expected_sources.issubset(set(batch.sources)), (
        f"missing registered sources: {sorted(expected_sources - set(batch.sources))}"
    )

    # ---- 1. Mercedes UnlockECU seedkey_refs -----------------------------
    seed_rows = batch.rows.get("seedkey_refs") or []
    assert len(seed_rows) == 3039, f"seedkey_refs rows != 3039: {len(seed_rows)}"
    seed_keys: set[tuple[str, str, str, str]] = set()
    for row in seed_rows:
        assert row["brand"] == _unlockecu_brand(row.get("provider"))
        assert row["kind"] == "unlockecu_ref"
        assert str(row["scope"]).startswith("unlockecu_mercedes_ref:")
        assert row["source"] == DB_REL
        assert row["license"] == LIC_UNLOCKECU
        assert str(row.get("name") or "").strip()
        assert str(row.get("provider") or "").strip()
        assert row.get("access_level") not in (None, "")
        assert isinstance(row.get("seed_length"), int) and row["seed_length"] > 0
        assert isinstance(row.get("key_length"), int) and row["key_length"] > 0
        key = (
            row["kind"],
            str(row["identifier"]).upper(),
            row["provider"],
            row["scope"],
        )
        assert key not in seed_keys, f"duplicate seedkey_refs key: {key}"
        seed_keys.add(key)
        keys_val = json.loads(row["keys"])
        assert isinstance(keys_val, dict), f"seedkey keys not dict: {row['identifier']}"
        assert set(keys_val) == {"seed_length", "key_length", "access_level"}, (
            f"unexpected keys payload for {row['identifier']}: {sorted(keys_val)}"
        )
        extra = json.loads(row["extra"])
        assert extra["format"] == "unlockecu_db_ref"
        assert extra["note"] == SEED_KEY_NOTE
        assert "Parameters" not in extra
        assert "parameters" not in {k.lower() for k in extra}
        assert extra.get("origin")
        assert isinstance(extra.get("parameter_count"), int)
        assert isinstance(extra.get("entry_index"), int)
        assert "parameters" not in {k.lower() for k in row}
    assert len(seed_keys) == 3039

    # ---- 1b. Mercedes ECU catalog ---------------------------------------
    ecu_rows = [
        r
        for r in (batch.rows.get("ecus") or [])
        if r.get("scope") == "unlockecu_ecu_catalog"
    ]
    assert len(ecu_rows) == 2237, f"UnlockECU ecus rows != 2237: {len(ecu_rows)}"
    ecu_keys: set[tuple[str, str, str, str]] = set()
    catalog_record_total = 0
    for row in ecu_rows:
        assert row["brand"] in set(UNLOCKECU_PROVIDER_BRANDS.values()) | {"mercedes"}
        assert row["kind"] == "unlockecu_ecu_ref"
        assert row["scope"] == "unlockecu_ecu_catalog"
        assert row["source"] == DB_REL
        assert row["license"] == LIC_UNLOCKECU
        assert str(row.get("name") or "").strip()
        assert str(row["identifier"]) == str(row["identifier"]).upper()
        key = (
            row["kind"],
            str(row["identifier"]).upper(),
            row["brand"],
            row["scope"],
        )
        assert key not in ecu_keys, f"duplicate ecu catalog key: {key}"
        ecu_keys.add(key)
        extra = json.loads(row["extra"])
        assert extra["format"] == "unlockecu_ecu_catalog"
        assert extra["note"] == ECU_CATALOG_NOTE
        for field in ("providers", "seed_lengths", "key_lengths", "access_levels"):
            assert isinstance(extra.get(field), list), f"missing {field} in ecu extra"
        catalog_record_total += int(extra["record_count"])
    assert len(ecu_keys) == 2237
    assert catalog_record_total == 3039, (
        f"ECU catalog record_count sum != 3039: {catalog_record_total}"
    )
    ecu_ids = {r["identifier"] for r in ecu_rows}
    assert "MED177" in ecu_ids and "MED177#2" in ecu_ids, (
        "expected MED177 case-collision handling with #2 suffix"
    )

    # ---- 1c. No algorithm Parameters secret values leaked ---------------
    raw_db = json.loads((ROOT / DB_REL).read_text(encoding="utf-8"))
    legitimate_parts: list[str] = []
    all_param_values: set[str] = set()
    for entry in raw_db:
        if not isinstance(entry, dict):
            continue
        legitimate_parts.extend(
            [
                str(entry.get("EcuName") or ""),
                str(entry.get("Provider") or ""),
                str(entry.get("Origin") or ""),
                str(entry.get("AccessLevel")),
                str(entry.get("SeedLength")),
                str(entry.get("KeyLength")),
            ]
        )
        for alias in entry.get("Aliases") or []:
            legitimate_parts.append(str(alias))
        for param in entry.get("Parameters") or []:
            if isinstance(param, dict):
                val = param.get("Value")
                if isinstance(val, str):
                    all_param_values.add(val)
    legitimate_blob = "\n".join(legitimate_parts)
    forbidden_values = {
        v for v in all_param_values if len(v) >= 6 and v not in legitimate_blob
    }
    assert len(forbidden_values) > 500, (
        f"unexpected forbidden secret candidate count: {len(forbidden_values)}"
    )
    emitted_blob = json.dumps(
        {"seedkey_refs": seed_rows, "ecus": ecu_rows},
        ensure_ascii=False,
        sort_keys=True,
        separators=(",", ":"),
    )
    assert "Parameters" not in emitted_blob, "literal Parameters key leaked into rows"
    for secret in forbidden_values:
        assert secret not in emitted_blob, "UnlockECU Parameters value leaked into rows"

    # ---- 2. BMW E-Sys cheat sheet -> proxi_coding -----------------------
    proxi_rows = [
        r
        for r in (batch.rows.get("proxi_coding") or [])
        if r.get("kind") == "bmw_fdl_cheatsheet"
    ]
    assert len(proxi_rows) == 1998, f"bmw_fdl_cheatsheet rows != 1998: {len(proxi_rows)}"
    distinct_functions = {r["identifier"] for r in proxi_rows}
    distinct_platforms = {r["platform"] for r in proxi_rows}
    assert len(distinct_functions) == 1314, (
        f"distinct FDL identifiers != 1314: {len(distinct_functions)}"
    )
    assert len(distinct_platforms) == 156, (
        f"distinct FDL platforms != 156: {len(distinct_platforms)}"
    )
    proxi_keys: set[tuple[str, str, str, str]] = set()
    for row in proxi_rows:
        assert row["brand"] == "bmw"
        assert row["scope"] == "bmw_esys_cheat_sheet"
        assert row["source"] == BMW_CSV_REL
        assert row["license"] == LIC_BMW
        assert str(row["identifier"]) == str(row["identifier"]).upper()
        assert str(row["platform"]) == str(row["platform"]).upper()
        assert row["feature"]
        assert row["notes"] is None or len(row["notes"]) <= 1000
        key = (row["kind"], row["identifier"], row["platform"], row["scope"])
        assert key not in proxi_keys, f"duplicate proxi key: {key}"
        proxi_keys.add(key)
        values = json.loads(row["values_json"])
        for field in ("values", "descriptions", "series", "sources"):
            assert isinstance(values.get(field), list), f"values_json missing {field}"
        assert len(values["values"]) <= 20
        assert len(values["descriptions"]) <= 20
        assert len(values["sources"]) <= 20
        extra = json.loads(row["extra"])
        assert extra["format"] == "bmw_esys_cheat_sheet_csv"
        assert extra["row_count"] >= 1
        assert extra["ecu"] and extra["function"]
    assert len(proxi_keys) == 1998
    assert sum(json.loads(r["extra"])["row_count"] for r in proxi_rows) == 2372

    # ---- 3. nebigoktug Turkish DTC glossary -> translations -------------
    trans_rows = [
        r
        for r in (batch.rows.get("translations") or [])
        if str(r.get("context") or "").upper() == "DTC_GLOSSARY_NEBIGOKTUG"
    ]
    assert len(trans_rows) == 269, (
        f"translations context DTC_GLOSSARY_NEBIGOKTUG != 269: {len(trans_rows)}"
    )
    trans_keys: set[tuple[str, str, str, str]] = set()
    by_key: dict[str, str] = {}
    for row in trans_rows:
        assert row["locale"] == "tr"
        assert row["scope"] == "wp19_tr_dtc_tsv"
        assert row["source"] == TR_TSV_REL
        assert row["license"] == LIC_TR_TSV
        assert str(row["key"]) == str(row["key"]).upper()
        assert str(row.get("value") or "").strip()
        key = (row["locale"], str(row["context"]).upper(), row["key"], row["scope"])
        assert key not in trans_keys, f"duplicate translations key: {key}"
        trans_keys.add(key)
        by_key[row["key"]] = row["value"]
        extra = json.loads(row["extra"])
        assert extra["format"] == "dtc_tr_tsv_nebigoktug"
        assert extra["source_file"] == TR_TSV_REL
        assert extra["natural_tr"] is True
    assert len(trans_keys) == 269
    assert by_key.get("P0016") == (
        "Krank/eksantrik konumu uyumsuz (1. sıra, sensör A)"
    ), f"P0016 translation mismatch: {by_key.get('P0016')!r}"
    turkish_chars = set("çğıöşüÇĞİÖŞÜ")
    turkish_count = sum(
        1 for value in by_key.values() if any(ch in turkish_chars for ch in value)
    )
    assert turkish_count >= 260, (
        f"expected natural Turkish text across TSV, only {turkish_count}/269 have TR chars"
    )
    # Exact row count matches raw TSV lines (no malformed lines expected).
    raw_tr_lines = [
        ln for ln in (ROOT / TR_TSV_REL).read_text(encoding="utf-8-sig").splitlines()
    ]
    assert len(raw_tr_lines) == 269

    stats = batch.stats.get(MODULE) or {}
    print(batch.summary())
    print(
        "mb_bmw_tr_wp19b.selftest OK: "
        f"rows={sum(batch.counts().values())} "
        f"seedkey_refs={len(seed_rows)} "
        f"unlockecu_ecus={len(ecu_rows)} "
        f"proxi_bmw_fdl={len(proxi_rows)} "
        f"fdl_identifiers={len(distinct_functions)} "
        f"fdl_platforms={len(distinct_platforms)} "
        f"translations_tr={len(trans_rows)} "
        f"turkish_text_rows={turkish_count} "
        f"forbidden_param_values_checked={len(forbidden_values)} "
        f"sources={len(batch.sources)}"
    )
    print("stats:", json_compact(stats))
    return 0


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    if "--selftest" in args:
        try:
            return selftest()
        except AssertionError as exc:
            print(f"mb_bmw_tr_wp19b.selftest FAILED: {exc}", file=sys.stderr)
            return 1
        except Exception as exc:  # noqa: BLE001
            print(f"mb_bmw_tr_wp19b.selftest ERROR: {exc}", file=sys.stderr)
            return 1
    data_root: Path | str = DEFAULT_DATA_ROOT
    for i, arg in enumerate(args):
        if arg == "--data-root" and i + 1 < len(args):
            data_root = Path(args[i + 1])
    batch = ingest(data_root)
    if "--json" in args:
        out = {
            "module": MODULE,
            "counts": batch.counts(),
            "sources": list(batch.sources.values()),
            "stats": batch.stats,
        }
        print(json.dumps(out, ensure_ascii=False, indent=2, sort_keys=True))
    else:
        print(batch.summary())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
