#!/usr/bin/env python3
"""WP19 lane 2: Turkish (TR) DTC glossary enrichment from local sources.

Combines existing local Turkish DTC descriptions into one deterministic
glossary and emits rows for two unified SQLite tables:

* ``translations``: ``locale='tr'``, ``context='dtc'``, ``key=<canonical code>``,
  ``scope='glossary'``, ``value=<Turkish description>``.  The dedicated
  ``glossary`` scope avoids colliding with the pre-existing Suzuki ingestor
  rows that use ``scope='suzuki'``.
* ``dtcs``: per ``(code, brand, scope)`` rows with ``title_tr`` and
  ``description_tr`` only (never English ``title``/``description``).  Keys
  match the rows created by the existing builder/ingestors so ``RowMerger``
  fills Turkish text without clobbering English descriptions:
  - builtin SAE/generic table -> ``brand='generic', scope=''``
  - Suzuki passthru header -> ``brand='suzuki', scope='suzuki'``
  - PyPSADiag translated Diagbox DTC JSONs -> ``brand='stellantis', scope=<module>``
  - Sensei Caruspex generic table -> ``brand='generic', scope=''``
  - Sensei Caruspex brand-family tables -> ``brand=<normalized family>, scope=''``
  - local WP19 TR TSV (when present) -> ``brand='generic', scope=''``

Sources actually read (read-only, never written):
1. ``crates/openlaunch-core/src/dtc.rs`` ``DTC_TR_DESCRIPTIONS`` (GPL-3.0).
2. ``data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_dtc.generated.h``
   (proprietary_local_only; only this read-only inventory header is opened,
   never active-test/utility headers or binaries).
3. ``data/stellantis/pypsadiag/i18n/PyPSADiag_translated_tr.qt.ts`` matched
   exactly (normalized English source string) against
   ``data/stellantis/pypsadiag/data/dtc/*.json`` (GPL-2.0).  Only translated
   entries with a non-empty translation are used; ``DTCFailureType.json``
   failure-type labels are not mixed into DTC descriptions.
4. ``data/global/sensei-caruspex/translations/tr/core_*.json`` (MIT) joined
   by id with ``translations/source/core_*.json`` and mapped to DTC codes via
   the repo's checked-in generated tables (``dtc_generic_p.rs``,
   ``dtc_generic_cbu.rs``, ``dtc_brands.rs``, ``dtc_phrases.rs``).  Only
   ``core_*.json`` texts are used, not UI strings; unconfirmed ``u(...)``
   records are skipped.
5. Optional local ``data/global/wp19_deep_hunt_tr/nebigoktug/dtc_tr.tsv``
   (license not recorded in the local snapshot -> ``unspecified``).  If the
   file is absent it is skipped gracefully.

Inspected but not emitted as DTC rows (no code-keyed Turkish DTC glossary
found): ``turkey_public_manuals.json`` / ``turkey_public/`` (manifest and
owner-manual text only), ``data/stellantis/fiat_tr`` non-Suzuki forum/PDF/UI
files, ``data/global/erdesigns-delphi-obd/languages/tr.json`` (UI strings
only), and ``PyPSADiag_tr.qt.ts`` (unfinished template).

Confidence / normalization rules:
* Code normalization matches ``build_unified_sqlite.canonical_code``: NFC
  text, collapse whitespace, uppercase, strip a leading ``0x``; valid OEM hex
  codes (including ``B1007-01`` UDS failure-type suffixes and short OEM hex)
  are preserved.
* Turkish texts are NFC-normalized and whitespace-collapsed; within one
  source the most frequently contributed non-empty text is preferred
  (ties keep first-seen order; the Suzuki header uses its first-seen text)
  and conflicting texts are retained as variants in ``extra``.
* Independent source systems are counted once per code.  A code with a
  non-empty Turkish description in >=2 independent source systems gets
  ``multi_source_confirmed``; a single-source code gets
  ``auto_glossary_tr``.  Text agreement is recorded separately in
  ``extra.tr_text_agreement`` and conflicting texts in
  ``extra.tr_variants`` (canonical text prefers a text shared by multiple
  systems, then source priority: builtin > Sensei > local TSV > PyPSADiag >
  Suzuki).
* Every emitted row keeps ``vehicle_verified=0``, a non-empty ``source`` and
  ``license``, and all batch sources are registered with existing paths.

WP20 generic SAE Turkish backfill helper:
``backfill_generic_sae_tr(rows)`` is a pure post-merge helper wired into
``tools/build_unified_sqlite.py`` after ``RowMerger`` produces the ``dtcs``
rows and before insert.  It fills NULL/blank ``description_tr`` cells on any
brand's row from matching ``brand='generic'`` Turkish text, sets
``confidence='generic_sae_tr_backfill'`` and ``vehicle_verified=0``, preserves
all other provenance/OEM fields, never overwrites non-empty Turkish text and
explicitly skips ``suzuki`` ``P1xxx`` rows.
"""

from __future__ import annotations

import csv
import json
import re
import sys
import tempfile
import time
import unicodedata
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any, Iterable

try:  # package import
    from .common import (
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        rel_source,
        resolve_data_root,
    )
except (ImportError, ValueError):  # direct script execution / builder spec load
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        rel_source,
        resolve_data_root,
    )

MODULE = "tr_dtc_glossary"
ROOT = Path(__file__).resolve().parents[2]
DEFAULT_DATA_ROOT = ROOT / "data"

# Source systems (logical provenance units for confirmation counting).
SYS_BUILTIN = "builtin_dtc_rs"
SYS_SUZUKI = "suzuki_passthru_dtc_header"
SYS_PYPSADIAG = "pypsadiag_translated_tr_qt"
SYS_SENSEI = "sensei_caruspex_tr"
SYS_TSV = "wp19_tr_dtc_tsv"

SYSTEM_PRIORITY = {
    SYS_BUILTIN: 0,
    SYS_SENSEI: 1,
    SYS_TSV: 2,
    SYS_PYPSADIAG: 3,
    SYS_SUZUKI: 4,
}

REL_BUILTIN = "crates/openlaunch-core/src/dtc.rs"
REL_SUZUKI = "data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_dtc.generated.h"
REL_PYPSADIAG = "data/stellantis/pypsadiag/i18n/PyPSADiag_translated_tr.qt.ts"
REL_SENSEI_TR_DIR = "data/global/sensei-caruspex/translations/tr"
REL_TSV = "data/global/wp19_deep_hunt_tr/nebigoktug/dtc_tr.tsv"

LIC_BUILTIN = "GPL-3.0"
LIC_SUZUKI = "proprietary_local_only"
LIC_PYPSADIAG = "GPL-2.0"
LIC_SENSEI = "MIT"
LIC_TSV = "unspecified"

CONF_AUTO = "auto_glossary_tr"
CONF_MULTI = "multi_source_confirmed"
CONF_BACKFILL = "generic_sae_tr_backfill"


# ---------------------------------------------------------------------------
# Text / code normalization helpers
# ---------------------------------------------------------------------------
def normalize_tr(value: Any) -> str:
    """NFC-normalize and collapse whitespace; return '' for empty values."""
    if value is None:
        return ""
    if isinstance(value, (list, tuple)):
        value = " ".join(str(v) for v in value if v is not None)
    elif not isinstance(value, str):
        value = str(value)
    s = unicodedata.normalize("NFC", value)
    s = re.sub(r"\s+", " ", s).strip()
    return s


def canonical_code(value: Any) -> str:
    """Mirror ``build_unified_sqlite.canonical_code`` for DTC codes."""
    s = unicodedata.normalize("NFC", str(value or "")).strip()
    s = re.sub(r"\s+", " ", s).upper()
    if s.startswith("0X"):
        s = s[2:].strip()
    return s


def normalize_brand(value: Any) -> str:
    """Subset of builder norm_brand used for Sensei family keys."""
    raw = str(value or "").strip().lower()
    s = re.sub(r"[^a-z0-9]+", "", raw)
    return s or "generic"


def _rel(data_root: Path, path: Path) -> str:
    try:
        return "data/" + path.resolve().relative_to(data_root.resolve()).as_posix()
    except Exception:
        try:
            return "data/" + path.relative_to(data_root).as_posix()
        except Exception:
            return rel_source(path) or path.as_posix()


def _read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def _read_json(path: Path) -> Any:
    return json.loads(_read_text(path))


def _rust_string(raw: str) -> str:
    try:
        return json.loads('"' + raw + '"')
    except Exception:
        return raw.replace('\\"', '"').replace("\\\\", "\\")


# ---------------------------------------------------------------------------
# Safe generic SAE Turkish DTC backfill (WP20)
# ---------------------------------------------------------------------------
def _confidence_rank(value: Any) -> int:
    """Return the merge-precedence rank of a unified confidence tier."""
    conf = str(value or "").strip()
    try:
        return ALLOWED_CONFIDENCE.index(conf)
    except ValueError:
        return -1


def _is_suzuki_p1xxx(brand: str, code: str) -> bool:
    """Defense-in-depth: Suzuki manufacturer-specific P1xxx codes stay untouched."""
    return brand == "suzuki" and code.startswith("P1")


