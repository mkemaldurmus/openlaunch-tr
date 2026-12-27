#!/usr/bin/env python3
"""Shared NormalizedBatch contract for WP18-B ingestors.

Every ``tools/ingestors/<name>.py`` module must expose::

    def ingest(data_root: Path | str | None = None) -> NormalizedBatch

Rows are plain dicts whose column names follow ``TABLE_COLUMNS`` in
``tools/build_unified_sqlite.py`` plus provenance fields:

* ``source``          repo-relative path key (e.g. ``data/vag/...``)
* ``license``         license string (never silently dropped)
* ``confidence``      one of ``ALLOWED_CONFIDENCE``
* ``vehicle_verified`` always ``0`` (false)

The builder merges rows through its ``RowMerger`` so duplicate keys are
deduplicated with provenance/conflict preservation. Ingestors must never
write upstream ``data/`` bytes or touch the network.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any, Iterable

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_DATA_ROOT = ROOT / "data"

# Confidence merge precedence (used by tools/build_unified_sqlite.py's
# RowMerger with max(CONF_RANK)): relative order of the pre-existing
# non-glossary entries stays oem_manual < forum_reported < imported_unverified;
# generic_sae_tr_backfill is the generic SAE Turkish DTC fallback tier
# (above imported_unverified, below true TR glossary rows); auto_glossary_tr
# and multi_source_confirmed sit above imported_unverified so TR glossary rows
# are not silently downgraded when merged with pre-existing imported rows,
# with multi_source_confirmed highest.
ALLOWED_CONFIDENCE = (
    "oem_manual",
    "forum_reported",
    "imported_unverified",
    "generic_sae_tr_backfill",
    "auto_glossary_tr",
    "multi_source_confirmed",
)

# Base data tables that ingestors may populate (sources/wmi etc. included).
TABLE_NAMES = (
    "dtcs",
    "dids_pids",
    "proxi_coding",
    "ecus",
    "seedkey_refs",
    "routines",
    "can_messages",
    "manuals",
    "translations",
    "wmi",
    "ecu_topology",
)

PROVENANCE_FIELDS = ("source", "sources", "license", "tier", "confidence", "vehicle_verified")

JSON_DEFAULT_FIELDS = {
    "dtcs": {"aliases": "[]", "related_codes": "[]", "extra": "{}", "conflicts": "[]"},
    "dids_pids": {"aliases": "[]", "extra": "{}", "conflicts": "[]"},
    "proxi_coding": {"values_json": "{}", "aliases": "[]", "extra": "{}", "conflicts": "[]"},
    "ecus": {"keys": "{}", "aliases": "[]", "extra": "{}", "conflicts": "[]"},
    "seedkey_refs": {"keys": "[]", "aliases": "[]", "extra": "{}", "conflicts": "[]"},
    "routines": {"extra": "{}", "conflicts": "[]"},
    "can_messages": {"fields_json": "{}", "extra": "{}", "conflicts": "[]"},
    "manuals": {"keywords": "{}", "extra": "{}", "conflicts": "[]"},
    "translations": {"extra": "{}", "conflicts": "[]"},
    "wmi": {"extra": "{}", "conflicts": "[]"},
    "ecu_topology": {"extra": "{}", "conflicts": "[]"},
}


def json_compact(obj: Any) -> str:
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def clean_text(value: Any) -> str | None:
    if value is None:
        return None
    if isinstance(value, (dict, list, tuple, set)):
        return json_compact(value)
    s = str(value).strip()
    return s if s else None


def rel_source(path: Path | str | None, data_root: Path | None = None) -> str | None:
    """Normalize a path into a repo-relative source key (``data/...``)."""
    if path is None:
        return None
    p = Path(path)
    root = ROOT.resolve()
    if p.is_absolute():
        try:
            return p.resolve().relative_to(root).as_posix()
        except ValueError:
            if data_root is not None:
                try:
                    return "data/" + p.resolve().relative_to(Path(data_root).resolve()).as_posix()
                except ValueError:
                    pass
            return p.as_posix()
    text = p.as_posix().lstrip("./")
    if text.startswith("data/"):
        return text
    if data_root is not None:
        try:
            candidate = (Path(data_root) / p).resolve()
            return candidate.relative_to(root).as_posix()
        except Exception:
            pass
    return "data/" + text


def normalize_row(table: str, row: dict, *, default_source: str | None = None,
                  default_license: str = "unspecified",
                  default_confidence: str = "imported_unverified") -> dict:
    if table not in TABLE_NAMES:
        raise ValueError(f"unknown unified table {table!r}")
    out = dict(row)
    source = out.get("source") or default_source
    if not source:
        raise ValueError(f"{table} row missing required source: {row!r}")
    out["source"] = str(source)
    out["license"] = str(out.get("license") or default_license or "unspecified")
    confidence = str(out.get("confidence") or default_confidence)
    if confidence not in ALLOWED_CONFIDENCE:
        raise ValueError(f"{table} row has invalid confidence {confidence!r}")
    out["confidence"] = confidence
    out["vehicle_verified"] = 0
    for field, default in JSON_DEFAULT_FIELDS.get(table, {}).items():
        if out.get(field) is None:
            out[field] = default
        elif isinstance(out[field], (dict, list)):
            out[field] = json_compact(out[field])
        else:
            out[field] = str(out[field])
    # Scalar cleanup: keep ints (e.g. byte_index/seed_length) as ints, trim str.
    for key, value in list(out.items()):
        if key in ("byte_index", "seed_length", "key_length", "chars", "tx_id", "rx_id"):
            if value is None:
                continue
            if isinstance(value, str):
                try:
                    out[key] = int(value)
                except ValueError:
                    out[key] = None
            continue
        if key in ("vehicle_verified", "source", "license", "confidence", "sources", "tier"):
            continue
        if value is None:
            continue
        if isinstance(value, (dict, list)):
            out[key] = json_compact(value)
        elif isinstance(value, str):
            out[key] = value.strip()
    return out


class NormalizedBatch:
    """Accumulates normalized rows, source registry entries and quarantine."""

    def __init__(self, module: str = "ingestor"):
        self.module = module
        self.rows: dict[str, list[dict]] = {t: [] for t in TABLE_NAMES}
        self.sources: dict[str, dict] = {}
        self.quarantined: list[dict] = []
        self.stats: dict[str, Any] = {}

    # -- sources -----------------------------------------------------------
    def add_source(self, path: Path | str, *, kind: str, title: str | None = None,
                   license: str = "unspecified", confidence: str = "imported_unverified",
                   tier: str | None = None, url: str | None = None,
                   notes: str | None = None, records: int = 0) -> str:
        key = rel_source(path)
        if not key:
            raise ValueError("source path required")
        entry = self.sources.get(key)
        if entry is None:
            self.sources[key] = {
                "path": key,
                "kind": kind,
                "title": title or Path(key).name,
                "license": license or "unspecified",
                "confidence": confidence if confidence in ALLOWED_CONFIDENCE else "imported_unverified",
                "tier": tier,
                "url": url,
                "notes": notes,
                "records": int(records),
            }
        else:
            if title and (entry["title"] == Path(key).name or not entry["title"]):
                entry["title"] = title
            if url and not entry["url"]:
                entry["url"] = url
            if notes and not entry["notes"]:
                entry["notes"] = notes
            if license and entry["license"] == "unspecified":
                entry["license"] = license
            if tier and not entry["tier"]:
                entry["tier"] = tier
            entry["records"] += int(records)
        return key

    # -- rows --------------------------------------------------------------
    def add_row(self, table: str, row: dict, *, source: Path | str | None = None,
                license: str = "unspecified", confidence: str = "imported_unverified",
                tier: str | None = None) -> dict:
        src = rel_source(source) if source is not None else row.get("source")
        normalized = normalize_row(
            table,
            row,
            default_source=src,
            default_license=license,
            default_confidence=confidence,
        )
        if tier and not normalized.get("tier"):
            normalized["tier"] = tier
        self.rows[table].append(normalized)
        return normalized

    def add_rows(self, table: str, rows: Iterable[dict], *, source: Path | str | None = None,
                 license: str = "unspecified", confidence: str = "imported_unverified",
                 tier: str | None = None) -> int:
        n = 0
        for row in rows:
            self.add_row(
                table,
                row,
                source=source,
                license=license,
                confidence=confidence,
                tier=tier,
            )
            n += 1
        return n

    def add_quarantine(self, path: Path | str, reason: str) -> None:
        self.quarantined.append({"path": rel_source(path) or str(path), "reason": str(reason)})

    # -- reporting ---------------------------------------------------------
    def counts(self) -> dict[str, int]:
        return {t: len(rows) for t, rows in self.rows.items() if rows}

    def to_dict(self) -> dict:
        return {
            "module": self.module,
            "rows": {t: rows for t, rows in self.rows.items() if rows},
            "sources": list(self.sources.values()),
            "quarantined": list(self.quarantined),
            "stats": dict(self.stats),
        }

    def summary(self) -> str:
        counts = self.counts()
        total = sum(counts.values())
        return f"{self.module}: rows={total} " + " ".join(
            f"{t}={n}" for t, n in sorted(counts.items())
        )


def resolve_data_root(data_root: Path | str | None = None) -> Path:
    if data_root is None:
        return DEFAULT_DATA_ROOT
    p = Path(data_root)
    if not p.is_absolute():
        if (ROOT / p).exists():
            return (ROOT / p).resolve()
        return p.resolve()
    return p


def selftest_cli(ingest_fn, module_name: str, checks_fn=None) -> int:
    """Shared ``--selftest`` driver.

    ``ingest_fn(data_root) -> NormalizedBatch``.
    ``checks_fn(batch, data_root)`` may raise AssertionError on failure.
    """
    batch = ingest_fn(DEFAULT_DATA_ROOT)
    if not isinstance(batch, NormalizedBatch):
        raise AssertionError(f"{module_name}.ingest() must return NormalizedBatch")
    counts = batch.counts()
    total = sum(counts.values())
    if total <= 0:
        raise AssertionError(f"{module_name}: ingest() returned 0 rows")
    if not batch.sources:
        raise AssertionError(f"{module_name}: ingest() registered 0 sources")
    for table, rows in batch.rows.items():
        for row in rows:
            if row.get("vehicle_verified") != 0:
                raise AssertionError(f"{module_name}: {table} row vehicle_verified != 0")
            if not row.get("source"):
                raise AssertionError(f"{module_name}: {table} row missing source")
            if not row.get("license"):
                raise AssertionError(f"{module_name}: {table} row missing license")
            if row.get("confidence") not in ALLOWED_CONFIDENCE:
                raise AssertionError(f"{module_name}: {table} row bad confidence")
    if checks_fn is not None:
        checks_fn(batch, DEFAULT_DATA_ROOT)
    print(batch.summary())
    print(f"{module_name}.selftest OK: rows={total} sources={len(batch.sources)}")
    return 0


if __name__ == "__main__":
    # Simple sanity check of the contract module itself.
    b = NormalizedBatch("common")
    b.add_source("data/example", kind="test", license="MIT", records=1)
    b.add_row("dtcs", {"code": "P0000", "brand": "generic", "title": "Example"},
              source="data/example", license="MIT")
    print(json.dumps(b.counts()))
    print(b.summary())
    sys.exit(0)
