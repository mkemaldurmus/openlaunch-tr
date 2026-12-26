#!/usr/bin/env python3
"""WP19-B VAG sub-brand coding tags, Simos DTC/box-code tables and deep-hunt refs.

Consumes only local, read-only corpora under ``data/vag/``:

* ``ross-tech/procedures_and_coding.json`` (785 pages)
* ``community_coding/carscanner_coding_guides.json`` (7 pages)
* ``wp18_deep_hunt/kanaduchi-vwcoding/docs/**/*.md`` (202 guides)
* ``vw-flash/data/dtcs.csv`` (657 rows) and ``box_codes.csv`` (435 rows)
* ``wp19_deep_hunt/`` reference metadata for sgo-reader, unpacksgo,
  ergissvag-can-esp32 and dq250-mqb-bench-flash.

The duplicate ``wp19_deep_hunt/dtc-database`` (Wal33D) is deliberately never
read or registered.  Everything stays stdlib-only/offline, preserves provenance
and keeps ``vehicle_verified == 0`` with ``confidence == imported_unverified``.

CLI::

    python3 tools/ingestors/vag_wp19b.py --selftest
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import re
import sys
from collections import Counter
from pathlib import Path
from typing import Any

try:  # package import (tools.ingestors.vag_wp19b) or direct CLI execution
    from .common import (
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        ROOT,
        NormalizedBatch,
        resolve_data_root,
        selftest_cli,
    )
except ImportError:  # pragma: no cover - direct CLI execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        ROOT,
        NormalizedBatch,
        resolve_data_root,
        selftest_cli,
    )

MODULE_NAME = "vag_wp19b"
CONF = "imported_unverified"

LIC_UNSPECIFIED = "unspecified"
LIC_MIT = "MIT"
LIC_AGPL3 = "AGPL-3.0"
LIC_GPL3 = "GPL-3.0"
LIC_BSD2 = "BSD-2-Clause"

WPG19_ROOT_REL = "data/vag/wp19_deep_hunt"
FORBIDDEN_SOURCE_FRAGMENT = "wp19_deep_hunt/dtc-database"


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------
def _read_text(path: Path) -> str:
    return path.read_bytes().decode("utf-8", errors="replace")


def _rel_key(data_root: Path, path: Path) -> str:
    """Repo-relative ``data/...`` source key for a path under ``data_root``."""
    root = data_root.resolve()
    try:
        rel = path.resolve().relative_to(root)
    except ValueError:
        rel = path.relative_to(data_root)
    return "data/" + rel.as_posix()


def _add_source(
    batch: NormalizedBatch,
    data_root: Path,
    path: Path,
    *,
    kind: str,
    license: str,
    title: str | None = None,
    notes: str | None = None,
    records: int = 0,
    url: str | None = None,
) -> str:
    key = _rel_key(data_root, path)
    batch.add_source(
        key,
        kind=kind,
        title=title or path.name,
        license=license,
        confidence=CONF,
        notes=notes,
        records=records,
        url=url,
    )
    return key


def _slug(text: str, maxlen: int = 80) -> str:
    s = re.sub(r"[^a-z0-9]+", "-", str(text).lower()).strip("-")
    return s[:maxlen].strip("-") or "page"


def _dedupe_page_key(seen: set[str], base: str, fallback: str = "page") -> str:
    key = base or fallback
    if key not in seen:
        seen.add(key)
        return key
    idx = 2
    while f"{key}-{idx}" in seen:
        idx += 1
    out = f"{key}-{idx}"
    seen.add(out)
    return out


def _sanitize_upper(text: str) -> str:
    s = re.sub(r"[^A-Za-z0-9._-]+", "_", str(text).strip()).strip("_")
    return (s or "ITEM").upper()


def _excerpt(text: str, limit: int = 800) -> str:
    collapsed = re.sub(r"\s+", " ", str(text or "")).strip()
    return collapsed[:limit]


def _feature_title(title: str, fallback: str, limit: int = 160) -> str:
    s = re.sub(r"\s+", " ", str(title or "")).strip()
    return (s or fallback)[:limit]


def _title_from_markdown(text: str, fallback: str) -> str:
    for line in text.splitlines():
        s = line.strip()
        if s.startswith("#"):
            heading = s.lstrip("#").strip()
            if heading:
                return heading[:160]
    return fallback


def _title_from_carscanner(text: str, fallback: str) -> str:
    first = ""
    for line in text.splitlines():
        if line.strip():
            first = line.strip()
            break
    for marker in (" Skip to content", " Skip to main content"):
        if marker in first:
            first = first.split(marker, 1)[0]
    first = re.sub(r"\s+", " ", first).strip(" -–—:|")
    return (first or fallback)[:160]


def _csv_rows(path: Path) -> list[dict[str, str]]:
    raw = path.read_bytes().decode("utf-8-sig", errors="replace")
    return list(csv.DictReader(io.StringIO(raw)))


# ---------------------------------------------------------------------------
# 1) Sub-brand / platform coding tags -> proxi_coding (kind vag_coding_tag)
# ---------------------------------------------------------------------------
_BRAND_TAGS = ("audi", "skoda", "seat", "cupra")
_PLATFORM_TAGS = ("dsg", "dq200", "dq250", "dq381", "dq500", "mqb", "pq25", "pq35", "meb")

_BRAND_TAG_RE = re.compile(r"\b(audi|skoda|škoda|seat|cupra)\b", re.IGNORECASE)
_PLATFORM_TAG_RE = re.compile(
    r"\b(dsg|dq200|dq250|dq381|dq500|mqb|pq25|pq35|meb)\b", re.IGNORECASE
)

_KANADUCHI_MODELS: dict[str, tuple[str, ...]] = {
    "skoda": ("octavia", "superb", "kodiaq", "fabia"),
    "seat": ("leon", "ibiza", "ateca"),
    "cupra": ("formentor", "born"),
    "audi": ("a3", "a4", "a6", "q7", "q5", "audi"),
}
_KANADUCHI_MODEL_RES = {
    brand: re.compile(r"\b(" + "|".join(models) + r")\b", re.IGNORECASE)
    for brand, models in _KANADUCHI_MODELS.items()
}


def _detect_tags(text: str) -> tuple[Counter[str], dict[str, int], Counter[str]]:
    """Return (tag_counts, brand_hits, model_hits) for one page/document."""
    tag_counts: Counter[str] = Counter()
    for m in _BRAND_TAG_RE.finditer(text):
        tag = m.group(1).lower()
        if tag == "škoda":
            tag = "skoda"
        tag_counts[tag] += 1
    for m in _PLATFORM_TAG_RE.finditer(text):
        tag_counts[m.group(1).lower()] += 1
    return tag_counts, {}, Counter()


def _kanaduchi_tag_counts(text: str) -> tuple[Counter[str], dict[str, int], Counter[str]]:
    """Kanaduchi docs also infer sub-brands from model names (octavia->skoda...)."""
    tag_counts, _, _ = _detect_tags(text)
    model_hits: Counter[str] = Counter()
    for brand, rx in _KANADUCHI_MODEL_RES.items():
        for m in rx.finditer(text):
            model = m.group(1).lower()
            model_hits[model] += 1
    for brand, models in _KANADUCHI_MODELS.items():
        inferred = 0
        for model in models:
            count = model_hits.get(model, 0)
            if not count:
                continue
            # "audi" is both a direct brand token and listed as an Audi model;
            # it is already counted in tag_counts["audi"], so do not double it.
            if model == brand:
                continue
            inferred += count
        if inferred:
            tag_counts[brand] += inferred
    brand_hits: dict[str, int] = {}
    for brand in _BRAND_TAGS:
        direct = tag_counts.get(brand, 0)
        if direct:
            brand_hits[brand] = direct
    return tag_counts, brand_hits, model_hits


def _emit_proxi_tag_rows(
    batch: NormalizedBatch,
    *,
    source: str,
    license: str,
    scope: str,
    fmt: str,
    page_key: str,
    title: str,
    text: str,
    tags: list[str],
    tag_counts: Counter[str],
    brand_hits: dict[str, int],
    model_hits: Counter[str],
) -> int:
    tags = sorted(tags)
    if not tags:
        return 0
    excerpt = _excerpt(text, 800)
    feature = _feature_title(title, page_key)
    common_extra: dict[str, Any] = {
        "format": fmt,
        "source_file": source,
        "tags": tags,
        "brand_hits": dict(sorted(brand_hits.items())),
        "tag_counts": {k: int(tag_counts[k]) for k in tags},
    }
    if model_hits:
        common_extra["model_hits"] = dict(sorted(model_hits.items()))
    rows = 0
    for tag in tags:
        brand = tag if tag in _BRAND_TAGS else "vag"
        ident = f"{scope}:{page_key}:{tag}"
        extra = dict(common_extra)
        extra["detected_tag"] = tag
        extra["detected_brand"] = brand
        batch.add_row(
            "proxi_coding",
            {
                "kind": "vag_coding_tag",
                "identifier": ident,
                "brand": brand,
                "platform": tag,
                "scope": scope,
                "byte_index": None,
                "bit_mask": None,
                "feature": feature,
                "values_json": {
                    "tags": tags,
                    "mentions": int(tag_counts[tag]),
                },
                "notes": excerpt,
                "aliases": sorted({tag, "vag"}),
                "extra": extra,
            },
            source=source,
            license=license,
            confidence=CONF,
        )
        rows += 1
    return rows


def _ingest_ross_tech_tags(batch: NormalizedBatch, data_root: Path) -> int:
    path = data_root / "vag/ross-tech/procedures_and_coding.json"
    if not path.is_file():
        return 0
    try:
        root = json.loads(_read_text(path))
    except Exception:
        batch.add_quarantine(_rel_key(data_root, path), "malformed JSON")
        return 0
    pages = root.get("pages", []) if isinstance(root, dict) else []
    src = _rel_key(data_root, path)
    seen: set[str] = set()
    total = 0
    for idx, item in enumerate(pages):
        if not isinstance(item, dict):
            continue
        title = str(item.get("title") or "").strip()
        summary = str(item.get("summary") or "").strip()
        if not title and not summary:
            continue
        text = f"{title}\n{summary}".strip()
        tag_counts, brand_hits, model_hits = _detect_tags(text)
        if not tag_counts:
            continue
        page_key = _dedupe_page_key(seen, _slug(title or f"page-{idx}"), f"page-{idx}")
        total += _emit_proxi_tag_rows(
            batch,
            source=src,
            license=LIC_UNSPECIFIED,
            scope="ross_tech_coding",
            fmt="json",
            page_key=page_key,
            title=title or f"Ross-Tech page {idx}",
            text=text,
            tags=list(tag_counts),
            tag_counts=tag_counts,
            brand_hits=brand_hits,
            model_hits=model_hits,
        )
    _add_source(
        batch,
        data_root,
        path,
        kind="vag_json",
        license=LIC_UNSPECIFIED,
        title=path.name,
        notes="Ross-Tech wiki procedures/coding pages; multi-brand tag extraction for proxi_coding",
        records=total,
    )
    return total


def _ingest_carscanner_tags(batch: NormalizedBatch, data_root: Path) -> int:
    path = data_root / "vag/community_coding/carscanner_coding_guides.json"
    if not path.is_file():
        return 0
    try:
        root = json.loads(_read_text(path))
    except Exception:
        batch.add_quarantine(_rel_key(data_root, path), "malformed JSON")
        return 0
    pages = root.get("pages", []) if isinstance(root, dict) else []
    src = _rel_key(data_root, path)
    seen: set[str] = set()
    total = 0
    for idx, item in enumerate(pages):
        if not isinstance(item, dict):
            continue
        url = str(item.get("url") or "").strip()
        text = str(item.get("text") or "").strip()
        if not text:
            continue
        tag_counts, brand_hits, model_hits = _detect_tags(text)
        if not tag_counts:
            continue
        url_path = re.sub(r"^https?://[^/]+", "", url).strip("/")
        page_key = _dedupe_page_key(seen, _slug(url_path or f"page-{idx}"), f"page-{idx}")
        total += _emit_proxi_tag_rows(
            batch,
            source=src,
            license=LIC_UNSPECIFIED,
            scope="carscanner_coding",
            fmt="json",
            page_key=page_key,
            title=_title_from_carscanner(text, url or page_key),
            text=text,
            tags=list(tag_counts),
            tag_counts=tag_counts,
            brand_hits=brand_hits,
            model_hits=model_hits,
        )
    _add_source(
        batch,
        data_root,
        path,
        kind="vag_json",
        license=LIC_UNSPECIFIED,
        title=path.name,
        notes="Car Scanner coding guide pages; multi-brand/platform tag extraction",
        records=total,
    )
    return total


def _ingest_kanaduchi_tags(batch: NormalizedBatch, data_root: Path) -> int:
    base = data_root / "vag/wp18_deep_hunt/kanaduchi-vwcoding/docs"
    if not base.is_dir():
        return 0
    files = sorted(p for p in base.rglob("*.md") if p.is_file())
    total = 0
    files_with_rows = 0
    for path in files:
        text = _read_text(path)
        tag_counts, brand_hits, model_hits = _kanaduchi_tag_counts(text)
        if not tag_counts:
            continue
        src = _rel_key(data_root, path)
        rel = path.relative_to(base).as_posix()
        page_key = rel
        title = _title_from_markdown(text, path.stem)
        rows = _emit_proxi_tag_rows(
            batch,
            source=src,
            license=LIC_UNSPECIFIED,
            scope="kanaduchi_coding",
            fmt="markdown",
            page_key=page_key,
            title=title,
            text=text,
            tags=list(tag_counts),
            tag_counts=tag_counts,
            brand_hits=brand_hits,
            model_hits=model_hits,
        )
        if rows:
            files_with_rows += 1
            _add_source(
                batch,
                data_root,
                path,
                kind="vag_md",
                license=LIC_UNSPECIFIED,
                title=rel,
                notes="kanaduchi-vwcoding Markdown coding guide; sub-brand/platform tag extraction",
                records=rows,
            )
        total += rows
    batch.stats["kanaduchi_tag_files"] = {"processed": files_with_rows, "total_md": len(files)}
    return total


def _ingest_coding_tags(batch: NormalizedBatch, data_root: Path) -> dict[str, Any]:
    ross = _ingest_ross_tech_tags(batch, data_root)
    carscanner = _ingest_carscanner_tags(batch, data_root)
    kanaduchi = _ingest_kanaduchi_tags(batch, data_root)
    rows = batch.rows["proxi_coding"]
    brand_counts = Counter(r.get("brand") or "" for r in rows)
    platform_counts = Counter(r.get("platform") or "" for r in rows)
    scope_counts = Counter(r.get("scope") or "" for r in rows)
    stats = {
        "total": len(rows),
        "ross_tech": ross,
        "carscanner": carscanner,
        "kanaduchi": kanaduchi,
        "brand_counts": dict(sorted(brand_counts.items())),
        "platform_counts": dict(sorted(platform_counts.items())),
        "scope_counts": dict(sorted(scope_counts.items())),
    }
    batch.stats["vag_coding_tags"] = stats
    return stats


# ---------------------------------------------------------------------------
# 2) vw-flash Simos DTC table -> dtcs (657 rows)
# ---------------------------------------------------------------------------
def _ingest_vw_flash_dtcs(batch: NormalizedBatch, data_root: Path) -> int:
    path = data_root / "vag/vw-flash/data/dtcs.csv"
    if not path.is_file():
        return 0
    src = _rel_key(data_root, path)
    rows = 0
    seen_codes: set[str] = set()
    for idx, r in enumerate(_csv_rows(path), 1):
        decimal_code = (r.get("code") or "").strip()
        pcode = (r.get("pcode") or "").strip()
        name = (r.get("name") or "").strip()
        symbol = (r.get("symbol") or "").strip()
        if not decimal_code and not pcode:
            continue
        code = decimal_code or pcode
        if code in seen_codes:
            continue
        seen_codes.add(code)
        aliases: list[str] = []
        for item in (pcode, symbol):
            if item and item not in aliases:
                aliases.append(item)
        batch.add_row(
            "dtcs",
            {
                "code": code,
                "brand": "vag",
                "scope": "vw_flash_simos_dtc",
                "title": name or pcode or code,
                "description": symbol,
                "system": "VW Flash (Simos)",
                "category": "manufacturer",
                "aliases": aliases,
                "extra": {
                    "decimal_code": decimal_code,
                    "pcode": pcode,
                    "symbol": symbol,
                    "name": name,
                    "format": "csv",
                    "source_row": idx,
                },
            },
            source=src,
            license=LIC_BSD2,
            confidence=CONF,
        )
        rows += 1
    _add_source(
        batch,
        data_root,
        path,
        kind="vag_csv",
        license=LIC_BSD2,
        title=path.name,
        notes="vw-flash Simos 5-digit decimal DTC <-> P-code <-> firmware symbol table",
        records=rows,
    )
    batch.stats["vw_flash_simos_dtcs"] = {"rows": rows}
    return rows


# ---------------------------------------------------------------------------
# 3) vw-flash Simos box-code matrix -> ecus (435 rows)
# ---------------------------------------------------------------------------
def _ingest_vw_flash_box_codes(batch: NormalizedBatch, data_root: Path) -> int:
    path = data_root / "vag/vw-flash/data/box_codes.csv"
    if not path.is_file():
        return 0
    src = _rel_key(data_root, path)
    rows = 0
    used_identifiers: set[str] = set()
    base_seen: Counter[str] = Counter()
    for idx, r in enumerate(_csv_rows(path), 1):
        box_code = (r.get("box_code") or "").strip()
        box_version = (r.get("box_version") or "").strip()
        engine_name = (r.get("engine_name") or "").strip()
        if not box_code and not box_version and not engine_name:
            continue
        base = f"{box_code or 'unknown'}:{box_version or 'unknown'}"
        base_seen[base] += 1
        ident = base
        if base_seen[base] > 1 or ident in used_identifiers:
            ident = f"{base}:{idx}"
        while ident in used_identifiers:
            ident = f"{ident}_{idx}"
        used_identifiers.add(ident)
        extra_fields = {k: (v or "").strip() for k, v in r.items()}
        extra_fields["format"] = "csv"
        extra_fields["source_row"] = idx
        aliases = ["vag", "audi", "skoda", "seat"]
        for item in (box_code, box_version, engine_name):
            if item and item not in aliases:
                aliases.append(item)
        batch.add_row(
            "ecus",
            {
                "kind": "simos_box_code",
                "identifier": ident,
                "name": f"{box_code} {box_version} {engine_name}".strip(),
                "brand": "volkswagen",
                "scope": "simos_box_codes",
                "platform": engine_name or None,
                "part_number": box_code or None,
                "engine": engine_name or None,
                "vehicle": None,
                "tx_id": None,
                "rx_id": None,
                "protocol": "UDS",
                "keys": {},
                "aliases": aliases,
                "extra": extra_fields,
            },
            source=src,
            license=LIC_BSD2,
            confidence=CONF,
        )
        rows += 1
    _add_source(
        batch,
        data_root,
        path,
        kind="vag_csv",
        license=LIC_BSD2,
        title=path.name,
        notes="vw-flash Simos10/12/18 ECU box-code/version matrix (VW/Audi/Skoda/SEAT)",
        records=rows,
    )
    batch.stats["vw_flash_simos_box_codes"] = {"rows": rows}
    return rows


# ---------------------------------------------------------------------------
# 4a) sgo-reader real .sgo fixtures -> manuals (kind sgo_fixture)
# ---------------------------------------------------------------------------
_SGO_URL = "https://github.com/calledit/SGML_Object_File_reader"


def _ingest_sgo_fixtures(batch: NormalizedBatch, data_root: Path) -> int:
    base = data_root / "vag/wp19_deep_hunt/sgo-reader/test_data"
    if not base.is_dir():
        return 0
    files = sorted(p for p in base.glob("*.sgo") if p.is_file())
    rows = 0
    for path in files:
        src = _rel_key(data_root, path)
        size = path.stat().st_size
        ident = _sanitize_upper(path.name)
        content = (
            f"SGO v2 binary test fixture reference: {path.name} ({size} bytes). "
            "MIT-licensed calledit/SGML_Object_File_reader fixture; binary is not "
            "embedded in SQLite; reference metadata only."
        )
        batch.add_row(
            "manuals",
            {
                "kind": "sgo_fixture",
                "identifier": ident,
                "title": path.name,
                "path": src,
                "url": _SGO_URL,
                "chars": len(content),
                "keywords": {
                    "repo": "sgo-reader",
                    "format": "sgo",
                    "size_bytes": size,
                },
                "content": content,
                "brand": "vag",
                "scope": "vag_sgo_fixtures",
                "extra": {
                    "format": "sgo",
                    "size_bytes": size,
                    "note": "MIT fixture reference - binary not indexed",
                    "license_note": "MIT fixture reference",
                    "repo": "sgo-reader",
                    "source_file": src,
                    "extension": path.suffix.lower(),
                },
            },
            source=src,
            license=LIC_MIT,
            confidence=CONF,
        )
        rows += 1
        _add_source(
            batch,
            data_root,
            path,
            kind="sgo_fixture",
            license=LIC_MIT,
            title=path.name,
            notes="Real SGO v2 test fixture from MIT-licensed calledit/SGML_Object_File_reader",
            records=1,
            url=_SGO_URL,
        )
    batch.stats["sgo_fixtures"] = {"rows": rows, "files": [p.name for p in files]}
    return rows


# ---------------------------------------------------------------------------
# 4b) unpacksgo ECU memory maps -> ecus (kind sgo_memory_map)
# ---------------------------------------------------------------------------
_UNPACKSGO_URL = "https://github.com/prj/unpacksgo"


def _ingest_unpacksgo_maps(batch: NormalizedBatch, data_root: Path) -> int:
    base = data_root / "vag/wp19_deep_hunt/unpacksgo"
    if not base.is_dir():
        return 0
    files = sorted(p for p in base.glob("*.map") if p.is_file())
    rows = 0
    for path in files:
        text = _read_text(path)
        src = _rel_key(data_root, path)
        stem = path.stem
        ident = stem.upper()
        lines = len(text.splitlines())
        preview = text[:400]
        batch.add_row(
            "ecus",
            {
                "kind": "sgo_memory_map",
                "identifier": ident,
                "name": stem,
                "brand": "vag",
                "scope": "vag_sgo_memory_map",
                "platform": None,
                "part_number": None,
                "engine": None,
                "vehicle": None,
                "tx_id": None,
                "rx_id": None,
                "protocol": None,
                "keys": {},
                "aliases": sorted({stem, "sgo", "vag"}),
                "extra": {
                    "format": "unpacksgo-map",
                    "lines": lines,
                    "preview": preview,
                    "size_bytes": path.stat().st_size,
                    "file": path.name,
                    "repo": "unpacksgo",
                    "source_file": src,
                },
            },
            source=src,
            license=LIC_AGPL3,
            confidence=CONF,
        )
        rows += 1
        _add_source(
            batch,
            data_root,
            path,
            kind="sgo_memory_map",
            license=LIC_AGPL3,
            title=path.name,
            notes="unpacksgo SGO ECU memory map (offline reference; no flashing wired)",
            records=1,
            url=_UNPACKSGO_URL,
        )
    batch.stats["sgo_memory_maps"] = {"rows": rows, "files": [p.name for p in files]}
    return rows


# ---------------------------------------------------------------------------
# 4c) ergissvag-can-esp32 veh.cpp CAN/UDS IDs -> dids_pids
# ---------------------------------------------------------------------------
_ERGISS_URL = "https://github.com/axon003/ergissvag-can-esp32"
_VEH_HEX_RE = re.compile(r"\b0x([0-9A-Fa-f]{2,8})(?:UL|U|L)?\b")
_VEH_ISO18DA_RE = re.compile(r"\b(18DA)\b", re.IGNORECASE)
_VEH_EXPECTED_IDS = (
    "0x2203",
    "0x2206",
    "0x2212",
    "0x10E6",
    "0x121C",
    "0x18DA",
    "0x2006",
    "0x2050",
    "0x20A8",
)


def _extract_veh_ids(text: str) -> dict[int, dict[str, Any]]:
    occurrences: dict[int, dict[str, Any]] = {}
    for lineno, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line:
            continue
        found: set[int] = set()
        for m in _VEH_HEX_RE.finditer(raw):
            val = int(m.group(1), 16)
            if val >= 0x100:
                found.add(val)
        for m in _VEH_ISO18DA_RE.finditer(raw):
            found.add(int(m.group(1), 16))
        if "18DA" in raw.upper():
            found.add(0x18DA)
        for val in sorted(found):
            rec = occurrences.setdefault(val, {"lines": [], "context": []})
            if lineno not in rec["lines"]:
                rec["lines"].append(lineno)
            if line not in rec["context"]:
                rec["context"].append(line)
    return occurrences


def _ingest_ergissvag_veh(batch: NormalizedBatch, data_root: Path) -> int:
    path = data_root / "vag/wp19_deep_hunt/ergissvag-can-esp32/ergissvag_can/veh.cpp"
    if not path.is_file():
        return 0
    text = _read_text(path)
    src = _rel_key(data_root, path)
    occurrences = _extract_veh_ids(text)
    rows = 0
    for val in sorted(occurrences):
        rec = occurrences[val]
        hex_norm = f"0x{val:X}"
        contexts = [c[:300] for c in rec["context"][:4]]
        description = " | ".join(contexts)[:800]
        extra = {
            "format": "cpp",
            "hex": hex_norm,
            "decimal": val,
            "line_numbers": rec["lines"][:12],
            "context": contexts,
            "repo": "ergissvag-can-esp32",
            "source_file": src,
            "reference_only": True,
        }
        batch.add_row(
            "dids_pids",
            {
                "kind": "vag_tp20_uds_ref",
                "identifier": hex_norm,
                "name": f"veh.cpp {hex_norm} CAN/UDS reference",
                "description": description,
                "brand": "vag",
                "scope": "ergissvag_can_esp32",
                "header": hex_norm,
                "ecu": "ergissvag-can-esp32 veh.cpp",
                "unit": None,
                "formula": None,
                "min_value": None,
                "max_value": None,
                "aliases": sorted({hex_norm, hex_norm.upper(), f"0X{val:04X}"}),
                "extra": extra,
            },
            source=src,
            license=LIC_GPL3,
            confidence=CONF,
        )
        rows += 1
    _add_source(
        batch,
        data_root,
        path,
        kind="vag_cpp",
        license=LIC_GPL3,
        title="ergissvag_can/veh.cpp",
        notes="ergissvag-can-esp32 TP2.0/UDS CAN-ID reference (read-only metadata; no flashing actions)",
        records=rows,
        url=_ERGISS_URL,
    )
    batch.stats["ergissvag_veh_ids"] = {"rows": rows}
    return rows


def _ingest_ergissvag_readme(batch: NormalizedBatch, data_root: Path) -> int:
    path = data_root / "vag/wp19_deep_hunt/ergissvag-can-esp32/README.md"
    if not path.is_file():
        return 0
    text = _read_text(path)
    src = _rel_key(data_root, path)
    content = text[:4000]
    note = (
        "Reference-only documentation metadata for ergissvag-can-esp32 "
        "(VW/SEAT/Skoda/Audi OBD-II/UDS TP2.0 firmware); no flashing/write actions wired."
    )
    ident = _sanitize_upper("ergissvag-can-esp32/README.md")
    batch.add_row(
        "manuals",
        {
            "kind": "vag_reference",
            "identifier": ident,
            "title": "ErgissVAG CAN ESP32 README",
            "path": src,
            "url": _ERGISS_URL,
            "chars": len(content),
            "keywords": {
                "repo": "ergissvag-can-esp32",
                "format": "markdown",
                "reference_only": "true",
            },
            "content": content,
            "brand": "vag",
            "scope": "ergissvag_can_esp32",
            "extra": {
                "format": "markdown",
                "size_bytes": path.stat().st_size,
                "repo": "ergissvag-can-esp32",
                "reference_only": True,
                "notes": note,
                "source_file": src,
            },
        },
        source=src,
        license=LIC_GPL3,
        confidence=CONF,
    )
    _add_source(
        batch,
        data_root,
        path,
        kind="reference_doc",
        license=LIC_GPL3,
        title="ergissvag-can-esp32 README.md",
        notes=note,
        records=1,
        url=_ERGISS_URL,
    )
    return 1


# ---------------------------------------------------------------------------
# 4d) dq250-mqb-bench-flash README + script -> manuals (vag_reference)
# ---------------------------------------------------------------------------
_DQ250_URL = "https://github.com/TheFlashBold/DQ250-MQB-Bench-Flash"


def _ingest_dq250_references(batch: NormalizedBatch, data_root: Path) -> int:
    base = data_root / "vag/wp19_deep_hunt/dq250-mqb-bench-flash"
    if not base.is_dir():
        return 0
    rows = 0
    readme = base / "README.md"
    if readme.is_file():
        text = _read_text(readme)
        src = _rel_key(data_root, readme)
        note = (
            "Reference-only DQ250 MQB bench-flash README; documents TC1766 UDS/CAN "
            "protocol and bench wiring but NO flash/write wiring exists in OpenLaunch "
            "(--mode real/MCP remain strictly read-only)."
        )
        content = note + "\n\n" + text[:2000]
        batch.add_row(
            "manuals",
            {
                "kind": "vag_reference",
                "identifier": _sanitize_upper("dq250-mqb-bench-flash/README.md"),
                "title": "DQ250 MQB Bench Flash Tool README (reference only)",
                "path": src,
                "url": _DQ250_URL,
                "chars": len(content),
                "keywords": {
                    "repo": "dq250-mqb-bench-flash",
                    "format": "markdown",
                    "reference_only": "true",
                    "flash_wiring": "false",
                },
                "content": content,
                "brand": "vag",
                "scope": "dq250_mqb_bench_flash",
                "extra": {
                    "format": "markdown",
                    "size_bytes": readme.stat().st_size,
                    "repo": "dq250-mqb-bench-flash",
                    "reference_only": True,
                    "flash_wiring": False,
                    "notes": note,
                    "source_file": src,
                },
            },
            source=src,
            license=LIC_GPL3,
            confidence=CONF,
        )
        rows += 1
        _add_source(
            batch,
            data_root,
            readme,
            kind="reference_doc",
            license=LIC_GPL3,
            title="dq250-mqb-bench-flash README.md",
            notes=note,
            records=1,
            url=_DQ250_URL,
        )
    script = base / "dq250_bench_flash.py"
    if script.is_file():
        text = _read_text(script)
        src = _rel_key(data_root, script)
        lines = len(text.splitlines())
        note = (
            "Reference-only DQ250 MQB bench-flash script metadata (TC1766 UDS/CAN "
            "protocol reference). Not imported/executed and no flash/write wiring is "
            "connected to OpenLaunch."
        )
        content = (
            f"{note} File: dq250_bench_flash.py ({lines} lines, "
            f"{script.stat().st_size} bytes)."
        )
        batch.add_row(
            "manuals",
            {
                "kind": "vag_reference",
                "identifier": _sanitize_upper("dq250-mqb-bench-flash/dq250_bench_flash.py"),
                "title": "dq250_bench_flash.py (reference metadata only)",
                "path": src,
                "url": _DQ250_URL,
                "chars": len(content),
                "keywords": {
                    "repo": "dq250-mqb-bench-flash",
                    "format": "python",
                    "reference_only": "true",
                    "flash_wiring": "false",
                },
                "content": content,
                "brand": "vag",
                "scope": "dq250_mqb_bench_flash",
                "extra": {
                    "format": "python",
                    "lines": lines,
                    "size_bytes": script.stat().st_size,
                    "repo": "dq250-mqb-bench-flash",
                    "reference_only": True,
                    "flash_wiring": False,
                    "notes": note,
                    "source_file": src,
                },
            },
            source=src,
            license=LIC_GPL3,
            confidence=CONF,
        )
        rows += 1
        _add_source(
            batch,
            data_root,
            script,
            kind="reference_code",
            license=LIC_GPL3,
            title="dq250_bench_flash.py",
            notes=note,
            records=1,
            url=_DQ250_URL,
        )
    batch.stats["dq250_references"] = {"rows": rows}
    return rows


# ---------------------------------------------------------------------------
# Public ingest API
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE_NAME)

    _ingest_coding_tags(batch, root)
    dtc_rows = _ingest_vw_flash_dtcs(batch, root)
    box_rows = _ingest_vw_flash_box_codes(batch, root)
    sgo_rows = _ingest_sgo_fixtures(batch, root)
    map_rows = _ingest_unpacksgo_maps(batch, root)
    veh_rows = _ingest_ergissvag_veh(batch, root)
    ergiss_readme_rows = _ingest_ergissvag_readme(batch, root)
    dq250_rows = _ingest_dq250_references(batch, root)

    batch.stats["summary"] = {
        "coding_tags": len(batch.rows["proxi_coding"]),
        "vw_flash_simos_dtcs": dtc_rows,
        "vw_flash_simos_box_codes": box_rows,
        "sgo_fixtures": sgo_rows,
        "sgo_memory_maps": map_rows,
        "ergissvag_veh_ids": veh_rows,
        "ergissvag_readme": ergiss_readme_rows,
        "dq250_references": dq250_rows,
    }
    return batch


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _parse_json_field(value: Any) -> Any:
    if isinstance(value, (dict, list)):
        return value
    if not value:
        return {} if value in ("", None) else value
    try:
        return json.loads(value)
    except Exception:
        return value


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    # Provenance / existence invariants for every row and source.
    for src_entry in batch.sources.values():
        key = str(src_entry.get("path") or "")
        assert key.startswith("data/"), f"source not repo-relative data/ path: {key!r}"
        assert "wp19_deep_hunt/dtc-database" not in key, f"forbidden source registered: {key}"
        assert (ROOT / key).exists(), f"registered source does not exist: {key}"
    for table, rows in batch.rows.items():
        for row in rows:
            src = str(row.get("source") or "")
            assert src.startswith("data/"), f"{table} non data/ source: {src!r}"
            assert "wp19_deep_hunt/dtc-database" not in src, f"{table} forbidden source: {src}"
            assert (ROOT / src).exists(), f"{table} source does not exist: {src}"
            assert row.get("license"), f"{table} row missing license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE
            assert row.get("vehicle_verified") == 0

    # 1) Sub-brand coding tags
    proxi = [r for r in batch.rows["proxi_coding"] if r.get("kind") == "vag_coding_tag"]
    assert proxi, "no vag_coding_tag proxi_coding rows"
    brands = Counter(r.get("brand") for r in proxi)
    print(
        "coding_tags:",
        "total=", len(proxi),
        "brands=", dict(sorted(brands.items())),
        "scopes=", dict(sorted(Counter(r.get("scope") for r in proxi).items())),
    )
    assert brands.get("audi", 0) >= 50, f"audi coding tags {brands.get('audi', 0)} < 50"
    assert brands.get("skoda", 0) >= 10, f"skoda coding tags {brands.get('skoda', 0)} < 10"
    assert brands.get("seat", 0) >= 10, f"seat coding tags {brands.get('seat', 0)} < 10"
    assert brands.get("cupra", 0) >= 1, f"cupra coding tags {brands.get('cupra', 0)} < 1"
    dsg_rows = [
        r for r in proxi
        if r.get("brand") == "vag" and r.get("platform") == "dsg"
    ]
    mqb_rows = [
        r for r in proxi
        if r.get("brand") == "vag" and r.get("platform") == "mqb"
    ]
    assert len(dsg_rows) >= 1, "no vag dsg coding tag rows"
    assert len(mqb_rows) >= 1, "no vag mqb coding tag rows"
    dsg_extra = 0
    mqb_extra = 0
    for r in proxi:
        extra = _parse_json_field(r.get("extra"))
        if not isinstance(extra, dict):
            continue
        tags = extra.get("tags")
        if isinstance(tags, list):
            if "dsg" in tags:
                dsg_extra += 1
            if "mqb" in tags:
                mqb_extra += 1
    assert dsg_extra >= 1, "no coding row extra.tags contains 'dsg'"
    assert mqb_extra >= 1, "no coding row extra.tags contains 'mqb'"
    # Deterministic unique key fields (kind, identifier, platform, scope)
    proxi_keys = [(r.get("kind"), r.get("identifier"), r.get("platform"), r.get("scope")) for r in proxi]
    assert len(proxi_keys) == len(set(proxi_keys)), "duplicate proxi_coding tag keys"
    scopes = {r.get("scope") for r in proxi}
    assert {"ross_tech_coding", "carscanner_coding", "kanaduchi_coding"} <= scopes, (
        f"missing coding scopes: {scopes}"
    )

    # 2) Simos DTCs
    dtcs = batch.rows["dtcs"]
    assert len(dtcs) == 657, f"dtcs rows {len(dtcs)} != 657"
    codes = {r.get("code") for r in dtcs}
    assert len(codes) == 657, f"unique dtc codes {len(codes)} != 657"
    assert all(r.get("brand") == "vag" for r in dtcs), "dtcs brand != vag"
    assert all(r.get("scope") == "vw_flash_simos_dtc" for r in dtcs)
    assert all(r.get("description") is not None for r in dtcs)

    # 3) Simos box-code ECUs
    ecus = batch.rows["ecus"]
    box_ecus = [r for r in ecus if r.get("kind") == "simos_box_code"]
    assert len(box_ecus) == 435, f"box ecus {len(box_ecus)} != 435"
    box_ids = [r.get("identifier") for r in box_ecus]
    assert len(set(box_ids)) == 435, f"unique box identifiers {len(set(box_ids))} != 435"
    for r in box_ecus:
        assert r.get("brand") == "volkswagen"
        assert r.get("scope") == "simos_box_codes"
        extra = _parse_json_field(r.get("extra"))
        assert isinstance(extra, dict)
        for key in (
            "box_version",
            "cboot_version",
            "asw_version",
            "cal_version",
            "ecm3_address_start",
            "ecm3_address_end",
            "allowed_boxcodes",
        ):
            assert key in extra, f"box code extra missing {key}"
        aliases = _parse_json_field(r.get("aliases"))
        assert isinstance(aliases, list)
        for a in ("vag", "audi", "skoda", "seat"):
            assert a in aliases, f"box code aliases missing {a}"

    # 4a) SGO fixtures
    manuals = batch.rows["manuals"]
    sgo_rows = [r for r in manuals if r.get("kind") == "sgo_fixture"]
    assert len(sgo_rows) >= 5, f"sgo fixtures {len(sgo_rows)} < 5"
    sgo_expected = {
        "3T0907379C_0106.sgo",
        "lh0013501.sgo",
        "lh0013501_VW416.sgo",
        "lh0013501_VW428.sgo",
        "lh0023305.sgo",
    }
    assert sgo_expected <= {r.get("title") for r in sgo_rows}, "missing sgo fixtures"
    for r in sgo_rows:
        extra = _parse_json_field(r.get("extra"))
        assert isinstance(extra, dict)
        assert int(extra.get("size_bytes", 0)) > 0
        assert "MIT" in json.dumps(extra) or "mit" in str(r.get("content") or "").lower()

    # 4b) unpacksgo maps
    map_rows = [r for r in ecus if r.get("kind") == "sgo_memory_map"]
    assert len(map_rows) >= 10, f"sgo memory maps {len(map_rows)} < 10"
    map_ids = [r.get("identifier") for r in map_rows]
    assert len(set(map_ids)) == len(map_ids), "duplicate sgo_memory_map identifiers"
    for r in map_rows:
        assert r.get("brand") == "vag"
        assert r.get("scope") == "vag_sgo_memory_map"
        extra = _parse_json_field(r.get("extra"))
        assert isinstance(extra, dict)
        assert "format" in extra and "lines" in extra and "preview" in extra

    # 4c) ergissvag veh.cpp CAN/UDS IDs
    dids = batch.rows["dids_pids"]
    veh_rows = [r for r in dids if r.get("kind") == "vag_tp20_uds_ref"]
    assert len(veh_rows) >= 5, f"ergissvag tp20/uds refs {len(veh_rows)} < 5"
    veh_ids = {str(r.get("identifier")) for r in veh_rows}
    for expected in _VEH_EXPECTED_IDS:
        assert expected in veh_ids, f"missing veh.cpp id {expected} (have {sorted(veh_ids)})"
    for r in veh_rows:
        assert r.get("brand") == "vag"
        assert r.get("scope") == "ergissvag_can_esp32"
        assert str(r.get("source")).endswith("ergissvag_can/veh.cpp")
        assert r.get("description"), f"veh.cpp row {r.get('identifier')} missing context description"

    # 4d) LAM/read-only references: ergiss README + dq250 README/script
    ref_rows = [r for r in manuals if r.get("kind") == "vag_reference"]
    assert len(ref_rows) >= 1, "no vag_reference manuals rows"
    dq250_refs = [r for r in ref_rows if "/dq250-mqb-bench-flash/" in str(r.get("source"))]
    assert len(dq250_refs) >= 1, "no dq250-mqb-bench-flash reference row"
    for r in dq250_refs:
        extra = _parse_json_field(r.get("extra"))
        assert isinstance(extra, dict)
        assert extra.get("reference_only") is True
        assert extra.get("flash_wiring") is False
        assert "reference" in (str(r.get("content")) + json.dumps(extra)).lower()
    ergiss_readme = [
        r for r in ref_rows if "/ergissvag-can-esp32/README.md" in str(r.get("source"))
    ]
    assert len(ergiss_readme) >= 1, "no ergissvag README reference row"

    # 5) dtc-database must never appear in rows, sources or quarantined entries
    assert not any(
        "wp19_deep_hunt/dtc-database" in str(v)
        for v in list(batch.sources.keys()) + [q.get("path") for q in batch.quarantined]
    ), "dtc-database leaked into sources/quarantine"
    for rows in batch.rows.values():
        for row in rows:
            assert "wp19_deep_hunt/dtc-database" not in json.dumps(row, ensure_ascii=False), (
                "dtc-database leaked into a row"
            )

    print(
        "selftest details:",
        f"dtcs={len(dtcs)}",
        f"box_ecus={len(box_ecus)}",
        f"sgo_fixtures={len(sgo_rows)}",
        f"memory_maps={len(map_rows)}",
        f"veh_ids={len(veh_rows)}",
        f"dq250_refs={len(dq250_refs)}",
        f"ergiss_readme={len(ergiss_readme)}",
        f"vag_refs={len(ref_rows)}",
        f"coding_rows={len(proxi)}",
        f"dsg_rows={len(dsg_rows)}",
        f"mqb_rows={len(mqb_rows)}",
        f"dsg_extra={dsg_extra}",
        f"mqb_extra={mqb_extra}",
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP19-B VAG sub-brand + deep-hunt ingestor")
    parser.add_argument("--selftest", action="store_true", help="run ingestion selftest")
    parser.add_argument("--data-root", default=None, help="override data root")
    args = parser.parse_args(argv)
    if args.selftest and not args.data_root:
        return selftest_cli(ingest, MODULE_NAME, _selftest_checks)
    root = resolve_data_root(args.data_root) if args.data_root else DEFAULT_DATA_ROOT
    if args.selftest:
        batch = ingest(root)
        if not isinstance(batch, NormalizedBatch):
            raise AssertionError("vag_wp19b.ingest() must return NormalizedBatch")
        _selftest_checks(batch, root)
        print(batch.summary())
        total = sum(batch.counts().values())
        print(f"{MODULE_NAME}.selftest OK: rows={total} sources={len(batch.sources)}")
        return 0
    batch = ingest(root)
    print(json.dumps(batch.to_dict(), ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