def backfill_generic_sae_tr(
    rows: Iterable[dict[str, Any]],
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    """Safely backfill blank ``description_tr`` from generic SAE TR rows.

    Pure helper (input rows are never mutated; output rows are shallow copies)
    returning ``(new_rows, stats)``.

    Lookup construction is strictly limited to rows whose normalized brand is
    exactly ``generic`` and whose ``description_tr`` is non-empty (never
    ``suzuki`` or any other brand).  When multiple generic rows share one
    canonical code, the winner is deterministic: highest allowed-confidence
    tier, then lexicographically sorted ``source``, ``scope`` and normalized
    text.

    For every target row with a NULL/blank ``description_tr`` whose canonical
    uppercase code matches the lookup:
    * ``description_tr`` is set to the chosen generic Turkish text;
    * ``confidence`` becomes ``generic_sae_tr_backfill``;
    * ``vehicle_verified`` is forced to ``0``;
    * ``source``, ``brand``, ``scope``, ``license``, ``title_tr``, ``extra``
      and all other existing fields are preserved untouched.

    Existing non-empty ``description_tr`` (e.g. OEM-specific Turkish) is
    never overwritten, unmatched rows are returned unchanged, and ``suzuki``
    ``P1xxx`` rows are explicitly excluded as defense-in-depth.
    """
    row_list = list(rows)
    lookup: dict[str, tuple[tuple[Any, ...], str]] = {}
    generic_rows_used = 0
    for row in row_list:
        brand = str(row.get("brand") or "").strip().lower()
        if brand != "generic":
            continue
        code = canonical_code(row.get("code"))
        text = normalize_tr(row.get("description_tr"))
        if not code or not text:
            continue
        generic_rows_used += 1
        source = str(row.get("source") or "")
        scope = str(row.get("scope") or "")
        choice_key = (
            -_confidence_rank(row.get("confidence")),
            source,
            scope,
            text,
        )
        prev = lookup.get(code)
        if prev is None or choice_key < prev[0]:
            lookup[code] = (choice_key, text)

    out: list[dict[str, Any]] = []
    filled_by_brand: Counter[str] = Counter()
    stats: dict[str, Any] = {
        "total_rows": len(row_list),
        "generic_lookup_rows": generic_rows_used,
        "generic_lookup_codes": len(lookup),
        "filled": 0,
        "preserved_existing_description_tr": 0,
        "excluded_suzuki_p1": 0,
        "unmatched": 0,
    }
    for row in row_list:
        new_row = dict(row)
        brand = str(new_row.get("brand") or "").strip().lower()
        code = canonical_code(new_row.get("code"))
        if normalize_tr(new_row.get("description_tr")):
            stats["preserved_existing_description_tr"] += 1
            out.append(new_row)
            continue
        if _is_suzuki_p1xxx(brand, code):
            stats["excluded_suzuki_p1"] += 1
            out.append(new_row)
            continue
        entry = lookup.get(code)
        if entry is None:
            stats["unmatched"] += 1
            out.append(new_row)
            continue
        new_row["description_tr"] = entry[1]
        new_row["confidence"] = CONF_BACKFILL
        new_row["vehicle_verified"] = 0
        stats["filled"] += 1
        filled_by_brand[brand or ""] += 1
        out.append(new_row)
    stats["filled_by_brand"] = {
        k: int(v) for k, v in sorted(filled_by_brand.items())
    }
    return out, stats


# ---------------------------------------------------------------------------
# C generated-header parser (same escaping rules as existing Suzuki ingestor)
# ---------------------------------------------------------------------------
_C_SIMPLE_ESCAPES = {
    "n": "\n", "r": "\r", "t": "\t", "a": "\a", "b": "\b",
    "f": "\f", "v": "\v", "\\": "\\", '"': '"', "'": "'", "?": "?",
    "0": "\0",
}


def _parse_c_string(text: str, i: int) -> tuple[str, int]:
    n = len(text)
    if i >= n or text[i] != '"':
        return "", i
    i += 1
    out: list[str] = []
    while i < n:
        ch = text[i]
        if ch == '"':
            return "".join(out), i + 1
        if ch == "\\":
            i += 1
            if i >= n:
                break
            esc = text[i]
            if esc in _C_SIMPLE_ESCAPES:
                out.append(_C_SIMPLE_ESCAPES[esc])
                i += 1
            elif esc in "01234567":
                j = i
                k = 0
                while j < n and k < 3 and text[j] in "01234567":
                    j += 1
                    k += 1
                try:
                    out.append(chr(int(text[i:j], 8)))
                except Exception:
                    out.append(text[i:j])
                i = j
            elif esc == "x":
                j = i + 1
                while j < n and text[j] in "0123456789abcdefABCDEF":
                    j += 1
                try:
                    out.append(chr(int(text[i + 1:j] or "0", 16)))
                except Exception:
                    out.append(text[i:j])
                i = j
            elif esc == "u":
                try:
                    out.append(chr(int(text[i + 1:i + 5], 16)))
                except Exception:
                    pass
                i += 5
            elif esc == "U":
                try:
                    out.append(chr(int(text[i + 1:i + 9], 16)))
                except Exception:
                    pass
                i += 9
            else:
                out.append(esc)
                i += 1
        else:
            out.append(ch)
            i += 1
    return "".join(out), i


def _iter_c_records(text: str, marker: str):
    pos = text.find(marker)
    if pos < 0:
        return
    pos = text.find("{", pos + len(marker))
    if pos < 0:
        return
    n = len(text)
    i = pos + 1
    depth = 1
    start: int | None = None
    while i < n:
        ch = text[i]
        if ch == '"':
            _, i = _parse_c_string(text, i)
            continue
        if ch == "/" and i + 1 < n and text[i + 1] == "/":
            j = text.find("\n", i)
            i = n if j < 0 else j + 1
            continue
        if ch == "/" and i + 1 < n and text[i + 1] == "*":
            j = text.find("*/", i + 2)
            i = n if j < 0 else j + 2
            continue
        if ch == "{":
            if depth == 1:
                start = i
            depth += 1
            i += 1
            continue
        if ch == "}":
            depth -= 1
            if depth == 0:
                break
            if depth == 1 and start is not None:
                yield text[start:i + 1]
                start = None
            i += 1
            continue
        i += 1


def _split_c_fields(record: str) -> list[str]:
    if not record.startswith("{") or not record.endswith("}"):
        return []
    inner = record[1:-1]
    out: list[str] = []
    start = 0
    depth = 0
    i = 0
    n = len(inner)
    while i < n:
        ch = inner[i]
        if ch == '"':
            _, i = _parse_c_string(inner, i)
            continue
        if ch == "{":
            depth += 1
            i += 1
            continue
        if ch == "}":
            depth -= 1
            i += 1
            continue
        if ch == "," and depth == 0:
            out.append(inner[start:i].strip())
            start = i + 1
            i += 1
            continue
        i += 1
    tail = inner[start:].strip()
    if tail:
        out.append(tail)
    return out


def _c_value(raw: str) -> Any:
    s = raw.strip()
    if s.startswith('"'):
        val, _ = _parse_c_string(s, 0)
        return val
    if s.startswith("{"):
        return s
    t = s.rstrip("uUlL")
    try:
        if re.fullmatch(r"0[xX][0-9a-fA-F]+", t):
            return int(t, 16)
        if re.fullmatch(r"0[0-7]+", t):
            return int(t, 8)
        if re.fullmatch(r"-?\d+", t):
            return int(t)
        if re.fullmatch(r"[-+]?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][-+]?\d+)?", t):
            return float(t)
    except Exception:
        pass
    return s


# ---------------------------------------------------------------------------
# Collector + deterministic text selection
# ---------------------------------------------------------------------------
class _Collector:
    def __init__(self) -> None:
        self.by_code: dict[str, list[dict[str, Any]]] = defaultdict(list)
        self.by_row: dict[tuple[str, str, str], list[dict[str, Any]]] = defaultdict(list)
        self.system_codes: dict[str, set[str]] = defaultdict(set)
        self.system_rows: dict[str, int] = defaultdict(int)
        self.source_rows: dict[str, int] = defaultdict(int)
        self.system_contributions: dict[str, int] = defaultdict(int)

    def add(
        self,
        code_raw: Any,
        text_raw: Any,
        *,
        system: str,
        source: str,
        license: str,
        brand: str,
        scope: str,
        meta: dict[str, Any] | None = None,
    ) -> bool:
        code = canonical_code(code_raw)
        text = normalize_tr(text_raw)
        if not code or not text:
            return False
        contrib = {
            "code": code,
            "system": system,
            "text": text,
            "source": source,
            "license": license,
            "brand": brand or "",
            "scope": scope or "",
            "meta": meta or {},
        }
        self.by_code[code].append(contrib)
        self.by_row[(code, contrib["brand"], contrib["scope"])].append(contrib)
        self.system_codes[system].add(code)
        self.system_rows[system] += 1
        self.source_rows[source] += 1
        self.system_contributions[system] += 1
        return True


def _system_primary_texts(
    contribs: list[dict[str, Any]],
) -> tuple[dict[str, str], dict[str, dict[str, list[dict[str, Any]]]]]:
    """Return per-system preferred text and all text candidates per system."""
    grouped: dict[str, dict[str, list[dict[str, Any]]]] = {}
    for c in contribs:
        by_text = grouped.setdefault(c["system"], {})
        by_text.setdefault(c["text"], []).append(c)
    primary: dict[str, str] = {}
    for system, by_text in grouped.items():
        # Most frequently contributed text within the system; ties keep
        # insertion order (Python dicts preserve it).
        best_text = None
        best_count = -1
        for text, items in by_text.items():
            if len(items) > best_count:
                best_text = text
                best_count = len(items)
        if best_text is not None:
            primary[system] = best_text
    return primary, grouped


def _choose_text(contribs: list[dict[str, Any]]) -> dict[str, Any]:
    """Choose a canonical text for a set of contributions.

    A text supported as the preferred text by the most independent systems
    wins; ties break by source-system priority.  The chosen primary source is
    the highest-priority contribution carrying that text.
    """
    system_primary, grouped = _system_primary_texts(contribs)
    support: dict[str, list[str]] = {}
    for system, text in system_primary.items():
        support.setdefault(text, []).append(system)
    for text in support:
        support[text].sort(key=lambda s: SYSTEM_PRIORITY.get(s, 99))
    if not support:
        # Should not happen (add() refuses empty text); defensive fallback.
        c = contribs[0]
        return {
            "text": c["text"],
            "winner": c,
            "support_systems": [c["system"]],
            "support_count": 1,
            "text_agreement": True,
            "variants": [],
            "system_primary": system_primary,
        }
    chosen = sorted(
        support.items(),
        key=lambda kv: (
            -len(kv[1]),
            min(SYSTEM_PRIORITY.get(s, 99) for s in kv[1]),
            kv[0],
        ),
    )[0][0]
    support_systems = support[chosen]
    candidates = [c for c in contribs if c["text"] == chosen]
    candidates.sort(
        key=lambda c: (
            SYSTEM_PRIORITY.get(c["system"], 99),
            c["source"],
            c["system"],
        )
    )
    winner = candidates[0]
    variants = []
    if len(support) > 1:
        ordered = sorted(
            support.items(),
            key=lambda kv: (
                -len(kv[1]),
                min(SYSTEM_PRIORITY.get(s, 99) for s in kv[1]),
                kv[0],
            ),
        )
        for text, systems in ordered:
            paths = sorted(
                {c["source"] for c in contribs if c["text"] == text}
            )
            variants.append(
                {
                    "text": text,
                    "source_systems": sorted(
                        systems, key=lambda s: SYSTEM_PRIORITY.get(s, 99)
                    ),
                    "source_paths": paths,
                }
            )
    return {
        "text": chosen,
        "winner": winner,
        "support_systems": support_systems,
        "support_count": len(support_systems),
        "text_agreement": len(system_primary) <= 1 or len(support) == 1,
        "variants": variants,
        "system_primary": system_primary,
    }


def _analyze_code(contribs: list[dict[str, Any]]) -> dict[str, Any]:
    choice = _choose_text(contribs)
    systems = sorted(
        {c["system"] for c in contribs},
        key=lambda s: SYSTEM_PRIORITY.get(s, 99),
    )
    sources = sorted({c["source"] for c in contribs})
    source_licenses = {}
    for c in sorted(contribs, key=lambda x: (x["source"], x["license"])):
        source_licenses.setdefault(c["source"], c["license"])
    confidence = CONF_MULTI if len(systems) >= 2 else CONF_AUTO
    choice.update(
        {
            "systems": systems,
            "sources": sources,
            "source_licenses": source_licenses,
            "confidence": confidence,
        }
    )
    return choice


# ---------------------------------------------------------------------------
# Source 1: builtin dtc.rs
# ---------------------------------------------------------------------------
def _parse_rust_str_table(text: str, name: str) -> dict[str, str]:
    marker = "const " + name
    i = text.find(marker)
    if i < 0:
        return {}
    j = text.find("];", i)
    if j < 0:
        return {}
    block = text[i:j]
    pat = re.compile(r'\(\s*"([^"]+)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*\)')
    out: dict[str, str] = {}
    for m in pat.finditer(block):
        code = canonical_code(m.group(1))
        if not code:
            continue
        val = normalize_tr(_rust_string(m.group(2)))
        if val:
            out[code] = val
    return out


def _load_builtin(col: _Collector, data_root: Path) -> dict[str, Any]:
    path = ROOT / REL_BUILTIN
    stats: dict[str, Any] = {"path": REL_BUILTIN, "exists": path.exists()}
    if not path.exists():
        stats["error"] = "missing builtin dtc.rs"
        return stats
    table = _parse_rust_str_table(_read_text(path), "DTC_TR_DESCRIPTIONS")
    added = 0
    for code in sorted(table):
        if col.add(
            code,
            table[code],
            system=SYS_BUILTIN,
            source=REL_BUILTIN,
            license=LIC_BUILTIN,
            brand="generic",
            scope="",
            meta={"format": "builtin_dtc_rs_tr_table"},
        ):
            added += 1
    stats.update({"codes": len(table), "rows": added})
    return stats


# ---------------------------------------------------------------------------
# Source 2: Suzuki passthru generated DTC header (read-only header only)
# ---------------------------------------------------------------------------
def _load_suzuki(col: _Collector, data_root: Path) -> dict[str, Any]:
    path = data_root / "stellantis/fiat_tr/suzuki-passthru-pro/suzuki_dtc.generated.h"
    rel = _rel(data_root, path)
    stats: dict[str, Any] = {"path": rel, "exists": path.exists()}
    if not path.exists():
        return stats
    text = _read_text(path)
    agg: dict[str, dict[str, Any]] = {}
    order: list[str] = []
    skipped = 0
    for rec in _iter_c_records(text, "kDbDtcDefinitions[]"):
        fields = [_c_value(x) for x in _split_c_fields(rec)]
        if len(fields) < 4:
            skipped += 1
            continue
        try:
            def_id = int(fields[0])
        except Exception:
            def_id = 0
        raw_code = str(fields[1] if fields[1] is not None else "")
        code = canonical_code(raw_code)
        tr = normalize_tr(fields[2])
        if not code:
            skipped += 1
            continue
        entry = agg.get(code)
        if entry is None:
            entry = {
                "ids": [],
                "texts": Counter(),
                "order": [],
                "first": None,
            }
            agg[code] = entry
            order.append(code)
        entry["ids"].append(def_id)
        if tr:
            if tr not in entry["texts"]:
                entry["order"].append(tr)
            entry["texts"][tr] += 1
            if entry["first"] is None:
                entry["first"] = tr
    added_codes = 0
    for code in order:
        entry = agg[code]
        if not entry["first"]:
            continue
        # Preserve the source's first-seen Turkish text for the Suzuki row
        # (matches the pre-existing Suzuki ingestor); retain all variants.
        variants = [
            {"text": t, "count": int(entry["texts"][t])}
            for t in sorted(entry["order"], key=lambda t: (-entry["texts"][t], entry["order"].index(t)))
        ]
        meta: dict[str, Any] = {
            "format": "suzuki_dtc_generated_header_tr",
            "definition_count": len(entry["ids"]),
        }
        if len(variants) > 1:
            meta["source_variants"] = variants[:25]
            meta["source_variant_count"] = len(variants)
        ok = col.add(
            code,
            entry["first"],
            system=SYS_SUZUKI,
            source=rel,
            license=LIC_SUZUKI,
            brand="suzuki",
            scope="suzuki",
            meta=meta,
        )
        if ok:
            added_codes += 1
    stats.update(
        {
            "definitions": len(agg),
            "codes_with_tr": len([c for c in order if agg[c]["first"]]),
            "rows": added_codes,
            "skipped": skipped,
        }
    )
    return stats


# ---------------------------------------------------------------------------
# Source 3: PyPSADiag translated TR Qt .ts mapped to DTC JSON entries
# ---------------------------------------------------------------------------
def _load_pypsadiag(col: _Collector, data_root: Path, batch: NormalizedBatch) -> dict[str, Any]:
    ts_path = data_root / "stellantis/pypsadiag/i18n/PyPSADiag_translated_tr.qt.ts"
    dtc_dir = data_root / "stellantis/pypsadiag/data/dtc"
    rel_ts = _rel(data_root, ts_path)
    stats: dict[str, Any] = {
        "path": rel_ts,
        "exists": ts_path.exists(),
        "dtc_dir_exists": dtc_dir.exists(),
    }
    if not ts_path.exists() or not dtc_dir.exists():
        return stats
    try:
        root = ET.parse(ts_path).getroot()
    except Exception as exc:
        batch.add_quarantine(rel_ts, f"Qt .ts XML parse failed: {exc}")
        stats["error"] = str(exc)
        return stats

    en_counts: dict[str, Counter[str]] = defaultdict(Counter)
    en_order: dict[str, list[str]] = defaultdict(list)
    dtc_messages = 0
    failure_type_messages = 0
    skipped_unfinished = 0
    for msg in root.iter("message"):
        locs = msg.findall("location")
        filenames = [loc.attrib.get("filename", "") for loc in locs]
        if any("DTCFailureType.json" in fn for fn in filenames):
            failure_type_messages += 1
        if not any("/data/dtc/" in fn for fn in filenames):
            continue
        src = normalize_tr(msg.findtext("source"))
        if not src:
            continue
        tr_el = msg.find("translation")
        if tr_el is None:
            skipped_unfinished += 1
            continue
        attrs = tr_el.attrib
        if attrs.get("type"):
            skipped_unfinished += 1
            continue
        tr = normalize_tr("".join(tr_el.itertext()))
        if not tr:
            skipped_unfinished += 1
            continue
        dtc_messages += 1
        if tr not in en_counts[src]:
            en_order[src].append(tr)
        en_counts[src][tr] += 1
    en_primary: dict[str, str] = {}
    en_variants_list: dict[str, list[str]] = {}
    for src, counts in en_counts.items():
        ordered = sorted(
            en_order[src], key=lambda t: (-counts[t], en_order[src].index(t))
        )
        en_primary[src] = ordered[0]
        if len(ordered) > 1:
            en_variants_list[src] = ordered

    matched = 0
    unmatched = 0
    entries_total = 0
    per_module: dict[str, int] = {}
    for path in sorted(dtc_dir.glob("*.json")):
        rel_json = _rel(data_root, path)
        module = path.stem
        try:
            data = _read_json(path)
        except Exception as exc:
            batch.add_quarantine(rel_json, f"JSON parse failed: {exc}")
            continue
        if not isinstance(data, dict):
            continue
        mod_count = 0
        for raw_code, entry in sorted(data.items()):
            if raw_code.startswith("_") or not isinstance(entry, dict):
                continue
            code = canonical_code(raw_code)
            if not code:
                continue
            entries_total += 1
            name = normalize_tr(entry.get("name"))
            tr = en_primary.get(name) if name else None
            if not tr:
                unmatched += 1
                continue
            meta: dict[str, Any] = {
                "format": "pypsadiag_translated_tr_qt",
                "module": module,
                "dtc_json": rel_json,
            }
            if name in en_variants_list:
                meta["source_variants"] = en_variants_list[name]
            ok = col.add(
                code,
                tr,
                system=SYS_PYPSADIAG,
                source=rel_ts,
                license=LIC_PYPSADIAG,
                brand="stellantis",
                scope=module,
                meta=meta,
            )
            if ok:
                matched += 1
                mod_count += 1
        per_module[module] = mod_count
    stats.update(
        {
            "dtc_ts_messages": dtc_messages,
            "failure_type_messages_skipped": failure_type_messages,
            "skipped_unfinished": skipped_unfinished,
            "distinct_english_sources": len(en_primary),
            "dtc_json_entries": entries_total,
            "matched_code_module_rows": matched,
            "unmatched_code_module_entries": unmatched,
            "modules": len(per_module),
        }
    )
    return stats


# ---------------------------------------------------------------------------
# Source 4: Sensei Caruspex Turkish core translations + generated DTC tables
# ---------------------------------------------------------------------------
def _sensei_tr_files_by_id(
    data_root: Path, batch: NormalizedBatch
) -> tuple[dict[str, str], dict[str, str]]:
    tr_dir = data_root / "global/sensei-caruspex/translations/tr"
    tr_by_id: dict[str, str] = {}
    tr_file_by_id: dict[str, str] = {}
    if not tr_dir.is_dir():
        return tr_by_id, tr_file_by_id
    for path in sorted(tr_dir.glob("core_*.json")):
        rel = _rel(data_root, path)
        try:
            data = _read_json(path)
        except Exception as exc:
            batch.add_quarantine(rel, f"JSON parse failed: {exc}")
            continue
        if not isinstance(data, dict):
            continue
        for key, val in data.items():
            if key in tr_by_id:
                continue
            text = normalize_tr(val)
            if text:
                tr_by_id[str(key)] = text
                tr_file_by_id[str(key)] = path.name
    return tr_by_id, tr_file_by_id


def _sensei_en_map(
    data_root: Path,
    tr_by_id: dict[str, str],
    tr_file_by_id: dict[str, str],
    batch: NormalizedBatch,
) -> dict[str, dict[str, Any]]:
    src_dir = data_root / "global/sensei-caruspex/translations/source"
    records_by_en: dict[str, list[tuple[str, str, str]]] = defaultdict(list)
    order_by_en: dict[str, dict[str, int]] = defaultdict(dict)
    if not src_dir.is_dir():
        return {}
    for path in sorted(src_dir.glob("core_*.json")):
        rel = _rel(data_root, path)
        try:
            data = _read_json(path)
        except Exception as exc:
            batch.add_quarantine(rel, f"JSON parse failed: {exc}")
            continue
        if isinstance(data, dict):
            data = list(data.values())
        if not isinstance(data, list):
            continue
        for item in data:
            if not isinstance(item, dict):
                continue
            id_ = item.get("id")
            en_raw = item.get("en")
            if not isinstance(id_, str) or not isinstance(en_raw, str):
                continue
            tr = tr_by_id.get(id_)
            if not tr:
                continue
            en = normalize_tr(en_raw)
            if not en:
                continue
            tr_file = tr_file_by_id.get(id_, path.name)
            records_by_en[en].append((tr, tr_file, id_))
            order_by_en[en].setdefault(tr, len(order_by_en[en]))
    out: dict[str, dict[str, Any]] = {}
    for en, items in records_by_en.items():
        counts = Counter(tr for tr, _, _ in items)
        first_file: dict[str, str] = {}
        for tr, tr_file, _ in items:
            first_file.setdefault(tr, tr_file)
        ordered = sorted(
            counts, key=lambda t: (-counts[t], order_by_en[en].get(t, 0))
        )
        variants = [
            {"text": t, "count": int(counts[t]), "tr_file": first_file[t]}
            for t in ordered
        ]
        out[en] = {
            "text": ordered[0],
            "tr_file": first_file[ordered[0]],
            "variants": variants if len(variants) > 1 else [],
        }
    return out


def _fill_phrase_tr(phrase: str, args: str) -> str:
    if not args:
        return phrase
    parts = args.split("|")
    out: list[str] = []
    i = 0
    n = len(phrase)
    while i < n:
        ch = phrase[i]
        if ch == "%" and i + 1 < n and phrase[i + 1].isdigit():
            d = int(phrase[i + 1])
            if 1 <= d <= len(parts):
                out.append(parts[d - 1])
                i += 2
                continue
        out.append(ch)
        i += 1
    return "".join(out)


def _parse_sensei_phrase_table(
    gen_dir: Path,
    en_map: dict[str, dict[str, Any]],
) -> tuple[list[dict[str, Any] | None], dict[str, Any]]:
    path = gen_dir / "dtc_phrases.rs"
    stats: dict[str, Any] = {"path_exists": path.exists(), "phrases": 0, "missing_tr": 0}
    if not path.exists():
        return [], stats
    text = _read_text(path)
    marker = "pub static PHRASES"
    i = text.find(marker)
    if i < 0:
        return [], stats
    j = text.find("];", i)
    block = text[i:j if j >= 0 else len(text)]
    pat = re.compile(
        r'Text::new\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,?\s*\)'
    )
    phrases: list[dict[str, Any] | None] = []
    missing = 0
    for m in pat.finditer(block):
        en = normalize_tr(_rust_string(m.group(2)))
        entry = en_map.get(en)
        if entry:
            phrases.append(
                {
                    "tr": entry["text"],
                    "tr_file": entry["tr_file"],
                    "tr_variants": entry.get("variants") or [],
                }
            )
        else:
            phrases.append(None)
            missing += 1
    stats.update({"phrases": len(phrases), "missing_tr": missing})
    return phrases, stats


_RECORD_RU_RE = re.compile(
    r'^\s*(?:throttle\()?[ru]\(\s*"([^"]+)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*,'
)
_RECORD_Q_RE = re.compile(
    r'^\s*(?:throttle\()?q\(\s*"([^"]+)"\s*,\s*(\d+)\s*,\s*"((?:[^"\\]|\\.)*)"\s*,\s*(NO_PHRASE|\d+)\s*,\s*(true|false)\s*,'
)


def _parse_sensei_record_line(
    line: str,
    en_map: dict[str, dict[str, Any]],
    phrases: list[dict[str, Any] | None],
) -> tuple[dict[str, Any] | None, str | None]:
    """Return (parsed_record, skip_reason).

    skip_reason is None when parsed, 'no_match' for non-record lines,
    'unconfirmed' for ``u(...)`` records, 'missing_tr' when translation is
    absent/template composition failed.
    """
    if re.match(r"^\s*(?:throttle\()?u\(", line):
        return None, "unconfirmed"
    m = _RECORD_RU_RE.match(line)
    if m:
        code = canonical_code(m.group(1))
        en = normalize_tr(_rust_string(m.group(3)))
        entry = en_map.get(en)
        if not entry or not code:
            return None, "missing_tr"
        return (
            {
                "code": code,
                "text": entry["text"],
                "tr_files": [entry["tr_file"]],
                "record_kind": "plain",
            },
            None,
        )
    m = _RECORD_Q_RE.match(line)
    if m:
        code = canonical_code(m.group(1))
        what = int(m.group(2))
        args = normalize_tr(_rust_string(m.group(3)))
        how_tok = m.group(4)
        lead = m.group(5) == "true"
        if not code or what < 0 or what >= len(phrases):
            return None, "missing_tr"
        what_p = phrases[what]
        if not what_p:
            return None, "missing_tr"
        part = _fill_phrase_tr(what_p["tr"], args)
        files = [what_p["tr_file"]]
        if how_tok == "NO_PHRASE":
            text = part
        else:
            try:
                how = int(how_tok)
            except ValueError:
                return None, "missing_tr"
            if how < 0 or how >= len(phrases):
                return None, "missing_tr"
            how_p = phrases[how]
            if not how_p:
                return None, "missing_tr"
            files.append(how_p["tr_file"])
            text = f"{how_p['tr']}: {part}" if lead else f"{part} - {how_p['tr']}"
        text = normalize_tr(text)
        if not text or re.search(r"%\d", text):
            return None, "missing_tr"
        # Deduplicate while preserving order.
        files = list(dict.fromkeys(files))
        return (
            {
                "code": code,
                "text": text,
                "tr_files": files,
                "record_kind": "composed",
            },
            None,
        )
    return None, "no_match"


def _load_sensei(
    col: _Collector, data_root: Path, batch: NormalizedBatch
) -> dict[str, Any]:
    base = data_root / "global/sensei-caruspex"
    gen_dir = base / "crates/caruspex-data/src/generated"
    tr_dir = base / "translations/tr"
    src_dir = base / "translations/source"
    stats: dict[str, Any] = {
        "path": REL_SENSEI_TR_DIR,
        "exists": tr_dir.is_dir(),
        "generated_exists": gen_dir.is_dir(),
    }
    if not tr_dir.is_dir() or not src_dir.is_dir() or not gen_dir.is_dir():
        return stats
    tr_by_id, tr_file_by_id = _sensei_tr_files_by_id(data_root, batch)
    en_map = _sensei_en_map(data_root, tr_by_id, tr_file_by_id, batch)
    phrases, phrase_stats = _parse_sensei_phrase_table(gen_dir, en_map)
    stats["phrases"] = phrase_stats

    rows_added = 0
    table_stats: dict[str, Any] = {}
    for fn in ("dtc_generic_p.rs", "dtc_generic_cbu.rs"):
        path = gen_dir / fn
        tstat: dict[str, Any] = {"exists": path.exists()}
        if not path.exists():
            table_stats[fn] = tstat
            continue
        total = added = 0
        skip = Counter()
        for line in _read_text(path).splitlines():
            if not re.match(r"^\s*(?:throttle\()?[rqu]\(", line):
                continue
            total += 1
            rec, reason = _parse_sensei_record_line(line, en_map, phrases)
            if rec is None:
                skip[reason or "unknown"] += 1
                continue
            ok = col.add(
                rec["code"],
                rec["text"],
                system=SYS_SENSEI,
                source=REL_SENSEI_TR_DIR,
                license=LIC_SENSEI,
                brand="generic",
                scope="",
                meta={
                    "format": "sensei_caruspex_generic_tr",
                    "table": fn,
                    "record_kind": rec["record_kind"],
                    "tr_files": rec["tr_files"],
                },
            )
            if ok:
                added += 1
                rows_added += 1
        tstat.update(
            {
                "records": total,
                "rows": added,
                "skipped": {k: int(v) for k, v in sorted(skip.items())},
            }
        )
        table_stats[fn] = tstat

    # Brand-family tables in dtc_brands.rs
    brands_path = gen_dir / "dtc_brands.rs"
    bstat: dict[str, Any] = {"exists": brands_path.exists()}
    if brands_path.exists():
        btext = _read_text(brands_path)
        symbol_to_family: dict[str, str] = {}
        for line in btext.splitlines():
            m = re.match(
                r'\s*Family\s*\{\s*key:\s*"([^"]+)".*?records:\s*([A-Za-z0-9_]+)\s*,',
                line,
            )
            if m and m.group(2) != "&[]":
                symbol_to_family[m.group(2)] = m.group(1)
        static_pat = re.compile(
            r"static\s+(FAMILY_[A-Z0-9_]+):\s*&\[Record\]\s*=\s*&\[(.*?)\n\];",
            re.S,
        )
        total = added = 0
        skip = Counter()
        families = 0
        for sm in static_pat.finditer(btext):
            symbol = sm.group(1)
            family = symbol_to_family.get(symbol)
            if not family:
                continue
            families += 1
            brand = normalize_brand(family)
            for line in sm.group(2).splitlines():
                if not re.match(r"^\s*(?:throttle\()?[rqu]\(", line):
                    continue
                total += 1
                rec, reason = _parse_sensei_record_line(line, en_map, phrases)
                if rec is None:
                    skip[reason or "unknown"] += 1
                    continue
                ok = col.add(
                    rec["code"],
                    rec["text"],
                    system=SYS_SENSEI,
                    source=REL_SENSEI_TR_DIR,
                    license=LIC_SENSEI,
                    brand=brand,
                    scope="",
                    meta={
                        "format": "sensei_caruspex_brand_family_tr",
                        "table": "dtc_brands.rs",
                        "family": family,
                        "record_kind": rec["record_kind"],
                        "tr_files": rec["tr_files"],
                    },
                )
                if ok:
                    added += 1
                    rows_added += 1
        bstat.update(
            {
                "families": families,
                "records": total,
                "rows": added,
                "skipped": {k: int(v) for k, v in sorted(skip.items())},
            }
        )
    table_stats["dtc_brands.rs"] = bstat
    stats.update(
        {
            "source_ids": len(tr_by_id),
            "english_texts": len(en_map),
            "rows": rows_added,
            "tables": table_stats,
        }
    )
    return stats


# ---------------------------------------------------------------------------
# Source 5 (optional): local WP19 Turkish DTC TSV
# ---------------------------------------------------------------------------
def _load_tr_tsv(col: _Collector, data_root: Path, batch: NormalizedBatch) -> dict[str, Any]:
    path = data_root / "global/wp19_deep_hunt_tr/nebigoktug/dtc_tr.tsv"
    rel = _rel(data_root, path)
    stats: dict[str, Any] = {"path": rel, "exists": path.exists()}
    if not path.exists():
        return stats
    total = added = skipped = 0
    try:
        lines = _read_text(path).splitlines()
    except Exception as exc:
        batch.add_quarantine(rel, f"read failed: {exc}")
        stats["error"] = str(exc)
        return stats
    for row in csv.reader(lines, delimiter="\t"):
        if not row or not any(c.strip() for c in row):
            continue
        if row[0].lstrip().startswith("#"):
            continue
        total += 1
        if len(row) < 2:
            skipped += 1
            continue
        code = canonical_code(row[0])
        tr = normalize_tr(row[1])
        if not code or not tr:
            skipped += 1
            continue
        if col.add(
            code,
            tr,
            system=SYS_TSV,
            source=rel,
            license=LIC_TSV,
            brand="generic",
            scope="",
            meta={"format": "tr_dtc_tsv"},
        ):
            added += 1
    if skipped:
        batch.add_quarantine(rel, f"{skipped} malformed/empty TSV rows skipped")
    stats.update({"lines": total, "rows": added, "skipped": skipped})
    return stats


# ---------------------------------------------------------------------------
# Public ingest()
# ---------------------------------------------------------------------------
def _inspected_notes(data_root: Path) -> list[dict[str, str]]:
    checks = [
        (
            data_root / "staged/manuals_pipeline/parsed/turkey_public_manuals.json",
            "manifest of TR public owner manuals only; no structured code->TR DTC glossary",
        ),
        (
            data_root / "staged/manuals_pipeline/turkey_public",
            "owner manual text/PDF corpus inspected; no code-keyed TR DTC table found",
        ),
        (
            data_root / "stellantis/pypsadiag/i18n/PyPSADiag_tr.qt.ts",
            "unfinished Qt template (empty/unfinished translations); translated_tr.qt.ts used instead",
        ),
        (
            data_root / "stellantis/pypsadiag/data/DTCFailureType.json",
            "failure-type byte labels only; not full DTC descriptions, not mixed into dtc values",
        ),
        (
            data_root / "global/erdesigns-delphi-obd/languages/tr.json",
            "Turkish UI strings only (221); no DTC-code-keyed descriptions",
        ),
        (
            data_root / "stellantis/fiat_tr",
            "inspected; only suzuki-passthru-pro/suzuki_dtc.generated.h has structured TR DTC rows; forum/PDF/UI texts are not a code-keyed TR DTC glossary",
        ),
    ]
    notes = []
    for path, reason in checks:
        if path.exists():
            notes.append(
                {
                    "path": _rel(data_root, path) if path != data_root else "data/",
                    "reason": reason,
                }
            )
    return notes


def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    data_root_path = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    col = _Collector()

    builtin_stats = _load_builtin(col, data_root_path)
    suzuki_stats = _load_suzuki(col, data_root_path)
    pypsa_stats = _load_pypsadiag(col, data_root_path, batch)
    sensei_stats = _load_sensei(col, data_root_path, batch)
    tsv_stats = _load_tr_tsv(col, data_root_path, batch)

    # Analyze each code once (translations key unique per code).
    code_analysis: dict[str, dict[str, Any]] = {}
    for code in sorted(col.by_code):
        code_analysis[code] = _analyze_code(col.by_code[code])

    translations_count = 0
    dtcs_count = 0
    emitted_system_counts: Counter[str] = Counter()
    emitted_source_counts: Counter[str] = Counter()
    emitted_conf_counts: Counter[str] = Counter()

    # translations rows: one per canonical code, scope='glossary'.
    for code in sorted(code_analysis):
        a = code_analysis[code]
        winner = a["winner"]
        extra: dict[str, Any] = {
            "format": "tr_dtc_glossary",
            "tr_glossary": True,
            "tr_confidence": a["confidence"],
            "tr_sources": a["sources"],
            "tr_source_systems": a["systems"],
            "tr_source_count": len(a["systems"]),
            "tr_source_licenses": a["source_licenses"],
            "tr_text_agreement": bool(a["text_agreement"]),
            "tr_chosen_support": int(a["support_count"]),
        }
        if a["variants"]:
            extra["tr_variants"] = a["variants"]
        batch.add_row(
            "translations",
            {
                "locale": "tr",
                "context": "dtc",
                "key": code,
                "value": a["text"],
                "scope": "glossary",
                "extra": extra,
                "source": winner["source"],
                "license": winner["license"],
            },
            confidence=a["confidence"],
        )
        translations_count += 1
        emitted_conf_counts[a["confidence"]] += 1

    # dtcs rows: match existing brand/scope conventions from each source.
    # related_codes: preserve base-code relation for UDS suffix codes when
    # the base code exists anywhere in the collected glossary.
    all_codes = set(col.by_code)
    for key in sorted(col.by_row):
        code, brand, scope = key
        contribs = col.by_row[key]
        a_code = code_analysis[code]
        choice = _choose_text(contribs)
        winner = choice["winner"]
        related: list[str] = []
        m = re.fullmatch(r"([PBCU][0-9A-F]{4})-[0-9A-F]{2}", code)
        if m and m.group(1) in all_codes:
            related.append(m.group(1))
        row_meta = []
        for c in sorted(
            contribs,
            key=lambda x: (
                SYSTEM_PRIORITY.get(x["system"], 99),
                x["source"],
            ),
        ):
            meta = {"source_system": c["system"], "source": c["source"]}
            meta.update(c["meta"])
            row_meta.append(meta)
        extra = {
            "format": "tr_dtc_glossary",
            "tr_glossary": True,
            "tr_confidence": a_code["confidence"],
            "tr_sources": a_code["sources"],
            "tr_source_systems": a_code["systems"],
            "tr_source_count": len(a_code["systems"]),
            "tr_source_licenses": a_code["source_licenses"],
            "tr_text_agreement": bool(a_code["text_agreement"]),
            "tr_chosen_support": int(a_code["support_count"]),
            "tr_row_sources": sorted({c["source"] for c in contribs}),
            "tr_row_source_systems": sorted(
                {c["system"] for c in contribs},
                key=lambda s: SYSTEM_PRIORITY.get(s, 99),
            ),
            "tr_row_text_agreement": bool(choice["text_agreement"]),
            "tr_row_chosen_support": int(choice["support_count"]),
            "tr_row_meta": row_meta,
        }
        if choice["variants"]:
            extra["tr_variants"] = choice["variants"]
        batch.add_row(
            "dtcs",
            {
                "code": code,
                "brand": brand,
                "scope": scope,
                "title_tr": choice["text"],
                "description_tr": choice["text"],
                "related_codes": related,
                "extra": extra,
                "source": winner["source"],
                "license": winner["license"],
            },
            confidence=a_code["confidence"],
        )
        dtcs_count += 1
        emitted_source_counts[winner["source"]] += 1
        for s in {c["system"] for c in contribs}:
            emitted_system_counts[s] += 1

    # Register only sources that actually contributed rows (paths exist).
    if builtin_stats.get("rows"):
        batch.add_source(
            ROOT / REL_BUILTIN,
            kind="tr_dtc_builtin_rust_table",
            title=f"Built-in dtc.rs Turkish DTC table ({builtin_stats['rows']} codes)",
            license=LIC_BUILTIN,
            confidence=CONF_AUTO,
            tier="builtin",
            records=builtin_stats["rows"],
            notes="DTC_TR_DESCRIPTIONS parsed read-only; GPL-3.0 per builder LICENSE_PREFIXES.",
        )
    if suzuki_stats.get("rows"):
        batch.add_source(
            suzuki_stats["path"],
            kind="tr_dtc_suzuki_generated_header",
            title=(
                "Suzuki passthru-pro generated DTC header Turkish descriptions "
                f"({suzuki_stats['rows']} codes, {suzuki_stats['definitions']} definitions)"
            ),
            license=LIC_SUZUKI,
            confidence=CONF_AUTO,
            tier="suzuki_local",
            records=suzuki_stats["rows"],
            notes=(
                "Read-only suzuki_dtc.generated.h inventory header only; active-test/utility "
                "headers and binaries are never opened."
            ),
        )
    if pypsa_stats.get("matched_code_module_rows"):
        batch.add_source(
            pypsa_stats["path"],
            kind="tr_dtc_pypsadiag_translated_qt_ts",
            title=(
                "PyPSADiag Turkish Qt translations matched to Diagbox DTC JSON "
                f"({pypsa_stats['matched_code_module_rows']} code/module rows)"
            ),
            license=LIC_PYPSADIAG,
            confidence=CONF_AUTO,
            tier="pypsadiag_tr",
            records=pypsa_stats["matched_code_module_rows"],
            notes=(
                "Only non-empty translated_tr.qt.ts messages whose normalized English source "
                "equals a DTC JSON name; DTCFailureType labels excluded."
            ),
        )
    if sensei_stats.get("rows"):
        batch.add_source(
            REL_SENSEI_TR_DIR,
            kind="tr_dtc_sensei_core_translations_tree",
            title=(
                "Sensei Caruspex Turkish core translation JSON tree "
                f"({sensei_stats['rows']} generic/brand DTC rows)"
            ),
            license=LIC_SENSEI,
            confidence=CONF_AUTO,
            tier="sensei_tr",
            records=sensei_stats["rows"],
            notes=(
                "translations/tr/core_*.json joined by id with translations/source/core_*.json; "
                "mapped to codes via checked-in generated Rust DTC tables "
                "(dtc_generic_p.rs, dtc_generic_cbu.rs, dtc_brands.rs, dtc_phrases.rs); UI texts and u() records skipped."
            ),
        )
    if tsv_stats.get("rows"):
        batch.add_source(
            tsv_stats["path"],
            kind="tr_dtc_tsv",
            title=f"Local Turkish DTC TSV ({tsv_stats['rows']} rows)",
            license=LIC_TSV,
            confidence=CONF_AUTO,
            tier="wp19_tr_tsv",
            records=tsv_stats["rows"],
            notes=(
                "Local deep-hunt snapshot data/global/wp19_deep_hunt_tr/nebigoktug/dtc_tr.tsv; "
                "no license file/header recorded locally -> license unspecified (read-only)."
            ),
        )

    confidence_dist = Counter()
    for a in code_analysis.values():
        confidence_dist[a["confidence"]] += 1
    system_code_stats = {
        s: {
            "codes": len(col.system_codes[s]),
            "contributions": int(col.system_contributions[s]),
        }
        for s in sorted(col.system_codes, key=lambda x: SYSTEM_PRIORITY.get(x, 99))
    }
    stats = {
        "unique_codes": len(code_analysis),
        "translations_rows": translations_count,
        "dtcs_rows": dtcs_count,
        "confidence_by_code": {k: int(v) for k, v in sorted(confidence_dist.items())},
        "confirmation_systems": system_code_stats,
        "emitted_dtcs_by_source_system": {
            k: int(v)
            for k, v in sorted(
                emitted_system_counts.items(),
                key=lambda kv: SYSTEM_PRIORITY.get(kv[0], 99),
            )
        },
        "emitted_dtcs_by_source": {
            k: int(v) for k, v in sorted(emitted_source_counts.items())
        },
        "emitted_translations_by_confidence": {
            k: int(v) for k, v in sorted(emitted_conf_counts.items())
        },
        "code_text_agreement": {
            "agree": sum(1 for a in code_analysis.values() if a["text_agreement"]),
            "disagree": sum(1 for a in code_analysis.values() if not a["text_agreement"]),
            "multi_system_same_text": sum(
                1
                for a in code_analysis.values()
                if len(a["systems"]) >= 2 and a["support_count"] >= 2
            ),
        },
        "sources": {
            "builtin_dtc_rs": builtin_stats,
            "suzuki_passthru_dtc_header": suzuki_stats,
            "pypsadiag_translated_tr_qt": pypsa_stats,
            "sensei_caruspex_tr": sensei_stats,
            "wp19_tr_dtc_tsv": tsv_stats,
        },
        "inspected_without_emitted_rows": _inspected_notes(data_root_path),
    }
    batch.stats["tr_dtc_glossary"] = stats
    return batch


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _check_batch_invariants(batch: NormalizedBatch, *, label: str, real_root: bool) -> None:
    assert isinstance(batch, NormalizedBatch), f"{label}: not NormalizedBatch"
    source_keys = set(batch.sources)
    assert source_keys, f"{label}: no sources registered"
    for table, rows in batch.rows.items():
        for row in rows:
            assert row.get("vehicle_verified") == 0, f"{label}: {table} vehicle_verified != 0"
            assert str(row.get("source") or "").strip(), f"{label}: {table} missing source"
            assert str(row.get("license") or "").strip(), f"{label}: {table} missing license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE, (
                f"{label}: {table} bad confidence {row.get('confidence')!r}"
            )
            assert row.get("source") in source_keys, (
                f"{label}: {table} source not registered: {row.get('source')}"
            )
    for key, entry in batch.sources.items():
        if real_root:
            assert (ROOT / key).exists(), f"{label}: source path missing: {key}"
        assert str(entry.get("license") or "").strip(), f"{label}: source {key} no license"
        assert entry.get("confidence") in ALLOWED_CONFIDENCE, (
            f"{label}: source {key} bad confidence"
        )
    assert CONF_AUTO in ALLOWED_CONFIDENCE, f"{label}: ALLOWED_CONFIDENCE lacks auto_glossary_tr"

    translations = batch.rows.get("translations") or []
    dtcs = batch.rows.get("dtcs") or []
    assert translations, f"{label}: no translations rows"
    assert dtcs, f"{label}: no dtcs rows"
    seen_t: set[tuple[str, str, str, str]] = set()
    for row in translations:
        assert row.get("locale") == "tr", f"{label}: translations locale != tr"
        assert row.get("context") == "dtc", f"{label}: translations context != dtc"
        assert row.get("scope") == "glossary", f"{label}: unexpected translations scope"
        key = str(row.get("key") or "")
        assert key and canonical_code(key) == key, f"{label}: non-canonical translations key {key!r}"
        assert normalize_tr(row.get("value")), f"{label}: empty translation value for {key}"
        assert row.get("confidence") in (CONF_AUTO, CONF_MULTI)
        extra = json.loads(row.get("extra") or "{}")
        assert extra.get("tr_glossary") is True, f"{label}: translation extra missing tr_glossary"
        assert isinstance(extra.get("tr_sources"), list) and extra["tr_sources"], (
            f"{label}: translation extra missing tr_sources for {key}"
        )
        assert extra.get("tr_confidence") == row.get("confidence")
        tkey = (row["locale"], row["context"], key, row["scope"])
        assert tkey not in seen_t, f"{label}: duplicate translation key {tkey}"
        seen_t.add(tkey)

    seen_d: set[tuple[str, str, str]] = set()
    for row in dtcs:
        code = str(row.get("code") or "")
        assert code and canonical_code(code) == code, f"{label}: bad dtcs code {code!r}"
        assert row.get("brand"), f"{label}: dtcs {code} missing brand"
        assert isinstance(row.get("scope"), str)
        assert normalize_tr(row.get("title_tr")), f"{label}: dtcs {code} missing title_tr"
        assert normalize_tr(row.get("description_tr")), (
            f"{label}: dtcs {code} missing description_tr"
        )
        # Never write English fields from this ingestor.
        assert row.get("title") in (None, ""), f"{label}: dtcs {code} sets EN title"
        assert row.get("description") in (None, ""), f"{label}: dtcs {code} sets EN description"
        assert row.get("confidence") in (CONF_AUTO, CONF_MULTI)
        extra = json.loads(row.get("extra") or "{}")
        assert extra.get("tr_glossary") is True, f"{label}: dtcs extra missing tr_glossary"
        assert isinstance(extra.get("tr_sources"), list) and extra["tr_sources"], (
            f"{label}: dtcs extra missing tr_sources for {code}"
        )
        dkey = (code, row.get("brand"), row.get("scope"))
        assert dkey not in seen_d, f"{label}: duplicate dtcs key {dkey}"
        seen_d.add(dkey)


