#!/usr/bin/env python3
"""WP18-B Global/EV explicit ingestors + generic Auto-Sniffer.

Owned module: ``tools/ingestors/global_ev_auto.py``.

Exposes:
    ingest(data_root=None) -> NormalizedBatch
    auto_sniff_dataset(dataset_dir, data_root=None) -> NormalizedBatch

Explicit high-value corpora:
  * data/global/css-vehicle-can-dbc-files (vehicle manifests, UDS requests, DBCs)
  * data/ev/ovms-vehicles (C++ poll_pid_t tables)
  * data/ev/evdash (Car*.cpp UDS commands / ATSH headers)
  * data/ev/byd-pid-list (README markdown UDS PID table)
  * data/ev/mg-ev-obd-pid (Torque CSV, unlinked ZS_EV 104 PID file)
  * data/global/provrb-obdium/backend/data/model-pids.sqlite (read-only URI)
  * data/ddt4all/ecu-json (lightweight manifest headers, 5674 files)

Plus a stdlib-only format Auto-Sniffer used for the remaining local folders and
reusable by tools/sync_data.py for newly added datasets.  No writes to data/,
no network, no execution of discovered scripts/binaries, stdlib only.
"""

from __future__ import annotations

import argparse
import csv
import html as _html
import io
import json
import os
import re
import sqlite3
import sys
import tempfile
import time
import urllib.parse
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        ROOT,
        clean_text,
        json_compact,
        normalize_row,
        resolve_data_root,
    )
except Exception:  # pragma: no cover - direct script import
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        ROOT,
        clean_text,
        json_compact,
        normalize_row,
        resolve_data_root,
    )

MODULE = "global_ev_auto"
CONF = "imported_unverified"

# ---------------------------------------------------------------------------
# Generic helpers
# ---------------------------------------------------------------------------

GENERIC_BRANDS = {
    "", "generic", "generic/pt", "other", "unknown", "dtcp", "universal",
    "obd", "obd2", "obdii", "standard", "all",
}

BRAND_ALIASES = {
    "vw": "volkswagen",
    "v w": "volkswagen",
    "alfa romeo": "alfaromeo",
    "alfa": "alfaromeo",
    "mercedes benz": "mercedes",
    "mercedes-benz": "mercedes",
    "mercedesbenz": "mercedes",
    "chevy": "chevrolet",
    "chevorlet": "chevrolet",
    "rolls royce": "rollsroyce",
    "aston martin": "astonmartin",
    "land rover": "landrover",
    "land-rover": "landrover",
    "range rover": "landrover",
    "great wall": "greatwall",
    "vauxhallopel": "opel",
    "vauxhall opel": "opel",
    "gm": "gm",
}

# token -> canonical normalized brand (no separator, matches build_unified_sqlite.norm_brand)
BRAND_TOKENS = {
    "abarth": "abarth", "acura": "acura", "aiways": "aiways", "alfa": "alfaromeo",
    "alfaromeo": "alfaromeo", "alpine": "alpine", "astonmartin": "astonmartin",
    "audi": "audi", "bentley": "bentley", "bmw": "bmw", "buick": "buick",
    "byd": "byd", "cadillac": "cadillac", "changan": "changan", "chery": "chery",
    "chevrolet": "chevrolet", "chevroletvolt": "chevrolet", "chevy": "chevrolet",
    "chrysler": "chrysler", "citroen": "citroen", "cupra": "cupra", "dacia": "dacia",
    "daewoo": "daewoo", "daihatsu": "daihatsu", "datsun": "datsun", "dodge": "dodge",
    "ds": "ds", "fiat": "fiat", "ford": "ford", "geely": "geely", "genesis": "genesis",
    "gmc": "gmc", "greatwall": "greatwall", "gwm": "gwm", "haval": "haval",
    "honda": "honda", "hongqi": "hongqi", "hyundai": "hyundai", "infiniti": "infiniti",
    "isuzu": "isuzu", "iveco": "iveco", "jaguar": "jaguar", "jaecoo": "jaecoo",
    "jeep": "jeep", "kia": "kia", "lada": "lada", "lancia": "lancia",
    "landrover": "landrover", "leapmotor": "leapmotor", "lexus": "lexus",
    "lincoln": "lincoln", "lotus": "lotus", "lucid": "lucid", "lynkco": "lynkco",
    "mahindra": "mahindra", "maserati": "maserati", "maxus": "maxus", "mazda": "mazda",
    "mercedes": "mercedes", "mercedesbenz": "mercedes", "mg": "mg", "mini": "mini",
    "mitsubishi": "mitsubishi", "nio": "nio", "nissan": "nissan", "omoda": "omoda",
    "opel": "opel", "ora": "ora", "peugeot": "peugeot", "polestar": "polestar",
    "porsche": "porsche", "ram": "ram", "renault": "renault", "rivian": "rivian",
    "rollsroyce": "rollsroyce", "rover": "rover", "saab": "saab", "seat": "seat",
    "skoda": "skoda", "smart": "smart", "ssangyong": "ssangyong", "subaru": "subaru",
    "suzuki": "suzuki", "tata": "tata", "tesla": "tesla", "toyota": "toyota",
    "vauxhall": "vauxhall", "volkswagen": "volkswagen", "volvo": "volvo",
    "vw": "volkswagen", "xiaomi": "xiaomi", "xpeng": "xpeng", "zeekr": "zeekr",
    "zeva": "zeva", "energica": "energica", "niu": "niu",
    # WP33 brand-token fixes: model/family tokens that were falling back to
    # generic or to a parent path brand (Holden OBDb, MG4/MG5 Torque CSVs,
    # Mazda3 gist, HKMC EV PID JSONs, wiki page names).
    "holden": "holden", "mg4": "mg", "mg5": "mg", "mg3": "mg", "mg6": "mg",
    "mg7": "mg", "mazda3": "mazda", "hkmc": "hyundai", "ioniq": "hyundai",
    "ioniq5": "hyundai", "leaf": "nissan", "fiesta": "ford",
    "tiggo": "chery", "jaecoo": "jaecoo", "omoda": "omoda",
    "togg": "togg", "zeekr": "zeekr",
}

COMPOUND_REPLACEMENTS = [
    ("alfa romeo", "alfaromeo"), ("alfa-romeo", "alfaromeo"), ("alfa_romeo", "alfaromeo"),
    ("mercedes benz", "mercedesbenz"), ("mercedes-benz", "mercedesbenz"),
    ("mercedes_benz", "mercedesbenz"), ("land rover", "landrover"),
    ("land-rover", "landrover"), ("range rover", "landrover"),
    ("aston martin", "astonmartin"), ("aston-martin", "astonmartin"),
    ("rolls royce", "rollsroyce"), ("rolls-royce", "rollsroyce"),
    ("great wall", "greatwall"), ("great-wall", "greatwall"),
    ("vauxhall opel", "vauxhallopel"), ("vauxhall-opel", "vauxhallopel"),
    ("vauxhallopel", "vauxhallopel"), ("lynk co", "lynkco"),
]


def norm_brand(value: Any, default: str = "generic") -> str:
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
    if s in GENERIC_BRANDS:
        return default
    if s in BRAND_ALIASES:
        return BRAND_ALIASES[s]
    return s


def brand_from_text(*parts: Any, default: str = "generic") -> str:
    """Best-effort brand detection from path / filename / JSON family tokens."""
    text = " ".join(str(p) for p in parts if p is not None).lower()
    if not text.strip():
        return default
    for a, b in COMPOUND_REPLACEMENTS:
        if a in text:
            text = text.replace(a, b)
    tokens = re.findall(r"[a-z0-9]+", text)
    for tok in tokens:
        if tok in BRAND_TOKENS:
            return BRAND_TOKENS[tok]
    # camel-case concatenated names (e.g. "CarBmwI3", "VWID3")
    camel = re.sub(r"(?<=[a-z])(?=[A-Z0-9])", " ", " ".join(str(p) for p in parts if p is not None))
    for tok in re.findall(r"[a-z0-9]+", camel.lower()):
        if tok in BRAND_TOKENS:
            return BRAND_TOKENS[tok]
    if any(str(p).lower().startswith("vw") for p in parts if p is not None):
        return "volkswagen"
    return default


def canon_hex(value: Any) -> str:
    if value is None:
        return ""
    s = str(value).strip().upper()
    if s.startswith("0X"):
        s = s[2:]
    s = re.sub(r"[\s_]+", "", s)
    return s


def _src_key(path: Path, data_root: Path) -> str:
    """Repo-relative ``data/...`` source key without relying on common.rel_source fallback."""
    try:
        rel = path.resolve().relative_to(Path(data_root).resolve()).as_posix()
        return "data/" + rel
    except Exception:
        try:
            rel = path.resolve().relative_to(ROOT.resolve()).as_posix()
            return rel
        except Exception:
            return "data/" + path.name


def _dataset_key(path: Path, data_root: Path) -> str:
    try:
        return path.resolve().relative_to(Path(data_root).resolve()).as_posix()
    except Exception:
        return path.name


def _clean(value: Any, max_len: int | None = None) -> str | None:
    if value is None:
        return None
    if isinstance(value, (dict, list, tuple, set)):
        s = json_compact(value)
    else:
        s = str(value).strip()
    if not s:
        return None
    s = re.sub(r"\s+", " ", s)
    if max_len is not None and len(s) > max_len:
        s = s[: max_len - 3].rstrip() + "..."
    return s


def _safe_int(v: Any) -> int | None:
    if v is None:
        return None
    if isinstance(v, bool):
        return int(v)
    if isinstance(v, int):
        return v
    if isinstance(v, float) and v.is_integer():
        return int(v)
    s = str(v).strip()
    try:
        return int(s, 0)
    except Exception:
        try:
            return int(float(s))
        except Exception:
            return None


def _read_text(path: Path, max_bytes: int | None = None) -> str:
    with open(path, "rb") as fh:
        raw = fh.read() if max_bytes is None else fh.read(max_bytes)
    return raw.decode("utf-8-sig", errors="replace")


def _read_json(path: Path, max_bytes: int | None = None) -> Any:
    return json.loads(_read_text(path, max_bytes))


def _row_key(table: str, row: dict) -> tuple:
    if table == "dtcs":
        return (str(row.get("code", "")).upper(), str(row.get("brand", "generic")), str(row.get("scope", "")))
    if table == "dids_pids":
        return ("dids", str(row.get("kind", "")), str(row.get("identifier", "")), str(row.get("brand", "generic")), str(row.get("scope", "")))
    if table == "ecus":
        return ("ecus", str(row.get("kind", "")), str(row.get("identifier", "")), str(row.get("brand", "generic")), str(row.get("scope", "")))
    if table == "can_messages":
        return ("can", str(row.get("kind", "")), str(row.get("identifier", "")), str(row.get("scope", "")))
    if table == "manuals":
        return ("manuals", str(row.get("kind", "")), str(row.get("identifier", "")))
    if table == "proxi_coding":
        return ("proxi", str(row.get("kind", "")), str(row.get("identifier", "")), str(row.get("platform", "")), str(row.get("scope", "")))
    return (table, json_compact(row))


# ---------------------------------------------------------------------------
# Licence detection (local LICENSE/COPYING files; no network)
# ---------------------------------------------------------------------------

LICENSE_FILE_RE = re.compile(r"^(licen[cs]e|copying)([._-].*)?$", re.IGNORECASE)


def detect_license_text(text: str, filename: str = "") -> str:
    low = (text or "").lower()
    if "gnu affero general public license" in low:
        return "AGPL-3.0"
    if "gnu lesser general public license" in low:
        if "version 2.1" in low:
            return "LGPL-2.1"
        return "LGPL-3.0"
    if "gnu general public license" in low:
        if "version 3" in low:
            return "GPL-3.0"
        if "version 2" in low:
            return "GPL-2.0"
        return "GPL"
    if "apache license" in low and ("2.0" in low or "apache-2.0" in filename.lower()):
        return "Apache-2.0"
    if "attribution-sharealike 4.0" in low or "cc by-sa 4.0" in low or "cc-by-sa-4.0" in low:
        return "CC-BY-SA-4.0"
    if "attribution 4.0" in low or "cc by 4.0" in low or "cc-by-4.0" in low:
        return "CC-BY-4.0"
    if "cc0 1.0" in low:
        return "CC0-1.0"
    if "mozilla public license" in low:
        return "MPL-2.0"
    if "mit license" in low or "permission is hereby granted, free of charge" in low:
        return "MIT"
    if "redistribution and use in source and binary forms" in low:
        return "BSD-3-Clause"
    if "this is free and unencumbered software released into the public domain" in low:
        return "Unlicense"
    if "proprietary" in low and "license" in low:
        return "proprietary"
    # filename hints (e.g. LICENSE-MIT.txt with short text)
    fn = filename.lower()
    if "cc-by-sa" in fn:
        return "CC-BY-SA-4.0"
    if "apache" in fn:
        return "Apache-2.0"
    if "gpl-3" in fn:
        return "GPL-3.0"
    if "gpl-2" in fn:
        return "GPL-2.0"
    if "mit" in fn:
        return "MIT"
    return ""


class LicenseFinder:
    """Caches nearest LICENSE/COPYING detection while walking up from a file."""

    def __init__(self, stop_dir: Path | None = None):
        self.stop_dir = stop_dir.resolve() if stop_dir is not None else None
        self._dir_cache: dict[str, str] = {}

    def _license_dir(self, directory: Path) -> str:
        key = str(directory)
        if key in self._dir_cache:
            return self._dir_cache[key]
        candidates: list[tuple[int, str, Path]] = []
        try:
            entries = sorted(directory.iterdir(), key=lambda p: p.name.lower())
        except Exception:
            entries = []
        for p in entries:
            if not p.is_file():
                continue
            if not LICENSE_FILE_RE.match(p.name):
                continue
            # Prefer exact canonical LICENSE / COPYING names over side licenses.
            low = p.name.lower()
            rank = 0 if low in ("license", "license.md", "license.txt", "licence", "licence.md", "copying", "copying.md", "copying.txt") else 1
            candidates.append((rank, low, p))
        found = ""
        for _rank, _low, p in sorted(candidates, key=lambda x: (x[0], x[1])):
            try:
                with open(p, "rb") as fh:
                    head = fh.read(16000).decode("utf-8", errors="replace")
                found = detect_license_text(head, p.name)
            except Exception:
                found = ""
            if found:
                break
        self._dir_cache[key] = found
        return found

    def for_path(self, path: Path) -> str:
        cur = path.resolve().parent
        seen: set[str] = set()
        while True:
            key = str(cur)
            if key in seen:
                break
            seen.add(key)
            lic = self._license_dir(cur)
            if lic:
                return lic
            if self.stop_dir is not None and cur == self.stop_dir:
                break
            if cur.parent == cur:
                break
            cur = cur.parent
        return "unspecified"


# ---------------------------------------------------------------------------
# DBC parser (ISO 15765 / Vector DBC BO_, SG_, BA_ GenMsgCycleTime)
# ---------------------------------------------------------------------------

_DBC_BO_RE = re.compile(r"^\s*BO_\s+(\d+)\s+(\S+?)\s*:\s*(\d+)\s+(\S+)")
_DBC_SG_RE = re.compile(
    r'^\s*SG_\s+(\S+)\s*(.*?)\s*:\s*(\d+)\|(\d+)@([01])([+-])\s*'
    r'\(\s*([^,]*?)\s*,\s*([^)]*?)\s*\)\s*'
    r'\[\s*([^|]*?)\s*\|\s*([^\]]*?)\s*\]\s*"([^"]*)"\s*(.*)$'
)
_DBC_CYCLE_RE = re.compile(r'^\s*BA_\s+"GenMsgCycleTime"\s+BO_\s+(\d+)\s+(\d+)\s*;')


def parse_dbc_text(text: str) -> list[dict]:
    """Parse BO_ messages + SG_ signals into lightweight message dicts."""
    messages: list[dict] = []
    by_raw: dict[int, dict] = {}
    current: dict | None = None
    for line in text.splitlines():
        stripped = line.lstrip()
        if stripped.startswith("BO_ "):
            m = _DBC_BO_RE.match(line)
            if not m:
                current = None
                continue
            raw_id = int(m.group(1))
            ext = bool(raw_id & 0x80000000)
            can_id = raw_id & 0x1FFFFFFF if ext else raw_id & 0x7FF
            current = {
                "raw_id": raw_id,
                "extended": ext,
                "can_id": can_id,
                "name": m.group(2),
                "dlc": int(m.group(3)),
                "sender": m.group(4).strip(),
                "period_ms": None,
                "signals": [],
            }
            messages.append(current)
            by_raw.setdefault(raw_id, current)
        elif stripped.startswith("SG_ ") and current is not None:
            g = _DBC_SG_RE.match(line)
            if not g:
                continue
            mux = (g.group(2) or "").strip()
            receivers = [r.strip() for r in (g.group(12) or "").split(",") if r.strip() and r.strip() != "Vector__XXX"]
            sig = {
                "name": g.group(1),
                "start_bit": int(g.group(3)),
                "length": int(g.group(4)),
                "byte_order": "little" if g.group(5) == "1" else "big",
                "signed": g.group(6) == "-",
                "scale": g.group(7).strip(),
                "offset": g.group(8).strip(),
                "min": g.group(9).strip(),
                "max": g.group(10).strip(),
                "unit": g.group(11).strip(),
            }
            if mux:
                sig["mux"] = mux
            if receivers:
                sig["receivers"] = receivers
            current["signals"].append(sig)
        elif stripped.startswith("BA_ "):
            m = _DBC_CYCLE_RE.match(line)
            if m:
                raw = int(m.group(1))
                msg = by_raw.get(raw)
                if msg is not None and msg.get("period_ms") is None:
                    msg["period_ms"] = int(m.group(2))
    return messages


def _dbc_rows(messages: list[dict], *, fmt: str, file_rel: str, license_: str,
              tree: str | None = None) -> list[dict]:
    rows: list[dict] = []
    for m in messages:
        sigs = m["signals"]
        ext = m["extended"]
        ident = f"0X{m['can_id']:X}"
        sig_names = ", ".join(s["name"] for s in sigs[:8])
        content = f"{m['name']} ({m['sender']}) signals={len(sigs)}"
        if sig_names:
            content += ": " + sig_names + (" ..." if len(sigs) > 8 else "")
        fields = {
            "sender": m["sender"],
            "extended": ext,
            "signals": sigs,
        }
        extra = {
            "format": fmt,
            "file": file_rel,
            "raw_id": m["raw_id"],
            "license": license_,
        }
        if tree:
            extra["tree"] = tree
        rows.append({
            "kind": "dbc_message",
            "identifier": ident,
            "name": m["name"],
            "bus": "CAN",
            "dlc": str(m["dlc"]),
            "period_ms": str(m["period_ms"]) if m.get("period_ms") is not None else None,
            "content": _clean(content, 900),
            "fields_json": fields,
            "brand": None,  # filled by caller
            "vehicle": None,
            "scope": None,  # filled by caller
            "extra": extra,
        })
    return rows


# ---------------------------------------------------------------------------
# KCD XML parser (Kayak / SavvyCAN KCD CAN definitions)
# ---------------------------------------------------------------------------


def _local_tag(tag: str) -> str:
    if "}" in tag:
        return tag.rsplit("}", 1)[-1]
    return tag


def parse_kcd_text(text: str) -> list[dict]:
    root = ET.fromstring(text)
    doc_name = None
    doc_version = None
    messages: list[dict] = []
    for elem in root.iter():
        tag = _local_tag(elem.tag)
        if tag == "Document":
            doc_name = elem.attrib.get("name")
            doc_version = elem.attrib.get("version")
        elif tag == "Message":
            raw_id = elem.attrib.get("id", "")
            try:
                can_id = int(raw_id, 0)
            except Exception:
                continue
            # bus name from parent if available
            bus_name = None
            signals: list[dict] = []
            for child in elem.iter():
                if child is elem:
                    continue
                if _local_tag(child.tag) == "Signal":
                    attrs = child.attrib
                    sig: dict[str, Any] = {
                        "name": attrs.get("name", ""),
                        "offset": _safe_int(attrs.get("offset")) or 0,
                        "length": _safe_int(attrs.get("length")) or 1,
                    }
                    if attrs.get("endianess"):
                        sig["endianess"] = attrs.get("endianess")
                    if attrs.get("signed"):
                        sig["signed"] = attrs.get("signed")
                    for sub in child.iter():
                        if _local_tag(sub.tag) == "Value":
                            va = sub.attrib
                            for k_src, k_dst in (("slope", "scale"), ("intercept", "offset_value"), ("unit", "unit"), ("min", "min"), ("max", "max")):
                                if va.get(k_src) is not None:
                                    sig[k_dst] = va.get(k_src)
                            if va.get("type"):
                                sig["type"] = va.get("type")
                            vals = [x.attrib for x in sub if _local_tag(x.tag) == "LabelSet"]
                            if not vals:
                                labels = []
                                for lab in sub.iter():
                                    if _local_tag(lab.tag) in ("Label", "Value"):
                                        labels.append({k: v for k, v in lab.attrib.items()})
                                if labels:
                                    sig["labels"] = labels[:64]
                    signals.append(sig)
            messages.append({
                "can_id": can_id,
                "raw_id": raw_id,
                "name": elem.attrib.get("name") or f"msg_{can_id:X}",
                "dlc": elem.attrib.get("length"),
                "period_ms": elem.attrib.get("interval"),
                "signals": signals,
                "doc_name": doc_name,
                "doc_version": doc_version,
                "bus_name": bus_name,
            })
    return messages


# ---------------------------------------------------------------------------
# Small format parsers: LBL / XPL / ODX / Markdown / HTML
# ---------------------------------------------------------------------------

