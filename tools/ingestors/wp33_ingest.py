#!/usr/bin/env python3
"""WP33 ingestor: v1 Honda/Nissan, v1 other-brands and remaining-gaps staged data.

Reads only local, gitignored files under ``data/`` and emits normalized rows
into the unified SQLite tables via :class:`NormalizedBatch`.  Every row keeps
``source``, ``license``, ``confidence``, ``tier`` and ``vehicle_verified=0``.
Never touches the network, never modifies upstream ``data/`` bytes, and never
executes discovered code/binaries.
"""

from __future__ import annotations

import argparse
import csv
import io
import json
import re
import sqlite3
import sys
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (  # type: ignore
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )
except (ImportError, ValueError):  # direct script execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "wp33_ingest"
CONF = "imported_unverified"

LIC_HONDA_REFLASH = "unlicensed-public-github"
LIC_HDS = "unlicensed-public-github"
LIC_KEIHIN = "unlicensed-public-github"
LIC_NISSAN_LEAF = "MIT"
LIC_VEHICLE_DIAG = "GPL-3.0"
LIC_MAZDA_PIDS = "unlicensed-public-gist"
LIC_MAZDA_DPF = "MIT"
LIC_FREESSM = "GPL-3.0"
LIC_LIBSSM2 = "GPL-3.0"
LIC_OBD_PROFILE = "MIT"
LIC_MUT_RE = "CC-BY-SA-4.0"
LIC_LANCER_SCAN = "MIT"
LIC_ECU_EXPLORER = "GPL-3.0"
LIC_VOLVO_TOOLKIT = "MIT"
LIC_VOLVO_VIDA = "unlicensed-public-github"
LIC_VOLVO_BIN = "NOASSERTION"
LIC_JLR_CODE = "GPL-3.0"
LIC_JLR_EXML = "unlicensed-public-github"

LIC_BMW_SGBD = "unlicensed-public-github"
LIC_BMW_BRIDGE = "GPL-3.0"
LIC_FIAT_PROXI = "Apache-2.0 + public-forum-reference"
LIC_FIAT_EVIDENCE = "Apache-2.0 + public-web-reference"
LIC_RENAULT_DF = "public-web-derived + local CanZE (personal non-commercial)"
LIC_RENAULT_ADDR = "Renault ASDH public PDFs + local ddt4all (personal non-commercial)"
LIC_RENAULT_WRITE = "local ddt4all (personal non-commercial)"
LIC_PSA_DIAGBOX = "GPL-2.0"
LIC_PSA_OTA = "GPL-3.0"
LIC_PSA_UDSMAP = "Proprietary repo LICENSE; per-entry MIT/GPL-3.0"
LIC_TOYOTA_CATALOG = "unlicensed-public-github"
LIC_TOYOTA_MIT = "MIT"
LIC_CANAIR = "CC-BY-4.0"
LIC_CN_OEM = "OEM copyrighted service manual; local gitignored reference only"
LIC_CN_DERIVED = "OEM manual extracted; local gitignored reference only"
LIC_TOGG = "public Togg official/community docs; local gitignored reference only"
LIC_BYD_RE = "unlicensed-public-github"
LIC_CHERY_FCAR = "FCAR public diagnostic function-list PDFs (local reference only)"


# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------
def _rel(data_root: Path, path: Path) -> str:
    try:
        return "data/" + path.resolve().relative_to(Path(data_root).resolve()).as_posix()
    except Exception:
        return "data/" + path.name


def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def _read_json(path: Path) -> Any:
    try:
        return json.loads(_read_text(path))
    except Exception:
        return None


def _norm_hex(value: Any) -> str:
    if value is None:
        return ""
    s = str(value).strip().upper()
    s = re.sub(r"^0X", "", s)
    s = re.sub(r"[^0-9A-F]", "", s)
    return s


def _int_hex(value: Any) -> int | None:
    if value is None or isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value if value > 0 else None
    s = str(value).strip().lower()
    if not s:
        return None
    m = re.match(r"^0x([0-9a-f]+)$", s)
    if m:
        try:
            return int(m.group(1), 16)
        except ValueError:
            return None
    try:
        return int(s, 10)
    except ValueError:
        return None


def _source(batch: NormalizedBatch, src: str, kind: str, title: str, lic: str,
            records: int, url: str | None = None, notes: str | None = None) -> None:
    if records > 0:
        batch.add_source(src, kind=kind, title=title, license=lic, confidence=CONF,
                         tier="wp33", url=url, notes=notes, records=records)