def _run_backfill_selftest() -> dict[str, Any]:
    """Synthetic coverage for ``backfill_generic_sae_tr`` (WP20)."""
    assert CONF_BACKFILL in ALLOWED_CONFIDENCE, (
        "ALLOWED_CONFIDENCE lacks generic_sae_tr_backfill"
    )
    input_rows: list[dict[str, Any]] = [
        # Generic lookup sources (only brand='generic' + non-empty tr).
        {
            "code": "P0300", "brand": "generic", "scope": "",
            "title_tr": "P0300 TR", "description_tr": "Rastgele çoklu silindir ateşleme arızası",
            "confidence": "auto_glossary_tr",
            "source": "data/obdex/P0xxx_enriched.yaml", "license": "CC0-1.0",
            "extra": '{"format":"obdex"}', "vehicle_verified": 0,
        },
        {
            "code": "P0420", "brand": "generic", "scope": "",
            "description_tr": "Katalizör verimliliği düşük",
            "confidence": "imported_unverified",
            "source": "data/obdex/P0xxx_enriched.yaml", "license": "CC0-1.0",
            "vehicle_verified": 0,
        },
        {
            "code": "P1000", "brand": "generic", "scope": "",
            "description_tr": "Genel SAE P1000 test metni",
            "confidence": "imported_unverified",
            "source": "data/obdex/P1xxx_enriched.yaml", "license": "CC0-1.0",
            "vehicle_verified": 0,
        },
        # Duplicate generic code, same tier -> deterministic sorted source.
        {
            "code": "0xp0301", "brand": "generic", "scope": "s2",
            "description_tr": "Kaynak B metni",
            "confidence": "auto_glossary_tr",
            "source": "data/obdex/b.yaml", "license": "CC0-1.0",
            "vehicle_verified": 0,
        },
        {
            "code": "P0301", "brand": "generic", "scope": "s1",
            "description_tr": "Kaynak A metni",
            "confidence": "auto_glossary_tr",
            "source": "data/obdex/a.yaml", "license": "CC0-1.0",
            "vehicle_verified": 0,
        },
        # Duplicate generic code, higher confidence tier wins.
        {
            "code": "P0302", "brand": "generic", "scope": "",
            "description_tr": "Düşük güven metni",
            "confidence": "imported_unverified",
            "source": "data/obdex/a.yaml", "license": "CC0-1.0",
            "vehicle_verified": 0,
        },
        {
            "code": "P0302", "brand": "generic", "scope": "",
            "description_tr": "Çok kaynaklı doğrulanmış metin",
            "confidence": "multi_source_confirmed",
            "source": "data/obdex/z.yaml", "license": "CC0-1.0",
            "vehicle_verified": 0,
        },
        # Generic blank code must not become a lookup source.
        {
            "code": "P0400", "brand": "generic", "scope": "",
            "description_tr": "   ", "confidence": "imported_unverified",
            "source": "data/obdex/blank.yaml", "license": "CC0-1.0",
            "vehicle_verified": 0,
        },
        # Non-generic brand must never contribute lookup text.
        {
            "code": "P0500", "brand": "suzuki", "scope": "suzuki",
            "description_tr": "Suzuki özel metni", "confidence": "imported_unverified",
            "source": "data/suzuki/suzuki.h", "license": "proprietary_local_only",
            "vehicle_verified": 0,
        },
        # OEM target: blank description_tr gets backfilled; all provenance kept.
        {
            "code": "p0300", "brand": "bmw", "scope": "engine",
            "title_tr": "OEM başlık korunur", "description_tr": None,
            "confidence": "imported_unverified", "source": "data/bmw/bmw.sqlite",
            "license": "MIT", "extra": '{"format":"bmw_dtc","keep":true}',
            "sources": '["data/bmw/bmw.sqlite"]', "vehicle_verified": 0,
        },
        # Whitespace-only description_tr also counts as blank.
        {
            "code": "P0420", "brand": "ford", "scope": "",
            "description_tr": " \t ", "confidence": "imported_unverified",
            "source": "data/ford/ford.json", "license": "CC0-1.0",
            "vehicle_verified": 0,
        },
        {
            "code": "P0301", "brand": "honda", "scope": "",
            "description_tr": "", "confidence": "imported_unverified",
            "source": "data/honda/honda.json", "license": "MIT",
            "vehicle_verified": 0,
        },
        {
            "code": "P0302", "brand": "mazda", "scope": "",
            "description_tr": None, "confidence": "imported_unverified",
            "source": "data/mazda/mazda.json", "license": "MIT",
            "vehicle_verified": 0,
        },
        # Generic SAE P1000 fills non-suzuki target rows too.
        {
            "code": "P1000", "brand": "bmw", "scope": "",
            "description_tr": None, "confidence": "imported_unverified",
            "source": "data/bmw/p1.json", "license": "MIT",
            "vehicle_verified": 0,
        },
        # Suzuki P1xxx must be excluded even when generic P1000 exists.
        {
            "code": "P1000", "brand": "suzuki", "scope": "suzuki",
            "title_tr": "Suzuki başlık", "description_tr": None,
            "confidence": "imported_unverified", "source": "data/suzuki/suzuki.h",
            "license": "proprietary_local_only", "vehicle_verified": 0,
        },
        # Existing OEM-specific Turkish is never overwritten.
        {
            "code": "P0300", "brand": "mercedes", "scope": "",
            "description_tr": "Mercedes OEM özel Türkçe açıklama",
            "confidence": "oem_manual", "source": "data/mercedes/oem.json",
            "license": "proprietary_local_only", "vehicle_verified": 0,
        },
        # Suzuki-only text must not leak onto another brand.
        {
            "code": "P0500", "brand": "toyota", "scope": "",
            "description_tr": None, "confidence": "imported_unverified",
            "source": "data/toyota/toyota.json", "license": "MIT",
            "vehicle_verified": 0,
        },
        # Unmatched blank row stays untouched.
        {
            "code": "P9999", "brand": "fiat", "scope": "",
            "description_tr": None, "confidence": "imported_unverified",
            "source": "data/fiat/fiat.json", "license": "proprietary_local_only",
            "vehicle_verified": 0,
        },
    ]
    originals = [dict(r) for r in input_rows]
    out, stats = backfill_generic_sae_tr(input_rows)
    assert input_rows == originals, "backfill helper mutated input rows"
    assert len(out) == len(input_rows), "backfill changed row count"

    def find(rows: list[dict[str, Any]], code: str, brand: str, scope: str,
             source: str) -> dict[str, Any]:
        for r in rows:
            if (
                canonical_code(r.get("code")) == code
                and r.get("brand") == brand
                and r.get("scope") == scope
                and r.get("source") == source
            ):
                return r
        raise AssertionError(f"missing synthetic row {code}/{brand}/{scope}/{source}")

    # Generic -> OEM fills, confidence, invariant 0, provenance/title preserved.
    bmw_p0300 = find(out, "P0300", "bmw", "engine", "data/bmw/bmw.sqlite")
    assert bmw_p0300["description_tr"] == "Rastgele çoklu silindir ateşleme arızası"
    assert bmw_p0300["confidence"] == CONF_BACKFILL
    assert bmw_p0300["vehicle_verified"] == 0
    assert bmw_p0300["code"] == "p0300", "target code was modified"
    assert bmw_p0300["brand"] == "bmw" and bmw_p0300["scope"] == "engine"
    assert bmw_p0300["source"] == "data/bmw/bmw.sqlite"
    assert bmw_p0300["license"] == "MIT"
    assert bmw_p0300["extra"] == '{"format":"bmw_dtc","keep":true}'
    assert bmw_p0300["sources"] == '["data/bmw/bmw.sqlite"]'
    assert bmw_p0300["title_tr"] == "OEM başlık korunur"

    ford_p0420 = find(out, "P0420", "ford", "", "data/ford/ford.json")
    assert ford_p0420["description_tr"] == "Katalizör verimliliği düşük"
    assert ford_p0420["confidence"] == CONF_BACKFILL
    assert ford_p0420["source"] == "data/ford/ford.json"
    assert ford_p0420["vehicle_verified"] == 0

    # Same-tier duplicates pick lexicographically sorted source (a.yaml).
    honda_p0301 = find(out, "P0301", "honda", "", "data/honda/honda.json")
    assert honda_p0301["description_tr"] == "Kaynak A metni"
    assert honda_p0301["confidence"] == CONF_BACKFILL

    # Higher-confidence duplicate wins regardless of source order.
    mazda_p0302 = find(out, "P0302", "mazda", "", "data/mazda/mazda.json")
    assert mazda_p0302["description_tr"] == "Çok kaynaklı doğrulanmış metin"
    assert mazda_p0302["confidence"] == CONF_BACKFILL

    bmw_p1000 = find(out, "P1000", "bmw", "", "data/bmw/p1.json")
    assert bmw_p1000["description_tr"] == "Genel SAE P1000 test metni"
    assert bmw_p1000["confidence"] == CONF_BACKFILL

    # Suzuki P1xxx excluded even with matching generic lookup.
    suz_p1000 = find(out, "P1000", "suzuki", "suzuki", "data/suzuki/suzuki.h")
    assert suz_p1000["description_tr"] is None
    assert suz_p1000["confidence"] == "imported_unverified"
    assert suz_p1000["title_tr"] == "Suzuki başlık"
    assert suz_p1000["source"] == "data/suzuki/suzuki.h"

    # Existing OEM-specific description_tr and confidence preserved.
    merc_p0300 = find(out, "P0300", "mercedes", "", "data/mercedes/oem.json")
    assert merc_p0300["description_tr"] == "Mercedes OEM özel Türkçe açıklama"
    assert merc_p0300["confidence"] == "oem_manual"
    assert merc_p0300["source"] == "data/mercedes/oem.json"

    # Unmatched / non-generic-only / blank-generic rows stay untouched.
    toyota_p0500 = find(out, "P0500", "toyota", "", "data/toyota/toyota.json")
    assert toyota_p0500["description_tr"] is None
    assert toyota_p0500["confidence"] == "imported_unverified"
    fiat_p9999 = find(out, "P9999", "fiat", "", "data/fiat/fiat.json")
    assert fiat_p9999["description_tr"] is None
    assert fiat_p9999["confidence"] == "imported_unverified"
    generic_p0400 = find(out, "P0400", "generic", "", "data/obdex/blank.yaml")
    assert generic_p0400["description_tr"] == "   "
    assert generic_p0400["confidence"] == "imported_unverified"

    # Stats + global invariants.
    assert stats["filled"] == 5, stats
    assert stats["generic_lookup_codes"] == 5, stats
    assert stats["generic_lookup_rows"] == 7, stats
    assert stats["excluded_suzuki_p1"] == 1, stats
    assert stats["unmatched"] == 3, stats
    assert stats["filled_by_brand"] == {
        "bmw": 2, "ford": 1, "honda": 1, "mazda": 1,
    }, stats
    for r in out:
        assert r["vehicle_verified"] == 0
        assert str(r.get("source") or "").strip()
    return {
        "ok": True,
        "stats": stats,
        "filled_samples": {
            "bmw_P0300": bmw_p0300["description_tr"],
            "honda_P0301": honda_p0301["description_tr"],
            "mazda_P0302": mazda_p0302["description_tr"],
            "suzuki_P1000_excluded": suz_p1000["description_tr"],
            "mercedes_existing_preserved": merc_p0300["description_tr"],
            "unmatched_fiat_P9999": fiat_p9999["description_tr"],
        },
    }


