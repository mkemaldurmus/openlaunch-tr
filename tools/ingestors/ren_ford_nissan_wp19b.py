#!/usr/bin/env python3
"""WP19-B lane 3 — Renault / Dacia / Nissan / Ford deep-hunt ingestors.

Owned module: ``tools/ingestors/ren_ford_nissan_wp19b.py``.

Exposes::

    ingest(data_root=None) -> NormalizedBatch
    --selftest

Covers (offline, stdlib-only, read-only on data/):
  * data/ddt4all/ecu-json (5,674 JSON files, ~3.5 GB) -> proxi_coding
    télécodage/configuration SUMMARY rows (one per ECU JSON + one corpus row).
    The huge 2.6M dataitem pairs are intentionally NOT emitted individually;
    every row is a reference-only offline summary (write_ref_only) and the
    default health/MCP cold-load guard is untouched.
  * data/renault/wp19_deep_hunt/zoeweb/assets (169 CSV files) -> dids_pids
    (Fields CSVs), dtcs, routines/rows, can_messages and ecus.
  * data/renault/wp19_deep_hunt/Renault_Studio -> dtcs, ecus, dids_pids,
    routines.
  * data/ford/wp19_deep_hunt/openRS_ + FocusIPCCtrl -> dids_pids, dtcs,
    can_messages.
  * data/nissan/wp19_deep_hunt/{openconsult,PiConsult,nissan-qashqai-can-info,
    Arduino-Nissan-Consult-Library} -> dtcs, dids_pids, manuals, can_messages.

Every row keeps an existing repo-relative ``source``, a non-empty ``license``,
``confidence="imported_unverified"`` and ``vehicle_verified=0``.  No network,
no writes to data/, no execution of discovered scripts.
"""

from __future__ import annotations

import csv
import io
import json
import re
import sys
import time
from collections import Counter
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (  # type: ignore
        NormalizedBatch,
        ROOT,
        resolve_data_root,
        selftest_cli,
    )
except Exception:  # pragma: no cover - direct script import
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        NormalizedBatch,
        ROOT,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "ren_ford_nissan_wp19b"
CONF = "imported_unverified"

LIC_DDT4ALL = "unspecified"
LIC_ZOEWEB = "GPL-3.0"
LIC_RENAULT_STUDIO = "unlicensed-public-github"
LIC_OPENRS = "MIT"
LIC_FOCUS_IPC = "GPL-3.0"
LIC_OPENCONSULT = "GPL-3.0"
LIC_PICONSULT = "unlicensed-public-github"
LIC_QASHQAI = "unlicensed-public-github"
LIC_ARDUINO = "GPL-2.0"

_HEX_RE = re.compile(r"^[0-9A-Fa-f]+$")
_SLUG_RE = re.compile(r"[^a-z0-9]+")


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


def _rel_data(data_root: Path, path: Path) -> str:
    return "data/" + path.relative_to(data_root).as_posix()


def _trunc(value: Any, limit: int) -> str | None:
    if value is None:
        return None
    s = str(value).strip()
    if not s:
        return None
    return s[:limit]


def _humanize(name: str) -> str:
    parts = [p for p in re.split(r"[_\s]+", (name or "").strip()) if p]
    out = []
    for p in parts:
        if p.isupper() and len(p) <= 4:
            out.append(p)
        else:
            out.append(p[:1].upper() + p[1:].lower())
    return " ".join(out) or (name or "")


def _slug(value: Any, limit: int = 40) -> str:
    s = _SLUG_RE.sub("_", str(value or "").lower()).strip("_")
    return s[:limit]


def _is_hex_token(value: Any, min_len: int = 1, max_len: int = 16) -> bool:
    if value is None:
        return False
    s = str(value).strip()
    return min_len <= len(s) <= max_len and bool(_HEX_RE.match(s))


def _int_or_none(value: Any, lo: int | None = None, hi: int | None = None) -> int | None:
    if value is None or isinstance(value, bool):
        return None
    if isinstance(value, int):
        n = value
    elif isinstance(value, float):
        if value != value or value in (float("inf"), float("-inf")):
            return None
        n = int(value)
    elif isinstance(value, str):
        s = value.strip()
        if not s:
            return None
        try:
            n = int(s, 0)
        except ValueError:
            try:
                f = float(s)
            except ValueError:
                return None
            if f != f or f in (float("inf"), float("-inf")):
                return None
            n = int(f)
    else:
        return None
    if lo is not None and n < lo:
        return None
    if hi is not None and n > hi:
        return None
    return n


def _unique_ident(base: Any, used: set[str], max_len: int = 240) -> str:
    s = re.sub(r"\s+", " ", str(base or "")).strip().upper()
    if not s:
        s = "ROW"
    if len(s) > max_len:
        s = s[:max_len].rstrip(": ")
    candidate = s
    n = 2
    while candidate in used:
        candidate = f"{s}#{n}"
        n += 1
    used.add(candidate)
    return candidate


def _unescape_cpp(raw: str) -> str:
    try:
        val = json.loads('"' + raw + '"')
        return val if isinstance(val, str) else raw
    except Exception:
        return raw.replace('\\"', '"').replace("\\n", "\n").replace("\\t", "\t")


def _brace_body(text: str, search_from: int) -> tuple[int, int, str]:
    """Return (start, end, body) for the first {...} block at/after search_from."""
    i = text.find("{", search_from)
    if i < 0:
        return -1, -1, ""
    depth = 0
    j = i
    in_str = False
    quote = ""
    esc = False
    while j < len(text):
        ch = text[j]
        if in_str:
            if esc:
                esc = False
            elif ch == "\\":
                esc = True
            elif ch == quote:
                in_str = False
        else:
            if ch in ('"', "'"):
                in_str = True
                quote = ch
            elif ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
                if depth == 0:
                    return i, j + 1, text[i : j + 1]
        j += 1
    return i, len(text), text[i:]


def _cap_lists(value: Any, max_entries: int = 6) -> Any:
    if isinstance(value, dict):
        out: dict[str, str] = {}
        for k, v in list(value.items())[:max_entries]:
            out[str(k)[:24]] = (_trunc(v, 70) or "")
        return out
    if isinstance(value, (list, tuple)):
        return [(_trunc(v, 70) or "") for v in list(value)[:max_entries]]
    return _trunc(value, 70)


# ===========================================================================
# 1. ddt4all ecu-json -> proxi_coding télécodage summaries (offline only)
# ===========================================================================
def _ddt_extract_item(name: Any, pos: Any, data: dict, did: str) -> dict:
    if not isinstance(pos, dict):
        pos = {}
    di = data.get(name) if isinstance(data, dict) else None
    if not isinstance(di, dict):
        di = {}
    item: dict[str, Any] = {"item": _trunc(name, 140) or "ITEM"}
    if did:
        item["did"] = did
    fb = _int_or_none(pos.get("firstbyte"))
    if fb is None:
        fb = _int_or_none(di.get("firstbyte"))
    if fb is not None:
        item["firstbyte"] = fb
    bits = _int_or_none(di.get("bitscount"))
    if bits is not None:
        item["bitscount"] = bits
    bo = _int_or_none(pos.get("bitoffset"))
    if bo is None:
        bo = _int_or_none(di.get("bitoffset"))
    if bo is not None:
        item["bitoffset"] = bo
    for key in ("step", "offset", "divideby"):
        val = di.get(key)
        if isinstance(val, (int, float)) and not isinstance(val, bool):
            item[key] = val
        elif isinstance(val, str) and val.strip():
            item[key] = val.strip()[:40]
    for key, limit in (("unit", 40), ("comment", 120)):
        val = di.get(key)
        if isinstance(val, str) and val.strip():
            item[key] = val.strip()[:limit]
    lists = di.get("lists")
    if lists is None:
        lists = di.get("enum")
    if isinstance(lists, dict) and lists:
        item["lists"] = _cap_lists(lists, 6)
    elif isinstance(lists, list) and lists:
        item["lists"] = _cap_lists(lists, 6)
    return item


def _ddt_brand(ecuname: str | None, stem: str, text_low: str, project_hints: dict[str, str]) -> str:
    head_low = ((ecuname or "") + " " + (stem or "")).lower()
    # Explicit brand in ECU name / filename (not ambiguous).
    if "dacia" in head_low:
        return "dacia"
    if "nissan" in head_low:
        return "nissan"
    if "renault" in head_low:
        return "renault"
    # Full file text / request names: files containing Dacia get dacia.
    if "dacia" in text_low:
        return "dacia"
    # projects.json code mapping (e.g. X1310 -> Dacia, XJD -> Dacia, PZ1A -> Nissan).
    tokens = set(re.findall(r"[A-Za-z0-9]+", ((ecuname or "") + " " + (stem or "")).upper()))
    for tok in tokens:
        b = project_hints.get(tok)
        if b == "dacia":
            return "dacia"
    # Explicitly mentioned Nissan wins over the renault default.
    if "nissan" in text_low:
        return "nissan"
    for tok in tokens:
        b = project_hints.get(tok)
        if b == "nissan":
            return "nissan"
    return "renault"