# ---------------------------------------------------------------------------
# 1. WP33 v1 Honda / Nissan
# ---------------------------------------------------------------------------
def _ingest_honda_nissan(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged" / "wp33_v1_honda_nissan"
    stats: dict[str, int] = {}
    if not base.is_dir():
        return stats

    # --- HondaReflashTool ECUS_KEYS.txt (4,749 keys) ----------------------
    p = base / "HondaReflashTool" / "ECUS_KEYS.txt"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        for idx, line in enumerate(_read_text(p).splitlines(), 1):
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            parts = line.split("|")
            if len(parts) < 2:
                continue
            part_no = parts[0].strip().upper()
            key_raw = parts[1].strip()
            suffix = parts[2].strip() if len(parts) > 2 else ""
            m = re.fullmatch(r"([0-9A-Fa-f]{12})", key_raw)
            if not m:
                continue
            k = m.group(1).upper()
            k0, k1, k2 = k[0:4], k[4:8], k[8:12]
            rows.append({
                "kind": "wp33_honda_ecu_key",
                "identifier": f"{part_no}#{idx:05d}",
                "name": part_no,
                "provider": "HondaReflashTool",
                "access_level": "0x27 0x01",
                "seed_length": 16,
                "key_length": 16,
                "brand": "honda",
                "scope": "honda_reflash_ecus_keys",
                "keys": json_compact({"k0": k0, "k1": k1, "k2": k2, "raw": k}),
                "aliases": [part_no, f"{part_no}|{k}|{suffix}"],
                "extra": json_compact({
                    "format": "honda_reflash_ecus_keys",
                    "part_number": part_no,
                    "key12": k,
                    "suffix": suffix,
                    "k0": k0, "k1": k1, "k2": k2,
                    "formula": "(((k2 != 0 ? (seed * k1) % k2 : seed * k1) ^ (seed + k0)) & 0xFFFF)",
                    "file": src,
                    "line": idx,
                    "vehicle_verified": False,
                }),
            })
        batch.add_rows("seedkey_refs", rows, source=src, license=LIC_HONDA_REFLASH, confidence=CONF, tier="wp33_honda")
        _source(batch, src, "wp33_honda_reflash_ecus_keys", "HondaReflashTool ECUS_KEYS.txt (Honda/Acura 0x27 0x01 keys)",
                LIC_HONDA_REFLASH, len(rows))
        stats["honda_ecus_keys"] = len(rows)

    # --- BootLoaderSumBytesList.txt ----------------------------------------
    p = base / "HondaReflashTool" / "BootLoaderSumBytesList.txt"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        for idx, line in enumerate(_read_text(p).splitlines(), 1):
            line = line.strip()
            if not line or "|" not in line:
                continue
            part_no, _, total = line.partition("|")
            part_no = part_no.strip().upper()
            total = total.strip()
            if not part_no:
                continue
            rows.append({
                "kind": "wp33_honda_bootloader_sum",
                "identifier": f"{part_no}#{idx:05d}",
                "name": part_no,
                "brand": "honda",
                "scope": "honda_reflash_bootloader_sums",
                "part_number": part_no,
                "platform": "HondaReflashTool",
                "extra": json_compact({
                    "format": "honda_reflash_bootloader_sum",
                    "part_number": part_no,
                    "sum_decimal": total,
                    "file": src,
                    "line": idx,
                    "vehicle_verified": False,
                }),
            })
        batch.add_rows("ecus", rows, source=src, license=LIC_HONDA_REFLASH, confidence=CONF, tier="wp33_honda")
        _source(batch, src, "wp33_honda_reflash_bootloader_sums", "HondaReflashTool BootLoaderSumBytesList.txt",
                LIC_HONDA_REFLASH, len(rows))
        stats["honda_bootloader_sums"] = len(rows)

    # --- OBD2.txt (1,445 rows) ---------------------------------------------
    p = base / "HondaReflashTool" / "OBD2.txt"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        for line in _read_text(p).splitlines():
            line = line.strip()
            if not line or "," not in line:
                continue
            code, desc = line.split(",", 1)
            code = code.strip().upper()
            if not re.match(r"^[PBCU][0-9A-F]{4}$", code):
                continue
            rows.append({
                "code": code,
                "brand": "honda",
                "scope": "honda_reflash_obd2",
                "title": desc.strip()[:400] or code,
                "description": desc.strip()[:2000] or None,
                "extra": json_compact({"format": "honda_reflash_obd2_txt", "file": src, "vehicle_verified": False}),
            })
        batch.add_rows("dtcs", rows, source=src, license=LIC_HONDA_REFLASH, confidence=CONF, tier="wp33_honda")
        _source(batch, src, "wp33_honda_reflash_obd2_txt", "HondaReflashTool OBD2.txt (1,445 P-codes)",
                LIC_HONDA_REFLASH, len(rows))
        stats["honda_obd2_dtcs"] = len(rows)

    # --- Class_Cypher.cs: 0x27 0x01 / 0x41 algorithm references ------------
    p = base / "HondaReflashTool" / "Class_Cypher.cs"
    src = _rel(data_root, p)
    if p.is_file():
        algos = [
            ("HONDA_0X27_01_GETKEY01", "0x27 0x01", "GetKey01 16-bit Honda seed/key",
             "key = (((k2 != 0 ? (seed * k1) % k2 : seed * k1) ^ (seed + k0)) & 0xFFFF)"),
            ("HONDA_0X27_41_GETKEY41", "0x27 0x41", "GetKey41 32-bit Honda seed/key",
             "num6=rotl32(KeyBytes1+seed,r1); num7=rotr32(KeyBytes2+seed,r2); "
             "key=(num6 ^ num7 ^ ((seed & 0xFFFF)*(seed >> 16))) + FinalAdder"),
        ]
        rows = []
        for ident, level, name, formula in algos:
            rows.append({
                "kind": "wp33_honda_seedkey_algorithm",
                "identifier": ident,
                "name": name,
                "provider": "HondaReflashTool",
                "access_level": level,
                "brand": "honda",
                "scope": "honda_reflash_algorithms",
                "keys": json_compact([]),
                "extra": json_compact({
                    "format": "honda_reflash_cypher_ref",
                    "file": src,
                    "formula": formula,
                    "note": "Algorithm reference only; reference tests must stay read-only/offline.",
                    "vehicle_verified": False,
                }),
            })
        batch.add_rows("seedkey_refs", rows, source=src, license=LIC_HONDA_REFLASH, confidence=CONF, tier="wp33_honda")
        _source(batch, src, "wp33_honda_reflash_cypher", "HondaReflashTool Class_Cypher.cs 0x27 0x01/0x41 refs",
                LIC_HONDA_REFLASH, len(rows))
        stats["honda_cypher_refs"] = len(rows)
        # Observed UDS service sequences (reference only; 10 02/31 blocked in real tiers)
        seq_rows = [{
            "kind": "wp33_honda_reflash_session",
            "identifier": "HONDA_REFLASH_UDS_SERVICE_SEQUENCE",
            "name": "HondaReflashTool observed UDS service sequence",
            "description": "10 03 extended session; 10 02 programming session (blocked in real tiers); "
                           "27 01/03/05/35/41 security; 31 01 FF00/FF01 erase/flash (reference only, blocked).",
            "brand": "honda",
            "scope": "honda_reflash_algorithms",
            "routine_id": "FF00;FF01",
            "options": json_compact({"extended": "10 03", "programming_blocked": "10 02",
                                     "security": ["27 01", "27 03", "27 05", "27 35", "27 41"],
                                     "routines_blocked": ["31 01 FF 00", "31 01 FF 01"]}),
            "procedure": "Reference only. Read-only tier allows 10 03; 10 02/31 01 are blocked in --mode real.",
            "extra": json_compact({"format": "honda_reflash_uds_sequence", "file": src, "vehicle_verified": False}),
        }]
        batch.add_rows("routines", seq_rows, source=src, license=LIC_HONDA_REFLASH, confidence=CONF, tier="wp33_honda")
        stats["honda_reflash_sequences"] = len(seq_rows)

    # --- honda-hds-help/Help.html (20,315 unique mnemonics) ----------------
    p = base / "honda-hds-help" / "Help.html"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        html = _read_text(p)
        matches = list(re.finditer(r'<p class="mnemonic">(.*?)</p>', html, re.S))
        strip_tags = re.compile(r"<[^>]+>")
        for idx, m in enumerate(matches):
            mnem = re.sub(r"\s+", " ", strip_tags.sub(" ", m.group(1))).strip()
            if not mnem:
                continue
            start = m.end()
            end = matches[idx + 1].start() if idx + 1 < len(matches) else min(len(html), start + 4000)
            frag = html[start:min(end, start + 8000)]
            text = re.sub(r"\s+", " ", strip_tags.sub(" ", frag)).strip()
            rows.append({
                "kind": "wp33_honda_hds_mnemonic",
                "identifier": mnem[:500],
                "title": mnem[:300],
                "path": src,
                "url": "https://github.com/alexey-bass/honda-hds-help",
                "chars": len(text),
                "keywords": json_compact({"mnemonic": mnem}),
                "content": text[:4000] or None,
                "brand": "honda",
                "scope": "honda_hds_help",
                "extra": json_compact({"format": "honda_hds_help_mnemonic", "file": src,
                                        "index": idx, "vehicle_verified": False}),
            })
        batch.add_rows("manuals", rows, source=src, license=LIC_HDS, confidence=CONF, tier="wp33_honda")
        _source(batch, src, "wp33_honda_hds_help_html", "Honda HDS Help.html (20,315 mnemonics)",
                LIC_HDS, len(rows), url="https://github.com/alexey-bass/honda-hds-help")
        stats["honda_hds_mnemonics"] = len(rows)

    # --- Honda Keihin K-Line trace TXT -------------------------------------
    p = base / "Honda_Keihin_KLine_Protocol" / "REQUEST - RESPONSE ECU HONDA K25 901.txt"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        req = None
        seq = 0
        for line in _read_text(p).splitlines():
            line = line.strip()
            if line.lower().startswith("request"):
                req = line.split(":", 1)[1].strip() if ":" in line else line
            elif line.lower().startswith("response") and req is not None:
                resp = line.split(":", 1)[1].strip() if ":" in line else line
                seq += 1
                rows.append({
                    "kind": "wp33_honda_keihin_kline_exchange",
                    "identifier": f"K25_901:{seq:03d}:{req}"[:220],
                    "name": f"Keihin K-Line request/response #{seq}",
                    "bus": "K-Line 10400bps",
                    "content": f"request={req} response={resp}",
                    "fields_json": json_compact({"request": req, "response": resp}),
                    "brand": "honda",
                    "vehicle": "Honda K25 901 ECU",
                    "scope": "honda_keihin_kline",
                    "extra": json_compact({"format": "honda_keihin_kline_trace", "file": src,
                                            "sequence": seq, "vehicle_verified": False}),
                })
                req = None
        batch.add_rows("can_messages", rows, source=src, license=LIC_KEIHIN, confidence=CONF, tier="wp33_honda")
        _source(batch, src, "wp33_honda_keihin_kline_trace", "Honda Keihin K-Line K25 901 request/response trace",
                LIC_KEIHIN, len(rows))
        stats["honda_keihin_frames"] = len(rows)

    # --- VehicleDiagnostic parameterDatabase.js (30 params) ----------------
    p = base / "VehicleDiagnostic" / "parameterDatabase.js"
    src = _rel(data_root, p)
    if p.is_file():
        text = _read_text(p)
        # Restrict to initializeDatabase() body before class methods.
        start = text.find("initializeDatabase()")
        end = text.find("validateParameter", start) if start >= 0 else -1
        block = text[start:end] if start >= 0 and end > start else text[:12000]
        brand_map = {"vw": "volkswagen", "nissan": "nissan", "standard": "generic"}
        rows = []
        cur_brand = None
        cur_module = None
        lines = block.splitlines()
        i = 0
        while i < len(lines):
            line = lines[i]
            mb = re.match(r"^      ([a-zA-Z0-9_]+):\s*\{\s*$", line)
            if mb and mb.group(1) in brand_map:
                cur_brand = brand_map[mb.group(1)]
                cur_module = None
                i += 1
                continue
            mm = re.match(r"^        ([a-zA-Z0-9_]+):\s*\{\s*$", line)
            if mm and cur_brand:
                cur_module = mm.group(1)
                i += 1
                continue
            pid_m = re.match(r"^          '(0x[0-9A-Fa-f]+)':\s*\{(.*)$", line)
            if pid_m and cur_brand:
                pid = pid_m.group(1).upper()
                body = pid_m.group(2)
                # Single-line standard PID entries close on the same line.
                single_line = "}" in body
                j = i
                if not single_line:
                    # collect until matching closing brace at indentation 10
                    j = i + 1
                    while j < len(lines) and not re.match(r"^          \},?\s*$", lines[j]):
                        if re.match(r"^          '0x", lines[j]):
                            break
                        body += " " + lines[j].strip()
                        j += 1
                # parse simple key: value pairs
                def grab(field: str) -> str | None:
                    fm = re.search(rf"{field}:\s*'([^']*)'", body)
                    if fm:
                        return fm.group(1)
                    fm = re.search(rf"{field}:\s*([-0-9.]+)", body)
                    if fm:
                        return fm.group(1)
                    fm = re.search(rf"{field}:\s*(true|false)", body)
                    return fm.group(1) if fm else None
                name = grab("name") or pid
                desc = grab("description") or name
                unit = grab("unit")
                data_type = grab("dataType")
                mn = grab("min")
                mx = grab("max")
                rows.append({
                    "kind": "wp33_vehicle_diagnostic_param",
                    "identifier": f"{cur_brand}:{cur_module}:{pid}",
                    "name": name[:240],
                    "description": desc[:1000],
                    "brand": cur_brand,
                    "scope": f"vehicle_diagnostic:{cur_module}",
                    "header": "7E0",
                    "ecu": cur_module,
                    "unit": unit,
                    "formula": f"dataType={data_type}; min={mn}; max={mx}",
                    "min_value": mn,
                    "max_value": mx,
                    "aliases": [pid],
                    "extra": json_compact({"format": "vehicle_diagnostic_js_param",
                                            "param_id": pid, "module": cur_module,
                                            "raw_body": body[:800], "file": src,
                                            "vehicle_verified": False}),
                })
                i = j + 1
                continue
            i += 1
        batch.add_rows("dids_pids", rows, source=src, license=LIC_VEHICLE_DIAG, confidence=CONF, tier="wp33_vehicle_diag")
        _source(batch, src, "wp33_vehicle_diagnostic_param_js", "VehicleDiagnostic parameterDatabase.js (30 params)",
                LIC_VEHICLE_DIAG, len(rows))
        stats["vehicle_diagnostic_params"] = len(rows)

    return stats


# ---------------------------------------------------------------------------
# 2. WP33 v1 other brands (Mazda, Suzuki, Subaru, Mitsubishi, Volvo, JLR)
# ---------------------------------------------------------------------------
def _parse_volvo_yaml_params(batch: NormalizedBatch, data_root: Path, path: Path,
                             src: str, lic: str) -> int:
    """Minimal stdlib parser for VolvoDiagToolkit P1 parameter YAML files."""
    text = _read_text(path)
    lines = text.splitlines()
    rows = []
    in_params = False
    cur: dict[str, Any] | None = None

    def flush() -> None:
        nonlocal cur
        if not cur:
            cur = None
            return
        key = cur.get("key") or cur.get("identifier") or cur.get("name")
        if not key:
            cur = None
            return
        ident = str(cur.get("identifier") or key)
        enc = cur.get("encoding") or ""
        formula_parts = [enc] if enc else []
        if cur.get("status"):
            formula_parts.append(f"status={cur['status']}")
        rows.append({
            "kind": "wp33_volvo_p1_param",
            "identifier": f"{key}:{ident}"[:220],
            "name": str(cur.get("name") or key)[:240],
            "description": str(cur.get("source") or cur.get("name") or key)[:900],
            "brand": "volvo",
            "scope": f"volvo_p1:{path.stem}",
            "header": str(cur.get("group") or ""),
            "ecu": cur.get("ecu"),
            "unit": cur.get("unit"),
            "formula": "; ".join(formula_parts) or None,
            "aliases": [key, ident],
            "extra": json_compact({
                "format": "volvo_p1_yaml_param",
                "file": src,
                "yaml_key": key,
                "identifier": ident,
                "group": cur.get("group"),
                "protocol": cur.get("protocol"),
                "encoding": enc,
                "status": cur.get("status"),
                "vehicle_verified": False,
            }),
        })
        cur = None

    for raw in lines:
        line = raw.rstrip()
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if re.match(r"^parameters:\s*$", stripped):
            in_params = True
            continue
        if in_params and re.match(r"^[a-zA-Z_][a-zA-Z0-9_]*:\s*", stripped) and not line.startswith(" "):
            # top-level section after parameters
            flush()
            in_params = False
            continue
        if not in_params:
            continue
        m = re.match(r"^  ([A-Za-z0-9_./-]+):\s*$", line)
        if m:
            flush()
            cur = {"key": m.group(1)}
            continue
        if cur is None:
            continue
        m = re.match(r"^    ([a-z_]+):\s*(.*)$", line)
        if not m:
            continue
        k, v = m.group(1), m.group(2).strip()
        if v.startswith('"'):
            try:
                v = json.loads(v)
            except Exception:
                v = v.strip('"')
        elif v.startswith("'") and v.endswith("'"):
            v = v[1:-1]
        cur[k] = v
    flush()
    if rows:
        batch.add_rows("dids_pids", rows, source=src, license=lic, confidence=CONF, tier="wp33_volvo")
    return len(rows)


def _parse_volvo_yaml_ecus(batch: NormalizedBatch, data_root: Path, path: Path,
                           src: str, lic: str) -> tuple[int, int]:
    text = _read_text(path)
    rows_topo = []
    rows_ecu = []
    cur = None
    for raw in text.splitlines():
        line = raw.rstrip()
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if re.match(r"^ecus:\s*$", stripped):
            if cur:
                _emit_volvo_ecu(batch, data_root, cur, rows_topo, rows_ecu, src, lic)
            cur = None
            continue
        if not line.startswith(" ") and not stripped.startswith("-"):
            if cur:
                _emit_volvo_ecu(batch, data_root, cur, rows_topo, rows_ecu, src, lic)
                cur = None
            continue
        m = re.match(r"^  ([A-Za-z0-9_]+):\s*$", line)
        if m:
            if cur:
                _emit_volvo_ecu(batch, data_root, cur, rows_topo, rows_ecu, src, lic)
            cur = {"name": m.group(1)}
            continue
        if cur is not None:
            kv = re.match(r"^    ([a-z_]+):\s*(.*)$", line)
            if kv:
                cur[kv.group(1)] = kv.group(2).strip().strip('"')
    if cur:
        _emit_volvo_ecu(batch, data_root, cur, rows_topo, rows_ecu, src, lic)
    if rows_topo:
        batch.add_rows("ecu_topology", rows_topo, source=src, license=lic, confidence=CONF, tier="wp33_volvo")
    if rows_ecu:
        batch.add_rows("ecus", rows_ecu, source=src, license=lic, confidence=CONF, tier="wp33_volvo")
    return len(rows_topo) + len(rows_ecu), len(rows_topo)


def _emit_volvo_ecu(batch: NormalizedBatch, data_root: Path, cur: dict, rows_topo: list,
                    rows_ecu: list, src: str, lic: str) -> None:
    name = cur.get("name")
    tx = _int_hex(cur.get("tx"))
    rx = _int_hex(cur.get("rx"))
    if not name or not tx or not rx:
        return
    addr = "29bit" if (tx > 0x7FF or rx > 0x7FF) else "11bit"
    rows_topo.append({
        "brand": "volvo",
        "ecu_name": f"Volvo P1 {name}",
        "protocol": "CAN",
        "tx_id": tx,
        "rx_id": rx,
        "addressing": addr,
        "bus": f"bus{cur.get('bus', '')}",
        "scope": "volvo_p1_yaml",
        "extra": json_compact({
            "format": "volvo_p1_yaml_ecu",
            "volvo_group": cur.get("volvo_group"),
            "baudrate": cur.get("baudrate"),
            "description": cur.get("description"),
            "file": src,
            "vehicle_verified": False,
        }),
    })
    rows_ecu.append({
        "kind": "wp33_volvo_p1_ecu",
        "identifier": f"VOLVO_P1:{name}",
        "name": name,
        "brand": "volvo",
        "scope": "volvo_p1_yaml",
        "platform": "P1 (V50)",
        "tx_id": f"0x{tx:X}",
        "rx_id": f"0x{rx:X}",
        "protocol": cur.get("protocol") or "volvo",
        "extra": json_compact({"format": "volvo_p1_yaml_ecu", "file": src,
                                "baudrate": cur.get("baudrate"), "vehicle_verified": False}),
    })


def _ingest_other_brands(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged" / "wp33_v1_other_brands"
    stats: dict[str, int] = {}
    if not base.is_dir():
        return stats

    # --- Mazda mazda-dpf-logger src/pids.rs (14 PIDs + 4 EGT names) --------
    p = base / "mazda" / "mazda-dpf-logger" / "src" / "pids.rs"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        text = _read_text(p)
        for m in re.finditer(
            r'Pid\s*\{\s*command:\s*"([0-9A-Fa-f]+)",\s*name:\s*"([^"]+)",\s*unit:\s*"([^"]*)",\s*length:\s*(\d+),',
            text, re.S,
        ):
            cmd, name, unit, length = m.group(1).upper(), m.group(2), m.group(3), m.group(4)
            rows.append({
                "kind": "wp33_mazda_dpf_logger_pid",
                "identifier": f"{cmd}:{name}"[:220],
                "name": name,
                "description": f"Mazda DPF logger {name}",
                "brand": "mazda",
                "scope": "mazda_dpf_logger",
                "header": "7E0",
                "ecu": "ECM",
                "unit": unit or None,
                "formula": f"length={length}; decode in Rust source",
                "aliases": [cmd],
                "extra": json_compact({"format": "mazda_dpf_logger_pid", "command": cmd,
                                        "length": int(length), "file": src,
                                        "vehicle_verified": False}),
            })
        for egt in re.findall(r'"(exhaust_temperature_bank1[^"]*)"', text):
            rows.append({
                "kind": "wp33_mazda_dpf_logger_egt",
                "identifier": f"EGT:{egt}",
                "name": egt,
                "description": "Mazda DPF logger EGT name constant",
                "brand": "mazda",
                "scope": "mazda_dpf_logger",
                "extra": json_compact({"format": "mazda_dpf_logger_egt_name", "file": src,
                                        "vehicle_verified": False}),
            })
        batch.add_rows("dids_pids", rows, source=src, license=LIC_MAZDA_DPF, confidence=CONF, tier="wp33_mazda")
        _source(batch, src, "wp33_mazda_dpf_logger_pids", "mazda-dpf-logger pids.rs", LIC_MAZDA_DPF, len(rows))
        stats["mazda_dpf_logger_pids"] = len(rows)

    # --- Mazda agronick_mazda_pids.csv (51 PIDs) ---------------------------
    p = base / "mazda" / "agronick_mazda_pids.csv"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        text = _read_text(p).lstrip("\ufeff")
        reader = csv.DictReader(io.StringIO(text))
        # normalize spaced/quoted header names (header has ' "Name", "ShortName", ... ')
        def _hkey(k: str | None) -> str:
            return (k or "").strip().strip('"').strip()
        for idx, raw_row in enumerate(reader, 2):
            row = {_hkey(k): (v or "").strip().strip('"').strip() for k, v in raw_row.items()}
            name = row.get("Name") or ""
            pid = row.get("ModeAndPID") or ""
            if not name or not pid:
                continue
            rows.append({
                "kind": "wp33_mazda_agronick_pid",
                "identifier": f"{pid}:{row.get('ShortName') or name}:{idx}"[:220],
                "name": name[:240],
                "description": f"{name} ({pid})",
                "brand": "mazda",
                "scope": "mazda_agronick_gist",
                "header": row.get("Header") or None,
                "ecu": row.get("Header") or None,
                "unit": row.get("Units") or None,
                "formula": row.get("Equation") or None,
                "min_value": row.get("Min Value") or None,
                "max_value": row.get("Max Value") or None,
                "aliases": [pid, row.get("ShortName") or name],
                "extra": json_compact({"format": "mazda_agronick_torque_csv", "file": src,
                                        "row": idx, "raw": row, "vehicle_verified": False}),
            })
        batch.add_rows("dids_pids", rows, source=src, license=LIC_MAZDA_PIDS, confidence=CONF, tier="wp33_mazda")
        _source(batch, src, "wp33_mazda_agronick_pids_csv", "agronick Mazda PID gist CSV (51 rows)",
                LIC_MAZDA_PIDS, len(rows))
        stats["mazda_agronick_pids"] = len(rows)

    # --- Subaru FreeSSM XML definitions ------------------------------------
    fdir = base / "subaru" / "FreeSSM" / "definitions"
    for xml_path in sorted(fdir.glob("*.xml")):
        src = _rel(data_root, xml_path)
        raw = _read_text(xml_path)
        # AirConditioning.xml contains unescaped &F inside FORMULA
        safe = re.sub(r"&(?!(?:amp|lt|gt|quot|apos);)", "&amp;", raw)
        try:
            root = ET.fromstring(safe)
        except Exception as exc:
            batch.add_quarantine(src, f"FreeSSM XML parse error: {exc}")
            continue
        if xml_path.name == "J2534libs.xml":
            n = 0
            for lib in root.findall(".//J2534LIB") or ([root] if root.tag == "J2534LIB" else []):
                n += 1
                batch.add_row("manuals", {
                    "kind": "wp33_subaru_freessm_j2534_config",
                    "identifier": f"FREESSM_J2534_{n}",
                    "title": f"FreeSSM J2534 config {lib.attrib.get('name', '')}",
                    "path": src,
                    "chars": len(raw),
                    "keywords": json_compact({}),
                    "content": raw[:2000],
                    "brand": "subaru",
                    "scope": "subaru_freessm_j2534",
                    "extra": json_compact({"format": "freessm_j2534_xml", "file": src,
                                            "attrib": dict(lib.attrib), "vehicle_verified": False}),
                }, source=src, license=LIC_FREESSM, confidence=CONF, tier="wp33_subaru")
            _source(batch, src, "wp33_subaru_freessm_j2534_xml", "FreeSSM J2534libs.xml",
                    LIC_FREESSM, n)
            continue

        # Build DATA_COMMON reference maps
        mb_catalog: dict[str, dict] = {}
        sw_catalog: dict[str, dict] = {}
        dc_catalog: dict[str, dict] = {}
        dc_common = root.find("DATA_COMMON")
        if dc_common is not None:
            for mb in dc_common.findall("MB"):
                mid = mb.attrib.get("id", "")
                mb_catalog[mid] = {
                    "unit": (mb.findtext("UNIT") or "").strip(),
                    "formula": (mb.findtext("FORMULA") or "").strip(),
                    "precision": (mb.findtext("PRECISION") or "").strip(),
                    "title_en": next((t.text or "" for t in mb.findall("TITLE") if t.attrib.get("lang") in ("en", "all")), ""),
                    "title_de": next((t.text or "" for t in mb.findall("TITLE") if t.attrib.get("lang") == "de"), ""),
                    "title_tr": next((t.text or "" for t in mb.findall("TITLE") if t.attrib.get("lang") == "tr"), ""),
                }
            for sw in dc_common.findall("SW"):
                sw_catalog[sw.attrib.get("id", "")] = {
                    "unit": (sw.findtext("UNIT") or "").strip(),
                    "title_en": next((t.text or "" for t in sw.findall("TITLE") if t.attrib.get("lang") in ("en", "all")), ""),
                }
            for dc in dc_common.findall("DC"):
                did = dc.attrib.get("id", "")
                dc_catalog[did] = {
                    "code": (dc.findtext("CODE") or did).strip(),
                    "title": next((t.text or "" for t in dc.findall("TITLE")), ""),
                    "value": (dc.findtext("VALUE") or "").strip(),
                }

        mb_rows, sw_rows, dc_rows = [], [], []
        mb_idx = sw_idx = dc_idx = 0

        # Build parent map once for ID context
        parent_map = {c: p for p in root.iter() for c in p}

        def _context(el: ET.Element) -> dict:
            ctx = {}
            cur = parent_map.get(el)
            while cur is not None:
                if cur.tag == "ID_BYTE3":
                    ctx["id3"] = (cur.attrib.get("value_start") or cur.attrib.get("value") or
                                  f"{cur.attrib.get('value_start','')}..{cur.attrib.get('value_end','')}")
                    y = cur.findtext("YEAR")
                    if y:
                        ctx["year"] = y.strip()
                    mn = cur.findtext("MODELNAME") or cur.findtext("MODEL")
                    if mn:
                        ctx["model"] = mn.strip()
                    sd = cur.findtext("SYSTEMDESCRIPTION")
                    if sd:
                        ctx["description"] = sd.strip()
                elif cur.tag == "ID_BYTE2":
                    ctx["id2"] = cur.attrib.get("value", "")
                elif cur.tag == "ID_BYTE1":
                    ctx["id1"] = cur.attrib.get("value", "")
                    break
                cur = parent_map.get(cur)
            return ctx

        # Emit one row per MB occurrence
        for mb in root.iter("MB"):
            mb_idx += 1
            mid = mb.attrib.get("id", "")
            cat = mb_catalog.get(mid, {})
            ctx = _context(mb)
            addr = (mb.findtext("ADDRESS") or "").strip()
            name = cat.get("title_en") or (mb.findtext("TITLE") or "").strip() or mid
            mb_rows.append({
                "kind": "wp33_subaru_ssm1_mb",
                "identifier": f"{xml_path.stem}:MB:{mb_idx}:{mid}"[:220],
                "name": name[:240],
                "description": cat.get("title_de") or name,
                "brand": "subaru",
                "scope": f"subaru_ssm1:{xml_path.stem}",
                "header": addr or None,
                "ecu": ctx.get("id2") or ctx.get("id1") or None,
                "unit": cat.get("unit") or None,
                "formula": cat.get("formula") or None,
                "aliases": [mid, addr] if addr else [mid],
                "extra": json_compact({
                    "format": "subaru_freessm_ssm1_mb",
                    "mb_id": mid,
                    "address": addr,
                    "precision": cat.get("precision"),
                    "title_de": cat.get("title_de"),
                    "title_tr": cat.get("title_tr"),
                    "context": ctx,
                    "file": src,
                    "vehicle_verified": False,
                }),
            })
        # SW occurrences
        for sw in root.iter("SW"):
            sw_idx += 1
            sid = sw.attrib.get("id", "")
            cat = sw_catalog.get(sid, {})
            ctx = _context(sw)
            par = parent_map.get(sw)
            addr = ""
            if par is not None and par.tag == "SWBLOCK":
                addr = (par.findtext("ADDRESS") or "").strip()
            bit = (sw.findtext("BIT") or "").strip()
            sw_rows.append({
                "kind": "wp33_subaru_ssm1_sw",
                "identifier": f"{xml_path.stem}:SW:{sw_idx}:{sid}"[:220],
                "name": (cat.get("title_en") or sid)[:240],
                "description": (sw.findtext("TITLE") or sid)[:500],
                "brand": "subaru",
                "scope": f"subaru_ssm1:{xml_path.stem}",
                "header": addr or None,
                "ecu": ctx.get("id2") or ctx.get("id1") or None,
                "unit": cat.get("unit") or None,
                "formula": f"bit={bit}" if bit else None,
                "aliases": [sid],
                "extra": json_compact({"format": "subaru_freessm_ssm1_sw", "sw_id": sid,
                                        "address": addr, "bit": bit, "context": ctx,
                                        "file": src, "vehicle_verified": False}),
            })
        # DC occurrences (diagnostic codes)
        for dc in root.iter("DC"):
            dc_idx += 1
            did = dc.attrib.get("id", "")
            cat = dc_catalog.get(did, {})
            ctx = _context(dc)
            par = parent_map.get(dc)
            # nearest DCBLOCK address
            pcur = par
            addr = ""
            while pcur is not None:
                if pcur.tag == "DCBLOCK":
                    addr = (pcur.findtext("ADDRESS") or "").strip()
                    break
                pcur = parent_map.get(pcur)
            code = (dc.findtext("CODE") or cat.get("code") or did).strip()
            if not code:
                continue
            title = (dc.findtext("TITLE") or cat.get("title") or f"SSM1 diagnostic code {did}").strip()
            dc_rows.append({
                "code": code[:32],
                "brand": "subaru",
                "scope": f"subaru_ssm1_dc:{xml_path.stem}",
                "title": title[:400],
                "description": f"FreeSSM SSM1 diagnostic code {did} ({title})",
                "extra": json_compact({
                    "format": "subaru_freessm_ssm1_dc",
                    "dc_id": did,
                    "address": addr,
                    "value": (dc.findtext("VALUE") or "").strip(),
                    "bit": (dc.findtext("BIT") or "").strip(),
                    "context": ctx,
                    "file": src,
                    "vehicle_verified": False,
                }),
            })
        total = len(mb_rows) + len(sw_rows) + len(dc_rows)
        if mb_rows:
            batch.add_rows("dids_pids", mb_rows, source=src, license=LIC_FREESSM, confidence=CONF, tier="wp33_subaru")
        if sw_rows:
            batch.add_rows("dids_pids", sw_rows, source=src, license=LIC_FREESSM, confidence=CONF, tier="wp33_subaru")
        if dc_rows:
            batch.add_rows("dtcs", dc_rows, source=src, license=LIC_FREESSM, confidence=CONF, tier="wp33_subaru")
        _source(batch, src, "wp33_subaru_freessm_ssm1_xml", f"FreeSSM {xml_path.name}",
                LIC_FREESSM, total)
        stats[f"freessm_{xml_path.stem}"] = total

    # --- Mitsubishi obd-profile-logger JSON profiles ----------------------
    prof_dir = base / "mitsubishi" / "obd-profile-logger" / "profiles"
    for prof_path in sorted(prof_dir.rglob("*.json")):
        obj = _read_json(prof_path)
        if not isinstance(obj, dict) or "blocks" not in obj:
            continue
        src = _rel(data_root, prof_path)
        brand = "mitsubishi" if "mitsubishi" in src.lower() else "generic"
        rows = []
        # transport modules -> topology + ecus rows
        topo_rows, ecu_rows = [], []
        for mod in (obj.get("transport") or {}).get("modules") or []:
            if not isinstance(mod, dict):
                continue
            tx = _int_hex(mod.get("requestHeader"))
            rx = _int_hex(mod.get("responseHeader"))
            if tx and rx:
                topo_rows.append({
                    "brand": brand,
                    "ecu_name": f"{obj.get('id', prof_path.stem)} {mod.get('name', 'ECU')}",
                    "protocol": "CAN",
                    "tx_id": tx,
                    "rx_id": rx,
                    "addressing": "29bit" if (tx > 0x7FF or rx > 0x7FF) else "11bit",
                    "bus": "OBD-II CAN",
                    "scope": f"wp33_obd_profile:{obj.get('id', prof_path.stem)}",
                    "extra": json_compact({"format": "obd_profile_module", "file": src,
                                            "vehicle_verified": False}),
                })
            ecu_rows.append({
                "kind": "wp33_obd_profile_ecu",
                "identifier": f"{obj.get('id', prof_path.stem)}:{mod.get('name', 'ECU')}"[:200],
                "name": str(mod.get("name") or "ECU"),
                "brand": brand,
                "scope": f"wp33_obd_profile:{obj.get('id', prof_path.stem)}",
                "platform": obj.get("id"),
                "vehicle": f"{obj.get('manufacturer', '')} {obj.get('model', '')}".strip(),
                "tx_id": mod.get("requestHeader"),
                "rx_id": mod.get("responseHeader"),
                "protocol": "CAN",
                "extra": json_compact({"format": "obd_profile_module_ecu", "file": src,
                                        "vehicle_verified": False}),
            })
        # blocks -> parameters
        for blk in obj.get("blocks") or []:
            if not isinstance(blk, dict):
                continue
            lid = str(blk.get("lid") or "").upper()
            for par in blk.get("parameters") or []:
                if not isinstance(par, dict) or not par.get("name"):
                    continue
                byte = par.get("byte")
                length = par.get("length")
                factor = par.get("factor")
                offset = par.get("offset")
                rows.append({
                    "kind": "wp33_mitsubishi_outlander_4n14_pid",
                    "identifier": f"21{lid}:{par.get('itemNumber')}:{par.get('name')}"[:220],
                    "name": str(par.get("name"))[:240],
                    "description": f"MUT-III 0x21 LID {lid} item {par.get('itemNumber')} ({obj.get('model','')} {obj.get('engine','')})",
                    "brand": brand,
                    "scope": f"wp33_obd_profile:{obj.get('id', prof_path.stem)}",
                    "header": "7E0",
                    "ecu": "ECM",
                    "unit": par.get("unit"),
                    "formula": f"raw*factor+offset (factor={factor}, offset={offset}, byte={byte}, length={length})",
                    "aliases": [f"21{lid}", f"LID_{lid}"],
                    "extra": json_compact({
                        "format": "obd_profile_logger_block_param",
                        "lid": lid,
                        "itemNumber": par.get("itemNumber"),
                        "byte": byte,
                        "length": length,
                        "factor": factor,
                        "offset": offset,
                        "observed": par.get("observed"),
                        "unavailableRaw": par.get("unavailableRaw"),
                        "id": obj.get("id"),
                        "manufacturer": obj.get("manufacturer"),
                        "model": obj.get("model"),
                        "year": obj.get("year"),
                        "engine": obj.get("engine"),
                        "calibrationIDs": obj.get("calibrationIDs"),
                        "vinPrefixes": obj.get("vinPrefixes"),
                        "roles": obj.get("roles") if blk is (obj.get("blocks") or [{}])[0] else None,
                        "file": src,
                        "vehicle_verified": False,
                    }),
                })
        # standard PIDs
        for std in obj.get("standard") or []:
            if not isinstance(std, dict) or not std.get("pid"):
                continue
            rows.append({
                "kind": "wp33_obd_profile_standard_pid",
                "identifier": f"01{str(std.get('pid')).upper()}:{std.get('name')}"[:220],
                "name": str(std.get("name") or std.get("pid"))[:240],
                "description": f"SAE J1979 Mode 01 PID {std.get('pid')} ({obj.get('model', 'profile')})",
                "brand": brand,
                "scope": f"wp33_obd_profile:{obj.get('id', prof_path.stem)}",
                "header": "7DF",
                "ecu": "ECU",
                "unit": std.get("unit"),
                "formula": f"raw*factor+offset (factor={std.get('factor')}, offset={std.get('offset')}, bytes={std.get('bytes')})",
                "aliases": [str(std.get("pid"))],
                "extra": json_compact({"format": "obd_profile_standard_pid", "pid": std.get("pid"),
                                        "bytes": std.get("bytes"), "factor": std.get("factor"),
                                        "offset": std.get("offset"), "file": src,
                                        "vehicle_verified": False}),
            })
        # roles summary row (one per profile) so roles data is preserved
        if obj.get("roles"):
            rows.append({
                "kind": "wp33_obd_profile_roles",
                "identifier": f"ROLES:{obj.get('id', prof_path.stem)}",
                "name": f"{obj.get('model', prof_path.stem)} profile roles",
                "description": json_compact(obj.get("roles"))[:1000],
                "brand": brand,
                "scope": f"wp33_obd_profile:{obj.get('id', prof_path.stem)}",
                "extra": json_compact({"format": "obd_profile_roles", "roles": obj.get("roles"),
                                        "notes": obj.get("notes"), "service": obj.get("service"),
                                        "file": src, "vehicle_verified": False}),
            })
        if rows:
            batch.add_rows("dids_pids", rows, source=src, license=LIC_OBD_PROFILE, confidence=CONF, tier="wp33_mitsubishi")
        if topo_rows:
            batch.add_rows("ecu_topology", topo_rows, source=src, license=LIC_OBD_PROFILE, confidence=CONF, tier="wp33_mitsubishi")
        if ecu_rows:
            batch.add_rows("ecus", ecu_rows, source=src, license=LIC_OBD_PROFILE, confidence=CONF, tier="wp33_mitsubishi")
        _source(batch, src, "wp33_obd_profile_logger_json", f"obd-profile-logger profile {prof_path.name}",
                LIC_OBD_PROFILE, len(rows) + len(topo_rows) + len(ecu_rows))
        stats[f"obd_profile_{prof_path.parent.name}_{prof_path.stem}"] = len(rows)

    # --- Mitsubishi ecu-explorer TypeScript diagnostic tables --------------
    ex_root = base / "mitsubishi" / "ecu-explorer"
    # mode23-parameters.ts (25 entries)
    p = ex_root / "packages/device/protocols/mut3/src/mode23-parameters.ts"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        text = _read_text(p)
        for m in re.finditer(
            r"\{\s*address:\s*(0x[0-9A-Fa-f]+),\s*size:\s*(\d+),\s*name:\s*\"([^\"]+)\""
            r"(?:,\s*unit:\s*\"([^\"]*)\")?(?:,\s*decodeRaw:\s*\(raw\)\s*=>\s*([^,\n]+))?"
            r"(?:,\s*minValue:\s*([-0-9.]+))?(?:,\s*maxValue:\s*([-0-9.]+))?",
            text, re.S,
        ):
            addr, size, name, unit, dec, mn, mx = m.groups()
            rows.append({
                "kind": "wp33_mitsubishi_mode23_param",
                "identifier": f"{addr.upper()}:{name}"[:220],
                "name": name[:240],
                "description": f"MUT-III Mode23 address {addr} ({size} bytes)",
                "brand": "mitsubishi",
                "scope": "ecu_explorer_mut3_mode23",
                "header": "7E0",
                "ecu": "ECM",
                "unit": unit,
                "formula": (dec or "raw").strip(),
                "min_value": mn,
                "max_value": mx,
                "aliases": [addr.upper()],
                "extra": json_compact({"format": "ecu_explorer_mode23_parameter",
                                        "address": addr.upper(), "size": int(size),
                                        "file": src, "vehicle_verified": False}),
            })
        batch.add_rows("dids_pids", rows, source=src, license=LIC_ECU_EXPLORER, confidence=CONF, tier="wp33_mitsubishi")
        _source(batch, src, "wp33_ecu_explorer_mode23_ts", "ecu-explorer mode23-parameters.ts",
                LIC_ECU_EXPLORER, len(rows))
        stats["ecu_explorer_mode23"] = len(rows)

    # golden-usdm-v3.ts (39 tuple channels)
    p = ex_root / "packages/device/protocols/mut3/src/golden-usdm-v3.ts"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        text = _read_text(p)
        # Match ["name", 0xADDR, size, "unit", ...]
        for m in re.finditer(
            r'\[\s*"([^"]+)",\s*(0x[0-9A-Fa-f]+),\s*(\d+),\s*"([^"]*)",\s*(.*?),\s*([-0-9.]+),\s*([-0-9.]+)\s*,?\s*\]',
            text, re.S,
        ):
            name, addr, size, unit, dec, mn, mx = m.groups()
            rows.append({
                "kind": "wp33_mitsubishi_golden_mode23_channel",
                "identifier": f"{addr.upper()}:{name}"[:220],
                "name": name[:240],
                "description": f"Golden USDM v3 Mode23 {addr} ({size} bytes)",
                "brand": "mitsubishi",
                "scope": "ecu_explorer_golden_usdm_v3",
                "header": "7E0",
                "ecu": "ECM",
                "unit": unit,
                "formula": (dec or "raw").strip()[:500],
                "min_value": mn,
                "max_value": mx,
                "aliases": [addr.upper()],
                "extra": json_compact({"format": "ecu_explorer_golden_usdm_v3_channel",
                                        "address": addr.upper(), "size": int(size),
                                        "file": src, "vehicle_verified": False}),
            })
        batch.add_rows("dids_pids", rows, source=src, license=LIC_ECU_EXPLORER, confidence=CONF, tier="wp33_mitsubishi")
        _source(batch, src, "wp33_ecu_explorer_golden_ts", "ecu-explorer golden-usdm-v3.ts",
                LIC_ECU_EXPLORER, len(rows))
        stats["ecu_explorer_golden_channels"] = len(rows)

    # mutiii-can-profile.ts (33 channels)
    p = ex_root / "packages/device/protocols/mut3/src/mutiii-can-profile.ts"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        text = _read_text(p)
        for m in re.finditer(
            r'channelKey:\s*"([^"]+)",\s*displayName:\s*"([^"]+)",\s*logReference:\s*(?:"([^"]*)"|null),\s*'
            r'request:\s*\{\s*bank:\s*(\d+),\s*slot:\s*(\d+),\s*raw:\s*"([^"]+)"\s*\},\s*'
            r'decode:\s*\{(.*?)\}',
            text, re.S,
        ):
            key, disp, logref, bank, slot, raw, decode_body = m.groups()
            unit_m = re.search(r'(?<!metric)unit:\s*(?:"([^"]*)"|null)', decode_body)
            eval_m = re.search(r'eval:\s*(?:"([^"]*)"|null)', decode_body)
            mb_m = re.search(r"metricEval:\s*(?:\"([^\"]*)\"|null)", decode_body)
            rows.append({
                "kind": "wp33_mitsubishi_can_mutiii_channel",
                "identifier": f"{key}:{raw}"[:220],
                "name": disp[:240],
                "description": f"MUT-III CAN channel {key} bank={bank} slot={slot}",
                "brand": "mitsubishi",
                "scope": "ecu_explorer_mutiii_can_profile",
                "header": f"CAN{bank}-{slot}",
                "ecu": "ECM",
                "unit": (unit_m.group(1) if unit_m else None),
                "formula": (mb_m.group(1) if mb_m and mb_m.group(1) else (eval_m.group(1) if eval_m else None)),
                "aliases": [key, raw, logref] if logref else [key, raw],
                "extra": json_compact({"format": "ecu_explorer_mutiii_can_channel",
                                        "request": {"bank": int(bank), "slot": int(slot), "raw": raw},
                                        "decode": decode_body[:400], "logReference": logref,
                                        "file": src, "vehicle_verified": False}),
            })
        # MUTIII_CAN_PID_DESCRIPTORS additional arrays
        for m in re.finditer(r"pid:\s*(0x[0-9A-Fa-f]+),\s*name:\s*\"([^\"]+)\"", text):
            rows.append({
                "kind": "wp33_mitsubishi_can_mutiii_pid_descriptor",
                "identifier": f"{m.group(1).upper()}:{m.group(2)}"[:220],
                "name": m.group(2)[:240],
                "description": f"MUT-III CAN PID descriptor {m.group(1)}",
                "brand": "mitsubishi",
                "scope": "ecu_explorer_mutiii_can_profile",
                "aliases": [m.group(1).upper()],
                "extra": json_compact({"format": "ecu_explorer_mutiii_can_pid_descriptor",
                                        "pid": m.group(1).upper(), "file": src,
                                        "vehicle_verified": False}),
            })
        batch.add_rows("dids_pids", rows, source=src, license=LIC_ECU_EXPLORER, confidence=CONF, tier="wp33_mitsubishi")
        _source(batch, src, "wp33_ecu_explorer_mutiii_can_ts", "ecu-explorer mutiii-can-profile.ts",
                LIC_ECU_EXPLORER, len(rows))
        stats["ecu_explorer_mutiii_can"] = len(rows)

    # rax-parameters.ts (8 blocks, 33 params)
    p = ex_root / "packages/device/protocols/mut3/src/rax-parameters.ts"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        text = _read_text(p)
        for bm in re.finditer(
            r"(RAX_[A-H]_BLOCK):\s*RaxBlockDef\s*=\s*\{(.*?)\n\};",
            text, re.S,
        ):
            block_name, body = bm.groups()
            bid_m = re.search(r'blockId:\s*"([A-H])"', body)
            desc_m = re.search(r'description:\s*"([^"]+)"', body)
            req_m = re.search(r"requestId:\s*(0x[0-9A-Fa-f]+|\d+)", body)
            block_id = bid_m.group(1) if bid_m else block_name
            block_desc = desc_m.group(1) if desc_m else block_name
            req_id = req_m.group(1) if req_m else ""
            for pm in re.finditer(
                r'name:\s*"([^"]+)",\s*unit:\s*"([^"]*)",\s*bitOffset:\s*(\d+),\s*bitLength:\s*(\d+),\s*'
                r'convert:\s*\((raw)\)\s*=>\s*([^,\n]+)',
                body, re.S,
            ):
                pname, unit, bo, bl, _raw, conv = pm.groups()
                rows.append({
                    "kind": "wp33_mitsubishi_rax_param",
                    "identifier": f"RAX_{block_id}:{bo}:{pname}"[:220],
                    "name": pname[:240],
                    "description": f"MUT-III RAX block {block_id} ({block_desc}) bit {bo}/{bl}",
                    "brand": "mitsubishi",
                    "scope": "ecu_explorer_rax_parameters",
                    "header": str(req_id),
                    "ecu": "ECM",
                    "unit": unit,
                    "formula": conv.strip(),
                    "aliases": [block_id, block_name],
                    "extra": json_compact({"format": "ecu_explorer_rax_parameter",
                                            "blockId": block_id, "blockDescription": block_desc,
                                            "requestId": str(req_id), "bitOffset": int(bo),
                                            "bitLength": int(bl), "file": src,
                                            "vehicle_verified": False}),
                })
        batch.add_rows("dids_pids", rows, source=src, license=LIC_ECU_EXPLORER, confidence=CONF, tier="wp33_mitsubishi")
        _source(batch, src, "wp33_ecu_explorer_rax_ts", "ecu-explorer rax-parameters.ts",
                LIC_ECU_EXPLORER, len(rows))
        stats["ecu_explorer_rax_params"] = len(rows)

    # subaru sst-parameters.ts (6 blocks, 32 params)
    p = ex_root / "packages/device/protocols/subaru/src/sst-parameters.ts"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        text = _read_text(p)
        for bm in re.finditer(r"(SST_[A-Z]+_BLOCK):\s*SstBlockDef\s*=\s*\{(.*?)\n\};", text, re.S):
            bname, body = bm.groups()
            bid_m = re.search(r'blockId:\s*"([^"]+)"', body)
            desc_m = re.search(r'description:\s*"([^"]+)"', body)
            bid = bid_m.group(1) if bid_m else bname
            bdesc = desc_m.group(1) if desc_m else bname
            for pm in re.finditer(
                r'name:\s*"([^"]+)",\s*unit:\s*"([^"]*)",\s*bitOffset:\s*(\d+),\s*bitLength:\s*(\d+),\s*'
                r'convert:\s*\(raw\)\s*=>\s*([^,\n]+)',
                body, re.S,
            ):
                pname, unit, bo, bl, conv = pm.groups()
                rows.append({
                    "kind": "wp33_subaru_sst_param",
                    "identifier": f"SST_{bid}:{bo}:{pname}"[:220],
                    "name": pname[:240],
                    "description": f"Subaru SST block {bid} ({bdesc}) bit {bo}/{bl}",
                    "brand": "subaru",
                    "scope": "ecu_explorer_subaru_sst",
                    "ecu": "TCM",
                    "unit": unit,
                    "formula": conv.strip(),
                    "aliases": [bid, bname],
                    "extra": json_compact({"format": "ecu_explorer_subaru_sst_param",
                                            "blockId": bid, "blockDescription": bdesc,
                                            "bitOffset": int(bo), "bitLength": int(bl),
                                            "file": src, "vehicle_verified": False}),
                })
        batch.add_rows("dids_pids", rows, source=src, license=LIC_ECU_EXPLORER, confidence=CONF, tier="wp33_subaru")
        _source(batch, src, "wp33_ecu_explorer_subaru_sst_ts", "ecu-explorer sst-parameters.ts",
                LIC_ECU_EXPLORER, len(rows))
        stats["ecu_explorer_sst_params"] = len(rows)

    # uds services.ts (13 services + 18 NRC)
    p = ex_root / "packages/device/protocols/uds/src/services.ts"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        text = _read_text(p)
        # generic object/array entries containing id/name/description; keep compact summary
        for m in re.finditer(r'(?:id|code):\s*(0x[0-9A-Fa-f]+),\s*name:\s*"([^"]+)"(?:,\s*description:\s*"([^"]*)")?', text):
            code, name, desc = m.groups()
            rows.append({
                "kind": "wp33_uds_service_or_nrc",
                "identifier": f"{code.upper()}:{name}"[:220],
                "name": name[:240],
                "description": (desc or name)[:500],
                "brand": "generic",
                "scope": "ecu_explorer_uds_services",
                "aliases": [code.upper()],
                "extra": json_compact({"format": "ecu_explorer_uds_service_nrc",
                                        "code": code.upper(), "file": src,
                                        "vehicle_verified": False}),
            })
        # capture descriptive summary even if regex finds none
        if not rows:
            rows.append({
                "kind": "wp33_uds_services_reference",
                "identifier": "UDS_SERVICES_REFERENCE",
                "name": "UDS services/NRC reference (ecu-explorer services.ts)",
                "description": "13 UDS services, 3 session types, 18 NRC entries (0x7F negative response)",
                "brand": "generic",
                "scope": "ecu_explorer_uds_services",
                "extra": json_compact({"format": "ecu_explorer_uds_services_ref",
                                        "file": src, "text": text[:2000],
                                        "vehicle_verified": False}),
            })
        batch.add_rows("dids_pids", rows, source=src, license=LIC_ECU_EXPLORER, confidence=CONF, tier="wp33_uds")
        _source(batch, src, "wp33_ecu_explorer_uds_services_ts", "ecu-explorer uds/services.ts",
                LIC_ECU_EXPLORER, len(rows))
        stats["ecu_explorer_uds"] = len(rows)

    # --- VolvoDiagToolkit YAMLs --------------------------------------------
    vdir = base / "volvo" / "VolvoDiagToolkit"
    pdir = vdir / "definitions" / "volvo" / "p1"
    for ypath in sorted(pdir.glob("*.yaml")):
        src = _rel(data_root, ypath)
        lic = LIC_VOLVO_TOOLKIT
        count = 0
        if ypath.name == "dtc-ecm.yaml":
            text = _read_text(ypath)
            rows = []
            for m in re.finditer(r'^\s*"([0-9A-Fa-f]{4})":\s*"([^"]*)"', text, re.M):
                code, desc = m.groups()
                rows.append({
                    "code": code.upper(),
                    "brand": "volvo",
                    "scope": "volvo_p1_ecm_dtc",
                    "title": desc[:400] or code,
                    "description": desc[:2000] or None,
                    "extra": json_compact({"format": "volvo_p1_dtc_ecm_yaml", "file": src,
                                            "vehicle_verified": False}),
                })
            if rows:
                batch.add_rows("dtcs", rows, source=src, license=lic, confidence=CONF, tier="wp33_volvo")
            count = len(rows)
        elif ypath.name == "config-cem.yaml":
            text = _read_text(ypath)
            rows = []
            # identity fields inline maps
            section = None
            for line in text.splitlines():
                if re.match(r"^identity:\s*$", line):
                    section = "identity"
                    continue
                if re.match(r"^car_config:\s*$", line):
                    section = "car_config"
                    continue
                if re.match(r"^installed_modules:\s*$", line):
                    section = "installed_modules"
                    continue
                if not line.startswith(" ") and line.strip():
                    section = None
                    continue
                if section == "identity":
                    m = re.search(r'offset_bits:\s*(\d+).*?len_bits:\s*(\d+).*?type:\s*([A-Za-z]+).*?name:\s*"([^"]+)"', line)
                    if m:
                        off, ln, typ, nm = m.groups()
                        rows.append({
                            "kind": "wp33_volvo_cem_identity_field",
                            "identifier": f"CEM_IDENTITY:{off}:{nm}"[:200],
                            "brand": "volvo",
                            "platform": "CEM P1 config",
                            "scope": "volvo_p1_config_cem",
                            "bit_mask": str(off),
                            "feature": nm[:400],
                            "values_json": json_compact({"offset_bits": int(off), "len_bits": int(ln), "type": typ}),
                            "notes": "CEM FB identity field",
                            "extra": json_compact({"format": "volvo_cem_identity_field", "file": src,
                                                    "vehicle_verified": False}),
                        })
                elif section == "installed_modules":
                    m = re.search(r'offset_bits:\s*(\d+),\s*name:\s*"([^"]+)"', line)
                    if m:
                        off, nm = m.groups()
                        rows.append({
                            "kind": "wp33_volvo_cem_installed_module",
                            "identifier": f"CEM_MODULE:{off}:{nm}"[:200],
                            "brand": "volvo",
                            "platform": "CEM P1 config",
                            "scope": "volvo_p1_config_cem",
                            "bit_mask": str(off),
                            "feature": f"Installed module: {nm}"[:400],
                            "values_json": json_compact({"offset_bits": int(off), "name": nm}),
                            "notes": "CEM C010 installed-module bitmap",
                            "extra": json_compact({"format": "volvo_cem_installed_module", "file": src,
                                                    "vehicle_verified": False}),
                        })
                elif section == "car_config":
                    # options block: byte, name, values map
                    pass
            # car_config options need byte/name/values tracking
            cc = text.find("car_config:")
            im = text.find("installed_modules:")
            block = text[cc:im if im > cc else len(text)]
            options = []
            cur_opt = None
            for line in block.splitlines():
                mb = re.match(r"^    - byte:\s*(\d+)\s*$", line)
                if mb:
                    if cur_opt:
                        options.append(cur_opt)
                    cur_opt = {"byte": int(mb.group(1)), "name": "", "values": {}}
                    continue
                if cur_opt is None:
                    continue
                mn = re.match(r'^      name:\s*"([^"]+)"', line)
                if mn:
                    cur_opt["name"] = mn.group(1)
                    continue
                mv = re.match(r"^        [\"']?([^\"':]+)[\"']?:\s*\"([^\"]*)\"", line)
                if mv:
                    cur_opt["values"][mv.group(1).strip()] = mv.group(2)
            if cur_opt:
                options.append(cur_opt)
            for opt in options:
                nm = opt.get("name") or f"byte_{opt.get('byte')}"
                rows.append({
                    "kind": "wp33_volvo_cem_car_config_option",
                    "identifier": f"CEM_CFG:{opt.get('byte')}:{nm}"[:200],
                    "brand": "volvo",
                    "platform": "CEM P1 config",
                    "scope": "volvo_p1_config_cem",
                    "byte_index": opt.get("byte"),
                    "feature": nm[:400],
                    "values_json": json_compact(opt.get("values") or {}),
                    "notes": f"CEM FC car_config byte {opt.get('byte')}",
                    "extra": json_compact({"format": "volvo_cem_car_config_option", "file": src,
                                            "vehicle_verified": False}),
                })
            if rows:
                batch.add_rows("proxi_coding", rows, source=src, license=lic, confidence=CONF, tier="wp33_volvo")
            count = len(rows)
        elif ypath.name == "vehicle.yaml":
            text = _read_text(ypath)
            rows = [{
                "kind": "wp33_volvo_p1_vehicle_topology",
                "identifier": "VOLVO_P1_VEHICLE_PROFILE",
                "title": "Volvo P1 vehicle CAN topology / configuration profile",
                "path": src,
                "chars": len(text),
                "keywords": json_compact({"platform": "p1"}),
                "content": text[:12000],
                "brand": "volvo",
                "scope": "volvo_p1_yaml",
                "extra": json_compact({"format": "volvo_p1_vehicle_yaml", "file": src,
                                        "vehicle_verified": False}),
            }]
            batch.add_rows("manuals", rows, source=src, license=lic, confidence=CONF, tier="wp33_volvo")
            count = len(rows)
            # emit bus/topology reference into can_messages as well
            bus_rows = []
            for m in re.finditer(r"- id:\s*(\w+).*?baudrate:\s*(\d+).*?modules:\s*\[([^\]]*)\]", text, re.S):
                bid, baud, mods = m.groups()
                bus_rows.append({
                    "kind": "wp33_volvo_p1_bus",
                    "identifier": f"VOLVO_P1_BUS:{bid}",
                    "name": f"Volvo P1 bus {bid} ({baud} bps)",
                    "bus": bid,
                    "content": f"modules=[{mods}] baudrate={baud}",
                    "fields_json": json_compact({"id": bid, "baudrate": int(baud),
                                                  "modules": [x.strip() for x in mods.split(",") if x.strip()]}),
                    "brand": "volvo",
                    "vehicle": "Volvo V50 P1",
                    "scope": "volvo_p1_yaml",
                    "extra": json_compact({"format": "volvo_p1_bus", "file": src,
                                            "vehicle_verified": False}),
                })
            if bus_rows:
                batch.add_rows("can_messages", bus_rows, source=src, license=lic, confidence=CONF, tier="wp33_volvo")
            count += len(bus_rows)
        else:
            # parameters / ecus YAML
            # parse ecus first if present
            if "ecus:" in _read_text(ypath):
                n_ecus, _ = _parse_volvo_yaml_ecus(batch, data_root, ypath, src, lic)
                count += n_ecus
                stats["volvo_yaml_ecus"] = stats.get("volvo_yaml_ecus", 0) + n_ecus
            if "parameters:" in _read_text(ypath):
                np = _parse_volvo_yaml_params(batch, data_root, ypath, src, lic)
                count += np
                stats["volvo_yaml_params"] = stats.get("volvo_yaml_params", 0) + np
        if count:
            _source(batch, src, "wp33_volvo_diag_toolkit_yaml", f"VolvoDiagToolkit {ypath.name}",
                    LIC_VOLVO_TOOLKIT, count, url="https://github.com/MarvinParanoid/VolvoDiagToolkit")

    # Volvo protocol docs (manuals reference) + screenshots not structured
    proto_doc = vdir / "docs" / "volvo-protocol.md"
    if proto_doc.is_file():
        rel = _rel(data_root, proto_doc)
        text = _read_text(proto_doc)
        batch.add_row("manuals", {
            "kind": "wp33_volvo_protocol_doc",
            "identifier": "VOLVO_P1_PROTOCOL_DOC",
            "title": "VolvoDiagToolkit docs/volvo-protocol.md",
            "path": rel,
            "chars": len(text),
            "keywords": json_compact({}),
            "content": text[:12000],
            "brand": "volvo",
            "scope": "volvo_p1_yaml",
            "extra": json_compact({"format": "volvo_protocol_md", "file": rel,
                                    "vehicle_verified": False}),
        }, source=rel, license=LIC_VOLVO_TOOLKIT, confidence=CONF, tier="wp33_volvo")
        _source(batch, rel, "wp33_volvo_protocol_md", "VolvoDiagToolkit volvo-protocol.md",
                LIC_VOLVO_TOOLKIT, 1)

    # --- JLR sdd_engineer_code seed-key reference --------------------------
    jdir = base / "jlr"
    p = jdir / "sdd_engineer_code" / "sdd_key.py"
    src = _rel(data_root, p)
    if p.is_file():
        rows = [
            {
                "kind": "wp33_jlr_sdd_seedkey_ref",
                "identifier": "JLR_SDD_ENGINEER_0X27_SEEDKEY",
                "name": "JLR SDD engineer 0x27 seed-key algorithm reference",
                "provider": "JLR sdd_engineer_code",
                "access_level": "0x27",
                "brand": "jlr",
                "scope": "jlr_sdd_engineer_code",
                "keys": json_compact([]),
                "extra": json_compact({
                    "format": "jlr_sdd_key_py",
                    "file": src,
                    "js_variant": _rel(data_root, jdir / "sdd_engineer_code" / "scripts" / "sddPasswordCalculator.js"),
                    "note": "Seed/key calculator source reference only; no ECU key material imported.",
                    "vehicle_verified": False,
                }),
            }
        ]
        batch.add_rows("seedkey_refs", rows, source=src, license=LIC_JLR_CODE, confidence=CONF, tier="wp33_jlr")
        _source(batch, src, "wp33_jlr_sdd_key_py", "JLR SDD engineer seed-key reference",
                LIC_JLR_CODE, len(rows))
        stats["jlr_seedkey_refs"] = len(rows)

    # ccf_parser / sdd_exml / MUT-III-SE-RE / Lancer-Scan / libraries: register
    # brief manual reference rows so provenance is discoverable (not data dumps)
    doc_refs = [
        (jdir / "ccf_parser" / "ccfparser.py", "jlr", LIC_JLR_CODE, "wp33_jlr_ccf_parser",
         "JLR/Volvo/Ford CCF CAN 401/402/400/404/405 parser reference"),
        (jdir / "sdd_exml" / "sdd_exml.py", "jlr", LIC_JLR_CODE, "wp33_jlr_sdd_exml",
         "JLR SDD 3DES EXML/XML codec reference"),
        (jdir / "smartgauges_exml" / "exml" / "main.cpp", "jlr", LIC_JLR_EXML, "wp33_jlr_smartgauges_exml",
         "SmartGauges EXML 3DES codec reference (binary never executed)"),
        (base / "mitsubishi" / "MUT-III-SE-Reverse-Engineering" / "README.md", "mitsubishi", LIC_MUT_RE,
         "wp33_mitsubishi_mut3_re_ref", "Mitsubishi MUT-III SE reverse-engineering tool reference"),
        (base / "mitsubishi" / "MUT-III-SE-Reverse-Engineering" / "part-1" / "decrypt_exdf.py", "mitsubishi", LIC_MUT_RE,
         "wp33_mitsubishi_mut3_re_decrypt", "Mitsubishi .exdf decrypt_exdf.py reference"),
        (base / "mitsubishi" / "MUT-III-SE-Reverse-Engineering" / "part-2" / "exploring-commondb.py", "mitsubishi", LIC_MUT_RE,
         "wp33_mitsubishi_mut3_re_commondb", "Mitsubishi MUT-III common DB explorer reference"),
        (base / "mitsubishi" / "Lancer-Scan" / "main.c", "mitsubishi", LIC_LANCER_SCAN,
         "wp33_mitsubishi_lancer_scan", "Mitsubishi Lancer-Scan FTDI MUT-III framing reference"),
        (base / "subaru" / "LibSSM2" / "LibSSM2" / "Ssm2Packet.cs", "subaru", LIC_LIBSSM2,
         "wp33_subaru_libssm2", "Subaru LibSSM2 C# library reference"),
        (base / "subaru" / "LibSSM2" / "SSM2_Protocol.txt", "subaru", LIC_LIBSSM2,
         "wp33_subaru_libssm2_protocol", "Subaru SSM2 protocol specification text"),
        (base / "suzuki" / "Suzuki-SDL-Viewer" / "sdlview.py", "suzuki", "MIT",
         "wp33_suzuki_sdl_viewer", "Suzuki SDL viewer reference"),
        (base / "suzuki" / "suzui-rs" / "src" / "sdl.rs", "suzuki", "MIT",
         "wp33_suzuki_suzui_rs", "Suzuki SDL Rust decoder reference"),
        (base / "volvo" / "volvo_vida_db" / "scripts" / "carcom.py", "volvo", LIC_VOLVO_VIDA,
         "wp33_volvo_vida_db_ref", "Volvo VIDA 2014D local DB extractor reference"),
        (base / "volvo" / "volvo-passthru-cem" / "README.md", "volvo", LIC_VOLVO_BIN,
         "wp33_volvo_passthru_cem_ref", "Volvo pass-thru CEM binary-only reference (never execute)"),
        (base / "mitsubishi" / "obd-profile-logger" / "Core" / "Sources" / "OBDCore" / "MUT21.swift",
         "mitsubishi", LIC_OBD_PROFILE, "wp33_mitsubishi_obd_profile_logger_ref",
         "Mitsubishi obd-profile-logger MUT21 implementation reference"),
    ]
    for path, brand, lic, kind, title in doc_refs:
        if not path.is_file():
            continue
        rel = _rel(data_root, path)
        text = _read_text(path)
        if len(text.strip()) < 20:
            continue
        batch.add_row("manuals", {
            "kind": kind,
            "identifier": path.stem.upper()[:150],
            "title": title,
            "path": rel,
            "chars": len(text),
            "keywords": json_compact({"source_kind": "reference_tool_code"}),
            "content": text[:8000],
            "brand": brand,
            "scope": kind,
            "extra": json_compact({"format": kind, "file": rel,
                                    "tool_ref_only": True, "vehicle_verified": False}),
        }, source=rel, license=lic, confidence=CONF, tier="wp33_ref")
        _source(batch, rel, kind, title, lic, 1)

    return stats


# ---------------------------------------------------------------------------
# 3. WP33 remaining gaps: Renault/Dacia, Fiat remaining, PSA/Opel, BMW/MB,
#    Toyota/HKMC, Chinese/Togg
# ---------------------------------------------------------------------------
def _ingest_renault_dacia(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged" / "wp33_remaining_gaps" / "renault_dacia"
    stats: dict[str, int] = {}
    if not base.is_dir():
        return stats

    # df_dictionary_merged.json (533 DF codes)
    p = base / "derived" / "df_dictionary_merged.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        codes = obj.get("codes") or {}
        for code, rec in sorted(codes.items()):
            if not isinstance(rec, dict):
                continue
            primary = rec.get("primary_description")
            row_title = primary or f"Renault DF code {code}"
            p_codes = rec.get("p_codes") or []
            aliases = [str(x) for x in p_codes if x]
            aliases += [f"P{x}" for x in p_codes if len(str(x)) == 4 and not str(x).upper().startswith("P")]
            # brand: DF codes are shared Renault/Dacia; Spring-specific codes get dacia scope info
            brand = "renault"
            if rec.get("spring_modules") and not primary:
                brand = "dacia"
            rows.append({
                "code": str(code).upper()[:32],
                "brand": brand,
                "scope": "renault_df_dictionary_wp33",
                "title": str(row_title)[:400],
                "description": str(primary)[:2000] if primary else None,
                "aliases": aliases,
                "extra": json_compact({
                    "format": "renault_df_dictionary_wp33",
                    "numeric": rec.get("numeric"),
                    "in_range_1_1500": rec.get("in_range_1_1500"),
                    "p_codes": p_codes,
                    "spring_modules": rec.get("spring_modules"),
                    "source_count_with_text": rec.get("source_count_with_text"),
                    "confidence": rec.get("confidence"),
                    "in_unified_db_before": rec.get("in_unified_db_before"),
                    "file": src,
                    "vehicle_verified": False,
                }),
            })
    if rows:
        batch.add_rows("dtcs", rows, source=src, license=LIC_RENAULT_DF, confidence="forum_reported", tier="wp33_renault")
    _source(batch, src, "wp33_renault_df_dictionary_json", "Renault/Dacia DF merged dictionary (533 codes)",
            LIC_RENAULT_DF, len(rows))
    stats["renault_df_dtcs"] = len(rows)

    # df_dictionary_merged.csv (alternative format; ingest as duplicate-safe source rows)
    p = base / "derived" / "df_dictionary_merged.csv"
    src = _rel(data_root, p)
    rows = []
    if p.is_file():
        text = _read_text(p).lstrip("\ufeff")
        reader = csv.DictReader(io.StringIO(text))
        for rec in reader:
            code = (rec.get("code") or "").strip().upper()
            if not code:
                continue
            p_codes = [x for x in (rec.get("p_codes") or "").split(";") if x]
            rows.append({
                "code": code[:32],
                "brand": "renault",
                "scope": "renault_df_dictionary_csv_wp33",
                "title": (rec.get("primary_description") or code)[:400],
                "description": (rec.get("primary_description") or None),
                "aliases": p_codes,
                "extra": json_compact({"format": "renault_df_dictionary_csv", "file": src,
                                        "confidence": rec.get("confidence"),
                                        "vehicle_verified": False}),
            })
        if rows:
            batch.add_rows("dtcs", rows, source=src, license=LIC_RENAULT_DF, confidence="forum_reported", tier="wp33_renault")
        _source(batch, src, "wp33_renault_df_dictionary_csv", "Renault/Dacia DF merged dictionary CSV",
                LIC_RENAULT_DF, len(rows))
    stats["renault_df_csv_rows"] = len(rows)

    # chassis_addressing_2018plus.json (5,208 rows)
    p = base / "derived" / "chassis_addressing_2018plus.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("rows") or []:
            if not isinstance(rec, dict):
                continue
            tx = rec.get("tx_id")
            rx = rec.get("rx_id")
            if not tx or not rx:
                continue
            brand = str(rec.get("brand") or "renault").strip().lower()
            chassis = str(rec.get("chassis") or "")
            ecu_label = str(rec.get("ecu_name") or f"ECU {rec.get('addr_hex')}")
            rows.append({
                "brand": brand,
                # Keep chassis-scoped rows distinct in the topology key while
                # preserving the original ECU name in extra.ecu_name.
                "ecu_name": f"{chassis}: {ecu_label}"[:160],
                "protocol": "CAN",
                "tx_id": int(tx),
                "rx_id": int(rx),
                "addressing": rec.get("addressing") or ("29bit" if (tx > 0x7FF or rx > 0x7FF) else "11bit"),
                "bus": rec.get("bus") or "CAN",
                "scope": f"renault_chassis:{rec.get('chassis') or ''}",
                "extra": json_compact({
                    "format": "renault_chassis_addressing_2018plus",
                    "chassis": rec.get("chassis"),
                    "project": rec.get("project"),
                    "addr_hex": rec.get("addr_hex"),
                    "tx_hex": rec.get("tx_hex"),
                    "rx_hex": rec.get("rx_hex"),
                    "source": rec.get("source"),
                    "file": src,
                    "vehicle_verified": False,
                }),
            })
    if rows:
        batch.add_rows("ecu_topology", rows, source=src, license=LIC_RENAULT_ADDR, confidence="imported_unverified", tier="wp33_renault")
    _source(batch, src, "wp33_renault_chassis_addressing_json", "Renault 2018+ chassis addressing (5,208 rows)",
            LIC_RENAULT_ADDR, len(rows))
    stats["renault_chassis_topology"] = len(rows)

    # write_validations_2018plus.json (99 curated write/routine references)
    p = base / "derived" / "write_validations_2018plus.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("entries") or []:
            if not isinstance(rec, dict):
                continue
            req = str(rec.get("request_hex") or "").strip().upper()
            if not req:
                continue
            chassis = rec.get("chassis") or []
            ident = f"{req}:{rec.get('name')}:{rec.get('ecu')}:{','.join(chassis)}"[:240]
            rows.append({
                "kind": "wp33_renault_write_validation",
                "identifier": ident,
                "name": str(rec.get("name") or req)[:240],
                "description": f"WP33 curated Renault {rec.get('category')} {rec.get('service_id')} {req} (reference only)",
                "ecu": rec.get("ecu"),
                "routine_id": req,
                "options": json_compact({"chassis": chassis, "category": rec.get("category"),
                                          "service_id": rec.get("service_id"),
                                          "safety_class": rec.get("safety_class")}),
                "procedure": str(rec.get("warning") or "Reference only; write requires RealWrite + backup + bench validation."),
                "brand": "renault",
                "scope": "renault_write_validations_2018plus",
                "extra": json_compact({
                    "format": "renault_write_validation_2018plus",
                    **rec,
                    "file": src,
                    "vehicle_verified": False,
                }),
            })
    if rows:
        batch.add_rows("routines", rows, source=src, license=LIC_RENAULT_WRITE, confidence="imported_unverified", tier="wp33_renault")
    _source(batch, src, "wp33_renault_write_validations_json", "Renault 2018+ write validation references (99)",
            LIC_RENAULT_WRITE, len(rows))
    stats["renault_write_validations"] = len(rows)

    # modern_chassis_coverage.json -> manuals/chassis coverage summary + ecus?
    p = base / "derived" / "modern_chassis_coverage.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for chassis, cov in sorted((obj.get("chassis") or {}).items()):
            rows.append({
                "kind": "wp33_renault_chassis_coverage",
                "identifier": f"RENAULT_CHASSIS:{chassis}",
                "name": f"Renault chassis {chassis} coverage",
                "description": json_compact(cov)[:1000],
                "brand": "renault",
                "scope": "renault_modern_chassis_coverage",
                "platform": chassis,
                "extra": json_compact({"format": "renault_chassis_coverage", "chassis": chassis,
                                        "coverage": cov, "file": src, "vehicle_verified": False}),
            })
        for code, info in sorted((obj.get("missing_in_local_ddt4all") or {}).items()):
            rows.append({
                "kind": "wp33_renault_chassis_gap",
                "identifier": f"RENAULT_CHASSIS_GAP:{code}",
                "name": f"Renault 2025+ project {code} (0 local DDT4ALL ECU files)",
                "description": json_compact(info)[:1000],
                "brand": "renault",
                "scope": "renault_modern_chassis_coverage",
                "platform": code,
                "extra": json_compact({"format": "renault_chassis_gap", "code": code,
                                        "info": info, "file": src, "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("ecus", rows, source=src, license=LIC_RENAULT_ADDR, confidence="imported_unverified", tier="wp33_renault")
    _source(batch, src, "wp33_renault_modern_chassis_coverage_json", "Renault modern chassis coverage JSON",
            LIC_RENAULT_ADDR, len(rows))
    stats["renault_chassis_coverage"] = len(rows)

    # OEM PDF manuals metadata
    pdfs = sorted((base / "oem_pdf").glob("*.pdf"))
    for pdf in pdfs:
        rel = _rel(data_root, pdf)
        batch.add_row("manuals", {
            "kind": "wp33_renault_oem_pdf",
            "identifier": rel,
            "title": pdf.name,
            "path": rel,
            "url": "https://a5o.public.asdh.aws.renault.com/documents/",
            "chars": 0,
            "keywords": json_compact({"vehicle_verified": False}),
            "content": None,
            "brand": "renault",
            "scope": "renault_oem_pdf_manuals",
            "extra": json_compact({"format": "renault_oem_pdf_metadata", "file": rel,
                                    "vehicle_verified": False}),
        }, source=rel, license=LIC_RENAULT_ADDR, confidence="oem_manual", tier="wp33_renault")
        _source(batch, rel, "wp33_renault_oem_pdf", f"Renault OEM PDF {pdf.name}",
                LIC_RENAULT_ADDR, 1)
        stats["renault_oem_pdfs"] = stats.get("renault_oem_pdfs", 0) + 1

    return stats


def _ingest_fiat_remaining(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged" / "wp33_remaining_gaps" / "fiat_remaining"
    stats: dict[str, int] = {}
    if not base.is_dir():
        return stats

    # proxi net-new entries + enrichments
    p = base / "proxi_wp33_net_new_fiat_alfa.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for group, kind in (("entries", "wp33_fiat_proxi_net_new"), ("enrichments", "wp33_fiat_proxi_enrichment")):
            for rec in obj.get(group) or []:
                if not isinstance(rec, dict):
                    continue
                bi = rec.get("byte_index")
                try:
                    bi_int = int(bi) if bi is not None else None
                except Exception:
                    bi_int = None
                brand = str(rec.get("brand") or "fiat").strip().lower()
                models = [str(m) for m in (rec.get("models") or [])]
                feature = str(rec.get("feature") or rec.get("id") or f"PROXI byte {bi}")
                rows.append({
                    "kind": kind,
                    "identifier": str(rec.get("id") or f"PROXI_{bi}_{feature}")[:200],
                    "brand": brand,
                    "platform": ", ".join(models[:4]),
                    "scope": "wp33_fiat_proxi_remaining",
                    "byte_index": bi_int,
                    "bit_mask": rec.get("bit_range"),
                    "feature": feature[:400],
                    "values_json": json_compact(rec.get("values") or {}),
                    "notes": (str(rec.get("source_quote") or ""))[:1000] or None,
                    "aliases": models,
                    "extra": json_compact({
                        "format": f"{kind}_json",
                        **rec,
                        "file": src,
                        "vehicle_verified": False,
                    }),
                })
    if rows:
        batch.add_rows("proxi_coding", rows, source=src, license=LIC_FIAT_PROXI, confidence="forum_reported", tier="wp33_fiat")
    _source(batch, src, "wp33_fiat_proxi_net_new_json", "WP33 Fiat/Alfa PROXI net-new entries + enrichments",
            LIC_FIAT_PROXI, len(rows))
    stats["fiat_proxi_rows"] = len(rows)

    # BCM 0x27 evidence -> seedkey_refs + routines reference
    p = base / "bcm_0x27_seedkey_evidence_wp33.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        target = obj.get("target") or {}
        cipher = obj.get("published_open_cipher") or {}
        rows.append({
            "kind": "wp33_fiat_bcm_0x27_seedkey_evidence",
            "identifier": "FIAT_BCM_18DA40F1_0X27_EVIDENCE",
            "name": "Fiat BSI/BCM 0x18DA40F1 0x27 seed-key evidence",
            "provider": "ESORICS-2018 / PhD-2021 published trace + PSA-RE claim",
            "access_level": "0x27 0x01/0x02",
            "brand": "fiat",
            "scope": "wp33_fiat_bcm_seedkey_evidence",
            "keys": json_compact([]),
            "extra": json_compact({
                "format": "fiat_bcm_0x27_evidence",
                "target": target,
                "constants_table": cipher.get("constants_table"),
                "published_trace": cipher.get("published_trace"),
                "open_source_implementation_status": obj.get("open_source_implementation_status"),
                "local_psa_re_claim": obj.get("local_psa_re_claim"),
                "verdict": obj.get("verdict"),
                "file": src,
                "vehicle_verified": False,
                "safe_to_use_for_vehicle_unlock": False,
            }),
        })
        # reference sequence 10 02 / 27 / 31 FF00 from published trace (blocked ref)
        trace_frames = (cipher.get("published_trace") or {}).get("frames") or []
        if trace_frames:
            rows.append({
                "kind": "wp33_fiat_bcm_published_trace",
                "identifier": "FIAT_BCM_18DA40F1_PUBLISHED_TRACE",
                "name": "Fiat BSI/BCM 0x18DA40F1 published CAN trace (reference only)",
                "provider": "ESORICS 2018 Listing 4.1",
                "access_level": "0x27 0x01",
                "brand": "fiat",
                "scope": "wp33_fiat_bcm_seedkey_evidence",
                "keys": json_compact([]),
                "extra": json_compact({
                    "format": "fiat_bcm_published_trace",
                    "frames": trace_frames,
                    "seed_hex": (cipher.get("published_trace") or {}).get("seed_hex"),
                    "key_hex": (cipher.get("published_trace") or {}).get("key_hex"),
                    "warning": "Published offline test vector only; never use for unauthorized vehicle access.",
                    "file": src,
                    "vehicle_verified": False,
                }),
            })
    if rows:
        batch.add_rows("seedkey_refs", rows, source=src, license=LIC_FIAT_EVIDENCE, confidence="imported_unverified", tier="wp33_fiat")
    _source(batch, src, "wp33_fiat_bcm_0x27_evidence_json", "WP33 Fiat BCM 0x27 seed-key evidence",
            LIC_FIAT_EVIDENCE, len(rows))
    stats["fiat_bcm_seedkey_rows"] = len(rows)

    # oil degradation reset evidence -> dids_pids read DIDs + manual reference
    p = base / "oil_degradation_reset_evidence_wp33.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("confirmed_read_only_dids") or []:
            if not isinstance(rec, dict):
                continue
            did = _norm_hex(rec.get("did"))
            if not did:
                continue
            rows.append({
                "kind": "wp33_fiat_oil_reset_read_did",
                "identifier": f"{did}:{rec.get('meaning')}"[:220],
                "name": str(rec.get("meaning") or did)[:240],
                "description": f"Read-only oil degradation DID {rec.get('did')} ({rec.get('access','read')})",
                "brand": "fiat",
                "scope": "wp33_fiat_oil_reset_evidence",
                "header": "18DA10F1",
                "ecu": "ECM",
                "formula": f"bytes={rec.get('bytes')}; access={rec.get('access')}",
                "aliases": [rec.get("did"), did, did.zfill(4)],
                "extra": json_compact({
                    "format": "fiat_oil_reset_read_did_evidence",
                    **rec,
                    "file": src,
                    "vehicle_verified": False,
                }),
            })
        rows.append({
            "kind": "wp33_fiat_oil_reset_evidence_summary",
            "identifier": "FIAT_OIL_DEGRADATION_RESET_EVIDENCE",
            "name": "Fiat/Alfa oil degradation reset evidence (0 raw reset commands found)",
            "description": str(obj.get("raw_command_status") or "")[:2000],
            "brand": "fiat",
            "scope": "wp33_fiat_oil_reset_evidence",
            "extra": json_compact({"format": "fiat_oil_reset_evidence_summary",
                                    "raw_reset_command_found": obj.get("raw_reset_command_found"),
                                    "target_ecus": obj.get("target_ecus"),
                                    "tool_function_evidence": obj.get("tool_function_evidence"),
                                    "verdict": obj.get("verdict"),
                                    "file": src, "vehicle_verified": False}),
        })
    if rows:
        batch.add_rows("dids_pids", rows, source=src, license=LIC_FIAT_EVIDENCE, confidence="imported_unverified", tier="wp33_fiat")
    _source(batch, src, "wp33_fiat_oil_reset_evidence_json", "WP33 Fiat oil degradation reset evidence",
            LIC_FIAT_EVIDENCE, len(rows))
    stats["fiat_oil_reset_rows"] = len(rows)

    # unnamed 0x0214-0x0267 routine analysis (29 ECU-RID rows)
    p = base / "psa_unnamed_routines_0214_0267_analysis_wp33.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        hints = obj.get("hints_by_rid") or {}
        for rec in obj.get("rows") or []:
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("rid") or "").strip()
            if not rid:
                continue
            hint = hints.get(rid) or hints.get(rid.lower()) or ""
            rows.append({
                "kind": "wp33_fiat_unnamed_routine_analysis",
                "identifier": f"{rid}:{rec.get('ecu_model')}:{','.join(rec.get('control') or [])}"[:220],
                "name": str(rec.get("name_in_source") or rid)[:240],
                "description": f"PSA-RE FIAT.full unnamed routine {rid} on {rec.get('ecu_model')}; hint: {hint}"[:2000],
                "ecu": rec.get("ecu_model"),
                "routine_id": rid,
                "options": json_compact({"params": rec.get("params"), "results": rec.get("results"),
                                          "control": rec.get("control")}),
                "procedure": str(hint)[:1500] or "No public semantic label found; reference only.",
                "brand": "fiat",
                "scope": "wp33_fiat_unnamed_routines_0214_0267",
                "extra": json_compact({"format": "fiat_unnamed_routine_analysis",
                                        **rec, "hint": hint, "file": src,
                                        "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("routines", rows, source=src, license="Apache-2.0", confidence="imported_unverified", tier="wp33_fiat")
    _source(batch, src, "wp33_fiat_unnamed_routines_json", "WP33 unnamed 0x0214-0x0267 routine analysis",
            "Apache-2.0", len(rows))
    stats["fiat_unnamed_routines"] = len(rows)
    return stats


def _ingest_psa_opel(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged" / "wp33_remaining_gaps" / "psa_opel"
    stats: dict[str, int] = {}
    if not base.is_dir():
        return stats

    # DiagBox XML files (10 files) -> proxi_coding
    xdir = base / "diagbox_telecoding_xml" / "xml"
    model_brand = {
        "A51": "citroen", "A55": "citroen", "A58": "citroen", "B5": "citroen",
        "B9": "psa", "T6": "peugeot",
    }
    for xpath in sorted(xdir.glob("*.xml")):
        src = _rel(data_root, xpath)
        model_code = xpath.name.split("_", 1)[0]
        brand = model_brand.get(model_code, "psa")
        try:
            root = ET.parse(xpath).getroot()
        except Exception as exc:
            batch.add_quarantine(src, f"DiagBox XML parse error: {exc}")
            continue
        # definitions keyed by name
        defs: dict[str, dict] = {}
        for d in root.iter("TlcdParameterDef"):
            nm = d.attrib.get("Name") or ""
            vals = [(v.attrib.get("Name") or (v.text or "").strip()) for v in list(d) if v.tag in ("DiscretValue", "ConfigurationValue")]
            defs[nm] = {"attrib": dict(d.attrib), "values": vals}
        # all screens params unique
        params_in_file = []
        seen = set()
        for sp in root.iter("TlcdParameter"):
            nm = (sp.attrib.get("Name") or "").strip()
            if nm and nm not in seen:
                seen.add(nm)
                params_in_file.append((nm, dict(sp.attrib)))
        # group by screen/subservice mapping
        param_groups = defaultdict(list)
        for scr in root.iter("Screen"):
            sname = scr.attrib.get("Name") or ""
            for grp in scr.iter("TlcdParameterGroup"):
                rd = grp.find("Read")
                sub = rd.attrib.get("SubService") if rd is not None else ""
                svc = rd.attrib.get("Service") if rd is not None else ""
                for sp in grp.iter("TlcdParameter"):
                    nm = (sp.attrib.get("Name") or "").strip()
                    if nm:
                        param_groups[nm].append({"screen": sname, "read_service": svc, "subservice": sub})
        rows = []
        for nm, attrib in params_in_file:
            d = defs.get(nm) or {}
            groups = param_groups.get(nm) or []
            subservices = sorted({g.get("subservice") for g in groups if g.get("subservice")})
            rows.append({
                "kind": "wp33_psa_diagbox_telecoding_param",
                "identifier": f"{model_code}:{xpath.stem}:{nm}"[:220],
                "brand": brand,
                "platform": model_code,
                "scope": f"diagbox_xml:{xpath.stem}",
                "byte_index": None,
                "bit_mask": None,
                "feature": nm[:400],
                "values_json": json_compact({"values": d.get("values") or [], "def_attrib": d.get("attrib") or {}}),
                "notes": f"DiagBox TPM telecoding param from {xpath.name}; screens={len(groups)}",
                "aliases": [nm],
                "extra": json_compact({
                    "format": "psa_diagbox_telecoding_param",
                    "param": nm,
                    "attrib": attrib,
                    "definition": d,
                    "groups": groups[:20],
                    "subservices": subservices,
                    "file": src,
                    "vehicle_verified": False,
                }),
            })
        if rows:
            batch.add_rows("proxi_coding", rows, source=src, license=LIC_PSA_DIAGBOX, confidence="imported_unverified", tier="wp33_psa")
        _source(batch, src, "wp33_psa_diagbox_telecoding_xml", f"DiagBox telecoding {xpath.name}",
                LIC_PSA_DIAGBOX, len(rows))
        stats[f"diagbox_{xpath.stem}"] = len(rows)

    # diagbox_xml_extract.json (summary/defs metadata source)
    p = base / "diagbox_telecoding_xml" / "diagbox_xml_extract.json"
    if p.is_file():
        src = _rel(data_root, p)
        obj = _read_json(p) or {}
        rows = [{
            "kind": "wp33_psa_diagbox_extract_summary",
            "identifier": "PSA_DIAGBOX_XML_EXTRACT_SUMMARY",
            "title": "DiagBox XML extract summary (733 unique params, 657 net-new)",
            "path": src,
            "chars": len(json.dumps(obj)),
            "keywords": json_compact({"files": len(obj.get("files") or [])}),
            "content": json_compact(obj.get("summary") or {})[:12000],
            "brand": "psa",
            "scope": "wp33_diagbox_telecoding",
            "extra": json_compact({"format": "psa_diagbox_xml_extract_summary",
                                    "summary": obj.get("summary"),
                                    "fap_scr_params": obj.get("fap_scr_params"),
                                    "file": src, "vehicle_verified": False}),
        }]
        batch.add_rows("manuals", rows, source=src, license=LIC_PSA_DIAGBOX, confidence="imported_unverified", tier="wp33_psa")
        _source(batch, src, "wp33_psa_diagbox_extract_json", "DiagBox XML extract summary JSON",
                LIC_PSA_DIAGBOX, len(rows))

    # BSI.INI (config, register as manual reference so decision is documented)
    p = base / "diagbox_telecoding_xml" / "BSI.INI"
    if p.is_file():
        src = _rel(data_root, p)
        text = _read_text(p)
        batch.add_row("manuals", {
            "kind": "wp33_psa_diagbox_bsi_ini",
            "identifier": "PSA_DIAGBOX_BSI_INI",
            "title": "DiagBox BSI.INI reference",
            "path": src,
            "chars": len(text),
            "keywords": json_compact({"sections": 38}),
            "content": text[:8000],
            "brand": "psa",
            "scope": "wp33_diagbox_telecoding",
            "extra": json_compact({"format": "diagbox_bsi_ini", "file": src,
                                    "vehicle_verified": False}),
        }, source=src, license=LIC_PSA_DIAGBOX, confidence="imported_unverified", tier="wp33_psa")
        _source(batch, src, "wp33_psa_diagbox_bsi_ini", "DiagBox BSI.INI", LIC_PSA_DIAGBOX, 1)

    # arduino OTA NEA2020 extract -> routines, dids_pids, ecu_topology, seedkey_refs
    p = base / "local_extracts" / "arduino_psa_diag_ota_update_nea2020.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    if isinstance(obj, dict):
        r_rows, d_rows, t_rows, s_rows, w_rows = [], [], [], [], []
        for rec in obj.get("records") or []:
            if not isinstance(rec, dict):
                continue
            kind = rec.get("kind")
            brand = str(rec.get("brand") or "psa")
            if kind == "ecu_addressing":
                tx = _int_hex(rec.get("req_id"))
                rx = _int_hex(rec.get("resp_id"))
                if tx and rx:
                    t_rows.append({
                        "brand": brand,
                        "ecu_name": str(rec.get("ecu") or f"PSA ECU {tx:X}")[:160],
                        "protocol": rec.get("protocol") or "UDS",
                        "tx_id": tx,
                        "rx_id": rx,
                        "addressing": "29bit" if (tx > 0x7FF or rx > 0x7FF) else "11bit",
                        "bus": "CAN",
                        "scope": "wp33_psa_nea2020_ota",
                        "extra": json_compact({"format": "nea2020_ecu_addressing", **rec,
                                                "file": src, "vehicle_verified": False}),
                    })
            elif kind == "seedkey_ref":
                s_rows.append({
                    "kind": "wp33_psa_nea2020_seedkey_ref",
                    "identifier": f"NEA2020:{rec.get('ecu')}:{rec.get('security_level')}",
                    "name": f"{rec.get('ecu')} 0x27 level {rec.get('security_level')} key {rec.get('key')}",
                    "provider": "arduino-psa-diag NEA2020 OTA doc",
                    "access_level": str(rec.get("security_level") or ""),
                    "brand": brand,
                    "scope": "wp33_psa_nea2020_ota",
                    "keys": json_compact([rec.get("key")] if rec.get("key") else []),
                    "extra": json_compact({"format": "nea2020_seedkey_ref", **rec,
                                            "file": src, "vehicle_verified": False}),
                })
            elif kind == "routine":
                rid = _norm_hex(rec.get("routine_id"))
                r_rows.append({
                    "kind": "wp33_psa_nea2020_ota_routine",
                    "identifier": f"PSA_OTA:{rid}:{rec.get('subfunction')}",
                    "name": str(rec.get("name") or f"PSA routine {rid}")[:240],
                    "description": f"NEA2020 VSM OTA routine {rec.get('request_hex')} -> {rec.get('expected_response_hex')}",
                    "ecu": rec.get("ecu"),
                    "routine_id": rid,
                    "options": json_compact({"request_hex": rec.get("request_hex"),
                                              "expected_response_hex": rec.get("expected_response_hex"),
                                              "req_id": rec.get("req_id"), "resp_id": rec.get("resp_id")}),
                    "procedure": "OTA write routine reference only; blocked in read-only tier.",
                    "brand": brand,
                    "scope": "wp33_psa_nea2020_ota",
                    "extra": json_compact({"format": "nea2020_ota_routine", **rec,
                                            "file": src, "vehicle_verified": False}),
                })
            elif kind == "did":
                did = _norm_hex(rec.get("did"))
                d_rows.append({
                    "kind": "wp33_psa_nea2020_ota_did",
                    "identifier": f"{did}:{rec.get('name')}"[:220],
                    "name": str(rec.get("name") or did)[:240],
                    "description": f"NEA2020 VSM/BSRF DID {rec.get('did')} ({rec.get('name')})",
                    "brand": brand,
                    "scope": "wp33_psa_nea2020_ota",
                    "header": str(rec.get("req_id") or "0x752"),
                    "ecu": rec.get("ecu"),
                    "aliases": [rec.get("did"), did],
                    "extra": json_compact({"format": "nea2020_ota_did", **rec,
                                            "file": src, "vehicle_verified": False}),
                })
            elif kind == "write_did_example":
                did = _norm_hex(rec.get("did"))
                w_rows.append({
                    "kind": "wp33_psa_nea2020_ota_write_did_ref",
                    "identifier": f"{did}:{rec.get('payload_ascii','')[:40]}",
                    "name": f"NEA2020 OTA write DID {rec.get('did')} example",
                    "description": str(rec.get("note") or "")[:1000],
                    "brand": brand,
                    "scope": "wp33_psa_nea2020_ota",
                    "extra": json_compact({"format": "nea2020_ota_write_did_example", **rec,
                                            "file": src, "vehicle_verified": False}),
                })
        total = 0
        for table, rows in (("routines", r_rows), ("dids_pids", d_rows), ("ecu_topology", t_rows),
                            ("seedkey_refs", s_rows), ("routines", w_rows)):
            if rows:
                batch.add_rows(table, rows, source=src, license=LIC_PSA_OTA, confidence="imported_unverified", tier="wp33_psa")
                total += len(rows)
        _source(batch, src, "wp33_psa_nea2020_ota_json", "Arduino PSA diag NEA2020 OTA extract",
                LIC_PSA_OTA, total)
        stats["psa_nexa2020_rows"] = total

    # BMF BSI2010_EV zones -> dids_pids (199 rows / 198 distinct IDs)
    p = base / "local_extracts" / "bmf_bsi2010_ev_zones.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("zones") or []:
            if not isinstance(rec, dict):
                continue
            zid = _norm_hex(rec.get("zone_id"))
            if not zid:
                continue
            rows.append({
                "kind": "wp33_psa_bsi2010_ev_zone",
                "identifier": f"{zid}:{rec.get('label')}"[:220],
                "name": str(rec.get("label") or zid)[:240],
                "description": f"BSI2010_EV zone/LID {rec.get('zone_id')}: {rec.get('label')}",
                "brand": "psa",
                "scope": "wp33_psa_bsi2010_ev_zones",
                "aliases": [rec.get("zone_id"), zid],
                "extra": json_compact({"format": "psa_bsi2010_ev_zone", **rec,
                                        "file": src, "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("dids_pids", rows, source=src, license=LIC_PSA_OTA, confidence="imported_unverified", tier="wp33_psa")
    _source(batch, src, "wp33_psa_bsi2010_ev_zones_json", "BSI2010_EV zone/LID catalogue",
            LIC_PSA_OTA, len(rows))
    stats["psa_bmf_zones"] = len(rows)

    # scainner uds-map.json (PSA + Opel-PSA + ECU families)
    p = base / "uds_maps" / "scainner_uds-map.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    d_rows, e_rows, t_rows = [], [], []
    if isinstance(obj, dict):
        for brand_rec in obj.get("brands") or []:
            if not isinstance(brand_rec, dict):
                continue
            bid = str(brand_rec.get("id") or "")
            if bid not in ("psa", "opel_psa"):
                continue
            brand = "psa" if bid == "psa" else "opel"
            for mod in brand_rec.get("modules") or []:
                if not isinstance(mod, dict):
                    continue
                req = str(mod.get("req") or "").strip()
                resp = str(mod.get("resp") or "").strip()
                tx = _int_hex(req)
                rx = _int_hex(resp)
                if tx and rx:
                    t_rows.append({
                        "brand": brand,
                        "ecu_name": str(mod.get("name") or f"module {req}/{resp}")[:160],
                        "protocol": "UDS",
                        "tx_id": tx,
                        "rx_id": rx,
                        "addressing": "29bit" if (tx > 0x7FF or rx > 0x7FF) else "11bit",
                        "bus": "CAN",
                        "scope": f"wp33_scainner_uds_map:{bid}",
                        "extra": json_compact({"format": "scainner_module", "req": req,
                                                "resp": resp, "route": mod.get("route"),
                                                "confidence": mod.get("confidence"),
                                                "file": src, "vehicle_verified": False}),
                    })
                e_rows.append({
                    "kind": "wp33_psa_scainner_module",
                    "identifier": f"{bid}:{req}/{resp}:{mod.get('name','')}"[:200],
                    "name": str(mod.get("name") or f"module {req}/{resp}")[:240],
                    "brand": brand,
                    "scope": f"wp33_scainner_uds_map:{bid}",
                    "platform": "PSA/Stellantis",
                    "tx_id": req or None,
                    "rx_id": resp or None,
                    "protocol": "UDS",
                    "aliases": [req, resp],
                    "extra": json_compact({"format": "scainner_module_ecu", **mod,
                                            "file": src, "vehicle_verified": False}),
                })
            for did in brand_rec.get("known_dids") or []:
                if not isinstance(did, dict):
                    continue
                dhex = _norm_hex(did.get("did"))
                if not dhex:
                    continue
                mods = did.get("modules") or []
                tx_ids = [str(m.get("req")) for m in mods if isinstance(m, dict) and m.get("req")]
                d_rows.append({
                    "kind": "wp33_psa_scainner_known_did",
                    "identifier": f"{bid}:{dhex}:{did.get('label','')}"[:220],
                    "name": str(did.get("label") or dhex)[:240],
                    "description": f"scainner known DID {did.get('did')} ({did.get('label')})",
                    "brand": brand,
                    "scope": f"wp33_scainner_uds_map:{bid}",
                    "header": ",".join(tx_ids[:6]) or None,
                    "ecu": ",".join(tx_ids[:3]) or None,
                    "unit": did.get("unit"),
                    "formula": f"offset={did.get('offset')}; len={did.get('len')}; scale={did.get('scale')}; bias={did.get('bias')}",
                    "aliases": [did.get("did"), dhex],
                    "extra": json_compact({"format": "scainner_known_did", **did,
                                            "file": src, "vehicle_verified": False}),
                })
            for band in brand_rec.get("did_bands") or []:
                if not isinstance(band, dict):
                    continue
                d_rows.append({
                    "kind": "wp33_psa_scainner_did_band",
                    "identifier": f"{bid}:BAND:{band.get('from')}-{band.get('to')}"[:200],
                    "name": f"DID band {band.get('from')}..{band.get('to')}",
                    "description": str(band.get("note") or "")[:1000],
                    "brand": brand,
                    "scope": f"wp33_scainner_uds_map:{bid}",
                    "formula": f"from={band.get('from')}; to={band.get('to')}",
                    "extra": json_compact({"format": "scainner_did_band", **band,
                                            "file": src, "vehicle_verified": False}),
                })
        for fam in obj.get("ecu_families") or []:
            if not isinstance(fam, dict):
                continue
            fid = str(fam.get("id") or "")
            fam_brand = "psa" if "psa" in fid else "opel"
            for dec in fam.get("decodes") or []:
                if not isinstance(dec, dict):
                    continue
                dhex = _norm_hex(dec.get("did"))
                if not dhex:
                    continue
                d_rows.append({
                    "kind": "wp33_psa_scainner_family_decode",
                    "identifier": f"{fid}:{dhex}:{dec.get('label','')}"[:220],
                    "name": str(dec.get("label") or dhex)[:240],
                    "description": f"ECU family {fid} decode DID {dec.get('did')} ({dec.get('label')})",
                    "brand": fam_brand,
                    "scope": f"wp33_scainner_family:{fid}",
                    "unit": dec.get("unit"),
                    "formula": f"offset={dec.get('offset')}; len={dec.get('len')}; scale={dec.get('scale')}; bias={dec.get('bias')}; signed={dec.get('signed')}",
                    "aliases": [dec.get("did"), dhex],
                    "extra": json_compact({"format": "scainner_family_decode",
                                            "family": fid, **dec, "file": src,
                                            "vehicle_verified": False}),
                })
    total = 0
    for table, rows in (("dids_pids", d_rows), ("ecus", e_rows), ("ecu_topology", t_rows)):
        if rows:
            batch.add_rows(table, rows, source=src, license=LIC_PSA_UDSMAP, confidence="imported_unverified", tier="wp33_psa")
            total += len(rows)
    _source(batch, src, "wp33_psa_scainner_uds_map_json", "scainner uds-map.json PSA/Opel-PSA layer",
            LIC_PSA_UDSMAP, total)
    stats["psa_scainner_rows"] = total
    return stats


def _ingest_bmw_mb(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged" / "wp33_remaining_gaps" / "bmw_mb"
    stats: dict[str, int] = {}
    if not base.is_dir():
        return stats

    # bmw_sgbd_service_hex_wp33.json
    p = base / "bmw" / "bmw_sgbd_service_hex_wp33.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for cat, entries in (obj.get("categories") or {}).items():
            for rec in entries or []:
                if not isinstance(rec, dict):
                    continue
                sgbd = str(rec.get("sgbd") or "")
                job = str(rec.get("job") or rec.get("name") or "")
                rtype = str(rec.get("record_type") or "")
                hex_ids = rec.get("hex_ids") or []
                hex_vals = []
                for h in hex_ids:
                    if isinstance(h, dict):
                        hv = _norm_hex(h.get("value"))
                        if hv:
                            hex_vals.append(hv)
                ident = f"BMW_SGBD:{cat}:{sgbd}:{job}:{rtype}:{'+'.join(hex_vals)}"[:240]
                rows.append({
                    "kind": "wp33_bmw_sgbd_service_hex",
                    "identifier": ident,
                    "name": job[:240] or f"{sgbd} {cat}",
                    "description": str(rec.get("description") or "")[:2000] or None,
                    "ecu": sgbd or None,
                    "routine_id": ",".join(hex_vals) if hex_vals else None,
                    "options": json_compact({"service": rec.get("service"),
                                              "protocol": rec.get("protocol"),
                                              "hex_ids": hex_ids,
                                              "arguments": rec.get("arguments")}),
                    "procedure": str(rec.get("description") or "")[:2000]
                                 + (" | SGBD reference metadata; vehicle_verified=false" if rec.get("description") else ""),
                    "brand": "bmw",
                    "scope": f"wp33_bmw_sgbd:{cat}",
                    "extra": json_compact({
                        "format": "bmw_sgbd_service_hex_wp33",
                        "category": cat,
                        **rec,
                        "file": src,
                        "vehicle_verified": False,
                    }),
                })
        # matrices: battery/cbs/ima (119+180+694 rows) -> routines reference rows
        for mat_name, entries in (obj.get("matrices") or {}).items():
            for rec in entries or []:
                if not isinstance(rec, dict):
                    continue
                sgbd = str(rec.get("sgbd") or "")
                job = str(rec.get("job") or mat_name)
                rows.append({
                    "kind": "wp33_bmw_sgbd_matrix_row",
                    "identifier": f"BMW_MATRIX:{mat_name}:{sgbd}:{job}:{rec.get('description','')[:80]}"[:240],
                    "name": f"{mat_name}: {sgbd} {job}"[:240],
                    "description": str(rec.get("description") or "")[:2000] or None,
                    "ecu": sgbd or None,
                    "routine_id": ",".join(rec.get("hex_sequences_from_desc") or []) or None,
                    "options": json_compact(rec),
                    "procedure": str(rec.get("description") or "")[:2000],
                    "brand": "bmw",
                    "scope": f"wp33_bmw_sgbd_matrix:{mat_name}",
                    "extra": json_compact({"format": "bmw_sgbd_matrix_row", "matrix": mat_name,
                                            **rec, "file": src, "vehicle_verified": False}),
                })
    if rows:
        batch.add_rows("routines", rows, source=src, license=LIC_BMW_SGBD, confidence="imported_unverified", tier="wp33_bmw")
    _source(batch, src, "wp33_bmw_sgbd_service_hex_json", "BMW SGBD service hex/matrix extraction",
            LIC_BMW_SGBD, len(rows))
    stats["bmw_sgbd_rows"] = len(rows)

    # bimmer_bridge confirmed telegrams
    p = base / "bmw" / "bimmer_bridge_confirmed_telegrams_wp33.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("confirmed_telegrams") or []:
            if not isinstance(rec, dict):
                continue
            ecu = str(rec.get("ecu") or "")
            job = str(rec.get("job") or "")
            tel = str(rec.get("telegram_hex") or "")
            rows.append({
                "kind": "wp33_bmw_bimmer_bridge_telegram",
                "identifier": f"BMW_BB:{ecu}:{job}:{tel}"[:240],
                "name": f"{ecu} {job}"[:240],
                "description": f"Bimmer-bridge confirmed KWP/UDS telegram: {tel}",
                "ecu": ecu or None,
                "routine_id": _norm_hex(tel),
                "options": json_compact({"telegram_hex": tel, "note": rec.get("note")}),
                "procedure": f"{job}: {tel} ({rec.get('note','')})",
                "brand": "bmw",
                "scope": "wp33_bmw_bimmer_bridge_telegrams",
                "extra": json_compact({"format": "bimmer_bridge_confirmed_telegram",
                                        **rec, "file": src, "vehicle_verified": False}),
            })
        for fact in obj.get("key_facts") or []:
            if not isinstance(fact, dict):
                continue
            rows.append({
                "kind": "wp33_bmw_bimmer_bridge_key_fact",
                "identifier": f"BMW_BB_FACT:{fact.get('fact','')[:160]}",
                "name": str(fact.get("fact") or "")[:240],
                "description": str(fact.get("value") or "")[:1500],
                "brand": "bmw",
                "scope": "wp33_bmw_bimmer_bridge_telegrams",
                "procedure": str(fact.get("value") or "")[:1500],
                "extra": json_compact({"format": "bimmer_bridge_key_fact", **fact,
                                        "file": src, "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("routines", rows, source=src, license=LIC_BMW_BRIDGE, confidence="imported_unverified", tier="wp33_bmw")
    _source(batch, src, "wp33_bmw_bimmer_bridge_telegrams_json", "bimmer-bridge confirmed telegrams",
            LIC_BMW_BRIDGE, len(rows))
    stats["bmw_bimmer_bridge_rows"] = len(rows)
    return stats


def _ingest_toyota_hkmc(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged" / "wp33_remaining_gaps" / "toyota_hkmc"
    stats: dict[str, int] = {}
    if not base.is_dir():
        return stats
    ex = base / "extracted"

    # plan_routine JSON
    p = ex / "toyota_catalog_plan_routines.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("routines") or []:
            if not isinstance(rec, dict):
                continue
            rid = _norm_hex(rec.get("rid"))
            if not rid:
                continue
            rows.append({
                "kind": "wp33_toyota_catalog_plan_routine",
                "identifier": f"{rid}:{rec.get('name')}"[:220],
                "name": str(rec.get("name") or rid)[:240],
                "description": f"Toyota Techstream 2026.03 plan_routine {rec.get('rid')} name={rec.get('name')}",
                "ecu": "Toyota ECU",
                "routine_id": rid,
                "options": json_compact({"service": rec.get("service"),
                                          "positive_response": rec.get("positive_response"),
                                          "start_frames": rec.get("start_frames"),
                                          "stop_frames": rec.get("stop_frames"),
                                          "result_frames": rec.get("result_frames")}),
                "procedure": "; ".join(rec.get("start_frames") or [])[:1000],
                "brand": "toyota",
                "scope": "wp33_toyota_catalog_plan_routines",
                "extra": json_compact({"format": "toyota_catalog_plan_routine", **rec,
                                        "file": src, "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("routines", rows, source=src, license=LIC_TOYOTA_CATALOG, confidence="imported_unverified", tier="wp33_toyota")
    _source(batch, src, "wp33_toyota_catalog_plan_routines_json", "Toyota catalog plan_routine extraction",
            LIC_TOYOTA_CATALOG, len(rows))
    stats["toyota_plan_routines"] = len(rows)

    # plan_direct JSON
    p = ex / "toyota_catalog_plan_direct.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("direct_tests") or []:
            if not isinstance(rec, dict):
                continue
            did = _norm_hex(rec.get("did"))
            rows.append({
                "kind": "wp33_toyota_catalog_plan_direct",
                "identifier": f"{did}:{rec.get('name')}"[:220],
                "name": str(rec.get("name") or did)[:240],
                "description": f"Toyota Techstream plan_direct DID {rec.get('did')} monitor={rec.get('monitor_name')}",
                "ecu": "Toyota ECU",
                "routine_id": did,
                "options": json_compact({"service": rec.get("service"),
                                          "positive_response": rec.get("positive_response"),
                                          "start_frames": rec.get("start_frames"),
                                          "stop_frames": rec.get("stop_frames"),
                                          "encoding_mode": rec.get("encoding_mode")}),
                "procedure": "; ".join(rec.get("start_frames") or [])[:1000],
                "brand": "toyota",
                "scope": "wp33_toyota_catalog_plan_direct",
                "extra": json_compact({"format": "toyota_catalog_plan_direct", **rec,
                                        "file": src, "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("routines", rows, source=src, license=LIC_TOYOTA_CATALOG, confidence="imported_unverified", tier="wp33_toyota")
    _source(batch, src, "wp33_toyota_catalog_plan_direct_json", "Toyota catalog plan_direct extraction",
            LIC_TOYOTA_CATALOG, len(rows))
    stats["toyota_plan_direct"] = len(rows)

    # legacy active test metadata
    p = ex / "toyota_catalog_legacy_bleed_dpf_metadata.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("items") or []:
            if not isinstance(rec, dict):
                continue
            rows.append({
                "kind": "wp33_toyota_legacy_active_test_meta",
                "identifier": f"{rec.get('region')}:{rec.get('category_id')}:{rec.get('identifier')}:{rec.get('name')}"[:240],
                "name": str(rec.get("name") or rec.get("identifier") or "legacy active test")[:240],
                "description": str(rec.get("detail") or "metadata_only legacy P3/P4 active test; no wire frame")[:2000],
                "ecu": f"category {rec.get('category_id')}",
                "procedure": "metadata_only; no wire frame published",
                "brand": "toyota",
                "scope": "wp33_toyota_legacy_active_test_metadata",
                "extra": json_compact({"format": "toyota_legacy_active_test_metadata", **rec,
                                        "metadata_only": True, "file": src,
                                        "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("routines", rows, source=src, license=LIC_TOYOTA_CATALOG, confidence="imported_unverified", tier="wp33_toyota")
    _source(batch, src, "wp33_toyota_legacy_active_test_metadata_json", "Toyota legacy active-test metadata",
            LIC_TOYOTA_CATALOG, len(rows))
    stats["toyota_legacy_active_metadata"] = len(rows)

    # gon7187 abs bleed routines
    p = ex / "toyota_gon7187_abs_bleed_routines.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("commands") or []:
            if not isinstance(rec, dict):
                continue
            rows.append({
                "kind": "wp33_toyota_gon7187_abs_bleed",
                "identifier": f"{rec.get('module')}:{rec.get('operation')}"[:220],
                "name": f"{rec.get('module')} {rec.get('operation')}"[:240],
                "description": str(rec.get("notes") or "")[:2000],
                "ecu": rec.get("module"),
                "options": json_compact({"sequence": rec.get("sequence"),
                                          "requests": rec.get("requests")}),
                "procedure": "; ".join(str(x) for x in (rec.get("requests") or []))[:2000],
                "brand": "toyota",
                "scope": "wp33_toyota_gon7187_abs_bleed",
                "extra": json_compact({"format": "toyota_gon7187_abs_bleed", **rec,
                                        "file": src, "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("routines", rows, source=src, license=LIC_TOYOTA_MIT, confidence="imported_unverified", tier="wp33_toyota")
    _source(batch, src, "wp33_toyota_gon7187_abs_bleed_json", "Toyota gon7187 ABS bleed RE routines",
            LIC_TOYOTA_MIT, len(rows))
    stats["toyota_abs_bleed"] = len(rows)

    # gon7187 diesel/hybrid routines
    p = ex / "toyota_gon7187_diesel_hybrid_routines.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for group in ("diesel", "hybrid", "other_hybrid_like_routine_controls"):
            for rec in obj.get(group) or []:
                if not isinstance(rec, dict):
                    continue
                rows.append({
                    "kind": "wp33_toyota_gon7187_diesel_hybrid",
                    "identifier": f"{group}:{rec.get('module')}:{rec.get('operation')}"[:220],
                    "name": f"{rec.get('module')} {rec.get('operation')}"[:240],
                    "description": str(rec.get("notes") or rec.get("timing") or "")[:2000],
                    "ecu": rec.get("module"),
                    "options": json_compact({"group": group, "requests": rec.get("requests"),
                                              "examples": rec.get("examples"),
                                              "timing": rec.get("timing")}),
                    "procedure": "; ".join(str(x) for x in (rec.get("requests") or rec.get("examples") or []))[:2000],
                    "brand": "toyota",
                    "scope": "wp33_toyota_gon7187_diesel_hybrid",
                    "extra": json_compact({"format": "toyota_gon7187_diesel_hybrid",
                                            "group": group, **rec, "file": src,
                                            "vehicle_verified": False}),
                })
    if rows:
        batch.add_rows("routines", rows, source=src, license=LIC_TOYOTA_MIT, confidence="imported_unverified", tier="wp33_toyota")
    _source(batch, src, "wp33_toyota_gon7187_diesel_hybrid_json", "Toyota gon7187 diesel/hybrid RE routines",
            LIC_TOYOTA_MIT, len(rows))
    stats["toyota_diesel_hybrid"] = len(rows)

    # ghidra hybrid checkmode
    p = ex / "toyota_ghidra_hybrid_checkmode.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        hc = obj.get("hybrid_check_mode") or {}
        if hc:
            rows.append({
                "kind": "wp33_toyota_hybrid_check_mode",
                "identifier": f"TOYOTA_HYBRID_CHECK_MODE:{hc.get('rid')}",
                "name": "Toyota hybrid check/maintenance-mode state machine (RID 0x1002)",
                "description": str(hc.get("notes") or "")[:2000],
                "ecu": "Hybrid Control (HV_P5)",
                "routine_id": _norm_hex(hc.get("rid")),
                "options": json_compact(hc.get("commands") or {}),
                "procedure": json_compact(hc.get("commands") or {})[:1000],
                "brand": "toyota",
                "scope": "wp33_toyota_ghidra_hybrid_checkmode",
                "extra": json_compact({"format": "toyota_hybrid_check_mode", **hc,
                                        "file": src, "vehicle_verified": False}),
            })
        frc = obj.get("frc_p5") or {}
        if frc:
            rows.append({
                "kind": "wp33_toyota_ghidra_frc_p5",
                "identifier": f"TOYOTA_FRC_P5:{frc.get('rid')}:{frc.get('name','')}"[:220],
                "name": str(frc.get("name") or "FRC P5 active test")[:240],
                "description": json_compact(frc.get("commands") or {})[:2000],
                "ecu": "FRC_P5",
                "routine_id": _norm_hex(frc.get("rid")),
                "options": json_compact(frc.get("commands") or {}),
                "procedure": str(frc.get("name") or ""),
                "brand": "toyota",
                "scope": "wp33_toyota_ghidra_hybrid_checkmode",
                "extra": json_compact({"format": "toyota_frc_p5", **frc,
                                        "file": src, "vehicle_verified": False}),
            })
        extra_frc = obj.get("frc_p5_extra") or {}
        for name, rec in extra_frc.items():
            rows.append({
                "kind": "wp33_toyota_ghidra_frc_p5",
                "identifier": f"TOYOTA_FRC_P5:{name}"[:220],
                "name": str(name)[:240],
                "description": json_compact(rec)[:2000],
                "ecu": "FRC_P5",
                "brand": "toyota",
                "scope": "wp33_toyota_ghidra_hybrid_checkmode",
                "extra": json_compact({"format": "toyota_frc_p5_extra",
                                        "name": name, "record": rec,
                                        "file": src, "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("routines", rows, source=src, license=LIC_TOYOTA_MIT, confidence="imported_unverified", tier="wp33_toyota")
    _source(batch, src, "wp33_toyota_ghidra_hybrid_json", "Toyota ghidra_rh850 hybrid check-mode extraction",
            LIC_TOYOTA_MIT, len(rows))
    stats["toyota_hybrid_checkmode"] = len(rows)

    # gscan 2026.11 items -> manuals reference
    p = ex / "toyota_gscan_2026_11_relevant_items.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("items") or []:
            if not isinstance(rec, dict):
                continue
            txt = str(rec.get("text") or "").strip()
            if not txt:
                continue
            rows.append({
                "kind": "wp33_toyota_gscan_2026_11_item",
                "identifier": f"GSCAN_2026_11:{rec.get('line')}:{txt[:80]}"[:220],
                "title": txt[:300],
                "path": src,
                "chars": len(txt),
                "keywords": json_compact({"line": rec.get("line")}),
                "content": txt[:2000],
                "brand": "toyota",
                "scope": "wp33_toyota_gscan_2026_11",
                "extra": json_compact({"format": "toyota_gscan_relevant_item", **rec,
                                        "file": src, "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("manuals", rows, source=src, license=LIC_TOYOTA_CATALOG, confidence="imported_unverified", tier="wp33_toyota")
    _source(batch, src, "wp33_toyota_gscan_2026_11_json", "Toyota G-Scan 2026.11 relevant support items",
            LIC_TOYOTA_CATALOG, len(rows))
    stats["toyota_gscan_items"] = len(rows)

    # hkmc canair profiles
    p = ex / "hkmc_canair_ioniq_ae_and_egmp_profiles.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    d_rows, dtc_rows, e_rows, t_rows, c_rows, m_rows = [], [], [], [], [], []
    if isinstance(obj, dict):
        for pname, prof in (obj.get("profiles") or {}).items():
            if not isinstance(prof, dict):
                continue
            brand = "kia" if "kia" in pname.lower() else "hyundai"
            # ECU inventory rows + topology from tx_id
            for rec in prof.get("ecus") or []:
                if not isinstance(rec, dict):
                    continue
                ecu = str(rec.get("ecu") or "")
                tx = _int_hex(rec.get("tx_id"))
                bus = ",".join(rec.get("can_bus") or [])
                if not ecu:
                    continue
                e_rows.append({
                    "kind": "wp33_hkmc_canair_ecu",
                    "identifier": f"{pname}:{ecu}"[:200],
                    "name": ecu,
                    "brand": brand,
                    "scope": f"wp33_hkmc_canair:{pname}",
                    "platform": "canair",
                    "vehicle": pname,
                    "tx_id": rec.get("tx_id"),
                    "protocol": rec.get("id_protocol"),
                    "extra": json_compact({"format": "hkmc_canair_ecu", **rec,
                                            "file": src, "vehicle_verified": False}),
                })
                if tx:
                    # single-address diagnostic placeholder RX derived only if known; store tx as main,
                    # no fabricated rx pair -> use can_messages row instead
                    c_rows.append({
                        "kind": "wp33_hkmc_canair_ecu_tx",
                        "identifier": f"{pname}:{ecu}:{rec.get('tx_id')}"[:220],
                        "name": f"{ecu} TX {rec.get('tx_id')}",
                        "bus": bus or "CAN",
                        "content": json_compact(rec),
                        "fields_json": json_compact(rec),
                        "brand": brand,
                        "vehicle": pname,
                        "scope": f"wp33_hkmc_canair:{pname}",
                        "extra": json_compact({"format": "hkmc_canair_ecu_tx", **rec,
                                                "file": src, "vehicle_verified": False}),
                    })
            # all 71 PIDs as dids rows (with net_new flag)
            new_pids = set(prof.get("pids_not_in_openlaunch_unified_sqlite") or [])
            for pid in prof.get("pids") or []:
                phex = _norm_hex(pid)
                if not phex:
                    continue
                d_rows.append({
                    "kind": "wp33_hkmc_canair_pid",
                    "identifier": f"{pname}:{phex}"[:220],
                    "name": f"Canair PID {pid}",
                    "description": f"Canair profile {pname} PID/did {pid}"
                                   + (" (net-new vs unified DB)" if pid in new_pids else ""),
                    "brand": brand,
                    "scope": f"wp33_hkmc_canair:{pname}",
                    "header": "7E0",
                    "aliases": [phex, str(pid)],
                    "extra": json_compact({"format": "hkmc_canair_pid", "profile": pname,
                                            "pid": pid, "net_new": pid in new_pids,
                                            "file": src, "vehicle_verified": False}),
                })
            # DTCs (all with descriptions)
            new_dtcs = set(prof.get("dtcs_not_in_openlaunch_unified_sqlite") or [])
            for rec in prof.get("dtcs") or []:
                if not isinstance(rec, dict):
                    continue
                code = str(rec.get("code") or "").strip().upper()
                if not code:
                    continue
                dtc_rows.append({
                    "code": code[:32],
                    "brand": brand,
                    "scope": f"wp33_hkmc_canair:{pname}",
                    "title": str(rec.get("description") or code)[:400],
                    "description": str(rec.get("description") or "")[:2000] or None,
                    "extra": json_compact({"format": "hkmc_canair_dtc",
                                            **rec, "profile": pname,
                                            "net_new": code in new_dtcs,
                                            "file": src, "vehicle_verified": False}),
                })
        egmp = obj.get("egmp_ioniq5_canfd") or {}
        if egmp:
            for bus_name, bus_info in (egmp.get("buses") or {}).items():
                c_rows.append({
                    "kind": "wp33_hkmc_egmp_canfd_bus",
                    "identifier": f"EGMP_BUS:{bus_name}"[:220],
                    "name": f"E-GMP bus {bus_name}: {bus_info.get('name','')}",
                    "bus": bus_name,
                    "content": json_compact(bus_info),
                    "fields_json": json_compact(bus_info),
                    "brand": "hyundai",
                    "vehicle": "Hyundai Ioniq 5 NE (E-GMP)",
                    "scope": "wp33_hkmc_egmp_canfd",
                    "extra": json_compact({"format": "hkmc_egmp_bus", "bus": bus_name,
                                            "info": bus_info, "file": src,
                                            "vehicle_verified": False}),
                })
            for addr in egmp.get("ecu_addresses") or []:
                e_rows.append({
                    "kind": "wp33_hkmc_egmp_ecu_address",
                    "identifier": f"EGMP:{addr.get('ecu') if isinstance(addr, dict) else addr}"[:200],
                    "name": str((addr.get('ecu') if isinstance(addr, dict) else addr))[:240],
                    "brand": "hyundai",
                    "scope": "wp33_hkmc_egmp_canfd",
                    "extra": json_compact({"format": "hkmc_egmp_ecu_address",
                                            "record": addr, "file": src,
                                            "vehicle_verified": False}),
                })
            m_rows.append({
                "kind": "wp33_hkmc_egmp_canfd_reference",
                "identifier": "HKMC_EGMP_IONIQ5_CANFD",
                "title": "Hyundai Ioniq 5 (NE) E-GMP CAN-FD bus/ECU profile (CC BY 4.0)",
                "path": src,
                "chars": len(json_compact(egmp)),
                "keywords": json_compact({"platform": egmp.get("platform")}),
                "content": json_compact(egmp)[:12000],
                "brand": "hyundai",
                "scope": "wp33_hkmc_egmp_canfd",
                "extra": json_compact({"format": "hkmc_egmp_canfd_profile",
                                        "egmp": egmp, "file": src,
                                        "vehicle_verified": False}),
            })
    total = 0
    for table, rows in (("dids_pids", d_rows), ("dtcs", dtc_rows), ("ecus", e_rows),
                        ("can_messages", c_rows), ("manuals", m_rows)):
        if rows:
            batch.add_rows(table, rows, source=src, license=LIC_CANAIR, confidence="imported_unverified", tier="wp33_hkmc")
            total += len(rows)
    _source(batch, src, "wp33_hkmc_canair_profiles_json", "HKMC canair Ioniq AE + E-GMP profiles",
            LIC_CANAIR, total)
    stats["hkmc_canair_rows"] = total

    # toyota catalog.sqlite (huge structured catalog)
    cat = base / "kaikozlov__toyota_diagnostics" / "catalog" / "catalog.sqlite"
    if cat.is_file():
        src = _rel(data_root, cat)
        con = sqlite3.connect(f"file:{cat}?mode=ro", uri=True)
        try:
            # DTC code strings + descriptions (unique code text)
            dtc_rows = []
            try:
                cur = con.execute(
                    "SELECT t1.value, MAX(t2.value) AS descr, COUNT(*) "
                    "FROM diagnostic_codes dc "
                    "LEFT JOIN text_values t1 ON t1.id = dc.code_id "
                    "LEFT JOIN text_values t2 ON t2.id = dc.description_id "
                    "WHERE t1.value IS NOT NULL AND TRIM(t1.value) != '' "
                    "GROUP BY t1.value"
                )
                for code, desc, cnt in cur:
                    code_s = str(code).strip().upper()
                    if not code_s:
                        continue
                    dtc_rows.append({
                        "code": code_s[:32],
                        "brand": "toyota",
                        "scope": "wp33_toyota_catalog_dtc",
                        "title": str(desc or code_s)[:400],
                        "description": str(desc or "")[:2000] or None,
                        "extra": json_compact({"format": "toyota_catalog_dtc",
                                                "catalog_code_refs": cnt,
                                                "file": src,
                                                "vehicle_verified": False}),
                    })
            except sqlite3.Error:
                dtc_rows = []
            # unique DIDs (decoded_data_id) with a monitor name hint
            did_rows = []
            try:
                cur = con.execute(
                    "SELECT d.did, COUNT(*) AS cnt, "
                    "(SELECT t2.value FROM decoded_monitor m JOIN text_values t2 ON t2.id=m.name_id "
                    " WHERE m.primary_did=d.did OR m.snapshot_did=d.did LIMIT 1) AS name, "
                    "GROUP_CONCAT(DISTINCT tv.value) AS sources "
                    "FROM decoded_data_id d LEFT JOIN text_values tv ON tv.id=d.source_id "
                    "GROUP BY d.did"
                )
                for did, cnt, name, sources in cur:
                    if did is None:
                        continue
                    try:
                        dhex = f"{int(did):04X}"
                    except Exception:
                        continue
                    did_rows.append({
                        "kind": "wp33_toyota_catalog_did",
                        "identifier": dhex,
                        "name": str(name or f"Toyota catalog DID {dhex}")[:240],
                        "description": f"Toyota Techstream DDB catalog DID 0x{dhex} ({cnt} records)",
                        "brand": "toyota",
                        "scope": "wp33_toyota_catalog_dids",
                        "header": "22",
                        "aliases": [f"0x{dhex}", dhex],
                        "extra": json_compact({"format": "toyota_catalog_did",
                                                "did_int": int(did), "record_count": cnt,
                                                "catalog_sources": str(sources or "")[:500],
                                                "file": src, "vehicle_verified": False}),
                    })
            except sqlite3.Error:
                did_rows = []
            # unique ECUs by (key,name,database_name)
            ecu_rows = []
            try:
                cur = con.execute(
                    "SELECT key, name, database_name, MAX(generation), MAX(support_mode), "
                    "GROUP_CONCAT(DISTINCT region) FROM ecus GROUP BY key, name, database_name"
                )
                for key, name, dbname, gen, support, regions in cur:
                    ident = f"{key}:{dbname}"[:200]
                    ecu_rows.append({
                        "kind": "wp33_toyota_catalog_ecu",
                        "identifier": ident,
                        "name": str(name or key)[:240],
                        "brand": "toyota",
                        "scope": "wp33_toyota_catalog_ecus",
                        "platform": dbname,
                        "protocol": f"generation={gen}; support={support}",
                        "aliases": [str(key)],
                        "extra": json_compact({"format": "toyota_catalog_ecu",
                                                "key": key, "database_name": dbname,
                                                "generation": gen, "support_mode": support,
                                                "regions": str(regions or ""),
                                                "file": src, "vehicle_verified": False}),
                    })
            except sqlite3.Error:
                ecu_rows = []
            # vehicle definitions (unique name strings)
            veh_rows = []
            try:
                cur = con.execute(
                    "SELECT tv.value, COUNT(*) FROM vehicle_definitions vd "
                    "LEFT JOIN text_values tv ON tv.id=vd.name_id "
                    "WHERE tv.value IS NOT NULL AND TRIM(tv.value) != '' GROUP BY tv.value"
                )
                for name, cnt in cur:
                    nm = str(name).strip()
                    if not nm:
                        continue
                    veh_rows.append({
                        "kind": "wp33_toyota_catalog_vehicle_definition",
                        "identifier": nm[:180],
                        "name": nm[:240],
                        "brand": "toyota",
                        "scope": "wp33_toyota_catalog_vehicles",
                        "platform": "toyota-diagnostics catalog",
                        "extra": json_compact({"format": "toyota_catalog_vehicle_definition",
                                                "definition_refs": cnt, "file": src,
                                                "vehicle_verified": False}),
                    })
            except sqlite3.Error:
                veh_rows = []
        finally:
            con.close()
        total = 0
        for table, rows in (("dtcs", dtc_rows), ("dids_pids", did_rows), ("ecus", ecu_rows), ("manuals", veh_rows)):
            if rows:
                batch.add_rows(table, rows, source=src, license=LIC_TOYOTA_CATALOG, confidence="imported_unverified", tier="wp33_toyota")
                total += len(rows)
        _source(batch, src, "wp33_toyota_catalog_sqlite", "kaikozlov/toyota-diagnostics catalog.sqlite (EU/JP/NA)",
                LIC_TOYOTA_CATALOG, total,
                url="https://github.com/kaikozlov/toyota-diagnostics",
                notes="344 MB SQLite catalog: unique DTC code strings, DIDs, ECUs, vehicle definitions")
        stats["toyota_catalog_rows"] = total
        stats["toyota_catalog_dtcs"] = len(dtc_rows)
        stats["toyota_catalog_dids"] = len(did_rows)
        stats["toyota_catalog_ecus"] = len(ecu_rows)
        stats["toyota_catalog_vehicles"] = len(veh_rows)

    # Toyota G-Scan PDF + payload TXT metadata
    for pdf in sorted(base.glob("gscan_*.pdf")):
        rel = _rel(data_root, pdf)
        batch.add_row("manuals", {
            "kind": "wp33_toyota_gscan_pdf",
            "identifier": rel,
            "title": pdf.name,
            "path": rel,
            "url": "https://g-scan.jp/wp-content/uploads/system/toyota-sup.pdf",
            "chars": 0,
            "keywords": json_compact({"vehicle_verified": False}),
            "content": None,
            "brand": "toyota",
            "scope": "wp33_toyota_gscan_2026_11",
            "extra": json_compact({"format": "toyota_gscan_pdf_metadata",
                                    "file": rel, "vehicle_verified": False}),
        }, source=rel, license="public PDF (copyrighted; local gitignored reference)", confidence="imported_unverified", tier="wp33_toyota")
        _source(batch, rel, "wp33_toyota_gscan_pdf", f"G-Scan Toyota PDF {pdf.name}",
                "public PDF (copyrighted; local gitignored reference)", 1)
    return stats


def _ingest_chinese_togg(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged" / "wp33_remaining_gaps" / "chinese_togg"
    stats: dict[str, int] = {}
    if not base.is_dir():
        return stats
    derived = base / "derived"

    # Helper to emit base DTC dictionaries
    def _emit_dtc_dict(path: Path, brand: str, scope: str, license_name: str,
                       code_field: str = "dtc", desc_field: str = "description") -> int:
        obj = _read_json(path)
        if not isinstance(obj, dict):
            return 0
        src = _rel(data_root, path)
        grouped: dict[str, dict] = {}
        for rec in obj.get("records") or []:
            if not isinstance(rec, dict):
                continue
            code = str(rec.get(code_field) or "").strip().upper()
            if not code:
                continue
            g = grouped.setdefault(code, {"descriptions": [], "ftbs": set(), "recs": []})
            desc = str(rec.get(desc_field) or "").strip()
            if desc and desc not in g["descriptions"]:
                g["descriptions"].append(desc)
            ftb = str(rec.get("ftb") or "").strip()
            if ftb:
                g["ftbs"].add(ftb)
            g["recs"].append(rec)
        rows = []
        for code, g in sorted(grouped.items()):
            desc = g["descriptions"][0] if g["descriptions"] else None
            aliases = []
            for ftb in sorted(g["ftbs"]):
                aliases.append(f"{code}-{ftb}")
            rows.append({
                "code": code[:32],
                "brand": brand,
                "scope": scope,
                "title": (desc or code)[:400],
                "description": desc[:2000] if desc else None,
                "aliases": aliases,
                "extra": json_compact({
                    "format": "wp33_oem_manual_dtc_base",
                    "brand_scope": scope,
                    "ftb_variants": sorted(g["ftbs"]),
                    "record_count": len(g["recs"]),
                    "records_sample": g["recs"][:4],
                    "license_note": obj.get("license") or license_name,
                    "file": src,
                    "vehicle_verified": False,
                }),
            })
        if rows:
            batch.add_rows("dtcs", rows, source=src, license=license_name,
                           confidence="imported_unverified", tier="wp33_cn_togg")
        _source(batch, src, f"wp33_{scope}_dtc_json", f"{scope} OEM manual DTC dictionary",
                license_name, len(rows))
        return len(rows)

    n = _emit_dtc_dict(derived / "mg4_oem_dtc.json", "mg", "mg4_eh32", LIC_CN_DERIVED)
    stats["mg4_dtcs"] = n
    n = _emit_dtc_dict(derived / "byd_atto3_dtc.json", "byd", "byd_atto3_rhd", LIC_CN_DERIVED)
    stats["byd_atto3_dtcs"] = n
    n = _emit_dtc_dict(derived / "chery_omoda_t19c_dtc.json", "chery", "chery_omoda_t19c", LIC_CN_DERIVED)
    stats["chery_t19c_dtcs"] = n
    n = _emit_dtc_dict(derived / "chery_a21_fora_dtc.json", "chery", "chery_a21_fora", LIC_CN_DERIVED)
    stats["chery_a21_dtcs"] = n
    n = _emit_dtc_dict(derived / "jaecoo_j7_t1ej_dtc.json", "jaecoo", "jaecoo_j7_t1ej", LIC_CN_DERIVED)
    stats["jaecoo_j7_dtcs"] = n

    # MG4 routine names only
    p = derived / "mg4_routines_names_only.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        for rec in obj.get("service_routines") or []:
            if not isinstance(rec, dict):
                continue
            name = str(rec.get("name") or "").strip()
            if not name:
                continue
            rows.append({
                "kind": "wp33_mg4_routine_name_only",
                "identifier": f"{rec.get('ecu','')}:{name}"[:220],
                "name": name[:240],
                "description": f"MG4 SIPS routine name only: {name} (path: {rec.get('path')}); no UDS hex published",
                "ecu": rec.get("ecu"),
                "procedure": str(rec.get("path") or ""),
                "brand": "mg",
                "scope": "wp33_mg4_sips_routines",
                "extra": json_compact({"format": "mg4_routine_name_only", **rec,
                                        "hex_available": False, "file": src,
                                        "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("routines", rows, source=src, license=LIC_CN_DERIVED, confidence="imported_unverified", tier="wp33_cn_togg")
    _source(batch, src, "wp33_mg4_routines_names_only_json", "MG4 SIPS routine names only",
            LIC_CN_DERIVED, len(rows))
    stats["mg4_routine_names"] = len(rows)

    # BYD Seagull service CAN / VDS / ECUs
    p = derived / "byd_seagull_service_can.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    r_rows, e_rows, t_rows, c_rows, m_rows = [], [], [], [], []
    if isinstance(obj, dict):
        for rec in obj.get("vds_procedures") or []:
            if not isinstance(rec, dict):
                continue
            name = str(rec.get("name") or "BYD VDS procedure")
            r_rows.append({
                "kind": "wp33_byd_vds_procedure",
                "identifier": f"{name}:{','.join(str(x) for x in (rec.get('manual_page_refs') or []))}"[:220],
                "name": name[:240],
                "description": f"BYD Seagull/Dolphin VDS procedure path: {rec.get('vds_path_or_step')}",
                "procedure": str(rec.get("vds_path_or_step") or "")[:2000],
                "options": json_compact({"manual_page_refs": rec.get("manual_page_refs")}),
                "brand": "byd",
                "scope": "wp33_byd_seagull_vds",
                "extra": json_compact({"format": "byd_seagull_vds_procedure", **rec,
                                        "file": src, "vehicle_verified": False}),
            })
        for rec in obj.get("ecu_inventory") or []:
            if not isinstance(rec, dict):
                continue
            name = str(rec.get("ecu") or "BYD ECU")
            e_rows.append({
                "kind": "wp33_byd_seagull_ecu",
                "identifier": name[:180],
                "name": name[:240],
                "brand": "byd",
                "scope": "wp33_byd_seagull_ecu_inventory",
                "platform": "BYD Seagull (DiLink 3.0)",
                "protocol": "CAN",
                "extra": json_compact({"format": "byd_seagull_ecu_inventory", **rec,
                                        "file": src, "vehicle_verified": False}),
            })
        for rec in obj.get("diagnostic_ids") or []:
            if not isinstance(rec, dict):
                continue
            tx = _int_hex(rec.get("tx_id"))
            rx = _int_hex(rec.get("rx_id"))
            if tx and rx:
                t_rows.append({
                    "brand": "byd",
                    "ecu_name": str(rec.get("ecu") or f"BYD ECU {rec.get('tx_id')}")[:160],
                    "protocol": "CAN",
                    "tx_id": tx,
                    "rx_id": rx,
                    "addressing": "29bit" if (tx > 0x7FF or rx > 0x7FF) else "11bit",
                    "bus": "CAN 500kbps",
                    "scope": "wp33_byd_seagull_diagnostic_ids",
                    "extra": json_compact({"format": "byd_seagull_diagnostic_id",
                                            **rec, "file": src,
                                            "vehicle_verified": False}),
                })
        for subnet in obj.get("can_subnets") or []:
            c_rows.append({
                "kind": "wp33_byd_seagull_can_subnet",
                "identifier": f"BYD_SUBNET:{str(subnet)[:80]}",
                "name": str(subnet)[:240],
                "bus": "CAN",
                "content": str(subnet),
                "fields_json": json_compact({"subnet": subnet}),
                "brand": "byd",
                "vehicle": "BYD Seagull / Dolphin",
                "scope": "wp33_byd_seagull_can",
                "extra": json_compact({"format": "byd_seagull_can_subnet",
                                        "file": src, "vehicle_verified": False}),
            })
        if obj.get("obd_dlc_pinout"):
            m_rows.append({
                "kind": "wp33_byd_seagull_dlc_pinout",
                "identifier": "BYD_SEAGULL_DLC_PINOUT",
                "title": "BYD Seagull/Dolphin OBD-II DLC pinout & CAN topology",
                "path": src,
                "chars": len(json_compact(obj.get("obd_dlc_pinout"))),
                "keywords": json_compact({}),
                "content": json_compact(obj.get("obd_dlc_pinout"))[:4000],
                "brand": "byd",
                "scope": "wp33_byd_seagull_can",
                "extra": json_compact({"format": "byd_seagull_dlc_pinout",
                                        "obd_dlc_pinout": obj.get("obd_dlc_pinout"),
                                        "dolphin_re_cross_ref": obj.get("dolphin_re_cross_ref"),
                                        "can_bitrate_kbps": obj.get("can_bitrate_kbps"),
                                        "file": src, "vehicle_verified": False}),
            })
    total = 0
    for table, rows in (("routines", r_rows), ("ecus", e_rows), ("ecu_topology", t_rows),
                        ("can_messages", c_rows), ("manuals", m_rows)):
        if rows:
            batch.add_rows(table, rows, source=src, license=LIC_BYD_RE, confidence="imported_unverified", tier="wp33_cn_togg")
            total += len(rows)
    _source(batch, src, "wp33_byd_seagull_service_can_json", "BYD Seagull/Dolphin service CAN & VDS extract",
            LIC_BYD_RE, total)
    stats["byd_seagull_rows"] = total

    # Chery/Omoda/MG FCAR functions
    p = derived / "chery_omoda_mg_fcar_functions.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        groups = [
            ("chery_v10_71", "chery"),
            ("chery_v11_10", "chery"),
            ("mg_v7_20", "mg"),
        ]
        for key, brand in groups:
            g = obj.get(key) or {}
            for idx, rec in enumerate(g.get("parsed_rows") or []):
                if not isinstance(rec, dict):
                    continue
                name = str(rec.get("model_system") or "").strip()
                if not name:
                    continue
                lead = str(rec.get("lead") or "")
                rows.append({
                    "kind": "wp33_fcar_function_coverage",
                    "identifier": f"{key}:{idx}:{lead}:{name}"[:240],
                    "name": name[:240],
                    "description": f"FCAR {key} {lead}: {name}; flags={rec.get('flags')}; remark={rec.get('remark','')}",
                    "brand": brand,
                    "scope": f"wp33_fcar_functions:{key}",
                    "procedure": str(rec.get("remark") or ""),
                    "extra": json_compact({"format": "fcar_function_coverage_row",
                                            **rec, "dataset": key, "file": src,
                                            "vehicle_verified": False}),
                })
    if rows:
        batch.add_rows("manuals", rows, source=src, license=LIC_CHERY_FCAR, confidence="imported_unverified", tier="wp33_cn_togg")
    _source(batch, src, "wp33_fcar_functions_json", "Chery/Omoda/MG FCAR function-list extraction",
            LIC_CHERY_FCAR, len(rows))
    stats["fcar_function_rows"] = len(rows)

    # Chery Tiggo 7 network DLC
    p = derived / "chery_tiggo7_network_dlc.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    if isinstance(obj, dict):
        rows = [{
            "kind": "wp33_chery_tiggo7_network_dlc",
            "identifier": "CHERY_TIGGO7_NETWORK_DLC",
            "title": "Chery Tiggo 7 OBD-II DLC pinout & P-CAN/B-CAN module list",
            "path": src,
            "chars": len(json_compact(obj)),
            "keywords": json_compact({"p_can": len((obj.get("networks") or {}).get("P-CAN") or []),
                                       "b_can": len((obj.get("networks") or {}).get("B-CAN") or [])}),
            "content": json_compact(obj)[:12000],
            "brand": "chery",
            "scope": "wp33_chery_tiggo7_network",
            "extra": json_compact({"format": "chery_tiggo7_network_dlc", **obj,
                                    "file": src, "vehicle_verified": False}),
        }]
        batch.add_rows("manuals", rows, source=src, license=LIC_CN_OEM, confidence="imported_unverified", tier="wp33_cn_togg")
        _source(batch, src, "wp33_chery_tiggo7_network_dlc_json", "Chery Tiggo 7 network/DLC extract",
                LIC_CN_OEM, len(rows))
        stats["chery_tiggo7_network"] = len(rows)
        # DLC pins as can_messages rows
        pin_rows = []
        pins = ((obj.get("obd_dlc_pinout") or {}).get("pins") or {})
        for pin, desc in pins.items():
            pin_rows.append({
                "kind": "wp33_chery_tiggo7_dlc_pin",
                "identifier": f"TIGGO7_PIN:{pin}",
                "name": f"OBD-II pin {pin}: {desc}",
                "bus": "OBD-II DLC",
                "content": f"pin {pin} = {desc}",
                "fields_json": json_compact({"pin": str(pin), "description": desc}),
                "brand": "chery",
                "vehicle": "Chery Tiggo 7",
                "scope": "wp33_chery_tiggo7_network",
                "extra": json_compact({"format": "chery_tiggo7_dlc_pin", "pin": str(pin),
                                        "termination_ohm": (obj.get("obd_dlc_pinout") or {}).get("termination_ohm"),
                                        "file": src, "vehicle_verified": False}),
            })
        if pin_rows:
            batch.add_rows("can_messages", pin_rows, source=src, license=LIC_CN_OEM, confidence="imported_unverified", tier="wp33_cn_togg")
            # source already registered; count total slightly > rows but source records can stay metadata count

    # Togg T10X/T10F tech JSON
    p = derived / "togg_t10x_t10f_tech.json"
    src = _rel(data_root, p)
    obj = _read_json(p)
    rows = []
    if isinstance(obj, dict):
        rows.append({
            "kind": "wp33_togg_tech_portal",
            "identifier": "TOGG_TECH_PORTAL_RMI",
            "title": "Togg Technical Portal (RMI) pricing/access metadata",
            "path": src,
            "chars": len(json_compact(obj.get("togg_technical_portal") or {})),
            "keywords": json_compact({"public_dtc_codes": (obj.get("counts") or {}).get("public_togg_dtc_codes", 0)}),
            "content": json_compact(obj.get("togg_technical_portal") or {})[:4000],
            "brand": "togg",
            "url": "https://www.togg.com.tr/en/technical-portal",
            "scope": "wp33_togg_tech",
            "extra": json_compact({"format": "togg_rmi_portal_info",
                                    "portal": obj.get("togg_technical_portal"),
                                    "file": src, "vehicle_verified": False}),
        })
        rows.append({
            "kind": "wp33_togg_community_guide",
            "identifier": "TOGG_T10X_COMMUNITY_GUIDE_V020",
            "title": "Togg T10X fault & resolution guide v0.20 (community; no numeric DTC/UDS)",
            "path": src,
            "chars": len(json_compact(obj.get("t10x_community_guide_v0_20") or {})),
            "keywords": json_compact({}),
            "content": json_compact(obj.get("t10x_community_guide_v0_20") or {})[:4000],
            "brand": "togg",
            "scope": "wp33_togg_tech",
            "extra": json_compact({"format": "togg_community_guide_metadata",
                                    "guide": obj.get("t10x_community_guide_v0_20"),
                                    "obd_connector_facts": obj.get("obd_connector_facts_third_party_2026"),
                                    "file": src, "vehicle_verified": False}),
        })
        for rec in obj.get("official_manuals") or []:
            if not isinstance(rec, dict):
                continue
            rows.append({
                "kind": "wp33_togg_official_manual",
                "identifier": f"TOGG_MANUAL:{rec.get('model')}:{rec.get('lang')}:{rec.get('url')}"[:220],
                "title": f"Togg {rec.get('model')} owner/rescue manual ({rec.get('lang')})",
                "path": str(rec.get("url") or src),
                "url": rec.get("url"),
                "chars": 0,
                "keywords": json_compact({"model": rec.get("model"), "lang": rec.get("lang")}),
                "content": None,
                "brand": "togg",
                "scope": "wp33_togg_tech",
                "extra": json_compact({"format": "togg_official_manual_metadata", **rec,
                                        "file": src, "vehicle_verified": False}),
            })
    if rows:
        batch.add_rows("manuals", rows, source=src, license=LIC_TOGG, confidence="imported_unverified", tier="wp33_cn_togg")
    _source(batch, src, "wp33_togg_tech_json", "Togg T10X/T10F tech/RMI metadata JSON",
            LIC_TOGG, len(rows))
    stats["togg_rows"] = len(rows)

    # BYD Seagull reverse-engineering repo structured files: featureids CSV + DBC + wiki.json
    repo = base / "repos" / "byd_seagull_reverse_eng"
    feat_csv = repo / "notes" / "bydauto_featureids.csv"
    if feat_csv.is_file():
        src = _rel(data_root, feat_csv)
        rows = []
        text = _read_text(feat_csv).lstrip("\ufeff")
        reader = csv.reader(io.StringIO(text))
        header = next(reader, [])
        for idx, fields in enumerate(reader, 2):
            if not fields or not any(f.strip() for f in fields):
                continue
            handle = fields[0].strip()
            if not handle:
                handle = f"row_{idx}"
            rec = {header[i] if i < len(header) and header[i] else f"col{i}": fields[i].strip()
                   for i in range(len(fields))}
            rows.append({
                "kind": "wp33_byd_hal_feature_id",
                "identifier": handle[:200],
                "name": (rec.get("name") or rec.get("signal") or handle)[:240],
                "description": json_compact(rec)[:1000],
                "brand": "byd",
                "scope": "wp33_byd_seagull_hal_featureids",
                "aliases": [handle],
                "extra": json_compact({"format": "byd_hal_feature_id_csv",
                                        "row": idx, "fields": rec,
                                        "file": src, "vehicle_verified": False}),
            })
        if rows:
            batch.add_rows("dids_pids", rows, source=src, license=LIC_BYD_RE, confidence="imported_unverified", tier="wp33_byd")
        _source(batch, src, "wp33_byd_hal_featureids_csv", "BYD auto HAL feature-ids CSV",
                LIC_BYD_RE, len(rows))
        stats["byd_hal_featureids"] = len(rows)

    dbc = repo / "notes" / "byd_general_pt.dbc"
    if dbc.is_file():
        src = _rel(data_root, dbc)
        text = _read_text(dbc)
        rows = []
        cur = None
        for line in text.splitlines():
            m = re.match(r"\s*BO_\s+(\d+)\s+(\w+)\s*:\s*(\d+)\s+(\w+)", line)
            if m:
                mid, name, dlc, sender = m.groups()
                cur = (f"{int(mid):X}", name)
                rows.append({
                    "kind": "wp33_byd_dbc_message",
                    "identifier": f"BYD_DBC:{int(mid):X}:{name}"[:200],
                    "name": name[:240],
                    "bus": "CAN",
                    "dlc": dlc,
                    "content": line.strip(),
                    "fields_json": json_compact({"frame_id": f"{int(mid):X}", "sender": sender}),
                    "brand": "byd",
                    "vehicle": "BYD Seagull/Dolphin (general powertrain)",
                    "scope": "wp33_byd_general_pt_dbc",
                    "extra": json_compact({"format": "byd_dbc_message", "file": src,
                                            "vehicle_verified": False}),
                })
            else:
                sm = re.match(r"\s*SG_\s+(\w+)\s*:\s*(.*)", line)
                if sm and cur is not None:
                    rows.append({
                        "kind": "wp33_byd_dbc_signal",
                        "identifier": f"BYD_DBC:{cur[0]}:{sm.group(1)}"[:200],
                        "name": sm.group(1)[:240],
                        "bus": "CAN",
                        "content": line.strip(),
                        "fields_json": json_compact({"message": cur[1], "definition": sm.group(2).strip()}),
                        "brand": "byd",
                        "vehicle": "BYD Seagull/Dolphin (general powertrain)",
                        "scope": "wp33_byd_general_pt_dbc",
                        "extra": json_compact({"format": "byd_dbc_signal", "file": src,
                                                "vehicle_verified": False}),
                    })
        if rows:
            batch.add_rows("can_messages", rows, source=src, license=LIC_BYD_RE, confidence="imported_unverified", tier="wp33_byd")
        _source(batch, src, "wp33_byd_general_pt_dbc", "BYD general powertrain DBC",
                LIC_BYD_RE, len(rows))
        stats["byd_dbc_rows"] = len(rows)

    wiki = repo / "wiki.json"
    if wiki.is_file():
        src = _rel(data_root, wiki)
        obj = _read_json(wiki)
        if isinstance(obj, (dict, list)):
            batch.add_row("manuals", {
                "kind": "wp33_byd_seagull_repo_wiki",
                "identifier": "BYD_SEAGULL_REVERSE_ENG_WIKI_JSON",
                "title": "BYD Seagull reverse-engineering wiki.json",
                "path": src,
                "chars": len(json_compact(obj)),
                "keywords": json_compact({}),
                "content": json_compact(obj)[:8000],
                "brand": "byd",
                "scope": "wp33_byd_seagull_can",
                "extra": json_compact({"format": "byd_seagull_wiki_json",
                                        "file": src, "vehicle_verified": False}),
            }, source=src, license=LIC_BYD_RE, confidence="imported_unverified", tier="wp33_byd")
            _source(batch, src, "wp33_byd_seagull_wiki_json", "BYD Seagull wiki.json",
                    LIC_BYD_RE, 1)
            stats["byd_wiki_rows"] = 1

    # PDF manuals metadata for all chinese_togg files (25 PDFs)
    for pdf in sorted((base / "files").rglob("*.pdf")):
        rel = _rel(data_root, pdf)
        low = rel.lower()
        if "/mg4/" in low:
            brand = "mg"
        elif "/chery_omoda/" in low:
            brand = "chery" if "chery" in low else "omoda"
            if "jaecoo" in low:
                brand = "jaecoo"
        elif "/byd/" in low:
            brand = "byd"
        elif "/togg/" in low:
            brand = "togg"
        else:
            brand = "generic"
        batch.add_row("manuals", {
            "kind": "wp33_oem_manual_pdf",
            "identifier": rel,
            "title": pdf.name,
            "path": rel,
            "chars": 0,
            "keywords": json_compact({"vehicle_verified": False}),
            "content": None,
            "brand": brand,
            "scope": "wp33_chinese_togg_pdfs",
            "extra": json_compact({"format": "wp33_oem_pdf_metadata", "file": rel,
                                    "vehicle_verified": False}),
        }, source=rel, license=LIC_CN_OEM, confidence="oem_manual", tier="wp33_cn_togg")
        _source(batch, rel, "wp33_oem_manual_pdf", f"WP33 OEM manual PDF {pdf.name}",
                LIC_CN_OEM, 1)
        stats["cn_togg_pdfs"] = stats.get("cn_togg_pdfs", 0) + 1

    return stats


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    honda = _ingest_honda_nissan(batch, root)
    other = _ingest_other_brands(batch, root)
    renault = _ingest_renault_dacia(batch, root)
    fiat = _ingest_fiat_remaining(batch, root)
    psa = _ingest_psa_opel(batch, root)
    bmw = _ingest_bmw_mb(batch, root)
    toyota = _ingest_toyota_hkmc(batch, root)
    cn = _ingest_chinese_togg(batch, root)
    # Catch any remaining WP33 staged PDFs (e.g. harness/board docs inside
    # cloned reference repos) as manuals metadata references.
    seen_pdf_ids = {
        str(r.get("identifier") or (r.get("extra") or "")).upper()
        for r in batch.rows.get("manuals", [])
        if r.get("kind") in ("wp33_oem_manual_pdf", "wp33_renault_oem_pdf", "wp33_toyota_gscan_pdf")
    }
    extra_pdfs = 0
    for pdf in sorted((root / "staged").glob("wp33_*/**/*.pdf")):
        rel = _rel(root, pdf)
        if rel.upper() in seen_pdf_ids:
            continue
        low = rel.lower()
        if "/toyota" in low or "toyota" in low:
            b = "toyota"
        elif "/renault" in low or "renault" in low:
            b = "renault"
        elif "/bmw" in low:
            b = "bmw"
        else:
            b = "generic"
        batch.add_row("manuals", {
            "kind": "wp33_staged_pdf_reference",
            "identifier": rel,
            "title": pdf.name,
            "path": rel,
            "chars": 0,
            "keywords": json_compact({"vehicle_verified": False}),
            "content": None,
            "brand": b,
            "scope": "wp33_staged_pdfs",
            "extra": json_compact({"format": "wp33_pdf_metadata_reference",
                                    "file": rel, "vehicle_verified": False}),
        }, source=rel, license="unspecified", confidence=CONF, tier="wp33_ref")
        _source(batch, rel, "wp33_staged_pdf_reference", f"WP33 staged PDF {pdf.name}",
                "unspecified", 1)
        seen_pdf_ids.add(rel.upper())
        extra_pdfs += 1
    batch.stats["extra_pdf_refs"] = extra_pdfs
    batch.stats.update({
        "honda_nissan": honda,
        "other_brands": other,
        "renault_dacia": renault,
        "fiat_remaining": fiat,
        "psa_opel": psa,
        "bmw_mb": bmw,
        "toyota_hkmc": toyota,
        "chinese_togg": cn,
    })
    return batch


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    counts = batch.counts()
    assert counts.get("seedkey_refs", 0) >= 4700, f"honda keys missing: {counts}"
    assert counts.get("manuals", 0) >= 20000, f"honda HDS mnemonics missing: {counts}"
    assert any(r.get("kind") == "wp33_toyota_catalog_did" for r in batch.rows["dids_pids"]), "catalog DIDs missing"
    assert any(r.get("kind") == "wp33_hkmc_canair_pid" for r in batch.rows["dids_pids"]), "canair PIDs missing"
    assert any(r.get("kind") == "wp33_volvo_p1_param" for r in batch.rows["dids_pids"]), "Volvo YAML params missing"
    assert any(r.get("kind") == "wp33_subaru_ssm1_mb" for r in batch.rows["dids_pids"]), "FreeSSM MB missing"
    assert any(r.get("kind") == "wp33_honda_hds_mnemonic" for r in batch.rows["manuals"]), "HDS mnemonics missing"
    assert any(r.get("kind") == "wp33_psa_diagbox_telecoding_param" for r in batch.rows["proxi_coding"]), "DiagBox missing"
    assert any(r.get("kind") == "wp33_bmw_sgbd_service_hex" for r in batch.rows["routines"]), "BMW SGBD missing"
    for table, rows in batch.rows.items():
        for row in rows:
            assert row.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            assert row.get("source"), f"{table} missing source"
            assert row.get("license"), f"{table} missing license"
            assert row.get("confidence") in (
                "oem_manual", "forum_reported", "imported_unverified",
                "generic_sae_tr_backfill", "auto_glossary_tr", "multi_source_confirmed",
            ), f"{table} bad confidence {row.get('confidence')}"
    print(f"wp33_ingest selftest counts: {json_compact(counts)}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP33 ingestor")
    parser.add_argument("--selftest", action="store_true")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    if args.selftest:
        return selftest_cli(ingest, MODULE, _selftest_checks)
    batch = ingest()
    if args.json:
        print(json_compact(batch.to_dict()))
    else:
        print(batch.summary())
        print(json_compact(batch.stats))
    return 0


if __name__ == "__main__":
    sys.exit(main())