def _run_fixture_test() -> dict[str, Any]:
    """Tiny isolated fixture under /tmp/opencode (never touches shared data/)."""
    tmp_base = Path("/tmp/opencode")
    if not tmp_base.is_dir():
        tmp_base = Path(tempfile.gettempdir())
    start = time.perf_counter()
    with tempfile.TemporaryDirectory(dir=str(tmp_base), prefix="tr_dtc_fixture_") as td:
        root = Path(td)
        data_root = root / "data"
        # Minimal Suzuki header
        suz = data_root / "stellantis/fiat_tr/suzuki-passthru-pro/suzuki_dtc.generated.h"
        suz.parent.mkdir(parents=True, exist_ok=True)
        suz.write_text(
            "#pragma once\n"
            "struct DbDtcDefinition { int id; const char* code; const char* tr; const char* en; };\n"
            "static const DbDtcDefinition kDbDtcDefinitions[] = {\n"
            '{1,"P0301","Silindir 1 test Tr metni","Cylinder 1 misfire test"},\n'
            '{2,"0xP0420","Katalizor test TR","Catalyst test"},\n'
            '{3,"P0301","Silindir 1 ikinci varyant","Cylinder 1 alt"},\n'
            '{4,"B1007-01","\\"YOLCU\\" test TR","Passenger test"},\n'
            "};\n",
            encoding="utf-8",
        )
        # Minimal PyPSADiag DTC JSON + Turkish .ts
        py_json = data_root / "stellantis/pypsadiag/data/dtc/TEST.json"
        py_json.parent.mkdir(parents=True, exist_ok=True)
        py_json.write_text(
            json.dumps(
                {
                    "_comment": {"name": "fixture"},
                    "B120E": {"name": "Test stellantis fault"},
                    "B120F": {"name": "Untranslated test fault"},
                },
                ensure_ascii=False,
                indent=2,
            ),
            encoding="utf-8",
        )
        ts = data_root / "stellantis/pypsadiag/i18n/PyPSADiag_translated_tr.qt.ts"
        ts.parent.mkdir(parents=True, exist_ok=True)
        ts.write_text(
            "<?xml version='1.0' encoding='utf-8'?>\n"
            "<TS version=\"2.1\" language=\"tr_TR\" sourcelanguage=\"en_EN\">\n"
            "<context>\n"
            "  <name />\n"
            "  <message>\n"
            "    <location filename=\"../data/dtc/TEST.json\" line=\"4\" />\n"
            "    <source>Test stellantis fault</source>\n"
            "    <translation>Test Stellantis arızası</translation>\n"
            "  </message>\n"
            "  <message>\n"
            "    <location filename=\"../data/DTCFailureType.json\" line=\"2\" />\n"
            "    <source>No Sub Type Information</source>\n"
            "    <translation>Alt Tip Bilgisi Yok</translation>\n"
            "  </message>\n"
            "</context>\n"
            "</TS>\n",
            encoding="utf-8",
        )
        fb = ingest(data_root)
        _check_batch_invariants(fb, label="fixture", real_root=False)

        trans = {
            row["key"]: row for row in fb.rows.get("translations", [])
        }
        dtcs_by_key = {
            (row["code"], row["brand"], row["scope"]): row
            for row in fb.rows.get("dtcs", [])
        }
        # Builtin + Suzuki confirm P0301 => multi_source_confirmed; canonical
        # value prefers builtin priority over Suzuki fixture text.
        assert "P0301" in trans
        assert trans["P0301"]["confidence"] == CONF_MULTI, trans["P0301"]["confidence"]
        p301_extra = json.loads(trans["P0301"]["extra"])
        assert len(p301_extra.get("tr_variants") or []) >= 2
        assert p301_extra["tr_text_agreement"] is False
        assert ("P0301", "generic", "") in dtcs_by_key
        assert ("P0301", "suzuki", "suzuki") in dtcs_by_key
        assert "test Tr metni" in dtcs_by_key[("P0301", "suzuki", "suzuki")]["description_tr"]
        # 0xP0420 normalized to P0420 and matches builtin P0420 => multi
        assert "P0420" in trans
        assert trans["P0420"]["confidence"] == CONF_MULTI
        assert ("P0420", "suzuki", "suzuki") in dtcs_by_key
        assert dtcs_by_key[("P0420", "suzuki", "suzuki")]["description_tr"] == "Katalizor test TR"
        # Suffix OEM code, single source => auto_glossary_tr; escaped quotes parsed
        assert "B1007-01" in trans
        assert trans["B1007-01"]["confidence"] == CONF_AUTO
        b1007 = dtcs_by_key[("B1007-01", "suzuki", "suzuki")]
        assert '"YOLCU" test TR' in b1007["description_tr"]
        assert json.loads(b1007["related_codes"]) == ["B1007"] or json.loads(b1007["related_codes"]) == []
        # PyPSADiag fixture row
        assert "B120E" in trans
        assert trans["B120E"]["confidence"] == CONF_AUTO
        b120e = dtcs_by_key[("B120E", "stellantis", "TEST")]
        assert b120e["description_tr"] == "Test Stellantis arızası"
        assert "B120F" not in trans
        # Sources include builtin + fixture paths, all non-empty licenses.
        assert REL_BUILTIN in fb.sources
        assert "data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_dtc.generated.h" in fb.sources
        assert "data/stellantis/pypsadiag/i18n/PyPSADiag_translated_tr.qt.ts" in fb.sources
        elapsed = time.perf_counter() - start
        return {
            "ok": True,
            "runtime_s": round(elapsed, 3),
            "counts": fb.counts(),
            "confidence_by_code": fb.stats.get("tr_dtc_glossary", {}).get(
                "confidence_by_code", {}
            ),
        }