_LBL_LINE_RE = re.compile(r"^([0-9A-Fa-f]{2,6})\s*,\s*(\d+)\s*,\s*(.*)$")
_XPL_LINE_RE = re.compile(r"^Byte\s+([0-9A-Fa-f]+)\s+Bit\s+(\d+)\s+(.*)$")


def parse_lbl_text(text: str) -> list[dict]:
    rows: list[dict] = []
    seen: set[tuple[str, str]] = set()
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line or line.startswith(";"):
            continue
        if line.upper().startswith("REDIRECT") or line.upper().startswith("RECORD"):
            continue
        m = _LBL_LINE_RE.match(line)
        if not m:
            continue
        block = m.group(1).upper()
        field_idx = m.group(2)
        rest = m.group(3)
        try:
            parts = next(csv.reader([rest]))
        except Exception:
            parts = rest.split(",")
        parts = [p.strip() for p in parts if p is not None and p.strip()]
        if not parts:
            continue
        ident = f"{block}:{field_idx}"
        if ident in seen:
            # keep alternative label lines as distinct identifiers
            n = 2
            while f"{ident}#{n}" in seen:
                n += 1
            ident = f"{ident}#{n}"
        seen.add(ident)
        name = parts[0] if parts else ident
        desc = ", ".join(parts[1:]) if len(parts) > 1 else parts[0]
        rows.append({
            "kind": "lbl_field",
            "identifier": ident,
            "name": _clean(name, 200),
            "description": _clean(desc, 500),
            "unit": None,
            "formula": None,
            "extra": {"format": "vag_lbl", "block": block, "field": field_idx, "line": line[:600]},
        })
    return rows


def parse_xpl_text(text: str) -> list[dict]:
    rows: list[dict] = []
    seen: set[str] = set()
    for raw_line in text.splitlines():
        line = raw_line.rstrip("\r\n")
        m = _XPL_LINE_RE.match(line.strip())
        if not m:
            continue
        byte_txt = m.group(1)
        bit_txt = m.group(2)
        label = m.group(3).strip()
        if not label:
            continue
        try:
            byte_no = int(byte_txt, 10)
        except Exception:
            byte_no = int(byte_txt, 16)
        bit_no = int(bit_txt)
        ident = f"byte{byte_no:02d}:bit{bit_no}"
        if ident in seen:
            n = 2
            while f"{ident}#{n}" in seen:
                n += 1
            ident = f"{ident}#{n}"
        seen.add(ident)
        rows.append({
            "kind": "xpl_bit",
            "identifier": ident,
            "brand": "generic",
            "platform": None,
            "scope": None,
            "byte_index": byte_no,
            "bit_mask": f"0x{1 << bit_no:02X}",
            "feature": _clean(label, 300),
            "values_json": {"bit": bit_no, "byte": byte_no},
            "notes": _clean(line, 500),
            "extra": {"format": "vag_xpl", "line": _clean(line, 600)},
        })
    return rows


def parse_odx_text(text: str, max_symbols: int = 500) -> list[dict]:
    names: list[str] = []
    for m in re.finditer(r"<SHORT-NAME>\s*([^<]+?)\s*</SHORT-NAME>", text):
        v = _html.unescape(m.group(1)).strip()
        if v:
            names.append(v)
        if len(names) >= max_symbols:
            break
    seen: set[str] = set()
    rows: list[dict] = []
    for name in names:
        if name in seen:
            continue
        seen.add(name)
        rows.append({
            "kind": "odx_symbol",
            "identifier": name,
            "name": name,
            "scope": None,
            "protocol": "ODX",
            "extra": {"format": "odx_short_name"},
        })
    return rows


_MD_BOILERPLATE_RE = re.compile(
    r"^(readme|licen[cs]e|copying|changelog|changes|contributing|code[_-]of[_-]conduct|"
    r"security|authors|notice|todo|support|funding|pull[_-]request[_-]template|"
    r"issue[_-]template|mkdocs|requirements|setup|gemfile|makefile)([._-].*)?\.(md|markdown)$",
    re.IGNORECASE,
)


def _md_keywords(text: str) -> dict[str, int]:
    low = text.lower()
    terms = ("can", "dtc", "uds", "pid", "did", "obd", "ecu", "dpf", "coding", "service")
    return {t: low.count(t) for t in terms}


def parse_markdown_doc(text: str, *, max_content: int = 20000) -> dict:
    title = None
    for line in text.splitlines():
        m = re.match(r"^\s*#{1,3}\s+(.+?)\s*#*\s*$", line)
        if m:
            title = _clean(m.group(1), 200)
            break
    content = text[:max_content]
    return {
        "title": title,
        "chars": len(text),
        "keywords": _md_keywords(text[: max_content * 2]),
        "content": content,
    }


def _html_extract(html_text: str) -> tuple[str | None, str]:
    title = None
    m = re.search(r"(?is)<title[^>]*>(.*?)</title>", html_text)
    if m:
        title = _clean(_html.unescape(re.sub(r"<[^>]+>", " ", m.group(1))), 200)
    if not title:
        m = re.search(r"(?is)<h1[^>]*>(.*?)</h1>", html_text)
        if m:
            title = _clean(_html.unescape(re.sub(r"<[^>]+>", " ", m.group(1))), 200)
    body = re.sub(r"(?is)<(script|style|noscript|svg|canvas)[^>]*>.*?</\1>", " ", html_text)
    body = re.sub(r"(?is)<[^>]+>", " ", body)
    body = _html.unescape(body)
    body = re.sub(r"[ \t\r\f\v]+", " ", body)
    body = re.sub(r"\n\s*\n+", "\n", body)
    return title, body.strip()


# ---------------------------------------------------------------------------
# DTC parsers (JSON / CSV / TSV / TXT)
# ---------------------------------------------------------------------------

DTC_CODE_RE = re.compile(r"^[PBCU][0-9A-F]{4}$")


def is_dtc_code(value: Any) -> bool:
    if not isinstance(value, str):
        return False
    return bool(DTC_CODE_RE.match(value.strip().upper()))


def _dtc_desc_from_value(v: Any) -> str:
    if isinstance(v, str):
        return _clean(v, 1200) or ""
    if isinstance(v, dict):
        for k in ("description", "desc", "title", "name", "meaning", "text", "en", "definition"):
            if isinstance(v.get(k), str) and v[k].strip():
                return _clean(v[k], 1200) or ""
        # nested localization dict
        for k, val in v.items():
            if isinstance(val, str) and val.strip():
                return _clean(val, 1200) or ""
        return _clean(json_compact(v), 600) or ""
    if isinstance(v, list):
        return _clean("; ".join(str(x) for x in v[:4] if x is not None), 600) or ""
    return _clean(v, 600) or ""


def _add_dtc_pairs(out: list[tuple[str, str]], seen: set[str], code: Any, desc: Any) -> None:
    if not isinstance(code, str):
        return
    c = code.strip().upper()
    if c.startswith("0X"):
        c = c[2:]
    if not is_dtc_code(c) or c in seen:
        return
    seen.add(c)
    out.append((c, _dtc_desc_from_value(desc)))


def parse_dtc_json_obj(obj: Any) -> list[tuple[str, str]]:
    out: list[tuple[str, str]] = []
    seen: set[str] = set()

    def walk(node: Any, depth: int) -> None:
        if depth > 4 or node is None:
            return
        if isinstance(node, dict):
            # direct code -> description mapping entries
            matched_keys = 0
            for k, v in node.items():
                if is_dtc_code(k):
                    _add_dtc_pairs(out, seen, k, v)
                    matched_keys += 1
            if matched_keys:
                # recurse into container values only if they are not plain descriptions
                for k, v in node.items():
                    if not is_dtc_code(k) and isinstance(v, (dict, list)):
                        if isinstance(v, dict) and any(is_dtc_code(kk) for kk in v.keys()):
                            walk(v, depth + 1)
                return
            # pair-row dicts like {"P0100": "P0101", "desc(P0100)": "desc(P0101)"}
            if len(node) == 2 and all(isinstance(k, str) for k in node.keys()):
                code_keys = [k for k in node.keys() if is_dtc_code(k)]
                desc_keys = [k for k in node.keys() if k not in code_keys and len(k) > 6]
                if code_keys and desc_keys:
                    _add_dtc_pairs(out, seen, code_keys[0], desc_keys[0])
                    return
            # list-of-DTC object form
            code_val = None
            for ck in ("code", "dtc", "fault_code", "trouble_code", "p_code", "id"):
                if isinstance(node.get(ck), str) and is_dtc_code(node.get(ck)):
                    code_val = node.get(ck)
                    break
            if code_val is not None:
                desc = None
                for dk in ("description", "desc", "title", "name", "meaning", "message", "text"):
                    if node.get(dk) is not None:
                        desc = node.get(dk)
                        break
                _add_dtc_pairs(out, seen, code_val, desc if desc is not None else "")
                return
            # generic containers
            for k, v in node.items():
                if isinstance(v, (dict, list)):
                    walk(v, depth + 1)
        elif isinstance(node, list):
            for item in node:
                walk(item, depth + 1)

    walk(obj, 0)
    # Respect explicit "codes"/"dtcs" lists even when dict also has metadata keys
    if not out and isinstance(obj, dict):
        for key in ("dtcs", "codes", "fault_codes", "items", "data", "records", "results"):
            if key in obj:
                walk(obj[key], 1)
                if out:
                    break
    return out


def _split_csv_rows(text: str, delimiter: str | None = None) -> list[list[str]]:
    if delimiter is not None:
        return list(csv.reader(io.StringIO(text), delimiter=delimiter))
    # Sniff delimiter from first few non-empty lines
    sample = "\n".join([ln for ln in text.splitlines() if ln.strip()][:8])
    counts = {d: sample.count(d) for d in (",", "\t", ";")}
    delim = max(counts, key=lambda d: counts[d]) if max(counts.values(), default=0) > 0 else ","
    return list(csv.reader(io.StringIO(text), delimiter=delim))


def _norm_col(s: Any) -> str:
    return re.sub(r"[^a-z0-9]+", "", str(s or "").strip().strip('"').lower())


def parse_dtc_csv_text(text: str, delimiter: str | None = None) -> list[tuple[str, str]]:
    rows_raw = _split_csv_rows(text, delimiter)
    out: list[tuple[str, str]] = []
    seen: set[str] = set()
    if not rows_raw:
        return out
    # detect header row among first 15 non-empty rows
    header_idx = None
    code_col = desc_col = None
    code_names = {"code", "dtc", "dtccode", "faultcode", "troublecode", "pcode", "obdcode", "dtcno"}
    desc_names = {"description", "desc", "title", "meaning", "faultdescription", "namedescription", "name", "message", "text", "definition", "descripcion", "beschreibung"}
    for i, row in enumerate(rows_raw[:20]):
        if len(row) < 2:
            continue
        norm = [_norm_col(c) for c in row]
        ci = next((j for j, c in enumerate(norm) if c in code_names), None)
        di = next((j for j, c in enumerate(norm) if c in desc_names), None)
        if ci is not None and di is not None:
            header_idx = i
            code_col, desc_col = ci, di
            break
    if header_idx is not None:
        for row in rows_raw[header_idx + 1:]:
            if len(row) <= max(code_col, desc_col):
                continue
            code = row[code_col].strip()
            if is_dtc_code(code):
                _add_dtc_pairs(out, seen, code, row[desc_col])
        return out
    # headerless code,desc rows (possibly with preamble/section lines)
    for row in rows_raw:
        if len(row) < 2:
            continue
        code = row[0].strip()
        if is_dtc_code(code):
            _add_dtc_pairs(out, seen, code, row[1])
    return out


_DTC_TXT_RE = re.compile(
    r"^\s*([PBCU][0-9A-Fa-f]{4,5})\b\s*(?:[-:;,=|/]|\s{1,4})\s*(.+?)\s*$"
)


def parse_dtc_txt_text(text: str) -> list[tuple[str, str]]:
    out: list[tuple[str, str]] = []
    seen: set[str] = set()
    for line in text.splitlines():
        line = line.strip().lstrip("\ufeff")
        if not line or line.startswith(("#", ";", "//")):
            continue
        m = _DTC_TXT_RE.match(line)
        if not m:
            continue
        code = m.group(1)
        desc = m.group(2).strip()
        if is_dtc_code(code) and desc:
            _add_dtc_pairs(out, seen, code, desc)
    return out


# ---------------------------------------------------------------------------
# Torque / PID CSV & generic PID CSV parsers
# ---------------------------------------------------------------------------

TORQUE_HEADER_KEYS = {
    "name", "shortname", "modeandpid", "equation", "minvalue", "maxvalue",
    "units", "header", "startdiagnostic", "stopdiagnostic", "scale",
}


def parse_torque_text(text: str) -> tuple[list[dict], int, bool]:
    """Parse Torque-style CSV/TSV text. Returns (rows, total_data_rows, detected)."""
    lines = text.splitlines()
    header_idx = None
    delimiter = ","
    for i, line in enumerate(lines[:40]):
        if not line.strip() or line.lstrip().startswith("~"):
            continue
        if "modeandpid" in line.lower() or ("pid" in line.lower() and "equation" in line.lower()):
            counts = {d: line.count(d) for d in (",", "\t", ";")}
            delimiter = max(counts, key=lambda d: counts[d])
            header_idx = i
            break
    if header_idx is None:
        return [], 0, False
    reader = csv.reader(io.StringIO("\n".join(lines[header_idx:])), delimiter=delimiter)
    try:
        header = next(reader)
    except StopIteration:
        return [], 0, False
    norm_map: dict[str, int] = {}
    for j, h in enumerate(header):
        norm_map[_norm_col(h)] = j

    def col(row: list[str], *names: str) -> str | None:
        for n in names:
            idx = norm_map.get(_norm_col(n))
            if idx is not None and idx < len(row):
                v = row[idx].strip().strip('"')
                if v != "":
                    return v
        return None

    if not (("modeandpid" in norm_map) or ("pid" in norm_map) or ("command" in norm_map) or ("did" in norm_map)):
        return [], 0, False
    if not (("name" in norm_map) or ("pidname" in norm_map) or ("parameter" in norm_map)):
        return [], 0, False

    rows: list[dict] = []
    total = 0
    for raw_row in reader:
        if not raw_row or all(not c.strip() for c in raw_row):
            continue
        if raw_row[0].lstrip().startswith("~") or raw_row[0].lstrip().startswith("#"):
            continue
        name = col(raw_row, "Name", "PIDName", "Parameter")
        pid_raw = col(raw_row, "ModeAndPID", "PID", "Command", "DID", "OBD PID")
        equation = col(raw_row, "Equation", "Formula", "Expression")
        shortname = col(raw_row, "ShortName", "Short")
        if not name and not pid_raw:
            continue
        total += 1
        if not name:
            name = pid_raw or shortname or "unknown"
        pid = canon_hex(pid_raw) if pid_raw else ""
        if pid:
            ident = pid
        else:
            ident = "CALC:" + re.sub(r"[^A-Za-z0-9_.-]+", "_", shortname or name)[:80]
        rows.append({
            "kind": "torque_pid",
            "identifier": ident,
            "name": _clean(name, 240),
            "description": _clean(shortname, 240),
            "header": col(raw_row, "Header", "CANHeader", "ECU"),
            "unit": col(raw_row, "Units", "Unit"),
            "formula": equation,
            "min_value": col(raw_row, "Min Value", "MinValue", "Min"),
            "max_value": col(raw_row, "Max Value", "MaxValue", "Max"),
            "aliases": [shortname] if shortname and shortname != name else [],
            "extra": {
                "format": "torque_pid_csv",
                "short_name": shortname,
                "scale": col(raw_row, "Scale"),
                "start_diagnostic": col(raw_row, "startDiagnostic"),
                "stop_diagnostic": col(raw_row, "stopDiagnostic"),
                "response": col(raw_row, "Response"),
                "name_de": col(raw_row, "Name DE"),
            },
        })
    return rows, total, True


def parse_signal_csv_text(text: str) -> tuple[list[dict], bool]:
    rows_raw = _split_csv_rows(text)
    if len(rows_raw) < 2:
        return [], False
    header = rows_raw[0]
    norm = [_norm_col(c) for c in header]
    idx = {c: i for i, c in enumerate(norm) if c}
    if "signal" not in idx or not ("formula" in idx or "equation" in idx or "unit" in idx):
        return [], False
    if not any(k in idx for k in ("requestid", "ecu", "read", "did", "responseid", "address")):
        return [], False

    def get(row: list[str], *names: str) -> str | None:
        for n in names:
            j = idx.get(_norm_col(n))
            if j is not None and j < len(row):
                v = row[j].strip()
                if v:
                    return v
        return None

    out: list[dict] = []
    for row in rows_raw[1:]:
        if not row or all(not c.strip() for c in row):
            continue
        signal = get(row, "signal", "name", "parameter")
        if not signal:
            continue
        ecu = get(row, "ecu", "module")
        req = get(row, "request_id", "requestid", "request", "did", "command")
        resp = get(row, "response_id", "responseid", "response")
        read = get(row, "read", "address", "command")
        ident = ":".join(x for x in (ecu, req or read, signal) if x)
        out.append({
            "kind": "signal_csv",
            "identifier": ident[:180],
            "name": _clean(signal, 240),
            "description": _clean(get(row, "comment", "notes", "description"), 500),
            "header": req or read,
            "ecu": ecu,
            "unit": get(row, "unit", "units"),
            "formula": get(row, "formula", "equation", "expression"),
            "extra": {
                "format": "signal_csv",
                "bits": get(row, "bits"),
                "values": get(row, "values"),
                "verified": get(row, "verified"),
                "request_id": req,
                "response_id": resp,
            },
        })
    return out, bool(out)


def parse_ecu_csv_text(text: str) -> tuple[list[dict], bool]:
    rows_raw = _split_csv_rows(text)
    if len(rows_raw) < 2:
        return [], False
    header = rows_raw[0]
    norm = [_norm_col(c) for c in header]
    idx = {c: i for i, c in enumerate(norm) if c}
    if not ("request" in idx and "response" in idx):
        return [], False
    if not any(k in idx for k in ("name", "nameen", "namede", "kind", "module")):
        return [], False
    if "modeandpid" in idx:
        return [], False

    def get(row: list[str], *names: str) -> str | None:
        for n in names:
            j = idx.get(_norm_col(n))
            if j is not None and j < len(row):
                v = row[j].strip()
                if v:
                    return v
        return None

    out: list[dict] = []
    seen: set[str] = set()
    for row in rows_raw[1:]:
        if not row or all(not c.strip() for c in row):
            continue
        req = canon_hex(get(row, "request"))
        if not req or req in seen:
            continue
        seen.add(req)
        name = get(row, "name_en", "nameen", "name", "name_de", "namede", "kind")
        out.append({
            "kind": "csv_ecu_address",
            "identifier": req,
            "name": _clean(name, 240),
            "brand": None,
            "scope": None,
            "tx_id": req,
            "rx_id": canon_hex(get(row, "response")) or None,
            "protocol": get(row, "bits"),
            "extra": {
                "format": "ecu_address_csv",
                "family": get(row, "family"),
                "kind": get(row, "kind"),
                "name_de": get(row, "name_de"),
                "name_en": get(row, "name_en"),
                "note": get(row, "note"),
                "scan": get(row, "scan"),
            },
        })
    return out, bool(out)


# ---------------------------------------------------------------------------
# OBDb / generic PID JSON parsers
# ---------------------------------------------------------------------------


def _obdb_fmt_num(value: Any) -> str:
    if isinstance(value, bool):
        return "1" if value else "0"
    if isinstance(value, (int, float)):
        if isinstance(value, float) and value.is_integer():
            return str(int(value))
        return repr(value) if isinstance(value, float) else str(value)
    return str(value)


def synthesize_obdb_formula(fmt: Any) -> str | None:
    """Synthesize a deterministic scaling/enum formula from an OBDb ``fmt``.

    Produces a readable expression capturing bit offset/length, signedness,
    mul/div/add scaling and any enum map summary. Returns ``None`` only when
    no format object exists.
    """
    if not isinstance(fmt, dict):
        return None
    if not fmt:
        return None
    bix = fmt.get("bix")
    ln = fmt.get("len")
    expr = "raw"
    if bix is not None or ln is not None:
        expr = f"bits(bix={bix if bix is not None else 0},len={ln if ln is not None else 1})"
    if fmt.get("signed"):
        expr = f"signed({expr})"
    if fmt.get("mul") is not None:
        expr = f"({expr} * {_obdb_fmt_num(fmt.get('mul'))})"
    if fmt.get("div") is not None:
        expr = f"({expr} / {_obdb_fmt_num(fmt.get('div'))})"
    if fmt.get("add") is not None:
        expr = f"({expr} + {_obdb_fmt_num(fmt.get('add'))})"
    if isinstance(fmt.get("map"), dict) and fmt.get("map"):
        expr = f"enum_map({json_compact(fmt.get('map'))}) on {expr}"
    # Always include min/max bounds in the formula text when supplied so the
    # scaling metadata is never silently dropped.
    bounds = []
    if fmt.get("min") is not None:
        bounds.append(f"min={_obdb_fmt_num(fmt.get('min'))}")
    if fmt.get("max") is not None:
        bounds.append(f"max={_obdb_fmt_num(fmt.get('max'))}")
    if bounds:
        expr = f"clamp({expr},{','.join(bounds)})"
    return expr


