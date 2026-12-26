#!/usr/bin/env python3
"""WP18-B ingestor: Suzuki/Fiat MultiJet, Bosch EDC16C39 CF5, Ford/Mazda, Toyota.

Reads only local, gitignored corpora under ``data/`` and emits a
:class:`NormalizedBatch` using the shared ``tools/ingestors/common.py``
contract.  All upstream files are opened read-only; nothing is downloaded,
nothing is written to ``data/``, and every row carries source/license/
confidence metadata with ``vehicle_verified=0``.

Safety: for ``data/stellantis/fiat_tr/suzuki-passthru-pro`` only the five
read-only inventory headers are listed and opened.  Active-test and utility
headers are deliberately never referenced/opened here.  Clear-DTC KWP2000
commands are ingested only as inert reference strings (never executed).
"""

from __future__ import annotations

import ast
import csv
import io
import json
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

try:  # package import (e.g. ``tools.ingestors.suzuki_fiat_ford_toyota``)
    from .common import (
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        clean_text,
        json_compact,
        rel_source,
        resolve_data_root,
        selftest_cli,
    )
except (ImportError, ValueError):  # direct script execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        clean_text,
        json_compact,
        rel_source,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "suzuki_fiat_ford_toyota"
REPO_ROOT = Path(__file__).resolve().parents[2]

CONF = "imported_unverified"

LIC_SUZUKI = "proprietary_local_only"
LIC_MIT = "MIT"
LIC_UNSPEC = "unspecified"
LIC_GPL3 = "GPL-3.0"
LIC_GPL2PLUS = "GPL-2.0-or-later"
LIC_APACHE2 = "Apache-2.0"
LIC_CCBY4 = "CC-BY-4.0"
LIC_CCBYSA4 = "CC-BY-SA-4.0"


# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------
def _f(data_root: Path, rel: str) -> Path:
    """Path for a ``data/...`` repo-relative key under *data_root*."""
    if rel.startswith("data/"):
        return data_root / rel[5:]
    return data_root / rel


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


def _clean(value: Any) -> str | None:
    if value is None:
        return None
    if isinstance(value, (dict, list, tuple)):
        return json_compact(value)
    s = str(value).strip()
    return s if s else None


def _canon_hex(value: Any) -> str:
    s = re.sub(r"\s+", " ", str(value or "").strip()).upper()
    if s.startswith("0X"):
        s = s[2:]
    return s.replace(" ", "").replace("_", "")


def _dtc_category(code: str) -> str:
    c = (code or "").strip().upper()[:1]
    return {
        "P": "powertrain",
        "B": "body",
        "C": "chassis",
        "U": "network",
    }.get(c, "oem_kwp")


def _register(batch: NormalizedBatch, rel: str, *, kind: str, title: str,
              license: str, records: int = 0, notes: str | None = None,
              url: str | None = None, tier: str | None = None) -> None:
    batch.add_source(
        rel,
        kind=kind,
        title=title,
        license=license,
        confidence=CONF,
        tier=tier,
        url=url,
        notes=notes,
        records=records,
    )


def _add(batch: NormalizedBatch, table: str, row: dict, *, source: str,
         license: str, tier: str | None = None) -> None:
    batch.add_row(
        table,
        row,
        source=source,
        license=license,
        confidence=CONF,
        tier=tier,
    )


def _strip_md(value: str) -> str:
    s = str(value or "")
    s = re.sub(r"[`*_]", "", s)
    s = s.strip().strip('"').strip("'")
    return s.strip()


# ---------------------------------------------------------------------------
# C/C++ generated-header parser (safe, read-only)
# ---------------------------------------------------------------------------
_C_SIMPLE_ESCAPES = {
    "n": "\n", "r": "\r", "t": "\t", "a": "\a", "b": "\b",
    "f": "\f", "v": "\v", "\\": "\\", '"': '"', "'": "'", "?": "?",
    "0": "\0",
}


def _parse_c_string(text: str, i: int) -> tuple[str, int]:
    """Parse a C string literal starting at *text[i]* == '"'."""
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
            elif esc in "eE":
                out.append("\x1b")
                i += 1
            else:
                out.append(esc)
                i += 1
        else:
            out.append(ch)
            i += 1
    return "".join(out), i


def _iter_c_records(text: str, marker: str):
    """Yield top-level ``{...}`` records of the array introduced by *marker*."""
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
    """Split a top-level C initializer on commas at brace depth 0."""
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


def _count_braced_records(text: str, marker: str) -> int:
    pos = text.find(marker)
    if pos < 0:
        return 0
    pos = text.find("{", pos + len(marker))
    if pos < 0:
        return 0
    end = text.find("\n};", pos)
    if end < 0:
        end = len(text)
    return sum(1 for line in text[pos:end].splitlines()
               if line.lstrip().startswith("{"))


# ---------------------------------------------------------------------------
# A) Suzuki / Fiat MultiJet read-only inventory headers
# ---------------------------------------------------------------------------
_SUZUKI_BASE = "stellantis/fiat_tr/suzuki-passthru-pro"
_SUZUKI_READONLY_FILES = (
    "suzuki_dtc.generated.h",
    "suzuki_live.generated.h",
    "suzuki_models.generated.h",
    "suzuki_identity.generated.h",
    "suzuki_computed.generated.h",
)
_SUZUKI_ENGINE_RE = re.compile(r"(?<![A-Za-z0-9])(D13A|Z13DT|D19AA|D20AA)(?![A-Za-z0-9])")
_SUZUKI_FIAT_BASEIDS = [41, 104, 106]
_SUZUKI_BASEID_FAMILY = {106: "D13A", 110: "Z13DT", 98: "D19AA/D20AA"}


def _parse_conversions(raw: str) -> list[list[float]]:
    if not isinstance(raw, str) or "{" not in raw:
        return []
    out: list[list[float]] = []
    for group in re.findall(r"\{([^{}]+)\}", raw):
        parts = [p.strip() for p in group.split(",") if p.strip()]
        if len(parts) < 4:
            continue
        try:
            vals = [float(p) for p in parts[:4]]
        except ValueError:
            continue
        out.append(vals)
    return out


def _formula_from_conversions(conversions: list[list[float]], data_type: str) -> str:
    if not conversions:
        return "raw"
    if data_type.lower() == "enum" or len(conversions) > 1:
        return f"enum/lookup ({len(conversions)} conversions)"
    _mn, _mx, mul, add = conversions[0]
    if mul == 1 and add == 0:
        return "raw"
    return f"raw * {mul:g} + {add:g}"


def _detect_suzuki_engines(text: str) -> list[str]:
    found = {m.group(1) for m in _SUZUKI_ENGINE_RE.finditer(text or "")}
    order = [e for e in ("D13A", "Z13DT", "D19AA", "D20AA") if e in found]
    return order


def _model_detail_labels(detail: dict) -> tuple[list[str], list[str], list[str]]:
    en: list[str] = []
    tr: list[str] = []
    attrs: list[str] = []
    if not isinstance(detail, dict):
        return en, tr, attrs
    for a in detail.get("attributes") or []:
        if isinstance(a, dict):
            sn = a.get("short_name") or a.get("name")
            if sn and str(sn) not in attrs:
                attrs.append(str(sn))
    for loc in detail.get("localized") or []:
        if not isinstance(loc, dict):
            continue
        ml = loc.get("modelLabel")
        if isinstance(ml, dict):
            if ml.get("en") and str(ml["en"]) not in en:
                en.append(str(ml["en"]))
            if ml.get("tr") and str(ml["tr"]) not in tr:
                tr.append(str(ml["tr"]))
    return en, tr, attrs