def _ingest_ddt4all(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "ddt4all"
    ecu_dir = base / "ecu-json"
    src = "data/ddt4all/ecu-json"
    if not ecu_dir.is_dir():
        batch.stats["ddt4all"] = {"present": False}
        return
    t0 = time.perf_counter()
    files = sorted(ecu_dir.glob("*.json"))
    project_hints: dict[str, str] = {}
    project_stats: dict[str, Any] = {}
    proj_path = base / "projects.json"
    if proj_path.is_file():
        try:
            pobj = json.loads(_read_text(proj_path))
            projects = pobj.get("projects") if isinstance(pobj, dict) else None
            if isinstance(projects, dict):
                pc: Counter = Counter()
                for key, val in projects.items():
                    low = str(key).lower()
                    b = None
                    if "dacia" in low:
                        b = "dacia"
                    elif "nissan" in low:
                        b = "nissan"
                    elif "renault" in low:
                        b = "renault"
                    if b:
                        pc[b] += 1
                    code = val.get("code") if isinstance(val, dict) else None
                    if code and b:
                        project_hints[str(code).upper()] = b
                project_stats = {
                    "projects": len(projects),
                    "brand_counts": dict(pc),
                    "hint_codes": len(project_hints),
                }
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine("data/ddt4all/projects.json", f"projects.json parse error: {exc}")

    used_ids: set[str] = {"DDT4ALL_CORPUS_SUMMARY"}
    parsed = 0
    quarantined = 0
    rows_added = 0
    cor_total = cor_write = cor_with = cor_read = cor_items = 0
    brand_counts: Counter = Counter()

    for path in files:
        stem = path.stem
        try:
            raw_text = _read_text(path)
            obj = json.loads(raw_text)
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(_rel_data(data_root, path), f"ddt4all JSON parse error: {exc}")
            quarantined += 1
            continue
        if not isinstance(obj, dict):
            batch.add_quarantine(_rel_data(data_root, path), "ddt4all JSON root is not an object")
            quarantined += 1
            continue
        ecuname = obj.get("ecuname")
        if not isinstance(ecuname, str) or not ecuname.strip():
            ecuname = None
        requests = obj.get("requests")
        if not isinstance(requests, list):
            requests = []
        data = obj.get("data")
        if not isinstance(data, dict):
            data = {}

        brand = _ddt_brand(ecuname, stem, raw_text.lower(), project_hints)
        del raw_text

        total_req = len(requests)
        write_req = with_items = read_req = item_count = 0
        did_set: set[str] = set()
        dids_out: list[str] = []
        items: list[dict] = []
        first_byte: int | None = None
        first_req_name: str | None = None

        for req in requests:
            if not isinstance(req, dict):
                continue
            if first_req_name is None:
                rn = req.get("name")
                if isinstance(rn, str) and rn.strip():
                    first_req_name = rn.strip()
            sb_raw = req.get("sentbytes")
            if sb_raw is None:
                continue
            sb = str(sb_raw).strip().upper()
            pfx = sb[:2]
            if pfx in ("21", "22"):
                read_req += 1
            if pfx in ("2E", "3B", "2D", "21", "22") and len(sb) >= 6:
                did = sb[2:6]
                if _HEX_RE.match(did):
                    did_set.add(did)
                    if len(dids_out) < 40 and did not in dids_out:
                        dids_out.append(did)
            if pfx in ("2E", "3B", "2D"):
                write_req += 1
                sbd = req.get("sendbyte_dataitems")
                if isinstance(sbd, dict) and sbd:
                    with_items += 1
                    item_count += len(sbd)
                    if len(items) < 40:
                        did_cur = sb[2:6] if len(sb) >= 6 else ""
                        if not _HEX_RE.match(did_cur):
                            did_cur = ""
                        for item_name, pos in sbd.items():
                            if len(items) >= 40:
                                break
                            it = _ddt_extract_item(item_name, pos, data, did_cur)
                            items.append(it)
                            if first_byte is None:
                                fb = it.get("firstbyte")
                                if isinstance(fb, int) and not isinstance(fb, bool) and 0 <= fb <= 255:
                                    first_byte = fb

        cor_total += total_req
        cor_write += write_req
        cor_with += with_items
        cor_read += read_req
        cor_items += item_count
        brand_counts[brand] += 1
        parsed += 1

        values: dict[str, Any] = {
            "write_requests": write_req,
            "with_sendbyte_dataitems": with_items,
            "dataitem_count": item_count,
            "total_requests": total_req,
            "read_requests": read_req,
            "did_count": len(did_set),
            "dids": dids_out,
            "items": items,
        }
        # Keep rows moderate in case a file has 40 very rich enum items.
        if len(json.dumps(values, ensure_ascii=False, separators=(",", ":"))) > 24000:
            values["items"] = items[:20]
            if len(json.dumps(values, ensure_ascii=False, separators=(",", ":"))) > 24000:
                values["items"] = items[:10]

        ident = _unique_ident(stem, used_ids)
        platform = _trunc(ecuname or stem, 200) or stem
        rel_dir = path.relative_to(base).as_posix()  # ecu-json/<filename>
        try:
            size = path.stat().st_size
        except OSError:
            size = None
        extra: dict[str, Any] = {
            "format": "ddt4all_telecodage_ecu_summary",
            "file": rel_dir,
            "ecuname": ecuname or stem,
            "total_requests": total_req,
            "write_requests": write_req,
            "with_sendbyte_dataitems": with_items,
            "read_requests": read_req,
            "dataitem_count": item_count,
            "did_count": len(did_set),
            "bytes": size,
            "safety_class": "write_ref_only",
            "cold_load_guard": "offline_ingestor_only",
        }
        feature = f"{write_req} write requests, {item_count} items, {len(did_set)} DIDs"
        notes = _trunc(
            f"{ecuname or stem}: {first_req_name or 'ECU télécodage/configuration summary'}",
            240,
        )
        row = {
            "kind": "ddt4all_telecodage_summary",
            "identifier": ident,
            "brand": brand,
            "platform": platform,
            "scope": "ddt4all_ecu_json",
            "byte_index": first_byte,
            "bit_mask": None,
            "feature": feature,
            "values_json": values,
            "notes": notes,
            "aliases": [],
            "extra": extra,
        }
        batch.add_row("proxi_coding", row, source=src, license=LIC_DDT4ALL, confidence=CONF)
        rows_added += 1

    # Corpus summary row (platform ALL avoids collision with ECU stems).
    corpus_values = {
        "files": parsed,
        "total_requests": cor_total,
        "write_requests": cor_write,
        "with_sendbyte_dataitems": cor_with,
        "read_requests": cor_read,
        "dataitem_count": cor_items,
        "brands": dict(brand_counts),
    }
    corpus_extra = {
        "format": "ddt4all_telecodage_corpus_summary",
        "files": parsed,
        "total_requests": cor_total,
        "write_requests": cor_write,
        "with_sendbyte_dataitems": cor_with,
        "read_requests": cor_read,
        "dataitem_count": cor_items,
        "brands": dict(brand_counts),
        "projects": project_stats,
        "safety_class": "write_ref_only",
        "cold_load_guard": "offline_ingestor_only",
    }
    corpus_row = {
        "kind": "ddt4all_telecodage_summary",
        "identifier": "DDT4ALL_CORPUS_SUMMARY",
        "brand": "renault",
        "platform": "ALL",
        "scope": "ddt4all_ecu_json",
        "byte_index": None,
        "bit_mask": None,
        "feature": (
            f"{parsed} files, {cor_write} write requests, {cor_with} with dataitems, "
            f"{cor_items} items"
        ),
        "values_json": corpus_values,
        "notes": (
            "Full offline scan of data/ddt4all/ecu-json (5,674 JSON files, ~3.5 GB) "
            "emitting one summary row per ECU file; default health/MCP cold-load "
            "guard is untouched."
        ),
        "aliases": ["ddt4all telecodage corpus summary"],
        "extra": corpus_extra,
    }
    batch.add_row("proxi_coding", corpus_row, source=src, license=LIC_DDT4ALL, confidence=CONF)
    rows_added += 1

    batch.add_source(
        src,
        kind="ddt4all_ecu_json_dataset",
        title="ddt4all ECU JSON corpus (offline télécodage summaries)",
        license=LIC_DDT4ALL,
        confidence=CONF,
        records=rows_added,
        notes=(
            "5,674 JSON files / ~3.5 GB scanned once offline at build/ingest time "
            "for proxi_coding télécodage summaries (write_ref_only). Never auto-loaded "
            "by default health/status/MCP/CI; cold-load guard unchanged. No LICENSE "
            "file in local snapshot."
        ),
    )
    batch.stats["ddt4all"] = {
        "present": True,
        "files": len(files),
        "parsed": parsed,
        "rows": rows_added,
        "quarantined": quarantined,
        "total_requests": cor_total,
        "write_requests": cor_write,
        "with_sendbyte_dataitems": cor_with,
        "read_requests": cor_read,
        "dataitem_count": cor_items,
        "brands": dict(brand_counts),
        "projects": project_stats,
        "elapsed_s": round(time.perf_counter() - t0, 2),
    }


# ===========================================================================
# 2. zoeweb (Renault / Dacia EV UDS CSV corpus)
# ===========================================================================
def _zoeweb_ecu_stem(filename: str) -> str:
    m = re.match(
        r"^(.*)_(?:FieldsAlt|Fields|Dtcs|Tests|FramesAlt|Frames|Ecus)\.csv$",
        filename,
        re.IGNORECASE,
    )
    stem = (m.group(1) if m else "").strip("_")
    return stem or "ALL"


def _zoeweb_skip_row(row: list[str]) -> bool:
    if not row:
        return True
    if all(not c.strip() for c in row):
        return True
    if row[0].strip().startswith("#"):
        return True
    if " ".join(row).strip().startswith("#"):
        return True
    return False


def _ingest_zoeweb(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "renault/wp19_deep_hunt/zoeweb/assets"
    if not base.is_dir():
        batch.stats["zoeweb"] = {"present": False}
        return
    t0 = time.perf_counter()
    lic = LIC_ZOEWEB
    files = sorted(p for p in base.glob("*/*.csv") if p.is_file())
    used_dids: set[str] = set()
    used_dtc: set[str] = set()
    used_can: set[str] = set()
    used_ecu: set[str] = set()
    st: Counter = Counter()

    for path in files:
        rel = _rel_data(data_root, path)
        name = path.name
        low = name.lower()
        model = path.parent.name
        ecu = _zoeweb_ecu_stem(name)
        text = _read_text(path)
        file_records = 0

        if low.endswith("_fields.csv") or low.endswith("_fieldsalt.csv"):
            rows: list[dict] = []
            for idx, row in enumerate(csv.reader(io.StringIO(text))):
                if _zoeweb_skip_row(row):
                    continue
                cols = [c.strip() for c in row]
                n = len(cols)
                req = res = mask = field = desc = ""
                used_layout = False
                if (
                    n >= 12
                    and (cols[8] == "" or _is_hex_token(cols[8], 1, 16))
                    and (cols[9] == "" or _is_hex_token(cols[9], 1, 16))
                    and (cols[10] == "" or _is_hex_token(cols[10], 1, 12))
                    and (cols[11] or cols[8])
                ):
                    req, res, mask, field = cols[8].upper(), cols[9].upper(), cols[10].upper(), cols[11]
                    desc = "; ".join(c for c in cols[12:] if c).strip()
                    used_layout = True
                elif n == 11 and _is_hex_token(cols[8], 1, 16) and _is_hex_token(cols[9], 1, 16) and _is_hex_token(cols[10], 1, 12):
                    req, res, mask = cols[8].upper(), cols[9].upper(), cols[10].upper()
                    field = f"FIELD_{cols[1]}_{cols[2]}_{cols[3]}".strip("_")
                    desc = ""
                    used_layout = True
                if not used_layout:
                    for j in range(0, n - 2):
                        if (
                            _is_hex_token(cols[j], 4, 16)
                            and _is_hex_token(cols[j + 1], 4, 16)
                            and _is_hex_token(cols[j + 2], 1, 12)
                        ):
                            req, res, mask = cols[j].upper(), cols[j + 1].upper(), cols[j + 2].upper()
                            field = cols[j + 3] if j + 3 < n else f"FIELD_{idx}"
                            desc = "; ".join(c for c in cols[j + 4 :] if c).strip() if j + 4 < n else ""
                            break
                    if not req:
                        continue
                if not field:
                    field = f"FIELD_{idx}"
                pfx = req[:2]
                if pfx in ("21", "22"):
                    kind = "zoeweb_read_field"
                    st["fields_read"] += 1
                elif pfx == "19":
                    kind = "zoeweb_dtc_field"
                    st["fields_dtc"] += 1
                else:
                    kind = "zoeweb_field"
                    st["fields_other"] += 1

                tx_id = cols[1] if n > 1 else ""
                first_bit = cols[2] if n > 2 else ""
                last_bit = cols[3] if n > 3 else ""
                factor = cols[4] if n > 4 else ""
                offset = cols[5] if n > 5 else ""
                decimals = cols[6] if n > 6 else ""
                unit = cols[7] if n > 7 else ""
                base_ident = f"{model}:{ecu}:{(req or ('CAN' + tx_id))}:{field}"
                ident = _unique_ident(base_ident, used_dids, max_len=220)
                extra: dict[str, Any] = {
                    "format": "zoeweb_fields_csv",
                    "file": rel,
                    "model": model,
                    "ecu": ecu,
                    "reqhex": req,
                    "reshex": res,
                    "mask": mask,
                    "first_bit": first_bit,
                    "last_bit": last_bit,
                    "factor": factor,
                    "offset": offset,
                    "unit": unit,
                    "tx_id": tx_id,
                    "decimals": decimals,
                }
                if desc and desc != field:
                    extra["enum_or_note"] = _trunc(desc, 400)
                formula = None
                if factor or offset:
                    formula = f"(raw * {factor or '1'}) + {offset or '0'}"
                desc_full = desc if desc else field
                rows.append(
                    {
                        "kind": kind,
                        "identifier": ident,
                        "name": _trunc(field, 240),
                        "description": _trunc(desc_full, 1000),
                        "brand": "renault",
                        "scope": f"zoeweb_{model}",
                        "header": req or None,
                        "ecu": ecu,
                        "unit": unit or None,
                        "formula": formula,
                        "aliases": [f"{req}:{field}"] if req else [],
                        "extra": extra,
                    }
                )
            if rows:
                batch.add_rows("dids_pids", rows, source=rel, license=lic, confidence=CONF)
            file_records += len(rows)
            st["fields"] += len(rows)
            file_kind = "zoeweb_fields_csv"

        elif low.endswith("_dtcs.csv"):
            rows = []
            scope = re.sub(r"[^A-Za-z0-9_]+", "_", f"zoeweb_{model}_{ecu}")
            for row in csv.reader(io.StringIO(text)):
                if _zoeweb_skip_row(row):
                    continue
                cols = [c.strip() for c in row]
                code = cols[0].upper()
                if not code or code in ("CODE", "DTC"):
                    continue
                desc = ", ".join(c for c in cols[1:] if c) or code
                if (code, scope) in used_dtc:
                    continue
                used_dtc.add((code, scope))
                rows.append(
                    {
                        "code": code,
                        "brand": "renault",
                        "scope": scope,
                        "title": _trunc(desc, 240),
                        "description": _trunc(desc, 1000),
                        "system": ecu,
                        "extra": {
                            "format": "zoeweb_dtcs_csv",
                            "file": rel,
                            "model": model,
                            "ecu": ecu,
                        },
                    }
                )
            if rows:
                batch.add_rows("dtcs", rows, source=rel, license=lic, confidence=CONF)
            file_records += len(rows)
            st["dtcs"] += len(rows)
            file_kind = "zoeweb_dtcs_csv"

        elif low.endswith("_tests.csv"):
            rows = []
            for idx, row in enumerate(csv.reader(io.StringIO(text))):
                if _zoeweb_skip_row(row):
                    continue
                cols = [c.strip() for c in row]
                tid = cols[0] if cols else ""
                desc = ", ".join(c for c in cols[1:] if c).strip()
                if not tid and not desc:
                    continue
                ident = _unique_ident(f"{model}:{ecu}:TEST:{tid or idx}", used_dids, max_len=220)
                low_desc = (desc + " " + tid).lower()
                cat = "clear_dtc" if ("clear" in low_desc or "effac" in low_desc or tid.upper().startswith("14")) else "actuator"
                rows.append(
                    {
                        "kind": "zoeweb_test_routine",
                        "identifier": ident,
                        "name": _trunc(desc or tid, 240),
                        "description": _trunc(desc or tid, 1000),
                        "ecu": ecu,
                        "routine_id": tid or None,
                        "options": ",".join(cols[1:6]) or None,
                        "procedure": f"0x{tid}" if tid else desc,
                        "brand": "renault",
                        "scope": f"zoeweb_{model}",
                        "extra": {
                            "format": "zoeweb_tests_csv",
                            "category": cat,
                            "service_id": tid or None,
                            "file": rel,
                            "model": model,
                            "ecu": ecu,
                            "test_id": tid,
                            "columns": cols[:8],
                            "safety_class": "routine_ref_only",
                            "vehicle_verified": False,
                        },
                    }
                )
            if rows:
                batch.add_rows("routines", rows, source=rel, license=lic, confidence=CONF)
            file_records += len(rows)
            st["tests"] += len(rows)
            file_kind = "zoeweb_tests_csv"

        elif low.endswith("_frames.csv") or low.endswith("_framesalt.csv"):
            rows = []
            for idx, row in enumerate(csv.reader(io.StringIO(text))):
                if _zoeweb_skip_row(row):
                    continue
                cols = [c.strip() for c in row]
                frame = cols[0] if cols else ""
                if not frame:
                    continue
                intervals = cols[1:-1] if len(cols) > 2 else []
                sender = cols[-1] if len(cols) > 1 else ""
                ident = _unique_ident(f"ZOEWEB:{model}:{frame}:{ecu}:{idx}", used_can, max_len=220)
                rows.append(
                    {
                        "kind": "zoeweb_frame",
                        "identifier": ident,
                        "name": f"{model} CAN frame {frame}",
                        "bus": model,
                        "period_ms": cols[1] if len(cols) > 1 and cols[1] else None,
                        "content": ", ".join(cols),
                        "fields_json": {
                            "frame": frame,
                            "model": model,
                            "intervals": intervals,
                            "sender": sender,
                            "source_file": name,
                        },
                        "brand": "renault",
                        "vehicle": model,
                        "scope": f"zoeweb_{model}",
                        "extra": {
                            "format": "zoeweb_frames_csv",
                            "file": rel,
                            "model": model,
                            "frame": frame,
                            "sender": sender,
                        },
                    }
                )
            if rows:
                batch.add_rows("can_messages", rows, source=rel, license=lic, confidence=CONF)
            file_records += len(rows)
            st["frames"] += len(rows)
            file_kind = "zoeweb_frames_csv"

        elif low.endswith("_ecus.csv"):
            rows = []
            for row in csv.reader(io.StringIO(text)):
                if _zoeweb_skip_row(row):
                    continue
                cols = [c.strip() for c in row]
                nm = cols[0] if cols else ""
                if not nm:
                    continue
                mnem = cols[5] if len(cols) > 5 and cols[5] else None
                alias_txt = cols[6] if len(cols) > 6 else ""
                aliases: list[str] = []
                for a in (mnem, alias_txt):
                    if a and a != "-" and a != nm and a not in aliases:
                        aliases.append(a)
                ident = _unique_ident(f"ZOEWEB:{model}:{nm}", used_ecu, max_len=220)
                rows.append(
                    {
                        "kind": "zoeweb_ecu",
                        "identifier": ident,
                        "name": nm,
                        "brand": "renault",
                        "scope": f"zoeweb_{model}",
                        "platform": model,
                        "vehicle": model,
                        "tx_id": cols[3] if len(cols) > 3 and cols[3] else None,
                        "rx_id": cols[4] if len(cols) > 4 and cols[4] else None,
                        "protocol": cols[2] if len(cols) > 2 and cols[2] else None,
                        "aliases": aliases,
                        "extra": {
                            "format": "zoeweb_ecus_csv",
                            "file": rel,
                            "model": model,
                            "renault_id": cols[1] if len(cols) > 1 else "",
                            "network": cols[2] if len(cols) > 2 else "",
                            "getdtc_response_ids": cols[7] if len(cols) > 7 else "",
                            "session_required": cols[8] if len(cols) > 8 else "",
                            "columns": cols[:12],
                        },
                    }
                )
            if rows:
                batch.add_rows("ecus", rows, source=rel, license=lic, confidence=CONF)
            file_records += len(rows)
            st["ecus"] += len(rows)
            file_kind = "zoeweb_ecus_csv"

        else:
            file_kind = "zoeweb_csv"

        batch.add_source(
            rel,
            kind=file_kind,
            title=f"zoeweb {model}/{name}",
            license=lic,
            confidence=CONF,
            records=file_records,
        )
        st["files"] += 1
        st["rows"] += file_records

    batch.stats["zoeweb"] = {"present": True, **dict(st), "elapsed_s": round(time.perf_counter() - t0, 2)}


# ===========================================================================
# 3. Renault_Studio (DTC catalog + ECU definitions)
# ===========================================================================
def _ingest_renault_studio(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "renault/wp19_deep_hunt/Renault_Studio"
    if not base.is_dir():
        batch.stats["renault_studio"] = {"present": False}
        return
    t0 = time.perf_counter()
    lic = LIC_RENAULT_STUDIO
    st: dict[str, Any] = {"present": True}

    # --- dtc_catalog.ts -----------------------------------------------------
    cat_path = base / "packages/core-uds/dtc_catalog.ts"
    if cat_path.is_file():
        rel = _rel_data(data_root, cat_path)
        text = _read_text(cat_path)
        rx = re.compile(r"\b([PBCU][0-9A-Fa-f]{4})\s*:\s*['\"]([^'\"]+)")
        rows = []
        seen: set[str] = set()
        for m in rx.finditer(text):
            code = m.group(1).upper()
            if code in seen:
                continue
            seen.add(code)
            desc = m.group(2).strip()
            rows.append(
                {
                    "code": code,
                    "brand": "renault",
                    "scope": "renault_studio_dtc",
                    "title": _trunc(desc, 240),
                    "description": _trunc(desc, 1000),
                    "extra": {
                        "format": "renault_studio_dtc_catalog_ts",
                        "file": rel,
                        "code": code,
                    },
                }
            )
        if rows:
            batch.add_rows("dtcs", rows, source=rel, license=lic, confidence=CONF)
        batch.add_source(
            rel,
            kind="renault_studio_dtc_catalog_ts",
            title="Renault Studio DTC catalog (P/B/C/U codes)",
            license=lic,
            confidence=CONF,
            records=len(rows),
        )
        st["dtcs"] = len(rows)

    # --- ecu_definitions.json ----------------------------------------------
    ecu_path = base / "packages/core-uds/brands/renault_dacia/ecu_definitions.json"
    if ecu_path.is_file():
        rel = _rel_data(data_root, ecu_path)
        try:
            obj = json.loads(_read_text(ecu_path))
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"ecu_definitions.json parse error: {exc}")
            obj = {}
        schema = obj.get("schema") if isinstance(obj, dict) else None
        brand_pkg = obj.get("brandPackage") if isinstance(obj, dict) else None
        ecus = obj.get("ecus") if isinstance(obj, dict) else None
        if not isinstance(ecus, list):
            ecus = []
        used_ecu: set[str] = set()
        used_did: set[str] = set()
        used_rt: set[str] = set()
        ecu_rows: list[dict] = []
        did_rows: list[dict] = []
        rt_rows: list[dict] = []
        for e in ecus:
            if not isinstance(e, dict):
                continue
            eid = str(e.get("id") or "").strip()
            if not eid:
                continue
            ddt_name = str(e.get("ddtName") or "")
            display_name = str(e.get("displayName") or eid)
            domain = e.get("domain")
            protocol = e.get("protocol")
            tx_id = e.get("txId")
            rx_id = e.get("rxId")
            models = [str(x) for x in (e.get("models") or []) if str(x).strip()]
            dids = e.get("dids") if isinstance(e.get("dids"), list) else []
            routines = e.get("routines") if isinstance(e.get("routines"), list) else []
            brand = "dacia" if ("dacia" in (ddt_name + " " + display_name).lower() and "renault" not in (ddt_name + " " + display_name).lower()) else "renault"
            ident = _unique_ident(eid, used_ecu)
            ecu_rows.append(
                {
                    "kind": "renault_studio_ecu",
                    "identifier": ident,
                    "name": _trunc(display_name, 240),
                    "brand": brand,
                    "scope": "renault_studio",
                    "platform": _trunc(protocol, 120),
                    "vehicle": ", ".join(models) or None,
                    "tx_id": str(tx_id) if tx_id is not None else None,
                    "rx_id": str(rx_id) if rx_id is not None else None,
                    "protocol": _trunc(protocol, 120),
                    "keys": {
                        "ddtName": ddt_name,
                        "defaultSession": e.get("defaultSession"),
                        "securityLevel": e.get("securityLevel"),
                    },
                    "aliases": [x for x in [ddt_name, eid] if x and x != display_name],
                    "extra": {
                        "format": "renault_studio_ecu_definitions_json",
                        "file": rel,
                        "schema": schema,
                        "brandPackage": brand_pkg,
                        "ecu_id": eid,
                        "ddtName": ddt_name,
                        "domain": domain,
                        "models": models,
                        "defaultSession": e.get("defaultSession"),
                        "securityLevel": e.get("securityLevel"),
                        "did_count": len(dids),
                        "routine_count": len(routines),
                    },
                }
            )
            for did in dids:
                if not isinstance(did, dict):
                    continue
                did_code = str(did.get("did") or "").strip().upper()
                if not did_code:
                    continue
                dident = _unique_ident(f"{eid}:{did_code}", used_did)
                scale = did.get("scale")
                offset = did.get("offset")
                unit = did.get("unit")
                formula = None
                if scale is not None or offset is not None:
                    formula = f"(raw * {scale if scale is not None else 1}) + {offset if offset is not None else 0}"
                did_rows.append(
                    {
                        "kind": "renault_studio_did",
                        "identifier": dident,
                        "name": _trunc(did.get("name") or did_code, 240),
                        "description": _trunc(
                            f"{did.get('dataType') or 'data'} {did.get('bytes') or '?'} bytes; "
                            f"scale={scale}; offset={offset}; unit={unit}; writable={did.get('writable')}; "
                            f"category={did.get('category')}",
                            1000,
                        ),
                        "brand": brand,
                        "scope": "renault_studio",
                        "header": did_code,
                        "ecu": eid,
                        "unit": str(unit) if unit is not None else None,
                        "formula": formula,
                        "aliases": [f"{eid}:{did_code}"],
                        "extra": {
                            "format": "renault_studio_ecu_did",
                            "file": rel,
                            "ecu_id": eid,
                            "did": did_code,
                            "did_def": did,
                        },
                    }
                )
            for rt in routines:
                if not isinstance(rt, dict):
                    continue
                rid = str(rt.get("id") or "").strip().upper()
                if not rid:
                    continue
                rident = _unique_ident(f"{eid}:{rid}", used_rt)
                rt_rows.append(
                    {
                        "kind": "renault_studio_routine",
                        "identifier": rident,
                        "name": _trunc(rt.get("name") or rid, 240),
                        "description": _trunc(
                            f"Reference-only routine from ecu_definitions.json: {rt.get('name') or rid} "
                            f"(requiresSecurity={rt.get('requiresSecurity')}, "
                            f"minBatteryVolts={rt.get('minBatteryVolts')})",
                            1000,
                        ),
                        "ecu": eid,
                        "routine_id": rid,
                        "options": json.dumps(rt, ensure_ascii=False, sort_keys=True, separators=(",", ":")),
                        "procedure": "reference_only",
                        "brand": brand,
                        "scope": "renault_studio",
                        "extra": {
                            "format": "renault_studio_ecu_routine",
                            "file": rel,
                            "ecu_id": eid,
                            "routine_id": rid,
                            "routine_def": rt,
                        },
                    }
                )
        if ecu_rows:
            batch.add_rows("ecus", ecu_rows, source=rel, license=lic, confidence=CONF)
        if did_rows:
            batch.add_rows("dids_pids", did_rows, source=rel, license=lic, confidence=CONF)
        if rt_rows:
            batch.add_rows("routines", rt_rows, source=rel, license=lic, confidence=CONF)
        batch.add_source(
            rel,
            kind="renault_studio_ecu_definitions_json",
            title="Renault Studio ECU definitions (Renault/Dacia)",
            license=lic,
            confidence=CONF,
            records=len(ecu_rows) + len(did_rows) + len(rt_rows),
        )
        st.update(
            {
                "ecus": len(ecu_rows),
                "dids": len(did_rows),
                "routines": len(rt_rows),
                "schema": schema,
                "brandPackage": brand_pkg,
            }
        )

    st["elapsed_s"] = round(time.perf_counter() - t0, 2)
    batch.stats["renault_studio"] = st


# ===========================================================================
# 4. Ford openRS_ + FocusIPCCtrl
# ===========================================================================
def _ingest_ford(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "ford/wp19_deep_hunt"
    t0 = time.perf_counter()
    st: dict[str, Any] = {"present": base.is_dir()}
    if not base.is_dir():
        batch.stats["ford"] = st
        return

    # --- openRS_ forscan_modules.json --------------------------------------
    forscan_path = base / "openRS_/android/app/src/main/assets/pids/forscan_modules.json"
    if forscan_path.is_file():
        rel = _rel_data(data_root, forscan_path)
        try:
            obj = json.loads(_read_text(forscan_path))
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"forscan_modules.json parse error: {exc}")
            obj = {}
        modules = obj.get("modules") if isinstance(obj, dict) else None
        if not isinstance(modules, list):
            modules = []
        used: set[str] = set()
        rows: list[dict] = []
        for mod in modules:
            if not isinstance(mod, dict):
                continue
            mid = str(mod.get("id") or mod.get("name") or "").strip()
            if not mid:
                continue
            mname = str(mod.get("name") or mid)
            for idx, p in enumerate(mod.get("pids") or []):
                if not isinstance(p, dict):
                    continue
                pname = str(p.get("name") or f"PID_{idx}").strip()
                desc = str(p.get("description") or pname).strip()
                ident = _unique_ident(f"{mid}:{pname}", used)
                extra = {
                    "format": "forscan_modules_json",
                    "module": mid,
                    "module_name": mname,
                    "pid": pname,
                    "status": p.get("status"),
                    "source_file": rel,
                    "raw_item": p,
                }
                for k in ("did", "bytes", "formula", "field", "poll_group", "unit"):
                    if p.get(k) is not None:
                        extra[k] = p.get(k)
                if mod.get("can_request_id") is not None:
                    extra["can_request_id"] = mod.get("can_request_id")
                if mod.get("can_response_id") is not None:
                    extra["can_response_id"] = mod.get("can_response_id")
                rows.append(
                    {
                        "kind": "forscan_pid",
                        "identifier": ident,
                        "name": _trunc(desc or pname, 240),
                        "description": _trunc(desc, 1000),
                        "brand": "ford",
                        "scope": "openrs_forscan_focus_rs_mk3",
                        "ecu": mid,
                        "header": str(mod.get("can_request_id")) if mod.get("can_request_id") is not None else None,
                        "unit": str(p.get("unit")) if p.get("unit") is not None else None,
                        "formula": str(p.get("formula")) if p.get("formula") is not None else None,
                        "aliases": [x for x in [mid, mname, pname] if x and x != desc],
                        "extra": extra,
                    }
                )
        if rows:
            batch.add_rows("dids_pids", rows, source=rel, license=LIC_OPENRS, confidence=CONF)
        batch.add_source(
            rel,
            kind="openrs_forscan_modules_json",
            title="openRS FORScan extended PID list (Focus RS MK3)",
            license=LIC_OPENRS,
            confidence=CONF,
            records=len(rows),
        )
        st["forscan_modules"] = len(modules)
        st["forscan_pids"] = len(rows)

    # --- openRS_ combined_catalog.json -------------------------------------
    combined_path = base / "openRS_/android/app/src/main/assets/pids/combined_catalog.json"
    if combined_path.is_file():
        rel = _rel_data(data_root, combined_path)
        try:
            obj = json.loads(_read_text(combined_path))
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"combined_catalog.json parse error: {exc}")
            obj = {}
        pids = obj.get("pids") if isinstance(obj, dict) else None
        if not isinstance(pids, list):
            pids = []
        used = set()
        rows = []
        for idx, p in enumerate(pids):
            if not isinstance(p, dict):
                continue
            pid_id = str(p.get("id") or f"COMBINED_{idx}").strip()
            ident = _unique_ident(pid_id, used)
            name = p.get("display_name") or p.get("name") or p.get("short_name") or pid_id
            desc = p.get("notes") or p.get("display_name") or p.get("name") or pid_id
            formula = p.get("formula")
            if not formula and (p.get("scale") is not None or p.get("offset") is not None):
                formula = f"(raw * {p.get('scale', 1)}) + {p.get('offset', 0)}"
            aliases = []
            for a in (p.get("name"), p.get("short_name")):
                if a and str(a) != str(name) and str(a) not in aliases:
                    aliases.append(str(a))
            rows.append(
                {
                    "kind": "openrs_combined_pid",
                    "identifier": ident,
                    "name": _trunc(name, 240),
                    "description": _trunc(desc, 1000),
                    "brand": "ford",
                    "scope": "openrs_combined_catalog",
                    "header": str(p.get("header")) if p.get("header") is not None else None,
                    "unit": str(p.get("unit")) if p.get("unit") is not None else None,
                    "formula": str(formula) if formula is not None else None,
                    "min_value": str(p.get("min_value")) if p.get("min_value") is not None else None,
                    "max_value": str(p.get("max_value")) if p.get("max_value") is not None else None,
                    "aliases": aliases,
                    "extra": {
                        "format": "openrs_combined_catalog_json",
                        "source_file": rel,
                        "pid_id": pid_id,
                        "type": p.get("type"),
                        "item": p,
                    },
                }
            )
        if rows:
            batch.add_rows("dids_pids", rows, source=rel, license=LIC_OPENRS, confidence=CONF)
        batch.add_source(
            rel,
            kind="openrs_combined_catalog_json",
            title="openRS combined PID catalog",
            license=LIC_OPENRS,
            confidence=CONF,
            records=len(rows),
        )
        st["combined_pids"] = len(rows)

    # --- openRS_ dtc_database.json -----------------------------------------
    dtc_path = base / "openRS_/android/app/src/main/res/raw/dtc_database.json"
    if dtc_path.is_file():
        rel = _rel_data(data_root, dtc_path)
        try:
            obj = json.loads(_read_text(dtc_path))
        except Exception as exc:  # noqa: BLE001
            batch.add_quarantine(rel, f"dtc_database.json parse error: {exc}")
            obj = {}
        rows = []
        if isinstance(obj, dict):
            for raw_code in sorted(obj.keys(), key=lambda x: str(x)):
                code = str(raw_code).strip().upper()
                if not code:
                    continue
                desc = str(obj.get(raw_code) or "").strip()
                rows.append(
                    {
                        "code": code,
                        "brand": "ford",
                        "scope": "openrs_dtc",
                        "title": _trunc(desc or code, 240),
                        "description": _trunc(desc, 1000),
                        "extra": {
                            "format": "openrs_dtc_database_json",
                            "file": rel,
                            "code": code,
                        },
                    }
                )
        if rows:
            batch.add_rows("dtcs", rows, source=rel, license=LIC_OPENRS, confidence=CONF)
        batch.add_source(
            rel,
            kind="openrs_dtc_database_json",
            title="openRS Ford DTC database",
            license=LIC_OPENRS,
            confidence=CONF,
            records=len(rows),
        )
        st["dtcs"] = len(rows)

    # --- FocusIPCCtrl/can_sym.h --------------------------------------------
    can_sym = base / "FocusIPCCtrl/can_sym.h"
    if can_sym.is_file():
        rel = _rel_data(data_root, can_sym)
        text = _read_text(can_sym)
        used = set()
        rows = []
        fn_rx = re.compile(r"void\s+(package_[0-9A-Za-z_]+)\s*\(")
        for m in fn_rx.finditer(text):
            func = m.group(1)
            body_start, body_end, body = _brace_body(text, m.end())
            sig_end = text.find("{", m.end())
            if sig_end < 0:
                sig_end = m.end()
            signature = re.sub(r"\s+", " ", text[m.start() : sig_end]).strip()
            ids: list[str] = []
            for cid_raw in re.findall(r"transaction\s*\(\s*(0x[0-9A-Fa-f]+)", body):
                try:
                    cid = f"0x{int(cid_raw, 16):03X}"
                except ValueError:
                    continue
                if cid not in ids:
                    ids.append(cid)
            if not ids:
                ids = [None]  # keep functions without a literal frame id (e.g. package_debug)
            excerpt = re.sub(r"\s+", " ", body).strip()
            for cid in ids:
                ident = _unique_ident(f"{cid or 'NOID'}:{func}", used)
                content = _trunc(f"{signature} {excerpt[:700]}", 1000)
                rows.append(
                    {
                        "kind": "focus_ipc_ctrl_frame",
                        "identifier": ident,
                        "name": func,
                        "bus": "CAN",
                        "vehicle": "Focus Mk3",
                        "scope": "focus_ipcctrl",
                        "content": content,
                        "fields_json": {"can_id": cid, "function": func, "format": "can_sym_h"},
                        "brand": "ford",
                        "extra": {
                            "format": "can_sym_h",
                            "can_id": cid,
                            "function": func,
                            "file": rel,
                            "signature": _trunc(signature, 240),
                        },
                    }
                )
        if rows:
            batch.add_rows("can_messages", rows, source=rel, license=LIC_FOCUS_IPC, confidence=CONF)
        batch.add_source(
            rel,
            kind="focus_ipcctrl_can_sym_h",
            title="Focus Mk3 IPC CAN simulation headers (can_sym.h)",
            license=LIC_FOCUS_IPC,
            confidence=CONF,
            records=len(rows),
        )
        st["focus_functions"] = len(fn_rx.findall(text))
        st["focus_frames"] = len(rows)

    st["elapsed_s"] = round(time.perf_counter() - t0, 2)
    batch.stats["ford"] = st


# ===========================================================================
# 5. Nissan: openconsult, PiConsult, qashqai-can-info, Arduino Consult
# ===========================================================================
def _cpp_case_string_map(cpp: str, marker: str) -> dict[str, str]:
    """Extract `case Enum::NAME: return "text";` mappings from a C++ function."""
    idx = cpp.find(marker)
    if idx < 0:
        return {}
    seg = cpp[idx:]
    end = seg.find("\n}\n")
    if end >= 0:
        seg = seg[:end]
    out: dict[str, str] = {}
    rx = re.compile(r"case\s+[A-Za-z0-9_]+::([A-Z0-9_]+)\s*:\s*\n\s*return\s+\"((?:[^\"\\]|\\.)*)\"")
    for m in rx.finditer(seg):
        out[m.group(1)] = _unescape_cpp(m.group(2))
    return out


def _ingest_openconsult(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "nissan/wp19_deep_hunt/openconsult/openconsult/src"
    lic = LIC_OPENCONSULT
    st: dict[str, Any] = {"present": base.is_dir()}
    if not base.is_dir():
        batch.stats["openconsult"] = st
        return
    t0 = time.perf_counter()

    fc_h = base / "consult_fault_codes.h"
    fc_cpp = base / "consult_fault_codes.cpp"
    ep_cpp = base / "consult_engine_parameters.cpp"
    ep_h = base / "consult_engine_parameters.h"
    ep_int = base / "consult_engine_parameters.internal.h"

    # --- FaultCode enum -> dtcs --------------------------------------------
    if fc_h.is_file():
        rel_h = _rel_data(data_root, fc_h)
        rel_cpp = _rel_data(data_root, fc_cpp) if fc_cpp.is_file() else None
        h_text = _read_text(fc_h)
        cpp_text = _read_text(fc_cpp) if fc_cpp.is_file() else ""
        names = _cpp_case_string_map(cpp_text, "faultCodeName(FaultCode code)")
        descs = _cpp_case_string_map(cpp_text, "faultCodeDescription(FaultCode code)")
        enum_m = re.search(r"enum\s+class\s+FaultCode\s*:[^{]*\{(.*?)\};", h_text, re.S)
        entries = re.findall(r"([A-Z][A-Z0-9_]*)\s*=\s*(\d+)", enum_m.group(1)) if enum_m else []
        rows = []
        used_codes: set[str] = set()
        for enum_name, num_s in entries:
            num = int(num_s)
            code = f"CONSULT-{num:02X}"
            if code in used_codes:
                continue
            used_codes.add(code)
            human = _humanize(enum_name)
            title = names.get(enum_name) or human
            desc = descs.get(enum_name) or ""
            description = desc or f"{human} (Nissan Consult-I fault code {num})."
            rows.append(
                {
                    "code": code,
                    "brand": "nissan",
                    "scope": "nissan_consult1",
                    "title": _trunc(title, 240),
                    "description": _trunc(f"{title} — {description}" if desc else description, 1200),
                    "system": "Consult-I",
                    "aliases": [enum_name, f"0x{num:02X}", f"CONSULT-{num}"],
                    "extra": {
                        "format": "openconsult_fault_codes_h",
                        "file": rel_h,
                        "cpp_file": rel_cpp,
                        "enum": enum_name,
                        "humanized": human,
                        "id": num,
                        "id_hex": f"0x{num:02X}",
                        "name": names.get(enum_name),
                        "has_description": bool(desc),
                    },
                }
            )
        if rows:
            batch.add_rows("dtcs", rows, source=rel_h, license=lic, confidence=CONF)
        batch.add_source(
            rel_h,
            kind="openconsult_fault_codes_h",
            title="openconsult Consult-I FaultCode enum",
            license=lic,
            confidence=CONF,
            records=len(rows),
        )
        if rel_cpp:
            batch.add_source(
                rel_cpp,
                kind="openconsult_fault_codes_cpp",
                title="openconsult Consult-I fault code names/descriptions",
                license=lic,
                confidence=CONF,
                records=0,
            )
        st["dtcs"] = len(rows)

    # --- RegisterIds + EngineParameter -> dids_pids ------------------------
    if ep_cpp.is_file() and ep_h.is_file():
        rel_cpp = _rel_data(data_root, ep_cpp)
        rel_h = _rel_data(data_root, ep_h)
        rel_int = _rel_data(data_root, ep_int) if ep_int.is_file() else None
        cpp_text = _read_text(ep_cpp)
        h_text = _read_text(ep_h)
        used: set[str] = set()

        # RegisterIds enum
        reg_m = re.search(r"enum\s+class\s+RegisterIds\s*:[^{]*\{(.*?)\};", cpp_text, re.S)
        reg_entries = re.findall(r"([A-Z][A-Z0-9_]*)\s*=\s*(0x[0-9A-Fa-f]+|\d+)", reg_m.group(1)) if reg_m else []
        reg_by_name: dict[str, int] = {}
        reg_rows: list[dict] = []
        for enum_name, raw_val in reg_entries:
            try:
                reg = int(raw_val, 0)
            except ValueError:
                continue
            if reg in reg_by_name.values():
                continue
            reg_by_name[enum_name] = reg
            ident = _unique_ident(f"CONSULT_REG_{reg:02X}", used)
            reg_rows.append(
                {
                    "kind": "consult_register",
                    "identifier": ident,
                    "name": _humanize(enum_name),
                    "description": _trunc(f"Consult-I register 0x{reg:02X} ({enum_name})", 500),
                    "brand": "nissan",
                    "scope": "nissan_consult1",
                    "header": f"5A{reg:02X}",
                    "aliases": [enum_name, f"0x{reg:02X}", f"{reg:02X}"],
                    "extra": {
                        "format": "openconsult_register_ids",
                        "file": rel_cpp,
                        "enum": enum_name,
                        "register": f"0x{reg:02X}",
                        "register_hex": f"{reg:02X}",
                        "id": reg,
                        "protocol": "consult1",
                    },
                }
            )
        if reg_rows:
            batch.add_rows("dids_pids", reg_rows, source=rel_cpp, license=lic, confidence=CONF)

        # EngineParameter enum + command/name/description/id maps
        par_m = re.search(r"enum\s+class\s+EngineParameter\s*\{(.*?)\};", h_text, re.S)
        params = re.findall(r"([A-Z][A-Z0-9_]*)\s*(?:=[^,}]+)?,", par_m.group(1)) if par_m else []
        id_map = _cpp_case_string_map(cpp_text, "engineParameterId(EngineParameter parameter)")
        name_map = _cpp_case_string_map(cpp_text, "engineParameterName(EngineParameter parameter)")
        desc_map = _cpp_case_string_map(cpp_text, "engineParameterDescription(EngineParameter parameter)")
        cmd_rx = re.compile(
            r"case\s+EngineParameter::([A-Z0-9_]+)\s*:\s*\n\s*return\s+registersToBytes\(\{([^}]*)\}\)\s*;"
        )
        cmd_map: dict[str, list[str]] = {}
        for m in cmd_rx.finditer(cpp_text):
            reg_names = re.findall(r"RegisterIds::([A-Z0-9_]+)", m.group(2))
            cmd_map[m.group(1)] = reg_names
        param_rows: list[dict] = []
        for enum_name in params:
            reg_names = cmd_map.get(enum_name, [])
            reg_vals = [reg_by_name.get(rn) for rn in reg_names]
            cmd_bytes = ""
            if reg_names and all(v is not None for v in reg_vals):
                cmd_bytes = "".join(f"5A{int(v):02X}" for v in reg_vals if v is not None)
            # decode unit hint from the human name's trailing parentheses
            disp = name_map.get(enum_name) or _humanize(enum_name)
            unit = None
            um = re.search(r"\(([^()]*)\)\s*$", disp)
            if um:
                unit = um.group(1).strip() or None
            ident = _unique_ident(f"CONSULT_PARAM_{enum_name}", used)
            description = desc_map.get(enum_name) or f"{_humanize(enum_name)} (Consult-I engine parameter)."
            extra = {
                "format": "openconsult_engine_parameters",
                "file": rel_cpp,
                "header_file": rel_h,
                "internal_header": rel_int,
                "enum": enum_name,
                "programmatic_id": id_map.get(enum_name),
                "command_bytes": cmd_bytes or None,
                "command": " ".join(cmd_bytes[i : i + 2] for i in range(0, len(cmd_bytes), 2)) if cmd_bytes else None,
                "register_names": reg_names,
                "registers": [f"0x{int(v):02X}" for v in reg_vals if v is not None],
                "protocol": "consult1",
            }
            param_rows.append(
                {
                    "kind": "consult_param",
                    "identifier": ident,
                    "name": _trunc(disp, 240),
                    "description": _trunc(description, 1200),
                    "brand": "nissan",
                    "scope": "nissan_consult1",
                    "header": cmd_bytes or None,
                    "unit": unit,
                    "aliases": [x for x in [enum_name, id_map.get(enum_name)] if x],
                    "extra": extra,
                }
            )
        if param_rows:
            batch.add_rows("dids_pids", param_rows, source=rel_h, license=lic, confidence=CONF)

        batch.add_source(
            rel_cpp,
            kind="openconsult_engine_parameters_cpp",
            title="openconsult Consult-I RegisterIds / engine parameters",
            license=lic,
            confidence=CONF,
            records=len(reg_rows),
        )
        batch.add_source(
            rel_h,
            kind="openconsult_engine_parameters_h",
            title="openconsult Consult-I EngineParameter enum",
            license=lic,
            confidence=CONF,
            records=len(param_rows),
        )
        if rel_int:
            batch.add_source(
                rel_int,
                kind="openconsult_engine_parameters_internal_h",
                title="openconsult Consult-I engine parameter internal API",
                license=lic,
                confidence=CONF,
                records=0,
            )
        st["registers"] = len(reg_rows)
        st["params"] = len(param_rows)
        st["dids"] = len(reg_rows) + len(param_rows)

    # optional license source record
    lic_path = base.parent.parent / "LICENSE"
    if lic_path.is_file():
        batch.add_source(
            _rel_data(data_root, lic_path),
            kind="license",
            title="openconsult GPL-3.0 license",
            license=lic,
            confidence=CONF,
            records=0,
        )

    st["elapsed_s"] = round(time.perf_counter() - t0, 2)
    batch.stats["openconsult"] = st


def _ingest_piconsult(batch: NormalizedBatch, data_root: Path) -> None:
    docs = data_root / "nissan/wp19_deep_hunt/PiConsult/Documentation"
    if not docs.is_dir():
        batch.stats["piconsult"] = {"present": False}
        return
    st = {"present": True, "manuals": 0}
    used: set[str] = set()
    for path in sorted(docs.glob("*.pdf")):
        rel = _rel_data(data_root, path)
        try:
            size = path.stat().st_size
        except OSError:
            size = 0
        fname = path.name
        base_ident = re.sub(r"[^A-Za-z0-9]+", "_", path.stem).strip("_").upper() or "CONSULT_PDF"
        ident = _unique_ident(base_ident, used)
        row = {
            "kind": "consult_manual_pdf",
            "identifier": ident,
            "title": fname,
            "path": rel,
            "chars": int(size),
            "keywords": {"brand": "nissan", "protocol": "consult1", "filename": fname},
            "content": (
                f"PDF metadata-only reference: {fname} ({size} bytes). "
                "Binary PDF content is not OCR-extracted or embedded; stored under gitignored data/."
            ),
            "brand": "nissan",
            "scope": "nissan_consult1",
            "extra": {"format": "pdf_metadata_only", "bytes": int(size), "filename": fname},
        }
        batch.add_row("manuals", row, source=rel, license=LIC_PICONSULT, confidence=CONF)
        batch.add_source(
            rel,
            kind="consult_manual_pdf",
            title=f"PiConsult documentation: {fname}",
            license=LIC_PICONSULT,
            confidence=CONF,
            records=1,
        )
        st["manuals"] += 1
    batch.stats["piconsult"] = st


def _split_md_row(line: str) -> list[str]:
    s = line.strip()
    if s.startswith("|"):
        s = s[1:]
    if s.endswith("|"):
        s = s[:-1]
    return [c.strip() for c in s.split("|")]


def _is_md_separator(cells: list[str]) -> bool:
    if not cells:
        return False
    saw_dash = False
    for c in cells:
        t = c.strip()
        if not t:
            continue
        if not re.fullmatch(r":?-{1,}:?", t):
            return False
        saw_dash = True
    return saw_dash


def _clean_md_cell(value: str) -> str:
    s = (value or "").strip()
    if s.startswith("`") and s.endswith("`") and len(s) >= 2:
        s = s[1:-1].strip()
    return s


def _ingest_qashqai(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "nissan/wp19_deep_hunt/nissan-qashqai-can-info"
    readme = base / "README.md"
    if not readme.is_file():
        batch.stats["qashqai"] = {"present": False}
        return
    t0 = time.perf_counter()
    rel = _rel_data(data_root, readme)
    text = _read_text(readme)
    lines = text.splitlines()
    used: set[str] = set()
    rows: list[dict] = []
    heading = ""
    i = 0
    total_hex_rows = 0
    unique_frames: set[str] = set()

    while i < len(lines):
        line = lines[i]
        stripped = line.strip()
        if re.match(r"^#{1,6}\s+", stripped):
            heading = stripped.lstrip("#").strip()
            i += 1
            continue
        if not stripped.startswith("|"):
            i += 1
            continue
        # Collect a contiguous markdown table.
        table_lines: list[str] = []
        while i < len(lines) and lines[i].strip().startswith("|"):
            table_lines.append(lines[i].strip())
            i += 1
        if len(table_lines) < 2:
            continue
        header_cells = [_clean_md_cell(c) for c in _split_md_row(table_lines[0])]
        start_idx = 1
        if _is_md_separator(_split_md_row(table_lines[1])):
            start_idx = 2
        header_low = [h.lower() for h in header_cells]

        def find_col(needles: tuple[str, ...], start: int = 1) -> int | None:
            for idx in range(start, len(header_low)):
                h = header_low[idx]
                for n in needles:
                    if n in h:
                        return idx
            return None

        meaning_idx = find_col(("meaning", "description", "name", "action", "function", "usage"))
        if meaning_idx is None:
            meaning_idx = find_col(("values", "captured value"))
        position_idx = find_col(("position",))
        format_idx = find_col(("format",))
        unit_idx = find_col(("unit",))
        captured_idx = find_col(("captured",))
        for tline in table_lines[start_idx:]:
            raw_cells = _split_md_row(tline)
            if not raw_cells:
                continue
            cells = [_clean_md_cell(c) for c in raw_cells]
            if len(cells) < 2 or all(not c for c in cells):
                continue
            first = cells[0].strip()
            if not re.fullmatch(r"[0-9A-Fa-f]{2,4}", first):
                continue
            total_hex_rows += 1
            # Find a meaningful text cell.
            meaning = ""
            if meaning_idx is not None and meaning_idx < len(cells):
                meaning = cells[meaning_idx]
            if not meaning or set(meaning) <= set("-: "):
                for j in range(1, len(cells)):
                    if position_idx is not None and j == position_idx:
                        continue
                    if captured_idx is not None and j == captured_idx:
                        continue
                    c = cells[j]
                    if c and not set(c) <= set("-: "):
                        meaning = c
                        break
            if not meaning:
                continue
            position = None
            if position_idx is not None and position_idx < len(cells) and cells[position_idx]:
                position = cells[position_idx]
            elif len(cells) > 1 and re.fullmatch(r"[A-H]\.[0-9]+(?:-[A-H]?\.[0-9]+)?", cells[1]):
                position = cells[1]
            fmt_val = None
            if format_idx is not None and format_idx < len(cells) and cells[format_idx]:
                fmt_val = cells[format_idx]
            unit_val = None
            if unit_idx is not None and unit_idx < len(cells) and cells[unit_idx]:
                unit_val = cells[unit_idx]
            if fmt_val is None and unit_val is not None and format_idx is None and unit_idx is not None:
                fmt_val = unit_val
            if unit_val is None and fmt_val is not None and "format" in (header_low[format_idx] if format_idx is not None and format_idx < len(header_low) else ""):
                unit_val = fmt_val
            captured = None
            if captured_idx is not None and captured_idx < len(cells) and cells[captured_idx]:
                captured = cells[captured_idx]
            meaning = _trunc(meaning, 600) or first
            fmt_val = _trunc(fmt_val, 300)
            unit_val = _trunc(unit_val, 200)
            position = _trunc(position, 120)
            captured = _trunc(captured, 300)
            row_idx = len(rows)
            base_ident = f"0x{first.upper()}:{_slug(meaning, 40) or 'signal'}:{row_idx:04d}"
            ident = _unique_ident(base_ident, used)
            unique_frames.add(first.upper())
            fields_json = {
                "frame": first.upper(),
                "position": position,
                "meaning": meaning,
                "format": fmt_val,
                "unit": unit_val,
                "section": heading,
                "captured": captured,
                "table_header": " | ".join(header_cells),
            }
            rows.append(
                {
                    "kind": "qashqai_can_signal",
                    "identifier": ident,
                    "name": _trunc(meaning, 240),
                    "bus": "CAN 500kbps",
                    "vehicle": "Qashqai J10",
                    "scope": "qashqai_j10",
                    "content": meaning,
                    "fields_json": fields_json,
                    "brand": "nissan",
                    "extra": {
                        "format": "qashqai_readme_can_table",
                        "file": rel,
                        "section": heading,
                        "frame": first.upper(),
                        "position": position,
                        "row_index": row_idx,
                    },
                }
            )

    if rows:
        batch.add_rows("can_messages", rows, source=rel, license=LIC_QASHQAI, confidence=CONF)
    batch.add_source(
        rel,
        kind="qashqai_can_info_readme",
        title="Nissan Qashqai J10 CAN bus data README",
        license=LIC_QASHQAI,
        confidence=CONF,
        records=len(rows),
        notes="Markdown CAN/PID tables parsed from README.md (reference only).",
    )

    # Optional key.md reference manual row
    key_md = base / "key.md"
    manual_rows = 0
    if key_md.is_file():
        krel = _rel_data(data_root, key_md)
        ktext = _read_text(key_md)
        krow = {
            "kind": "qashqai_key_reference",
            "identifier": "QASHQAI_KEY_MD",
            "title": "Nissan Qashqai J10 key / NATS 342-512 reference (key.md)",
            "path": krel,
            "chars": len(ktext),
            "keywords": {"brand": "nissan", "vehicle": "Qashqai J10"},
            "content": _trunc(ktext, 2000),
            "brand": "nissan",
            "scope": "qashqai_j10",
            "extra": {"format": "markdown_reference", "file": krel},
        }
        batch.add_row("manuals", krow, source=krel, license=LIC_QASHQAI, confidence=CONF)
        batch.add_source(
            krel,
            kind="qashqai_key_md_reference",
            title="Qashqai J10 key / NATS reference (key.md)",
            license=LIC_QASHQAI,
            confidence=CONF,
            records=1,
        )
        manual_rows += 1

    batch.stats["qashqai"] = {
        "present": True,
        "rows": len(rows),
        "hex_table_rows": total_hex_rows,
        "unique_frames": len(unique_frames),
        "manuals": manual_rows,
        "elapsed_s": round(time.perf_counter() - t0, 2),
    }


def _ingest_arduino(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "nissan/wp19_deep_hunt/Arduino-Nissan-Consult-Library"
    if not base.is_dir():
        batch.stats["arduino_consult"] = {"present": False}
        return
    t0 = time.perf_counter()
    lic = LIC_ARDUINO
    readme = base / "README"
    consult_h = base / "Consult.h"
    conv_cpp = base / "ConsultConversionFunctions.cpp"
    st: dict[str, Any] = {"present": True}
    used: set[str] = set()

    # --- Consult.h #defines -> dids_pids -----------------------------------
    define_rows: list[dict] = []
    rel_h = None
    if consult_h.is_file():
        rel_h = _rel_data(data_root, consult_h)
        h_text = _read_text(consult_h)
        for m in re.finditer(
            r"^\s*#define\s+(ECU_(?:COMMAND|REGISTER)_[A-Z0-9_]+)\s+(0x[0-9A-Fa-f]+|\d+)",
            h_text,
            re.M,
        ):
            name = m.group(1)
            try:
                val = int(m.group(2), 0)
            except ValueError:
                continue
            category = "command" if name.startswith("ECU_COMMAND_") else "register"
            ident = _unique_ident(f"ARDUINO_CONSULT_{name}", used)
            define_rows.append(
                {
                    "kind": "arduino_consult_define",
                    "identifier": ident,
                    "name": _humanize(name.replace("ECU_", "")),
                    "description": f"Arduino Nissan Consult constant {name} = 0x{val:02X} ({category})",
                    "brand": "nissan",
                    "scope": "arduino_consult_ref",
                    "header": f"5A{val:02X}" if category == "register" and name != "ECU_REGISTER_NULL" else None,
                    "aliases": [name, f"0x{val:02X}"],
                    "extra": {
                        "format": "arduino_consult_consult_h_define",
                        "file": rel_h,
                        "define": name,
                        "category": category,
                        "value": val,
                        "value_hex": f"0x{val:02X}",
                        "protocol": "consult1",
                    },
                }
            )
        if define_rows:
            batch.add_rows("dids_pids", define_rows, source=rel_h, license=lic, confidence=CONF)
        batch.add_source(
            rel_h,
            kind="arduino_consult_header",
            title="Arduino Nissan Consult Library Consult.h",
            license=lic,
            confidence=CONF,
            records=len(define_rows),
        )
        st["defines"] = len(define_rows)

    # --- ConsultConversionFunctions.cpp -> dids_pids -----------------------
    conv_rows: list[dict] = []
    rel_conv = None
    if conv_cpp.is_file():
        rel_conv = _rel_data(data_root, conv_cpp)
        c_text = _read_text(conv_cpp)
        for m in re.finditer(r"int\s+ConsultConversionFunctions::([A-Za-z0-9_]+)\s*\([^)]*\)\s*\{", c_text):
            func = m.group(1)
            _s, _e, body = _brace_body(c_text, m.end() - 1)
            ident = _unique_ident(f"ARDUINO_CONV_{func}", used)
            excerpt = _trunc(re.sub(r"\s+", " ", body).strip(), 600)
            conv_rows.append(
                {
                    "kind": "arduino_consult_conversion",
                    "identifier": ident,
                    "name": func,
                    "description": excerpt or f"Consult conversion function {func}",
                    "brand": "nissan",
                    "scope": "arduino_consult_ref",
                    "aliases": [f"ConsultConversionFunctions::{func}"],
                    "extra": {
                        "format": "arduino_consult_conversion_function",
                        "file": rel_conv,
                        "function": func,
                        "body_excerpt": excerpt,
                        "protocol": "consult1",
                    },
                }
            )
        if conv_rows:
            batch.add_rows("dids_pids", conv_rows, source=rel_conv, license=lic, confidence=CONF)
        batch.add_source(
            rel_conv,
            kind="arduino_consult_conversion_cpp",
            title="Arduino Nissan Consult Library conversion functions",
            license=lic,
            confidence=CONF,
            records=len(conv_rows),
        )
        st["conversions"] = len(conv_rows)

    # --- manuals reference row ---------------------------------------------
    if readme.is_file():
        rel_readme = _rel_data(data_root, readme)
        readme_text = _read_text(readme)
        files_list = sorted(
            p.name for p in base.iterdir() if p.is_file() and not p.name.startswith(".")
        )
        manual = {
            "kind": "consult_arduino_reference",
            "identifier": "ARDUINO_NISSAN_CONSULT_REFERENCE",
            "title": "Nissan Consult Arduino Library v1.0 reference",
            "path": rel_readme,
            "chars": len(readme_text),
            "keywords": {"brand": "nissan", "protocol": "consult1", "library": "Arduino-Nissan-Consult-Library"},
            "content": (
                "Nissan Consult Arduino Library v1.0 (GPL-2.0). Reference only: "
                f"files={', '.join(files_list)}; extracted {len(define_rows)} Consult #defines "
                f"and {len(conv_rows)} conversion functions into dids_pids."
            ),
            "brand": "nissan",
            "scope": "arduino_consult_ref",
            "extra": {
                "format": "arduino_consult_library_reference",
                "files": files_list,
                "license": "GPL-2.0",
                "defines": len(define_rows),
                "conversions": len(conv_rows),
            },
        }
        batch.add_row("manuals", manual, source=rel_readme, license=lic, confidence=CONF)
        batch.add_source(
            rel_readme,
            kind="arduino_consult_readme",
            title="Arduino Nissan Consult Library README",
            license=lic,
            confidence=CONF,
            records=1,
        )
        st["manuals"] = 1

    st["rows"] = len(define_rows) + len(conv_rows) + st.get("manuals", 0)
    st["elapsed_s"] = round(time.perf_counter() - t0, 2)
    batch.stats["arduino_consult"] = st


# ===========================================================================
# Entry point
# ===========================================================================
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    _ingest_ddt4all(batch, root)
    _ingest_zoeweb(batch, root)
    _ingest_renault_studio(batch, root)
    _ingest_ford(batch, root)
    _ingest_openconsult(batch, root)
    _ingest_piconsult(batch, root)
    _ingest_qashqai(batch, root)
    _ingest_arduino(batch, root)
    return batch


def _selftest(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows

    def all_rows(prefix: str | None = None, table: str | None = None) -> list[dict]:
        tables = [table] if table else list(rows.keys())
        out = []
        for t in tables:
            for r in rows.get(t, []):
                if prefix is None or str(r.get("source", "")).startswith(prefix):
                    out.append(r)
        return out

    # --- ddt4all -----------------------------------------------------------
    proxi = rows.get("proxi_coding", [])
    ddt_proxi = [r for r in proxi if r.get("source") == "data/ddt4all/ecu-json"]
    assert len(ddt_proxi) >= 5674, f"ddt4all proxi rows {len(ddt_proxi)} < 5674"
    corpus = [r for r in ddt_proxi if r.get("identifier") == "DDT4ALL_CORPUS_SUMMARY"]
    assert len(corpus) == 1, f"ddt4all corpus summary rows {len(corpus)} != 1"
    cextra = json.loads(corpus[0].get("extra") or "{}")
    cvals = json.loads(corpus[0].get("values_json") or "{}")
    assert int(cextra.get("write_requests", -1)) == 913313, f"corpus write_requests={cextra.get('write_requests')}"
    assert int(cextra.get("total_requests", -1)) == 4137982, f"corpus total_requests={cextra.get('total_requests')}"
    assert int(cextra.get("with_sendbyte_dataitems", -1)) == 871613, f"corpus with_sendbyte_dataitems={cextra.get('with_sendbyte_dataitems')}"
    assert int(cextra.get("files", -1)) == 5674, f"corpus files={cextra.get('files')}"
    assert int(cvals.get("write_requests", -1)) == 913313, "corpus values_json mismatch"
    ddt_brands = {r.get("brand") for r in ddt_proxi}
    for b in ("renault", "dacia", "nissan"):
        assert b in ddt_brands, f"ddt4all missing brand {b} (have {sorted(ddt_brands)})"
    # every file summary row has valid values_json
    for r in ddt_proxi[:50]:
        json.loads(r.get("values_json") or "{}")

    # --- zoeweb ------------------------------------------------------------
    zw_rows = all_rows("data/renault/wp19_deep_hunt/zoeweb/")
    assert len(zw_rows) >= 50000, f"zoeweb rows {len(zw_rows)} < 50000"
    zw_csv_sources = [
        k
        for k in batch.sources
        if k.startswith("data/renault/wp19_deep_hunt/zoeweb/assets/") and k.endswith(".csv")
    ]
    assert len(zw_csv_sources) == 169, f"zoeweb csv sources {len(zw_csv_sources)} != 169"
    zw_kinds = Counter(r.get("kind") for r in zw_rows)
    assert zw_kinds.get("zoeweb_read_field", 0) >= 50000, "zoeweb read fields < 50000"

    # --- Renault Studio ----------------------------------------------------
    rs_dtcs = all_rows(
        "data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/dtc_catalog.ts",
        "dtcs",
    )
    assert len(rs_dtcs) >= 147, f"Renault Studio dtcs {len(rs_dtcs)} < 147"
    rs_ecus = [r for r in all_rows(table="ecus") if r.get("source", "").endswith("ecu_definitions.json")]
    assert len(rs_ecus) == 8, f"Renault Studio ecus {len(rs_ecus)} != 8"
    rs_dids = [r for r in all_rows(table="dids_pids") if r.get("kind") == "renault_studio_did"]
    assert len(rs_dids) == 69, f"Renault Studio dids {len(rs_dids)} != 69"
    rs_routines = [r for r in all_rows(table="routines") if r.get("kind") == "renault_studio_routine"]
    assert len(rs_routines) == 7, f"Renault Studio routines {len(rs_routines)} != 7"

    # --- Ford openRS / FocusIPCCtrl ---------------------------------------
    ford_dids = all_rows(table="dids_pids")
    forscan_rows = [r for r in ford_dids if r.get("kind") == "forscan_pid"]
    assert len(forscan_rows) >= 1148, f"forscan_pid rows {len(forscan_rows)} < 1148"
    assert len(forscan_rows) == 1148, f"forscan_pid rows {len(forscan_rows)} != 1148"
    combined_rows = [r for r in ford_dids if r.get("kind") == "openrs_combined_pid"]
    assert len(combined_rows) == 217, f"openrs_combined_pid rows {len(combined_rows)} != 217"
    openrs_dtcs = [
        r for r in rows.get("dtcs", []) if r.get("source", "").endswith("openRS_/android/app/src/main/res/raw/dtc_database.json")
    ]
    assert len(openrs_dtcs) >= 873, f"openRS dtcs {len(openrs_dtcs)} < 873"
    focus_rows = [
        r
        for r in rows.get("can_messages", [])
        if r.get("source", "").endswith("FocusIPCCtrl/can_sym.h")
    ]
    assert len(focus_rows) >= 19, f"FocusIPCCtrl can_messages {len(focus_rows)} < 19"

    # --- Nissan openconsult / PiConsult / Qashqai / Arduino ---------------
    oc_dtcs = all_rows("data/nissan/wp19_deep_hunt/openconsult/", "dtcs")
    assert len(oc_dtcs) >= 67, f"openconsult dtcs {len(oc_dtcs)} < 67"
    oc_dids = all_rows("data/nissan/wp19_deep_hunt/openconsult/", "dids_pids")
    assert len(oc_dids) >= 50, f"openconsult dids {len(oc_dids)} < 50"
    oc_regs = [r for r in oc_dids if r.get("kind") == "consult_register"]
    oc_params = [r for r in oc_dids if r.get("kind") == "consult_param"]
    assert oc_regs and oc_params, "openconsult registers/params missing"

    pi_manuals = all_rows("data/nissan/wp19_deep_hunt/PiConsult/Documentation/", "manuals")
    assert len(pi_manuals) >= 5, f"PiConsult manuals {len(pi_manuals)} < 5"

    qq_rows = [
        r
        for r in rows.get("can_messages", [])
        if r.get("source", "").endswith("nissan-qashqai-can-info/README.md")
    ]
    assert len(qq_rows) >= 50, f"qashqai can_messages {len(qq_rows)} < 50"

    ard_rows = all_rows("data/nissan/wp19_deep_hunt/Arduino-Nissan-Consult-Library/")
    assert len(ard_rows) >= 1, "Arduino-Nissan-Consult-Library rows < 1"

    # --- provenance invariants ---------------------------------------------
    for table, trs in rows.items():
        for r in trs:
            src = r.get("source")
            assert src, f"{table} row missing source"
            assert src in batch.sources, f"{table} row source not registered: {src}"
            assert r.get("license"), f"{table} row missing license: {src}"
            assert r.get("confidence") == CONF, f"{table} row bad confidence: {src}"
            assert r.get("vehicle_verified") == 0, f"{table} row vehicle_verified != 0: {src}"
    for key in batch.sources:
        assert (ROOT / key).exists(), f"registered source does not exist: {key}"

    print(
        "  ddt4all proxi rows={} brands={} total_requests={} write_requests={} with_items={} files={}".format(
            len(ddt_proxi),
            dict(Counter(r.get("brand") for r in ddt_proxi)),
            cextra.get("total_requests"),
            cextra.get("write_requests"),
            cextra.get("with_sendbyte_dataitems"),
            cextra.get("files"),
        )
    )
    print(
        "  zoeweb rows={} csv_sources={} kinds={}".format(
            len(zw_rows), len(zw_csv_sources), dict(zw_kinds)
        )
    )
    print(
        "  renault_studio dtcs={} ecus={} dids={} routines={}".format(
            len(rs_dtcs), len(rs_ecus), len(rs_dids), len(rs_routines)
        )
    )
    print(
        "  ford forscan_pid={} combined_pid={} dtcs={} focus_frames={}".format(
            len(forscan_rows), len(combined_rows), len(openrs_dtcs), len(focus_rows)
        )
    )
    print(
        "  nissan openconsult dtcs={} dids={} (regs={}, params={}) piconsult_manuals={} qashqai_rows={} arduino_rows={}".format(
            len(oc_dtcs), len(oc_dids), len(oc_regs), len(oc_params), len(pi_manuals), len(qq_rows), len(ard_rows)
        )
    )


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        raise SystemExit(selftest_cli(ingest, MODULE, _selftest))
    print("ren_ford_nissan_wp19b: use --selftest")