def parse_obdb_obj(obj: Any) -> list[dict]:
    """Parse OBDb signalset v3 object into ONE row per signal.

    Commands may contain multiple ``signals``; each signal gets its own
    dids_pids row with real formula/unit/min/max/enum metadata (previously
    multi-signal commands were squashed into one row with ``formula=None``).
    """
    if not isinstance(obj, dict):
        return []
    cmds = obj.get("commands")
    if not isinstance(cmds, list):
        return []
    if cmds and not any(isinstance(c, dict) and ("cmd" in c or "hdr" in c or "rax" in c) for c in cmds[:5]):
        return []
    rows: list[dict] = []
    used_cmd: Counter = Counter()
    for item in cmds:
        if not isinstance(item, dict):
            continue
        cmd = item.get("cmd")
        if isinstance(cmd, dict) and cmd:
            cmd_key = "+".join(
                f"{str(svc).strip().upper()}{re.sub(r'\\s+', '', str(payload)).upper()}"
                for svc, payload in sorted(cmd.items(), key=lambda kv: str(kv[0]))
            )
        elif item.get("svc") is not None and (item.get("did") is not None or item.get("pid") is not None):
            payload = item.get("did") if item.get("did") is not None else item.get("pid")
            cmd_key = f"{str(item.get('svc')).strip().upper()}{canon_hex(payload)}"
            cmd = {str(item.get("svc")).strip().upper(): str(payload)}
        else:
            continue
        hdr = canon_hex(item.get("hdr"))
        rax = canon_hex(item.get("rax")) if item.get("rax") is not None else None
        base_id = f"{hdr}:{cmd_key}" if hdr else cmd_key
        used_cmd[base_id] += 1
        cmd_instance = used_cmd[base_id]
        base_prefix = base_id if cmd_instance == 1 else f"{base_id}#{cmd_instance}"
        signals = item.get("signals")
        if not isinstance(signals, list):
            signals = []
        if not signals:
            # A command with no signal definitions still yields a command row
            # so topology/read-command metadata is not dropped.
            rows.append({
                "kind": "obdb_signal",
                "identifier": f"{base_prefix}:cmd",
                "name": f"{hdr or 'OBD'} {cmd_key}",
                "description": f"{hdr or 'OBD'} {cmd_key} command (no individual signals declared)",
                "header": hdr or None,
                "ecu": rax,
                "unit": None,
                "formula": "raw",
                "min_value": None,
                "max_value": None,
                "extra": {
                    "format": "obdb_signalset",
                    "cmd": cmd,
                    "signal_count": 0,
                    "command": cmd_key,
                },
            })
            continue
        sig_seen: Counter = Counter()
        for idx, s in enumerate(signals):
            if not isinstance(s, dict):
                continue
            fmt = s.get("fmt") if isinstance(s.get("fmt"), dict) else {}
            nm = s.get("name")
            if isinstance(nm, dict):
                nm = nm.get("en") or next((v for v in nm.values() if isinstance(v, str)), None)
            nm_s = _clean(nm, 240)
            sid = _clean(s.get("id"), 120)
            sig_key = sid or nm_s or f"sig{idx}"
            sig_seen[sig_key] += 1
            if sig_seen[sig_key] > 1:
                sig_key = f"{sig_key}#{sig_seen[sig_key]}"
            unit = _clean(s.get("unit"), 40) or (
                _clean(fmt.get("unit"), 40) if fmt.get("unit") else None
            )
            formula = synthesize_obdb_formula(fmt)
            if formula is None:
                formula = "raw"
            sig_extra: dict[str, Any] = {
                "format": "obdb_signal",
                "command": cmd_key,
                "cmd": cmd,
                "signal_index": idx,
                "signal_count": len(signals),
                "parent_command": base_prefix,
            }
            if sid:
                sig_extra["id"] = sid
            if s.get("path"):
                sig_extra["path"] = _clean(s.get("path"), 160)
            if fmt:
                sig_extra["fmt"] = {
                    k: fmt[k]
                    for k in ("len", "max", "min", "div", "mul", "add", "bix", "signed", "unit", "type")
                    if k in fmt and fmt[k] is not None
                }
                if isinstance(fmt.get("map"), dict) and fmt.get("map"):
                    sig_extra["enum"] = fmt.get("map")
                    sig_extra["map"] = fmt.get("map")
            for key in ("freq", "rax", "eax", "fcm1", "dbg", "filter", "dbgfilter"):
                if item.get(key) is not None:
                    sig_extra[key] = item.get(key)
            if item.get("svc") is not None:
                sig_extra["svc"] = item.get("svc")
                if item.get("did") is not None:
                    sig_extra["did"] = item.get("did")
                if isinstance(item.get("models"), list):
                    sig_extra["models"] = item.get("models")[:20]
            min_v = fmt.get("min")
            max_v = fmt.get("max")
            rows.append({
                "kind": "obdb_signal",
                "identifier": f"{base_prefix}:{sig_key}",
                "name": _clean(nm_s or sid or f"{hdr or 'OBD'} {cmd_key} #{idx}", 300),
                "description": _clean(
                    f"{hdr or 'OBD'} {cmd_key} signal {nm_s or sid or idx}"
                    + (f" ({len(signals)} signals)" if len(signals) > 1 else ""),
                    400,
                ),
                "header": hdr or None,
                "ecu": rax,
                "unit": unit,
                "formula": formula,
                "min_value": None if min_v is None else str(min_v),
                "max_value": None if max_v is None else str(max_v),
                "extra": sig_extra,
            })
    return rows

def parse_pid_json_obj(obj: Any) -> list[dict]:
    """Parse assorted PID JSON shapes (iternio, obd2-logger profiles, parhipov OBDb, esco, generic)."""
    rows: list[dict] = []
    used: Counter = Counter()

    def push(kind: str, identifier: str, **kw: Any) -> None:
        if not identifier:
            return
        ident = identifier
        used[(kind, ident)] += 1
        if used[(kind, ident)] > 1:
            ident = f"{ident}#{used[(kind, ident)]}"
        row = {
            "kind": kind,
            "identifier": ident,
            "name": kw.get("name"),
            "description": kw.get("description"),
            "header": kw.get("header"),
            "ecu": kw.get("ecu"),
            "unit": kw.get("unit"),
            "formula": kw.get("formula"),
            "min_value": kw.get("min_value"),
            "max_value": kw.get("max_value"),
            "extra": kw.get("extra") or {},
        }
        rows.append(row)

    def fmt_pid(mode: Any, payload: Any) -> str:
        m = canon_hex(mode)
        p = canon_hex(payload)
        return (m + p) if (m or p) else ""

    if not isinstance(obj, dict):
        return rows

    # 1) Iternio / EV-OBD-PID style: data_commands + {name: {equation, command, ecu, minValue, maxValue}}
    if "data_commands" in obj or any(
        isinstance(v, dict) and "command" in v and ("equation" in v or "formula" in v)
        for v in obj.values()
    ):
        has_iternio = False
        for key, val in obj.items():
            if key in ("init_commands", "data_commands", "obd_protocol"):
                continue
            if isinstance(val, dict) and (val.get("command") or val.get("pid")):
                cmd = canon_hex(val.get("command") or val.get("pid"))
                if not cmd:
                    continue
                has_iternio = True
                push(
                    "pid_json", cmd,
                    name=key,
                    description=val.get("title") or val.get("description") or key,
                    header=val.get("ecu") or val.get("header"),
                    ecu=val.get("ecu"),
                    unit=val.get("unit") or val.get("units"),
                    formula=val.get("equation") or val.get("formula"),
                    min_value=val.get("minValue") if val.get("minValue") is not None else val.get("min"),
                    max_value=val.get("maxValue") if val.get("maxValue") is not None else val.get("max"),
                    extra={"format": "iternio_ev_obd_pid_json", "data_commands": (obj.get("data_commands") or {}).get("command") if isinstance(obj.get("data_commands"), dict) else None, "raw": {k: v for k, v in val.items() if k not in ("equation", "formula")}},
                )
        if has_iternio:
            return rows

    # 2) OBD2-logger / profile style: {"pids": [{id, display_name, ecu, mode, pid, unit, formula, min, max}]}
    pids_list = obj.get("pids")
    if isinstance(pids_list, list):
        for p in pids_list:
            if not isinstance(p, dict):
                continue
            mode = p.get("mode") or p.get("service") or p.get("svc")
            payload = p.get("pid") if p.get("pid") is not None else (p.get("did") if p.get("did") is not None else p.get("command"))
            ident = fmt_pid(mode, payload) if payload is not None else canon_hex(p.get("command"))
            if not ident:
                continue
            name = p.get("display_name") or p.get("name") or p.get("id")
            push(
                "pid_json", ident,
                name=name,
                description=p.get("description") or p.get("category") or name,
                header=p.get("header") or p.get("ecu"),
                ecu=p.get("ecu"),
                unit=p.get("unit") or p.get("units"),
                formula=p.get("formula") or p.get("equation"),
                min_value=p.get("min") if p.get("min") is not None else p.get("minValue"),
                max_value=p.get("max") if p.get("max") is not None else p.get("maxValue"),
                extra={"format": "profile_pids_json", "id": p.get("id"), "category": p.get("category"), "mode": mode, "pid": payload},
            )

    # 3) parhipov converted OBDb commands: {"family":..., "commands": [{hdr, rsp, svc, did, signals:[...]}]}
    cmds = obj.get("commands")
    if isinstance(cmds, list) and not rows:
        for c in cmds:
            if not isinstance(c, dict):
                continue
            if isinstance(c.get("cmd"), dict):
                for svc_k, payload in sorted(c["cmd"].items(), key=lambda kv: str(kv[0])):
                    ident = f"{canon_hex(c.get('hdr'))}:{canon_hex(svc_k)}{canon_hex(payload)}"
                    sigs = c.get("signals") if isinstance(c.get("signals"), list) else []
                    names = [s.get("name") for s in sigs if isinstance(s, dict) and s.get("name")]
                    push("pid_json", ident, name=names[0] if names else ident, header=canon_hex(c.get("hdr")), ecu=canon_hex(c.get("rax")), extra={"format": "commands_json", "cmd": c.get("cmd"), "signals": sigs[:64]})
                continue
            svc = c.get("svc") or c.get("mode") or c.get("service")
            payload = c.get("did") if c.get("did") is not None else c.get("pid")
            if svc is not None and payload is not None:
                hdr = canon_hex(c.get("hdr") or c.get("header"))
                ident = f"{hdr}:{canon_hex(svc)}{canon_hex(payload)}"
            else:
                ident = canon_hex(c.get("command") or c.get("pid") or c.get("did"))
            if not ident:
                continue
            sigs = c.get("signals") if isinstance(c.get("signals"), list) else []
            names = []
            units = set()
            compact = []
            for s in sigs:
                if not isinstance(s, dict):
                    continue
                nm = s.get("name")
                if isinstance(nm, dict):
                    nm = nm.get("en") or next((v for v in nm.values() if isinstance(v, str)), None)
                nm_s = _clean(nm, 160)
                sid = _clean(s.get("id"), 160)
                if nm_s:
                    names.append(nm_s)
                elif sid:
                    names.append(sid)
                u = _clean(s.get("unit"), 40)
                if u:
                    units.add(u)
                compact.append({"id": sid, "name": nm_s, "unit": u, "fmt": s.get("fmt"), "group": s.get("group")})
            push(
                "pid_json", ident,
                name=names[0] if names else ident,
                description=", ".join(names[:4]) if len(names) > 1 else None,
                header=canon_hex(c.get("hdr") or c.get("header")) or None,
                ecu=canon_hex(c.get("rsp")) or canon_hex(c.get("rax")) or None,
                unit=next(iter(units)) if len(units) == 1 else None,
                formula=c.get("formula") or c.get("equation"),
                extra={"format": "obdb_commands_json", "svc": svc, "did": payload, "signals": compact, "signal_count": len(compact), "models": c.get("models")},
            )

    # 4) Esco EV OBD scanner schema 2: {"platform":..., "live": {...}, "ecus": [{id, request, response, dids:[...]}]}
    if "ecus" in obj and "live" in obj:
        ecu_map: dict[str, tuple[str | None, str | None]] = {}
        ecus = obj.get("ecus")
        if isinstance(ecus, list):
            for e in ecus:
                if not isinstance(e, dict):
                    continue
                eid = _clean(e.get("id"), 80)
                if eid:
                    ecu_map[eid] = (canon_hex(e.get("request")) or None, canon_hex(e.get("response")) or None)
                dids = e.get("dids")
                if isinstance(dids, list):
                    for d in dids:
                        if not isinstance(d, dict):
                            continue
                        did = canon_hex(d.get("did") or d.get("pid") or d.get("request"))
                        if not did:
                            continue
                        nm = d.get("name")
                        if isinstance(nm, dict):
                            nm = nm.get("en") or next((v for v in nm.values() if isinstance(v, str)), None)
                        push(
                            "pid_json", f"{eid or 'ecu'}:{did}",
                            name=_clean(nm, 240) or did,
                            description=_clean(d.get("notes"), 600),
                            header=canon_hex(e.get("request")) or None,
                            ecu=eid or canon_hex(e.get("response")),
                            unit=_clean(d.get("unit"), 40),
                            formula=_clean(d.get("expression") or d.get("formula"), 300),
                            extra={"format": "esco_ev_obd_json", "did": did, "confidence": d.get("confidence"), "source": d.get("source")},
                        )
        live = obj.get("live")
        if isinstance(live, dict):
            for key, val in live.items():
                if not isinstance(val, dict):
                    continue
                did = canon_hex(val.get("did") or val.get("pid") or val.get("command"))
                if not did:
                    continue
                eid = _clean(val.get("ecu"), 80)
                req_id, resp_id = ecu_map.get(eid or "", (None, None))
                push(
                    "pid_json", f"{eid or 'live'}:{did}",
                    name=key,
                    description=key,
                    header=req_id,
                    ecu=eid or resp_id,
                    unit=_clean(val.get("unit"), 40),
                    formula=_clean(val.get("expression") or val.get("formula"), 300),
                    min_value=val.get("min"),
                    max_value=val.get("max"),
                    extra={"format": "esco_ev_obd_live_json", "live_key": key, "did": did, "poll": val.get("poll")},
                )
        return rows

    # 5) Generic top-level PID/DID lists (e.g. {"dids": [...]}, {"signals": [...]}, {"commands": [...]})
    for container_key in ("dids", "commands", "signals", "pids", "parameters"):
        items = obj.get(container_key)
        if not isinstance(items, list):
            continue
        for it in items:
            if not isinstance(it, dict):
                continue
            payload = it.get("did") if it.get("did") is not None else (it.get("pid") if it.get("pid") is not None else it.get("command"))
            if payload is None:
                continue
            mode = it.get("mode") or it.get("service") or it.get("svc")
            ident = fmt_pid(mode, payload) if not (isinstance(payload, str) and len(canon_hex(payload)) > 6) else canon_hex(payload)
            if not ident:
                continue
            nm = it.get("name") or it.get("key") or it.get("id") or ident
            push(
                "pid_json", ident,
                name=_clean(nm, 240),
                description=_clean(it.get("description") or it.get("notes"), 500),
                header=canon_hex(it.get("header") or it.get("request_id") or it.get("request") or it.get("hdr")) or None,
                ecu=canon_hex(it.get("response_id") or it.get("response") or it.get("ecu")) or None,
                unit=_clean(it.get("unit") or it.get("units"), 40),
                formula=_clean(it.get("formula") or it.get("equation") or it.get("expression"), 300),
                min_value=it.get("min") if it.get("min") is not None else it.get("minValue"),
                max_value=it.get("max") if it.get("max") is not None else it.get("maxValue"),
                extra={"format": f"generic_json_{container_key}", "raw": {k: v for k, v in it.items() if isinstance(v, (str, int, float, bool)) or k in ("bits", "values")}},
            )
    return rows


# ---------------------------------------------------------------------------
# Lightweight YAML extractors (obd2core enhanced_pids & openleaf frames)
# ---------------------------------------------------------------------------


def parse_yaml_light(text: str) -> list[dict]:
    """Small regex-based YAML extractor for known PID profile schemas (stdlib only)."""
    rows: list[dict] = []
    # Pattern A: enhanced_pids list items with service_id/did/name/unit...
    lines = text.splitlines()
    in_enh = False
    item: dict[str, Any] | None = None
    enh_items: list[dict[str, Any]] = []

    def flush_item() -> None:
        nonlocal item
        if item is not None:
            enh_items.append(item)
            item = None

    for line in lines:
        if re.match(r"^enhanced_pids\s*:", line):
            in_enh = True
            continue
        if in_enh:
            if line and not line.startswith(" ") and not line.startswith("\t") and not line.startswith("#"):
                if not re.match(r"^enhanced_pids\s*:", line):
                    in_enh = False
                    flush_item()
                    continue
            m_item = re.match(r"^\s*-\s+([A-Za-z_][\w]*)\s*:\s*(.*)$", line)
            if m_item:
                flush_item()
                item = {m_item.group(1): m_item.group(2).strip().strip('"').strip("'")}
                continue
            m_kv = re.match(r"^\s+([A-Za-z_][\w]*)\s*:\s*(.*)$", line)
            if m_kv and item is not None:
                key, val = m_kv.group(1), m_kv.group(2).strip()
                if val and not val.startswith("!"):
                    item[key] = val.strip('"').strip("'")
    flush_item()
    for it in enh_items:
        svc = it.get("service_id") or it.get("service") or it.get("mode")
        did = it.get("did") or it.get("pid")
        if not svc or not did:
            continue
        ident = canon_hex(svc) + canon_hex(did)
        if not ident:
            continue
        rows.append({
            "kind": "yaml_pid",
            "identifier": ident,
            "name": _clean(it.get("name"), 240) or ident,
            "description": _clean(it.get("name"), 400),
            "unit": _clean(it.get("unit"), 40),
            "formula": None,
            "header": None,
            "ecu": it.get("module"),
            "extra": {"format": "yaml_enhanced_pids", "fields": it},
        })

    # Pattern B: openleaf leaf_pids: list of frames with signals list
    if "leaf_pids" in text and "signals" in text:
        frame: dict[str, Any] | None = None
        sig: dict[str, Any] | None = None
        frames: list[dict[str, Any]] = []
        in_lp = False
        in_sig_list = False
        for line in lines:
            if re.match(r"^leaf_pids\s*:", line):
                in_lp = True
                continue
            if not in_lp:
                continue
            if line and not line.startswith((" ", "\t")) and not line.startswith("#"):
                break
            m_frame = re.match(r"^\s{0,4}-\s+([A-Za-z_][\w]*)\s*:\s*(.*)$", line)
            if m_frame and m_frame.group(1) in ("name", "request_id"):
                if frame is not None:
                    frames.append(frame)
                frame = {m_frame.group(1): m_frame.group(2).strip().strip('"')}
                sig = None
                in_sig_list = False
                continue
            if frame is None:
                continue
            if re.match(r"^\s+signals\s*:", line):
                in_sig_list = True
                sig = None
                continue
            m_sig = re.match(r"^\s+-\s+([A-Za-z_][\w]*)\s*:\s*(.*)$", line)
            if m_sig and in_sig_list:
                if frame is not None:
                    if sig is not None:
                        frame.setdefault("signals", []).append(sig)
                    sig = {m_sig.group(1): m_sig.group(2).strip().strip('"')}
                continue
            m_kv = re.match(r"^\s+([A-Za-z_][\w]*)\s*:\s*(\S.*)$", line)
            if m_kv:
                key, val = m_kv.group(1), m_kv.group(2).strip().strip('"')
                if in_sig_list and sig is not None and key not in ("name", "request_id"):
                    sig[key] = val
                elif key in ("request_id", "response_id", "service", "data_identifier", "poll_interval_sec"):
                    frame[key] = val
        if frame is not None:
            if sig is not None:
                frame.setdefault("signals", []).append(sig)
            frames.append(frame)
        for fr in frames:
            svc = fr.get("service") or ""
            did = fr.get("data_identifier") or ""
            ident_base = canon_hex(svc) + canon_hex(did)
            req_id = canon_hex(fr.get("request_id"))
            resp_id = canon_hex(fr.get("response_id"))
            sigs = fr.get("signals") if isinstance(fr.get("signals"), list) else []
            if not sigs:
                if ident_base:
                    rows.append({
                        "kind": "yaml_pid", "identifier": ident_base,
                        "name": _clean(fr.get("name"), 200) or ident_base,
                        "description": _clean(fr.get("name"), 400),
                        "header": req_id or None, "ecu": resp_id or None,
                        "unit": None, "formula": None,
                        "extra": {"format": "yaml_leaf_pids", "frame": fr},
                    })
                continue
            for s in sigs:
                key = s.get("key") or s.get("name")
                if not key:
                    continue
                ident = f"{ident_base}:{key}" if ident_base else key
                scale = s.get("scale")
                rows.append({
                    "kind": "yaml_pid", "identifier": ident,
                    "name": _clean(key, 200),
                    "description": _clean(fr.get("name"), 400),
                    "header": req_id or None, "ecu": resp_id or None,
                    "unit": _clean(s.get("unit"), 40),
                    "formula": f"scale={scale}" if scale is not None else None,
                    "extra": {"format": "yaml_leaf_pids", "frame_name": fr.get("name"), "start_bit": s.get("start_bit"), "length": s.get("length"), "scale": scale},
                })
    return rows


# ---------------------------------------------------------------------------
# Plain-text AT command list parser (e.g. staged/gists Leaf PID snippets)
# ---------------------------------------------------------------------------