def _load_suzuki(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / _SUZUKI_BASE
    stats: dict[str, Any] = {
        "files_read": [],
        "fiat_models": 0,
        "fiat_identities": 0,
        "fiat_identity_distinct_variants": 0,
    }
    if not base.exists():
        batch.stats["suzuki"] = stats
        return

    tier = "suzuki_local"

    # --- DTC header ------------------------------------------------------
    dtc_name = "suzuki_dtc.generated.h"
    dtc_path = base / dtc_name
    if dtc_path.exists():
        rel = f"data/{_SUZUKI_BASE}/{dtc_name}"
        stats["files_read"].append(dtc_name)
        text = _read_text(dtc_path)
        defs: list[tuple[int, str, str, str]] = []
        for rec in _iter_c_records(text, "kDbDtcDefinitions[]"):
            fields = [_c_value(x) for x in _split_c_fields(rec)]
            if len(fields) < 4:
                continue
            try:
                def_id = int(fields[0])
            except Exception:
                def_id = 0
            defs.append((def_id, str(fields[1] or ""), str(fields[2] or ""), str(fields[3] or "")))

        agg: dict[str, dict[str, Any]] = {}
        order: list[str] = []
        for def_id, code, tr, en in defs:
            code = code.strip()
            if not code:
                continue
            entry = agg.get(code)
            if entry is None:
                entry = {"ids": [], "tr": [], "en": []}
                agg[code] = entry
                order.append(code)
            entry["ids"].append(def_id)
            tr = tr.strip()
            en = en.strip()
            if tr and tr not in entry["tr"]:
                entry["tr"].append(tr)
            if en and en not in entry["en"]:
                entry["en"].append(en)

        dtc_rows = 0
        trans_rows = 0
        for code in order:
            entry = agg[code]
            en = entry["en"][0] if entry["en"] else ""
            tr = entry["tr"][0] if entry["tr"] else ""
            extra: dict[str, Any] = {
                "format": "suzuki_dtc_generated_header",
                "header": dtc_name,
                "definition_ids": entry["ids"],
                "definition_count": len(entry["ids"]),
                "tr_present": bool(tr),
                "en_present": bool(en),
            }
            if len(entry["en"]) > 1:
                extra["en_variants"] = entry["en"]
            if len(entry["tr"]) > 1:
                extra["tr_variants"] = entry["tr"]
            _add(batch, "dtcs", {
                "code": code,
                "brand": "suzuki",
                "scope": "suzuki",
                "title": en or tr or code,
                "title_tr": tr or None,
                "description": en or tr or None,
                "description_tr": tr or None,
                "category": _dtc_category(code),
                "extra": extra,
            }, source=rel, license=LIC_SUZUKI, tier=tier)
            dtc_rows += 1
            if tr:
                _add(batch, "translations", {
                    "locale": "tr",
                    "context": "dtc",
                    "key": code,
                    "value": tr,
                    "scope": "suzuki",
                    "extra": {
                        "format": "suzuki_dtc_tr_translation",
                        "header": dtc_name,
                        "definition_ids": entry["ids"],
                    },
                }, source=rel, license=LIC_SUZUKI, tier=tier)
                trans_rows += 1

        links_count = _count_braced_records(text, "kDbDtcLinks[]")
        stats.update({
            "dtc_definitions": len(defs),
            "dtc_distinct_codes": dtc_rows,
            "dtc_translations_tr": trans_rows,
            "dtc_links": links_count,
            "dtc_codes_with_tr": sum(1 for e in agg.values() if e["tr"]),
        })
        _register(
            batch, rel, kind="suzuki_generated_header",
            title=f"Suzuki read-only DTC header ({dtc_rows} distinct codes, {trans_rows} TR)",
            license=LIC_SUZUKI, records=dtc_rows + trans_rows, tier=tier,
            notes="Proprietary local-only personal indexing of the read-only DTC header; DbDtcLink count summarized in stats.",
        )

    # --- Live specs ------------------------------------------------------
    live_name = "suzuki_live.generated.h"
    live_path = base / live_name
    if live_path.exists():
        rel = f"data/{_SUZUKI_BASE}/{live_name}"
        stats["files_read"].append(live_name)
        text = _read_text(live_path)
        live_rows = 0
        for rec in _iter_c_records(text, "kDbLiveSpecs[]"):
            fields = [_c_value(x) for x in _split_c_fields(rec)]
            if len(fields) < 11:
                continue
            try:
                spec_id = int(fields[0])
                lid = int(fields[1])
                offset = int(fields[2])
                width = int(fields[3])
                mask = int(fields[4]) if isinstance(fields[4], int) else int(str(fields[4]), 0)
            except Exception:
                continue
            label = str(fields[5] or "").strip()
            unit = str(fields[6] or "").strip()
            conv_count = fields[7]
            conversions = _parse_conversions(str(fields[8] or ""))
            data_type = str(fields[9] or "").strip()
            outputs = str(fields[10] or "").strip()
            formula = _formula_from_conversions(conversions, data_type)
            ident = f"{lid:02X}:{spec_id}"
            extra = {
                "format": "suzuki_live_generated_header",
                "header": live_name,
                "spec_id": spec_id,
                "lid": lid,
                "lid_hex": f"{lid:02X}",
                "request": f"21{lid:02X}",
                "offset": offset,
                "width": width,
                "mask": mask,
                "conversion_count": conv_count,
                "conversions": conversions,
                "data_type": data_type,
                "outputs": outputs,
            }
            min_value = conversions[0][0] if conversions else None
            max_value = conversions[0][1] if conversions else None
            _add(batch, "dids_pids", {
                "kind": "suzuki_live_spec",
                "identifier": ident,
                "name": label or f"Live spec {spec_id}",
                "description": f"Suzuki live spec id={spec_id} LID=0x{lid:02X} offset={offset} width={width} mask={mask}",
                "brand": "suzuki",
                "scope": "suzuki",
                "header": f"{lid:02X}",
                "unit": unit or None,
                "formula": formula,
                "min_value": min_value,
                "max_value": max_value,
                "aliases": [label] if label else [],
                "extra": extra,
            }, source=rel, license=LIC_SUZUKI, tier=tier)
            live_rows += 1

        stats.update({
            "live_specs": live_rows,
            "live_links": _count_braced_records(text, "kDbLiveLinks[]"),
            "live_support_rules": _count_braced_records(text, "kDbSupportRules[]"),
        })
        _register(
            batch, rel, kind="suzuki_generated_header",
            title=f"Suzuki read-only live-spec header ({live_rows} specs)",
            license=LIC_SUZUKI, records=live_rows, tier=tier,
            notes="DbLiveLink and kDbSupportRules summarized in stats only.",
        )

    # --- Models ----------------------------------------------------------
    models_name = "suzuki_models.generated.h"
    models_path = base / models_name
    if models_path.exists():
        rel = f"data/{_SUZUKI_BASE}/{models_name}"
        stats["files_read"].append(models_name)
        text = _read_text(models_path)
        model_rows = 0
        fiat_models = 0
        fiat_base_rows: dict[str, int] = {}
        for rec in _iter_c_records(text, "kDbModels[]"):
            fields = [_c_value(x) for x in _split_c_fields(rec)]
            if len(fields) < 5:
                continue
            try:
                model_id = int(fields[0])
                base_id = int(fields[1])
            except Exception:
                continue
            cid = str(fields[2] or "").strip()
            part_number = str(fields[3] or "").strip()
            detail_raw = str(fields[4] or "")
            try:
                detail = json.loads(detail_raw) if detail_raw.strip() else {}
            except Exception:
                detail = {"raw": detail_raw}
            en_labels, tr_labels, attrs = _model_detail_labels(detail)
            detail_text = " ".join([detail_raw, *en_labels, *tr_labels, *attrs])
            engines = _detect_suzuki_engines(detail_text)
            fiat = bool(engines)
            if fiat:
                fiat_models += 1
            if base_id in _SUZUKI_FIAT_BASEIDS:
                fiat_base_rows[str(base_id)] = fiat_base_rows.get(str(base_id), 0) + 1
            name = (en_labels[0] if en_labels else (tr_labels[0] if tr_labels else
                    (cid or part_number or f"Model {model_id}")))
            engine_str = "/".join(engines) if engines else None
            aliases: list[str] = []
            if fiat:
                aliases = ["fiat", "multijet", "d13a"]
                for e in engines:
                    el = e.lower()
                    if el not in aliases:
                        aliases.append(el)
                if "z13dt" in [e.lower() for e in engines] and "z13dt" not in aliases:
                    aliases.append("z13dt")
            manufacturer = None
            if isinstance(detail, dict):
                m = detail.get("manufacturer")
                if m:
                    manufacturer = str(m)
            extra = {
                "format": "suzuki_models_generated_header",
                "header": models_name,
                "model_id": model_id,
                "baseId": base_id,
                "cid": cid,
                "partNumber": part_number,
                "manufacturer": manufacturer,
                "attributes": attrs,
                "localized_labels_en": en_labels,
                "localized_labels_tr": tr_labels,
                "fiat_baseids_noted": _SUZUKI_FIAT_BASEIDS,
                "in_fiat_baseid_group": base_id in _SUZUKI_FIAT_BASEIDS,
                "fiat_multijet": fiat,
                "engines": engines,
                "detail": detail,
            }
            ident = f"{base_id}:{model_id}:{cid or part_number or 'model'}"
            _add(batch, "ecus", {
                "kind": "suzuki_model",
                "identifier": ident,
                "name": name,
                "brand": "suzuki",
                "scope": "suzuki",
                "platform": manufacturer,
                "part_number": part_number or None,
                "engine": engine_str,
                "vehicle": en_labels[0] if en_labels else None,
                "aliases": aliases,
                "extra": extra,
            }, source=rel, license=LIC_SUZUKI, tier=tier)
            model_rows += 1

        stats.update({
            "models": model_rows,
            "fiat_models": fiat_models,
            "fiat_baseid_model_counts": fiat_base_rows,
        })
        _register(
            batch, rel, kind="suzuki_generated_header",
            title=f"Suzuki/Fiat MultiJet read-only models header ({model_rows} records, {fiat_models} Fiat-tagged)",
            license=LIC_SUZUKI, records=model_rows, tier=tier,
        )

    # --- Identity --------------------------------------------------------
    ident_name = "suzuki_identity.generated.h"
    ident_path = base / ident_name
    if ident_path.exists():
        rel = f"data/{_SUZUKI_BASE}/{ident_name}"
        stats["files_read"].append(ident_name)
        text = _read_text(ident_path)
        id_rows = 0
        fiat_rows = 0
        fiat_variants: set[tuple[int, int]] = set()
        seen_idents: set[str] = set()
        for idx, rec in enumerate(_iter_c_records(text, "kDbIdentities[]")):
            fields = [_c_value(x) for x in _split_c_fields(rec)]
            if len(fields) < 7:
                continue
            try:
                base_id = int(fields[0])
                variant_id = int(fields[1])
            except Exception:
                continue
            cid = str(fields[2] or "").strip()
            name = str(fields[3] or "").strip()
            model = str(fields[4] or "").strip()
            attributes = str(fields[5] or "").strip()
            part_number = str(fields[6] or "").strip()
            joined = " ".join([name, model, attributes, part_number])
            engines = _detect_suzuki_engines(joined)
            fiat = bool(engines)
            if fiat:
                fiat_rows += 1
                fiat_variants.add((base_id, variant_id))
            aliases: list[str] = []
            if fiat:
                aliases = ["fiat", "multijet"]
                for e in engines:
                    el = e.lower()
                    if el not in aliases:
                        aliases.append(el)
                if "d13a" not in aliases and (base_id == 106 or "D13A" in engines):
                    aliases.append("d13a")
            base_ident = f"{base_id}:{variant_id}"
            ident = base_ident
            if ident in seen_idents:
                candidate = f"{base_ident}:{model}" if model else f"{base_ident}:{cid}" if cid else f"{base_ident}:{idx}"
                k = 2
                while candidate in seen_idents:
                    candidate = f"{base_ident}:{idx}:{k}"
                    k += 1
                ident = candidate
            seen_idents.add(ident)
            extra = {
                "format": "suzuki_identity_generated_header",
                "header": ident_name,
                "baseId": base_id,
                "variantId": variant_id,
                "cid": cid,
                "model": model,
                "attributes": attributes,
                "partNumber": part_number,
                "fiat_multijet": fiat,
                "engines": engines,
                "baseid_engine_family": _SUZUKI_BASEID_FAMILY.get(base_id),
            }
            _add(batch, "ecus", {
                "kind": "suzuki_identity",
                "identifier": ident,
                "name": name or f"ECU identity {base_ident}",
                "brand": "suzuki",
                "scope": "suzuki",
                "platform": "suzuki_kwp",
                "part_number": part_number or None,
                "engine": "/".join(engines) if engines else None,
                "vehicle": model or None,
                "aliases": aliases,
                "extra": extra,
            }, source=rel, license=LIC_SUZUKI, tier=tier)
            id_rows += 1

        stats.update({
            "identities": id_rows,
            "fiat_identities": fiat_rows,
            "fiat_identity_distinct_variants": len(fiat_variants),
        })
        _register(
            batch, rel, kind="suzuki_generated_header",
            title=f"Suzuki/Fiat MultiJet read-only identity header ({id_rows} identities, {fiat_rows} Fiat-tagged)",
            license=LIC_SUZUKI, records=id_rows, tier=tier,
        )

    # --- Computed specs --------------------------------------------------
    comp_name = "suzuki_computed.generated.h"
    comp_path = base / comp_name
    if comp_path.exists():
        rel = f"data/{_SUZUKI_BASE}/{comp_name}"
        stats["files_read"].append(comp_name)
        text = _read_text(comp_path)
        comp_rows = 0
        for rec in _iter_c_records(text, "kDbComputedSpecs[]"):
            fields = [_c_value(x) for x in _split_c_fields(rec)]
            if len(fields) < 5:
                continue
            try:
                spec_id = int(fields[0])
            except Exception:
                continue
            expression = str(fields[1] or "").strip()
            label = str(fields[2] or "").strip()
            unit = str(fields[3] or "").strip()
            service = str(fields[4] or "").strip()
            _add(batch, "dids_pids", {
                "kind": "suzuki_computed_spec",
                "identifier": f"{spec_id:04X}",
                "name": label or f"Computed spec {spec_id}",
                "description": f"Service={service}" if service else "Computed RPN live/freeze-frame spec",
                "brand": "suzuki",
                "scope": "suzuki",
                "formula": expression,
                "unit": unit or None,
                "aliases": [f"$DID{spec_id:04X}", str(spec_id)],
                "extra": {
                    "format": "suzuki_computed_generated_header",
                    "header": comp_name,
                    "spec_id": spec_id,
                    "serviceName": service,
                },
            }, source=rel, license=LIC_SUZUKI, tier=tier)
            comp_rows += 1
        stats.update({
            "computed_specs": comp_rows,
            "computed_fields": _count_braced_records(text, "kDbComputedFields[]"),
            "computed_links": _count_braced_records(text, "kDbComputedLinks[]"),
        })
        _register(
            batch, rel, kind="suzuki_generated_header",
            title=f"Suzuki read-only computed-spec header ({comp_rows} specs)",
            license=LIC_SUZUKI, records=comp_rows, tier=tier,
            notes="kDbComputedFields / kDbComputedLinks summarized in stats only.",
        )

    batch.stats["suzuki"] = stats


# ---------------------------------------------------------------------------
# B) Bosch EDC16C39 CF5 KWP2000 (MIT)
# ---------------------------------------------------------------------------
_EDC_BASE = "stellantis/fiat_tr/wp18_deep_hunt/bosch-edc16c39-cf5-kwp2000"


def _parse_edc_dtc_commands(text: str) -> dict[str, dict[str, Any]]:
    commands: dict[str, dict[str, Any]] = {}
    in_matrix = False
    for line in text.splitlines():
        if "Live-Verified Command Matrix" in line:
            in_matrix = True
            continue
        if not in_matrix:
            continue
        if line.startswith("## "):
            break
        s = line.strip()
        if not s.startswith("|"):
            continue
        cells = [c.strip() for c in s.strip("|").split("|")]
        if len(cells) < 4:
            continue
        first = cells[0]
        if not first or "Raw Command" in first or set(first.replace(" ", "")) <= {"-", ":"}:
            continue
        cmd_str = re.sub(r"[^0-9A-Fa-f]", "", first).upper()
        if not re.fullmatch(r"[0-9A-F]{6,8}", cmd_str):
            continue
        timing, response, meaning = cells[1], cells[2], cells[3]
        nrcs = re.findall(r"NRC\s*`?0x([0-9A-Fa-f]{2})", response + " " + meaning)
        entry = commands.setdefault(cmd_str, {
            "command": cmd_str,
            "rows": [],
            "timings": [],
            "responses": [],
            "meanings": [],
            "nrcs": [],
        })
        row = {
            "raw_command": _strip_md(first),
            "timing": _strip_md(timing),
            "raw_ecu_response": _strip_md(response),
            "result": _strip_md(meaning),
        }
        entry["rows"].append(row)
        for src_key, dst_key in ((timing, "timings"), (response, "responses"), (meaning, "meanings")):
            val = _strip_md(src_key)
            if val and val not in entry[dst_key]:
                entry[dst_key].append(val)
        for n in nrcs:
            nu = n.upper()
            if nu not in entry["nrcs"]:
                entry["nrcs"].append(nu)
    return commands


def _load_edc16(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / _EDC_BASE
    stats: dict[str, Any] = {}
    if not base.exists():
        batch.stats["edc16c39_cf5"] = stats
        return
    tier = "fiat_edc16c39"

    lids_json = base / "data" / "lids.json"
    lids_csv = base / "data" / "lids.csv"
    inv_path = base / "data" / "positive-lids-inventory.csv"
    dtc_doc = base / "docs" / "dtc-commands.md"

    lids_data: dict[str, Any] = {}
    meta: dict[str, Any] = {}
    if lids_json.exists():
        try:
            lids_data = _read_json(lids_json)
            meta = lids_data.get("meta") or {}
        except Exception as exc:
            batch.add_quarantine(f"data/{_EDC_BASE}/data/lids.json", f"json parse failed: {exc}")
    header = str(meta.get("kwp_physical_header") or "8110F1")
    protocol = meta.get("protocol")
    ecu_name = meta.get("ecu") or "Bosch EDC16C39 CF5/EOBD"

    inv_rows: list[dict[str, str]] = []
    if inv_path.exists():
        try:
            inv_rows = [dict(r) for r in csv.DictReader(io.StringIO(_read_text(inv_path)))]
        except Exception as exc:
            batch.add_quarantine(f"data/{_EDC_BASE}/data/positive-lids-inventory.csv", f"csv parse failed: {exc}")
    inv_by_lid: dict[str, dict[str, str]] = {}
    for r in inv_rows:
        lid = str(r.get("lid_hex") or "").strip().upper()
        if lid:
            inv_by_lid[lid] = r

    decoded_by_lid: dict[str, dict[str, Any]] = {}

    # 50 decoded single LIDs from JSON (and CSV validation/source registration)
    if lids_json.exists():
        rel = f"data/{_EDC_BASE}/data/lids.json"
        count = 0
        seen_lids: set[str] = set()
        for entry in lids_data.get("single_lids") or []:
            if not isinstance(entry, dict):
                continue
            command = str(entry.get("command") or "").strip().upper()
            lid = str(entry.get("lid") or "").strip().upper()
            if not lid and command.startswith("21") and len(command) >= 4:
                lid = command[2:]
            if not lid:
                continue
            lid = lid.zfill(2)
            ident = lid
            if ident in seen_lids:
                continue
            seen_lids.add(ident)
            decoded_by_lid[lid] = entry
            inv_match = inv_by_lid.get(lid)
            extra = {
                "format": "kwp2000_lid",
                "ecu": ecu_name,
                "protocol": protocol,
                "kwp_physical_header": header,
                "command": command or f"21{lid}",
                "lid": lid,
                "category": entry.get("category"),
                "bytes": entry.get("bytes"),
                "type": entry.get("type"),
                "endianness": entry.get("endianness"),
                "status": entry.get("status"),
                "composite_block": entry.get("composite_block"),
                "positive_inventory": inv_match,
            }
            _add(batch, "dids_pids", {
                "kind": "kwp2000_lid",
                "identifier": ident,
                "name": entry.get("name") or f"EDC16C39 LID {lid}",
                "description": entry.get("notes") or entry.get("name"),
                "brand": "fiat",
                "scope": "edc16c39_cf5",
                "header": header,
                "ecu": ecu_name,
                "unit": entry.get("unit") or None,
                "formula": entry.get("formula") or None,
                "aliases": ["alfa_romeo", "lancia", "bosch_edc16c39", "kwp2000"],
                "extra": extra,
            }, source=rel, license=LIC_MIT, tier=tier)
            count += 1
        _register(
            batch, rel, kind="kwp2000_lids_json",
            title=f"Bosch EDC16C39 CF5 decoded Mode 0x21 LIDs ({count})",
            license=LIC_MIT, records=count, tier=tier,
            notes="Live-verified Alfa Romeo 159 2.0 JTDm EDC16C39 CF5 K-Line reference.",
        )
        stats["single_lids"] = count

    if lids_csv.exists():
        rel = f"data/{_EDC_BASE}/data/lids.csv"
        csv_count = 0
        try:
            csv_rows = list(csv.DictReader(io.StringIO(_read_text(lids_csv))))
            csv_count = len(csv_rows)
            stats["lids_csv_rows"] = csv_count
        except Exception as exc:
            batch.add_quarantine(rel, f"csv parse failed: {exc}")
        _register(
            batch, rel, kind="kwp2000_lids_csv",
            title=f"Bosch EDC16C39 CF5 decoded LIDs CSV ({csv_count})",
            license=LIC_MIT, records=csv_count, tier=tier,
        )

    # 5 composite blocks
    if lids_json.exists():
        rel = f"data/{_EDC_BASE}/data/lids.json"
        comp_count = 0
        seen_comp: set[str] = set()
        for entry in lids_data.get("composite_blocks") or []:
            if not isinstance(entry, dict):
                continue
            command = str(entry.get("command") or "").strip().upper()
            lid = str(entry.get("lid") or "").strip().upper()
            if not lid and command.startswith("21") and len(command) >= 4:
                lid = command[2:]
            if not lid:
                continue
            ident = lid
            if ident in seen_comp:
                continue
            seen_comp.add(ident)
            fields = entry.get("fields") or []
            desc = entry.get("description") or f"Composite fast-read block {command or lid}"
            field_names = [str(f.get("name")) for f in fields if isinstance(f, dict) and f.get("name")]
            formula = "; ".join(
                f"{f.get('name')}: {f.get('formula')}"
                for f in fields if isinstance(f, dict) and f.get("name")
            ) or None
            _add(batch, "dids_pids", {
                "kind": "kwp2000_composite_block",
                "identifier": ident,
                "name": desc,
                "description": f"Composite block {command or f'21{lid}'} ({entry.get('bytes')} bytes): " + ", ".join(field_names),
                "brand": "fiat",
                "scope": "edc16c39_cf5",
                "header": header,
                "ecu": ecu_name,
                "formula": formula,
                "aliases": ["alfa_romeo", "lancia", "bosch_edc16c39", "kwp2000", "composite"],
                "extra": {
                    "format": "kwp2000_composite_block",
                    "ecu": ecu_name,
                    "protocol": protocol,
                    "kwp_physical_header": header,
                    "command": command or f"21{lid}",
                    "lid": lid,
                    "bytes": entry.get("bytes"),
                    "fields": fields,
                    "field_names": field_names,
                },
            }, source=rel, license=LIC_MIT, tier=tier)
            comp_count += 1
        stats["composite_blocks"] = comp_count

    # 179 positive LID inventory rows (with decoded data merged for matches)
    if inv_path.exists():
        rel = f"data/{_EDC_BASE}/data/positive-lids-inventory.csv"
        inv_count = 0
        seen_inv: set[str] = set()
        for row in inv_rows:
            lid = str(row.get("lid_hex") or "").strip().upper()
            if not lid:
                continue
            lid = lid.zfill(2)
            ident = lid
            if ident in seen_inv:
                continue
            seen_inv.add(ident)
            command = str(row.get("command") or "").strip().upper()
            engine_off = str(row.get("responded_engine_off") or "").strip()
            engine_on = str(row.get("responded_engine_on") or "").strip()
            mapping = str(row.get("mapping_status") or "").strip()
            mapped_name = str(row.get("mapped_name") or "").strip()
            decoded = decoded_by_lid.get(lid)
            extra = {
                "format": "kwp2000_positive_lid_inventory",
                "ecu": ecu_name,
                "protocol": protocol,
                "kwp_physical_header": header,
                "command": command or f"21{lid}",
                "lid_hex": lid,
                "byte_count": row.get("byte_count"),
                "responded_engine_off": engine_off,
                "responded_engine_on": engine_on,
                "positive_engine_off": engine_off.lower() == "yes",
                "positive_engine_on": engine_on.lower() == "yes",
                "mapping_status": mapping,
                "mapped_name": mapped_name or None,
                "decoded": decoded,
            }
            _add(batch, "dids_pids", {
                "kind": "kwp2000_lid",
                "identifier": ident,
                "name": (str(decoded.get("name")) if decoded and decoded.get("name")
                         else (mapped_name or f"Positive Mode 0x21 LID {lid}")),
                "description": (
                    f"Positive inventory LID {lid} ({command or f'21{lid}'}): "
                    f"engine_off={engine_off or '?'}, engine_on={engine_on or '?'}, "
                    f"mapping_status={mapping or '?'}"
                ),
                "brand": "fiat",
                "scope": "edc16c39_cf5",
                "header": header,
                "ecu": ecu_name,
                "unit": (decoded.get("unit") if decoded else None) or None,
                "formula": (decoded.get("formula") if decoded else None) or None,
                "aliases": ["alfa_romeo", "lancia", "bosch_edc16c39", "kwp2000", "positive_inventory"],
                "extra": extra,
            }, source=rel, license=LIC_MIT, tier=tier)
            inv_count += 1
        stats["positive_inventory"] = inv_count
        _register(
            batch, rel, kind="kwp2000_positive_lid_inventory_csv",
            title=f"Bosch EDC16C39 CF5 positive Mode 0x21 LID inventory ({inv_count})",
            license=LIC_MIT, records=inv_count, tier=tier,
        )

    # KWP2000 DTC command matrix (inert reference rows only)
    if dtc_doc.exists():
        rel = f"data/{_EDC_BASE}/docs/dtc-commands.md"
        cmds = _parse_edc_dtc_commands(_read_text(dtc_doc))
        routine_rows = 0
        for cmd, entry in cmds.items():
            is_clear = cmd.startswith("14")
            is_valid_read = cmd == "1800FF00"
            meanings = "; ".join(entry["meanings"])
            responses = "; ".join(entry["responses"])
            nrcs = entry["nrcs"]
            desc_parts = [f"Command {cmd}: {meanings}"]
            if responses:
                desc_parts.append(f"ECU response examples: {responses}")
            if nrcs:
                desc_parts.append("NRC=" + "/".join(nrcs))
            if is_clear:
                desc_parts.append("READ-ONLY REFERENCE ONLY — clear-DTC command is never executed by this ingestor")
            _add(batch, "routines", {
                "kind": "kwp2000_dtc_command",
                "identifier": cmd,
                "name": (
                    f"KWP2000 {cmd} (reference-only; NOT executed)"
                    if is_clear else f"KWP2000 {cmd} (read DTC reference)"
                ),
                "description": " | ".join(desc_parts),
                "ecu": ecu_name,
                "routine_id": cmd,
                "options": entry["rows"],
                "procedure": (
                    "Inert documentation reference for KWP2000 physical session 8110F1 + 1081. "
                    "Never auto-execute, especially Clear-DTC commands; read-only reference strings only."
                ),
                "brand": "fiat",
                "scope": "edc16c39_cf5",
                "extra": {
                    "format": "kwp2000_dtc_command_reference",
                    "command": cmd,
                    "rows": entry["rows"],
                    "timings": entry["timings"],
                    "responses": entry["responses"],
                    "meanings": entry["meanings"],
                    "nrcs": nrcs,
                    "nrc_hex": [f"0x{n}" for n in nrcs],
                    "read_only_reference": True,
                    "executed": False,
                    "is_clear_dtc_command": is_clear,
                    "is_read_all_dtcs": is_valid_read,
                    "safety": "Reference only; clearing DTCs must never be performed by the indexer.",
                },
            }, source=rel, license=LIC_MIT, tier=tier)
            routine_rows += 1
        stats["dtc_commands"] = routine_rows
        stats["eobd_mode01_notes"] = len(lids_data.get("eobd_mode01_notes") or [])
        _register(
            batch, rel, kind="kwp2000_dtc_commands_md",
            title=f"Bosch EDC16C39 CF5 KWP2000 DTC command matrix ({routine_rows} inert commands)",
            license=LIC_MIT, records=routine_rows, tier=tier,
            notes="Read-only reference: 1800FF00 read-all works, 14FF00 clear works on vehicle but is NEVER executed here; ..FFFF/17FF00 return NRC 0x12.",
        )

    if lids_json.exists():
        _register(
            batch, f"data/{_EDC_BASE}/README.md", kind="kwp2000_readme",
            title="Bosch EDC16C39 CF5 KWP2000 reference README",
            license=LIC_MIT, records=0, tier=tier,
            notes="Protocol/live verification documentation; not emitted as rows.",
        )

    batch.stats["edc16c39_cf5"] = stats


# ---------------------------------------------------------------------------
# C) Ford / Mazda
# ---------------------------------------------------------------------------
def _formula_from_fmt(fmt: Any) -> str | None:
    if not isinstance(fmt, dict):
        return None
    mul = fmt.get("mul", 1)
    div = fmt.get("div", 1)
    add = fmt.get("add", 0)
    parts = ["raw"]
    if mul not in (1, None):
        parts.append(f"* {mul}")
    if div not in (1, None):
        parts.append(f"/ {div}")
    if add not in (0, None):
        parts.append(f"+ {add}" if add > 0 else f"- {abs(add)}")
    if mul in (1, None) and div in (1, None) and add in (0, None):
        return "raw"
    return " ".join(parts)


def _ts_field(body: str, key: str) -> str | None:
    m = re.search(rf"{re.escape(key)}\s*:\s*(['\"])(.*?)\1", body, re.S)
    if not m:
        return None
    val = m.group(2)
    if m.group(1) == '"':
        try:
            val = json.loads(m.group(0).split(":", 1)[1].strip())
        except Exception:
            pass
    else:
        val = val.replace("\\'", "'").replace('\\"', '"')
    return val


def _parse_asbuilt_csv_line(line: str) -> list[str]:
    try:
        rows = list(csv.reader([line]))
        if rows:
            return [c.strip() for c in rows[0]]
    except Exception:
        pass
    return [c.strip() for c in line.split(",")]


def _load_wican_profiles(batch: NormalizedBatch, data_root: Path, *,
                         dir_rel: str, brand: str, scope: str,
                         license_str: str, tier: str,
                         forbidden_substrings: tuple[str, ...] = ()) -> int:
    dir_path = _f(data_root, f"data/{dir_rel}")
    total = 0
    if not dir_path.exists():
        return 0
    for path in sorted(dir_path.glob("*.json")):
        rel = _rel(data_root, path)
        if any(bad in rel for bad in forbidden_substrings):
            continue
        try:
            data = _read_json(path)
        except Exception as exc:
            batch.add_quarantine(rel, f"invalid JSON: {exc}")
            continue
        car_model = data.get("car_model")
        init = data.get("init")
        emitted = 0
        seen: set[str] = set()
        for pid_entry in data.get("pids") or []:
            if not isinstance(pid_entry, dict):
                continue
            pid = str(pid_entry.get("pid") or "").strip()
            pid_init = str(pid_entry.get("pid_init") or "").strip()
            params = pid_entry.get("parameters") or {}
            if not isinstance(params, dict):
                continue
            header_match = re.search(r"ATSH([0-9A-Fa-f]+)", pid_init)
            header = header_match.group(1).upper() if header_match else None
            for pname, pformula in params.items():
                ident = f"{pid}:{pname}"
                if ident in seen:
                    ident = f"{ident}:{path.stem}"
                k = 2
                while ident in seen:
                    ident = f"{pid}:{pname}:{path.stem}:{k}"
                    k += 1
                seen.add(ident)
                _add(batch, "dids_pids", {
                    "kind": "wican_pid",
                    "identifier": ident,
                    "name": str(pname),
                    "description": f"{car_model or path.stem} | PID {pid}",
                    "brand": brand,
                    "scope": scope,
                    "header": header,
                    "formula": str(pformula),
                    "aliases": [pid] if pid else [],
                    "extra": {
                        "format": "wican_vehicle_profile",
                        "file": path.name,
                        "car_model": car_model,
                        "init": init,
                        "pid": pid,
                        "pid_init": pid_init,
                        "parameter": str(pname),
                    },
                }, source=rel, license=license_str, tier=tier)
                emitted += 1
                total += 1
        _register(
            batch, rel, kind="wican_profile_json",
            title=f"WiCAN vehicle profile {path.name} ({emitted} params)",
            license=license_str, records=emitted, tier=tier,
        )
    return total


def _load_ford_mazda(batch: NormalizedBatch, data_root: Path) -> None:
    stats: dict[str, Any] = {}
    tier = "ford_mazda"

    # --- LibreTuner Mazda codes.xml -------------------------------------
    codes_rel = "data/ford/libretuner-mazda/ui/resources/codes.xml"
    codes_path = _f(data_root, codes_rel)
    if codes_path.exists():
        try:
            root = ET.fromstring(_read_text(codes_path))
            dtc_count = 0
            seen_codes: set[str] = set()
            for elem in root.iter("code"):
                code = str(elem.attrib.get("code") or "").strip().upper()
                desc = str(elem.text or "").strip()
                if not code:
                    continue
                seen_codes.add(code)
                _add(batch, "dtcs", {
                    "code": code,
                    "brand": "mazda",
                    "scope": "libretuner_mazda",
                    "title": desc or code,
                    "description": desc or None,
                    "category": _dtc_category(code),
                    "aliases": ["ford"],
                    "extra": {
                        "format": "libretuner_mazda_codes_xml",
                        "file": "codes.xml",
                        "xml_code": code,
                        "text_present": bool(desc),
                    },
                }, source=codes_rel, license=LIC_UNSPEC, tier=tier)
                dtc_count += 1
            stats["mazda_codes_xml"] = dtc_count
            stats["mazda_codes_unique"] = len(seen_codes)
            _register(
                batch, codes_rel, kind="libretuner_mazda_codes_xml",
                title=f"LibreTuner Mazda/Ford DTC codes XML ({dtc_count} codes)",
                license=LIC_UNSPEC, records=dtc_count, tier=tier,
                notes="Upstream repo has no LICENSE file; license metadata recorded as unspecified.",
            )
        except Exception as exc:
            batch.add_quarantine(codes_rel, f"XML parse failed: {exc}")

    # --- LibreTuner Mazda definitions (50 ECU JSONs) --------------------
    defs_root = data_root / "ford/libretuner-mazda/ui/resources/definitions"
    defs_count = 0
    if defs_root.exists():
        for path in sorted(defs_root.rglob("*.json")):
            rel = _rel(data_root, path)
            rel_def = path.relative_to(defs_root).as_posix()
            if rel_def.endswith(".json"):
                rel_def = rel_def[:-5]
            try:
                data = _read_json(path)
            except Exception as exc:
                batch.add_quarantine(rel, f"invalid JSON: {exc}")
                continue
            if not isinstance(data, dict):
                continue
            tables = data.get("tables")
            axes = data.get("axes")
            tables_count = len(tables) if isinstance(tables, (dict, list)) else 0
            axes_count = len(axes) if isinstance(axes, (dict, list)) else 0
            ids = data.get("identifiers")
            checksums = data.get("checksums")
            name = data.get("name") or rel_def
            ecu_id = data.get("id") or path.stem
            _add(batch, "ecus", {
                "kind": "mazda_ecu_definition",
                "identifier": rel_def,
                "name": str(name),
                "brand": "mazda",
                "scope": "libretuner_mazda",
                "platform": rel_def.split("/")[0] if "/" in rel_def else "LibreTuner",
                "vehicle": rel_def.split("/")[0] if "/" in rel_def else None,
                "aliases": ["ford", "libretuner", "mazda"],
                "extra": {
                    "format": "libretuner_mazda_definition_json",
                    "file": rel_def,
                    "json_id": ecu_id,
                    "romsize": data.get("romsize"),
                    "baudrate": data.get("baudrate"),
                    "logmode": data.get("logmode"),
                    "vins_count": len(data.get("vins") or []) if isinstance(data.get("vins"), list) else 0,
                    "tables_count": tables_count,
                    "axes_count": axes_count,
                    "pids_count": len(data.get("pids") or []) if isinstance(data.get("pids"), (list, dict)) else 0,
                    "identifiers_count": len(ids) if isinstance(ids, (list, dict)) else 0,
                    "checksums_count": len(checksums) if isinstance(checksums, (list, dict)) else 0,
                    "transfer": data.get("transfer"),
                    "metadata_keys": sorted(str(k) for k in data.keys()),
                    "note": "Only metadata and table/axis counts stored; tuning tables deliberately not dumped.",
                },
            }, source=rel, license=LIC_UNSPEC, tier=tier)
            _register(
                batch, rel, kind="libretuner_mazda_definition_json",
                title=f"LibreTuner Mazda ECU definition {rel_def}",
                license=LIC_UNSPEC, records=1, tier=tier,
            )
            defs_count += 1
    stats["mazda_definitions"] = defs_count

    # --- CyanLabs As-Built DB -------------------------------------------
    blocks_rel = "data/ford/cyanlabs/asbuilt_blocks.json"
    db_rel = "data/ford/cyanlabs/asbuilt_db.json"
    blocks_path = _f(data_root, blocks_rel)
    db_path = _f(data_root, db_rel)
    blocks_data: dict[str, Any] = {}
    db_data: list[dict[str, Any]] = []
    if blocks_path.exists():
        try:
            blocks_data = _read_json(blocks_path)
        except Exception as exc:
            batch.add_quarantine(blocks_rel, f"json parse failed: {exc}")
    if db_path.exists():
        try:
            loaded = _read_json(db_path)
            if isinstance(loaded, list):
                db_data = [x for x in loaded if isinstance(x, dict)]
        except Exception as exc:
            batch.add_quarantine(db_rel, f"json parse failed: {exc}")
    db_by_slug = {str(x.get("slug")): x for x in db_data if x.get("slug")}

    modules = blocks_data.get("modules") if isinstance(blocks_data, dict) else None
    if isinstance(modules, list):
        proxi_rows = 0
        raw_entries = 0
        module_rows = 0
        for module in modules:
            if not isinstance(module, dict):
                continue
            slug = str(module.get("slug") or f"module-{module_rows + 1}")
            blocks = module.get("blocks") or []
            grouped: dict[str, list[str]] = {}
            for block in blocks:
                if not isinstance(block, dict):
                    continue
                addr = str(block.get("address") or "").strip()
                text = str(block.get("text") or "")
                grouped.setdefault(addr, []).append(text)
                raw_entries += 1
            meta = db_by_slug.get(slug) or {}
            title_obj = meta.get("title")
            title = str(title_obj.get("rendered")) if isinstance(title_obj, dict) else None
            excerpt_obj = meta.get("excerpt")
            excerpt = str(excerpt_obj.get("rendered")) if isinstance(excerpt_obj, dict) else None
            mb = meta.get("meta_box") if isinstance(meta.get("meta_box"), dict) else {}
            tab_name = mb.get("asbuilt_tab_name") if isinstance(mb, dict) else None
            url = module.get("url") or meta.get("link")
            for addr, texts in grouped.items():
                if not addr:
                    continue
                ident = addr
                extra = {
                    "format": "cyanlabs_asbuilt_block",
                    "module_slug": slug,
                    "module_title": title,
                    "address": addr,
                    "source_url": url,
                    "raw_entry_count": len(texts),
                    "module_block_count": module.get("block_count"),
                    "upstream_source": blocks_data.get("source") if isinstance(blocks_data, dict) else None,
                }
                _add(batch, "proxi_coding", {
                    "kind": "ford_asbuilt_block",
                    "identifier": ident,
                    "brand": "ford",
                    "platform": slug,
                    "scope": "cyanlabs_asbuilt",
                    "feature": title or slug,
                    "values_json": {
                        "module": slug,
                        "address": addr,
                        "entries": [{"text": t} for t in texts],
                    },
                    "notes": f"{slug} {addr}: {len(texts)} raw blocks; first: {texts[0][:160] if texts else ''}",
                    "aliases": [slug, addr],
                    "extra": extra,
                }, source=blocks_rel, license=LIC_UNSPEC, tier=tier)
                proxi_rows += 1

            # ECU module metadata row (55 modules expected)
            module_meta = None
            if isinstance(meta.get("meta_box"), dict):
                module_meta = {
                    k: v for k, v in meta["meta_box"].items()
                    if k in ("asbuilt_description", "asbuilt_tab_name", "maintainer",
                             "country_code_id", "upload", "header_description2",
                             "override_google_sheets_url")
                }
            _add(batch, "ecus", {
                "kind": "ford_asbuilt_module",
                "identifier": slug,
                "name": tab_name or title or slug,
                "brand": "ford",
                "scope": "cyanlabs_asbuilt",
                "platform": "cyanlabs_asbuilt",
                "vehicle": title,
                "aliases": [slug],
                "extra": {
                    "format": "cyanlabs_asbuilt_module",
                    "slug": slug,
                    "title": title,
                    "excerpt": excerpt,
                    "url": url,
                    "categories": meta.get("asbuiltdb-cat"),
                    "date": meta.get("date"),
                    "modified": meta.get("modified"),
                    "metadata": module_meta,
                    "blocks_address_count": len(grouped),
                    "raw_block_entries": len(blocks),
                    "block_count": module.get("block_count"),
                },
            }, source=db_rel if db_path.exists() else blocks_rel,
                license=LIC_UNSPEC, tier=tier)
            module_rows += 1

        stats.update({
            "cyanlabs_modules": module_rows,
            "cyanlabs_proxi_blocks": proxi_rows,
            "cyanlabs_raw_block_entries": raw_entries,
        })
        if blocks_path.exists():
            _register(
                batch, blocks_rel, kind="cyanlabs_asbuilt_blocks_json",
                title=f"CyanLabs Ford As-Built blocks ({module_rows} modules, {raw_entries} raw entries, {proxi_rows} grouped address blocks)",
                license=LIC_UNSPEC, records=proxi_rows, tier=tier,
                url="https://cyanlabs.net/asbuilt-db/",
                notes="No LICENSE file in local cyanlabs folder; LICENSE metadata recorded as unspecified. All raw text entries preserved inside values_json.",
            )
        if db_path.exists():
            _register(
                batch, db_rel, kind="cyanlabs_asbuilt_db_json",
                title=f"CyanLabs As-Built module metadata ({module_rows} modules)",
                license=LIC_UNSPEC, records=len(db_data), tier=tier,
                url="https://cyanlabs.net/asbuilt-db/",
            )

    # --- asbuilt-explorer CustomCSV (18 CSVs, 1,656 data lines) ---------
    csv_dir = data_root / "ford/asbuilt-explorer/CustomCSV"
    csv_total = 0
    if csv_dir.exists():
        for path in sorted(csv_dir.glob("*.csv")):
            rel = _rel(data_root, path)
            text = _read_text(path)
            lines = text.splitlines()
            if not lines:
                continue
            header_cells = _parse_asbuilt_csv_line(lines[0])
            body_lines = lines[1:]
            emitted = 0
            for offset, line in enumerate(body_lines, start=2):
                cells = _parse_asbuilt_csv_line(line)
                feature = None
                for cell in cells:
                    m = re.search(r"\b\d{3}-\d{2}-\d{2}\b", cell)
                    if m:
                        feature = m.group(0)
                        break
                if not feature:
                    for cell in cells:
                        if cell.strip():
                            feature = cell.strip()[:160]
                            break
                ident = f"{path.name}:L{offset}"
                values = {
                    "file": path.name,
                    "line": offset,
                    "cells": cells,
                    "raw": line,
                }
                _add(batch, "proxi_coding", {
                    "kind": "ford_asbuilt_csv",
                    "identifier": ident,
                    "brand": "ford",
                    "platform": path.stem,
                    "scope": f"asbuilt_explorer:{path.stem}",
                    "feature": feature or f"line {offset}",
                    "values_json": values,
                    "notes": f"FORScan asbuilt-explorer CSV {path.name} line {offset}",
                    "aliases": [path.stem, path.name],
                    "extra": {
                        "format": "ford_asbuilt_explorer_csv",
                        "file": path.name,
                        "line": offset,
                        "header_cells": header_cells,
                        "cells": cells,
                        "cell_count": len(cells),
                    },
                }, source=rel, license=LIC_UNSPEC, tier=tier)
                emitted += 1
                csv_total += 1
            _register(
                batch, rel, kind="ford_asbuilt_explorer_csv",
                title=f"Ford asbuilt-explorer CSV {path.name} ({emitted} rows)",
                license=LIC_UNSPEC, records=emitted, tier=tier,
                notes="Header row skipped; upstream repo has no LICENSE file (unspecified).",
            )
    stats["asbuilt_explorer_csv_rows"] = csv_total

    # --- asbuilt-browser moduleMapping.ts (87 IDs) ----------------------
    mm_rel = "data/ford/asbuilt-browser/src/constants/moduleMapping.ts"
    mm_path = _f(data_root, mm_rel)
    if mm_path.exists():
        text = _read_text(mm_path)
        start = text.find("moduleMapping")
        sub = text[start:] if start >= 0 else text
        seen_keys: set[str] = set()
        mm_count = 0
        for m in re.finditer(r"['\"]([0-9A-Fa-f]{3})['\"]\s*:\s*\{([^}]*)\}", sub, re.S):
            key = m.group(1).upper()
            if key in seen_keys:
                continue
            seen_keys.add(key)
            body = m.group(2)
            long_name = _ts_field(body, "longName") or ""
            short_name = _ts_field(body, "shortName") or ""
            prefix = _ts_field(body, "prefix") or key
            aliases = [a for a in (short_name, prefix) if a]
            _add(batch, "ecus", {
                "kind": "ford_module_id",
                "identifier": key,
                "name": long_name or short_name or key,
                "brand": "ford",
                "scope": "asbuilt_browser",
                "platform": "asbuilt-browser",
                "aliases": aliases,
                "extra": {
                    "format": "ford_asbuilt_browser_module_mapping_ts",
                    "module_id_hex": key,
                    "longName": long_name,
                    "shortName": short_name,
                    "prefix": prefix,
                },
            }, source=mm_rel, license=LIC_MIT, tier=tier)
            mm_count += 1
        stats["module_mapping_ids"] = mm_count
        _register(
            batch, mm_rel, kind="ford_asbuilt_browser_module_mapping_ts",
            title=f"Ford As-Built Browser module mapping ({mm_count} hex module IDs)",
            license=LIC_MIT, records=mm_count, tier=tier,
        )

    # --- APIM/SYNC3 As-Built bitfield dictionary (GPL-3.0) -------------
    apim_rel = "data/ford/apim-asbuilt-decode/src/statics.py"
    apim_path = _f(data_root, apim_rel)
    if apim_path.exists():
        text = _read_text(apim_path)
        try:
            tree = ast.parse(text)
        except SyntaxError as exc:
            tree = None
            batch.add_quarantine(apim_rel, f"python parse failed: {exc}")
        apim_rows = 0
        class_counts: dict[str, int] = {}
        if tree is not None:
            for node in tree.body:
                if not isinstance(node, ast.ClassDef) or node.name not in ("Fields", "Fields_s4"):
                    continue
                generation = "SYNC3" if node.name == "Fields" else "SYNC4"
                for stmt in node.body:
                    if not isinstance(stmt, ast.Assign) or len(stmt.targets) != 1:
                        continue
                    target = stmt.targets[0]
                    if not isinstance(target, ast.Name):
                        continue
                    module = target.id
                    if not re.fullmatch(r"(?:de[0-9A-Fa-f]{2}|unknown)", module):
                        continue
                    try:
                        value = ast.literal_eval(stmt.value)
                    except Exception:
                        continue
                    if not isinstance(value, list):
                        continue
                    for idx, item in enumerate(value):
                        if not isinstance(item, dict):
                            continue
                        fname = str(item.get("name") or f"field_{idx}")
                        byte = item.get("byte")
                        bit = item.get("bit")
                        size = item.get("size")
                        typ = item.get("type")
                        mask_val = None
                        try:
                            if bit is not None and size is not None:
                                mask_val = ((1 << int(size)) - 1) << int(bit)
                        except Exception:
                            mask_val = None
                        values_json = {
                            str(k): v for k, v in item.items()
                            if str(k) not in ("name", "index", "byte", "bit", "size", "items", "type")
                        }
                        extra = {
                            "format": "ford_apim_sync3_bitfield",
                            "class": node.name,
                            "sync_generation": generation,
                            "module": module,
                            "field_index": item.get("index"),
                            "bit": bit,
                            "size": size,
                            "items": item.get("items"),
                            "type": typ,
                            "mask_hex": f"0x{mask_val:X}" if mask_val is not None else None,
                        }
                        ident = f"{node.name}:{module}:{idx}:{fname}"
                        _add(batch, "proxi_coding", {
                            "kind": "ford_apim_asbuilt",
                            "identifier": ident,
                            "brand": "ford",
                            "platform": "APIM/SYNC3",
                            "scope": f"{node.name}.{module}",
                            "byte_index": byte,
                            "bit_mask": mask_val,
                            "feature": fname,
                            "values_json": values_json,
                            "notes": (
                                f"{node.name}.{module} ({generation}) bit={bit} size={size} "
                                f"type={typ} index={item.get('index')}"
                            ),
                            "aliases": [module, generation],
                            "extra": extra,
                        }, source=apim_rel, license=LIC_GPL3, tier=tier)
                        apim_rows += 1
                        class_counts[f"{node.name}.{module}"] = class_counts.get(f"{node.name}.{module}", 0) + 1
        stats["apim_bitfields"] = apim_rows
        stats["apim_bitfield_modules"] = len(class_counts)
        _register(
            batch, apim_rel, kind="ford_apim_asbuilt_decode_statics_py",
            title=f"Ford APIM/SYNC3 As-Built bitfield dictionary ({apim_rows} bitfields)",
            license=LIC_GPL3, records=apim_rows, tier=tier,
            notes="Parsed with ast.literal_eval only; no code execution. Fields_s4 generation labeled in extra.",
        )

    # --- synemu3 example + README ---------------------------------------
    syn_cfg_rel = "data/ford/wp18_deep_hunt/synemu3/config/asbuilt.example.json"
    syn_cfg_path = _f(data_root, syn_cfg_rel)
    if syn_cfg_path.exists():
        try:
            cfg = _read_json(syn_cfg_path)
        except Exception as exc:
            cfg = None
            batch.add_quarantine(syn_cfg_rel, f"json parse failed: {exc}")
        if isinstance(cfg, dict):
            blocks = cfg.get("blocks") or {}
            syn_rows = 0
            if isinstance(blocks, dict):
                for addr, asbuilt in blocks.items():
                    _add(batch, "proxi_coding", {
                        "kind": "ford_synemu3_asbuilt_example",
                        "identifier": str(addr),
                        "brand": "ford",
                        "platform": "SYNC3/synemu3",
                        "scope": "synemu3",
                        "feature": cfg.get("model") or "asbuilt_example",
                        "values_json": {
                            "model": cfg.get("model"),
                            "saved": cfg.get("saved"),
                            "source": cfg.get("source"),
                            "address": str(addr),
                            "asbuilt": asbuilt,
                        },
                        "notes": f"synemu3 example .ab block {addr} for {cfg.get('model') or 'unknown model'}",
                        "aliases": ["synemu3", str(addr)],
                        "extra": {
                            "format": "synemu3_asbuilt_example_json",
                            "model": cfg.get("model"),
                            "saved": cfg.get("saved"),
                            "unit_source": cfg.get("source"),
                        },
                    }, source=syn_cfg_rel, license=LIC_GPL2PLUS, tier=tier)
                    syn_rows += 1
            stats["synemu3_example_blocks"] = syn_rows
            _register(
                batch, syn_cfg_rel, kind="synemu3_asbuilt_example_json",
                title=f"synemu3 SYNC3 As-Built example blocks ({syn_rows})",
                license=LIC_GPL2PLUS, records=syn_rows, tier=tier,
            )
    syn_readme_rel = "data/ford/wp18_deep_hunt/synemu3/README.md"
    syn_readme_path = _f(data_root, syn_readme_rel)
    if syn_readme_path.exists():
        content = _read_text(syn_readme_path)
        _add(batch, "manuals", {
            "kind": "ford_synemu3_reference",
            "identifier": "synemu3_readme",
            "title": "synemu3 — SYNC 3 emulator / As-Built reference",
            "path": syn_readme_rel,
            "chars": len(content),
            "keywords": ["synemu3", "sync3", "asbuilt", "ford", "emulator"],
            "content": content,
            "brand": "ford",
            "scope": "synemu3",
            "extra": {
                "format": "synemu3_reference_readme",
                "license_file": "data/ford/wp18_deep_hunt/synemu3/LICENSE",
                "notice_file": "data/ford/wp18_deep_hunt/synemu3/NOTICE",
            },
        }, source=syn_readme_rel, license=LIC_GPL2PLUS, tier=tier)
        _register(
            batch, syn_readme_rel, kind="synemu3_readme",
            title="synemu3 README reference",
            license=LIC_GPL2PLUS, records=1, tier=tier,
        )

    # --- WiCAN Ford/Mazda profiles (38 params) --------------------------
    stats["wican_ford"] = _load_wican_profiles(
        batch, data_root,
        dir_rel="ford/wp18_deep_hunt/wican-profiles/ford",
        brand="ford", scope="wican_ford", license_str=LIC_GPL3, tier=tier,
    )
    stats["wican_mazda"] = _load_wican_profiles(
        batch, data_root,
        dir_rel="ford/wp18_deep_hunt/wican-profiles/mazda",
        brand="mazda", scope="wican_mazda", license_str=LIC_GPL3, tier=tier,
    )

    # --- FORScan coding index manual ------------------------------------
    idx_rel = "data/ford/wp18_deep_hunt/forscan_spreadsheets_index.md"
    idx_path = _f(data_root, idx_rel)
    if idx_path.exists():
        content = _read_text(idx_path)
        _add(batch, "manuals", {
            "kind": "ford_coding_index",
            "identifier": "ford_forscan_coding_index",
            "title": "Ford FORScan Coding Index",
            "path": idx_rel,
            "chars": len(content),
            "keywords": ["ford", "forscan", "asbuilt", "coding", "spreadsheets"],
            "content": content,
            "brand": "ford",
            "scope": "ford_coding_index",
            "extra": {
                "format": "forscan_spreadsheets_index_md",
                "source": "phnahes FORScan Coding Index public Gist",
            },
        }, source=idx_rel, license=LIC_UNSPEC, tier=tier)
        _register(
            batch, idx_rel, kind="ford_coding_index_md",
            title="Ford FORScan Coding Index markdown",
            license=LIC_UNSPEC, records=1, tier=tier,
        )

    batch.stats["ford_mazda"] = stats


# ---------------------------------------------------------------------------
# D) Toyota
# ---------------------------------------------------------------------------
_TOYOTA_TIER = "toyota"


def _load_toyota(batch: NormalizedBatch, data_root: Path) -> None:
    stats: dict[str, Any] = {}
    tier = _TOYOTA_TIER

    # --- XA50 signals.csv (2,792 rows) ----------------------------------
    xa_rel = "data/toyota/pids/toyota-telemetry-xa50/signals.csv"
    xa_path = _f(data_root, xa_rel)
    if xa_path.exists():
        text = _read_text(xa_path).lstrip("\ufeff")
        reader = csv.DictReader(io.StringIO(text))
        xa_rows = 0
        seen: set[str] = set()
        module_groups: dict[tuple[str, str, str, str], dict[str, Any]] = {}
        for lineno, row in enumerate(reader, start=2):
            ecu = str(row.get("ecu") or "").strip()
            req = str(row.get("request_id") or "").strip()
            resp = str(row.get("response_id") or "").strip()
            address = str(row.get("address") or "").strip()
            read = str(row.get("read") or "").strip()
            bits = str(row.get("bits") or "").strip()
            signal = str(row.get("signal") or "").strip()
            if not signal:
                continue
            ident = f"{ecu}:{req}:{read}:{bits}:{signal}"
            if ident in seen:
                ident = f"{ident}:L{lineno}"
            seen.add(ident)
            formula = _clean(row.get("formula"))
            unit = _clean(row.get("unit"))
            values = _clean(row.get("values"))
            comment = _clean(row.get("comment"))
            verified = _clean(row.get("verified"))
            _add(batch, "dids_pids", {
                "kind": "toyota_xa50_signal",
                "identifier": ident,
                "name": signal,
                "description": comment or values or signal,
                "brand": "toyota",
                "scope": "xa50",
                "header": req or None,
                "ecu": ecu or None,
                "unit": unit,
                "formula": formula,
                "aliases": [signal] if signal else [],
                "extra": {
                    "format": "toyota_telemetry_xa50_signals_csv",
                    "ecu": ecu,
                    "request_id": req,
                    "response_id": resp,
                    "address": address,
                    "read": read,
                    "bits": bits,
                    "values": values,
                    "verified": verified,
                    "comment": comment,
                    "line": lineno,
                },
            }, source=xa_rel, license=LIC_UNSPEC, tier=tier)
            xa_rows += 1
            key = (ecu, req, resp, address)
            group = module_groups.setdefault(key, {"reads": set(), "signals": 0})
            group["reads"].add(read)
            group["signals"] += 1
        stats["xa50_signals"] = xa_rows
        stats["xa50_ecus"] = len({k[0] for k in module_groups})
        stats["xa50_can_modules"] = len(module_groups)
        _register(
            batch, xa_rel, kind="toyota_telemetry_xa50_signals_csv",
            title=f"Toyota RAV4 XA50 telemetry signals ({xa_rows} signals)",
            license=LIC_UNSPEC, records=xa_rows, tier=tier,
            notes="No LICENSE file in toyota-telemetry-xa50 folder; README inspected, license recorded as unspecified.",
        )
        # Optional CAN module request/response messages derived from CSV IDs
        can_rows = 0
        for (ecu, req, resp, address), grp in module_groups.items():
            ident = f"{ecu}:{req}:{resp}:{address or 'direct'}"
            _add(batch, "can_messages", {
                "kind": "toyota_xa50_request",
                "identifier": ident,
                "name": f"{ecu} diagnostic request/response",
                "bus": "CAN",
                "brand": "toyota",
                "vehicle": "Toyota RAV4 Hybrid XA50",
                "scope": "xa50",
                "content": f"request {req} -> response {resp}" + (f" address {address}" if address else ""),
                "fields_json": {
                    "ecu": ecu,
                    "request_id": req,
                    "response_id": resp,
                    "address": address,
                    "reads": sorted(grp["reads"]),
                    "signal_count": grp["signals"],
                },
                "extra": {
                    "format": "toyota_xa50_can_ids_from_signals_csv",
                    "source_file": "signals.csv",
                },
            }, source=xa_rel, license=LIC_UNSPEC, tier=tier)
            can_rows += 1
        stats["xa50_can_messages"] = can_rows

    # --- Prius torque CSVs (405 rows, legacy-compatible keys) -----------
    prius_specs = [
        ("data/toyota/pids/prius-gen1-torque/nhw11.csv", "torque:prius_gen1"),
        ("data/toyota/pids/prius-gen2-torque/nhw20-metric.csv", "torque:prius_gen2"),
        ("data/toyota/pids/prius-gen2-torque/nhw20-us.csv", "torque:prius_gen2"),
    ]
    prius_total = 0
    for rel, scope_prefix in prius_specs:
        path = _f(data_root, rel)
        if not path.exists():
            continue
        text = _read_text(path).lstrip("\ufeff")
        reader = csv.DictReader(io.StringIO(text))
        if not reader.fieldnames:
            continue
        mapping = {}
        for f in reader.fieldnames:
            cleaned = re.sub(r"\s+", "", str(f).strip().strip('"').lower())
            mapping[cleaned] = f

        def _col(row: dict, *names: str):
            for n in names:
                key = n.lower().replace(" ", "")
                f = mapping.get(key) or mapping.get(key.replace("_", ""))
                if f is not None and f in row:
                    return row.get(f)
            return None

        emitted = 0
        name_col = mapping.get("name")
        pid_col = mapping.get("modeandpid") or mapping.get("pid")
        if not name_col or not pid_col:
            continue
        for row in reader:
            name = clean_text(row.get(name_col))
            pid = _canon_hex(row.get(pid_col))
            if not name or not pid or pid in ("-", "NA", "N/A"):
                continue
            short = clean_text(_col(row, "shortname"))
            scope = f"{scope_prefix}:{short or name}"
            _add(batch, "dids_pids", {
                "kind": "torque_pid",
                "identifier": pid,
                "name": name,
                "description": short,
                "brand": "toyota",
                "scope": scope,
                "header": clean_text(_col(row, "header")),
                "unit": clean_text(_col(row, "units")),
                "formula": clean_text(_col(row, "equation")),
                "min_value": clean_text(_col(row, "minvalue")),
                "max_value": clean_text(_col(row, "maxvalue")),
                "aliases": [short] if short else [],
                "extra": {
                    "format": "torque_pid_csv",
                    "file": Path(rel).name,
                    "scale": clean_text(_col(row, "scale")),
                    "start_diagnostic": clean_text(_col(row, "startdiagnostic")),
                    "stop_diagnostic": clean_text(_col(row, "stopdiagnostic")),
                },
            }, source=rel, license=LIC_UNSPEC, tier="torque")
            emitted += 1
            prius_total += 1
        _register(
            batch, rel, kind="torque_pid_csv",
            title=f"Toyota Prius Torque PID CSV {Path(rel).name} ({emitted} rows)",
            license=LIC_UNSPEC, records=emitted, tier=tier,
            notes="Keys/scopes mirror legacy build_unified_sqlite torque loader so duplicates merge without changing existing keys.",
        )
    stats["prius_torque_rows"] = prius_total

    # --- OBD2 logger profiles (40 PIDs) ---------------------------------
    logger_dir = data_root / "toyota/pids/obd2-logger"
    logger_total = 0
    if logger_dir.exists():
        for path in sorted(logger_dir.glob("*.json")):
            rel = _rel(data_root, path)
            try:
                data = _read_json(path)
            except Exception as exc:
                batch.add_quarantine(rel, f"invalid JSON: {exc}")
                continue
            if not isinstance(data, dict):
                continue
            profile_id = str(data.get("profile_id") or path.stem)
            ecus = data.get("ecus") if isinstance(data.get("ecus"), dict) else {}
            pids = data.get("pids") or []
            emitted = 0
            seen: set[str] = set()
            for idx, entry in enumerate(pids, start=1):
                if not isinstance(entry, dict):
                    continue
                entry_id = str(entry.get("id") or f"pid_{idx}")
                mode = str(entry.get("mode") or "").strip().upper()
                pid = str(entry.get("pid") or "").strip().upper()
                ecu_name = entry.get("ecu")
                ecu_meta = ecus.get(ecu_name) if isinstance(ecus, dict) else None
                if not isinstance(ecu_meta, dict):
                    ecu_meta = {}
                ident = f"{profile_id}:{mode}:{pid}:{entry_id}"
                if ident in seen:
                    ident = f"{ident}:{idx}"
                seen.add(ident)
                _add(batch, "dids_pids", {
                    "kind": "toyota_obd2_logger",
                    "identifier": ident,
                    "name": entry.get("display_name") or entry_id,
                    "description": f"{ecu_name or 'ECU'} mode {mode} PID {pid} ({entry.get('category') or 'profile'})",
                    "brand": "toyota",
                    "scope": f"obd2_logger:{profile_id}",
                    "header": ecu_meta.get("request_header"),
                    "ecu": ecu_name,
                    "unit": entry.get("unit"),
                    "formula": entry.get("formula"),
                    "min_value": entry.get("min"),
                    "max_value": entry.get("max"),
                    "aliases": [a for a in (mode + pid, pid, entry_id) if a],
                    "extra": {
                        "format": "toyota_obd2_logger_profile_json",
                        "file": path.name,
                        "profile_id": profile_id,
                        "profile_version": data.get("profile_version"),
                        "display_name": data.get("display_name"),
                        "vehicle_match": data.get("vehicle_match"),
                        "entry_id": entry_id,
                        "ecu": ecu_name,
                        "mode": mode,
                        "pid": pid,
                        "category": entry.get("category"),
                        "response_header": ecu_meta.get("response_header"),
                        "sources": data.get("sources"),
                    },
                }, source=rel, license=LIC_APACHE2, tier=tier)
                emitted += 1
                logger_total += 1
            _register(
                batch, rel, kind="toyota_obd2_logger_json",
                title=f"Toyota OBD2 logger profile {path.name} ({emitted} PIDs)",
                license=LIC_APACHE2, records=emitted, tier=tier,
            )
    stats["obd2_logger_pids"] = logger_total

    # --- parhipov_cars_toyota.json (43 parseable PID/signal rows) -------
    par_rel = "data/toyota/pids/parhipov_cars_toyota.json"
    par_path = _f(data_root, par_rel)
    if par_path.exists():
        try:
            par = _read_json(par_path)
        except Exception as exc:
            par = None
            batch.add_quarantine(par_rel, f"invalid JSON: {exc}")
        par_rows = 0
        if isinstance(par, dict):
            seen: set[str] = set()
            for cmd in par.get("commands") or []:
                if not isinstance(cmd, dict):
                    continue
                hdr = str(cmd.get("hdr") or "").strip()
                svc = str(cmd.get("svc") or "").strip()
                did = str(cmd.get("did") or "").strip()
                rate = cmd.get("rate")
                models = cmd.get("models")
                for sig in cmd.get("signals") or []:
                    if not isinstance(sig, dict):
                        continue
                    sid = str(sig.get("id") or "signal")
                    ident = f"cmd:{hdr}:{svc}{did}:{sid}"
                    if ident in seen:
                        ident = f"{ident}:{par_rows + 1}"
                    seen.add(ident)
                    nm = sig.get("name")
                    if isinstance(nm, dict):
                        name = nm.get("en") or nm.get("ru") or sid
                        name_ru = nm.get("ru")
                    else:
                        name = str(nm or sid)
                        name_ru = None
                    fmt = sig.get("fmt") or {}
                    formula = _formula_from_fmt(fmt)
                    _add(batch, "dids_pids", {
                        "kind": "toyota_parhipov_pid",
                        "identifier": ident,
                        "name": str(name),
                        "description": sig.get("note") or f"Command {hdr} {svc}{did} signal {sid}",
                        "brand": "toyota",
                        "scope": "parhipov_toyota",
                        "header": hdr or None,
                        "unit": sig.get("unit") or None,
                        "formula": formula,
                        "aliases": [a for a in (sid, name_ru) if a],
                        "extra": {
                            "format": "parhipov_cars_toyota_json_command_signal",
                            "hdr": hdr,
                            "svc": svc,
                            "did": did,
                            "rate": rate,
                            "models": models,
                            "signal_id": sid,
                            "fmt": fmt,
                            "dec": sig.get("dec"),
                            "group": sig.get("group"),
                            "role": sig.get("role"),
                            "conf": sig.get("conf"),
                            "src": sig.get("src"),
                            "name_ru": name_ru,
                            "note": sig.get("note"),
                        },
                    }, source=par_rel, license=LIC_UNSPEC, tier=tier)
                    par_rows += 1
            for frame in par.get("frames") or []:
                if not isinstance(frame, dict):
                    continue
                hdr = str(frame.get("id") or "").strip()
                for sig in frame.get("signals") or []:
                    if not isinstance(sig, dict):
                        continue
                    sid = str(sig.get("id") or "signal")
                    ident = f"frame:{hdr}:{sid}"
                    if ident in seen:
                        ident = f"{ident}:{par_rows + 1}"
                    seen.add(ident)
                    nm = sig.get("name")
                    unit = sig.get("unit")
                    if isinstance(nm, dict):
                        name = nm.get("en") or nm.get("ru") or sid
                        name_ru = nm.get("ru")
                    else:
                        name = str(nm or sid)
                        name_ru = None
                    unit_val = (unit.get("en") or unit.get("ru")) if isinstance(unit, dict) else unit
                    fmt = sig.get("fmt") or {}
                    _add(batch, "dids_pids", {
                        "kind": "toyota_parhipov_pid",
                        "identifier": ident,
                        "name": str(name),
                        "description": f"CAN frame {hdr} signal {sid}",
                        "brand": "toyota",
                        "scope": "parhipov_toyota",
                        "header": hdr or None,
                        "formula": _formula_from_fmt(fmt),
                        "unit": unit_val,
                        "aliases": [a for a in (sid, name_ru) if a],
                        "extra": {
                            "format": "parhipov_cars_toyota_json_frame_signal",
                            "frame_id": hdr,
                            "signal_id": sid,
                            "fmt": fmt,
                            "dec": sig.get("dec"),
                            "role": sig.get("role"),
                            "src": frame.get("src"),
                            "name_ru": name_ru,
                        },
                    }, source=par_rel, license=LIC_UNSPEC, tier=tier)
                    par_rows += 1
        stats["parhipov_pid_rows"] = par_rows
        _register(
            batch, par_rel, kind="toyota_parhipov_cars_json",
            title=f"parhipov cars-Toyota JSON PID/frame signals ({par_rows} rows)",
            license=LIC_UNSPEC, records=par_rows, tier=tier,
            notes="No LICENSE file for this single-file local dataset; parsed command and frame signal definitions only.",
        )

    # --- obdruid toyota.toml (80 params) --------------------------------
    obd_rel = "data/toyota/pids/obdruid/toyota.toml"
    obd_path = _f(data_root, obd_rel)
    if obd_path.exists():
        try:
            import tomllib  # Python 3.11+
            toml_data = tomllib.loads(_read_text(obd_path))
        except Exception as exc:
            toml_data = None
            batch.add_quarantine(obd_rel, f"TOML parse failed: {exc}")
        obd_rows = 0
        if isinstance(toml_data, dict):
            seen: set[str] = set()
            for idx, param in enumerate(toml_data.get("params") or [], start=1):
                if not isinstance(param, dict):
                    continue
                key = str(param.get("key") or f"param_{idx}")
                ident = key
                if ident in seen:
                    ident = f"{key}:{idx}"
                seen.add(ident)
                request = param.get("request")
                _add(batch, "dids_pids", {
                    "kind": "toyota_obdruid_pid",
                    "identifier": ident,
                    "name": param.get("label") or key,
                    "description": param.get("note") or param.get("label_pl"),
                    "brand": "toyota",
                    "scope": "obdruid_toyota",
                    "formula": param.get("formula"),
                    "unit": param.get("unit"),
                    "min_value": param.get("min"),
                    "max_value": param.get("max"),
                    "aliases": [a for a in (key, param.get("label_pl")) if a],
                    "extra": {
                        "format": "toyota_obdruid_toml",
                        "request": request,
                        "header": param.get("header"),
                        "interval": param.get("interval"),
                        "decimals": param.get("decimals"),
                        "label_pl": param.get("label_pl"),
                        "map": param.get("map"),
                        "file_license_note": "toyota.toml header declares CC BY-SA 4.0 (OBDb); repo LICENSE GPL-2.0",
                    },
                }, source=obd_rel, license=LIC_CCBYSA4, tier=tier)
                obd_rows += 1
            stats["obdruid_params"] = obd_rows
            _register(
                batch, obd_rel, kind="toyota_obdruid_toml",
                title=f"OBDruid Toyota params TOML ({obd_rows} params)",
                license=LIC_CCBYSA4, records=obd_rows, tier=tier,
                notes="Parametre file declares CC BY-SA 4.0 in its header (derived from OBDb); repo LICENSE is GPL-2.0.",
            )

    # --- Yaris XP90 repair-kb DTC database (93 unique codes, MIT) -------
    yar_rel = "data/toyota/yaris-xp90-repair/repair-kb/engine/DTC_FULL_DATABASE.md"
    yar_path = _f(data_root, yar_rel)
    if yar_path.exists():
        text = _read_text(yar_path)
        lines = text.splitlines()
        headings: dict[str, str] = {}
        sections: dict[str, str] = {}
        current_section = ""
        i = 0
        while i < len(lines):
            line = lines[i]
            if line.startswith("## "):
                current_section = line[3:].strip()
            m = re.match(r"^###\s+([PCBU][0-9A-F]{4})\b", line)
            if m:
                code = m.group(1)
                block: list[str] = []
                j = i + 1
                while j < len(lines):
                    nxt = lines[j]
                    if nxt.startswith("### ") or nxt.startswith("## ") or nxt.strip() == "---":
                        break
                    block.append(nxt)
                    j += 1
                desc = ""
                for k, b in enumerate(block):
                    mb = re.search(r"\*\*Description:\*\*\s*(.*)", b)
                    if mb:
                        desc = mb.group(1).strip()
                        kk = k + 1
                        while kk < len(block) and block[kk].strip() and not block[kk].lstrip().startswith(("**", "- ", "---")):
                            desc += " " + block[kk].strip()
                            kk += 1
                        break
                if not desc:
                    for b in block:
                        if b.strip() and not b.strip().startswith(("**", "-", "---")):
                            desc = b.strip()
                            break
                headings[code] = desc.strip().strip('"') or f"Toyota Yaris XP90 DTC {code}"
                sections[code] = current_section
                i = j
                continue
            i += 1
        all_codes = set(re.findall(r"\b([PCBU][0-9A-F]{4})\b", text)) | set(headings.keys())
        yar_rows = 0
        for code in sorted(all_codes):
            is_heading = code in headings
            desc = headings.get(code)
            if not desc:
                m = re.search(re.escape(code), text)
                ctx = ""
                if m:
                    ls = text.rfind("\n", 0, m.start()) + 1
                    le = text.find("\n", m.end())
                    if le < 0:
                        le = len(text)
                    ctx = _strip_md(text[ls:le])[:400]
                desc = ctx or f"Toyota Yaris XP90 DTC {code}"
            _add(batch, "dtcs", {
                "code": code,
                "brand": "toyota",
                "scope": "yaris_xp90",
                "title": desc,
                "description": desc,
                "category": _dtc_category(code),
                "aliases": [],
                "extra": {
                    "format": "toyota_yaris_xp90_dtc_full_database_md",
                    "file": "repair-kb/engine/DTC_FULL_DATABASE.md",
                    "heading": is_heading,
                    "in_prose": not is_heading,
                    "section": sections.get(code),
                },
            }, source=yar_rel, license=LIC_MIT, tier=tier)
            yar_rows += 1
        stats["yaris_dtcs"] = yar_rows
        _register(
            batch, yar_rel, kind="toyota_yaris_xp90_dtc_markdown",
            title=f"Toyota Yaris XP90 DTC full database markdown ({yar_rows} unique codes)",
            license=LIC_MIT, records=yar_rows, tier=tier,
            notes="MIT LICENSE in data/toyota/yaris-xp90-repair/; includes prose-only code occurrences to preserve 93 unique codes.",
        )

    # --- etnga-obd (CC-BY-4.0 documentation/decoded knowledge) ----------
    etn_base = data_root / "toyota/refs/etnga-obd"
    etn_counts: dict[str, int] = {}
    etn_rows = 0
    if etn_base.exists():
        def _fm_split(text: str) -> tuple[str, str]:
            if text.startswith("---"):
                parts = text.split("---", 2)
                if len(parts) >= 3:
                    return parts[1], parts[2]
            return "", text

        def _fm_get(fm: str, key: str) -> str | None:
            m = re.search(rf"^{re.escape(key)}:\s*(.*)$", fm, re.M)
            if not m:
                return None
            val = m.group(1).strip()
            if val.startswith(("\"", "'")) and len(val) >= 2 and val[-1] == val[0]:
                return val[1:-1]
            if " #" in val:
                val = val.split(" #", 1)[0].strip()
            return val if val else None

        # ecus/*.md: request/response pairs + markdown table DIDs
        ecus_dir = etn_base / "ecus"
        for path in sorted(ecus_dir.glob("*.md")):
            if path.name == "README.md":
                continue
            rel = _rel(data_root, path)
            text = _read_text(path)
            fm, body = _fm_split(text)
            ecu_name = _fm_get(fm, "name") or path.stem
            emitted = 0
            # top-level scalar keys of frontmatter (ignore multi-line lists)
            fm_scalars: dict[str, str] = {}
            for line in fm.splitlines():
                if re.match(r"^[A-Za-z0-9_]+\s*:", line):
                    k, _sep, v = line.partition(":")
                    v = v.strip()
                    if v.startswith(("\"", "'")) and len(v) >= 2 and v[-1] == v[0]:
                        v = v[1:-1]
                    elif " #" in v:
                        v = v.split(" #", 1)[0].strip()
                    fm_scalars[k.strip()] = v.strip()
            for k, req_val in fm_scalars.items():
                if "request_id" not in k or not req_val:
                    continue
                resp_key = k.replace("request_id", "response_id")
                resp_val = fm_scalars.get(resp_key)
                suffix = k.replace("diagnostic_", "").replace("_request_id", "")
                label = ecu_name if not suffix else f"{ecu_name} ({suffix})"
                header_val = req_val
                subtarget = None
                if "gateway" in k:
                    subtarget = fm_scalars.get("diagnostic_subtarget")
                extra = {
                    "format": "etnga_obd_ecu_request_pair",
                    "file": path.name,
                    "request_id": req_val,
                    "response_id": resp_val,
                    "toyota_name": fm_scalars.get("toyota_name") or fm_scalars.get(f"toyota_name_{suffix}"),
                    "em_reference": fm_scalars.get("em_reference") or fm_scalars.get(f"em_reference_{suffix}"),
                    "physical_bus": fm_scalars.get("physical_bus"),
                    "isotp": fm_scalars.get("isotp"),
                    "techstream_parameter_count": fm_scalars.get("techstream_parameter_count"),
                    "confidence": fm_scalars.get("confidence"),
                    "subtarget": subtarget,
                }
                _add(batch, "dids_pids", {
                    "kind": "etnga_obd_request",
                    "identifier": f"{path.stem}:{req_val}",
                    "name": label,
                    "description": f"{label}: request {req_val} -> response {resp_val or '?'}"
                    + (f" (subtarget {subtarget})" if subtarget else ""),
                    "brand": "toyota",
                    "scope": "etnga_obd",
                    "header": header_val,
                    "ecu": ecu_name,
                    "aliases": [a for a in (req_val, resp_val, fm_scalars.get("em_reference")) if a],
                    "extra": extra,
                }, source=rel, license=LIC_CCBY4, tier=tier)
                emitted += 1
            # table rows containing a 4-hex DID in first three cells
            for lineno, line in enumerate(body.splitlines(), start=1):
                s = line.strip()
                if not s.startswith("|") or re.match(r"^\|?[\s:\-|]+\|?$", s):
                    continue
                cells = [c.strip() for c in s.strip("|").split("|")]
                if len(cells) < 2:
                    continue
                found = None
                for ci, cell in enumerate(cells[:3]):
                    m = re.search(r"0x([0-9A-Fa-f]{4})\b", cell)
                    if m:
                        found = (m.group(1).upper(), ci, cell)
                        break
                if not found:
                    continue
                did, ci, _cell = found
                if ci == 0:
                    name = _strip_md(cells[1]) if len(cells) > 1 else f"DID {did}"
                else:
                    name = _strip_md(cells[0])
                row_desc = " | ".join(_strip_md(c) for c in cells if c)
                _add(batch, "dids_pids", {
                    "kind": "etnga_obd_table_did",
                    "identifier": f"{path.stem}:L{lineno}:{did}",
                    "name": name or f"DID {did}",
                    "description": row_desc,
                    "brand": "toyota",
                    "scope": "etnga_obd",
                    "header": did,
                    "formula": _strip_md(cells[4]) if len(cells) > 4 else None,
                    "unit": None,
                    "aliases": [f"0x{did}", did],
                    "extra": {
                        "format": "etnga_obd_table_did_row",
                        "file": path.name,
                        "line": lineno,
                        "did_hex": did,
                        "cells": [_strip_md(c) for c in cells],
                    },
                }, source=rel, license=LIC_CCBY4, tier=tier)
                emitted += 1
            etn_counts[rel] = etn_counts.get(rel, 0) + emitted
            etn_rows += emitted

        # messages/*.md: message metadata + dids_observed + broadcast signals
        def _parse_did_blocks(fm: str) -> list[dict[str, str]]:
            lines = fm.splitlines()
            blocks: list[dict[str, str]] = []
            i = 0
            while i < len(lines):
                m = re.match(r"^(\s*)-\s+did:\s*(.+?)\s*$", lines[i])
                if not m:
                    i += 1
                    continue
                cur: dict[str, str] = {"did": m.group(2).strip().strip('"').strip("'")}
                base_indent = len(m.group(1))
                i += 1
                while i < len(lines):
                    line = lines[i]
                    if re.match(r"^\s*-\s+did:", line):
                        break
                    stripped = line.strip()
                    indent = len(line) - len(line.lstrip())
                    if stripped == "---" or (stripped and indent <= base_indent):
                        break
                    mm = re.match(r"^(\s+)([A-Za-z0-9_]+):\s*(.*)$", line)
                    if mm:
                        key = mm.group(2)
                        key_indent = len(mm.group(1))
                        val = mm.group(3).strip()
                        if val.startswith(("\"", "'")) and len(val) >= 2 and val[-1] == val[0]:
                            val = val[1:-1]
                        if val in ("|", ">", "|-", ">-"):
                            chunk: list[str] = []
                            j = i + 1
                            while j < len(lines):
                                nl = lines[j]
                                if nl.strip() == "" or (len(nl) - len(nl.lstrip()) > key_indent):
                                    chunk.append(nl.strip())
                                    j += 1
                                else:
                                    break
                            cur[key] = " ".join(x for x in chunk if x).strip()
                            i = j - 1
                        else:
                            cur[key] = val
                    i += 1
                blocks.append(cur)
            return blocks

        for path in sorted((etn_base / "messages").glob("*.md")):
            if path.name == "README.md":
                continue
            rel = _rel(data_root, path)
            text = _read_text(path)
            fm, _body = _fm_split(text)
            mid = _fm_get(fm, "id")
            if not mid:
                continue
            kind = _fm_get(fm, "kind") or "message"
            counterpart = _fm_get(fm, "counterpart")
            target_ecu = _fm_get(fm, "target_ecu")
            sender = _fm_get(fm, "sender")
            cycle_ms = _fm_get(fm, "cycle_ms")
            dlc = _fm_get(fm, "dlc")
            emitted = 0
            sids = re.findall(r"^\s*-\s+sid:\s*(0x[0-9A-Fa-f]+)", fm, re.M)
            _add(batch, "dids_pids", {
                "kind": "etnga_obd_message",
                "identifier": f"{mid}:{kind}",
                "name": f"{kind} {mid}",
                "description": (
                    f"{kind} {mid}"
                    + (f" counterpart={counterpart}" if counterpart else "")
                    + (f" target_ecu={target_ecu}" if target_ecu else "")
                    + (f" sender={sender}" if sender else "")
                    + (f" cycle_ms={cycle_ms}" if cycle_ms else "")
                ),
                "brand": "toyota",
                "scope": "etnga_obd",
                "header": mid,
                "aliases": [a for a in (mid, counterpart, sender) if a],
                "extra": {
                    "format": "etnga_obd_message_frontmatter",
                    "file": path.name,
                    "id": mid,
                    "id_type": _fm_get(fm, "id_type"),
                    "kind": kind,
                    "counterpart": counterpart,
                    "target_ecu": target_ecu,
                    "sender": sender,
                    "cycle_ms": cycle_ms,
                    "dlc": dlc,
                    "isotp": _fm_get(fm, "isotp"),
                    "confidence": _fm_get(fm, "confidence"),
                    "service_sids": sids,
                },
            }, source=rel, license=LIC_CCBY4, tier=tier)
            emitted += 1
            for dblk in _parse_did_blocks(fm):
                did_raw = dblk.get("did") or ""
                m = re.search(r"([0-9A-Fa-f]{4})", did_raw)
                if not m:
                    continue
                did = m.group(1).upper()
                ident = f"{mid}:{did}"
                _add(batch, "dids_pids", {
                    "kind": "etnga_obd_did",
                    "identifier": ident,
                    "name": dblk.get("name") or f"DID {did}",
                    "description": dblk.get("notes") or dblk.get("encoding"),
                    "brand": "toyota",
                    "scope": "etnga_obd",
                    "header": mid,
                    "formula": dblk.get("encoding"),
                    "unit": dblk.get("unit"),
                    "aliases": [a for a in (did, did_raw) if a],
                    "extra": {
                        "format": "etnga_obd_did_observed",
                        "file": path.name,
                        "message_id": mid,
                        "did": did,
                        "encoding": dblk.get("encoding"),
                        "length": dblk.get("length"),
                        "observed_value": dblk.get("observed_value"),
                        "confidence": dblk.get("confidence"),
                        "kind": dblk.get("kind"),
                        "notes": dblk.get("notes"),
                    },
                }, source=rel, license=LIC_CCBY4, tier=tier)
                emitted += 1
            etn_counts[rel] = etn_counts.get(rel, 0) + emitted
            etn_rows += emitted

        # broadcast message signal tables in frontmatter
        for path in sorted((etn_base / "messages" / "broadcast").glob("*.md")):
            if path.name == "README.md":
                continue
            rel = _rel(data_root, path)
            text = _read_text(path)
            fm, _body = _fm_split(text)
            mid = _fm_get(fm, "id")
            if not mid:
                continue
            cycle_ms = _fm_get(fm, "cycle_ms")
            dlc = _fm_get(fm, "dlc")
            sender = _fm_get(fm, "sender")
            signals: list[dict[str, str]] = []
            fm_lines = fm.splitlines()
            idx = 0
            while idx < len(fm_lines):
                m = re.match(r"^\s*-\s+name:\s*(.+?)\s*$", fm_lines[idx])
                if not m:
                    idx += 1
                    continue
                sig: dict[str, str] = {"name": m.group(1).strip().strip('"').strip("'")}
                j = idx + 1
                while j < len(fm_lines) and not re.match(r"^\s*-\s+name:", fm_lines[j]):
                    mm = re.match(r"^\s+([A-Za-z0-9_]+):\s*(.*)$", fm_lines[j])
                    if mm:
                        val = mm.group(2).strip()
                        if val.startswith(("\"", "'")) and len(val) >= 2 and val[-1] == val[0]:
                            val = val[1:-1]
                        sig[mm.group(1)] = val
                    j += 1
                signals.append(sig)
                idx = j
            emitted = 0
            for sig in signals:
                sname = sig.get("name") or "signal"
                factor = sig.get("factor")
                offset = sig.get("offset")
                formula = "raw"
                if factor not in (None, "", "1") or offset not in (None, "", "0"):
                    formula = f"raw * {factor or 1} + {offset or 0}"
                _add(batch, "dids_pids", {
                    "kind": "etnga_obd_signal",
                    "identifier": f"{mid}:{sname}",
                    "name": sname,
                    "description": sig.get("notes") or f"CAN broadcast signal {sname} in {mid}",
                    "brand": "toyota",
                    "scope": "etnga_obd",
                    "header": mid,
                    "formula": formula,
                    "unit": sig.get("unit"),
                    "aliases": [mid],
                    "extra": {
                        "format": "etnga_obd_broadcast_signal",
                        "file": path.name,
                        "message_id": mid,
                        "cycle_ms": cycle_ms,
                        "dlc": dlc,
                        "sender": sender,
                        "start_bit": sig.get("start_bit"),
                        "length": sig.get("length"),
                        "byte_order": sig.get("byte_order"),
                        "signed": sig.get("signed"),
                        "factor": factor,
                        "offset": offset,
                        "confidence": sig.get("confidence"),
                        "notes": sig.get("notes"),
                    },
                }, source=rel, license=LIC_CCBY4, tier=tier)
                emitted += 1
            etn_counts[rel] = etn_counts.get(rel, 0) + emitted
            etn_rows += emitted

        for rel, count in sorted(etn_counts.items()):
            _register(
                batch, rel, kind="etnga_obd_markdown",
                title=f"eTNGA OBD reference {Path(rel).name}",
                license=LIC_CCBY4, records=count, tier=tier,
                notes="LICENSE is dual MIT (bin/) / CC-BY-4.0 (docs, ecus, messages); documentation rows carry CC-BY-4.0.",
            )
    stats["etnga_obd_rows"] = etn_rows
    stats["etnga_obd_files"] = len(etn_counts)

    # --- WiCAN Toyota profiles (120 params) -----------------------------
    stats["wican_toyota"] = _load_wican_profiles(
        batch, data_root,
        dir_rel="toyota/wp18_deep_hunt/wican-profiles/toyota",
        brand="toyota", scope="wican_toyota",
        license_str=LIC_GPL3, tier=tier,
    )

    batch.stats["toyota"] = stats


# ---------------------------------------------------------------------------
# Toyota Techstream .ddb BYO hook (no .ddb files bundled or auto-downloaded)
# ---------------------------------------------------------------------------
def ddb_hook_info() -> dict[str, Any]:
    """Describe the on-demand, user-supplied Toyota Techstream ``.ddb`` hook."""
    parser_rel = "data/toyota/ddb2cat/ddb2cat.py"
    parser_abs = REPO_ROOT / parser_rel
    license_abs = REPO_ROOT / "data/toyota/ddb2cat/LICENSE"
    license_text = _read_text(license_abs)[:400] if license_abs.exists() else ""
    return {
        "hook": "ddb_byo_scan",
        "parser_path": parser_rel,
        "parser_exists": parser_abs.exists(),
        "license": LIC_MIT if "MIT License" in license_text or "Permission is hereby granted" in license_text else LIC_UNSPEC,
        "mode": "byo_local_only",
        "auto_download": False,
        "network": False,
        "ddb_files_bundled": False,
        "usage": (
            "User supplies a local Techstream install folder / .ddb files explicitly via "
            "ddb_byo_scan(data_root, ddb_dir=...). The wrapper invokes the local MIT-licensed "
            "data/toyota/ddb2cat/ddb2cat.py parser on demand only; nothing is downloaded or bundled."
        ),
        "notes": (
            "No Toyota .ddb data ships in this corpus. The 130 MB gon7187-techstream JSON tracker "
            "is a reverse-engineering task tracker, not a DTC/PID catalog, and is intentionally not parsed here."
        ),
    }


def ddb_byo_scan(data_root: Path | str | None = None,
                 ddb_dir: Path | str | None = None) -> NormalizedBatch:
    """On-demand BYO hook for user-supplied local Techstream ``.ddb`` files.

    Returns an empty :class:`NormalizedBatch` (0 rows) when no user-supplied
    ``ddb_dir`` contains ``*.ddb`` files.  Never downloads anything and never
    auto-discovers `.ddb` files elsewhere on disk.  When ``ddb_dir`` is given
    explicitly and contains ``*.ddb`` files, the local MIT parser is invoked
    read-only (``models`` listing) and its output is recorded in
    ``batch.stats['ddb_hook']`` for the user to continue interactively.
    """
    del data_root  # parser path is fixed relative to this repo; kept for API symmetry
    batch = NormalizedBatch(f"{MODULE}.ddb_byo")
    info = ddb_hook_info()
    parser_abs = REPO_ROOT / info["parser_path"]
    files: list[Path] = []
    if ddb_dir is not None:
        d = Path(ddb_dir)
        if d.exists():
            files = sorted(p for p in d.rglob("*.ddb") if p.is_file())
    hook_stats: dict[str, Any] = dict(info)
    hook_stats.update({
        "ddb_dir": str(ddb_dir) if ddb_dir is not None else None,
        "ddb_files_found": len(files),
        "rows": 0,
        "invoked": False,
        "parser_stdout_head": None,
        "parser_stderr_head": None,
    })
    if files and parser_abs.exists():
        # Locate a Techstream-style root containing <region>/DB/Toyota.ddb.
        candidate_roots = []
        for p in (Path(ddb_dir), Path(ddb_dir).parent, Path(ddb_dir).parent.parent,
                  Path(ddb_dir).parent.parent.parent):
            if p not in candidate_roots:
                candidate_roots.append(p)
        root = None
        for c in candidate_roots:
            if any(c.glob("*/DB/Toyota.ddb")):
                root = c
                break
        if root is None:
            # Accept a direct region folder containing DB/Toyota.ddb
            for c in candidate_roots:
                if (c / "DB" / "Toyota.ddb").exists():
                    root = c
                    break
        if root is not None:
            try:
                proc = subprocess.run(
                    [sys.executable, str(parser_abs), "models", str(root)],
                    capture_output=True, text=True, timeout=60, check=False,
                )
                hook_stats["invoked"] = True
                hook_stats["parser_command"] = [sys.executable, str(parser_abs), "models", str(root)]
                hook_stats["parser_returncode"] = proc.returncode
                hook_stats["parser_stdout_head"] = proc.stdout[:2000]
                hook_stats["parser_stderr_head"] = proc.stderr[:1000]
            except Exception as exc:
                hook_stats["parser_error"] = str(exc)
        else:
            hook_stats["parser_command_hint"] = (
                f"python3 {info['parser_path']} models <Techstream folder with region/DB/*.ddb>"
            )
    batch.stats["ddb_hook"] = hook_stats
    return batch


# ---------------------------------------------------------------------------
# Public contract
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    """Ingest Suzuki/Fiat, EDC16C39, Ford/Mazda and Toyota local corpora."""
    root = Path(resolve_data_root(data_root))
    batch = NormalizedBatch(MODULE)
    _load_suzuki(batch, root)
    _load_edc16(batch, root)
    _load_ford_mazda(batch, root)
    _load_toyota(batch, root)
    batch.stats["ddb_hook"] = ddb_hook_info()
    return batch


# ---------------------------------------------------------------------------
# Self-test
# ---------------------------------------------------------------------------
def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows

    def count(table: str, pred) -> int:
        return sum(1 for r in rows.get(table, []) if pred(r))

    def extra_of(row: dict) -> dict:
        val = row.get("extra")
        if isinstance(val, dict):
            return val
        try:
            return json.loads(val or "{}")
        except Exception:
            return {}

    # --- Suzuki safety + counts ---
    suz_dtcs = count("dtcs", lambda r: r.get("brand") == "suzuki" and r.get("scope") == "suzuki")
    assert suz_dtcs >= 8236, f"Suzuki dtcs {suz_dtcs} < 8236"
    suz_tr = count("translations",
                   lambda r: r.get("locale") == "tr" and r.get("context") == "dtc" and r.get("scope") == "suzuki")
    assert suz_tr >= 8220, f"Suzuki tr translations {suz_tr} < 8220"
    live = count("dids_pids", lambda r: r.get("kind") == "suzuki_live_spec")
    assert live == 6332, f"Suzuki live specs {live} != 6332"
    models = count("ecus", lambda r: r.get("kind") == "suzuki_model")
    assert models >= 1633, f"Suzuki models {models} < 1633"
    identities = count("ecus", lambda r: r.get("kind") == "suzuki_identity")
    assert identities >= 4053, f"Suzuki identities {identities} < 4053"
    computed = count("dids_pids", lambda r: r.get("kind") == "suzuki_computed_spec")
    assert computed >= 71, f"Suzuki computed specs {computed} < 71"

    # forbidden headers must not be referenced or opened
    forbidden_terms = ("suzuki_active_tests", "suzuki_utilities", "active_tests.generated.h", "utilities.generated.h")
    source_keys = list(batch.sources.keys())
    all_sources = source_keys + [str(r.get("source") or "") for rs in rows.values() for r in rs]
    for term in forbidden_terms:
        assert not any(term in s for s in all_sources), f"forbidden header referenced in emitted sources: {term}"
    files_read = batch.stats.get("suzuki", {}).get("files_read", [])
    expected_files = [
        "suzuki_dtc.generated.h", "suzuki_live.generated.h", "suzuki_models.generated.h",
        "suzuki_identity.generated.h", "suzuki_computed.generated.h",
    ]
    assert files_read == expected_files, f"Suzuki files_read mismatch: {files_read}"
    for term in ("active_tests", "utilities"):
        assert not any(term in f for f in files_read), f"forbidden file opened: {term}"
    suz_sources = [s for s in source_keys if "suzuki-passthru-pro/" in s]
    assert len(suz_sources) == 5, f"Suzuki registered sources {len(suz_sources)} != 5"
    assert all(batch.sources[s]["license"] == LIC_SUZUKI for s in suz_sources)

    # Fiat-tagged D13A/D19AA/D20AA/Z13DT rows > 0
    fiat_rows = 0
    for kind in ("suzuki_model", "suzuki_identity"):
        for r in rows.get("ecus", []):
            if r.get("kind") != kind:
                continue
            ex = extra_of(r)
            if ex.get("fiat_multijet") and any(e in ("D13A", "Z13DT", "D19AA", "D20AA")
                                               for e in (ex.get("engines") or [])):
                fiat_rows += 1
    assert fiat_rows > 0, "no Fiat-tagged Suzuki rows"
    suz_models_fiat = sum(1 for r in rows.get("ecus", [])
                          if r.get("kind") == "suzuki_model" and extra_of(r).get("fiat_multijet"))
    suz_id_fiat = sum(1 for r in rows.get("ecus", [])
                      if r.get("kind") == "suzuki_identity" and extra_of(r).get("fiat_multijet"))
    assert suz_models_fiat > 0 and suz_id_fiat > 0

    # --- EDC16C39 ---
    edc_lids = count("dids_pids", lambda r: r.get("kind") == "kwp2000_lid"
                     and r.get("scope") == "edc16c39_cf5" and r.get("brand") == "fiat"
                     and extra_of(r).get("format") == "kwp2000_lid")
    edc_blocks = count("dids_pids", lambda r: r.get("kind") == "kwp2000_composite_block")
    edc_inv = count("dids_pids", lambda r: r.get("kind") == "kwp2000_lid"
                    and r.get("scope") == "edc16c39_cf5" and r.get("brand") == "fiat"
                    and extra_of(r).get("format") == "kwp2000_positive_lid_inventory")
    edc_lid_total = count("dids_pids", lambda r: r.get("kind") == "kwp2000_lid"
                          and r.get("scope") == "edc16c39_cf5" and r.get("brand") == "fiat")
    edc_cmds = count("routines", lambda r: r.get("kind") == "kwp2000_dtc_command")
    assert edc_lids == 50, f"EDC LIDs {edc_lids} != 50"
    assert edc_blocks == 5, f"EDC composite blocks {edc_blocks} != 5"
    assert edc_inv == 179, f"EDC inventory rows {edc_inv} != 179"
    assert edc_lid_total == 229, f"EDC total kwp2000_lid rows {edc_lid_total} != 229"
    assert edc_cmds >= 7, f"EDC DTC command rows {edc_cmds} < 7"
    assert all(r.get("license") == LIC_MIT for r in rows.get("dids_pids", [])
               if str(r.get("kind") or "").startswith("kwp2000_"))
    # Verify clear command row is inert reference only
    for r in rows.get("routines", []):
        if r.get("kind") == "kwp2000_dtc_command" and r.get("identifier") == "14FF00":
            ex = extra_of(r)
            assert ex.get("read_only_reference") is True and ex.get("executed") is False
            assert ex.get("is_clear_dtc_command") is True

    # --- Ford / Mazda ---
    mazda_dtcs = count("dtcs", lambda r: r.get("brand") == "mazda" and r.get("scope") == "libretuner_mazda")
    assert mazda_dtcs >= 6665, f"LibreTuner Mazda dtcs {mazda_dtcs} < 6665"
    mazda_ecus = count("ecus", lambda r: r.get("kind") == "mazda_ecu_definition")
    assert mazda_ecus >= 50, f"Mazda ECU definitions {mazda_ecus} < 50"
    cyan_blocks = count("proxi_coding", lambda r: r.get("kind") == "ford_asbuilt_block")
    assert cyan_blocks >= 221, f"CyanLabs proxi blocks {cyan_blocks} < 221"
    cyan_modules = count("ecus", lambda r: r.get("kind") == "ford_asbuilt_module")
    assert cyan_modules == 55, f"CyanLabs modules {cyan_modules} != 55"
    csv_rows = count("proxi_coding", lambda r: r.get("kind") == "ford_asbuilt_csv")
    assert csv_rows >= 1656, f"asbuilt-explorer CSV rows {csv_rows} < 1656"
    mm_rows = count("ecus", lambda r: r.get("kind") == "ford_module_id")
    assert mm_rows >= 87, f"moduleMapping IDs {mm_rows} < 87"
    apim_rows = count("proxi_coding", lambda r: r.get("kind") == "ford_apim_asbuilt"
                      and r.get("platform") == "APIM/SYNC3")
    assert apim_rows > 0, "no APIM/SYNC3 as-built rows"
    wican_fm = count("dids_pids", lambda r: r.get("kind") == "wican_pid"
                     and r.get("brand") in ("ford", "mazda"))
    assert wican_fm >= 38, f"WiCAN Ford/Mazda params {wican_fm} < 38"
    assert count("manuals", lambda r: r.get("kind") == "ford_coding_index") >= 1
    assert count("manuals", lambda r: r.get("kind") == "ford_synemu3_reference") >= 1

    # --- Toyota ---
    xa = count("dids_pids", lambda r: r.get("kind") == "toyota_xa50_signal"
               and r.get("brand") == "toyota" and r.get("scope") == "xa50")
    assert xa >= 2792, f"Toyota XA50 signals {xa} < 2792"
    prius = count("dids_pids", lambda r: r.get("kind") == "torque_pid"
                  and r.get("brand") == "toyota"
                  and str(r.get("scope") or "").startswith(("torque:prius_gen1:", "torque:prius_gen2:")))
    assert prius >= 405, f"Prius torque rows {prius} < 405"
    logger = count("dids_pids", lambda r: r.get("kind") == "toyota_obd2_logger")
    assert logger >= 40, f"OBD2 logger PIDs {logger} < 40"
    assert count("dids_pids", lambda r: r.get("kind") == "toyota_obdruid_pid") >= 80
    assert count("dids_pids", lambda r: r.get("kind") == "toyota_parhipov_pid") >= 40
    yaris = count("dtcs", lambda r: r.get("brand") == "toyota" and r.get("scope") == "yaris_xp90")
    assert yaris >= 93, f"Yaris XP90 dtcs {yaris} < 93"
    assert all(r.get("license") == LIC_MIT for r in rows.get("dtcs", [])
               if r.get("brand") == "toyota" and r.get("scope") == "yaris_xp90")
    wican_toy = count("dids_pids", lambda r: r.get("kind") == "wican_pid"
                      and r.get("brand") == "toyota" and r.get("scope") == "wican_toyota")
    assert wican_toy == 120, f"WiCAN Toyota params {wican_toy} != 120"
    etn = count("dids_pids", lambda r: str(r.get("kind") or "").startswith("etnga_obd_"))
    assert etn > 0, "no etnga-obd rows"

    # --- license metadata from local LICENSE/README files ---
    def _src_license(rel: str) -> str:
        assert rel in batch.sources, f"missing registered source {rel}"
        return batch.sources[rel]["license"]

    assert _src_license("data/stellantis/fiat_tr/suzuki-passthru-pro/suzuki_dtc.generated.h") == LIC_SUZUKI
    assert all(batch.sources[s]["license"] == LIC_SUZUKI for s in suz_sources)
    assert _src_license("data/stellantis/fiat_tr/wp18_deep_hunt/bosch-edc16c39-cf5-kwp2000/data/lids.json") == LIC_MIT
    assert _src_license("data/stellantis/fiat_tr/wp18_deep_hunt/bosch-edc16c39-cf5-kwp2000/docs/dtc-commands.md") == LIC_MIT
    assert _src_license("data/ford/libretuner-mazda/ui/resources/codes.xml") == LIC_UNSPEC
    assert _src_license("data/ford/cyanlabs/asbuilt_blocks.json") == LIC_UNSPEC
    assert _src_license("data/ford/apim-asbuilt-decode/src/statics.py") == LIC_GPL3
    assert _src_license("data/ford/asbuilt-browser/src/constants/moduleMapping.ts") == LIC_MIT
    assert _src_license("data/ford/wp18_deep_hunt/synemu3/config/asbuilt.example.json") == LIC_GPL2PLUS
    assert _src_license("data/toyota/yaris-xp90-repair/repair-kb/engine/DTC_FULL_DATABASE.md") == LIC_MIT
    assert _src_license("data/toyota/pids/toyota-telemetry-xa50/signals.csv") == LIC_UNSPEC
    assert _src_license("data/toyota/pids/obd2-logger/lexus-rx450hl-2020.json") == LIC_APACHE2
    assert _src_license("data/toyota/pids/obdruid/toyota.toml") == LIC_CCBYSA4
    assert _src_license("data/toyota/refs/etnga-obd/messages/0x7DA.md") == LIC_CCBY4
    assert all(batch.sources[s]["license"] == LIC_SUZUKI
               for s in batch.sources if "suzuki-passthru-pro" in s)

    # --- BYO .ddb hook safe info/zero rows ---
    info = ddb_hook_info()
    assert info["parser_exists"] is True
    assert info["auto_download"] is False and info["network"] is False
    assert info["mode"] == "byo_local_only"
    assert info["license"] == LIC_MIT
    empty_batch = ddb_byo_scan(data_root, None)
    assert isinstance(empty_batch, NormalizedBatch)
    assert sum(len(v) for v in empty_batch.rows.values()) == 0
    hook_stats = empty_batch.stats.get("ddb_hook", {})
    assert hook_stats.get("ddb_files_found") == 0 and hook_stats.get("rows") == 0
    assert hook_stats.get("auto_download") is False

    # Ensure every emitted source is registered
    unregistered = sorted({str(r.get("source")) for rs in rows.values() for r in rs
                           if r.get("source") and str(r.get("source")) not in batch.sources})
    assert not unregistered, f"unregistered row sources: {unregistered[:5]}"

    print(f"selftest detail: suzuki_dtcs={suz_dtcs} suzuki_tr={suz_tr} live={live} "
          f"models={models} identities={identities} computed={computed} "
          f"fiat_models={suz_models_fiat} fiat_identities={suz_id_fiat} "
          f"edc_lids={edc_lids} edc_blocks={edc_blocks} edc_inv={edc_inv} edc_cmds={edc_cmds} "
          f"mazda_dtcs={mazda_dtcs} cyan_blocks={cyan_blocks} cyan_modules={cyan_modules} "
          f"csv_rows={csv_rows} module_ids={mm_rows} apim_rows={apim_rows} "
          f"xa50={xa} prius={prius} logger={logger} yaris_dtcs={yaris} "
          f"wican_toyota={wican_toy} etnga_rows={etn}")


def _main(argv: list[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    if "--selftest" in args:
        return selftest_cli(ingest, MODULE, _selftest_checks)
    if "--help" in args or "-h" in args:
        print("usage: suzuki_fiat_ford_toyota.py [--selftest]")
        return 0
    batch = ingest()
    print(batch.summary())
    print(batch.stats.get("ddb_hook", {}))
    return 0


if __name__ == "__main__":
    raise SystemExit(_main())