def selftest() -> int:
    start = time.perf_counter()
    batch = ingest(DEFAULT_DATA_ROOT)
    elapsed = time.perf_counter() - start
    _check_batch_invariants(batch, label="real", real_root=True)

    stats = batch.stats.get("tr_dtc_glossary") or {}
    trans_by_key = {row["key"]: row for row in batch.rows.get("translations", [])}
    dtcs_by_key = {
        (row["code"], row["brand"], row["scope"]): row
        for row in batch.rows.get("dtcs", [])
    }
    for code in ("P0301", "P0420"):
        assert code in trans_by_key, f"missing builtin code {code}"
        row = trans_by_key[code]
        assert normalize_tr(row["value"]), f"empty value for {code}"
        assert row["confidence"] == CONF_MULTI or row["confidence"] == CONF_AUTO
        assert row.get("source") == REL_BUILTIN, (
            f"{code} canonical primary source should be builtin, got {row.get('source')}"
        )
        assert (code, "generic", "") in dtcs_by_key, f"missing generic dtcs row {code}"
        assert dtcs_by_key[(code, "generic", "")]["confidence"] == CONF_MULTI
        extra = json.loads(row["extra"])
        assert "sensei_caruspex_tr" in extra.get("tr_source_systems", [])
    assert "P0301" in trans_by_key and "Silindir 1" in trans_by_key["P0301"]["value"]
    assert "P0420" in trans_by_key and "Katalizör" in trans_by_key["P0420"]["value"]

    # Suzuki header rows + translations
    for code in ("P0530", "B1007-01", "P0093"):
        assert code in trans_by_key, f"missing Suzuki code {code}"
        assert normalize_tr(trans_by_key[code]["value"])
        assert (code, "suzuki", "suzuki") in dtcs_by_key, f"missing Suzuki dtcs row {code}"
        assert normalize_tr(dtcs_by_key[(code, "suzuki", "suzuki")]["description_tr"])
    assert "Klima" in dtcs_by_key[("P0530", "suzuki", "suzuki")]["description_tr"]
    assert "YOLCU" in dtcs_by_key[("B1007-01", "suzuki", "suzuki")]["description_tr"]

    # PyPSADiag Stellantis rows
    assert ("B1000", "stellantis", "AAS") in dtcs_by_key, "missing PyPSADiag AAS B1000"
    aas = dtcs_by_key[("B1000", "stellantis", "AAS")]
    assert "Park" in aas["description_tr"] or "kalibrasyon" in aas["description_tr"]
    assert "B120E" in trans_by_key and normalize_tr(trans_by_key["B120E"]["value"])
    assert "B1000" in trans_by_key

    # Sensei generic + brand-family rows
    assert "P0001" in trans_by_key
    p1_extra = json.loads(trans_by_key["P0001"]["extra"])
    assert "sensei_caruspex_tr" in p1_extra.get("tr_source_systems", [])
    assert trans_by_key["P0001"]["confidence"] == CONF_MULTI
    assert ("B1000", "vag", "") in dtcs_by_key, "missing Sensei VAG B1000 row"
    vag_b1000 = dtcs_by_key[("B1000", "vag", "")]
    assert normalize_tr(vag_b1000["description_tr"])
    assert normalize_tr(vag_b1000["title_tr"])
    assert ("P0001", "generic", "") in dtcs_by_key

    # Multi-source / auto confidence distribution
    dist = stats.get("confidence_by_code", {})
    assert dist.get(CONF_MULTI, 0) > 0, "no multi_source_confirmed rows"
    assert dist.get(CONF_AUTO, 0) > 0, "no auto_glossary_tr rows"

    # Optional local WP19 TR TSV if present in shared data
    tsv_path = DEFAULT_DATA_ROOT / "global/wp19_deep_hunt_tr/nebigoktug/dtc_tr.tsv"
    if tsv_path.exists():
        assert REL_TSV in batch.sources, "TSV exists but source not registered"
        assert "P0016" in trans_by_key
        p16_extra = json.loads(trans_by_key["P0016"]["extra"])
        assert "wp19_tr_dtc_tsv" in p16_extra.get("tr_source_systems", [])
        assert ("P0016", "generic", "") in dtcs_by_key

    backfill_selftest = _run_backfill_selftest()
    fixture = _run_fixture_test()

    print(batch.summary())
    print(
        "tr_dtc_glossary.selftest OK: "
        f"rows={sum(batch.counts().values())} "
        f"translations={len(batch.rows.get('translations', []))} "
        f"dtcs={len(batch.rows.get('dtcs', []))} "
        f"sources={len(batch.sources)} "
        f"unique_codes={stats.get('unique_codes')} "
        f"confidence={stats.get('confidence_by_code')} "
        f"runtime={elapsed:.3f}s fixture={fixture['runtime_s']}s"
    )
    print("confidence_by_code:", json_compact(stats.get("confidence_by_code", {})))
    print(
        "confirmation_systems:",
        json_compact(stats.get("confirmation_systems", {})),
    )
    print(
        "code_text_agreement:",
        json_compact(stats.get("code_text_agreement", {})),
    )
    print("sources_emitted:", json_compact(sorted(batch.sources)))
    print(
        "dtcs_rows_by_system:",
        json_compact(stats.get("emitted_dtcs_by_source_system", {})),
    )
    print(
        "inspected_without_emitted_rows:",
        json_compact(stats.get("inspected_without_emitted_rows", [])),
    )
    print("backfill_selftest:", json_compact(backfill_selftest))
    print("fixture:", json_compact(fixture))
    return 0


def main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    if "--selftest" in args:
        try:
            return selftest()
        except AssertionError as exc:
            print(f"tr_dtc_glossary.selftest FAILED: {exc}", file=sys.stderr)
            return 1
        except Exception as exc:
            print(f"tr_dtc_glossary.selftest ERROR: {exc}", file=sys.stderr)
            return 1
    data_root = DEFAULT_DATA_ROOT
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