def parse_at_command_text(text: str) -> list[dict]:
    """Extract quoted ATSH headers + 21/22 UDS request commands from text snippets."""
    if "ATSH" not in text.upper():
        return []
    rows: list[dict] = []
    header = None
    line_comments: dict[int, str] = {}
    for idx, line in enumerate(text.splitlines()):
        if "//" in line:
            cm = line.split("//", 1)[1].strip()
            if cm:
                line_comments[idx] = cm
    for idx, line in enumerate(text.splitlines()):
        for m in re.finditer(r'"([^"\n]*)"', line):
            tok = m.group(1).strip().upper()
            if re.fullmatch(r"ATSH[0-9A-F]+", tok):
                header = tok
                continue
            if not re.fullmatch(r"2[12][0-9A-Fa-f]{2,7}", tok):
                continue
            cmd = tok
            # look for comment on same line or next non-empty comment line
            comment = None
            if "//" in line[m.end():]:
                comment = _clean(line[m.end():].split("//", 1)[1], 240)
            if not comment:
                for nxt in (idx + 1, idx + 2):
                    if nxt in line_comments:
                        comment = _clean(line_comments[nxt], 240)
                        break
            did = cmd[2:6] if len(cmd) >= 6 and cmd[:2] == "22" else cmd[2:]
            rows.append({
                "kind": "at_command_txt",
                "identifier": cmd,
                "name": _clean(comment, 240) or f"AT command {cmd}",
                "description": _clean(comment, 400) or f"Header {header or 'unknown'} UDS request {cmd}",
                "header": header,
                "ecu": header[4:] if header and header.startswith("ATSH") else header,
                "unit": None,
                "formula": None,
                "extra": {
                    "format": "at_command_txt",
                    "command": cmd,
                    "did": did,
                    "header": header,
                    "comment": comment,
                },
            })
    return rows


# ---------------------------------------------------------------------------
# Auto-Sniffer: single dataset folder
# ---------------------------------------------------------------------------

SKIP_WALK_DIRS = {".git", ".hg", ".svn", ".venv", "venv", "node_modules", "__pycache__", ".mypy_cache", ".pytest_cache", "target"}
JSON_SKIP_NAMES = {
    "package.json", "package-lock.json", "tsconfig.json", "jsconfig.json",
    "composer.json", ".eslintrc.json", "bower.json", "deno.json", "deno.lock",
    "manifest.json", "angular.json", "nx.json", "lerna.json",
}
MAX_JSON_BYTES = 12_000_000
MAX_DBC_BYTES = 12_000_000
MAX_TABLE_BYTES = 8_000_000
MAX_KCD_BYTES = 8_000_000
MAX_ODX_BYTES = 20_000_000
MAX_MD_BYTES = 800_000
MAX_HTML_BYTES = 3_000_000
MAX_YAML_BYTES = 2_000_000


def _raw_can_header(line: str) -> bool:
    low = line.lower()
    if "time stamp" in low and "id" in low and ("extended" in low or "d1" in low or "dir" in low):
        return True
    if re.search(r"\b(timestamp|time)\b.*\bid\b.*\b(len|dlc|d1|data)\b", low):
        return True
    return False


def _raw_can_sample(text: str) -> bool:
    checked = 0
    for line in text.splitlines():
        s = line.strip()
        if not s:
            continue
        checked += 1
        if checked == 1:
            if _raw_can_header(s):
                return True
        if re.match(r"^\d+(\.\d+)?\s+0x[0-9A-Fa-f]+\s*:", s):
            return True
        if re.match(r"^(\(\d+\.\d+\)\s+)?\S+\s+[0-9A-Fa-f]{3,8}#[0-9A-Fa-f]+", s):
            return True
        if checked >= 8:
            break
    return False


def auto_sniff_dataset(dataset_dir: Path | str, data_root: Path | str | None = None) -> NormalizedBatch:
    """Sniff a single dataset folder and return a NormalizedBatch.

    Reusable for new ``data/<brand>/<newsrc>`` folders and regression tests.
    Supports .dbc, OBDb/generic PID/DTC JSON, Torque/PID/DTC/signal CSV-TSV-TXT,
    .kcd, .odx, .lbl, .xpl, .md, .html and lightweight YAML PID profiles.
    """
    batch = NormalizedBatch(MODULE)
    ds = Path(dataset_dir)
    if not ds.is_absolute():
        candidates = []
        if data_root is not None:
            candidates.append(resolve_data_root(data_root) / ds)
        candidates.append(DEFAULT_DATA_ROOT / ds)
        candidates.append(ds)
        for c in candidates:
            if c.exists():
                ds = c
                break
    if not ds.exists() or not ds.is_dir():
        batch.stats["auto_missing"] = True
        batch.stats["dataset_dir"] = str(ds)
        return batch
    ds = ds.resolve()
    if data_root is not None:
        dr = resolve_data_root(data_root).resolve()
    else:
        default_dr = DEFAULT_DATA_ROOT.resolve()
        try:
            ds.relative_to(default_dr)
            dr = default_dr
        except Exception:
            dr = ds.parent
    try:
        dataset_rel = ds.relative_to(dr).as_posix()
    except Exception:
        dataset_rel = ds.name
    dataset_key = dataset_rel or ds.name
    lic_finder = LicenseFinder(stop_dir=ds)
    stats: dict[str, Any] = {
        "dataset": dataset_key,
        "files_seen": 0,
        "files_parsed": 0,
        "rows": 0,
        "skipped_huge": 0,
        "skipped_raw_log": 0,
        "skipped_unsupported": 0,
        "skipped_boilerplate": 0,
        "errors": 0,
        "by_table": {},
        "by_format": {},
    }
    batch.stats.update(stats)
    seen_keys: set[tuple] = set()
    quarantine_budget = 80

    def emit(table: str, row: dict, source: str, lic: str, fmt: str) -> bool:
        key = _row_key(table, row)
        if key in seen_keys:
            return False
        seen_keys.add(key)
        batch.add_row(table, row, source=source, license=lic, confidence=CONF)
        batch.stats["rows"] += 1
        batch.stats["by_table"][table] = batch.stats["by_table"].get(table, 0) + 1
        batch.stats["by_format"][fmt] = batch.stats["by_format"].get(fmt, 0) + 1
        return True

    def reg(path: Path, kind: str, title: str, lic: str, records: int) -> None:
        if records <= 0:
            return
        batch.add_source(_src_key(path, dr), kind=kind, title=title, license=lic, confidence=CONF, records=records)

    def quarantine(path: Path, reason: str) -> None:
        if len(batch.quarantined) >= quarantine_budget:
            return
        batch.add_quarantine(_src_key(path, dr), reason[:300])

    def rel_in_dataset(path: Path) -> str:
        try:
            return path.resolve().relative_to(ds).as_posix()
        except Exception:
            return path.name

    def brand_for_file(path: Path) -> str:
        parts: list[str] = [path.stem]
        try:
            rel_parents = list(path.resolve().parent.relative_to(ds).parts)
        except Exception:
            rel_parents = []
        parts.extend(reversed(rel_parents))
        parts.append(ds.name)
        if dataset_rel and "/" in dataset_rel:
            parts.append(dataset_rel.split("/", 1)[0])
        b = brand_from_text(*parts)
        if b != "generic":
            return b
        # fallback to dataset key tokens
        return brand_from_text(dataset_key.replace("/", " "))

    def handle_json(path: Path, text: str, lic: str, source: str) -> int:
        rel = rel_in_dataset(path)
        try:
            obj = json.loads(text)
        except Exception as exc:
            quarantine(path, f"json parse error: {exc}")
            return 0
        added = 0
        # OBDb signalset?
        obdb_rows = parse_obdb_obj(obj)
        if obdb_rows:
            # repo folder: .../<repo>/signalsets/v3/*.json ; or root file like nissan-leaf.json
            parts = rel.split("/")
            repo = None
            if "signalsets" in parts:
                idx = parts.index("signalsets")
                repo = parts[idx - 1] if idx > 0 else ds.name
            else:
                repo = path.stem
            brand = brand_from_text(*repo.replace("_", "-").split("-"))
            if brand == "generic":
                brand = brand_for_file(path)
            scope = f"obdb:{dataset_key}:{repo}"
            lic_file = lic
            # nearest LICENSE was resolved from the JSON path -> repo LICENSE preferred already
            for r in obdb_rows:
                r["brand"] = brand
                r["scope"] = scope
                ex = r.get("extra") if isinstance(r.get("extra"), dict) else {}
                ex["repo"] = repo
                ex["file"] = rel
                ex["obdb_dataset"] = dataset_key
                r["extra"] = ex
                if emit("dids_pids", r, source, lic_file, "obdb"):
                    added += 1
            reg(path, "auto_obdb_signalset", f"OBDb signalset {repo} ({path.name})", lic_file, added)
            return added
        # DTC JSON?
        dtc_pairs = parse_dtc_json_obj(obj)
        if len(dtc_pairs) >= 1:
            # avoid treating tiny metadata json as DTC accidentally; require >=2 or filename clue
            fname_low = path.name.lower()
            if len(dtc_pairs) >= 2 or any(w in fname_low for w in ("dtc", "code", "fault", "obd")):
                brand = brand_for_file(path)
                for code, desc in dtc_pairs:
                    row = {
                        "code": code,
                        "brand": brand,
                        "scope": dataset_key,
                        "title": desc or code,
                        "description": desc or None,
                        "extra": {"format": "dtc_json", "file": rel, "dataset": dataset_key},
                    }
                    if emit("dtcs", row, source, lic, "dtc_json"):
                        added += 1
                if added:
                    reg(path, "auto_dtc_json", f"DTC JSON {path.name}", lic, added)
                    return added
        # PID JSON?
        pid_rows = parse_pid_json_obj(obj)
        if pid_rows:
            brand = brand_for_file(path)
            # HKMC EV PID JSONs live under a shared renault/ staging folder;
            # prefer the hkmc directory/file tokens when present.
            rel_low = rel.lower()
            if "/hkmc/" in rel_low or path.stem.lower().startswith(("ioniq", "hkmc", "kona", "niro")):
                brand = "hyundai"
            # parhipov family field gives better brand
            if isinstance(obj, dict) and isinstance(obj.get("family"), str):
                b = brand_from_text(obj["family"])
                if b != "generic":
                    brand = b
            if isinstance(obj, dict) and isinstance(obj.get("profile_id"), str):
                b = brand_from_text(obj["profile_id"])
                if b != "generic":
                    brand = b
            if isinstance(obj, dict) and isinstance(obj.get("display_name"), str):
                b = brand_from_text(obj["display_name"], brand)
                if b != "generic":
                    brand = b
            scope = f"{dataset_key}:{path.stem}"
            for r in pid_rows:
                r["brand"] = brand
                r["scope"] = scope
                ex = r.get("extra") if isinstance(r.get("extra"), dict) else {}
                ex["file"] = rel
                ex["dataset"] = dataset_key
                r["extra"] = ex
                if emit("dids_pids", r, source, lic, "pid_json"):
                    added += 1
            if added:
                reg(path, "auto_pid_json", f"PID JSON {path.name}", lic, added)
            return added
        return 0

    def handle_table_text(path: Path, ext: str, text: str, lic: str, source: str) -> int:
        rel = rel_in_dataset(path)
        if _raw_can_sample(text):
            batch.stats["skipped_raw_log"] += 1
            return 0
        added = 0
        brand = brand_for_file(path)
        # DTC first (TSV/TXT/csv)
        if ext == ".csv":
            dtc_pairs = parse_dtc_csv_text(text, ",")
        elif ext == ".tsv":
            dtc_pairs = parse_dtc_csv_text(text, "\t")
        else:
            dtc_pairs = parse_dtc_txt_text(text)
        if dtc_pairs and len(dtc_pairs) >= 1:
            fname_low = path.name.lower()
            looks_like_dtc = len(dtc_pairs) >= 3 or any(w in fname_low for w in ("dtc", "code", "fault", "trouble"))
            if looks_like_dtc:
                # if Torque header also present, prefer torque below when ModeAndPID exists
                torque_rows, _t, is_torque = parse_torque_text(text) if ext in (".csv", ".tsv") else ([], 0, False)
                if not is_torque:
                    for code, desc in dtc_pairs:
                        row = {
                            "code": code,
                            "brand": brand,
                            "scope": dataset_key,
                            "title": desc or code,
                            "description": desc or None,
                            "extra": {"format": "dtc_table", "file": rel, "dataset": dataset_key},
                        }
                        if emit("dtcs", row, source, lic, "dtc_table"):
                            added += 1
                    if added:
                        reg(path, "auto_dtc_table", f"DTC table {path.name}", lic, added)
                        return added
        if ext in (".csv", ".tsv"):
            # Torque / PID CSV
            trows, total, is_torque = parse_torque_text(text)
            if is_torque and trows:
                base_scope = f"auto_torque:{dataset_key}:{path.stem}"
                used_scope_counts: Counter = Counter()
                for r in trows:
                    ident = r["identifier"]
                    used_scope_counts[ident] += 1
                    scope = base_scope if used_scope_counts[ident] == 1 else f"{base_scope}:{(r.get('description') or r.get('name') or 'pid')}#{used_scope_counts[ident]}"
                    guard = 0
                    while ("dids", "torque_pid", ident, brand, scope) in seen_keys:
                        guard += 1
                        scope = f"{base_scope}#{used_scope_counts[ident]}_{guard}"
                    r["brand"] = brand
                    r["scope"] = scope
                    ex = r.get("extra") if isinstance(r.get("extra"), dict) else {}
                    ex["file"] = rel
                    ex["dataset"] = dataset_key
                    r["extra"] = ex
                    if emit("dids_pids", r, source, lic, "torque_csv"):
                        added += 1
                if added:
                    reg(path, "auto_torque_csv", f"Torque PID CSV {path.name}", lic, added)
                    return added
            # Signal definition CSV
            srows, is_sig = parse_signal_csv_text(text)
            if is_sig and srows:
                scope = f"{dataset_key}:{path.stem}"
                for r in srows:
                    r["brand"] = brand
                    r["scope"] = scope
                    ex = r.get("extra") if isinstance(r.get("extra"), dict) else {}
                    ex["file"] = rel
                    ex["dataset"] = dataset_key
                    r["extra"] = ex
                    if emit("dids_pids", r, source, lic, "signal_csv"):
                        added += 1
                if added:
                    reg(path, "auto_signal_csv", f"Signal CSV {path.name}", lic, added)
                    return added
            # ECU address CSV
            erows, is_ecu = parse_ecu_csv_text(text)
            if is_ecu and erows:
                scope = f"{dataset_key}:{path.stem}"
                for r in erows:
                    r["brand"] = brand
                    r["scope"] = scope
                    ex = r.get("extra") if isinstance(r.get("extra"), dict) else {}
                    ex["file"] = rel
                    r["extra"] = ex
                    if emit("ecus", r, source, lic, "ecu_csv"):
                        added += 1
                if added:
                    reg(path, "auto_ecu_csv", f"ECU address CSV {path.name}", lic, added)
                    return added
        return 0

    def handle_yaml(path: Path, text: str, lic: str, source: str) -> int:
        rows = parse_yaml_light(text)
        if not rows:
            return 0
        brand = brand_for_file(path)
        scope = f"{dataset_key}:{path.stem}"
        rel = rel_in_dataset(path)
        added = 0
        for r in rows:
            r["brand"] = brand
            r["scope"] = scope
            ex = r.get("extra") if isinstance(r.get("extra"), dict) else {}
            ex["file"] = rel
            ex["dataset"] = dataset_key
            r["extra"] = ex
            if emit("dids_pids", r, source, lic, "yaml_pid"):
                added += 1
        if added:
            reg(path, "auto_yaml_pid", f"YAML PID profile {path.name}", lic, added)
        return added

    for dirpath, dirnames, filenames in os.walk(ds):
        dirnames[:] = sorted(
            d for d in dirnames
            if d not in SKIP_WALK_DIRS and not d.startswith(".")
        )
        for fn in sorted(filenames):
            if fn.startswith("."):
                continue
            path = Path(dirpath) / fn
            ext = path.suffix.lower()
            try:
                st = path.stat()
            except OSError:
                continue
            batch.stats["files_seen"] += 1
            try:
                if ext == ".dbc":
                    if st.st_size > MAX_DBC_BYTES:
                        batch.stats["skipped_huge"] += 1
                        continue
                    text = _read_text(path)
                    msgs = parse_dbc_text(text)
                    if not msgs:
                        if text.strip():
                            quarantine(path, "dbc: no BO_ messages parsed")
                        continue
                    lic = lic_finder.for_path(path)
                    source = _src_key(path, dr)
                    brand = brand_for_file(path)
                    rel = rel_in_dataset(path)
                    rel_noext = rel[:-4] if rel.lower().endswith(".dbc") else rel
                    scope_base = f"auto_dbc:{dataset_key}/{rel_noext}"
                    used: Counter = Counter()
                    added = 0
                    raw_rows = _dbc_rows(msgs, fmt="dbc", file_rel=rel, license_=lic)
                    for r in raw_rows:
                        ident = r["identifier"]
                        scope = scope_base
                        if (ident, scope) in used:
                            used[(ident, scope)] += 1
                            scope = f"{scope_base}#{used[(ident, scope)]}"
                        else:
                            used[(ident, scope)] = 1
                        r["brand"] = brand
                        r["vehicle"] = path.stem
                        r["scope"] = scope
                        r["extra"]["dataset"] = dataset_key
                        if emit("can_messages", r, source, lic, "dbc"):
                            added += 1
                    if added:
                        reg(path, "auto_dbc", f"DBC {path.name}", lic, added)
                        batch.stats["files_parsed"] += 1
                elif ext == ".json":
                    if fn.lower() in JSON_SKIP_NAMES:
                        batch.stats["skipped_unsupported"] += 1
                        continue
                    if st.st_size > MAX_JSON_BYTES:
                        batch.stats["skipped_huge"] += 1
                        continue
                    text = _read_text(path)
                    if "\x00" in text[:2000]:
                        batch.stats["skipped_unsupported"] += 1
                        continue
                    lic = lic_finder.for_path(path)
                    source = _src_key(path, dr)
                    added = handle_json(path, text, lic, source)
                    if added:
                        batch.stats["files_parsed"] += 1
                elif ext in (".csv", ".tsv", ".txt"):
                    if st.st_size > MAX_TABLE_BYTES:
                        batch.stats["skipped_huge"] += 1
                        continue
                    text = _read_text(path)
                    if "\x00" in text[:2000]:
                        batch.stats["skipped_unsupported"] += 1
                        continue
                    lic = lic_finder.for_path(path)
                    source = _src_key(path, dr)
                    added = handle_table_text(path, ext, text, lic, source)
                    if not added and ext == ".txt":
                        at_rows = parse_at_command_text(text)
                        if at_rows:
                            brand = brand_for_file(path)
                            rel = rel_in_dataset(path)
                            scope = f"{dataset_key}:{path.stem}"
                            used_at: Counter = Counter()
                            for r in at_rows:
                                base_ident = r["identifier"]
                                used_at[base_ident] += 1
                                if used_at[base_ident] > 1:
                                    r["identifier"] = f"{base_ident}#{used_at[base_ident]}"
                                r["brand"] = brand
                                r["scope"] = scope
                                ex = r.get("extra") if isinstance(r.get("extra"), dict) else {}
                                ex.update({"file": rel, "dataset": dataset_key})
                                r["extra"] = ex
                                if emit("dids_pids", r, source, lic, "at_command_txt"):
                                    added += 1
                            if added:
                                reg(path, "auto_at_command_txt", f"AT command notes {path.name}", lic, added)
                    if added:
                        batch.stats["files_parsed"] += 1
                elif ext == ".kcd":
                    if st.st_size > MAX_KCD_BYTES:
                        batch.stats["skipped_huge"] += 1
                        continue
                    text = _read_text(path)
                    try:
                        msgs = parse_kcd_text(text)
                    except Exception as exc:
                        quarantine(path, f"kcd XML parse error: {exc}")
                        batch.stats["errors"] += 1
                        continue
                    if not msgs:
                        continue
                    lic = lic_finder.for_path(path)
                    source = _src_key(path, dr)
                    brand = brand_for_file(path)
                    rel = rel_in_dataset(path)
                    scope_base = f"auto_kcd:{dataset_key}/{rel.rsplit('.', 1)[0]}"
                    used = Counter()
                    added = 0
                    for m in msgs:
                        ident = f"0X{m['can_id']:X}"
                        scope = scope_base
                        if (ident, scope) in used:
                            used[(ident, scope)] += 1
                            scope = f"{scope_base}#{used[(ident, scope)]}"
                        else:
                            used[(ident, scope)] = 1
                        sigs = m.get("signals") or []
                        names = ", ".join(s.get("name", "") for s in sigs[:8])
                        content = f"{m['name']} signals={len(sigs)}" + (f": {names}" if names else "")
                        row = {
                            "kind": "kcd_message",
                            "identifier": ident,
                            "name": m["name"],
                            "bus": "CAN",
                            "dlc": str(m["dlc"]) if m.get("dlc") is not None else None,
                            "period_ms": str(m["period_ms"]) if m.get("period_ms") is not None else None,
                            "content": _clean(content, 900),
                            "fields_json": {"signals": sigs, "document": m.get("doc_name"), "doc_version": m.get("doc_version")},
                            "brand": brand,
                            "vehicle": path.stem,
                            "scope": scope,
                            "extra": {"format": "kcd", "file": rel, "dataset": dataset_key, "raw_id": m.get("raw_id")},
                        }
                        if emit("can_messages", row, source, lic, "kcd"):
                            added += 1
                    if added:
                        reg(path, "auto_kcd", f"KCD CAN definition {path.name}", lic, added)
                        batch.stats["files_parsed"] += 1
                elif ext == ".odx":
                    if st.st_size > MAX_ODX_BYTES:
                        batch.stats["skipped_huge"] += 1
                        continue
                    text = _read_text(path)
                    rows = parse_odx_text(text)
                    if not rows:
                        continue
                    lic = lic_finder.for_path(path)
                    source = _src_key(path, dr)
                    brand = brand_for_file(path)
                    rel = rel_in_dataset(path)
                    scope = f"{dataset_key}:{path.stem}"
                    added = 0
                    for r in rows:
                        r["brand"] = brand
                        r["scope"] = scope
                        r["extra"] = {**(r.get("extra") or {}), "file": rel, "dataset": dataset_key}
                        if emit("ecus", r, source, lic, "odx"):
                            added += 1
                    if added:
                        reg(path, "auto_odx", f"ODX XML {path.name}", lic, added)
                        batch.stats["files_parsed"] += 1
                elif ext == ".lbl":
                    if st.st_size > MAX_TABLE_BYTES:
                        batch.stats["skipped_huge"] += 1
                        continue
                    text = _read_text(path)
                    rows = parse_lbl_text(text)
                    if not rows:
                        continue
                    lic = lic_finder.for_path(path)
                    source = _src_key(path, dr)
                    brand = brand_for_file(path)
                    rel = rel_in_dataset(path)
                    scope = f"{dataset_key}:{path.stem}"
                    added = 0
                    for r in rows:
                        r["brand"] = brand
                        r["scope"] = scope
                        r["extra"] = {**(r.get("extra") or {}), "file": rel, "dataset": dataset_key}
                        if emit("dids_pids", r, source, lic, "lbl"):
                            added += 1
                    if added:
                        reg(path, "auto_lbl", f"VAG label file {path.name}", lic, added)
                        batch.stats["files_parsed"] += 1
                elif ext == ".xpl":
                    if st.st_size > MAX_TABLE_BYTES:
                        batch.stats["skipped_huge"] += 1
                        continue
                    text = _read_text(path)
                    rows = parse_xpl_text(text)
                    if not rows:
                        continue
                    lic = lic_finder.for_path(path)
                    source = _src_key(path, dr)
                    brand = brand_for_file(path)
                    rel = rel_in_dataset(path)
                    scope = f"{dataset_key}:{path.stem}"
                    added = 0
                    for r in rows:
                        r["platform"] = path.stem
                        r["scope"] = scope
                        r["brand"] = brand
                        r["extra"] = {**(r.get("extra") or {}), "file": rel, "dataset": dataset_key}
                        if emit("proxi_coding", r, source, lic, "xpl"):
                            added += 1
                    if added:
                        reg(path, "auto_xpl", f"VAG XPL long coding {path.name}", lic, added)
                        batch.stats["files_parsed"] += 1
                elif ext in (".md", ".markdown"):
                    if _MD_BOILERPLATE_RE.match(fn):
                        batch.stats["skipped_boilerplate"] += 1
                        continue
                    if st.st_size > MAX_MD_BYTES:
                        batch.stats["skipped_huge"] += 1
                        continue
                    text = _read_text(path)
                    if len(text.strip()) < 40:
                        batch.stats["skipped_boilerplate"] += 1
                        continue
                    doc = parse_markdown_doc(text)
                    if not doc.get("content", "").strip():
                        continue
                    lic = lic_finder.for_path(path)
                    source = _src_key(path, dr)
                    brand = brand_for_file(path)
                    if brand == "generic":
                        brand = brand_from_text(doc.get("title") or "", (doc.get("content") or "")[:400])
                    rel = rel_in_dataset(path)
                    row = {
                        "kind": "markdown_doc",
                        "identifier": rel,
                        "title": doc.get("title") or path.stem.replace("_", " ").replace("-", " "),
                        "path": source,
                        "chars": doc.get("chars"),
                        "keywords": doc.get("keywords") or {},
                        "content": doc.get("content"),
                        "brand": brand,
                        "scope": dataset_key,
                        "extra": {"format": "markdown", "file": rel, "dataset": dataset_key},
                    }
                    if emit("manuals", row, source, lic, "markdown"):
                        reg(path, "auto_markdown", f"Markdown doc {path.name}", lic, 1)
                        batch.stats["files_parsed"] += 1
                elif ext in (".html", ".htm"):
                    if st.st_size > MAX_HTML_BYTES:
                        batch.stats["skipped_huge"] += 1
                        continue
                    text = _read_text(path)
                    title, body = _html_extract(text)
                    if len(body) < 60:
                        batch.stats["skipped_boilerplate"] += 1
                        continue
                    lic = lic_finder.for_path(path)
                    source = _src_key(path, dr)
                    brand = brand_for_file(path)
                    if brand == "generic":
                        brand = brand_from_text(title or "", body[:400])
                    rel = rel_in_dataset(path)
                    content = body[:15000]
                    row = {
                        "kind": "html_doc",
                        "identifier": rel,
                        "title": title or path.stem.replace("_", " ").replace("-", " "),
                        "path": source,
                        "chars": len(body),
                        "keywords": _md_keywords(body[:30000]),
                        "content": content,
                        "brand": brand,
                        "scope": dataset_key,
                        "extra": {"format": "html_wiki", "file": rel, "dataset": dataset_key},
                    }
                    if emit("manuals", row, source, lic, "html"):
                        reg(path, "auto_html", f"HTML reference {path.name}", lic, 1)
                        batch.stats["files_parsed"] += 1
                elif ext in (".yaml", ".yml"):
                    if fn.lower() in ("docker-compose.yml", "docker-compose.yaml", ".pre-commit-config.yaml", "mkdocs.yml", "codecov.yml"):
                        batch.stats["skipped_unsupported"] += 1
                        continue
                    if st.st_size > MAX_YAML_BYTES:
                        batch.stats["skipped_huge"] += 1
                        continue
                    text = _read_text(path)
                    lic = lic_finder.for_path(path)
                    source = _src_key(path, dr)
                    added = handle_yaml(path, text, lic, source)
                    if added:
                        batch.stats["files_parsed"] += 1
                elif ext in (".bin", ".so", ".dll", ".exe", ".png", ".jpg", ".jpeg", ".gif", ".pdf", ".zip", ".gz", ".xz", ".7z", ".o", ".a", ".class", ".jar", ".apk", ".pyc"):
                    batch.stats["skipped_unsupported"] += 1
                else:
                    batch.stats["skipped_unsupported"] += 1
            except Exception as exc:  # never crash on malformed files
                batch.stats["errors"] += 1
                quarantine(path, f"sniff error: {type(exc).__name__}: {exc}")
    batch.stats["source_count"] = len(batch.sources)
    batch.stats["quarantined"] = len(batch.quarantined)
    return batch


