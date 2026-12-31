#!/usr/bin/env python3
"""WP35 ingestor: remaining Euro/363-hex, HKMC/Chery/MG/BYD and Japan/Volvo/LCV.

Reads only local, gitignored files under ``data/staged/wp35_*`` (plus the
locally available CSS Mazda UDS JSON files referenced by the WP35 Japan
extract) and emits normalized rows into the unified SQLite tables via
:class:`NormalizedBatch`.

Every row keeps ``source``, ``license``, ``confidence``, ``tier`` and
``vehicle_verified=0``.  No row is claimed as vehicle/bench verified.
"""

from __future__ import annotations

import argparse
import glob
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

try:  # package import
    from .common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )
except (ImportError, ValueError):  # direct script execution
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )

MODULE = "wp35_ingest"
CONF = "imported_unverified"


# ---------------------------------------------------------------------------
# helpers
# ---------------------------------------------------------------------------
def _rel(data_root: Path, path: Path | str) -> str:
    p = Path(path)
    try:
        return "data/" + p.resolve().relative_to(Path(data_root).resolve()).as_posix()
    except Exception:
        try:
            return "data/" + p.relative_to(data_root).as_posix()
        except Exception:
            return str(path)


def _read_json(path: Path) -> Any:
    if not path.is_file():
        return None
    try:
        return json.loads(path.read_text(encoding="utf-8-sig"))
    except Exception:
        try:
            return json.loads(path.read_text(encoding="utf-8", errors="replace"))
        except Exception:
            return None


def _canon_conf(value: Any, default: str = CONF) -> str:
    if value is None:
        return default
    raw = str(value).strip()
    if raw in ALLOWED_CONFIDENCE:
        return raw
    low = raw.lower()
    if "multi_source" in low:
        return "multi_source_confirmed"
    if "oem_manual" in low or "oem_tsb" in low or "oem_service_manual" in low or "oem_sw_static" in low:
        return "oem_manual"
    if (
        "forum" in low
        or "community" in low
        or "public_web" in low
        or "public-wiki" in low
        or "independent" in low
        or "author" in low
        or "third_party" in low
        or "scan_tool" in low
    ):
        return "forum_reported"
    return default


def _slug(text: Any, limit: int = 80) -> str:
    s = re.sub(r"[^A-Za-z0-9]+", "_", str(text or "").strip().lower()).strip("_")
    return (s[:limit] or "row").strip("_")


def _hex_int(value: Any) -> int | None:
    if value is None or isinstance(value, bool):
        return None
    if isinstance(value, int):
        return value
    s = str(value).strip()
    if not s:
        return None
    s = s.split("/")[0].strip().split()[0].strip()
    s = s.rstrip("+")
    try:
        if s.lower().startswith("0x"):
            return int(s, 16)
        # addresses such as 18DA00FA or 7E0 are hex
        return int(s, 16)
    except ValueError:
        return None


def _parse_hex_list(text: Any) -> list[str]:
    if not text:
        return []
    return re.findall(r"[0-9A-Fa-f]{2}", str(text).replace("0x", "").replace("0X", ""))


def _orig_meta(rec: dict | None) -> dict:
    rec = rec or {}
    out = {
        "vehicle_verified": False,
    }
    if rec.get("source") is not None:
        out["original_source"] = rec.get("source")
    if rec.get("license") is not None:
        out["original_license"] = rec.get("license")
    if rec.get("confidence") is not None:
        out["original_confidence"] = rec.get("confidence")
    return out


def _extra(rec: dict | None, keep: list[str] | None = None, **add: Any) -> dict:
    rec = rec if isinstance(rec, dict) else {}
    if keep is None:
        out = {k: v for k, v in rec.items() if v is not None}
    else:
        out = {k: rec.get(k) for k in keep if rec.get(k) is not None}
    out.update(_orig_meta(rec))
    out["vehicle_verified"] = False
    out.update({k: v for k, v in add.items() if v is not None})
    return out


def _register(
    batch: NormalizedBatch,
    data_root: Path,
    rel_path: str | Path,
    kind: str,
    title: str,
    license_: str,
    records: int,
    *,
    confidence: str = CONF,
    tier: str = "wp35",
    url: str | None = None,
    notes: str | None = None,
) -> str:
    src = str(rel_path)
    if not src.startswith("data/"):
        src = _rel(data_root, src)
    if records > 0:
        batch.add_source(
            src,
            kind=kind,
            title=title,
            license=license_,
            confidence=confidence if confidence in ALLOWED_CONFIDENCE else CONF,
            tier=tier,
            url=url,
            notes=notes,
            records=int(records),
        )
    return src


def _add_rows(
    batch: NormalizedBatch,
    table: str,
    src: str,
    rows: list[dict],
    *,
    default_license: str = "unspecified",
    default_confidence: str = CONF,
    tier: str = "wp35",
) -> int:
    if rows:
        batch.add_rows(
            table,
            rows,
            source=src,
            license=default_license,
            confidence=default_confidence,
            tier=tier,
        )
    return len(rows)


def _row_brand(raw: Any, mapping: dict[str, str] | None = None) -> str:
    if raw is None:
        return "generic"
    s = str(raw).strip()
    if mapping:
        for key, val in mapping.items():
            if key.lower() in s.lower():
                return val
    return re.sub(r"[^a-z0-9]+", "", s.lower()) or "generic"