# Placeholder: explicit parsers, ingest(), selftest appended below.


# ---------------------------------------------------------------------------
# Explicit A1: css-vehicle-can-dbc-files
# ---------------------------------------------------------------------------


def _css_stats_init(batch: NormalizedBatch) -> None:
    batch.stats.setdefault("css", {})


def _ingest_css(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "global/css-vehicle-can-dbc-files"
    st = batch.stats.setdefault("css", {})
    if not base.is_dir():
        st["present"] = False
        return
    st["present"] = True
    dist = base / "dist"
    # ---- vehicle manifests -------------------------------------------------
    vfiles = sorted((dist / "vehicles").rglob("*.json")) if (dist / "vehicles").is_dir() else []
    makes: set[str] = set()
    has_uds = has_obd2 = has_can = 0
    veh_rows = 0
    veh_quarantined = 0
    for path in vfiles:
        src = _src_key(path, data_root)
        try:
            d = _read_json(path)
            if not isinstance(d, dict):
                raise ValueError("vehicle manifest is not an object")
        except Exception as exc:
            batch.add_quarantine(src, f"css vehicle manifest parse error: {exc}")
            veh_quarantined += 1
            continue
        key = _clean(d.get("key")) or path.stem
        make = _clean(d.get("make")) or ""
        model = _clean(d.get("model")) or ""
        brand = norm_brand(make)
        years = d.get("years") if isinstance(d.get("years"), list) else []
        flags = d.get("flags") if isinstance(d.get("flags"), list) else []
        obd2 = d.get("obd2")
        uds = d.get("uds")
        can = d.get("can")
        f_uds = bool(uds)
        f_obd2 = bool(obd2)
        f_can = bool(can)
        has_uds += int(f_uds)
        has_obd2 += int(f_obd2)
        has_can += int(f_can)
        if make:
            makes.add(make)
        src_licenses: set[str] = set()
        src_refs: list[dict] = []
        for s in d.get("sources") or []:
            if not isinstance(s, dict):
                continue
            lic_s = _clean(s.get("license"))
            if lic_s:
                src_licenses.add(lic_s)
            if len(src_refs) < 6:
                src_refs.append({k: s.get(k) for k in ("source", "ref", "commit", "license") if s.get(k) is not None})
        lic = "; ".join(sorted(src_licenses)) if src_licenses else "MIT"
        extra: dict[str, Any] = {
            "format": "css_vehicle_manifest",
            "make": make,
            "model": model,
            "years": years[:60],
            "flags": flags[:20],
            "features": {"has_uds": f_uds, "has_obd2": f_obd2, "has_can": f_can},
            "sources": src_refs,
            "file": path.relative_to(base).as_posix(),
        }
        uds_summary: dict[str, Any] = {}
        if isinstance(uds, dict):
            for k in ("requests_file", "license_tree", "signals", "signals_obd2", "signals_verified"):
                v = uds.get(k)
                if isinstance(v, (int, float)):
                    uds_summary[k] = v
                elif isinstance(v, (str, list)) and k != "dbc_files":
                    if isinstance(v, list):
                        uds_summary[k] = len(v)
                    else:
                        uds_summary[k] = _clean(v, 120)
            if isinstance(uds.get("requests"), list):
                uds_summary["requests_count"] = len(uds["requests"])
            if isinstance(uds.get("dbc_files"), list):
                uds_summary["dbc_files_count"] = len(uds["dbc_files"])
            if isinstance(uds.get("ecus"), list):
                uds_summary["ecus_count"] = len(uds["ecus"])
            extra["uds"] = uds_summary
        obd_summary: dict[str, Any] = {}
        if isinstance(obd2, dict):
            py = obd2.get("supported_pids_by_year")
            if isinstance(py, dict):
                obd_summary["pid_years"] = sorted(py.keys())[:40]
                obd_summary["pid_year_count"] = len(py)
                try:
                    obd_summary["max_pids_per_year"] = max((len(v) for v in py.values() if isinstance(v, list)), default=0)
                except Exception:
                    obd_summary["max_pids_per_year"] = 0
            if obd2.get("source"):
                obd_summary["source"] = _clean(obd2.get("source"), 60)
            extra["obd2"] = obd_summary
        if isinstance(can, list):
            can_items = []
            for c in can[:12]:
                if isinstance(c, dict):
                    can_items.append({k: c.get(k) for k in ("source", "name", "file", "bus", "messages", "signals") if c.get(k) is not None})
            extra["can"] = {"count": len(can), "items": can_items}
        row = {
            "kind": "vehicle_manifest",
            "identifier": key,
            "name": _clean(f"{make} {model}".strip(), 200) or key,
            "brand": brand,
            "scope": "css_vehicle_manifests",
            "platform": None,
            "vehicle": _clean(f"{make} {model}".strip(), 200),
            "protocol": "+".join(x for x, flag in (("OBD2", f_obd2), ("UDS", f_uds), ("CAN", f_can)) if flag) or None,
            "keys": {"vehicle_key": key, "make": make, "model": model, "features": extra["features"]},
            "aliases": [key, f"{make} {model}".strip()] if key else [],
            "extra": extra,
        }
        batch.add_row("ecus", row, source=src, license=lic, confidence=CONF)
        batch.add_source(src, kind="css_vehicle_manifest", title=f"CSS vehicle manifest {key}", license=lic, confidence=CONF, records=1)
        veh_rows += 1
    st["vehicle_files"] = len(vfiles)
    st["vehicle_rows"] = veh_rows
    st["vehicle_makes"] = len(makes)
    st["vehicle_has_uds"] = has_uds
    st["vehicle_has_obd2"] = has_obd2
    st["vehicle_has_can"] = has_can
    st["vehicle_quarantined"] = veh_quarantined

    # ---- UDS request lists (CC-BY-SA-4.0 tree + MIT tree) ------------------
    uds_files: list[tuple[Path, str]] = []
    for tree, lic in (("cc-by-sa-4.0", "CC-BY-SA-4.0"), ("mit", "MIT")):
        uds_dir = dist / tree / "uds"
        if uds_dir.is_dir():
            for p in sorted(uds_dir.glob("*/uds-requests.json")):
                uds_files.append((p, lic))
    # groups[(brand, service, tx, rx, did)][sigsig] = aggregate dict
    groups: dict[tuple, dict[tuple, dict]] = defaultdict(dict)
    raw_reqs = 0
    raw_sigs = 0
    files_parsed = 0
    files_quarantined = 0
    sig_key_cache: dict[int, tuple] = {}

    for path, tree_lic in uds_files:
        src = _src_key(path, data_root)
        try:
            d = _read_json(path)
            if not isinstance(d, dict):
                raise ValueError("uds-requests.json is not an object")
        except Exception as exc:
            batch.add_quarantine(src, f"css uds json parse error: {exc}")
            files_quarantined += 1
            continue
        files_parsed += 1
        vehicle = _clean(d.get("vehicle")) or path.parent.name
        make = _clean(d.get("make")) or vehicle
        brand = norm_brand(make)
        reqs = d.get("requests")
        if not isinstance(reqs, list):
            reqs = []
        n_file_reqs = 0
        rel_file = path.relative_to(base).as_posix()
        for r in reqs:
            if not isinstance(r, dict):
                continue
            raw_reqs += 1
            n_file_reqs += 1
            sigs = r.get("signals")
            if not isinstance(sigs, list):
                sigs = []
            raw_sigs += len(sigs)
            svc = canon_hex(r.get("service")) or ""
            tx = canon_hex(r.get("tx_id"))
            rx = canon_hex(r.get("rx_id"))
            did = canon_hex(r.get("did"))
            ecu = _clean(r.get("ecu"))
            if not did and not tx:
                continue
            # signature tuple for dedupe
            sig_parts = []
            for s in sigs:
                if not isinstance(s, dict):
                    continue
                sig_parts.append((
                    _clean(s.get("name"), 200), _clean(s.get("unit"), 40),
                    _clean(s.get("description"), 600), _clean(s.get("group"), 120),
                    _clean(s.get("formula"), 200),
                ))
            sigsig = tuple(sig_parts)
            base_key = (brand, svc, tx, rx, did)
            variants = groups[base_key]
            agg = variants.get(sigsig)
            if agg is None:
                agg = {
                    "vehicles": set(), "models": set(), "sources": set(), "licenses": set(),
                    "requests": 0, "response_lengths": set(), "periods": set(),
                    "fc_values": set(), "ecus": set(), "make": make, "model": _clean(d.get("model")) or "",
                    "files": set(),
                }
                variants[sigsig] = agg
            agg["vehicles"].add(vehicle)
            if agg["model"]:
                agg["models"].add(agg["model"])
            agg["sources"].add(src)
            agg["licenses"].add(tree_lic)
            agg["files"].add(rel_file)
            agg["requests"] += 1
            if ecu and len(agg["ecus"]) < 8:
                agg["ecus"].add(ecu)
            if r.get("response_length") is not None:
                agg["response_lengths"].add(r.get("response_length"))
            if r.get("suggested_period_s") is not None:
                agg["periods"].add(r.get("suggested_period_s"))
            if r.get("fc_required") is not None:
                agg["fc_values"].add(bool(r.get("fc_required")))
        batch.add_source(src, kind="css_uds_requests", title=f"CSS UDS requests {vehicle}", license=tree_lic, confidence=CONF, records=n_file_reqs)

    uds_rows = 0
    used_row_keys: set[tuple[str, str, str, str]] = set()
    for base_key in sorted(groups, key=lambda k: tuple(str(x) for x in k)):
        brand, svc, tx, rx, did = base_key
        variants = groups[base_key]
        # canonical first: most vehicles, then lexicographic signature
        ordered = sorted(variants.items(), key=lambda kv: (-len(kv[1]["vehicles"]), repr(kv[0])))
        for idx, (sigsig, agg) in enumerate(ordered):
            identifier = f"{svc}:{tx}:{did}"
            header = f"{tx}->{rx}" if (tx and rx) else (tx or rx or None)
            scope = "css_uds" if idx == 0 else f"css_uds:{sorted(agg['vehicles'])[0]}#v{idx + 1}"
            guard = 0
            while ("dids", "uds_request", identifier, brand, scope) in used_row_keys:
                guard += 1
                scope = f"{scope}#{guard}"
            used_row_keys.add(("dids", "uds_request", identifier, brand, scope))
            compact_sigs = []
            units: set[str] = set()
            formulas: set[str] = set()
            names: list[str] = []
            descs: list[str] = []
            for (nm, unit, desc, group, formula) in sigsig:
                so: dict[str, Any] = {}
                if nm:
                    so["name"] = nm
                    names.append(nm)
                if unit:
                    so["unit"] = unit
                    units.add(unit)
                if desc:
                    so["description"] = desc
                    descs.append(f"{nm}: {desc}" if nm else desc)
                if group:
                    so["group"] = group
                if formula:
                    so["formula"] = formula
                    formulas.add(formula)
                compact_sigs.append(so)
            if names:
                name = names[0] if len(names) == 1 else ", ".join(names[:4]) + (f" (+{len(names) - 4} more)" if len(names) > 4 else "")
            else:
                name = f"{svc or 'UDS'} DID {did}"
            if len(descs) == 1:
                description = descs[0]
            elif descs:
                description = "; ".join(descs[:4]) + (f" (+{len(descs) - 4} more)" if len(descs) > 4 else "")
            else:
                description = f"{agg['make']} {agg['model']} UDS {svc} DID {did} ({len(compact_sigs)} signals)".strip()
            vehicles_sorted = sorted(agg["vehicles"])
            models_sorted = sorted(agg["models"])
            files_sorted = sorted(agg["files"])
            extra = {
                "format": "css_uds_request",
                "service": svc,
                "did": did,
                "tx_id": tx,
                "rx_id": rx,
                "ecu": sorted(agg["ecus"])[0] if agg["ecus"] else None,
                "ecus": sorted(agg["ecus"]),
                "response_length": sorted(agg["response_lengths"], key=str)[:4],
                "suggested_period_s": sorted(agg["periods"], key=str)[:4],
                "fc_required": sorted(agg["fc_values"]),
                "signals": compact_sigs,
                "signal_count": len(compact_sigs),
                "vehicle_count": len(vehicles_sorted),
                "vehicles": vehicles_sorted[:25],
                "model_count": len(models_sorted),
                "models": models_sorted[:25],
                "request_count": agg["requests"],
                "license_trees": sorted(agg["licenses"]),
                "source_files": files_sorted[:4],
                "source_files_count": len(files_sorted),
                "dataset": "global/css-vehicle-can-dbc-files",
            }
            row = {
                "kind": "uds_request",
                "identifier": identifier,
                "name": _clean(name, 300),
                "description": _clean(description, 800),
                "brand": brand,
                "scope": scope,
                "header": header,
                "ecu": sorted(agg["ecus"])[0] if agg["ecus"] else None,
                "unit": next(iter(units)) if len(units) == 1 else None,
                "formula": next(iter(formulas)) if len(formulas) == 1 else None,
                "aliases": sorted(agg["ecus"])[:4],
                "extra": extra,
            }
            lic_row = "; ".join(sorted(agg["licenses"])) if agg["licenses"] else "CC-BY-SA-4.0"
            source_row = sorted(agg["sources"])[0]
            batch.add_row("dids_pids", row, source=source_row, license=lic_row, confidence=CONF)
            uds_rows += 1
    st["uds_files"] = len(uds_files)
    st["uds_files_parsed"] = files_parsed
    st["uds_files_quarantined"] = files_quarantined
    st["uds_raw_requests"] = raw_reqs
    st["uds_raw_signals"] = raw_sigs
    st["uds_rows"] = uds_rows
    st["uds_license_trees"] = {"cc-by-sa-4.0": "CC-BY-SA-4.0", "mit": "MIT"}

    # ---- DBC trees (CC-BY-SA-4.0 + MIT) ------------------------------------
    dbc_files: list[tuple[Path, str, str]] = []
    for tree, lic in (("cc-by-sa-4.0", "CC-BY-SA-4.0"), ("mit", "MIT")):
        tree_dir = dist / tree
        if tree_dir.is_dir():
            for p in sorted(tree_dir.rglob("*.dbc")):
                dbc_files.append((p, tree, lic))
    dbc_raw_msgs = 0
    dbc_raw_signals = 0
    dbc_rows = 0
    dbc_parsed = 0
    dbc_quarantined = 0
    dbc_no_msgs = 0
    for path, tree, lic in dbc_files:
        src = _src_key(path, data_root)
        rel_dist = path.relative_to(dist).as_posix()
        try:
            text = _read_text(path)
            msgs = parse_dbc_text(text)
        except Exception as exc:
            batch.add_quarantine(src, f"css dbc parse error: {exc}")
            dbc_quarantined += 1
            continue
        if not msgs:
            dbc_no_msgs += 1
            batch.add_quarantine(src, "css dbc has no BO_ messages")
            continue
        dbc_parsed += 1
        rel_noext = rel_dist[:-4] if rel_dist.lower().endswith(".dbc") else rel_dist
        rows = _dbc_rows(msgs, fmt="css_dbc", file_rel=rel_dist, license_=lic, tree=tree)
        # brand: derive from relative path (vehicle folder / dbc file name)
        brand_guess = brand_from_text(rel_noext.replace("/", " "), path.stem)
        scope_base = f"css_dbc:{rel_noext}"
        used: Counter = Counter()
        n_file = 0
        for m, row in zip(msgs, rows):
            dbc_raw_msgs += 1
            dbc_raw_signals += len(m["signals"])
            ident = row["identifier"]
            scope = scope_base
            if (ident, scope) in used:
                used[(ident, scope)] += 1
                scope = f"{scope_base}#{used[(ident, scope)]}"
            else:
                used[(ident, scope)] = 1
            row["brand"] = brand_guess
            row["vehicle"] = rel_dist
            row["scope"] = scope
            row["extra"]["tree"] = tree
            row["extra"]["dataset"] = "global/css-vehicle-can-dbc-files"
            batch.add_row("can_messages", row, source=src, license=lic, confidence=CONF)
            dbc_rows += 1
            n_file += 1
        batch.add_source(src, kind="css_dbc", title=f"CSS DBC {rel_dist}", license=lic, confidence=CONF, records=n_file)
    st["dbc_files"] = len(dbc_files)
    st["dbc_files_parsed"] = dbc_parsed
    st["dbc_files_quarantined"] = dbc_quarantined
    st["dbc_files_no_msgs"] = dbc_no_msgs
    st["dbc_raw_messages"] = dbc_raw_msgs
    st["dbc_raw_signal_defs"] = dbc_raw_signals
    st["dbc_rows"] = dbc_rows
    st["dbc_license_trees"] = {"cc-by-sa-4.0": "CC-BY-SA-4.0", "mit": "MIT"}


# ---------------------------------------------------------------------------
# Explicit A2: data/ev/ovms-vehicles (C++ poll_pid_t struct tables)
# ---------------------------------------------------------------------------

OVMS_BRAND_MAP = {
    "bmwi3": "bmw", "boltev": "chevrolet", "byd_atto3": "byd",
    "cadillac_c2_cts": "cadillac", "cadillac_ct5": "chevrolet",
    "chevrolet_c6_corvette": "chevrolet", "dbc": "generic", "demo": "generic",
    "energica": "energica", "fiat500": "fiat", "fiatedoblo": "fiat",
    "hyundai_ioniq5": "hyundai", "hyundai_ioniqvfl": "hyundai",
    "jaguaripace": "jaguar", "kianiroev": "kia", "kiasoulev": "kia",
    "maple60s": "generic", "maxus_edeliver3": "maxus", "maxus_euniq56": "maxus",
    "maxus_euniq6": "maxus", "maxus_t90": "maxus", "mercedesb250e": "mercedes",
    "mgev": "mg", "minise": "mini", "mitsubishi": "mitsubishi",
    "nissanleaf": "nissan", "niu_gtevo": "niu", "none": "generic",
    "obdii": "generic", "renaulttwizy": "renault", "renaultzoe": "renault",
    "renaultzoe_ph2": "renault", "smarted": "smart", "smarteq": "smart",
    "subaru_solterra": "subaru", "teslamodel3": "tesla", "teslamodels": "tesla",
    "teslaroadster": "tesla", "thinkcity": "generic", "toyota_bz4x": "toyota",
    "toyota_etnga": "toyota", "toyotarav4ev": "toyota", "track": "generic",
    "voltampera": "chevrolet", "vwegolf": "volkswagen", "vweup": "volkswagen",
    "zeva": "zeva", "zombie_vcu": "generic",
}
OVMS_BRAND_PREFIXES = [
    ("byd_", "byd"), ("cadillac_", "cadillac"), ("hyundai_", "hyundai"),
    ("maxus_", "maxus"), ("toyota_", "toyota"), ("renault", "renault"),
    ("tesla", "tesla"), ("vw", "volkswagen"), ("kia", "kia"), ("fiat", "fiat"),
    ("smart", "smart"), ("mini", "mini"),
]

_OVMS_POLL_TABLE_RE = re.compile(r"poll_pid_t\s+(\w+)\s*\[\s*[^\]]*\]\s*=\s*\{")
_OVMS_DEFINE_RE = re.compile(r"^\s*#define\s+([A-Za-z_]\w*)\s+(0[xX][0-9A-Fa-f]+|\d+)\b", re.M)
_OVMS_POLL_TYPE_RE = re.compile(r"VEHICLE_POLL_TYPE_[A-Z0-9_]+")
_OVMS_UNIT_RE = re.compile(r"(?<![A-Za-z])(mV|kV|V|mA|A|kW|kWh|Ah|Wh|km/h|km|rpm|Nm|degC|°C|degF|%|bar|kPa|psi|mOhm|Ohm|s|ms)\b")


def _strip_c_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    text = re.sub(r"//[^\n]*", "", text)
    return text


def _split_top_level(text: str, sep: str = ",") -> list[str]:
    out: list[str] = []
    cur: list[str] = []
    depth = 0
    in_str: str | None = None
    esc = False
    for ch in text:
        if in_str:
            cur.append(ch)
            if esc:
                esc = False
            elif ch == "\\":
                esc = True
            elif ch == in_str:
                in_str = None
            continue
        if ch in ('"', "'"):
            in_str = ch
            cur.append(ch)
            continue
        if ch in "{([":
            depth += 1
        elif ch in "})]":
            depth = max(0, depth - 1)
        if ch == sep and depth == 0:
            out.append("".join(cur).strip())
            cur = []
        else:
            cur.append(ch)
    tail = "".join(cur).strip()
    if tail:
        out.append(tail)
    return out


def _extract_balanced(text: str, open_idx: int, open_ch: str = "{", close_ch: str = "}") -> tuple[str, int] | None:
    """Return (inside_substring, end_index_after_close) for balanced braces starting at open_idx."""
    if open_idx >= len(text) or text[open_idx] != open_ch:
        return None
    depth = 1
    i = open_idx + 1
    in_str: str | None = None
    esc = False
    while i < len(text):
        ch = text[i]
        if in_str:
            if esc:
                esc = False
            elif ch == "\\":
                esc = True
            elif ch == in_str:
                in_str = None
        else:
            if ch in ('"', "'"):
                in_str = ch
            elif ch == open_ch:
                depth += 1
            elif ch == close_ch:
                depth -= 1
                if depth == 0:
                    return text[open_idx + 1:i], i + 1
        i += 1
    return None


def _ovms_resolve(tok: str, macros: dict[str, int], depth: int = 0) -> int | None:
    if depth > 6:
        return None
    t = tok.strip()
    while t.startswith("(") and t.endswith(")"):
        t = t[1:-1].strip()
    t = re.sub(r"^(?:static_cast<[^>]+>|\([A-Za-z_][A-Za-z0-9_ ]*\))", "", t).strip()
    t = t.rstrip("uUlL")
    if re.fullmatch(r"0[xX][0-9A-Fa-f]+", t):
        try:
            return int(t, 16)
        except Exception:
            return None
    if re.fullmatch(r"\d+", t):
        try:
            return int(t, 10)
        except Exception:
            return None
    if t in macros:
        return _ovms_resolve(str(macros[t]), macros, depth + 1)
    # simple binary hex/number arithmetic like (0x100 + 2) is rare; ignore safely
    return None


def _ovms_token(tok: str, macros: dict[str, int]) -> str:
    t = tok.strip()
    v = _ovms_resolve(t, macros)
    if v is not None:
        return f"0x{v:X}"
    return re.sub(r"\s+", " ", t)


def _ovms_comment_fields(comment: str) -> tuple[str | None, str | None, str | None]:
    c = _clean(comment, 300)
    if not c:
        return None, None, None
    unit = None
    m = _OVMS_UNIT_RE.search(c)
    if m:
        unit = m.group(1)
    # label: text before parenthetical/slash notes or formula hints
    label = re.split(r"\s+-\s+|\s*;\s*|\s*\|\s*", c)[0].strip()
    label = re.sub(r"\s*\([^)]*\)\s*$", "", label).strip()
    formula = None
    fm = re.search(r"([()\w\s*+\-/.]+\s*(?:->|=>|=)\s*[^,;]+)", c)
    if fm and any(op in fm.group(1) for op in ("*", "/", "+", "-", "=>")):
        formula = _clean(fm.group(1), 160)
    return label or c, c, (formula or unit and None)


def _blank_c_comments(text: str) -> str:
    """Replace C/C++ comments with spaces, preserving length and newlines."""
    def repl(m: re.Match) -> str:
        return re.sub(r"[^\n]", " ", m.group(0))
    return re.sub(r"/\*.*?\*/|//[^\n]*", repl, text, flags=re.S)


def _ingest_ovms(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "ev/ovms-vehicles/vehicle/OVMS.V3/components"
    st = batch.stats.setdefault("ovms", {})
    if not base.is_dir():
        st["present"] = False
        return
    st["present"] = True
    comp_dirs = sorted(p for p in base.iterdir() if p.is_dir() and p.name.startswith("vehicle_"))
    st["vehicle_components"] = len(comp_dirs)
    st["active_components"] = 0
    st["tables"] = 0
    st["raw_entries"] = 0
    st["empty_placeholder_entries"] = 0
    st["sentinel_entries"] = 0
    st["malformed_entries"] = 0
    st["rows"] = 0
    st["license"] = "MIT"
    comps_with_tables: set[str] = set()
    comps_with_active: set[str] = set()
    active_tables = 0
    used_keys: set[tuple[str, str, str]] = set()
    per_component: Counter = Counter()

    for comp_dir in comp_dirs:
        comp = comp_dir.name
        comp_short = comp[len("vehicle_"):] if comp.startswith("vehicle_") else comp
        brand = OVMS_BRAND_MAP.get(comp_short)
        if brand is None:
            brand = brand_from_text(comp_short)
            if brand == "generic":
                for pref, b in OVMS_BRAND_PREFIXES:
                    if comp_short.startswith(pref):
                        brand = b
                        break
        src_dir = comp_dir / "src"
        if not src_dir.is_dir():
            continue
        src_files = sorted(
            p for p in src_dir.rglob("*")
            if p.is_file() and p.suffix.lower() in (".cpp", ".h", ".hpp", ".c", ".cc")
        )
        macros: dict[str, int] = {}
        for sf in src_files:
            try:
                txt_m = _read_text(sf, 400_000)
            except Exception:
                continue
            for m in _OVMS_DEFINE_RE.finditer(txt_m):
                try:
                    macros.setdefault(m.group(1), int(m.group(2), 0))
                except Exception:
                    pass
        for sf in src_files:
            try:
                text = _read_text(sf, 3_000_000)
            except Exception:
                continue
            if "poll_pid_t" not in text:
                continue
            src_key = _src_key(sf, data_root)
            rel_src = sf.relative_to(base).as_posix()
            file_rows = 0
            scan_file = _blank_c_comments(text)
            for tm in _OVMS_POLL_TABLE_RE.finditer(scan_file):
                table_name = tm.group(1)
                brace_idx = tm.end() - 1
                extracted = _extract_balanced(scan_file, brace_idx)
                if extracted is None:
                    continue
                scan_body, scan_end = extracted
                body_start = brace_idx + 1
                raw_body = text[body_start: body_start + len(scan_body)]
                # top-level { ... } entry spans (indices are valid in raw_body too)
                entry_spans: list[tuple[int, int]] = []
                i = 0
                n = len(scan_body)
                while i < n:
                    if scan_body[i] == "{":
                        d = 1
                        j = i + 1
                        while j < n and d:
                            if scan_body[j] == "{":
                                d += 1
                            elif scan_body[j] == "}":
                                d -= 1
                            j += 1
                        if d == 0:
                            entry_spans.append((i, j))
                            i = j
                            continue
                    i += 1
                table_real_entries = 0
                table_active = False
                for (s_idx, e_idx) in entry_spans:
                    entry_txt = scan_body[s_idx:e_idx]
                    inner_stripped = entry_txt[1:-1].strip()
                    if not inner_stripped:
                        st["empty_placeholder_entries"] += 1
                        continue
                    table_real_entries += 1
                    inner = entry_txt[1:-1]
                    fields = _split_top_level(inner, ",")
                    if len(fields) < 4:
                        st["malformed_entries"] += 1
                        continue
                    tx_raw, rx_raw, type_raw, pid_raw = fields[0].strip(), fields[1].strip(), fields[2].strip(), fields[3].strip()
                    timing = fields[4].strip() if len(fields) > 4 else ""
                    flags_raw = fields[5].strip() if len(fields) > 5 else ""
                    bus = fields[6].strip() if len(fields) > 6 else ""
                    # trailing same-line comment after closing brace
                    comment = ""
                    line_end = raw_body.find("\n", e_idx)
                    tail = raw_body[e_idx: line_end if line_end >= 0 else len(raw_body)]
                    cm2 = re.search(r"/\*\s*(.*?)\s*\*/", tail)
                    if cm2:
                        comment = cm2.group(1).strip()
                    else:
                        cm3 = re.search(r"//\s*(.*)", tail)
                        if cm3:
                            comment = cm3.group(1).strip()
                    if not comment:
                        # check previous line trailing comment (sometimes struct spans lines)
                        line_start = raw_body.rfind("\n", 0, s_idx)
                        prev_end = line_start - 1 if line_start > 0 else -1
                        if prev_end > 0:
                            prev_line_start = raw_body.rfind("\n", 0, prev_end) + 1
                            prev_line = raw_body[prev_line_start:prev_end]
                            cm4 = re.search(r"//\s*(.*)", prev_line)
                            if cm4 and "{" not in prev_line[: prev_line.find("//")]:
                                comment = cm4.group(1).strip()
                    ptype_res = _ovms_resolve(type_raw, macros)
                    pid_res = _ovms_resolve(pid_raw, macros)
                    tx_res = _ovms_resolve(tx_raw, macros)
                    rx_res = _ovms_resolve(rx_raw, macros)
                    type_is_numeric = _ovms_resolve(type_raw, {}) is not None
                    # count real raw entry (exclude empty placeholders)
                    st["raw_entries"] += 1
                    if (type_is_numeric and (ptype_res in (0, None)) and pid_res == 0
                            and tx_res in (0, None) and rx_res in (0, None)
                            and (tx_raw.strip() in ("0", "0x0", "0x00", "0", "") or tx_res == 0)):
                        st["sentinel_entries"] += 1
                        continue
                    ptype = _ovms_token(type_raw, macros)
                    pid = _ovms_token(pid_raw, macros)
                    tx = _ovms_token(tx_raw, macros)
                    rx = _ovms_token(rx_raw, macros)
                    is_active = bool(_OVMS_POLL_TYPE_RE.search(type_raw)) or (not type_is_numeric and ptype not in ("0", "0x0", "0x00"))
                    if is_active:
                        table_active = True
                        comps_with_active.add(comp_short)
                    label, desc, _formula = _ovms_comment_fields(comment)
                    unit_m = _OVMS_UNIT_RE.search(comment) if comment else None
                    unit = unit_m.group(1) if unit_m else None
                    identifier = f"{ptype}:{tx}:{pid}"
                    scope = comp_short
                    guard = 0
                    while (identifier, brand, scope) in used_keys:
                        guard += 1
                        scope = f"{comp_short}:{table_name}#{guard}"
                    used_keys.add((identifier, brand, scope))
                    extra = {
                        "format": "ovms_poll_pid_t",
                        "component": comp,
                        "table": table_name,
                        "tx_id": tx,
                        "rx_id": rx,
                        "poll_type": ptype,
                        "pid": pid,
                        "timing": _clean(timing, 200),
                        "flags": _clean(flags_raw, 80),
                        "bus": _clean(bus, 80),
                        "comment": desc,
                        "file": rel_src,
                        "raw_tx": _clean(tx_raw, 80),
                        "raw_pid": _clean(pid_raw, 80),
                        "license": "MIT",
                    }
                    row = {
                        "kind": "ovms_poll_pid",
                        "identifier": identifier,
                        "name": _clean(label or identifier, 240),
                        "description": _clean(desc, 400),
                        "brand": brand,
                        "scope": scope,
                        "header": tx,
                        "ecu": rx,
                        "unit": unit,
                        "formula": None,
                        "extra": extra,
                    }
                    batch.add_row("dids_pids", row, source=src_key, license="MIT", confidence=CONF)
                    st["rows"] += 1
                    per_component[comp_short] += 1
                    file_rows += 1
                if table_real_entries:
                    st["tables"] += 1
                    comps_with_tables.add(comp_short)
                    if table_active:
                        active_tables += 1
            if file_rows:
                batch.add_source(src_key, kind="ovms_vehicle_cpp", title=f"OVMS {comp_short} {sf.name}", license="MIT", confidence=CONF, records=file_rows)
    st["active_components"] = len(comps_with_active)
    st["components_with_tables"] = len(comps_with_tables)
    st["active_tables"] = active_tables
    st["per_component"] = dict(sorted(per_component.items()))


# ---------------------------------------------------------------------------
# Explicit A3: data/ev/evdash (Car*.cpp UDS commands + ATSH headers)
# ---------------------------------------------------------------------------

_EVDASH_ATSH_RE = re.compile(r"ATSH[0-9A-Fa-f]+")
_EVDASH_UNIT_RE = re.compile(
    r"(?<![A-Za-z])(%|km/h|rpm|kW|kWh|Ah|Nm|V|mV|A|mA|°C|degC|C|bar|kPa|hPa|psi|km|m/s\^?2|min|h|Hz)(?![A-Za-z])"
)


def _evdash_brand(car_class: str) -> str:
    stem = car_class[3:] if car_class.startswith("Car") else car_class
    low = stem.lower()
    if low.startswith("bmw"):
        return "bmw"
    if low.startswith("hyundai"):
        return "hyundai"
    if low.startswith("kia"):
        return "kia"
    if low.startswith("peugeot"):
        return "peugeot"
    if low.startswith("renault"):
        return "renault"
    if low.startswith("vw"):
        return "volkswagen"
    b = brand_from_text(stem)
    return b


def _ingest_evdash(batch: NormalizedBatch, data_root: Path) -> None:
    src_dir = data_root / "ev/evdash/src"
    st = batch.stats.setdefault("evdash", {})
    if not src_dir.is_dir():
        st["present"] = False
        return
    st["present"] = True
    files = sorted(p for p in src_dir.glob("Car*.cpp") if p.name not in ("CarInterface.cpp", "CarModelUtils.cpp"))
    st["files"] = len(files)
    st["cars"] = {}
    st["raw_command_strings"] = 0
    st["raw_atsh_occurrences"] = 0
    st["active_command_strings"] = 0
    st["active_atsh_occurrences"] = 0
    st["request_rows"] = 0
    st["response_rows"] = 0
    st["command_rows"] = 0
    st["malformed"] = 0
    st["license"] = "MIT"

    for path in files:
        car = path.stem
        try:
            raw = _read_text(path)
        except Exception as exc:
            batch.add_quarantine(_src_key(path, data_root), f"evdash read error: {exc}")
            st["malformed"] += 1
            continue
        scan = _blank_c_comments(raw)
        raw_cmds = re.findall(r'"((?:21|22)[0-9A-Fa-f]+)"', raw)
        raw_atsh = _EVDASH_ATSH_RE.findall(raw)
        active_cmds = re.findall(r'"((?:21|22)[0-9A-Fa-f]+)"', scan)
        active_atsh = _EVDASH_ATSH_RE.findall(scan)
        st["raw_command_strings"] += len(raw_cmds)
        st["raw_atsh_occurrences"] += len(raw_atsh)
        st["active_command_strings"] += len(active_cmds)
        st["active_atsh_occurrences"] += len(active_atsh)
        brand = _evdash_brand(car)
        src = _src_key(path, data_root)
        rel = path.relative_to(data_root).as_posix()
        current_header: str | None = None
        used_ident: Counter = Counter()
        counts = {"request_rows": 0, "response_rows": 0}
        # walk every quoted string literal in raw order, header state from ATSH literals
        for m in re.finditer(r'"([^"\n]*)"', raw):
            s = m.group(1)
            if not s:
                continue
            line_start = raw.rfind("\n", 0, m.start()) + 1
            line_end = raw.find("\n", m.end())
            if line_end < 0:
                line_end = len(raw)
            after = raw[m.end():line_end]
            # comment on same line after literal
            cm = re.search(r"//\s*(.*)", after)
            comment = _clean(cm.group(1), 300) if cm else None
            active = scan[m.start()] == '"'
            s_up = s.upper().strip()
            if re.fullmatch(r"ATSH[0-9A-F]+", s_up):
                current_header = s_up
                continue
            if not active and "//" not in raw[line_start:m.start()]:
                # inside block comment or disabled string
                pass
            role = None
            identifier_base = None
            did = None
            service = None
            expected_len = None
            raw_key = None
            if re.fullmatch(r"2[12][0-9A-Fa-f]+", s_up) and len(s_up) >= 4:
                role = "request"
                raw_key = s_up
                service = s_up[:2]
                if s_up.startswith("22") and len(s_up) == 7:
                    did = s_up[2:6]
                    expected_len = s_up[6]
                else:
                    did = s_up[2:]
                identifier_base = s_up
            elif re.fullmatch(r"6[12][0-9A-Fa-f]{4,}", s_up):
                role = "response"
                raw_key = s_up
                service = s_up[:2]
                did = s_up[2:6]
                identifier_base = f"{service}{did}"
            else:
                continue
            used_ident[identifier_base] += 1
            ident = identifier_base if used_ident[identifier_base] == 1 else f"{identifier_base}#{used_ident[identifier_base]}"
            unit = None
            if comment:
                um = _EVDASH_UNIT_RE.search(comment)
                if um:
                    unit = um.group(1)
            label = comment or f"{car} {role} {raw_key}"
            desc = comment or f"evDash {car} {role} {raw_key}"
            extra = {
                "format": "evdash_cpp",
                "file": rel,
                "car_class": car,
                "role": role,
                "raw_command": raw_key,
                "did": did,
                "service": service,
                "expected_length": expected_len,
                "comment": comment,
                "active_line": bool(active),
                "occurrence": used_ident[identifier_base],
                "license": "MIT",
            }
            row = {
                "kind": "evdash_pid",
                "identifier": ident,
                "name": _clean(label, 260),
                "description": _clean(desc, 500),
                "brand": brand,
                "scope": car,
                "header": current_header,
                "ecu": current_header[4:] if current_header and current_header.startswith("ATSH") else current_header,
                "unit": unit,
                "formula": None,
                "extra": extra,
            }
            batch.add_row("dids_pids", row, source=src, license="MIT", confidence=CONF)
            if role == "request":
                counts["request_rows"] += 1
                st["request_rows"] += 1
            else:
                counts["response_rows"] += 1
                st["response_rows"] += 1
            st["command_rows"] += 1
        st["cars"][car] = {
            "brand": brand,
            "raw_command_strings": len(raw_cmds),
            "raw_atsh_occurrences": len(raw_atsh),
            "active_command_strings": len(active_cmds),
            "active_atsh_occurrences": len(active_atsh),
            "request_rows": counts["request_rows"],
            "response_rows": counts["response_rows"],
        }
        batch.add_source(src, kind="evdash_car_cpp", title=f"evDash {car}", license="MIT", confidence=CONF, records=counts["request_rows"] + counts["response_rows"])
    st["cars_parsed"] = len(st["cars"])


# ---------------------------------------------------------------------------
# Explicit A4: data/ev/byd-pid-list/README.md
# ---------------------------------------------------------------------------


def _ingest_byd(batch: NormalizedBatch, data_root: Path) -> None:
    readme = data_root / "ev/byd-pid-list/README.md"
    st = batch.stats.setdefault("byd", {})
    if not readme.is_file():
        st["present"] = False
        return
    st["present"] = True
    text = _read_text(readme)
    src = _src_key(readme, data_root)
    # init headers / commands
    init_headers: list[str] = []
    for m in re.finditer(r"ATSH([0-9A-Fa-f]+)", text):
        h = "ATSH" + m.group(1).upper()
        if h not in init_headers:
            init_headers.append(h)
    init_line = ""
    for line in text.splitlines():
        if "ATSH" in line.upper() and ("ATAT" in line.upper() or "ATZ" in line.upper() or "ATSH" in line.upper()):
            init_line = line.strip()[:300]
            if "ATAT" in line.upper():
                break
    header = "/".join(init_headers) if init_headers else None
    rows_added = 0
    raw_table_rows = 0
    for line in text.splitlines():
        s = line.strip()
        if not s.startswith("|"):
            continue
        if re.match(r"^\|\s*-+", s) or "PID #" in s or "PID#" in s:
            continue
        cells = [c.strip() for c in s.strip("|").split("|")]
        if len(cells) < 12:
            continue
        raw_pid = cells[4].strip()
        if not re.fullmatch(r"2[0-9A-Fa-f]{3,9}", raw_pid):
            continue
        raw_table_rows += 1
        raw_pid_up = raw_pid.upper()
        if raw_pid_up.startswith("22") and len(raw_pid_up) == 7:
            request = raw_pid_up[:6]
            did = raw_pid_up[2:6]
        else:
            request = raw_pid_up
            did = raw_pid_up[2:]
        model, years, name, desc, _pid, cls, unit, mn, mx, expr, init_s, remarks = cells[:12]
        name_v = _clean(name, 200) or _clean(desc, 200) or request
        desc_v = _clean(desc, 600) or _clean(name, 600)
        unit_v = None if unit.strip() in ("", "-", "?", "N/A") else _clean(unit, 60)
        formula_v = _clean(expr, 300) if expr.strip() not in ("", "-", "?") else None
        min_v = _clean(mn, 60) if mn.strip() not in ("", "?", "-", "N/A", "NA") else None
        max_v = _clean(mx, 60) if mx.strip() not in ("", "?", "-", "N/A", "NA") else None
        row = {
            "kind": "byd_pid",
            "identifier": request,
            "name": name_v,
            "description": desc_v,
            "brand": "byd",
            "scope": "byd_pid_list",
            "header": header,
            "ecu": None,
            "unit": unit_v,
            "formula": formula_v,
            "min_value": min_v,
            "max_value": max_v,
            "extra": {
                "format": "byd_pid_readme_table",
                "model": model,
                "years": years,
                "class": cls,
                "init": _clean(init_s or init_line, 200),
                "remarks": _clean(remarks, 300),
                "raw_pid": raw_pid_up,
                "did": did,
                "init_headers": init_headers,
                "init_line": init_line or None,
                "license": "unspecified",
                "license_note": "no LICENSE file in local byd-pid-list snapshot (public GitHub README table)",
            },
        }
        batch.add_row("dids_pids", row, source=src, license="unspecified", confidence=CONF)
        rows_added += 1
    batch.add_source(src, kind="byd_pid_readme", title="BYD PID list README table", license="unspecified", confidence=CONF, records=rows_added,
                     notes="No LICENSE file in local snapshot; community README PID table")
    st.update({
        "raw_table_rows": raw_table_rows,
        "rows": rows_added,
        "init_headers": init_headers,
        "init_line": init_line or None,
        "license": "unspecified",
        "source": src,
    })


# ---------------------------------------------------------------------------
# Explicit A5: data/ev/mg-ev-obd-pid (Torque CSVs incl. ZS_EV 104PIDS_Fixed.csv)
# ---------------------------------------------------------------------------


def _ingest_mg(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "ev/mg-ev-obd-pid"
    st = batch.stats.setdefault("mg", {})
    if not base.is_dir():
        st["present"] = False
        return
    st["present"] = True
    specs = [
        (base / "extendedpids/extra/ZS_EV 104PIDS_Fixed.csv", "mg_zs_ev_fixed", "ZS_EV 104PIDS_Fixed", True),
        (base / "extendedpids/MG5 EV.csv", "mg_ev:mg5_ev", "MG5 EV", False),
        (base / "extendedpids/MG ZS EV.csv", "mg_ev:mg_zs_ev", "MG ZS EV", False),
        (base / "extendedpids/MG ZS EV (Imperial).csv", "mg_ev:mg_zs_ev_imperial", "MG ZS EV Imperial", False),
    ]
    lic = "Apache-2.0"
    st["files"] = {}
    st["rows_by_file"] = {}
    total_rows = 0
    fixed_rows = 0
    other_rows = 0
    for path, scope_base, label, is_fixed in specs:
        if not path.is_file():
            st["files"][label] = "missing"
            continue
        src = _src_key(path, data_root)
        text = _read_text(path)
        trows, total, is_torque = parse_torque_text(text)
        added = 0
        if is_fixed:
            counts: Counter = Counter()
            used_fixed: set[tuple[str, str]] = set()
            for r in trows:
                ident = r["identifier"]
                counts[ident] += 1
                scope = scope_base if counts[ident] == 1 else f"{scope_base}:{(r.get('description') or r.get('name') or 'pid')}"
                guard = 0
                base_scope = scope
                while (ident, scope) in used_fixed:
                    guard += 1
                    scope = f"{base_scope}#{guard}"
                used_fixed.add((ident, scope))
                r["brand"] = "mg"
                r["scope"] = scope
                ex = r.get("extra") if isinstance(r.get("extra"), dict) else {}
                ex.update({"file": path.relative_to(base).as_posix(), "dataset": "ev/mg-ev-obd-pid", "cluster": "mg_zs_ev_fixed"})
                r["extra"] = ex
                batch.add_row("dids_pids", r, source=src, license=lic, confidence=CONF)
                added += 1
            fixed_rows += added
        else:
            seen_local: set[tuple[str, str]] = set()
            for r in trows:
                ident = r["identifier"]
                if ident.startswith("CALC:"):
                    # legacy builder only loaded rows with non-empty ModeAndPID; keep dedupe alignment
                    continue
                short = r.get("description") or r.get("name") or "pid"
                scope = f"{scope_base}:{short}"
                k = (ident, scope)
                if k in seen_local:
                    continue
                seen_local.add(k)
                r["brand"] = "mg"
                r["scope"] = scope
                ex = r.get("extra") if isinstance(r.get("extra"), dict) else {}
                ex.update({"file": path.relative_to(base).as_posix(), "dataset": "ev/mg-ev-obd-pid", "cluster": scope_base})
                r["extra"] = ex
                batch.add_row("dids_pids", r, source=src, license=lic, confidence=CONF)
                added += 1
            other_rows += added
        total_rows += added
        st["files"][label] = {"raw_rows": total, "parsed_rows": len(trows), "rows_emitted": added, "torque_detected": is_torque}
        st["rows_by_file"][label] = added
        batch.add_source(src, kind="mg_ev_torque_csv", title=f"MG EV Torque PID CSV {label}", license=lic, confidence=CONF, records=added)
    st.update({
        "fixed_rows": fixed_rows,
        "other_rows": other_rows,
        "rows": total_rows,
        "license": lic,
        "scope_fixed": "mg_zs_ev_fixed",
    })


# ---------------------------------------------------------------------------
# Explicit A6: data/global/provrb-obdium/backend/data/model-pids.sqlite (RO)
# ---------------------------------------------------------------------------


def _ingest_gme(batch: NormalizedBatch, data_root: Path) -> None:
    db = data_root / "global/provrb-obdium/backend/data/model-pids.sqlite"
    st = batch.stats.setdefault("gme", {})
    if not db.is_file():
        st["present"] = False
        return
    st["present"] = True
    src = _src_key(db, data_root)
    uri = "file:" + urllib.parse.quote(str(db.resolve()), safe="/") + "?mode=ro"
    rows_added = 0
    try:
        con = sqlite3.connect(uri, uri=True)
        con.execute("PRAGMA query_only = ON")
        try:
            cur = con.execute("SELECT model, pid, equation, unit, description FROM vehicle_pids ORDER BY pid")
            records = cur.fetchall()
        finally:
            con.close()
    except Exception as exc:
        batch.add_quarantine(src, f"gme model-pids sqlite read error: {exc}")
        st["error"] = str(exc)
        return
    for model, pid, equation, unit, description in records:
        pid_s = _clean(pid, 40)
        if not pid_s:
            continue
        pid_up = canon_hex(pid_s)
        desc = _clean(description, 400)
        row = {
            "kind": "gme_pid",
            "identifier": pid_up,
            "name": desc or pid_up,
            "description": desc,
            "brand": "opel",
            "scope": "gme",
            "header": None,
            "ecu": None,
            "unit": _clean(unit, 40),
            "formula": _clean(equation, 200),
            "min_value": None,
            "max_value": None,
            "aliases": ["gme", "vauxhall"],
            "extra": {
                "format": "gme_model_pids_sqlite",
                "model": _clean(model, 40) or "GME",
                "pid_raw": pid_s,
                "source_db": src,
                "aliases_brands": ["opel", "vauxhall", "gme"],
                "license": "GPL-3.0",
            },
        }
        batch.add_row("dids_pids", row, source=src, license="GPL-3.0", confidence=CONF)
        rows_added += 1
    batch.add_source(src, kind="provrb_gme_model_pids_sqlite", title="OBDium GME/Opel model PIDs (SQLite, read-only)", license="GPL-3.0", confidence=CONF, records=rows_added,
                     notes="Read via sqlite3 URI mode=ro; code-descriptions.sqlite skipped (100% duplicate DTCs), vpic.sqlite.xz skipped")
    st.update({
        "sqlite_rows": len(records),
        "rows": rows_added,
        "license": "GPL-3.0",
        "readonly_uri": True,
        "source": src,
    })


# ---------------------------------------------------------------------------
# Explicit A7: data/ddt4all/ecu-json lightweight manifest + projects.json
# ---------------------------------------------------------------------------

DDT_MODEL_BRANDS = {
    "clio": "renault", "megane": "renault", "laguna": "renault", "scenic": "renault",
    "twingo": "renault", "captur": "renault", "kadjar": "renault", "talisman": "renault",
    "espace": "renault", "kangoo": "renault", "master": "renault", "trafic": "renault",
    "fluence": "renault", "koleos": "renault", "symbol": "renault", "arkana": "renault",
    "austral": "renault", "alaskan": "renault", "duster": "dacia", "logan": "dacia",
    "sandero": "dacia", "lodgy": "dacia", "dokker": "dacia", "spring": "dacia",
    "qashqai": "nissan", "juke": "nissan", "xtrail": "nissan", "micra": "nissan",
    "note": "nissan", "pulsar": "nissan", "navara": "nissan", "pathfinder": "nissan",
    "leaf": "nissan", "astra": "opel", "corsa": "opel", "insignia": "opel",
    "mokka": "opel", "zafira": "opel", "vectra": "opel", "meriva": "opel",
    "vivaro": "opel", "movano": "opel", "adam": "opel", "karl": "opel",
    "vesta": "lada", "granta": "lada", "largus": "lada", "niva": "lada",
    "kalina": "lada", "priora": "lada", "xray": "lada", "golf": "volkswagen",
    "passat": "volkswagen", "polo": "volkswagen", "tiguan": "volkswagen",
    "touareg": "volkswagen", "caddy": "volkswagen", "transporter": "volkswagen",
    "amarok": "volkswagen", "troc": "volkswagen", "tcross": "volkswagen",
    "octavia": "skoda", "fabia": "skoda", "superb": "skoda", "kodiaq": "skoda",
    "leon": "seat", "ibiza": "seat", "ateca": "seat", "fiesta": "ford",
    "focus": "ford", "kuga": "ford", "mondeo": "ford", "transit": "ford",
    "puma": "ford", "civic": "honda", "accord": "honda", "crv": "honda",
    "jazz": "honda", "hrv": "honda", "corolla": "toyota", "yaris": "toyota",
    "auris": "toyota", "prius": "toyota", "rav4": "toyota", "camry": "toyota",
    "chr": "toyota", "c3": "citroen", "c4": "citroen", "c5": "citroen",
    "berlingo": "citroen", "picasso": "citroen", "208": "peugeot", "308": "peugeot",
    "3008": "peugeot", "5008": "peugeot", "2008": "peugeot", "508": "peugeot",
    "boxer": "peugeot", "partner": "peugeot", "doblo": "fiat", "ducato": "fiat",
    "panda": "fiat", "punto": "fiat", "bravo": "fiat", "500": "fiat",
    "tipo": "fiat", "giulietta": "alfaromeo", "giulia": "alfaromeo",
    "stelvio": "alfaromeo", "mito": "alfaromeo", "vitara": "suzuki",
    "swift": "suzuki", "jimny": "suzuki", "scross": "suzuki", "sx4": "suzuki",
    "tucson": "hyundai", "i20": "hyundai", "i30": "hyundai", "i10": "hyundai",
    "kona": "hyundai", "santafe": "hyundai", "ioniq": "hyundai", "ceed": "kia",
    "rio": "kia", "sportage": "kia", "picanto": "kia", "stonic": "kia",
    "sorento": "kia", "niro": "kia", "ev6": "kia", "fortwo": "smart",
    "forfour": "smart", "a110": "alpine", "a310": "alpine",
}


def _ddt_brand(ecuname: str, stem: str) -> str:
    text = (ecuname or "") + " " + (stem or "")
    for a, b in COMPOUND_REPLACEMENTS:
        if a in text.lower():
            text = text.lower().replace(a, b)
            break
    tokens = re.findall(r"[a-z0-9]+", text.lower())
    for tok in tokens:
        if tok in DDT_MODEL_BRANDS:
            return DDT_MODEL_BRANDS[tok]
    b = brand_from_text(ecuname, stem)
    if b != "generic":
        return b
    # scan adjacent token pairs e.g. "santa fe" / "cr v"
    for i in range(len(tokens) - 1):
        pair = tokens[i] + tokens[i + 1]
        if pair in DDT_MODEL_BRANDS:
            return DDT_MODEL_BRANDS[pair]
    return "generic"


def _ddt_prefix_read(path: Path, max_bytes: int = 262144, chunk: int = 16384) -> bytes:
    buf = bytearray()
    with open(path, "rb") as fh:
        while len(buf) < max_bytes:
            block = fh.read(chunk)
            if not block:
                break
            buf.extend(block)
            if b'"ecuname"' in buf:
                # include obd block that usually follows ecuname
                if b'"obd"' not in buf[-4096:]:
                    block2 = fh.read(min(chunk, 8192))
                    if block2:
                        buf.extend(block2)
                break
    return bytes(buf)


def _parse_ddt_obd(prefix: str) -> dict[str, Any]:
    m = re.search(r'"obd"\s*:\s*\{', prefix)
    if not m:
        return {}
    start = prefix.find("{", m.start())
    extracted = _extract_balanced(prefix, start, "{", "}")
    if extracted is None:
        return {}
    body = extracted[0]
    out: dict[str, Any] = {}
    for key in ("protocol", "send_id", "recv_id", "funcaddr", "funcname"):
        km = re.search(r'"' + key + r'"\s*:\s*"((?:[^"\\]|\\.)*)"', body)
        if km:
            try:
                out[key] = json.loads('"' + km.group(1) + '"')
            except Exception:
                out[key] = km.group(1)
    bm = re.search(r'"baudrate"\s*:\s*"?(\d+)"?', body)
    if bm:
        try:
            out["baudrate"] = int(bm.group(1))
        except Exception:
            pass
    # any other simple scalar fields
    for km in re.finditer(r'"([A-Za-z_][\w]*)"\s*:\s*("(?:[^"\\]|\\.)*"|-?\d+(?:\.\d+)?|true|false|null)', body):
        k = km.group(1)
        if k in out:
            continue
        raw = km.group(2)
        try:
            out[k] = json.loads(raw)
        except Exception:
            pass
    return out


def _ingest_ddt4all(batch: NormalizedBatch, data_root: Path) -> None:
    base = data_root / "ddt4all"
    ecu_dir = base / "ecu-json"
    st = batch.stats.setdefault("ddt4all", {})
    if not ecu_dir.is_dir():
        st["present"] = False
        return
    st["present"] = True
    t0 = time.perf_counter()
    files = sorted(ecu_dir.glob("*.json"))
    st["files"] = len(files)
    dataset_src = "data/ddt4all/ecu-json"
    lic = "unspecified"
    ecuname_found = 0
    obd_found = 0
    fallback_stem = 0
    brands: Counter = Counter()
    rows_added = 0
    quarantined = 0
    used_id: Counter = Counter()
    for path in files:
        stem = path.stem
        try:
            prefix = _ddt_prefix_read(path).decode("utf-8", errors="replace")
        except Exception as exc:
            batch.add_quarantine(f"{dataset_src}/{path.name}", f"ddt4all prefix read error: {exc}")
            quarantined += 1
            continue
        ecuname = None
        m = re.search(r'"ecuname"\s*:\s*"((?:[^"\\]|\\.)*)"', prefix)
        if m:
            try:
                ecuname = json.loads('"' + m.group(1) + '"')
            except Exception:
                ecuname = m.group(1)
            if not isinstance(ecuname, str) or not ecuname.strip():
                ecuname = None
        if ecuname:
            ecuname_found += 1
        else:
            fallback_stem += 1
        brand = _ddt_brand(ecuname or "", stem)
        brands[brand] += 1
        obd = _parse_ddt_obd(prefix)
        if obd:
            obd_found += 1
        stem_clean = re.sub(r"_\d{8}T\d{6}$", "", stem)
        name = _clean(ecuname, 240) or _clean(stem_clean.replace("_", " "), 240) or stem
        ident = stem
        used_id[ident] += 1
        if used_id[ident] > 1:
            ident = f"{stem}#{used_id[ident]}"
        rel = path.relative_to(base).as_posix()
        try:
            size = path.stat().st_size
        except OSError:
            size = None
        keys = {k: v for k, v in obd.items() if k in ("funcaddr", "funcname", "baudrate", "send_id", "recv_id", "protocol")}
        extra = {
            "format": "ddt4all_ecu_manifest_head",
            "file": rel,
            "bytes": size,
            "head_fields_found": bool(ecuname),
            "ecuname_parsed": bool(ecuname),
            "obd": obd,
            "license": lic,
            "source_note": "manifest header read from file prefix only (no full JSON cold load)",
        }
        row = {
            "kind": "ddt4all_ecu_manifest",
            "identifier": ident,
            "name": name,
            "brand": brand,
            "scope": "ddt4all_ecu_json",
            "platform": obd.get("protocol"),
            "vehicle": obd.get("funcname") or None,
            "tx_id": obd.get("send_id") or None,
            "rx_id": obd.get("recv_id") or None,
            "protocol": obd.get("protocol") or None,
            "keys": keys,
            "aliases": [stem_clean, ecuname] if ecuname and ecuname != name else ([stem_clean] if stem_clean != name else []),
            "extra": extra,
        }
        batch.add_row("ecus", row, source=dataset_src, license=lic, confidence=CONF)
        rows_added += 1
    batch.add_source(dataset_src, kind="ddt4all_ecu_json_dataset", title="ddt4all ECU JSON corpus (lightweight manifest headers)", license=lic, confidence=CONF, records=rows_added,
                     notes="5674 files (3.5 GB) scanned by prefix only; per-file path in extra.file; no LICENSE file in local snapshot")
    st.update({
        "files": len(files),
        "rows": rows_added,
        "ecuname_found": ecuname_found,
        "obd_found": obd_found,
        "fallback_stem": fallback_stem,
        "quarantined": quarantined,
        "brand_non_generic": sum(v for k, v in brands.items() if k != "generic"),
        "brand_top": dict(brands.most_common(12)),
        "brand_count": len(brands),
        "license": lic,
        "source": dataset_src,
        "elapsed_s": round(time.perf_counter() - t0, 3),
    })
    # projects.json lightweight summary -> manuals
    proj = base / "projects.json"
    if proj.is_file():
        psrc = _src_key(proj, data_root)
        try:
            text = _read_text(proj)
            obj = json.loads(text)
            projects = obj.get("projects") if isinstance(obj, dict) else None
            proj_names: list[str] = []
            if isinstance(projects, dict):
                for k, v in projects.items():
                    if isinstance(v, dict) and v.get("code"):
                        proj_names.append(f"{v.get('code')}:{k}")
                    else:
                        proj_names.append(str(k))
            elif isinstance(projects, list):
                for it in projects:
                    if isinstance(it, dict):
                        proj_names.append(str(it.get("code") or it.get("name") or it))
                    else:
                        proj_names.append(str(it))
            summary = {
                "top_level_keys": sorted(obj.keys()) if isinstance(obj, dict) else type(obj).__name__,
                "project_count": len(proj_names),
                "sample_projects": proj_names[:80],
            }
            content = json_compact(summary)
            row = {
                "kind": "ddt4all_projects_manifest",
                "identifier": "ddt4all/projects.json",
                "title": "ddt4all projects manifest (summary)",
                "path": psrc,
                "chars": len(text),
                "keywords": _md_keywords(content),
                "content": content[:20000],
                "brand": "generic",
                "scope": "ddt4all",
                "extra": {"format": "ddt4all_projects_summary", "project_count": len(proj_names), "license": lic},
            }
            batch.add_row("manuals", row, source=psrc, license=lic, confidence=CONF)
            batch.add_source(psrc, kind="ddt4all_projects_json", title="ddt4all projects.json", license=lic, confidence=CONF, records=1)
            st["projects_summary_rows"] = 1
            st["projects_count"] = len(proj_names)
        except Exception as exc:
            batch.add_quarantine(psrc, f"ddt4all projects.json parse error: {exc}")
            st["projects_summary_rows"] = 0


# ---------------------------------------------------------------------------
# ingest(): explicit datasets + Auto-Sniffer over remaining local folders
# ---------------------------------------------------------------------------

# Dedicated ingestors / legacy-loaded / external-tool trees are not re-sniffed here.
AUTO_SKIP_PREFIXES = (
    # explicit/owned by this module or other WP18-B ingestors
    "test_tools",
    "vag/vagdroid", "vag/gnits-vag-labels", "vag/vag-blocks", "vag/wp18_deep_hunt", "vag/meb-ev-can",
    "global/tumftm-uds-decoder",
    "bmw/bmw-unified-db", "bmw/bmw-pid-data", "bmw/gtsulaia-bimmercode",
    "mercedes/wp18_deep_hunt", "mercedes/mbux-port", "mercedes/w203-canbus", "mercedes/w246",
    "mercedes/mblink", "mercedes/sprinter",
    "honda/wp18_deep_hunt",
    "hyundai/gds4all", "hyundai/wp18_deep_hunt", "hyundai/jejusoul-hkmc-evs",
    "toyota/pids", "toyota/yaris-xp90-repair", "toyota/wp18_deep_hunt",
    "ford/libretuner-mazda", "ford/cyanlabs", "ford/asbuilt-", "ford/apim-asbuilt-decode", "ford/wp18_deep_hunt",
    "stellantis/fiat_tr", "stellantis/fiat_tr/suzuki-passthru-pro", "stellantis/fiat_tr/wp18_deep_hunt",
    "ev/ovms-vehicles", "ev/evdash", "ev/byd-pid-list", "ev/mg-ev-obd-pid",
    "global/provrb-obdium", "global/css-vehicle-can-dbc-files",
    "ddt4all/ecu-json",
    # legacy builder / already indexed / non-diagnostic external tools (avoid duplicate scopes/rows & runtime)
    "automotive9", "obdex", "global/automotive9-dtc-codes",
    "bmw/ediabaslib", "bmw/ediabasx-docs-sgbd", "bmw/bmw-advanced-tools", "bmw/bimmer-json",
    "bmw/refs", "bmw/klemme15",
    "global/lucasveneno-dtc", "global/sensei-caruspex", "global/erdesigns-delphi-obd",
    "global/subaru-dit-defs", "global/meatpi-wican-fw", "global/opendbc-car",
    "global/wal33d-dtc-database", "global/pyobd", "mercedes/cbf_parsed",
    "staged/manuals_pipeline", "staged/seedkey_and_routines", "staged/google_sheets",
    # WP32/WP33 staged deep-hunt trees are ingested explicitly (wp32_ingest)
    # or quarantined via file_ledger; auto-sniffing their third-party example
    # and test DBCs would inflate the exact WP23/WP24 DBC totals.
    "staged/wp32_deep_hunt", "staged/wp33_remaining_gaps",
    "staged/wp33_v1_honda_nissan", "staged/wp33_v1_other_brands",
    # WP34 staged deep-hunt trees are ingested explicitly by wp34_ingest.py
    # (and Smart69 unlicensed lists are intentionally quarantined, never
    # auto-sniffed as bulk DTC rows).
    "staged/wp34_fiat_proxi", "staged/wp34_opel", "staged/wp34_vag",
    "staged/wp34_hkmc_coding",
    # WP35 staged deep-hunt trees are ingested explicitly by wp35_ingest.py;
    # auto-sniffing their extracted JSON/raw/repo trees would duplicate rows
    # and pull in thousands of unrelated opendbc DBC messages.
    "staged/wp35_euro_core", "staged/wp35_hkmc_cn", "staged/wp35_jp_lcv",
    "stellantis/psa-re", "stellantis/psa-re-parsed",
    "ev/zoeweb", "ev/nexon", "ev/battery-emulator",
    "ev/byd-dolphin-hacking", "ev/saic-python-client-ng", "ev/mgzsev-uk-torque-pids",
    "ev/refs",
    "renault/canze", "renault/canze-plus", "renault/k9k-pids", "renault/renault-5-e-tech-obd",
    "renault/pyclip", "renault/pyren", "renault/pyren-obd2",
    "hyundai/elantra-cn7-pids", "hyundai/hyundai-can", "hyundai/refs",
    "toyota/ddb2cat", "toyota/refs", "toyota/toyotamanuals",
    "toyota/gon7187-techstream",
    "vag/vw-eup-obd-can-logs", "vag/vw-flash", "vag/mqb-simos-logs", "vag/mqb-steering-controller",
    "vag/community_coding", "vag/pyvcds", "vag/ross-tech", "vag/vag-looker",
    "vag/vw-gte-contactorbox", "vag/mcd-diag-rs",
    "stellantis/esco-ev-obd-scanner",
    "stellantis/fca-ecu", "stellantis/multiecuscan", "stellantis/psa-ecu", "stellantis/pypsadiag",
    "stellantis/stellantis-config-messer", "stellantis/x290-body-can",
    "stellantis/alfa-giulia-stelvio-pids",
    "mercedes/7226ctrl", "mercedes/caesar-suite", "mercedes/mb-can-bus", "mercedes/mbseedkey",
    "mercedes/open-vehicle-diag", "mercedes/openstar", "mercedes/mercedes-hacking-docs",
    "ford/abraham-dbc", "ford/elm327-obd-for-mac", "honda/honda-diagnostic-suite",
    "nissan/community", "lada/carlab",
)

# caruspex and */dtc trees are intentionally included in the generic
# Auto-Sniffer pass (CSV/JSON/TSV/TXT headers) so the unified SQLite index
# covers every local dataset (WP18-B dataset_ledger UNLINKED_DATA=0).


def _auto_skip_reason(key: str) -> str | None:
    for pref in AUTO_SKIP_PREFIXES:
        if key == pref or key.startswith(pref + "/") or (pref.endswith("-") and key.startswith(pref)):
            return f"skip_list:{pref}"
    if key == "ddt4all":  # ecu-json is explicit; projects.json is explicit
        return "explicit_ddt4all"
    return None


def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    start = time.perf_counter()
    data_root = resolve_data_root(data_root).resolve()
    batch = NormalizedBatch(MODULE)
    batch.stats["data_root"] = str(data_root)
    batch.stats["module_version"] = "wp18b-1"

    # ---- A) explicit high-value datasets -----------------------------------
    t = time.perf_counter()
    _ingest_css(batch, data_root)
    batch.stats.setdefault("timing_s", {})["css"] = round(time.perf_counter() - t, 3)
    t = time.perf_counter()
    _ingest_ovms(batch, data_root)
    batch.stats.setdefault("timing_s", {})["ovms"] = round(time.perf_counter() - t, 3)
    t = time.perf_counter()
    _ingest_evdash(batch, data_root)
    batch.stats.setdefault("timing_s", {})["evdash"] = round(time.perf_counter() - t, 3)
    t = time.perf_counter()
    _ingest_byd(batch, data_root)
    batch.stats.setdefault("timing_s", {})["byd"] = round(time.perf_counter() - t, 3)
    t = time.perf_counter()
    _ingest_mg(batch, data_root)
    batch.stats.setdefault("timing_s", {})["mg"] = round(time.perf_counter() - t, 3)
    t = time.perf_counter()
    _ingest_gme(batch, data_root)
    batch.stats.setdefault("timing_s", {})["gme"] = round(time.perf_counter() - t, 3)
    t = time.perf_counter()
    _ingest_ddt4all(batch, data_root)
    batch.stats.setdefault("timing_s", {})["ddt4all"] = round(time.perf_counter() - t, 3)

    # ---- B) generic Auto-Sniffer over all remaining datasets ----------------
    t = time.perf_counter()
    auto_summary: dict[str, Any] = {
        "datasets_scanned": 0,
        "datasets_with_rows": 0,
        "datasets_zero_rows": 0,
        "rows_added": 0,
        "sources_added": 0,
        "quarantined": 0,
        "errors": 0,
        "skipped_huge": 0,
        "skipped_raw_log": 0,
        "by_dataset": {},
        "skipped_datasets": [],
    }
    datasets: list[tuple[str, Path]] = []
    if data_root.is_dir():
        for top in sorted(data_root.iterdir(), key=lambda p: p.name):
            if not top.is_dir() or top.name.startswith("."):
                continue
            if top.name == "test_tools":
                auto_summary["skipped_datasets"].append({"dataset": "test_tools", "reason": "non_vehicle_test_tools"})
                continue
            subs = sorted(
                (p for p in top.iterdir() if p.is_dir() and not p.name.startswith(".")),
                key=lambda p: p.name,
            )
            if not subs:
                datasets.append((top.name, top))
            else:
                for sub in subs:
                    datasets.append((f"{top.name}/{sub.name}", sub))
    for key, path in datasets:
        reason = _auto_skip_reason(key)
        if reason:
            auto_summary["skipped_datasets"].append({"dataset": key, "reason": reason})
            continue
        ab = auto_sniff_dataset(path, data_root)
        ast = ab.stats or {}
        auto_summary["datasets_scanned"] += 1
        rows_n = int(ast.get("rows", 0) or 0)
        if rows_n > 0:
            auto_summary["datasets_with_rows"] += 1
        else:
            auto_summary["datasets_zero_rows"] += 1
        auto_summary["rows_added"] += rows_n
        auto_summary["sources_added"] += len(ab.sources)
        auto_summary["quarantined"] += len(ab.quarantined)
        auto_summary["errors"] += int(ast.get("errors", 0) or 0)
        auto_summary["skipped_huge"] += int(ast.get("skipped_huge", 0) or 0)
        auto_summary["skipped_raw_log"] += int(ast.get("skipped_raw_log", 0) or 0)
        # merge rows
        for table, rows in ab.rows.items():
            if rows:
                batch.rows[table].extend(rows)
        # merge sources
        for skey, sval in ab.sources.items():
            if skey in batch.sources:
                batch.sources[skey]["records"] += int(sval.get("records", 0) or 0)
                if batch.sources[skey].get("license") == "unspecified" and sval.get("license"):
                    batch.sources[skey]["license"] = sval.get("license")
            else:
                batch.sources[skey] = dict(sval)
        batch.quarantined.extend(ab.quarantined)
        auto_summary["by_dataset"][key] = {
            "rows": rows_n,
            "files_seen": int(ast.get("files_seen", 0) or 0),
            "files_parsed": int(ast.get("files_parsed", 0) or 0),
            "sources": len(ab.sources),
            "quarantined": len(ab.quarantined),
            "errors": int(ast.get("errors", 0) or 0),
            "skipped_huge": int(ast.get("skipped_huge", 0) or 0),
            "skipped_raw_log": int(ast.get("skipped_raw_log", 0) or 0),
            "by_table": ast.get("by_table", {}),
            "by_format": ast.get("by_format", {}),
        }
    batch.stats["auto"] = auto_summary
    batch.stats.setdefault("timing_s", {})["auto"] = round(time.perf_counter() - t, 3)
    batch.stats["totals"] = {
        "rows": sum(len(v) for v in batch.rows.values()),
        "sources": len(batch.sources),
        "quarantined": len(batch.quarantined),
        "tables": {k: len(v) for k, v in batch.rows.items() if v},
    }
    batch.stats["elapsed_s"] = round(time.perf_counter() - start, 3)
    return batch


# ---------------------------------------------------------------------------
# --selftest
# ---------------------------------------------------------------------------


def _selftest_fixture() -> dict:
    """Create a temporary fixture folder with a sample .dbc and Torque .csv and sniff it."""
    tmp_parent = "/tmp/opencode" if Path("/tmp/opencode").is_dir() else None
    with tempfile.TemporaryDirectory(prefix="global_ev_auto_fixture_", dir=tmp_parent) as td:
        root = Path(td)
        fixture = root / "newbrand" / "newsrc"
        fixture.mkdir(parents=True)
        (fixture / "sample.dbc").write_text(
            'VERSION ""\n\nBO_ 256 EngineData: 8 ECM\n'
            ' SG_ EngineSpeed : 0|16@1+ (0.25,0) [0|8000] "rpm" ECM\n'
            ' SG_ CoolantTemp : 16|8@1+ (1,-40) [-40|215] "degC" ECM\n'
            'BO_ 512 BodyData: 8 BCM\n'
            ' SG_ DoorOpen : 0|1@1+ (1,0) [0|1] "" BCM\n',
            encoding="utf-8",
        )
        (fixture / "sample_pids.csv").write_text(
            '"Name","ShortName","ModeAndPID","Equation","Min Value","Max Value","Units","Header"\n'
            '"Sample RPM","RPM","221234","(A*256+B)/4",0,8000,"rpm","7E0"\n'
            '"Sample Voltage","VOLT","221235","A/10",0,25,"V","7E0"\n',
            encoding="utf-8",
        )
        (fixture / "LICENSE").write_text("MIT License\n\nPermission is hereby granted, free of charge, to any person obtaining a copy\n", encoding="utf-8")
        b = auto_sniff_dataset(fixture)
        counts = b.counts()
        assert isinstance(b, NormalizedBatch), "auto_sniff_dataset must return NormalizedBatch"
        assert counts.get("can_messages", 0) >= 2, f"fixture dbc not sniffed: {counts}"
        assert counts.get("dids_pids", 0) >= 2, f"fixture torque csv not sniffed: {counts}"
        assert any(r["kind"] == "dbc_message" for r in b.rows["can_messages"]), "fixture missing dbc_message row"
        assert any(r["kind"] == "torque_pid" for r in b.rows["dids_pids"]), "fixture missing torque_pid row"
        for table, rows in b.rows.items():
            for r in rows:
                assert r["source"].startswith("data/"), f"fixture row source not data/: {r['source']}"
                assert r["license"] == "MIT", f"fixture row license should be detected MIT: {r['license']}"
                assert r["confidence"] in ALLOWED_CONFIDENCE
                assert r["vehicle_verified"] == 0
        return {"fixture_rows": sum(counts.values()), "fixture_counts": counts, "fixture_sources": len(b.sources)}


def run_selftest() -> int:
    t0 = time.perf_counter()
    batch = ingest(DEFAULT_DATA_ROOT)
    assert isinstance(batch, NormalizedBatch), "ingest() must return NormalizedBatch"
    counts = batch.counts()
    total = sum(counts.values())
    assert total > 0
    assert batch.sources, "ingest() registered 0 sources"
    # contract checks
    for table, rows in batch.rows.items():
        for row in rows:
            assert row.get("vehicle_verified") == 0, f"{table}: vehicle_verified != 0"
            assert row.get("source"), f"{table}: missing source"
            assert row.get("license"), f"{table}: missing/empty license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE, f"{table}: bad confidence"
    st = batch.stats
    css = st.get("css", {})
    ovms = st.get("ovms", {})
    evdash = st.get("evdash", {})
    byd = st.get("byd", {})
    mg = st.get("mg", {})
    gme = st.get("gme", {})
    ddt = st.get("ddt4all", {})
    auto = st.get("auto", {})
    # required assertions
    assert css.get("vehicle_rows", 0) >= 806, f"css vehicles < 806: {css.get('vehicle_rows')}"
    assert css.get("dbc_files_parsed", 0) >= 917, f"css dbc parsed < 917: {css.get('dbc_files_parsed')}"
    assert css.get("uds_files_parsed", 0) == 652, f"css UDS json parsed != 652: {css.get('uds_files_parsed')}"
    assert css.get("uds_rows", 0) > 0 and css.get("dbc_rows", 0) > 0, "css rows == 0"
    assert ovms.get("raw_entries", 0) >= 621 and ovms.get("rows", 0) >= 621, f"ovms polls < 621: {ovms.get('rows')}"
    assert evdash.get("cars_parsed", 0) >= 10, f"evdash cars < 10: {evdash.get('cars_parsed')}"
    assert evdash.get("command_rows", 0) >= 1000, f"evdash command rows < 1000: {evdash.get('command_rows')}"
    assert byd.get("rows", 0) >= 16, f"byd rows < 16: {byd.get('rows')}"
    assert mg.get("fixed_rows", 0) >= 104, f"mg fixed csv rows < 104: {mg.get('fixed_rows')}"
    assert gme.get("rows", 0) == 127, f"gme sqlite rows != 127: {gme.get('rows')}"
    assert ddt.get("rows", 0) == 5674, f"ddt4all manifest != 5674: {ddt.get('rows')}"
    # todrobbins + staged troublecodes rows > 0
    todrobbins = sum(1 for r in batch.rows["dtcs"] if str(r.get("source", "")).startswith("data/global/todrobbins-dtcdb/"))
    troublecodes = sum(1 for r in batch.rows["dtcs"] if str(r.get("source", "")).startswith("data/staged/troublecodes_net/"))
    assert todrobbins > 0, "todrobbins DTC rows == 0"
    assert troublecodes > 0, "staged troublecodes_net DTC rows == 0"
    fixture = _selftest_fixture()
    elapsed = time.perf_counter() - t0
    # summary output
    print(f"global_ev_auto stats: elapsed={elapsed:.2f}s ingest_elapsed={st.get('elapsed_s')}s")
    print(
        "  css: vehicles={vehicle_rows} makes={vehicle_makes} dbc_files={dbc_files_parsed}/{dbc_files} "
        "dbc_rows={dbc_rows} uds_files={uds_files_parsed}/{uds_files} uds_raw_req={uds_raw_requests} "
        "uds_raw_sig={uds_raw_signals} uds_rows={uds_rows}".format(**css)
    )
    print(
        f"  ovms: components={ovms.get('vehicle_components')} active={ovms.get('active_components')} "
        f"tables={ovms.get('tables')} raw_entries={ovms.get('raw_entries')} rows={ovms.get('rows')}"
    )
    print(
        f"  evdash: cars={evdash.get('cars_parsed')} raw_cmds={evdash.get('raw_command_strings')} "
        f"raw_atsh={evdash.get('raw_atsh_occurrences')} active_cmds={evdash.get('active_command_strings')} "
        f"rows={evdash.get('command_rows')} (req={evdash.get('request_rows')}, resp={evdash.get('response_rows')})"
    )
    print(f"  byd: rows={byd.get('rows')} headers={byd.get('init_headers')}")
    print(f"  mg: fixed_rows={mg.get('fixed_rows')} other_rows={mg.get('other_rows')} total={mg.get('rows')}")
    print(f"  gme: rows={gme.get('rows')} readonly_uri={gme.get('readonly_uri')}")
    print(
        f"  ddt4all: files={ddt.get('files')} rows={ddt.get('rows')} ecuname={ddt.get('ecuname_found')} "
        f"obd={ddt.get('obd_found')} fallback={ddt.get('fallback_stem')} "
        f"non_generic_brand={ddt.get('brand_non_generic')} projects={ddt.get('projects_count')} "
        f"elapsed={ddt.get('elapsed_s')}s"
    )
    print(
        f"  auto: datasets_scanned={auto.get('datasets_scanned')} with_rows={auto.get('datasets_with_rows')} "
        f"zero_rows={auto.get('datasets_zero_rows')} rows={auto.get('rows_added')} "
        f"sources={auto.get('sources_added')} quarantined={auto.get('quarantined')} "
        f"errors={auto.get('errors')} skipped_huge={auto.get('skipped_huge')} "
        f"skipped_raw_log={auto.get('skipped_raw_log')} skipped_datasets={len(auto.get('skipped_datasets', []))}"
    )
    print(f"  auto DTC check: todrobbins_rows={todrobbins} staged_troublecodes_rows={troublecodes}")
    print(f"  fixture: {fixture}")
    print(f"  timing_s: {st.get('timing_s')}")
    print(batch.summary())
    print(f"global_ev_auto.selftest OK: rows={total} sources={len(batch.sources)}")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="WP18-B global/EV explicit ingestors + generic Auto-Sniffer")
    ap.add_argument("--selftest", action="store_true", help="run ingest(data) + assertions + fixture auto-sniff test")
    ap.add_argument("--stats", action="store_true", help="print compact stats JSON after ingest (no selftest asserts)")
    args = ap.parse_args(argv)
    if args.selftest:
        return run_selftest()
    if args.stats:
        b = ingest(DEFAULT_DATA_ROOT)
        print(json.dumps(b.stats, indent=2, ensure_ascii=False))
        return 0
    ap.print_help()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