# ---------------------------------------------------------------------------
# 1. WP35 Euro core (363 genuine commands, VAG, Ford, Opel/PSA, FCA Alfa/Jeep)
# ---------------------------------------------------------------------------
def _ingest_euro(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged/wp35_euro_core/extracted"
    stats: dict[str, int] = {}

    # ---- 02: 146 unique genuine commands (220 occurrences) -------------
    p = base / "02_uncovered_genuine_commands.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        brand_map = [
            ("BMW", "bmw"),
            ("Hyundai/Kia", "hyundai"),
            ("Suzuki", "suzuki"),
            ("Lada", "lada"),
            ("Renault", "renault"),
            ("VAG", "vag"),
            ("GM", "gm"),
            ("Opel", "opel"),
            ("Honda", "honda"),
            ("Toyota", "toyota"),
            ("FCA", "fiat"),
        ]
        rows: list[dict] = []
        for idx, rec in enumerate(data.get("commands") or [], 1):
            if not isinstance(rec, dict):
                continue
            ident = str(rec.get("command_key") or f"CMD-{idx:03d}-{rec.get('request_frame_or_template')}")
            rows.append({
                "kind": "wp35_uncovered_363_command",
                "identifier": ident,
                "name": rec.get("job_name") or rec.get("description") or ident,
                "description": rec.get("description"),
                "ecu": rec.get("ecu"),
                "routine_id": str(rec.get("request_frame_or_template") or rec.get("service_hex") or ""),
                "options": {
                    "service_hex": rec.get("service_hex"),
                    "service_name": rec.get("service_name"),
                    "identifier_hex": rec.get("identifier_hex"),
                    "third_byte_or_option": rec.get("third_byte_or_option"),
                    "brand_group": rec.get("brand"),
                    "protocol": rec.get("protocol"),
                    "source_file": rec.get("source_file"),
                    "source_repo": rec.get("source_repo"),
                    "occurrences": rec.get("occurrences") or [],
                },
                "procedure": rec.get("request_frame_or_template") or "",
                "brand": _row_brand(rec.get("brand"), {k: v for k, v in brand_map}),
                "scope": "wp35_uncovered_363_genuine",
                "extra": _extra(rec, keep=[
                    "brand", "ecu", "source_file", "source_repo", "service_hex",
                    "service_name", "identifier_hex", "third_byte_or_option",
                    "job_name", "description", "request_frame_or_template",
                    "protocol", "command_key", "occurrences",
                ], brand_group=rec.get("brand")),
                "license": rec.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_euro_363",
            })
        _add_rows(batch, "routines", src, rows, default_license="mixed per-row (see extra)", tier="wp35_euro_363")
        _register(
            batch, data_root, src, "wp35_uncovered_363_genuine_commands",
            "WP35 363-uncovered audit genuine diagnostic commands (146 unique / 220 occurrences; 140 FP excluded)",
            "mixed per-row licenses", len(rows), tier="wp35_euro_363",
            notes="146 unique genuine commands; 140 false positives + 1 synthetic + 2 ambiguous intentionally NOT imported into DB.",
        )
        stats["uncovered_363_commands"] = len(rows)

    # ---- 04: VAG pre-SFD1 UDS -------------------------------------------
    p = base / "04_vag_pre_sfd1_uds.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        routine_rows: list[dict] = []
        did_rows: list[dict] = []
        manual_rows: list[dict] = []

        j533 = data.get("j533_gateway_uds") or {}
        for rec in j533.get("routines") or []:
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("routine_id") or "").replace("0x", "").replace("0X", "").upper()
            ident = f"J533-{rid}-{_slug(rec.get('name'))}"
            routine_rows.append({
                "kind": "wp35_vag_j533_routine",
                "identifier": ident,
                "name": rec.get("name") or rid,
                "description": rec.get("note"),
                "ecu": rec.get("ecu") or "J533 gateway",
                "routine_id": rid,
                "options": {
                    "tx": rec.get("tx"), "rx": rec.get("rx"), "service": "0x31",
                    "session": rec.get("session"), "security_access": rec.get("security_access"),
                    "request_hex": rec.get("request_hex"), "poll_or_stop_hex": rec.get("poll_or_stop_hex"),
                    "source_file": rec.get("source_file"), "source_line": rec.get("source_line"),
                },
                "procedure": rec.get("request_hex") or "",
                "brand": "vag",
                "scope": "wp35_vag_j533_uds",
                "extra": _extra(rec),
                "license": rec.get("license") or "PolyForm Noncommercial 1.0.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })
        for idx, rec in enumerate(j533.get("dids") or [], 1):
            if not isinstance(rec, dict):
                continue
            did = str(rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
            did_rows.append({
                "kind": "wp35_vag_j533_did",
                "identifier": did or f"J533-DID-{idx}",
                "name": rec.get("name"),
                "description": rec.get("session"),
                "brand": "vag",
                "scope": "wp35_vag_j533_uds",
                "header": rec.get("tx"),
                "ecu": rec.get("ecu") or "J533 gateway",
                "unit": None, "formula": None, "min_value": None, "max_value": None,
                "aliases": [],
                "extra": _extra(rec),
                "license": rec.get("license") or "PolyForm Noncommercial 1.0.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })
        for idx, rec in enumerate(j533.get("sequences") or [], 1):
            if not isinstance(rec, dict):
                continue
            ident = f"J533-SEQ-{idx:02d}-{_slug(rec.get('name'))}"
            routine_rows.append({
                "kind": "wp35_vag_j533_sequence",
                "identifier": ident,
                "name": rec.get("name") or ident,
                "description": rec.get("note"),
                "ecu": "J533 gateway",
                "routine_id": rec.get("name") or "",
                "options": {"steps": rec.get("steps") or []},
                "procedure": " -> ".join(str(x) for x in (rec.get("steps") or [])),
                "brand": "vag",
                "scope": "wp35_vag_j533_uds",
                "extra": _extra(rec),
                "license": rec.get("license") or "PolyForm Noncommercial 1.0.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })

        simos = data.get("simos85_uds") or {}
        simos_ecu = simos.get("ecu") or "Continental Simos 8.5"
        for idx, rec in enumerate(simos.get("readable_dids") or [], 1):
            if not isinstance(rec, dict):
                continue
            did = str(rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
            did_rows.append({
                "kind": "wp35_vag_simos85_did",
                "identifier": did or f"SIMOS85-{idx}",
                "name": rec.get("name_or_source") or did,
                "description": rec.get("flash_touched"),
                "brand": "vag",
                "scope": "wp35_vag_simos85_uds",
                "header": simos.get("tx"),
                "ecu": rec.get("ecu") or simos_ecu,
                "unit": None, "formula": None, "min_value": None, "max_value": None,
                "aliases": [],
                "extra": _extra(rec, access=rec.get("access"), bytes=None),
                "license": rec.get("license") or simos.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })
        for idx, raw_did in enumerate(simos.get("write_did_whitelist") or [], 1):
            m = re.search(r"0x[0-9A-Fa-f]+", str(raw_did))
            did = (m.group(0)[2:] if m else f"WL-{idx:02d}").upper()
            did_rows.append({
                "kind": "wp35_vag_simos85_whitelist_did",
                "identifier": did,
                "name": str(raw_did),
                "description": "Simos 8.5 write DID whitelist entry",
                "brand": "vag",
                "scope": "wp35_vag_simos85_uds",
                "header": simos.get("tx"),
                "ecu": simos_ecu,
                "unit": None, "formula": None, "min_value": None, "max_value": None,
                "aliases": [],
                "extra": {"raw_whitelist_entry": raw_did, "vehicle_verified": False},
                "license": simos.get("license") or "MIT",
                "confidence": _canon_conf(simos.get("confidence")),
                "tier": "wp35_vag",
            })
        for rec in simos.get("flash_routines") or []:
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("routine_id") or "").replace("0x", "").replace("0X", "").upper()
            routine_rows.append({
                "kind": "wp35_vag_simos85_routine",
                "identifier": f"SIMOS85-{rid}-{_slug(rec.get('name'))}",
                "name": rec.get("name") or rid,
                "description": rec.get("note"),
                "ecu": simos_ecu,
                "routine_id": rid,
                "options": {"tx": simos.get("tx"), "rx": simos.get("rx"),
                            "request_hex": rec.get("request_hex"), "reflash_scope": simos.get("reflash_scope")},
                "procedure": rec.get("request_hex") or "",
                "brand": "vag",
                "scope": "wp35_vag_simos85_uds",
                "extra": _extra(rec),
                "license": rec.get("license") or simos.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })

        al551 = data.get("al551_tcu_uds") or {}
        for rec in al551.get("routines") or []:
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("routine_id") or "").replace("0x", "").replace("0X", "").upper()
            routine_rows.append({
                "kind": "wp35_vag_al551_routine",
                "identifier": f"AL551-{rid}-{_slug(rec.get('name'))}",
                "name": rec.get("name") or rid,
                "description": al551.get("note"),
                "ecu": al551.get("ecu") or "Audi AL551 TCU",
                "routine_id": rid,
                "options": {"tx": al551.get("tx"), "rx": al551.get("rx"),
                            "request_hex": rec.get("request_hex"), "sequence": al551.get("sequence")},
                "procedure": rec.get("request_hex") or "",
                "brand": "vag",
                "scope": "wp35_vag_al551_uds",
                "extra": _extra(rec),
                "license": rec.get("license") or al551.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })

        vwflash = data.get("vw_flash_tool") or {}
        for idx, rec in enumerate(vwflash.get("routines") or [], 1):
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("routine_id") or "").replace("0x", "").replace("0X", "").upper()
            routine_rows.append({
                "kind": "wp35_vag_vwflash_routine",
                "identifier": f"VWFLASH-{idx:02d}-{rid}-{_slug(rec.get('name'))}",
                "name": rec.get("name") or rid,
                "description": rec.get("source"),
                "ecu": "VAG Simos/DQ/Haldex module families",
                "routine_id": rid,
                "options": {"request_hex": rec.get("request_hex"),
                            "supported_module_families": vwflash.get("supported_module_families"),
                            "repo_url": vwflash.get("repo_url")},
                "procedure": rec.get("request_hex") or "",
                "brand": "vag",
                "scope": "wp35_vag_vwflash",
                "extra": _extra(rec, repo_url=vwflash.get("repo_url"), local_path=vwflash.get("local_path")),
                "license": rec.get("license") or vwflash.get("license") or "BSD-2-Clause",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })

        simos_tools = data.get("simos_tools") or {}
        for idx, rec in enumerate(simos_tools.get("flash_routines") or [], 1):
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("routine_id") or rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
            routine_rows.append({
                "kind": "wp35_vag_simostools_flash",
                "identifier": f"SIMOSTOOLS-{idx:02d}-{rid or _slug(rec.get('name'))}",
                "name": rec.get("name") or rid,
                "description": rec.get("source"),
                "ecu": "VAG Simos calibration",
                "routine_id": rid,
                "options": {"request_hex": rec.get("request_hex"), "did": rec.get("did"),
                            "repo_url": simos_tools.get("repo_url"),
                            "local_path": simos_tools.get("local_path"),
                            "security": simos_tools.get("security")},
                "procedure": rec.get("request_hex") or "",
                "brand": "vag",
                "scope": "wp35_vag_simostools",
                "extra": _extra(rec),
                "license": rec.get("license") or simos_tools.get("license") or "GPL-3.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })

        for rec in data.get("scapy_generic_vag_rids") or []:
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("routine_id") or "").replace("0x", "").replace("0X", "").upper()
            routine_rows.append({
                "kind": "wp35_vag_scapy_rid",
                "identifier": f"SCAPY-{rid}",
                "name": rec.get("name") or rid,
                "description": rec.get("note"),
                "ecu": "VAG generic (Scapy definitions)",
                "routine_id": rid,
                "options": {"service": rec.get("service"), "request_frame_template": rec.get("request_frame_template"),
                            "source_file": rec.get("source"), "source_line": rec.get("source_line")},
                "procedure": rec.get("request_frame_template") or "",
                "brand": "vag",
                "scope": "wp35_vag_scapy",
                "extra": _extra(rec),
                "license": rec.get("license") or "GPL-2.0-only",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })

        for idx, rec in enumerate(data.get("dpf_read_only_dids_reference") or [], 1):
            if not isinstance(rec, dict):
                continue
            did = str(rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
            did_rows.append({
                "kind": "wp35_vag_dpf_read_did",
                "identifier": did or f"VAG-DPF-{idx}",
                "name": rec.get("name"),
                "description": rec.get("source"),
                "brand": "vag",
                "scope": "wp35_vag_dpf_read_dids",
                "header": None, "ecu": "VAG EA288/GTD reference", "unit": None,
                "formula": None, "min_value": None, "max_value": None,
                "aliases": [],
                "extra": _extra(rec),
                "license": rec.get("license") or "public community research note",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })

        for rec in data.get("target_function_gap_table") or []:
            if not isinstance(rec, dict):
                continue
            fn = str(rec.get("function") or "gap")
            manual_rows.append({
                "kind": "wp35_vag_service_function_gap",
                "identifier": f"VAG-GAP-{_slug(fn)}",
                "title": fn,
                "path": src,
                "url": None,
                "chars": len(json_compact(rec)),
                "keywords": {"status": rec.get("status"), "function": fn},
                "content": json_compact(rec),
                "brand": "vag",
                "scope": "wp35_vag_service_function_gaps",
                "extra": _extra(rec),
                "license": rec.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })
        for rec in data.get("blocked_gaps") or []:
            if not isinstance(rec, dict):
                continue
            gap = str(rec.get("gap") or "blocked")
            manual_rows.append({
                "kind": "wp35_vag_blocked_gap",
                "identifier": f"VAG-BLOCK-{_slug(gap)}",
                "title": gap,
                "path": src,
                "url": None,
                "chars": len(json_compact(rec)),
                "keywords": {"status": rec.get("status"), "gap": gap},
                "content": json_compact(rec),
                "brand": "vag",
                "scope": "wp35_vag_blocked_gaps",
                "extra": _extra(rec),
                "license": rec.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_vag",
            })

        _add_rows(batch, "routines", src, routine_rows, default_license="mixed per-row", tier="wp35_vag")
        _add_rows(batch, "dids_pids", src, did_rows, default_license="mixed per-row", tier="wp35_vag")
        _add_rows(batch, "manuals", src, manual_rows, default_license="mixed per-row", tier="wp35_vag")
        _register(
            batch, data_root, src, "wp35_vag_pre_sfd1_uds",
            "WP35 VAG pre-SFD1 UDS: J533 12 routines/19 DIDs, Simos 8.5, AL551, VW_Flash, SimosTools, Scapy, DPF read DIDs",
            "mixed per-row (PolyForm NC/MIT/GPL/BSD)", len(routine_rows) + len(did_rows) + len(manual_rows),
            tier="wp35_vag",
        )
        stats["vag_routines"] = len(routine_rows)
        stats["vag_dids"] = len(did_rows)
        stats["vag_manuals"] = len(manual_rows)

    # ---- 05: Ford service hex ------------------------------------------
    p = base / "05_ford_service_hex.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        topo_rows: list[dict] = []
        did_rows = []
        routine_rows = []
        manual_rows = []

        for rec in data.get("module_map") or []:
            if not isinstance(rec, dict):
                continue
            tx = _hex_int(rec.get("tx"))
            rx = _hex_int(rec.get("rx"))
            if tx is None or rx is None:
                continue
            topo_rows.append({
                "brand": "ford",
                "ecu_name": f"Ford {rec.get('module')} ({rec.get('name')})",
                "protocol": "UDS/OBD-II",
                "tx_id": tx,
                "rx_id": rx,
                "addressing": "11bit" if tx <= 0x7FF and rx <= 0x7FF else "29bit",
                "bus": rec.get("bus") or "HS-CAN",
                "scope": "wp35_ford_module_map",
                "extra": _extra(rec),
                "license": rec.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_ford",
            })

        for rec in data.get("module_address_corrections") or []:
            if not isinstance(rec, dict):
                continue
            topic = str(rec.get("topic") or "correction")
            manual_rows.append({
                "kind": "wp35_ford_module_correction",
                "identifier": f"FORD-CORR-{_slug(topic)}",
                "title": topic,
                "path": src,
                "url": None,
                "chars": len(json_compact(rec)),
                "keywords": {"correction": rec.get("corrected_finding") or rec.get("finding")},
                "content": json_compact(rec),
                "brand": "ford",
                "scope": "wp35_ford_module_corrections",
                "extra": _extra(rec),
                "license": rec.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_ford",
            })

        epb = data.get("epb_manual_procedure")
        if isinstance(epb, dict):
            routine_rows.append({
                "kind": "wp35_ford_epb_manual_procedure",
                "identifier": "FORD-EPB-MAINTENANCE-MANUAL",
                "name": epb.get("name") or "Ford EPB Maintenance Mode manual",
                "description": "Manual tool-free entry/exit procedure",
                "ecu": "PBM 0x756 / cluster",
                "routine_id": "",
                "options": {"entry_steps": epb.get("entry_steps"), "exit_steps": epb.get("exit_steps")},
                "procedure": " | ".join(str(x) for x in ((epb.get("entry_steps") or []) + (epb.get("exit_steps") or []))),
                "brand": "ford",
                "scope": "wp35_ford_service_procedures",
                "extra": _extra(epb),
                "license": epb.get("license") or "Ford service manual reference",
                "confidence": _canon_conf(epb.get("confidence")),
                "tier": "wp35_ford",
            })

        for idx, rec in enumerate(data.get("service_records") or [], 1):
            if not isinstance(rec, dict):
                continue
            rtype = str(rec.get("record_type") or "")
            if rtype == "verified_community_uds_sequence":
                routine_rows.append({
                    "kind": "wp35_ford_bms_reset_service",
                    "identifier": "FORD-BCM-BMS-RESET-726",
                    "name": rec.get("function") or "Ford BMS reset",
                    "description": rec.get("request_hex_summary"),
                    "ecu": rec.get("module"),
                    "routine_id": "31 01 20 1A",
                    "options": {
                        "request_sequence": rec.get("request_sequence"),
                        "conditions": rec.get("conditions"),
                        "warnings": rec.get("warnings"),
                        "tool_free_method": rec.get("tool_free_method"),
                        "sources": rec.get("sources"),
                    },
                    "procedure": " -> ".join(str(x) for x in (rec.get("request_sequence") or []))
                    + (" | " + str(rec.get("tool_free_method")) if rec.get("tool_free_method") else ""),
                    "brand": "ford",
                    "scope": "wp35_ford_service_records",
                    "extra": _extra(rec),
                    "license": rec.get("license") or "unspecified",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_ford",
                })
            elif rtype == "read_did":
                did = str(rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
                did_rows.append({
                    "kind": "wp35_ford_dpf_read_did",
                    "identifier": did or f"FORD-{idx}",
                    "name": rec.get("function"),
                    "description": rec.get("response_meaning"),
                    "brand": "ford",
                    "scope": "wp35_ford_service_records",
                    "header": "760",
                    "ecu": rec.get("module"),
                    "unit": None, "formula": None, "min_value": None, "max_value": None,
                    "aliases": [],
                    "extra": _extra(rec),
                    "license": rec.get("license") or "unspecified",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_ford",
                })
            elif rtype == "read_dids":
                for sub in rec.get("records") or []:
                    if not isinstance(sub, dict):
                        continue
                    did = str(sub.get("did") or "").replace("0x", "").replace("0X", "").upper()
                    did_rows.append({
                        "kind": "wp35_ford_dpf_read_did",
                        "identifier": did or f"FORD-{idx}-{_slug(sub.get('name'))}",
                        "name": sub.get("name"),
                        "description": rec.get("function"),
                        "brand": "ford",
                        "scope": "wp35_ford_service_records",
                        "header": "7E0",
                        "ecu": rec.get("module"),
                        "unit": None,
                        "formula": sub.get("formula"),
                        "min_value": None, "max_value": None,
                        "aliases": [],
                        "extra": _extra(sub, response_sample=sub.get("response_sample"),
                                        module=rec.get("module"), function=rec.get("function")),
                        "license": sub.get("license") or rec.get("license") or "unspecified",
                        "confidence": _canon_conf(sub.get("confidence") or rec.get("confidence")),
                        "tier": "wp35_ford",
                    })
            elif rtype == "read_pids":
                for j, sub in enumerate(rec.get("records") or [], 1):
                    if not isinstance(sub, dict):
                        continue
                    raw_did = str(sub.get("did_or_pid") or "")
                    m = re.search(r"22\s+([0-9A-Fa-f]{2})\s+([0-9A-Fa-f]{2})", raw_did)
                    if m:
                        ident = (m.group(1) + m.group(2)).upper()
                    else:
                        nums = re.findall(r"[0-9A-Fa-f]{4}", raw_did)
                        ident = nums[0].upper() if nums else f"PID-{idx}-{j}"
                    did_rows.append({
                        "kind": "wp35_ford_dpf_read_did",
                        "identifier": ident,
                        "name": sub.get("name"),
                        "description": rec.get("function"),
                        "brand": "ford",
                        "scope": "wp35_ford_service_pids",
                        "header": str(sub.get("addr") or ""),
                        "ecu": rec.get("module"),
                        "unit": None, "formula": None, "min_value": None, "max_value": None,
                        "aliases": [],
                        "extra": _extra(sub, request=raw_did, function=rec.get("function")),
                        "license": sub.get("license") or rec.get("license") or "unspecified",
                        "confidence": _canon_conf(sub.get("confidence") or rec.get("confidence")),
                        "tier": "wp35_ford",
                    })
            elif rtype == "service_procedure_coverage":
                routine_rows.append({
                    "kind": "wp35_ford_service_procedure",
                    "identifier": f"FORD-PROC-{idx:02d}-{_slug(rec.get('function'))}",
                    "name": rec.get("function"),
                    "description": rec.get("notes"),
                    "ecu": rec.get("module"),
                    "routine_id": "",
                    "options": {
                        "record_type": rtype,
                        "tool_menu_names_observed": rec.get("tool_menu_names_observed"),
                        "raw_can_frames": rec.get("raw_can_frames"),
                        "status": rec.get("status"),
                        "notes": rec.get("notes"),
                    },
                    "procedure": " ; ".join(str(x) for x in (rec.get("tool_menu_names_observed") or [])) or (rec.get("notes") or ""),
                    "brand": "ford",
                    "scope": "wp35_ford_service_records",
                    "extra": _extra(rec),
                    "license": rec.get("license") or "unspecified",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_ford",
                })
            else:
                routine_rows.append({
                    "kind": "wp35_ford_service_procedure",
                    "identifier": f"FORD-REC-{idx:02d}-{_slug(rec.get('function'))}",
                    "name": rec.get("function") or f"Ford service record {idx}",
                    "description": rec.get("notes") or rec.get("request_hex_summary"),
                    "ecu": rec.get("module"),
                    "routine_id": "",
                    "options": {"record": rec},
                    "procedure": rec.get("request_hex_summary") or rec.get("procedure") or "",
                    "brand": "ford",
                    "scope": "wp35_ford_service_records",
                    "extra": _extra(rec),
                    "license": rec.get("license") or "unspecified",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_ford",
                })

        for rec in data.get("quarantined_unverified_catalog_entries") or []:
            if not isinstance(rec, dict):
                continue
            entry = str(rec.get("entry") or "quarantine")
            manual_rows.append({
                "kind": "wp35_ford_quarantined_catalog_ref",
                "identifier": f"FORD-Q-{_slug(entry)}",
                "title": entry,
                "path": src,
                "url": None,
                "chars": len(json_compact(rec)),
                "keywords": {"reason": rec.get("reason")},
                "content": json_compact(rec),
                "brand": "ford",
                "scope": "wp35_ford_quarantined_catalog",
                "extra": _extra(rec),
                "license": rec.get("license") or "unspecified",
                "confidence": "forum_reported",
                "tier": "wp35_ford",
            })
        for rec in data.get("blocked_gaps") or []:
            if not isinstance(rec, dict):
                continue
            gap = str(rec.get("gap") or "gap")
            manual_rows.append({
                "kind": "wp35_ford_blocked_gap",
                "identifier": f"FORD-GAP-{_slug(gap)}",
                "title": gap,
                "path": src,
                "url": None,
                "chars": len(json_compact(rec)),
                "keywords": {"status": rec.get("status")},
                "content": json_compact(rec),
                "brand": "ford",
                "scope": "wp35_ford_blocked_gaps",
                "extra": _extra(rec),
                "license": rec.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_ford",
            })

        _add_rows(batch, "ecu_topology", src, topo_rows, default_license="mixed per-row", tier="wp35_ford")
        _add_rows(batch, "dids_pids", src, did_rows, default_license="mixed per-row", tier="wp35_ford")
        _add_rows(batch, "routines", src, routine_rows, default_license="mixed per-row", tier="wp35_ford")
        _add_rows(batch, "manuals", src, manual_rows, default_license="mixed per-row", tier="wp35_ford")
        _register(
            batch, data_root, src, "wp35_ford_service_hex",
            "WP35 Ford service hex: module map (PBM 0x756/ABS 0x760), BMS reset, Mondeo Mk4 DPF read DIDs",
            "mixed per-row (GPL-3.0 / community)", len(topo_rows) + len(did_rows) + len(routine_rows) + len(manual_rows),
            tier="wp35_ford",
        )
        stats["ford_topo"] = len(topo_rows)
        stats["ford_dids"] = len(did_rows)
        stats["ford_routines"] = len(routine_rows)
        stats["ford_manuals"] = len(manual_rows)

    # ---- 06: Opel / PSA pre-SGW ---------------------------------------
    p = base / "06_opel_psa_pre_sgw.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        routine_rows = []
        did_rows = []
        manual_rows = []
        fiat_models = {"DCM62_F", "ESP90_F", "BVMP_MTA", "EDC17CP52_UDS", "HDI_8DF2", "HDI_8DF3", "HDI_9DF", "SID208"}
        for rec in data.get("routines") or []:
            if not isinstance(rec, dict):
                continue
            model = str(rec.get("model") or "")
            brand = "fiat" if model in fiat_models else "opel"
            code = str(rec.get("code") or "").replace("0x", "").replace("0X", "").upper()
            routine_rows.append({
                "kind": "wp35_opel_psa_routine",
                "identifier": f"{model}-{code}-{_slug(rec.get('name'))}",
                "name": rec.get("display_name_en") or rec.get("name") or code,
                "description": rec.get("name"),
                "ecu": model,
                "routine_id": rec.get("uds_request_candidate") or code,
                "options": {
                    "platform": rec.get("platform"), "model": model, "code": rec.get("code"),
                    "name": rec.get("name"), "control": rec.get("control"), "params": rec.get("params"),
                    "results": rec.get("results"), "car_platforms": rec.get("car_platforms"),
                    "source_file": rec.get("source"),
                },
                "procedure": rec.get("uds_request_candidate") or f"31 01 {code}",
                "brand": brand,
                "scope": "wp35_opel_psa_routines",
                "extra": _extra(rec),
                "license": rec.get("license") or "Apache-2.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_opel_psa",
            })
        for rec in data.get("dpf_adblue_read_dids") or []:
            if not isinstance(rec, dict):
                continue
            model = str(rec.get("model") or "")
            brand = "fiat" if model in fiat_models else "opel"
            code = str(rec.get("code") or "").replace("0x", "").replace("0X", "").upper()
            params = rec.get("params") if isinstance(rec.get("params"), dict) else {}
            first_param = next(iter(params.values()), {}) if params else {}
            did_rows.append({
                "kind": "wp35_opel_psa_did",
                "identifier": f"{model}-{code}",
                "name": rec.get("name"),
                "description": rec.get("applicability_note"),
                "brand": brand,
                "scope": "wp35_opel_psa_dids",
                "header": None,
                "ecu": model,
                "unit": first_param.get("units") if isinstance(first_param, dict) else None,
                "formula": (
                    f"*{first_param.get('factor')}" if isinstance(first_param, dict) and first_param.get("factor") else None
                ),
                "min_value": None,
                "max_value": None,
                "aliases": [rec.get("symbol")] if rec.get("symbol") else [],
                "extra": _extra(rec),
                "license": rec.get("license") or "Apache-2.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_opel_psa",
            })
        for idx, rec in enumerate(data.get("dcm62_f_injector_ima_codes") or [], 1):
            if not isinstance(rec, dict):
                continue
            did = str(rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
            did_rows.append({
                "kind": "wp35_opel_psa_injector_did",
                "identifier": f"{rec.get('model', 'DCM62_F')}-{did or idx}",
                "name": rec.get("name") or did,
                "description": rec.get("platform"),
                "brand": "fiat",
                "scope": "wp35_opel_psa_injector_codes",
                "header": None,
                "ecu": rec.get("model"),
                "unit": None, "formula": None, "min_value": None, "max_value": None,
                "aliases": [],
                "extra": _extra(rec, length_bytes=rec.get("length_bytes")),
                "license": rec.get("license") or "Apache-2.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_opel_psa",
            })
        for idx, rec in enumerate(data.get("dcm62_injector_code_dids") or [], 1):
            if not isinstance(rec, dict):
                continue
            did = str(rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
            did_rows.append({
                "kind": "wp35_opel_psa_injector_did",
                "identifier": f"{rec.get('model', 'DCM62')}-{did or idx}",
                "name": rec.get("name") or did,
                "description": rec.get("access"),
                "brand": "opel",
                "scope": "wp35_opel_psa_injector_codes",
                "header": None,
                "ecu": rec.get("model"),
                "unit": None, "formula": None, "min_value": None, "max_value": None,
                "aliases": [],
                "extra": _extra(rec),
                "license": rec.get("license") or "Apache-2.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_opel_psa",
            })
        ez = data.get("easytronic_mta") or {}
        for rec in ez.get("procedures_reported") or []:
            if not isinstance(rec, dict):
                continue
            manual_rows.append({
                "kind": "wp35_opel_easytronic_ref",
                "identifier": f"EASYTRONIC-{_slug(rec.get('name'))}",
                "title": rec.get("name") or "Easytronic procedure",
                "path": src,
                "url": None,
                "chars": len(json_compact(rec)),
                "keywords": {"status": rec.get("status"), "raw_hex": rec.get("raw_hex")},
                "content": json_compact(rec),
                "brand": "opel",
                "scope": "wp35_opel_easytronic",
                "extra": _extra(rec),
                "license": rec.get("license") or ez.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_opel_psa",
            })
        for note in data.get("platform_notes") or []:
            if not isinstance(note, dict):
                continue
            manual_rows.append({
                "kind": "wp35_opel_psa_note",
                "identifier": f"OPEL-NOTE-{_slug(note.get('note'))[:60]}",
                "title": "Opel/PSA platform note",
                "path": src,
                "url": None,
                "chars": len(str(note.get("note") or "")),
                "keywords": {"note": note.get("note")},
                "content": str(note.get("note") or ""),
                "brand": "opel",
                "scope": "wp35_opel_psa_notes",
                "extra": _extra(note),
                "license": note.get("license") or "Apache-2.0",
                "confidence": _canon_conf(note.get("confidence")),
                "tier": "wp35_opel_psa",
            })
        for rec in data.get("blocked_gaps") or []:
            if not isinstance(rec, dict):
                continue
            gap = str(rec.get("gap") or "gap")
            manual_rows.append({
                "kind": "wp35_opel_psa_blocked_gap",
                "identifier": f"OPEL-GAP-{_slug(gap)}",
                "title": gap,
                "path": src,
                "url": None,
                "chars": len(json_compact(rec)),
                "keywords": {"status": rec.get("status")},
                "content": json_compact(rec),
                "brand": "opel",
                "scope": "wp35_opel_psa_blocked_gaps",
                "extra": _extra(rec),
                "license": rec.get("license") or "Apache-2.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_opel_psa",
            })
        _add_rows(batch, "routines", src, routine_rows, default_license="Apache-2.0", tier="wp35_opel_psa")
        _add_rows(batch, "dids_pids", src, did_rows, default_license="Apache-2.0", tier="wp35_opel_psa")
        _add_rows(batch, "manuals", src, manual_rows, default_license="Apache-2.0", tier="wp35_opel_psa")
        _register(
            batch, data_root, src, "wp35_opel_psa_pre_sgw",
            "WP35 Opel/PSA pre-SGW: 76 routines + 522 DPF/AdBlue/oil/injector DIDs + 9 injector code DIDs",
            "Apache-2.0 (PSA-RE parsed)", len(routine_rows) + len(did_rows) + len(manual_rows),
            tier="wp35_opel_psa",
        )
        stats["opel_routines"] = len(routine_rows)
        stats["opel_dids"] = len(did_rows)
        stats["opel_manuals"] = len(manual_rows)

    # ---- 07: FCA Alfa Romeo / Jeep shared routines + PROXI ------------
    p = base / "07_fca_alfa_jeep_shared_routines.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        routine_rows = []
        did_rows = []
        proxi_rows = []
        manual_rows = []
        topo_rows = []

        for mapping in data.get("shared_ecu_family_mappings") or []:
            if not isinstance(mapping, dict):
                continue
            family = str(mapping.get("ecu_family") or "")
            family_slug = _slug(family)
            for rec in mapping.get("routine_records") or []:
                if not isinstance(rec, dict):
                    continue
                code = str(rec.get("code") or "").replace("0x", "").replace("0X", "").upper()
                model = rec.get("model") or rec.get("ecu_model") or ""
                routine_rows.append({
                    "kind": "wp35_fca_shared_routine",
                    "identifier": f"{family_slug}-{model}-{code}-{_slug(rec.get('name'))}",
                    "name": rec.get("display_name_en") or rec.get("name") or code,
                    "description": rec.get("applies_to") or mapping.get("caveat") or mapping.get("shared_evidence"),
                    "ecu": rec.get("node") or rec.get("model") or mapping.get("ecu_family"),
                    "routine_id": f"31 01 {code}" if code else str(rec.get("name") or ""),
                    "options": {
                        "ecu_family": mapping.get("ecu_family"), "model": rec.get("model") or rec.get("ecu_model"),
                        "code": rec.get("code"), "control": rec.get("control"), "params": rec.get("params"),
                        "results": rec.get("results"), "target_alfa": mapping.get("target_alfa"),
                        "target_jeep": mapping.get("target_jeep"), "caveat": mapping.get("caveat"),
                        "confidence_detail": mapping.get("confidence"),
                    },
                    "procedure": f"31 01 {code}" if code else (rec.get("name") or ""),
                    "brand": "alfaromeo",
                    "scope": f"wp35_fca_shared_{family_slug}",
                    "extra": _extra(rec, ecu_family=mapping.get("ecu_family"),
                                    target_alfa=mapping.get("target_alfa"),
                                    target_jeep=mapping.get("target_jeep")),
                    "license": rec.get("license") or mapping.get("license") or "Apache-2.0",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_fca",
                })
            for rec in mapping.get("ima_code_records") or []:
                if not isinstance(rec, dict):
                    continue
                ident = str(rec.get("identifier") or "").replace("0x", "").replace("0X", "").upper()
                did_rows.append({
                    "kind": "wp35_fca_shared_did",
                    "identifier": f"{family_slug}-{rec.get('ecu_model')}-{ident}",
                    "name": rec.get("name") or ident,
                    "description": rec.get("access"),
                    "brand": "alfaromeo",
                    "scope": f"wp35_fca_shared_{family_slug}",
                    "header": None,
                    "ecu": rec.get("ecu_model"),
                    "unit": None, "formula": None, "min_value": None, "max_value": None,
                    "aliases": [],
                    "extra": _extra(rec, length_bytes=rec.get("length_bytes"),
                                    ecu_family=mapping.get("ecu_family"),
                                    target_alfa=mapping.get("target_alfa"),
                                    target_jeep=mapping.get("target_jeep")),
                    "license": rec.get("license") or mapping.get("license") or "Apache-2.0",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_fca",
                })
            for key in ("dpf_oil_read_lids", "dpf_oil_read_dids"):
                for rec in mapping.get(key) or []:
                    if not isinstance(rec, dict):
                        continue
                    ident = str(rec.get("identifier") or "").replace("0x", "").replace("0X", "").upper()
                    did_rows.append({
                        "kind": "wp35_fca_shared_did",
                        "identifier": f"{family_slug}-{rec.get('ecu_model')}-{ident}",
                        "name": rec.get("name") or ident,
                        "description": rec.get("access"),
                        "brand": "alfaromeo",
                        "scope": f"wp35_fca_shared_{family_slug}",
                        "header": None,
                        "ecu": rec.get("ecu_model"),
                        "unit": None, "formula": None, "min_value": None, "max_value": None,
                        "aliases": [],
                        "extra": _extra(rec, length_bytes=rec.get("length_bytes"),
                                        ecu_family=mapping.get("ecu_family"),
                                        target_alfa=mapping.get("target_alfa"),
                                        target_jeep=mapping.get("target_jeep")),
                        "license": rec.get("license") or mapping.get("license") or "Apache-2.0",
                        "confidence": _canon_conf(rec.get("confidence")),
                        "tier": "wp35_fca",
                    })

        # Jeep non-zero routine coverage: MES supported systems are tool
        # coverage metadata (no raw bytes found), recorded honestly as such.
        mes = data.get("mes_supported_system_matrix") or {}
        for model_name, entry in mes.items():
            if not isinstance(entry, dict):
                continue
            if "Jeep" not in model_name:
                continue
            for idx, sysname in enumerate(entry.get("key_systems") or [], 1):
                routine_rows.append({
                    "kind": "wp35_fca_jeep_mes_coverage",
                    "identifier": f"JEEP-MES-{_slug(model_name)}-{idx:02d}-{_slug(sysname)}",
                    "name": sysname,
                    "description": f"MES supported system coverage only (no raw hex) - {model_name}",
                    "ecu": sysname,
                    "routine_id": "",
                    "options": {"model": model_name, "raw_hex_available": False,
                                "source": entry.get("source"), "coverage_only": True},
                    "procedure": "",
                    "brand": "jeep",
                    "scope": "wp35_fca_jeep_mes_coverage",
                    "extra": _extra(entry, model=model_name, system=sysname, raw_hex_available=False),
                    "license": entry.get("license") or "public tool support metadata",
                    "confidence": _canon_conf(entry.get("confidence")),
                    "tier": "wp35_fca",
                })

        fca_ref = data.get("fca_29bit_uds_reference") or {}
        for rec in fca_ref.get("addressing") or []:
            if not isinstance(rec, dict):
                continue
            tx = _hex_int(rec.get("tx"))
            rx = _hex_int(rec.get("rx"))
            if tx is None or rx is None:
                continue
            topo_rows.append({
                "brand": "alfaromeo",
                "ecu_name": f"FCA 29bit {rec.get('ecu')}",
                "protocol": "UDS 29-bit CAN",
                "tx_id": tx,
                "rx_id": rx,
                "addressing": "29bit",
                "bus": "CAN 500kbps",
                "scope": "wp35_fca_29bit_reference",
                "extra": _extra(rec),
                "license": rec.get("license") or "public-github-source",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_fca",
            })
        for idx, rec in enumerate(fca_ref.get("dpf_read_dids") or [], 1):
            if not isinstance(rec, dict):
                continue
            req = str(rec.get("request") or "")
            m = re.findall(r"22\s+([0-9A-Fa-f]{2})\s+([0-9A-Fa-f]{2})", req)
            if m:
                ident = (m[0][0] + m[0][1]).upper()
            else:
                nums = re.findall(r"[0-9A-Fa-f]{4}", req)
                ident = nums[0].upper() if nums else f"FCA-DID-{idx}"
            did_rows.append({
                "kind": "wp35_fca_29bit_dpf_did",
                "identifier": ident,
                "name": rec.get("name"),
                "description": req,
                "brand": "alfaromeo",
                "scope": "wp35_fca_29bit_reference",
                "header": "18DA10F1",
                "ecu": "FCA 29bit ECM (Giulia/Stelvio reference)",
                "unit": None, "formula": rec.get("formula"), "min_value": None, "max_value": None,
                "aliases": [],
                "extra": _extra(rec),
                "license": rec.get("license") or "public-github-source",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_fca",
            })
        for idx, rec in enumerate(fca_ref.get("source_identified_std_requests") or [], 1):
            if not isinstance(rec, dict):
                continue
            routine_rows.append({
                "kind": "wp35_fca_29bit_std_request",
                "identifier": f"FCA-29BIT-{idx:02d}-{_slug(rec.get('name'))}",
                "name": rec.get("name") or f"FCA 29-bit request {idx}",
                "description": rec.get("addr"),
                "ecu": rec.get("addr"),
                "routine_id": "",
                "options": {"addr": rec.get("addr"), "sequence": rec.get("sequence")},
                "procedure": " -> ".join(str(x) for x in (rec.get("sequence") or [])),
                "brand": "alfaromeo",
                "scope": "wp35_fca_29bit_reference",
                "extra": _extra(rec),
                "license": rec.get("license") or "public-github-source",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_fca",
            })

        proxi = data.get("proxi_mappings") or {}
        ren = proxi.get("renegade_compass_500x_family") or {}
        for idx, rec in enumerate(ren.get("entries") or [], 1):
            if not isinstance(rec, dict):
                continue
            applies = [str(x) for x in (rec.get("applies_to") or [])]
            brands = []
            if any("Jeep" in x for x in applies):
                brands.append("jeep")
            if any("Fiat" in x for x in applies):
                brands.append("fiat")
            if not brands:
                brands = ["jeep"]
            byte = rec.get("byte_index")
            try:
                byte_int = int(byte) if byte is not None else None
            except (TypeError, ValueError):
                byte_int = None
            if byte_int is not None and not (0 <= byte_int <= 255):
                byte_int = None
            for brand in brands:
                proxi_rows.append({
                    "kind": "wp35_fca_proxi_byte",
                    "identifier": f"WP35-FCA-{brand.upper()}-{idx:02d}-B{byte_int if byte_int is not None else 'X'}-{_slug(rec.get('feature'))}",
                    "brand": brand,
                    "platform": "Jeep Renegade BU / Compass MP / Fiat 500X 334 / Fiat Tipo 356",
                    "scope": "wp35_fca_proxi_family",
                    "byte_index": byte_int,
                    "bit_mask": rec.get("bit_mask"),
                    "feature": rec.get("feature") or "",
                    "values_json": rec.get("values") if isinstance(rec.get("values"), dict) else {},
                    "notes": rec.get("notes") or ren.get("pre_sgw_caveat"),
                    "aliases": [x for x in applies if x],
                    "extra": _extra(rec, pre_sgw_caveat=ren.get("pre_sgw_caveat"),
                                    applies_to=applies),
                    "license": rec.get("license") or "public-forum-reference",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_fca",
                })
        mito = proxi.get("alfa_mito_legacy") or {}
        for idx, rec in enumerate(mito.get("entries") or [], 1):
            if not isinstance(rec, dict):
                continue
            byte = rec.get("byte_index")
            try:
                byte_int = int(byte) if byte is not None else None
            except (TypeError, ValueError):
                byte_int = None
            if byte_int is not None and not (0 <= byte_int <= 255):
                byte_int = None
            proxi_rows.append({
                "kind": "wp35_fca_proxi_byte",
                "identifier": f"WP35-FCA-MITO-{idx:02d}-B{byte_int}-{_slug(rec.get('feature'))}",
                "brand": "alfaromeo",
                "platform": "Alfa Romeo MiTo 955 legacy",
                "scope": "wp35_fca_proxi_mito",
                "byte_index": byte_int,
                "bit_mask": rec.get("bit_mask"),
                "feature": rec.get("feature") or "",
                "values_json": rec.get("values") if isinstance(rec.get("values"), dict) else {},
                "notes": rec.get("notes") or mito.get("gap"),
                "aliases": [str(x) for x in (rec.get("applies_to") or [])],
                "extra": _extra(rec, applies_to=rec.get("applies_to"), mito_gap=mito.get("gap")),
                "license": rec.get("license") or "public-forum-reference",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_fca",
            })
        giulia = proxi.get("alfa_giulia_stelvio_reference") or {}
        for rec in giulia.get("key_entries") or []:
            if not isinstance(rec, dict):
                continue
            ident = str(rec.get("id") or f"FCA-REF-{_slug(rec.get('feature'))}")
            manual_rows.append({
                "kind": "wp35_fca_giulia_stelvio_proxi_ref",
                "identifier": ident,
                "title": rec.get("feature") or ident,
                "path": src,
                "url": rec.get("source_url"),
                "chars": len(json_compact(rec)),
                "keywords": {"platform": rec.get("platform"), "feature": rec.get("feature")},
                "content": json_compact(rec),
                "brand": "alfaromeo",
                "scope": "wp35_fca_giulia_stelvio_proxi_reference",
                "extra": _extra(rec, note=giulia.get("note")),
                "license": rec.get("license") or "public-forum-reference",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_fca",
            })
        for rec in data.get("blocked_gaps") or []:
            if not isinstance(rec, dict):
                continue
            gap = str(rec.get("gap") or "gap")
            manual_rows.append({
                "kind": "wp35_fca_blocked_gap",
                "identifier": f"FCA-GAP-{_slug(gap)}",
                "title": gap,
                "path": src,
                "url": None,
                "chars": len(json_compact(rec)),
                "keywords": {"status": rec.get("status")},
                "content": json_compact(rec),
                "brand": "fiat",
                "scope": "wp35_fca_blocked_gaps",
                "extra": _extra(rec),
                "license": rec.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_fca",
            })

        _add_rows(batch, "routines", src, routine_rows, default_license="Apache-2.0 / public reference", tier="wp35_fca")
        _add_rows(batch, "dids_pids", src, did_rows, default_license="Apache-2.0 / community", tier="wp35_fca")
        _add_rows(batch, "proxi_coding", src, proxi_rows, default_license="public-forum-reference", tier="wp35_fca")
        _add_rows(batch, "ecu_topology", src, topo_rows, default_license="public-github-source", tier="wp35_fca")
        _add_rows(batch, "manuals", src, manual_rows, default_license="mixed per-row", tier="wp35_fca")
        _register(
            batch, data_root, src, "wp35_fca_alfa_jeep_shared",
            "WP35 FCA Alfa Romeo/Jeep shared EDC16C39/Marelli routines + Renegade/500X/Tipo/MiTo PROXI maps",
            "Apache-2.0 / public forum reference", len(routine_rows) + len(did_rows) + len(proxi_rows) + len(topo_rows) + len(manual_rows),
            tier="wp35_fca",
        )
        stats["fca_routines"] = len(routine_rows)
        stats["fca_dids"] = len(did_rows)
        stats["fca_proxi"] = len(proxi_rows)
        stats["fca_topo"] = len(topo_rows)
        stats["fca_manuals"] = len(manual_rows)

    return stats


# ---------------------------------------------------------------------------
# 2. WP35 HKMC / Chery / MG / BYD
# ---------------------------------------------------------------------------
def _ingest_hkmc_chery_mg_byd(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged/wp35_hkmc_cn/extracted"
    stats: dict[str, int] = {}

    # ---- HKMC canair Ioniq AE EV assets --------------------------------
    p = base / "hkmc_local_canair_uds_assets.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        pids_by_did: dict[str, list[dict]] = defaultdict(list)
        for rec in data.get("new_ioniq_ae_ev_pids_from_yaml") or []:
            if not isinstance(rec, dict):
                continue
            did = str(rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
            if did:
                pids_by_did[did].append(rec)
        pid_rows: list[dict] = []
        for did, recs in pids_by_did.items():
            first = recs[0]
            params = []
            for r in recs:
                for pn in r.get("parameters") or []:
                    if pn not in params:
                        params.append(pn)
            pid_rows.append({
                "kind": "wp35_hkmc_canair_pid",
                "identifier": did,
                "name": params[0] if params else did,
                "description": f"Ioniq AE EV canair profile PID {did}",
                "brand": "hyundai",
                "scope": "wp35_hkmc_canair_ioniq_ae",
                "header": first.get("tx_id"),
                "ecu": ",".join(sorted({str(r.get("ecu") or "") for r in recs})),
                "unit": None,
                "formula": None,
                "min_value": first.get("min"),
                "max_value": first.get("max"),
                "aliases": params[:8],
                "extra": {
                    "profile": "hyundai-ioniq-ae-ev",
                    "definitions": recs,
                    "vehicle_verified": False,
                },
                "license": first.get("license") or "MIT (code) / CC-BY-4.0 (profiles)",
                "confidence": _canon_conf(first.get("confidence")),
                "tier": "wp35_hkmc",
            })
        dtc_rows: list[dict] = []
        for rec in data.get("new_ioniq_ae_ev_dtcs") or []:
            if not isinstance(rec, dict):
                continue
            dtc_rows.append({
                "code": str(rec.get("code") or ""),
                "brand": "hyundai",
                "scope": "wp35_hkmc_canair_ioniq_ae_dtc",
                "title": rec.get("description"),
                "title_tr": None,
                "description": rec.get("description"),
                "description_tr": None,
                "system": rec.get("ecu"),
                "category": rec.get("profile"),
                "severity": None,
                "aliases": [],
                "related_codes": [],
                "extra": _extra(rec),
                "license": rec.get("license") or "MIT (code) / CC-BY-4.0 (profiles)",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_hkmc",
            })
        ioc_rows: list[dict] = []
        for rec in data.get("iocontrol_0x2F_all_profiles") or []:
            if not isinstance(rec, dict):
                continue
            did = str(rec.get("did") or "").upper()
            ecu = str(rec.get("ecu") or "")
            ioc_rows.append({
                "kind": "wp35_hkmc_canair_iocontrol_2f",
                "identifier": f"{rec.get('profile') or 'ioniq'}-{ecu}-{did}",
                "name": rec.get("label") or f"{ecu} {did}",
                "description": rec.get("notes"),
                "ecu": ecu,
                "routine_id": did,
                "options": {
                    "service": "0x2F InputOutputControlByIdentifier",
                    "did": did, "on": rec.get("on"), "off": rec.get("off"),
                    "verified_flag": rec.get("verified"), "vehicle_states": rec.get("vehicle_states"),
                    "profile": rec.get("profile"), "section": rec.get("section"),
                    "source": rec.get("source"),
                },
                "procedure": f"ON {rec.get('on')} / OFF {rec.get('off')}",
                "brand": "hyundai",
                "scope": "wp35_hkmc_canair_iocontrol",
                "extra": _extra(rec),
                "license": rec.get("license") or "MIT (code) / CC-BY-4.0 (profiles)",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_hkmc",
            })
        probe_rows: list[dict] = []
        for rec in data.get("routines_0x31_all_profiles") or []:
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("rid") or "").upper()
            probe_rows.append({
                "kind": "wp35_hkmc_canair_routine_probe",
                "identifier": f"{rec.get('ecu')}-{rid}",
                "name": f"BCM routine {rid} probe (NRC {rec.get('nrc')})",
                "description": rec.get("nrc_desc"),
                "ecu": rec.get("ecu"),
                "routine_id": rid,
                "options": {"nrc": rec.get("nrc"), "nrc_desc": rec.get("nrc_desc"),
                            "section": rec.get("section"), "source": rec.get("source")},
                "procedure": "",
                "brand": "hyundai",
                "scope": "wp35_hkmc_canair_routines",
                "extra": _extra(rec),
                "license": rec.get("license") or "MIT (code) / CC-BY-4.0 (profiles)",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_hkmc",
            })
        spec = data.get("hkmc_uds_spec_findings") or {}
        manual_rows = [{
            "kind": "wp35_hkmc_uds_spec_note",
            "identifier": "HKMC-ES95486-UDS-SPEC-FINDINGS",
            "title": "HKMC ES95486 UDS specification findings (local reference)",
            "path": src,
            "url": None,
            "chars": len(json_compact(spec)),
            "keywords": {"source": spec.get("source"), "note": spec.get("note")},
            "content": json_compact(spec),
            "brand": "hyundai",
            "scope": "wp35_hkmc_canair_spec",
            "extra": {"vehicle_verified": False, "spec": spec},
            "license": "Hyundai/Kia ES95486 summary; local reference only",
            "confidence": "imported_unverified",
            "tier": "wp35_hkmc",
        }]
        _add_rows(batch, "dids_pids", src, pid_rows, default_license="MIT (code) / CC-BY-4.0 (profiles)", tier="wp35_hkmc")
        _add_rows(batch, "dtcs", src, dtc_rows, default_license="MIT (code) / CC-BY-4.0 (profiles)", tier="wp35_hkmc")
        _add_rows(batch, "routines", src, ioc_rows + probe_rows, default_license="MIT (code) / CC-BY-4.0 (profiles)", tier="wp35_hkmc")
        _add_rows(batch, "manuals", src, manual_rows, default_license="local reference only", tier="wp35_hkmc")
        _register(
            batch, data_root, src, "wp35_hkmc_canair_uds_assets",
            "WP35 HKMC canair Ioniq AE: 37 PIDs + 226 DTCs + 107 0x2F IOControls + 2 routine probes",
            "MIT (code) / CC-BY-4.0 (profiles)", len(pid_rows) + len(dtc_rows) + len(ioc_rows) + len(probe_rows) + len(manual_rows),
            tier="wp35_hkmc",
        )
        stats["hkmc_canair_pids"] = len(pid_rows)
        stats["hkmc_canair_dtcs"] = len(dtc_rows)
        stats["hkmc_canair_ioctls"] = len(ioc_rows)

    # ---- HKMC CarCoding ECU map + settings + CarScanner + TSBs --------
    p = base / "hkmc_carcoding_ecu_map.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        topo_rows = []
        for rec in data.get("new_pairs") or []:
            if not isinstance(rec, dict):
                continue
            tx = _hex_int(rec.get("tx"))
            rx = _hex_int(rec.get("rx"))
            if tx is None or rx is None:
                continue
            topo_rows.append({
                "brand": "hyundai",
                "ecu_name": str(rec.get("name") or f"Hyundai ECU {tx:03X}"),
                "protocol": "UDS/KWP 11-bit scan map",
                "tx_id": tx,
                "rx_id": rx,
                "addressing": "11bit",
                "bus": "CAN",
                "scope": "wp35_hkmc_carcoding_new_pairs",
                "extra": _extra(rec, type=rec.get("type"), priority=rec.get("priority")),
                "license": rec.get("license") or data.get("license") or "CarCoding public reference",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_hkmc",
            })
        _add_rows(batch, "ecu_topology", src, topo_rows, default_license="CarCoding public reference", tier="wp35_hkmc")
        _register(
            batch, data_root, src, "wp35_hkmc_carcoding_ecu_map",
            "WP35 HKMC CarCoding ECU map (18 new TX/RX pairs; 56 total records audited)",
            "© 2026 BUBISOFT / CarCoding; local reference only", len(topo_rows),
            tier="wp35_hkmc",
        )
        stats["hkmc_carcoding_new_pairs"] = len(topo_rows)

    p = base / "hkmc_carcoding_coding_settings.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows: list[dict] = []
        for module_name, mod in (data.get("modules") or {}).items():
            if not isinstance(mod, dict):
                continue
            for idx, setting in enumerate(mod.get("settings") or [], 1):
                rows.append({
                    "kind": "wp35_hkmc_carcoding_setting",
                    "identifier": f"HKMC-{_slug(module_name)}-{idx:02d}",
                    "title": str(setting),
                    "path": src,
                    "url": mod.get("source"),
                    "chars": len(str(setting)),
                    "keywords": {"module": module_name, "write_supported": mod.get("write_supported")},
                    "content": str(setting),
                    "brand": "hyundai",
                    "scope": "wp35_hkmc_carcoding_settings",
                    "extra": {
                        "module": module_name, "setting": setting,
                        "write_supported": mod.get("write_supported"),
                        "settings_count": mod.get("settings_count"),
                        "source": mod.get("source"),
                        "original_confidence": data.get("confidence"),
                        "vehicle_verified": False,
                    },
                    "license": data.get("license") or "CarCoding public reference",
                    "confidence": _canon_conf(data.get("confidence")),
                    "tier": "wp35_hkmc",
                })
        _add_rows(batch, "manuals", src, rows, default_license="CarCoding public reference", tier="wp35_hkmc")
        _register(
            batch, data_root, src, "wp35_hkmc_carcoding_settings",
            "WP35 HKMC CarCoding coding metadata (37 setting names: CLU 17 + BCM TPMS 18 + TPMS 2)",
            "© 2026 BUBISOFT / CarCoding; local reference only", len(rows),
            tier="wp35_hkmc",
        )
        stats["hkmc_coding_settings"] = len(rows)

    p = base / "hkmc_carscanner_service_functions.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        for idx, raw in enumerate(data.get("brake_system_bleed_models") or [], 1):
            rows.append({
                "kind": "wp35_hkmc_carscanner_function",
                "identifier": f"HKMC-CS-BLEED-{idx:02d}",
                "title": "Brake system bleed",
                "path": src,
                "url": data.get("source"),
                "chars": len(str(raw)),
                "keywords": {"compatibility": raw},
                "content": str(raw),
                "brand": "hyundai",
                "scope": "wp35_hkmc_carscanner_functions",
                "extra": {"compatibility": raw, "vehicle_verified": False},
                "license": data.get("license") or "Car Scanner public page",
                "confidence": _canon_conf(data.get("confidence")),
                "tier": "wp35_hkmc",
            })
        for idx, rec in enumerate(data.get("engine_powertrain") or [], 1):
            if not isinstance(rec, dict):
                continue
            rows.append({
                "kind": "wp35_hkmc_carscanner_function",
                "identifier": f"HKMC-CS-ENG-{idx:02d}-{_slug(rec.get('name'))}",
                "title": rec.get("name") or f"Service function {idx}",
                "path": src,
                "url": rec.get("source"),
                "chars": len(json_compact(rec)),
                "keywords": {"compatibility": rec.get("compatibility"), "conditions": rec.get("conditions")},
                "content": json_compact(rec),
                "brand": "hyundai",
                "scope": "wp35_hkmc_carscanner_functions",
                "extra": _extra(rec),
                "license": rec.get("license") or data.get("license") or "Car Scanner public page",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_hkmc",
            })
        for idx, raw in enumerate(data.get("service_maintenance") or [], 1):
            rows.append({
                "kind": "wp35_hkmc_carscanner_function",
                "identifier": f"HKMC-CS-MAINT-{idx:02d}",
                "title": str(raw),
                "path": src,
                "url": data.get("source"),
                "chars": len(str(raw)),
                "keywords": {"service_maintenance": raw},
                "content": str(raw),
                "brand": "hyundai",
                "scope": "wp35_hkmc_carscanner_functions",
                "extra": {"service_maintenance": raw, "vehicle_verified": False},
                "license": data.get("license") or "Car Scanner public page",
                "confidence": _canon_conf(data.get("confidence")),
                "tier": "wp35_hkmc",
            })
        _add_rows(batch, "manuals", src, rows, default_license="Car Scanner public page", tier="wp35_hkmc")
        _register(
            batch, data_root, src, "wp35_hkmc_carscanner_service_functions",
            "WP35 HKMC Car Scanner service function names (no raw bytes)",
            "© Car Scanner (0vZ); local reference only", len(rows),
            tier="wp35_hkmc",
        )
        stats["hkmc_carscanner_functions"] = len(rows)

    p = base / "hkmc_zakwakian_dtc_tsb_additions.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        for rec in data.get("records") or []:
            if not isinstance(rec, dict) or rec.get("already_in_sqlite_any_brand"):
                continue
            rows.append({
                "code": str(rec.get("code") or ""),
                "brand": rec.get("brand") or "hyundai",
                "scope": "wp35_hkmc_tsb_dtc",
                "title": rec.get("name"),
                "title_tr": None,
                "description": rec.get("cars"),
                "description_tr": None,
                "system": None,
                "category": "NHTSA TSB",
                "severity": None,
                "aliases": [],
                "related_codes": [],
                "extra": _extra(rec, oem_source=rec.get("oem_source"), cars=rec.get("cars")),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence"), "oem_manual"),
                "tier": "wp35_hkmc",
            })
        _add_rows(batch, "dtcs", src, rows, default_license="MIT", tier="wp35_hkmc")
        _register(
            batch, data_root, src, "wp35_hkmc_zakwakian_tsb_dtcs",
            "WP35 HKMC Zakwakian/NHTSA TSB DTC additions (16 absent-from-SQLite rows)",
            "MIT", len(rows), tier="wp35_hkmc",
            notes="Only the 16 DTCs absent from SQLite any brand are imported; remaining 35 were already present.",
        )
        stats["hkmc_tsb_new_dtcs"] = len(rows)

    p = base / "hkmc_procedures_and_service_routine_refs.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        for idx, rec in enumerate(data.get("records") or [], 1):
            if not isinstance(rec, dict):
                continue
            rows.append({
                "kind": "wp35_hkmc_procedure_ref",
                "identifier": f"HKMC-PROC-{idx:02d}-{_slug(rec.get('topic'))}",
                "title": rec.get("topic") or f"HKMC procedure {idx}",
                "path": src,
                "url": rec.get("source"),
                "chars": len(json_compact(rec)),
                "keywords": {"hex_published": rec.get("hex_published")},
                "content": json_compact(rec),
                "brand": "hyundai",
                "scope": "wp35_hkmc_procedure_refs",
                "extra": _extra(rec),
                "license": rec.get("license") or data.get("license") or "public reference",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_hkmc",
            })
        _add_rows(batch, "manuals", src, rows, default_license="public reference", tier="wp35_hkmc")
        _register(
            batch, data_root, src, "wp35_hkmc_procedure_refs",
            "WP35 HKMC procedure references (7DCT/SAS/EPB/SGW; names only, no hex)",
            "public articles/vendor pages", len(rows), tier="wp35_hkmc",
        )
        stats["hkmc_procedure_refs"] = len(rows)

    p = base / "hkmc_local_battery_emulator_bms_uds.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        for rec in data.get("records") or []:
            if not isinstance(rec, dict):
                continue
            ident = str(rec.get("id") or "hkmc_bms_sequence")
            rows.append({
                "kind": "wp35_hkmc_bms_sequence",
                "identifier": ident,
                "name": rec.get("scope") or ident,
                "description": rec.get("safety"),
                "ecu": "Kia/Hyundai BMS",
                "routine_id": "2F F0 31 / 2F F0 32" if "contactor" in ident else "11 03",
                "options": {"tx_rx": rec.get("tx_rx"), "can_fd": rec.get("can_fd"),
                            "sequence": rec.get("sequence"), "safety": rec.get("safety"),
                            "source_file": rec.get("source_file")},
                "procedure": json_compact(rec.get("sequence") or []),
                "brand": "hyundai",
                "scope": "wp35_hkmc_bms_uds",
                "extra": _extra(rec),
                "license": rec.get("license") or "GPL-3.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_hkmc",
            })
        _add_rows(batch, "routines", src, rows, default_license="GPL-3.0", tier="wp35_hkmc")
        _register(
            batch, data_root, src, "wp35_hkmc_battery_emulator_bms",
            "WP35 HKMC Battery-Emulator BMS UDS sequences (safety-critical reference metadata)",
            "GPL-3.0", len(rows), tier="wp35_hkmc",
        )
        stats["hkmc_bms_sequences"] = len(rows)

    # ---- Chery ----------------------------------------------------------
    p = base / "chery_carcoding_ecu_map.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        for rec in data.get("new_pairs") or []:
            if not isinstance(rec, dict):
                continue
            tx = _hex_int(rec.get("tx"))
            rx = _hex_int(rec.get("rx"))
            if tx is None or rx is None:
                continue
            rows.append({
                "brand": "chery",
                "ecu_name": str(rec.get("name") or f"Chery ECU {tx:03X}"),
                "protocol": "UDS/KWP 11-bit scan map",
                "tx_id": tx,
                "rx_id": rx,
                "addressing": "11bit",
                "bus": "CAN",
                "scope": "wp35_chery_carcoding_new_pairs",
                "extra": _extra(rec, type=rec.get("type"), priority=rec.get("priority")),
                "license": rec.get("license") or data.get("license") or "CarCoding public reference",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_chery",
            })
        _add_rows(batch, "ecu_topology", src, rows, default_license="CarCoding public reference", tier="wp35_chery")
        _register(
            batch, data_root, src, "wp35_chery_carcoding_ecu_map",
            "WP35 Chery CarCoding ECU map (+31 new TX/RX pairs; 39 module definitions)",
            "© 2026 BUBISOFT / CarCoding; local reference only", len(rows),
            tier="wp35_chery",
        )
        stats["chery_carcoding_new_pairs"] = len(rows)

    p = base / "chery_carcoding_coding_and_dtc.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        dtc_rows = []
        for rec in data.get("fault_codes") or []:
            if not isinstance(rec, dict):
                continue
            dtc_rows.append({
                "code": str(rec.get("code") or ""),
                "brand": "chery",
                "scope": "wp35_chery_cvt25_dtc",
                "title": rec.get("description"),
                "title_tr": None,
                "description": rec.get("description"),
                "description_tr": None,
                "system": "CVT25",
                "category": "CVT25",
                "severity": None,
                "aliases": [],
                "related_codes": [],
                "extra": _extra(rec, transmission="CVT25"),
                "license": rec.get("license") or data.get("license") or "CarCoding public reference",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_chery",
            })
        manual_rows = []
        mod = data.get("coding_module") or {}
        if isinstance(mod, dict):
            for idx, setting in enumerate(mod.get("settings") or [], 1):
                manual_rows.append({
                    "kind": "wp35_chery_coding_setting",
                    "identifier": f"CHERY-COD-{idx:02d}-{_slug(setting)}",
                    "title": str(setting),
                    "path": src,
                    "url": mod.get("source"),
                    "chars": len(str(setting)),
                    "keywords": {"module": mod.get("name"), "write_supported": mod.get("write_supported")},
                    "content": str(setting),
                    "brand": "chery",
                    "scope": "wp35_chery_coding_settings",
                    "extra": {"module": mod.get("name"), "setting": setting,
                              "write_supported": mod.get("write_supported"),
                              "shared_by": mod.get("shared_by"),
                              "original_confidence": data.get("confidence"),
                              "vehicle_verified": False},
                    "license": data.get("license") or "CarCoding public reference",
                    "confidence": _canon_conf(data.get("confidence")),
                    "tier": "wp35_chery",
                })
        for rec in data.get("supported_models") or []:
            if not isinstance(rec, dict):
                continue
            manual_rows.append({
                "kind": "wp35_chery_coding_support_note",
                "identifier": f"CHERY-SUPPORT-{_slug(rec.get('model'))}",
                "title": f"Chery {rec.get('model')} coding support",
                "path": src,
                "url": None,
                "chars": len(json_compact(rec)),
                "keywords": {"model": rec.get("model"), "coding_modules": rec.get("coding_modules")},
                "content": json_compact(rec),
                "brand": "chery",
                "scope": "wp35_chery_coding_support",
                "extra": _extra(rec),
                "license": rec.get("license") or data.get("license") or "CarCoding public reference",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_chery",
            })
        _add_rows(batch, "dtcs", src, dtc_rows, default_license="CarCoding public reference", tier="wp35_chery")
        _add_rows(batch, "manuals", src, manual_rows, default_license="CarCoding public reference", tier="wp35_chery")
        _register(
            batch, data_root, src, "wp35_chery_carcoding_coding_dtc",
            "WP35 Chery CarCoding 11 coding metadata settings + 5 CVT25 DTCs",
            "© 2026 BUBISOFT / CarCoding; local reference only", len(dtc_rows) + len(manual_rows),
            tier="wp35_chery",
        )
        stats["chery_cvt25_dtcs"] = len(dtc_rows)
        stats["chery_coding_settings"] = sum(1 for r in manual_rows if r["kind"] == "wp35_chery_coding_setting")

    p = base / "chery_bcm_188bit_coding_evidence.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        # Deliberately NOT imported into proxi_coding: community-only
        # search-index evidence with unresolved bit layout; keep as reference.
        rows = [{
            "kind": "wp35_chery_bcm_coding_evidence_ref",
            "identifier": "CHERY-BCM-188BIT-EVIDENCE-REF",
            "title": "Chery BCM 188-bit/48-bit coding community evidence (reference only, NOT proxi_coding bytes)",
            "path": src,
            "url": str((data.get("source") or [""])[0]) if isinstance(data.get("source"), list) and data.get("source") else None,
            "chars": len(json_compact(data)),
            "keywords": {"confidence": data.get("confidence"), "caveat": data.get("note")},
            "content": json_compact(data),
            "brand": "chery",
            "scope": "wp35_chery_bcm_coding_evidence_ref",
            "extra": {
                "community_reported_edits": data.get("community_reported_edits"),
                "code_formats": data.get("code_formats"),
                "carscanner_tiggo4_pro_2024_note": data.get("carscanner_tiggo4_pro_2024_note"),
                "proxi_coding_imported": False,
                "vehicle_verified": False,
            },
            "license": data.get("license") or "public forum snippets; local reference only",
            "confidence": _canon_conf(data.get("confidence")),
            "tier": "wp35_chery",
        }]
        _add_rows(batch, "manuals", src, rows, default_license="public forum snippets", tier="wp35_chery")
        _register(
            batch, data_root, src, "wp35_chery_bcm_coding_evidence_ref",
            "WP35 Chery BCM 188-bit/48-bit community coding evidence (reference only, NOT verified proxi bytes)",
            "public forum snippets / tool pages; local reference only", len(rows),
            tier="wp35_chery",
            notes="Deliberately kept out of proxi_coding per WP35 report caveat (unverified community char/bit edits).",
        )
        stats["chery_bcm_coding_ref"] = len(rows)

    p = base / "chery_tiggo7pro_can_topology.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows: list[dict] = []
        overview = {
            "schema": data.get("schema"), "scope": data.get("scope"),
            "bus_speed": data.get("bus_speed"), "dlc": data.get("dlc"),
            "central_gateway": data.get("central_gateway"), "termination": data.get("termination"),
            "configuration_error_note": data.get("configuration_error_note"),
        }
        rows.append({
            "kind": "wp35_chery_tiggo7pro_can_overview",
            "identifier": "CHERY-TIGGO7PRO-CAN-OVERVIEW",
            "title": "Chery Tiggo 7 Pro CAN system overview",
            "path": src,
            "url": str(data.get("source") or "").split(" ")[0],
            "chars": len(json_compact(overview)),
            "keywords": {"bus_speed": data.get("bus_speed"), "dlc": data.get("dlc")},
            "content": json_compact(overview),
            "brand": "chery",
            "scope": "wp35_chery_tiggo7pro_can_topology",
            "extra": {"vehicle_verified": False, **overview},
            "license": data.get("license") or "Chery service manual local reference",
            "confidence": _canon_conf(data.get("confidence")),
            "tier": "wp35_chery",
        })
        for bus_name, bus in (data.get("buses") or {}).items():
            if not isinstance(bus, dict):
                continue
            rows.append({
                "kind": "wp35_chery_tiggo7pro_can_bus",
                "identifier": f"CHERY-T7P-BUS-{_slug(bus_name)}",
                "title": f"Chery Tiggo 7 Pro {bus_name}",
                "path": src,
                "url": None,
                "chars": len(json_compact(bus)),
                "keywords": {"bus": bus_name, "cgw_pins": bus.get("cgw_pins")},
                "content": json_compact(bus),
                "brand": "chery",
                "scope": "wp35_chery_tiggo7pro_can_topology",
                "extra": _extra(bus, bus=bus_name, cgw_pins=bus.get("cgw_pins")),
                "license": data.get("license") or "Chery service manual local reference",
                "confidence": _canon_conf(data.get("confidence")),
                "tier": "wp35_chery",
            })
            for idx, mod in enumerate(bus.get("modules") or [], 1):
                if not isinstance(mod, dict):
                    continue
                rows.append({
                    "kind": "wp35_chery_tiggo7pro_can_module",
                    "identifier": f"CHERY-T7P-{_slug(bus_name)}-{idx:02d}-{_slug(mod.get('module'))}",
                    "title": mod.get("module") or f"Tiggo 7 Pro module {idx}",
                    "path": src,
                    "url": None,
                    "chars": len(json_compact(mod)),
                    "keywords": {"bus": bus_name, "connector": mod.get("connector"), "pins_h_l": mod.get("pins_h_l")},
                    "content": json_compact(mod),
                    "brand": "chery",
                    "scope": "wp35_chery_tiggo7pro_can_topology",
                    "extra": _extra(mod, bus=bus_name, cgw_pins=bus.get("cgw_pins")),
                    "license": mod.get("license") or data.get("license") or "Chery service manual local reference",
                    "confidence": _canon_conf(mod.get("confidence") or data.get("confidence")),
                    "tier": "wp35_chery",
                })
        _add_rows(batch, "manuals", src, rows, default_license="Chery service manual local reference", tier="wp35_chery")
        _register(
            batch, data_root, src, "wp35_chery_tiggo7pro_can_topology",
            "WP35 Chery Tiggo 7 Pro CAN system manual topology (5 buses + 33 modules + CGW pin map)",
            "© Chery Automobile Co. service manual mirror; local reference only", len(rows),
            tier="wp35_chery",
        )
        stats["chery_topology_rows"] = len(rows)

    p = base / "chery_xtool_v9_80_functions.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        for rec in data.get("sp_service_functions") or []:
            if not isinstance(rec, dict):
                continue
            sp = str(rec.get("sp") or "")
            rows.append({
                "kind": "wp35_chery_xtool_service_ref",
                "identifier": sp,
                "title": rec.get("name") or sp,
                "path": src,
                "url": rec.get("source") or data.get("source"),
                "chars": len(str(rec.get("name") or "")),
                "keywords": {"system": rec.get("system"), "sp": sp},
                "content": f"{rec.get('name')} [{rec.get('system')}]",
                "brand": "chery",
                "scope": "wp35_chery_xtool_service_refs",
                "extra": _extra(rec, hex_available=False),
                "license": rec.get("license") or data.get("license") or "XTOOL public PDF",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_chery",
            })
        _add_rows(batch, "manuals", src, rows, default_license="XTOOL public PDF", tier="wp35_chery")
        _register(
            batch, data_root, src, "wp35_chery_xtool_service_refs",
            "WP35 Chery XTOOL v9.80 service function references (1,870 SP names; no hex IDs)",
            "© XTOOL public function-list PDF", len(rows),
            tier="wp35_chery",
            notes="Function names/coverage metadata only; hex_available=false.",
        )
        stats["chery_xtool_refs"] = len(rows)

    p = base / "chery_fcar_v11_71_functions.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        for idx, rec in enumerate(data.get("rows") or [], 1):
            if not isinstance(rec, dict):
                continue
            rows.append({
                "kind": "wp35_chery_fcar_function_ref",
                "identifier": f"CHERY-FCAR-{idx:05d}",
                "title": rec.get("remarks") or rec.get("system") or f"FCAR row {idx}",
                "path": src,
                "url": rec.get("source") or data.get("source"),
                "chars": len(json_compact(rec)),
                "keywords": {"model": rec.get("model"), "system": rec.get("system"), "page_line": rec.get("page_line")},
                "content": json_compact(rec),
                "brand": "chery",
                "scope": "wp35_chery_fcar_function_refs",
                "extra": _extra(rec, hex_available=False),
                "license": rec.get("license") or data.get("license") or "FCAR public PDF",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_chery",
            })
        _add_rows(batch, "manuals", src, rows, default_license="FCAR public PDF", tier="wp35_chery")
        _register(
            batch, data_root, src, "wp35_chery_fcar_function_refs",
            "WP35 Chery FCAR v11.71 function references (1,772 heuristic menu rows; no hex IDs)",
            "© FCAR public diagnostic function-list PDF", len(rows),
            tier="wp35_chery",
            notes="Function-name/coverage only; heuristic row count documented in WP35 report.",
        )
        stats["chery_fcar_refs"] = len(rows)

    p = base / "chery_eq1_bms_tpms_uds.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        recs = data.get("records") or {}
        bms = recs.get("bms_can") or {}
        frame_rows = []
        for frame_id in range(0x541, 0x557 + 1):
            ident = f"{frame_id:03X}"
            frame_rows.append({
                "kind": "wp35_chery_eq1_voltage_frame",
                "identifier": ident,
                "name": f"Chery eQ1 BMS voltage frame 0x{frame_id:03X}",
                "bus": "CAN",
                "dlc": "8",
                "period_ms": None,
                "content": "4 x uint16 big-endian millivolts per frame; example 10 C1 10 B3 10 B6 10 B3",
                "fields_json": {
                    "frame_format": (bms.get("voltage_frames") or {}).get("frame_format"),
                    "example_hex": (bms.get("voltage_frames") or {}).get("example_hex"),
                    "example_decoded_mV": (bms.get("voltage_frames") or {}).get("example_decoded_mV"),
                },
                "brand": "chery",
                "vehicle": "Chery eQ1",
                "scope": "wp35_chery_eq1_bms",
                "extra": _extra(bms, range="0x541-0x557"),
                "license": data.get("license") or "unlicensed-public-github",
                "confidence": _canon_conf(data.get("confidence")),
                "tier": "wp35_chery",
            })
        tpms = recs.get("tpms_uds") or {}
        routine_rows = []
        for idx, step in enumerate(tpms.get("sequence") or [], 1):
            if not isinstance(step, dict):
                continue
            routine_rows.append({
                "kind": "wp35_chery_eq1_tpms_sequence",
                "identifier": f"CHERY-EQ1-TPMS-{idx:02d}-{_slug(step.get('step'))}",
                "name": step.get("step") or f"TPMS step {idx}",
                "description": step.get("note"),
                "ecu": "Chery eQ1 TPMS",
                "routine_id": step.get("request_hex") or "",
                "options": {"tx": tpms.get("tx"), "rx": tpms.get("rx"),
                            "request_hex": step.get("request_hex"),
                            "response_hex": step.get("response_hex"),
                            "security_note": tpms.get("security_note")},
                "procedure": str(step.get("request_hex") or ""),
                "brand": "chery",
                "scope": "wp35_chery_eq1_tpms",
                "extra": _extra(step),
                "license": step.get("license") or data.get("license") or "unlicensed-public-github",
                "confidence": _canon_conf(step.get("confidence")),
                "tier": "wp35_chery",
            })
        _add_rows(batch, "can_messages", src, frame_rows, default_license="unlicensed-public-github", tier="wp35_chery")
        _add_rows(batch, "routines", src, routine_rows, default_license="unlicensed-public-github", tier="wp35_chery")
        _register(
            batch, data_root, src, "wp35_chery_eq1_bms_tpms",
            "WP35 Chery eQ1 BMS voltage frames (23 IDs) + TPMS UDS sequence",
            "unlicensed-public-github", len(frame_rows) + len(routine_rows),
            tier="wp35_chery",
        )
        stats["chery_eq1_frames"] = len(frame_rows)

    # ---- Denza Lab Z9GT (scoped Denza, not BYD mass DTCs) -------------
    p = base / "denza_lab_z9gt_ecu_catalog.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        topo_rows = []
        for rec in data.get("records") or []:
            if not isinstance(rec, dict):
                continue
            tx = _hex_int(rec.get("request"))
            rx = _hex_int(rec.get("reply"))
            if tx is None or rx is None:
                continue
            topo_rows.append({
                "brand": "denza",
                "ecu_name": f"Denza Z9GT {int(rec.get('index') or 0):02d} {rec.get('abbreviation') or rec.get('name_ru')}",
                "protocol": "UDS/OBD 11-bit (Denza Z9GT catalog)",
                "tx_id": tx,
                "rx_id": rx,
                "addressing": "11bit",
                "bus": "CAN",
                "scope": "wp35_denza_z9gt_ecu_catalog",
                "extra": _extra(rec, scope_note=data.get("scope"), supplier=rec.get("supplier"),
                                snapshot_f194=rec.get("snapshot_f194")),
                "license": rec.get("license") or data.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_denza",
            })
        did_rows = []
        for idx, did in enumerate(data.get("identification_dids") or [], 1):
            did_s = str(did).replace("0x", "").replace("0X", "").upper()
            did_rows.append({
                "kind": "wp35_denza_z9gt_id_did",
                "identifier": did_s or f"DENZA-ID-{idx}",
                "name": f"Denza Z9GT identification DID {did_s}",
                "description": "Denza Z9GT PHEV 2024 identification DID (BYD Denza family; not Atto 3/Seal/Dolphin)",
                "brand": "denza",
                "scope": "wp35_denza_z9gt_identification",
                "header": "0x7E0",
                "ecu": "Denza Z9GT ECUs",
                "unit": None, "formula": None, "min_value": None, "max_value": None,
                "aliases": [],
                "extra": {"scope": data.get("scope"), "whitelist_note": data.get("whitelist_note"),
                          "vehicle_verified": False},
                "license": data.get("license") or "MIT",
                "confidence": _canon_conf(data.get("confidence")),
                "tier": "wp35_denza",
            })
        _add_rows(batch, "ecu_topology", src, topo_rows, default_license="MIT", tier="wp35_denza")
        _add_rows(batch, "dids_pids", src, did_rows, default_license="MIT", tier="wp35_denza")
        _register(
            batch, data_root, src, "wp35_denza_z9gt_ecu_catalog",
            "WP35 Denza Z9GT ECU catalog (68 ECUs + 8 identification DIDs; scoped Denza, not BYD Atto 3)",
            "MIT", len(topo_rows) + len(did_rows),
            tier="wp35_denza",
        )
        stats["denza_ecus"] = len(topo_rows)

    p = base / "denza_lab_z9gt_public_dtc_index.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        for idx, rec in enumerate(data.get("records") or [], 1):
            if not isinstance(rec, dict):
                continue
            subsystem = str(rec.get("subsystem") or "unknown")
            outline = str(rec.get("outline_id") or idx)
            rows.append({
                "code": str(rec.get("code") or ""),
                "brand": "denza",
                "scope": f"wp35_denza_z9gt_public_toc:{subsystem}:{outline}",
                "title": rec.get("title_zh"),
                "title_tr": None,
                "description": rec.get("title_ru"),
                "description_tr": rec.get("title_ru"),
                "system": subsystem,
                "category": "public_toc_heading_unqualified",
                "severity": None,
                "aliases": [],
                "related_codes": [],
                "extra": _extra(rec, subsystem=subsystem, outline_id=outline,
                                status=data.get("status"),
                                eligibleForProductDictionary=data.get("eligibleForProductDictionary"),
                                scope_note=data.get("note")),
                "license": rec.get("license") or data.get("license") or "MIT repo; public third-party TOC",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_denza",
            })
        _add_rows(batch, "dtcs", src, rows, default_license="MIT repo; public third-party TOC", tier="wp35_denza")
        _register(
            batch, data_root, src, "wp35_denza_z9gt_public_dtc_toc",
            "WP35 Denza Z9GT public DTC TOC headings (829 unqualified headings; scoped Denza, not OEM definitions)",
            "MIT repo; public third-party TOC headings", len(rows),
            tier="wp35_denza",
            notes="Scoped to brand denza only; report marks eligibleForProductDictionary=false.",
        )
        stats["denza_public_dtc_headings"] = len(rows)

    # ---- exo-elec opendbc Chery/BYD/MG CAN messages -------------------
    p = base / "exo_elec_opendbc_chery_byd_mg_can.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        brand_by_file = {
            "chery_general_pt.dbc": "chery",
            "byd_general_pt.dbc": "byd",
            "byd_han_dmev_2020.dbc": "byd",
            "byd_radar_fd.dbc": "byd",
            "byd_radar_seal6_fd.dbc": "byd",
            "mg.dbc": "mg",
        }
        for fname, info in (data.get("dbc_files") or {}).items():
            if not isinstance(info, dict):
                continue
            brand = brand_by_file.get(fname, "generic")
            for rec in info.get("messages") or []:
                if not isinstance(rec, dict):
                    continue
                msg_id = rec.get("id")
                rows.append({
                    "kind": "wp35_opendbc_can_message",
                    "identifier": f"{fname}:{str(rec.get('name') or msg_id)}",
                    "name": rec.get("name"),
                    "bus": "CAN",
                    "dlc": str(rec.get("dlc") or ""),
                    "period_ms": None,
                    "content": f"id={msg_id}",
                    "fields_json": {"dbc_file": fname, "id": msg_id, "sender": rec.get("sender"),
                                    "signal_count": info.get("signal_count")},
                    "brand": brand,
                    "vehicle": fname,
                    "scope": "wp35_opendbc_can_messages",
                    "extra": _extra(rec, dbc_file=fname, signal_count=info.get("signal_count")),
                    "license": rec.get("license") or data.get("license") or "MIT / dragonpilot restriction note",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_cn_can",
                })
        _add_rows(batch, "can_messages", src, rows, default_license="MIT / per-DBC license note", tier="wp35_cn_can")
        _register(
            batch, data_root, src, "wp35_exo_elec_opendbc_can",
            "WP35 exo-elec opendbc Chery/BYD/MG CAN message coverage (140 messages across 6 DBCs)",
            "MIT base; MG port dragonpilot restriction noted", len(rows),
            tier="wp35_cn_can",
        )
        stats["opendbc_messages"] = len(rows)

    # ---- MG -------------------------------------------------------------
    p = base / "mg_carcoding_ecu_map.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        for rec in data.get("new_pairs") or []:
            if not isinstance(rec, dict):
                continue
            tx = _hex_int(rec.get("tx"))
            rx = _hex_int(rec.get("rx"))
            if tx is None or rx is None:
                continue
            rows.append({
                "brand": "mg",
                "ecu_name": str(rec.get("name") or f"MG ECU {tx:03X}"),
                "protocol": "UDS/KWP 11-bit scan map",
                "tx_id": tx,
                "rx_id": rx,
                "addressing": "11bit",
                "bus": "CAN",
                "scope": "wp35_mg_carcoding_new_pairs",
                "extra": _extra(rec, type=rec.get("type"), priority=rec.get("priority")),
                "license": rec.get("license") or data.get("license") or "CarCoding public reference",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_mg",
            })
        _add_rows(batch, "ecu_topology", src, rows, default_license="CarCoding public reference", tier="wp35_mg")
        _register(
            batch, data_root, src, "wp35_mg_carcoding_ecu_map",
            "WP35 MG CarCoding ECU map (+6 new TX/RX pairs; 27 module definitions)",
            "© 2026 BUBISOFT / CarCoding; local reference only", len(rows),
            tier="wp35_mg",
        )
        stats["mg_carcoding_new_pairs"] = len(rows)

    p = base / "mg_ovms_gwm_auth_and_service.json"
    data = _read_json(data_root / "staged/wp35_hkmc_cn/extracted/mg_ovms_gwm_auth_and_service.json")
    if isinstance(data, dict):
        src = _rel(data_root, p)
        routine_rows = []
        seq = data.get("gwm_auth_sequence") or {}
        for step in seq.get("steps") or []:
            if not isinstance(step, dict):
                continue
            routine_rows.append({
                "kind": "wp35_mg_gwm_auth_step",
                "identifier": f"MG-GWM-AUTH-{int(step.get('step') or len(routine_rows)+1):02d}",
                "name": step.get("desc") or f"MG GWM auth step {step.get('step')}",
                "description": seq.get("positive_result"),
                "ecu": "MG GWM 0x710 -> 0x718",
                "routine_id": str(step.get("payload_hex") or ""),
                "options": {"step": step.get("step"), "payload_hex": step.get("payload_hex"),
                            "tx_modes": seq.get("tx_modes")},
                "procedure": str(step.get("payload_hex") or ""),
                "brand": "mg",
                "scope": "wp35_mg_ovms_gwm_auth",
                "extra": _extra(step, tx_modes=seq.get("tx_modes")),
                "license": step.get("license") or data.get("license") or "MIT",
                "confidence": _canon_conf(step.get("confidence")),
                "tier": "wp35_mg",
            })
        manual_rows = [{
            "kind": "wp35_mg_ovms_service_ref",
            "identifier": "MG-OVMS-GWM-AUTH-AND-SERVICE",
            "title": "MG OVMS GWM auth/service notes (seed-key + module IDs + F194 sweep)",
            "path": src,
            "url": None,
            "chars": len(json_compact(data)),
            "keywords": {"supported_models": data.get("supported_models")},
            "content": json_compact({k: v for k, v in data.items() if k != "gwm_auth_sequence"}),
            "brand": "mg",
            "scope": "wp35_mg_ovms_service",
            "extra": {"vehicle_verified": False, "gwm_auth_sequence_steps": len(routine_rows)},
            "license": data.get("license") or "MIT",
            "confidence": _canon_conf(data.get("confidence")),
            "tier": "wp35_mg",
        }]
        _add_rows(batch, "routines", src, routine_rows, default_license="MIT", tier="wp35_mg")
        _add_rows(batch, "manuals", src, manual_rows, default_license="MIT", tier="wp35_mg")
        _register(
            batch, data_root, src, "wp35_mg_ovms_gwm_auth_service",
            "WP35 MG OVMS GWM auth flow (7 steps) + service/module references",
            "MIT", len(routine_rows) + len(manual_rows),
            tier="wp35_mg",
        )
        stats["mg_gwm_auth_steps"] = len(routine_rows)

    # ---- BYD ------------------------------------------------------------
    p = base / "byd_carcoding_ecu_map.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = []
        for rec in data.get("new_pairs") or []:
            if not isinstance(rec, dict):
                continue
            tx = _hex_int(rec.get("tx"))
            rx = _hex_int(rec.get("rx"))
            if tx is None or rx is None:
                continue
            rows.append({
                "brand": "byd",
                "ecu_name": str(rec.get("name") or f"BYD ECU {tx:03X}"),
                "protocol": "UDS/KWP 11-bit scan map",
                "tx_id": tx,
                "rx_id": rx,
                "addressing": "11bit",
                "bus": "CAN",
                "scope": "wp35_byd_carcoding_new_pairs",
                "extra": _extra(rec, type=rec.get("type"), priority=rec.get("priority")),
                "license": rec.get("license") or data.get("license") or "CarCoding public reference",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_byd",
            })
        _add_rows(batch, "ecu_topology", src, rows, default_license="CarCoding public reference", tier="wp35_byd")
        _register(
            batch, data_root, src, "wp35_byd_carcoding_ecu_map",
            "WP35 BYD CarCoding ECU map (+65 new TX/RX pairs; 80 module definitions)",
            "© 2026 BUBISOFT / CarCoding; local reference only", len(rows),
            tier="wp35_byd",
        )
        stats["byd_carcoding_new_pairs"] = len(rows)

    p = base / "byd_local_battery_emulator_uds.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        did_rows = []
        routine_rows = []
        seed_rows = []
        for rec in data.get("records") or []:
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("id") or "")
            if rid == "byd_atto_soc_and_ah_calibration_write":
                for did, label in (("1FFC", "target SOC/Ah calibration write (Atto 3)"),
                                   ("1FFD", "target SOC/Ah calibration write (DM packs alternate)")):
                    did_rows.append({
                        "kind": "wp35_byd_atto_did",
                        "identifier": did,
                        "name": label,
                        "description": rec.get("field_note"),
                        "brand": "byd",
                        "scope": "wp35_byd_atto3_uds",
                        "header": "0x7E7",
                        "ecu": "BYD Atto 3 BMS 0x7E7 -> 0x7EF",
                        "unit": None,
                        "formula": None,
                        "min_value": None,
                        "max_value": None,
                        "aliases": [],
                        "extra": _extra(rec, did=did, precondition=rec.get("precondition"),
                                        example_payload_hex=rec.get("example_payload_hex")),
                        "license": rec.get("license") or "GPL-3.0",
                        "confidence": _canon_conf(rec.get("confidence")),
                        "tier": "wp35_byd",
                    })
            elif rid == "byd_atto_isolation_monitor_routine":
                routine_rows.append({
                    "kind": "wp35_byd_atto_routine",
                    "identifier": "BYD-ATTO3-RID-2008",
                    "name": "BYD Atto 3 isolation monitor disable/enable routine",
                    "description": rec.get("precondition"),
                    "ecu": "BYD Atto 3 BMS 0x7E7 -> 0x7EF",
                    "routine_id": str(rec.get("routine_id") or "2008"),
                    "options": {"service": rec.get("service"), "routine_id": rec.get("routine_id"),
                                "subfunctions": rec.get("subfunctions"),
                                "example_payload_hex": rec.get("example_payload_hex"),
                                "precondition": rec.get("precondition"),
                                "source_file": rec.get("source_file")},
                    "procedure": str(rec.get("example_payload_hex") or ""),
                    "brand": "byd",
                    "scope": "wp35_byd_atto3_uds",
                    "extra": _extra(rec, safety_gated=True),
                    "license": rec.get("license") or "GPL-3.0",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_byd",
                })
            elif rid == "byd_security_access_seed_key":
                seed_rows.append({
                    "kind": "wp35_byd_atto_seedkey_ref",
                    "identifier": "BYD-ATTO3-SEEDKEY-27-01-02",
                    "name": "BYD Atto 3 0x27 seed-key algorithm reference",
                    "provider": "BydAttoBattery_byd_generate_key",
                    "access_level": "SecurityAccess 0x27 01/02",
                    "seed_length": 2,
                    "key_length": 2,
                    "brand": "byd",
                    "scope": "wp35_byd_atto3_uds",
                    "keys": rec.get("keyK_candidates") or [],
                    "aliases": ["byd_generate_key"],
                    "extra": _extra(rec, algorithm=rec.get("algorithm"), note=rec.get("note"),
                                    safety_gated=True),
                    "license": rec.get("license") or "GPL-3.0",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_byd",
                })
            elif rid == "byd_dtc_services":
                for idx, (label, payload) in enumerate([
                    ("DTC read 0x19 02 09", (rec.get("example_payloads_hex") or ["03 19 02 09 00 00 00 00"])[0]),
                    ("DTC clear 0x14 FF FF FF", (rec.get("example_payloads_hex") or ["04 14 FF FF FF 00 00 00"])[-1]),
                ], 1):
                    routine_rows.append({
                        "kind": "wp35_byd_atto_routine",
                        "identifier": f"BYD-ATTO3-DTC-{idx}",
                        "name": label,
                        "description": rec.get("read") or rec.get("clear"),
                        "ecu": "BYD Atto 3 BMS 0x7E7 -> 0x7EF",
                        "routine_id": str(payload),
                        "options": {"read": rec.get("read"), "clear": rec.get("clear"),
                                    "example_payloads_hex": rec.get("example_payloads_hex")},
                        "procedure": str(payload),
                        "brand": "byd",
                        "scope": "wp35_byd_atto3_uds",
                        "extra": _extra(rec, safety_gated=True),
                        "license": rec.get("license") or "GPL-3.0",
                        "confidence": _canon_conf(rec.get("confidence")),
                        "tier": "wp35_byd",
                    })
            elif rid == "byd_cell_balance_time_dids":
                for did_int in range(0x0040, 0x00BD + 1):
                    did = f"{did_int:04X}"
                    did_rows.append({
                        "kind": "wp35_byd_atto_did",
                        "identifier": did,
                        "name": f"BYD Atto 3 cell balance time DID 0x{did}",
                        "description": rec.get("range"),
                        "brand": "byd",
                        "scope": "wp35_byd_atto3_uds",
                        "header": "0x7E7",
                        "ecu": "BYD Atto 3 BMS 0x7E7 -> 0x7EF",
                        "unit": None, "formula": None, "min_value": None, "max_value": None,
                        "aliases": [],
                        "extra": _extra(rec, did=did, polled_examples=rec.get("polled_examples")),
                        "license": rec.get("license") or "GPL-3.0",
                        "confidence": _canon_conf(rec.get("confidence")),
                        "tier": "wp35_byd",
                    })
        _add_rows(batch, "dids_pids", src, did_rows, default_license="GPL-3.0", tier="wp35_byd")
        _add_rows(batch, "routines", src, routine_rows, default_license="GPL-3.0", tier="wp35_byd")
        _add_rows(batch, "seedkey_refs", src, seed_rows, default_license="GPL-3.0", tier="wp35_byd")
        _register(
            batch, data_root, src, "wp35_byd_atto3_uds",
            "WP35 BYD Atto 3 Battery-Emulator UDS: routine 2008, 1FFC/1FFD writes, 0x27 seed-key ref, cell-balance DID range",
            "GPL-3.0", len(did_rows) + len(routine_rows) + len(seed_rows),
            tier="wp35_byd",
            notes="Security/safety-gated metadata only; real-mode read-only gates untouched.",
        )
        stats["byd_atto_dids"] = len(did_rows)
        stats["byd_atto_routines"] = len(routine_rows)
        stats["byd_atto_seedkey_refs"] = len(seed_rows)

    p = base / "mg_byd_carcoding_supported_and_settings.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows = [{
            "kind": "wp35_mg_byd_coding_support_ref",
            "identifier": "MG-BYD-CARCODING-SUPPORT-NOTES",
            "title": "MG/BYD/Omoda CarCoding support notes (no coding bytes published)",
            "path": src,
            "url": None,
            "chars": len(json_compact(data)),
            "keywords": {"mg_models_with_coding": (data.get("mg") or {}).get("models_with_coding"),
                         "byd_models_with_coding": (data.get("byd") or {}).get("models_with_coding")},
            "content": json_compact(data),
            "brand": "mg",
            "scope": "wp35_mg_byd_coding_support",
            "extra": {"vehicle_verified": False},
            "license": data.get("license") or "CarCoding public reference",
            "confidence": _canon_conf(data.get("confidence")),
            "tier": "wp35_mg",
        }]
        _add_rows(batch, "manuals", src, rows, default_license="CarCoding public reference", tier="wp35_mg")
        _register(
            batch, data_root, src, "wp35_mg_byd_carcoding_support",
            "WP35 MG/BYD/Omoda CarCoding support notes (negative/no-byte evidence)",
            "© 2026 BUBISOFT / CarCoding; local reference only", len(rows),
            tier="wp35_mg",
        )
        stats["mg_byd_support_refs"] = len(rows)

    return stats


# ---------------------------------------------------------------------------
# 3. WP35 Japan / Volvo / LCV
# ---------------------------------------------------------------------------
def _ingest_japan_volvo_lcv(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged/wp35_jp_lcv/extracted"
    stats: dict[str, int] = {}

    # ---- Suzuki ---------------------------------------------------------
    p = base / "suzuki_findings.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        sp = data.get("local_suzuki_passthru") or {}
        active_rows = []
        for rec in sp.get("active_tests") or []:
            if not isinstance(rec, dict):
                continue
            tid = str(rec.get("test_id") or f"SUZ-ACT-{len(active_rows)+1:04d}")
            active_rows.append({
                "kind": "wp35_suzuki_active_test",
                "identifier": tid,
                "name": rec.get("title_en") or rec.get("title_tr") or tid,
                "description": rec.get("title_tr"),
                "ecu": rec.get("bases_csv"),
                "routine_id": str(rec.get("start_hex") or ""),
                "options": {"title_tr": rec.get("title_tr"), "title_en": rec.get("title_en"),
                            "bases_csv": rec.get("bases_csv"), "start_hex": rec.get("start_hex"),
                            "alt_hex": rec.get("alt_hex"), "stop_hex": rec.get("stop_hex"),
                            "categories": rec.get("categories"), "original_source": rec.get("source")},
                "procedure": " / ".join(x for x in [rec.get("start_hex"), rec.get("alt_hex"), rec.get("stop_hex")] if x),
                "brand": "suzuki",
                "scope": "wp35_suzuki_passthru_active_tests",
                "extra": _extra(rec),
                "license": rec.get("license") or "Proprietary personal-evaluation license; local reference only",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_suzuki",
            })
        util_rows = []
        for rec in sp.get("utilities") or []:
            if not isinstance(rec, dict):
                continue
            code = str(rec.get("code") or "")
            script = str(rec.get("script") or "")
            ident = f"{code}|{script}" if (code or script) else f"SUZ-UTIL-{len(util_rows)+1:04d}"
            util_rows.append({
                "kind": "wp35_suzuki_utility",
                "identifier": ident,
                "name": rec.get("title_en") or rec.get("title_tr") or code,
                "description": rec.get("title_tr"),
                "ecu": script,
                "routine_id": str(rec.get("primary_hex") or ""),
                "options": {"code": rec.get("code"), "script": script, "title_tr": rec.get("title_tr"),
                            "title_en": rec.get("title_en"), "bases_csv": rec.get("bases_csv"),
                            "primary_hex": rec.get("primary_hex"), "all_hex": rec.get("all_hex"),
                            "categories": rec.get("categories"), "original_source": rec.get("source")},
                "procedure": str(rec.get("primary_hex") or rec.get("all_hex") or ""),
                "brand": "suzuki",
                "scope": "wp35_suzuki_passthru_utilities",
                "extra": _extra(rec),
                "license": rec.get("license") or "Proprietary personal-evaluation license; local reference only",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_suzuki",
            })
        web = data.get("web_findings") or {}
        jb = web.get("bigjimny_jb74") or {}
        jb_rows = []
        for idx, rec in enumerate(jb.get("captured_commands") or [], 1):
            if not isinstance(rec, dict):
                continue
            jb_rows.append({
                "kind": "wp35_suzuki_jb74_command",
                "identifier": f"SUZ-JB74-{idx:02d}-{_slug(rec.get('section'))}-{_slug(rec.get('request'))}",
                "name": rec.get("meaning") or f"JB74 command {idx}",
                "description": rec.get("section"),
                "ecu": rec.get("section"),
                "routine_id": str(rec.get("request") or ""),
                "options": {"section": rec.get("section"), "request": rec.get("request"),
                            "reply": rec.get("reply"), "meaning": rec.get("meaning"),
                            "original_source": rec.get("source")},
                "procedure": f"{rec.get('request')} -> {rec.get('reply')}",
                "brand": "suzuki",
                "scope": "wp35_suzuki_jb74_commands",
                "extra": _extra(rec),
                "license": rec.get("license") or "public-wiki-no-explicit-license",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_suzuki",
            })
        topo_rows = []
        for idx, rec in enumerate(jb.get("module_topology") or [], 1):
            if not isinstance(rec, dict):
                continue
            tx = _hex_int(rec.get("request_id"))
            rx = _hex_int(rec.get("reply_id"))
            if tx is None or rx is None:
                continue
            topo_rows.append({
                "brand": "suzuki",
                "ecu_name": f"Suzuki JB74 {rec.get('module') or idx}",
                "protocol": f"KWP/UDS ({rec.get('style') or 'unknown'})",
                "tx_id": tx,
                "rx_id": rx,
                "addressing": "11bit" if tx <= 0x7FF and rx <= 0x7FF else "29bit",
                "bus": "CAN",
                "scope": "wp35_suzuki_jb74_topology",
                "extra": _extra(rec),
                "license": rec.get("license") or "public-wiki-no-explicit-license",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_suzuki",
            })
        for profile in sp.get("topology_profiles") or []:
            if not isinstance(profile, dict):
                continue
            pname = str(profile.get("profile") or "profile")
            for rec in profile.get("modules") or []:
                if not isinstance(rec, dict):
                    continue
                tx = _hex_int(rec.get("tx"))
                rx = _hex_int(rec.get("rx"))
                if tx is None or rx is None:
                    continue
                topo_rows.append({
                    "brand": "suzuki",
                    "ecu_name": f"Suzuki {pname} {rec.get('name')}",
                    "protocol": f"CAN/K-Line ({profile.get('title') or pname})",
                    "tx_id": tx,
                    "rx_id": rx,
                    "addressing": "11bit" if tx <= 0x7FF and rx <= 0x7FF else "29bit",
                    "bus": rec.get("bus") or "CAN",
                    "scope": "wp35_suzuki_profile_topology",
                    "extra": _extra(rec, profile=pname, profile_title=profile.get("title"),
                                    kline_tx=rec.get("kline_tx"), kline_rx=rec.get("kline_rx")),
                    "license": rec.get("license") or profile.get("license") or "Proprietary local reference",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_suzuki",
                })
        manual_rows = []
        for rec in (web.get("gscan_suzuki_sup_2026_11") or {}).get("items") or []:
            if not isinstance(rec, dict):
                continue
            ident = f"SUZ-GSCAN-{_slug(rec.get('system'))}-{_slug(rec.get('item'))}-{len(manual_rows)+1:03d}"
            manual_rows.append({
                "kind": "wp35_suzuki_gscan_item",
                "identifier": ident,
                "title": rec.get("item") or ident,
                "path": src,
                "url": (web.get("gscan_suzuki_sup_2026_11") or {}).get("source"),
                "chars": len(str(rec.get("raw") or "")),
                "keywords": {"system": rec.get("system"), "categories": rec.get("categories")},
                "content": str(rec.get("raw") or rec.get("item") or ""),
                "brand": "suzuki",
                "scope": "wp35_suzuki_gscan",
                "extra": _extra(rec),
                "license": rec.get("license") or "public-scan-tool-support-pdf",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_suzuki",
            })
        jdm = web.get("jdmfsm_vitara_ly") or {}
        for key, rec in jdm.items():
            if not isinstance(rec, dict):
                continue
            manual_rows.append({
                "kind": "wp35_suzuki_service_page",
                "identifier": f"SUZ-JDMFSM-{key}",
                "title": f"Suzuki Vitara LY JDMFSM {key}",
                "path": src,
                "url": rec.get("url"),
                "chars": len(str(rec.get("text") or "")),
                "keywords": {"categories": rec.get("categories")},
                "content": str(rec.get("text") or ""),
                "brand": "suzuki",
                "scope": "wp35_suzuki_jdmfsm",
                "extra": _extra(rec),
                "license": rec.get("license") or "public service manual mirror",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_suzuki",
            })
        for rec in sp.get("edc_ecu_models") or []:
            if not isinstance(rec, dict):
                continue
            manual_rows.append({
                "kind": "wp35_suzuki_edc_reference",
                "identifier": f"SUZ-EDC-{_slug(rec.get('model'))}",
                "title": f"Suzuki {rec.get('model')} EDC reference",
                "path": src,
                "url": None,
                "chars": len(json_compact(rec)),
                "keywords": {"ecu": rec.get("ecu"), "engine": rec.get("engine")},
                "content": json_compact(rec),
                "brand": "suzuki",
                "scope": "wp35_suzuki_edc_refs",
                "extra": _extra(rec),
                "license": rec.get("license") or "Proprietary local reference",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_suzuki",
            })
        _add_rows(batch, "routines", src, active_rows + util_rows + jb_rows, default_license="Proprietary local reference / public wiki", tier="wp35_suzuki")
        _add_rows(batch, "ecu_topology", src, topo_rows, default_license="Proprietary local reference / public wiki", tier="wp35_suzuki")
        _add_rows(batch, "manuals", src, manual_rows, default_license="Proprietary local reference / public PDF", tier="wp35_suzuki")
        _register(
            batch, data_root, src, "wp35_suzuki_findings",
            "WP35 Suzuki: 631 active tests + 570 utilities + JB74 76 command rows + topology + G-Scan/service refs",
            "Proprietary local catalog / public wiki / public PDFs", len(active_rows) + len(util_rows) + len(jb_rows) + len(topo_rows) + len(manual_rows),
            tier="wp35_suzuki",
        )
        stats["suzuki_active_tests"] = len(active_rows)
        stats["suzuki_utilities"] = len(util_rows)
        stats["suzuki_jb74_commands"] = len(jb_rows)
        stats["suzuki_topology"] = len(topo_rows)

    # ---- Mazda ----------------------------------------------------------
    p = base / "mazda_findings.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        # All 2,932 CSS UDS requests for 20 Mazda models (same local CSS
        # corpus audited in WP35; read locally, no network access).
        css_rows: list[dict] = []
        css_files = sorted(glob.glob(str(data_root / "global/css-vehicle-can-dbc-files/dist/cc-by-sa-4.0/uds/mazda-*/uds-requests.json")))
        for cf in css_files:
            try:
                cdata = json.loads(Path(cf).read_text(encoding="utf-8"))
            except Exception:
                continue
            model = str(cdata.get("vehicle") or Path(cf).parent.name)
            cf_rel = _rel(data_root, cf)
            lic = "CC-BY-SA-4.0"
            for rec in cdata.get("requests") or []:
                if not isinstance(rec, dict):
                    continue
                did = str(rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
                service = str(rec.get("service") or "").replace("0x", "").replace("0X", "").upper()
                ecu = str(rec.get("ecu") or "")
                sigs = rec.get("signals") or []
                sig_names = [s.get("name") for s in sigs if isinstance(s, dict) and s.get("name")]
                css_rows.append({
                    "kind": "wp35_mazda_css_uds_did",
                    "identifier": did or f"MAZDA-{model}-{ecu}-{len(css_rows)+1}",
                    "name": ", ".join(sig_names[:4]) if sig_names else f"Mazda {model} {ecu} DID {did}",
                    "description": f"Mazda CSS UDS read request {service} {did} on {ecu}",
                    "brand": "mazda",
                    "scope": f"wp35_mazda_css_uds:{model}:{ecu}",
                    "header": str(rec.get("tx_id") or ""),
                    "ecu": ecu,
                    "unit": None,
                    "formula": None,
                    "min_value": None,
                    "max_value": None,
                    "aliases": sig_names[:10],
                    "extra": {
                        "model": model, "service": service, "did": did,
                        "response_length": rec.get("response_length"),
                        "signals": sigs, "unverified": rec.get("unverified"),
                        "source_css_file": cf_rel,
                        "original_source": rec.get("source"),
                        "license": lic,
                        "confidence": "third_party_uds_db",
                        "vehicle_verified": False,
                    },
                    "license": lic,
                    "confidence": "imported_unverified",
                    "tier": "wp35_mazda",
                })
        dpf_rows = []
        for rec in ((data.get("local_data_audit") or {}).get("mazda_dpf_logger") or {}).get("pids") or []:
            if not isinstance(rec, dict):
                continue
            cmd = str(rec.get("command") or "").upper()
            did = cmd[2:] if cmd.startswith("22") else cmd
            dpf_rows.append({
                "kind": "wp35_mazda_dpf_logger_pid",
                "identifier": cmd or f"MAZDA-DPF-{len(dpf_rows)+1}",
                "name": rec.get("name") or cmd,
                "description": "Mazda DPF logger PID",
                "brand": "mazda",
                "scope": "wp35_mazda_dpf_logger",
                "header": None,
                "ecu": "Mazda PCM",
                "unit": rec.get("unit"),
                "formula": None,
                "min_value": None,
                "max_value": None,
                "aliases": [did],
                "extra": _extra(rec, command=cmd, length=rec.get("length")),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_mazda",
            })
        manual_rows = []
        web = data.get("web_findings") or {}
        for rec in (web.get("gscan_mazda_sup_2022_02") or {}).get("items") or []:
            if not isinstance(rec, dict):
                continue
            ident = f"MAZDA-GSCAN-{len(manual_rows)+1:03d}-{_slug(rec.get('system'))}-{_slug(rec.get('item'))}"
            manual_rows.append({
                "kind": "wp35_mazda_gscan_item",
                "identifier": ident,
                "title": rec.get("item") or ident,
                "path": src,
                "url": (web.get("gscan_mazda_sup_2022_02") or {}).get("source"),
                "chars": len(str(rec.get("raw") or "")),
                "keywords": {"system": rec.get("system"), "categories": rec.get("categories")},
                "content": str(rec.get("raw") or rec.get("item") or ""),
                "brand": "mazda",
                "scope": "wp35_mazda_gscan",
                "extra": _extra(rec),
                "license": rec.get("license") or "public-scan-tool-support-pdf",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_mazda",
            })
        for key, rec in (web.get("service_manual_pages") or {}).items():
            if not isinstance(rec, dict):
                continue
            manual_rows.append({
                "kind": "wp35_mazda_service_page",
                "identifier": f"MAZDA-MANUAL-{key}",
                "title": f"Mazda service manual page: {key}",
                "path": src,
                "url": rec.get("source"),
                "chars": len(str(rec.get("text") or "")),
                "keywords": {"categories": rec.get("categories")},
                "content": str(rec.get("text") or ""),
                "brand": "mazda",
                "scope": "wp35_mazda_service_manual",
                "extra": _extra(rec),
                "license": rec.get("license") or "public service manual mirror",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_mazda",
            })
        epb = web.get("epb_tsb_2023") or {}
        if isinstance(epb, dict):
            manual_rows.append({
                "kind": "wp35_mazda_tsb_ref",
                "identifier": "MAZDA-TSB-EPB-2023-CX50",
                "title": "Mazda TSB EPB maintenance mode (2023 CX-50 MC-10233563-0001)",
                "path": src,
                "url": epb.get("source"),
                "chars": len(str(epb.get("text") or "")),
                "keywords": {"applicability": epb.get("applicability")},
                "content": str(epb.get("text") or "") + "\n" + "\n".join(str(x) for x in epb.get("procedure") or []),
                "brand": "mazda",
                "scope": "wp35_mazda_tsb_refs",
                "extra": _extra(epb),
                "license": epb.get("license") or "public-nhtsa-document",
                "confidence": _canon_conf(epb.get("confidence")),
                "tier": "wp35_mazda",
            })
        for idx, item in enumerate((web.get("mmds_menu_table") or {}).get("relevant_menu_items") or [], 1):
            manual_rows.append({
                "kind": "wp35_mazda_mmds_menu_ref",
                "identifier": f"MAZDA-MMDS-MENU-{idx:02d}",
                "title": str(item),
                "path": src,
                "url": (web.get("mmds_menu_table") or {}).get("source"),
                "chars": len(str(item)),
                "keywords": {"menu": item},
                "content": str(item),
                "brand": "mazda",
                "scope": "wp35_mazda_mmds_menu",
                "extra": {"menu": item, "vehicle_verified": False},
                "license": (web.get("mmds_menu_table") or {}).get("license") or "public service manual mirror",
                "confidence": _canon_conf((web.get("mmds_menu_table") or {}).get("confidence")),
                "tier": "wp35_mazda",
            })
        routine_rows = []
        for idx, rec in enumerate((web.get("mzr_cd_cheat_sheet") or {}).get("routines") or [], 1):
            if not isinstance(rec, dict):
                continue
            routine_rows.append({
                "kind": "wp35_mazda_manual_procedure",
                "identifier": f"MAZDA-MZR-{idx:02d}-{_slug(rec.get('name'))}",
                "name": rec.get("name"),
                "description": rec.get("procedure"),
                "ecu": "Mazda MZR-CD PCM",
                "routine_id": "",
                "options": {"procedure": rec.get("procedure"), "raw_hex_available": False,
                            "original_source": rec.get("source")},
                "procedure": str(rec.get("procedure") or ""),
                "brand": "mazda",
                "scope": "wp35_mazda_manual_procedures",
                "extra": _extra(rec),
                "license": rec.get("license") or "public-web-no-explicit-license",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_mazda",
            })
        _add_rows(batch, "dids_pids", src, css_rows + dpf_rows, default_license="CC-BY-SA-4.0 / MIT", tier="wp35_mazda")
        _add_rows(batch, "manuals", src, manual_rows, default_license="public manual/PDF", tier="wp35_mazda")
        _add_rows(batch, "routines", src, routine_rows, default_license="public procedure reference", tier="wp35_mazda")
        _register(
            batch, data_root, src, "wp35_mazda_findings",
            "WP35 Mazda: 2,932 CSS UDS read DIDs + 14 DPF logger PIDs + G-Scan/TSB/manual refs",
            "CC-BY-SA-4.0 / MIT / public manual pages", len(css_rows) + len(dpf_rows) + len(manual_rows) + len(routine_rows),
            tier="wp35_mazda",
        )
        stats["mazda_css_uds_dids"] = len(css_rows)
        stats["mazda_dpf_pids"] = len(dpf_rows)
        stats["mazda_manuals"] = len(manual_rows)
        stats["mazda_procedures"] = len(routine_rows)

    # ---- Subaru ---------------------------------------------------------
    p_defs = base / "subaru_freessm_ssm2_defs.json"
    defs = _read_json(p_defs)
    if isinstance(defs, dict):
        src = _rel(data_root, p_defs)
        act_rows = []
        for idx, rec in enumerate(defs.get("actuator_tests") or [], 1):
            if not isinstance(rec, dict):
                continue
            act_rows.append({
                "kind": "wp35_subaru_ssm2_actuator",
                "identifier": f"SSM2-ACT-{idx:02d}-{_slug(rec.get('name'))}",
                "name": rec.get("name") or f"SSM2 actuator {idx}",
                "description": rec.get("raw"),
                "ecu": "Subaru SSM2",
                "routine_id": str(rec.get("addr") or ""),
                "options": {"block": rec.get("block"), "item": rec.get("item"),
                            "addr": rec.get("addr"), "bit": rec.get("bit"),
                            "categories": rec.get("categories")},
                "procedure": str(rec.get("raw") or ""),
                "brand": "subaru",
                "scope": "wp35_subaru_freessm_ssm2",
                "extra": _extra(rec),
                "license": rec.get("license") or "GPL-3.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_subaru",
            })
        adj_rows = []
        for idx, rec in enumerate(defs.get("adjustments") or [], 1):
            if not isinstance(rec, dict):
                continue
            adj_rows.append({
                "kind": "wp35_subaru_ssm2_adjustment",
                "identifier": f"SSM2-ADJ-{idx:02d}-{_slug(rec.get('name'))}",
                "name": rec.get("name") or f"SSM2 adjustment {idx}",
                "description": rec.get("raw"),
                "ecu": "Subaru SSM2",
                "routine_id": str(rec.get("fields", [""])[0] if isinstance(rec.get("fields"), list) and rec.get("fields") else ""),
                "options": {"raw": rec.get("raw"), "fields": rec.get("fields"),
                            "categories": rec.get("categories")},
                "procedure": str(rec.get("raw") or ""),
                "brand": "subaru",
                "scope": "wp35_subaru_freessm_ssm2",
                "extra": _extra(rec),
                "license": rec.get("license") or "GPL-3.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_subaru",
            })
        mb_rows = []
        for rec in defs.get("measuring_blocks") or []:
            if not isinstance(rec, dict):
                continue
            ident = f"{rec.get('block')}:{rec.get('item')}"
            mb_rows.append({
                "kind": "wp35_subaru_ssm2_mb",
                "identifier": ident,
                "name": rec.get("name"),
                "description": rec.get("raw"),
                "brand": "subaru",
                "scope": "wp35_subaru_freessm_ssm2",
                "header": None,
                "ecu": "Subaru SSM2",
                "unit": rec.get("unit"),
                "formula": rec.get("formula"),
                "min_value": None,
                "max_value": None,
                "aliases": [],
                "extra": _extra(rec),
                "license": rec.get("license") or "GPL-3.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_subaru",
            })
        sw_rows = []
        for rec in defs.get("switches") or []:
            if not isinstance(rec, dict):
                continue
            ident = f"{rec.get('block')}:{rec.get('item')}"
            sw_rows.append({
                "kind": "wp35_subaru_ssm2_switch",
                "identifier": ident,
                "name": rec.get("name"),
                "description": rec.get("raw"),
                "brand": "subaru",
                "scope": "wp35_subaru_freessm_ssm2",
                "header": None,
                "ecu": "Subaru SSM2",
                "unit": None,
                "formula": None,
                "min_value": None,
                "max_value": None,
                "aliases": [],
                "extra": _extra(rec),
                "license": rec.get("license") or "GPL-3.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_subaru",
            })
        _add_rows(batch, "routines", src, act_rows + adj_rows, default_license="GPL-3.0", tier="wp35_subaru")
        _add_rows(batch, "dids_pids", src, mb_rows + sw_rows, default_license="GPL-3.0", tier="wp35_subaru")
        _register(
            batch, data_root, src, "wp35_subaru_freessm_ssm2_defs",
            "WP35 Subaru FreeSSM SSM2 definitions (21 actuators + 21 adjustments + 222 MB + 172 switches)",
            "GPL-3.0", len(act_rows) + len(adj_rows) + len(mb_rows) + len(sw_rows),
            tier="wp35_subaru",
        )
        stats["subaru_actuators"] = len(act_rows)
        stats["subaru_adjustments"] = len(adj_rows)
        stats["subaru_mbs"] = len(mb_rows)
        stats["subaru_switches"] = len(sw_rows)

    p = base / "subaru_findings.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        web = data.get("web_findings") or {}
        routine_rows = []
        manual_rows = []
        steps = ((web.get("oil_dilution_reset_raig0_pdf") or {}).get("steps") or [])
        for rec in steps:
            if not isinstance(rec, dict):
                continue
            step_no = int(rec.get("step") or len(routine_rows) + 1)
            routine_rows.append({
                "kind": "wp35_subaru_ssm2_oil_dilution_frame",
                "identifier": f"SSM2-OIL-RESET-STEP-{step_no:02d}",
                "name": f"SSM2 oil dilution reset step {step_no}: {rec.get('operation')}",
                "description": rec.get("note"),
                "ecu": "Subaru Euro4 diesel ECU (SSM2 K-line)",
                "routine_id": str(rec.get("send") or ""),
                "options": {
                    "step": step_no, "operation": rec.get("operation"),
                    "send": rec.get("send"), "reply_prefix": rec.get("reply_prefix"),
                    "note": rec.get("note"), "source": rec.get("source"),
                    "local_path": rec.get("local_path"),
                },
                "procedure": str(rec.get("send") or ""),
                "brand": "subaru",
                "scope": "wp35_subaru_oil_dilution_ssm2",
                "extra": _extra(rec, address="0x00027D" if "027D" in str(rec.get("send") or "").upper() else None),
                "license": rec.get("license") or "public-web-pdf-no-explicit-license",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_subaru",
            })
        cvt = web.get("nhtsa_cvt_learning_tsb_2019") or {}
        if isinstance(cvt, dict):
            manual_rows.append({
                "kind": "wp35_subaru_cvt_tsb_ref",
                "identifier": "SUBARU-TSB-16-111-18R-CVT",
                "title": cvt.get("title") or "Subaru CVT learning TSB 16-111-18R",
                "path": src,
                "url": cvt.get("source"),
                "chars": len(str(cvt.get("text") or "")),
                "keywords": {"procedure": cvt.get("procedure")},
                "content": str(cvt.get("text") or "") + "\n" + "\n".join(str(x) for x in cvt.get("procedure") or []),
                "brand": "subaru",
                "scope": "wp35_subaru_tsb_refs",
                "extra": _extra(cvt),
                "license": cvt.get("license") or "public-nhtsa-document",
                "confidence": _canon_conf(cvt.get("confidence")),
                "tier": "wp35_subaru",
            })
        ssm = web.get("autopi_ssm_over_can") or {}
        if isinstance(ssm, dict):
            manual_rows.append({
                "kind": "wp35_subaru_ssm_over_can_ref",
                "identifier": "SUBARU-SSM-OVER-CAN-REF",
                "title": "Subaru SSM-over-CAN protocol reference (autopi MIT)",
                "path": src,
                "url": ssm.get("source"),
                "chars": len(json_compact(ssm)),
                "keywords": {"protocol": ssm.get("protocol")},
                "content": json_compact(ssm),
                "brand": "subaru",
                "scope": "wp35_subaru_ssm_can_ref",
                "extra": _extra(ssm),
                "license": ssm.get("license") or "MIT",
                "confidence": _canon_conf(ssm.get("confidence")),
                "tier": "wp35_subaru",
            })
        _add_rows(batch, "routines", src, routine_rows, default_license="public reference / MIT", tier="wp35_subaru")
        _add_rows(batch, "manuals", src, manual_rows, default_license="public TSB / MIT", tier="wp35_subaru")
        _register(
            batch, data_root, src, "wp35_subaru_findings",
            "WP35 Subaru SSM2 0x00027D oil-dilution frames (7 steps) + CVT TSB/SSM-over-CAN refs",
            "public PDF/forum/MIT", len(routine_rows) + len(manual_rows),
            tier="wp35_subaru",
        )
        stats["subaru_oil_frames"] = len(routine_rows)

    # ---- Volvo ----------------------------------------------------------
    p = base / "volvo_findings.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        web = data.get("web_findings") or {}
        local = data.get("local_data_audit") or {}
        routine_rows = []
        did_rows = []
        topo_rows = []
        manual_rows = []
        bms = web.get("qqmlab_bms_reset")
        if isinstance(bms, dict):
            routine_rows.append({
                "kind": "wp35_volvo_bms_reset",
                "identifier": "VOLVO-P3-CEM-BMS-RESET-4026",
                "name": bms.get("name") or "Volvo P3 CEM BMS reset",
                "description": bms.get("notes"),
                "ecu": bms.get("ecu") or "CEM 0x726 -> 0x72E",
                "routine_id": str(bms.get("routine_id") or "0x4026 1E"),
                "options": {
                    "tx_id": bms.get("tx_id"), "rx_id": bms.get("rx_id"), "bus": bms.get("bus"),
                    "request_payload_uds": bms.get("request_payload_uds"),
                    "request_can_8byte": bms.get("request_can_8byte"),
                    "elm327_payload": bms.get("elm327_payload"),
                    "positive_response_can_8byte": bms.get("positive_response_can_8byte"),
                    "response_payload_uds": bms.get("response_payload_uds"),
                    "service": bms.get("service"), "source": bms.get("source"),
                        "local_path": bms.get("local_path"),
                },
                "procedure": str(bms.get("request_payload_uds") or ""),
                "brand": "volvo",
                "scope": "wp35_volvo_p3_bms_reset",
                "extra": _extra(bms),
                "license": bms.get("license") or "public-blog-no-explicit-license",
                "confidence": _canon_conf(bms.get("confidence")),
                "tier": "wp35_volvo",
            })
        for rec in local.get("css_relevant_requests") or []:
            if not isinstance(rec, dict):
                continue
            model = str(rec.get("model") or "")
            ecu = str(rec.get("ecu") or "")
            did = str(rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
            sigs = rec.get("signals") or []
            sig_names = [s.get("name") for s in sigs if isinstance(s, dict) and s.get("name")]
            did_rows.append({
                "kind": "wp35_volvo_css_uds_did",
                "identifier": did or f"VOLVO-{model}-{ecu}",
                "name": ", ".join(sig_names[:4]) if sig_names else f"Volvo {model} {ecu} DID {did}",
                "description": "; ".join(str(s.get("description") or "") for s in sigs if isinstance(s, dict)),
                "brand": "volvo",
                "scope": f"wp35_volvo_css_uds:{model}:{ecu}",
                "header": str(rec.get("tx_id") or ""),
                "ecu": ecu,
                "unit": (sigs[0].get("unit") if sigs and isinstance(sigs[0], dict) else None),
                "formula": None,
                "min_value": None,
                "max_value": None,
                "aliases": sig_names[:10],
                "extra": {
                    "model": model, "ecu": ecu, "service": rec.get("service"), "did": did,
                    "tx_id": rec.get("tx_id"), "rx_id": rec.get("rx_id"),
                    "response_length": rec.get("response_length"), "signals": sigs,
                    "source": rec.get("source"), "original_license": rec.get("license"),
                    "original_confidence": rec.get("confidence"), "vehicle_verified": False,
                },
                "license": rec.get("license") or "CC-BY-SA-4.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_volvo",
            })
        vt = local.get("volvo_diag_toolkit") or {}
        for rec in vt.get("relevant_parameters_and_adaptations") or []:
            if not isinstance(rec, dict):
                continue
            key = str(rec.get("key") or "")
            did_rows.append({
                "kind": "wp35_volvo_p1_param",
                "identifier": key or f"VOLVO-P1-{len(did_rows)+1:03d}",
                "name": rec.get("name") or key,
                "description": rec.get("encoding"),
                "brand": "volvo",
                "scope": "wp35_volvo_p1_dpf_toolkit",
                "header": rec.get("group"),
                "ecu": rec.get("ecu"),
                "unit": None,
                "formula": rec.get("encoding"),
                "min_value": None,
                "max_value": None,
                "aliases": [str(rec.get("identifier"))] if rec.get("identifier") else [],
                "extra": _extra(rec, identifier=rec.get("identifier"), status=rec.get("status")),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_volvo",
            })
        dpf_ev = vt.get("p1_dpf_evidence") or {}
        for key in ("dpf_temperature_0x00A7", "dpf_diff_pressure_0x00AE", "regeneration_active_0x00B7"):
            rec = dpf_ev.get(key)
            if not isinstance(rec, dict):
                continue
            ident = str(rec.get("identifier") or key).replace("0x", "").replace("0X", "").upper()
            did_rows.append({
                "kind": "wp35_volvo_p1_dpf_did",
                "identifier": ident,
                "name": rec.get("name") or rec.get("meaning") or ident,
                "description": rec.get("encoding"),
                "brand": "volvo",
                "scope": "wp35_volvo_p1_dpf_toolkit",
                "header": "0x000FFFFE",
                "ecu": "ECM (P1 D2 protocol)",
                "unit": rec.get("unit"),
                "formula": rec.get("encoding"),
                "min_value": None,
                "max_value": None,
                "aliases": [],
                "extra": _extra(rec, sample=rec.get("sample"), decoded_sample_c=rec.get("decoded_sample_c")),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_volvo",
            })
        p3 = local.get("volvo_p3_pids_csv") or {}
        for rec in p3.get("rows") or []:
            if not isinstance(rec, dict):
                continue
            pid = str(rec.get("ModeAndPID") or "")
            did_rows.append({
                "kind": "wp35_volvo_p3_pid",
                "identifier": pid or f"VOLVO-P3-{len(did_rows)+1:03d}",
                "name": rec.get("Name") or rec.get("ShortName") or pid,
                "description": rec.get("Equation"),
                "brand": "volvo",
                "scope": "wp35_volvo_p3_pid_sheet",
                "header": str(rec.get("Header") or ""),
                "ecu": "P3 ECU header",
                "unit": rec.get("Units"),
                "formula": rec.get("Equation"),
                "min_value": rec.get("Min Value"),
                "max_value": rec.get("Max Value"),
                "aliases": [str(rec.get("ShortName"))] if rec.get("ShortName") else [],
                "extra": _extra(rec, platform=rec.get("Поколение вашего VOLVO (платформа). Этот столбец в PID вставлять не нужно")),
                "license": rec.get("license") or "public-google-sheet-no-explicit-license",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_volvo",
            })
        css = local.get("css_uds_volvo") or {}
        for model, mdata in css.items():
            if not isinstance(mdata, dict):
                continue
            for rec in mdata.get("ecus") or []:
                if not isinstance(rec, dict):
                    continue
                tx = _hex_int(rec.get("tx_id"))
                rx = _hex_int(rec.get("rx_id"))
                if tx is None or rx is None:
                    continue
                topo_rows.append({
                    "brand": "volvo",
                    "ecu_name": f"Volvo {model} {rec.get('ecu')}",
                    "protocol": "UDS (CSS)",
                    "tx_id": tx,
                    "rx_id": rx,
                    "addressing": "29bit" if tx > 0x7FF or rx > 0x7FF else "11bit",
                    "bus": "CAN",
                    "scope": "wp35_volvo_css_topology",
                    "extra": _extra(rec, model=model, requests=rec.get("requests")),
                    "license": rec.get("license") or "CC-BY-SA-4.0",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_volvo",
                })
        manual_rows.append({
            "kind": "wp35_volvo_platform_map_ref",
            "identifier": "VOLVO-P1-P3-SPA-MAP",
            "title": "Volvo P1/P3/SPA platform + module map reference",
            "path": src,
            "url": (web.get("volscan_platforms") or {}).get("source"),
            "chars": len(json_compact({
                "platform_summary": (web.get("volscan_platforms") or {}).get("platform_summary"),
                "p3_examples": (web.get("volscan_platforms") or {}).get("p3_examples"),
                "p1_d2": ((local.get("volvo_protocol_doc") or {}).get("p1_d2")),
                "css_models": list(css.keys()),
            })),
            "keywords": {"platforms": ["P1", "P3", "SPA"]},
            "content": json_compact({
                "platform_summary": (web.get("volscan_platforms") or {}).get("platform_summary"),
                "p3_examples": (web.get("volscan_platforms") or {}).get("p3_examples"),
                "p1_d2": ((local.get("volvo_protocol_doc") or {}).get("p1_d2")),
                "css_models": list(css.keys()),
            }),
            "brand": "volvo",
            "scope": "wp35_volvo_platform_map",
            "extra": {"vehicle_verified": False},
            "license": "public blog / MIT / CC-BY-SA-4.0",
            "confidence": "imported_unverified",
            "tier": "wp35_volvo",
        })
        vida = local.get("openvida") or {}
        for rec in vida.get("vida_module_ids") or []:
            if not isinstance(rec, dict):
                continue
            manual_rows.append({
                "kind": "wp35_volvo_vida_module_ref",
                "identifier": f"VOLVO-VIDA-MOD-{rec.get('id')}",
                "title": f"{rec.get('id')} {rec.get('name')}",
                "path": src,
                "url": vida.get("source"),
                "chars": len(str(rec.get("name") or "")),
                "keywords": {"module_id": rec.get("id")},
                "content": str(rec.get("name") or ""),
                "brand": "volvo",
                "scope": "wp35_volvo_vida_refs",
                "extra": _extra(rec),
                "license": rec.get("license") or "unlicensed-public-github",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_volvo",
            })
        for rec in vida.get("vida_script_ids") or []:
            if not isinstance(rec, dict):
                continue
            manual_rows.append({
                "kind": "wp35_volvo_vida_script_ref",
                "identifier": f"VOLVO-VIDA-SCRIPT-{rec.get('script_id')}",
                "title": str(rec.get("description") or rec.get("script_id")),
                "path": src,
                "url": vida.get("source"),
                "chars": len(str(rec.get("description") or "")),
                "keywords": {"script_id": rec.get("script_id")},
                "content": str(rec.get("description") or ""),
                "brand": "volvo",
                "scope": "wp35_volvo_vida_refs",
                "extra": _extra(rec),
                "license": rec.get("license") or "unlicensed-public-github",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_volvo",
            })
        for key, rec in (web.get("sri_manual_reset_pages") or {}).items():
            if not isinstance(rec, dict):
                continue
            manual_rows.append({
                "kind": "wp35_volvo_service_ref",
                "identifier": f"VOLVO-SRI-{key}",
                "title": f"Volvo SRI manual reset page {key}",
                "path": src,
                "url": rec.get("source"),
                "chars": len(str(rec.get("text") or "")),
                "keywords": {"sri": key},
                "content": str(rec.get("text") or ""),
                "brand": "volvo",
                "scope": "wp35_volvo_service_refs",
                "extra": _extra(rec),
                "license": rec.get("license") or "public manual mirror",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_volvo",
            })
        if isinstance(web.get("nhtsa_epb_tsb_2013"), dict):
            rec = web["nhtsa_epb_tsb_2013"]
            manual_rows.append({
                "kind": "wp35_volvo_service_ref",
                "identifier": "VOLVO-TSB-TJ27500-EPB",
                "title": rec.get("title") or "Volvo TJ 27500 EPB TSB",
                "path": src,
                "url": rec.get("source"),
                "chars": len(str(rec.get("text_excerpt") or "")),
                "keywords": {"procedure": rec.get("procedure")},
                "content": str(rec.get("text_excerpt") or ""),
                "brand": "volvo",
                "scope": "wp35_volvo_service_refs",
                "extra": _extra(rec),
                "license": rec.get("license") or "public-nhtsa-document",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_volvo",
            })
        _add_rows(batch, "routines", src, routine_rows, default_license="public capture / MIT", tier="wp35_volvo")
        _add_rows(batch, "dids_pids", src, did_rows, default_license="CC-BY-SA-4.0 / MIT / public", tier="wp35_volvo")
        _add_rows(batch, "ecu_topology", src, topo_rows, default_license="CC-BY-SA-4.0", tier="wp35_volvo")
        _add_rows(batch, "manuals", src, manual_rows, default_license="mixed per-row", tier="wp35_volvo")
        _register(
            batch, data_root, src, "wp35_volvo_findings",
            "WP35 Volvo: CEM BMS reset 31 01 40 26, PBM DID 2B24, P1/P3/SPA map/topology/PIDs",
            "CC-BY-SA-4.0 / MIT / public blog", len(routine_rows) + len(did_rows) + len(topo_rows) + len(manual_rows),
            tier="wp35_volvo",
        )
        stats["volvo_bms_reset"] = len(routine_rows)
        stats["volvo_dids"] = len(did_rows)
        stats["volvo_topology"] = len(topo_rows)
        stats["volvo_manuals"] = len(manual_rows)

    # ---- Iveco Daily ----------------------------------------------------
    p = base / "iveco_findings.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        web = data.get("web_findings") or {}
        wican = web.get("wican_issue_1131_daily_2019plus") or {}
        topo_rows = []
        for rec in wican.get("topology") or []:
            if not isinstance(rec, dict):
                continue
            tx = _hex_int(rec.get("physical_request"))
            rx = _hex_int(rec.get("physical_response"))
            if tx is None or rx is None:
                continue
            topo_rows.append({
                "brand": "iveco",
                "ecu_name": f"Iveco Daily 2019+ {rec.get('ecu')}",
                "protocol": rec.get("protocol") or "ISO 15765-4 29-bit CAN 500 kbit/s",
                "tx_id": tx,
                "rx_id": rx,
                "addressing": "29bit",
                "bus": "CAN 29-bit",
                "scope": "wp35_iveco_daily2019_topology",
                "extra": _extra(rec, functional_request=rec.get("functional_request"),
                                tester_address=rec.get("tester_address"),
                                ecu_address=rec.get("address")),
                "license": rec.get("license") or "GPL-3.0 (repo); issue contribution",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_iveco",
            })
        did_rows = []
        for rec in wican.get("signals") or []:
            if not isinstance(rec, dict):
                continue
            did = str(rec.get("did") or "").replace("0x", "").replace("0X", "").upper()
            did_rows.append({
                "kind": "wp35_iveco_daily2019_did",
                "identifier": did or f"IVECO-DID-{len(did_rows)+1}",
                "name": rec.get("meaning") or rec.get("name") or did,
                "description": rec.get("expression"),
                "brand": "iveco",
                "scope": "wp35_iveco_daily2019",
                "header": rec.get("request_id") or "",
                "ecu": rec.get("ecu"),
                "unit": rec.get("unit"),
                "formula": rec.get("expression"),
                "min_value": None,
                "max_value": None,
                "aliases": [rec.get("name")] if rec.get("name") else [],
                "extra": _extra(rec, ecu_address=rec.get("ecu_address"),
                                response_id=rec.get("response_id"),
                                profile_status=rec.get("profile_status")),
                "license": rec.get("license") or "GPL-3.0 (repo); issue contribution",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_iveco",
            })
        can_rows = []
        j1939 = (data.get("local_data_audit") or {}).get("j1939_capture_2015_daily") or {}
        for rec in j1939.get("observed_ids") or []:
            if not isinstance(rec, dict):
                continue
            canid = str(rec.get("can_id_hex") or rec.get("can_id") or "").replace("0x", "").replace("0X", "").upper()
            can_rows.append({
                "kind": "wp35_iveco_j1939_id",
                "identifier": canid or f"IVECO-J1939-{len(can_rows)+1}",
                "name": rec.get("dbc_name") or f"J1939 PGN {rec.get('pgn')} SA {rec.get('sa')}",
                "bus": "J1939 29-bit 500kbps",
                "dlc": "8",
                "period_ms": None,
                "content": f"frames={rec.get('frames')} pgn={rec.get('pgn')} sa={rec.get('sa')}",
                "fields_json": {"frames": rec.get("frames"), "sa": rec.get("sa"), "pgn": rec.get("pgn"),
                                "dbc_name": rec.get("dbc_name"), "dbc_tx": rec.get("dbc_tx"),
                                "is_29bit": rec.get("is_29bit")},
                "brand": "iveco",
                "vehicle": "Iveco Daily 2015 (J1939 broadcast capture)",
                "scope": "wp35_iveco_daily_j1939_2015",
                "extra": _extra(rec),
                "license": rec.get("license") or "unlicensed-public-github",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_iveco",
            })
        for idx, rec in enumerate(j1939.get("dm1_frames") or [], 1):
            if not isinstance(rec, dict):
                continue
            can_rows.append({
                "kind": "wp35_iveco_j1939_dm1",
                "identifier": f"{rec.get('can_id')}-{idx:02d}",
                "name": f"J1939 DM1 frame SA {rec.get('sa')}",
                "bus": "J1939 29-bit 500kbps",
                "dlc": "8",
                "period_ms": None,
                "content": str(rec.get("data") or ""),
                "fields_json": {"can_id": rec.get("can_id"), "sa": rec.get("sa"), "data": rec.get("data")},
                "brand": "iveco",
                "vehicle": "Iveco Daily 2015 (J1939 broadcast capture)",
                "scope": "wp35_iveco_daily_j1939_2015",
                "extra": _extra(rec),
                "license": rec.get("license") or "unlicensed-public-github",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_iveco",
            })
        manual_rows = []
        fcar = web.get("fcar_daily_v7_51") or {}
        for idx, raw in enumerate(fcar.get("rows") or [], 1):
            manual_rows.append({
                "kind": "wp35_iveco_fcar_function_ref",
                "identifier": f"IVECO-FCAR-{idx:02d}",
                "title": "Iveco Daily FCAR v7.51 function row",
                "path": src,
                "url": fcar.get("source"),
                "chars": len(str(raw)),
                "keywords": {"row": raw},
                "content": str(raw),
                "brand": "iveco",
                "scope": "wp35_iveco_fcar_functions",
                "extra": {"row": raw, "vehicle_verified": False},
                "license": fcar.get("license") or "public-scan-tool-function-list-pdf",
                "confidence": _canon_conf(fcar.get("confidence")),
                "tier": "wp35_iveco",
            })
        routine_rows = []
        for idx, rec in enumerate(web.get("dpf_oil_routine_procedures") or [], 1):
            if not isinstance(rec, dict):
                continue
            routine_rows.append({
                "kind": "wp35_iveco_procedure_ref",
                "identifier": f"IVECO-PROC-{idx:02d}-{_slug(rec.get('name'))}",
                "name": rec.get("name") or f"Iveco procedure {idx}",
                "description": rec.get("type"),
                "ecu": "Iveco Daily",
                "routine_id": "",
                "options": {"type": rec.get("type"), "procedure": rec.get("procedure"),
                            "original_source": rec.get("source"), "hex_available": False},
                "procedure": str(rec.get("procedure") or ""),
                "brand": "iveco",
                "scope": "wp35_iveco_procedures",
                "extra": _extra(rec),
                "license": rec.get("license") or "public owner procedure",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_iveco",
            })
        _add_rows(batch, "ecu_topology", src, topo_rows, default_license="GPL-3.0 / issue contribution", tier="wp35_iveco")
        _add_rows(batch, "dids_pids", src, did_rows, default_license="GPL-3.0 / issue contribution", tier="wp35_iveco")
        _add_rows(batch, "can_messages", src, can_rows, default_license="unlicensed-public-github", tier="wp35_iveco")
        _add_rows(batch, "manuals", src, manual_rows, default_license="public PDF", tier="wp35_iveco")
        _add_rows(batch, "routines", src, routine_rows, default_license="public owner procedure", tier="wp35_iveco")
        _register(
            batch, data_root, src, "wp35_iveco_findings",
            "WP35 Iveco Daily 2019+ 29-bit UDS topology + 40 DIDs + J1939 70 IDs/DM1 + FCAR/procedure refs",
            "GPL-3.0 issue / public manuals", len(topo_rows) + len(did_rows) + len(can_rows) + len(manual_rows) + len(routine_rows),
            tier="wp35_iveco",
        )
        stats["iveco_topology"] = len(topo_rows)
        stats["iveco_dids"] = len(did_rows)
        stats["iveco_j1939_ids"] = len(can_rows)

    # ---- Isuzu ----------------------------------------------------------
    p = base / "isuzu_findings.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        web = data.get("web_findings") or {}
        topo_rows = []
        for rec in (web.get("carcoding_isuzu") or {}).get("module_map") or []:
            if not isinstance(rec, dict):
                continue
            tx = _hex_int(rec.get("tx_id"))
            rx = _hex_int(rec.get("rx_id"))
            if tx is None or rx is None:
                continue
            topo_rows.append({
                "brand": "isuzu",
                "ecu_name": f"Isuzu 2019+ {rec.get('module')}",
                "protocol": "UDS 11-bit scan map",
                "tx_id": tx,
                "rx_id": rx,
                "addressing": "11bit",
                "bus": "CAN",
                "scope": "wp35_isuzu_2019_topology",
                "extra": _extra(rec, type=rec.get("type"), priority=rec.get("priority")),
                "license": rec.get("license") or "third-party-app-map-no-explicit-license",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_isuzu",
            })
        can_rows = []
        cf = (data.get("local_data_audit") or {}).get("isuzu_dmax_can_filter_repo") or {}
        for raw in cf.get("block_ids_30") or []:
            cid = str(raw).replace("0x", "").replace("0X", "").upper()
            can_rows.append({
                "kind": "wp35_isuzu_dmax_can_id",
                "identifier": cid,
                "name": f"D-Max broadcast ID 0x{cid}",
                "bus": "CAN",
                "dlc": "",
                "period_ms": None,
                "content": "",
                "fields_json": {"can_id": raw, "source_repo": cf.get("source")},
                "brand": "isuzu",
                "vehicle": "Isuzu D-Max",
                "scope": "wp35_isuzu_dmax_can_filter",
                "extra": _extra(cf, can_id=raw),
                "license": cf.get("license") or "unlicensed-public-github (no LICENSE file)",
                "confidence": _canon_conf(cf.get("confidence")),
                "tier": "wp35_isuzu",
            })
        manual_rows = []
        for version, key in (("v5.52", "fcar_isuzu_v5_52"), ("v12.40", "fcar_isuzu_v12_40")):
            fcar = web.get(key) or {}
            for idx, rec in enumerate(fcar.get("special_functions") or [], 1):
                if not isinstance(rec, dict):
                    continue
                manual_rows.append({
                    "kind": "wp35_isuzu_fcar_service_ref",
                    "identifier": f"ISUZU-FCAR-{version}-{idx:02d}-{_slug(rec.get('vehicle'))}",
                    "title": f"Isuzu FCAR {version}: {rec.get('vehicle')}",
                    "path": src,
                    "url": rec.get("source") or fcar.get("source"),
                    "chars": len(json_compact(rec)),
                    "keywords": {"vehicle": rec.get("vehicle"), "functions": rec.get("functions")},
                    "content": json_compact(rec),
                    "brand": "isuzu",
                    "scope": "wp35_isuzu_fcar_service_refs",
                    "extra": _extra(rec, version=version, hex_available=False),
                    "license": rec.get("license") or "public-scan-tool-function-list-pdf",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp35_isuzu",
                })
        tsb = web.get("nhtsa_isuzu_dpf_tsb_2022") or {}
        for idx, rec in enumerate(tsb.get("modes") or [], 1):
            if not isinstance(rec, dict):
                continue
            manual_rows.append({
                "kind": "wp35_isuzu_tsb_mode_ref",
                "identifier": f"ISUZU-TSB-MODE-{idx:02d}-{_slug(rec.get('mode'))}",
                "title": rec.get("mode") or f"Isuzu DPF TSB mode {idx}",
                "path": src,
                "url": rec.get("source") or tsb.get("source"),
                "chars": len(str(rec.get("description") or "")),
                "keywords": {"mode": rec.get("mode")},
                "content": str(rec.get("description") or ""),
                "brand": "isuzu",
                "scope": "wp35_isuzu_tsb_modes",
                "extra": _extra(rec),
                "license": rec.get("license") or "public-nhtsa-document",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_isuzu",
            })
        _add_rows(batch, "ecu_topology", src, topo_rows, default_license="third-party-app-map", tier="wp35_isuzu")
        _add_rows(batch, "can_messages", src, can_rows, default_license="unlicensed-public-github", tier="wp35_isuzu")
        _add_rows(batch, "manuals", src, manual_rows, default_license="public PDF/TSB", tier="wp35_isuzu")
        _register(
            batch, data_root, src, "wp35_isuzu_findings",
            "WP35 Isuzu 19-module 2019+ topology + D-Max 30 CAN IDs + FCAR/TSB service refs",
            "third-party map / public PDFs / TSB", len(topo_rows) + len(can_rows) + len(manual_rows),
            tier="wp35_isuzu",
        )
        stats["isuzu_topology"] = len(topo_rows)
        stats["isuzu_can_ids"] = len(can_rows)
        stats["isuzu_manuals"] = len(manual_rows)

    # ---- Mitsubishi / Honda / Toyota -----------------------------------
    p = base / "mitsubishi_honda_toyota_local_check.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        mitsu = data.get("mitsubishi") or {}
        did_rows = []
        for rec in mitsu.get("block_lids") or []:
            lid = str(rec).upper()
            did_rows.append({
                "kind": "wp35_mitsubishi_block_lid",
                "identifier": lid,
                "name": f"Mitsubishi Outlander 4N14 block LID {lid}",
                "description": "MUT-III SE 0x21 ReadDataByLocalIdentifier block",
                "brand": "mitsubishi",
                "scope": "wp35_mitsubishi_outlander_2016_4n14",
                "header": "7E0",
                "ecu": "ECM 7E0 -> 7E8",
                "unit": None,
                "formula": None,
                "min_value": None,
                "max_value": None,
                "aliases": [],
                "extra": {"lid": lid, "vehicle_verified": False},
                "license": (mitsu.get("repo") or {}).get("license") or "MIT",
                "confidence": _canon_conf(mitsu.get("confidence")),
                "tier": "wp35_mitsubishi",
            })
        for rec in mitsu.get("injector_learning_items_78_97") or []:
            if not isinstance(rec, dict):
                continue
            item_no = str(rec.get("itemNumber") or "")
            did_rows.append({
                "kind": "wp35_mitsubishi_injector_learning",
                "identifier": f"ITEM-{item_no}-LID-{rec.get('lid')}",
                "name": rec.get("name") or f"Injector learning item {item_no}",
                "description": f"LID {rec.get('lid')} injector learning item {item_no}",
                "brand": "mitsubishi",
                "scope": "wp35_mitsubishi_outlander_2016_4n14",
                "header": "7E0",
                "ecu": "ECM 7E0 -> 7E8",
                "unit": rec.get("unit"),
                "formula": None,
                "min_value": None,
                "max_value": None,
                "aliases": [str(rec.get("name"))] if rec.get("name") else [],
                "extra": _extra(rec, itemNumber=item_no),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_mitsubishi",
            })
        for idx, rec in enumerate(mitsu.get("dpf_oil_injector_parameters") or [], 1):
            if not isinstance(rec, dict):
                continue
            item_no = str(rec.get("itemNumber") or "")
            did_rows.append({
                "kind": "wp35_mitsubishi_dpf_oil_param",
                "identifier": f"ITEM-{item_no}-LID-{rec.get('lid')}-{idx:03d}",
                "name": rec.get("name") or f"Mitsubishi parameter {item_no}",
                "description": f"LID {rec.get('lid')} byte {rec.get('byte')}",
                "brand": "mitsubishi",
                "scope": "wp35_mitsubishi_outlander_2016_4n14",
                "header": "7E0",
                "ecu": "ECM 7E0 -> 7E8",
                "unit": None,
                "formula": f"factor={rec.get('factor')} offset={rec.get('offset')}",
                "min_value": None,
                "max_value": None,
                "aliases": [],
                "extra": _extra(rec, itemNumber=item_no),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp35_mitsubishi",
            })

        toy = ((data.get("toyota") or {}).get("existing_wp33_extracted") or {})
        routine_rows = []
        for rec in toy.get("targeted_exact_frames") or []:
            if not isinstance(rec, dict):
                continue
            routine_rows.append({
                "kind": "wp35_toyota_static_re_frame",
                "identifier": f"TY-STATIC-{_slug(rec.get('module'))}-{_slug(rec.get('operation'))}",
                "name": f"Toyota {rec.get('module')} {rec.get('operation')}",
                "description": "Static RE frames from gon7187/techstream",
                "ecu": rec.get("module"),
                "routine_id": "",
                "options": {"requests": rec.get("requests"), "original_source": rec.get("source")},
                "procedure": " ; ".join(str(x) for x in rec.get("requests") or []),
                "brand": "toyota",
                "scope": "wp35_toyota_static_re_frames",
                "extra": _extra(rec),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence"), "oem_manual"),
                "tier": "wp35_toyota",
            })
        for rec in toy.get("abs_bleed_commands") or []:
            if not isinstance(rec, dict):
                continue
            routine_rows.append({
                "kind": "wp35_toyota_abs_bleed_command",
                "identifier": f"TY-BLEED-{_slug(rec.get('module'))}-{_slug(rec.get('operation'))}",
                "name": f"Toyota ABS bleed {rec.get('module')} {rec.get('operation')}",
                "description": rec.get("notes"),
                "ecu": rec.get("module"),
                "routine_id": "",
                "options": {"sequence": rec.get("sequence"), "requests": rec.get("requests"),
                            "provenance": rec.get("provenance")},
                "procedure": " | ".join(str(x) for x in rec.get("requests") or []),
                "brand": "toyota",
                "scope": "wp35_toyota_abs_bleed",
                "extra": _extra(rec),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence"), "oem_manual"),
                "tier": "wp35_toyota",
            })
        for rec in toy.get("diesel_dpf_ash_clear_and_pm_regen") or []:
            if not isinstance(rec, dict):
                continue
            routine_rows.append({
                "kind": "wp35_toyota_diesel_dpf_procedure",
                "identifier": f"TY-DPF-{_slug(rec.get('module'))}-{_slug(rec.get('operation'))}",
                "name": f"Toyota diesel DPF {rec.get('operation')}",
                "description": rec.get("notes"),
                "ecu": rec.get("module"),
                "routine_id": "",
                "options": {"requests": rec.get("requests"), "positive_reply": rec.get("positive_reply"),
                            "provenance": rec.get("provenance")},
                "procedure": " | ".join(str(x) for x in rec.get("requests") or []),
                "brand": "toyota",
                "scope": "wp35_toyota_diesel_dpf",
                "extra": _extra(rec),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence"), "oem_manual"),
                "tier": "wp35_toyota",
            })
        for rec in toy.get("hybrid_battery_status_reset") or []:
            if not isinstance(rec, dict):
                continue
            routine_rows.append({
                "kind": "wp35_toyota_hybrid_battery_reset",
                "identifier": f"TY-HV-{_slug(rec.get('module'))}-{_slug(rec.get('operation'))}",
                "name": f"Toyota hybrid battery status reset ({rec.get('operation')})",
                "description": rec.get("notes"),
                "ecu": rec.get("module"),
                "routine_id": "",
                "options": {"requests": rec.get("requests"), "provenance": rec.get("provenance")},
                "procedure": " | ".join(str(x) for x in rec.get("requests") or []),
                "brand": "toyota",
                "scope": "wp35_toyota_hybrid_battery",
                "extra": _extra(rec),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence"), "oem_manual"),
                "tier": "wp35_toyota",
            })
        for rec in toy.get("catalog_plan_direct_diesel_epb_selected") or []:
            if not isinstance(rec, dict):
                continue
            routine_rows.append({
                "kind": "wp35_toyota_std_direct_frame",
                "identifier": f"TY-STD-{_slug(rec.get('name'))}",
                "name": rec.get("name") or "Toyota std direct frame",
                "description": f"DID {rec.get('did')} service {rec.get('service')}",
                "ecu": "Toyota ECU",
                "routine_id": str(rec.get("did") or ""),
                "options": {"did": rec.get("did"), "service": rec.get("service"),
                            "start_frames": rec.get("start_frames"), "stop_frames": rec.get("stop_frames"),
                            "positive_response": rec.get("positive_response")},
                "procedure": " | ".join(str(x) for x in (rec.get("start_frames") or []) + (rec.get("stop_frames") or [])),
                "brand": "toyota",
                "scope": "wp35_toyota_std_direct",
                "extra": _extra(rec),
                "license": rec.get("license") or "MIT",
                "confidence": _canon_conf(rec.get("confidence"), "oem_manual"),
                "tier": "wp35_toyota",
            })
        _add_rows(batch, "dids_pids", src, did_rows, default_license="MIT", tier="wp35_mitsubishi")
        _add_rows(batch, "routines", src, routine_rows, default_license="MIT", tier="wp35_toyota")
        _register(
            batch, data_root, src, "wp35_mitsubishi_honda_toyota",
            "WP35 Mitsubishi 75 blocks/20 injector learning items + Toyota static-RE ABS/EPB/HV/DPF frames",
            "MIT / static-RE project extract", len(did_rows) + len(routine_rows),
            tier="wp35_mtp",
        )
        stats["mitsubishi_blocks"] = sum(1 for r in did_rows if r["kind"] == "wp35_mitsubishi_block_lid")
        stats["mitsubishi_injector_items"] = sum(1 for r in did_rows if r["kind"] == "wp35_mitsubishi_injector_learning")
        stats["toyota_static_routines"] = len(routine_rows)

    return stats


def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    euro = _ingest_euro(batch, root)
    hkmc_cn = _ingest_hkmc_chery_mg_byd(batch, root)
    jp_lcv = _ingest_japan_volvo_lcv(batch, root)
    batch.stats.update({"euro": euro, "hkmc_chery_mg_byd": hkmc_cn, "japan_volvo_lcv": jp_lcv})
    return batch


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    counts = batch.counts()
    by_kind: dict[tuple[str, str], int] = {}
    for table, rows in batch.rows.items():
        for row in rows:
            key = (table, str(row.get("kind") or row.get("scope") or ""))
            by_kind[key] = by_kind.get(key, 0) + 1
    expected = {
        ("routines", "wp35_uncovered_363_command"): 146,
        ("routines", "wp35_vag_j533_routine"): 12,
        ("dids_pids", "wp35_vag_j533_did"): 19,
        ("dids_pids", "wp35_vag_simos85_did"): 19,
        ("routines", "wp35_vag_al551_routine"): 4,
        ("routines", "wp35_vag_simostools_flash"): 4,
        ("dids_pids", "wp35_opel_psa_did"): 522,
        ("routines", "wp35_opel_psa_routine"): 76,
        ("routines", "wp35_fca_shared_routine"): 48,
        ("dids_pids", "wp35_hkmc_canair_pid"): 37,
        ("routines", "wp35_hkmc_canair_iocontrol_2f"): 107,
        ("manuals", "wp35_hkmc_carcoding_setting"): 37,
        ("manuals", "wp35_chery_coding_setting"): 11,
        ("manuals", "wp35_chery_xtool_service_ref"): 1870,
        ("dids_pids", "wp35_mazda_css_uds_did"): 2932,
        ("dids_pids", "wp35_mazda_dpf_logger_pid"): 14,
        ("routines", "wp35_subaru_ssm2_actuator"): 21,
        ("routines", "wp35_subaru_ssm2_adjustment"): 21,
        ("routines", "wp35_subaru_ssm2_oil_dilution_frame"): 7,
        ("routines", "wp35_suzuki_active_test"): 631,
        ("routines", "wp35_suzuki_utility"): 570,
        ("routines", "wp35_suzuki_jb74_command"): 76,
        ("dids_pids", "wp35_iveco_daily2019_did"): 40,
        ("ecu_topology", "wp35_isuzu_2019_topology"): 19,
        ("can_messages", "wp35_isuzu_dmax_can_id"): 30,
        ("dids_pids", "wp35_mitsubishi_block_lid"): 75,
        ("dids_pids", "wp35_mitsubishi_injector_learning"): 20,
    }
    bad = {k: (by_kind.get(k, 0), v) for k, v in expected.items() if by_kind.get(k, 0) != v}
    assert not bad, f"wp35 row count mismatches: {bad}"
    for table, rows in batch.rows.items():
        for row in rows:
            assert row.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            assert row.get("source"), f"{table} missing source"
            assert row.get("license"), f"{table} missing license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence {row.get('confidence')}"
    print(f"wp35_ingest selftest counts: {json_compact(counts)}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP35 ingestor")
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
