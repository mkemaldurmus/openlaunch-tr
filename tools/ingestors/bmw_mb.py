#!/usr/bin/env python3
"""WP18-B ingestor for BMW and Mercedes-Benz local datasets.

Exposes ``ingest(data_root=None) -> NormalizedBatch`` following the shared
``tools/ingestors/common.py`` contract.  Standard library only; reads
``bmw.sqlite`` strictly read-only via URI and never modifies upstream data bytes.

Covered sources
---------------
BMW:
  * data/bmw/bmw-unified-db/bmw.sqlite (ECUs, v_did, fdl_code, unique DTCs,
    ISO-TS DIDs, chassis, option codes, CAN frames/signals, measurements)
  * data/bmw/bmw-pid-data/*.csv (B48/B58/N55/N63/S55/S63)
  * data/bmw/gtsulaia-bimmercode/data/data.json (EN/RU/KA DTCs)
  * data/bmw/wp18_deep_hunt/nbtevo-diag/nbtevo_diag/signals.py (Apache-2.0)

Mercedes-Benz:
  * data/mercedes/wp18_deep_hunt/mercedes-mcp/cbf/*.cbf parsed locally into
    gitignored data/mercedes/cbf_parsed/<stem>.json cache (ECUs, variants,
    services/DIDs/params, DTCs, coding domains/fragments/scales/presentations)
  * mercedes-mcp/packages/knowledge/data/enrichment.json (4,546 EN/DE/RU entries)
  * mbux-port decoded CAN files, w203-canbus decoded CAN files, vs30 DBC
  * w246 dids/torque/sensor-map/fault-codes, mblink did-lab/signal catalog,
    sprinter MercedesPidRegistry.kt, mercedes-w212-coding README (optional)

All rows carry source/license/confidence=imported_unverified/vehicle_verified=0.
No network access is performed.  No upstream file is modified.
"""

from __future__ import annotations

import argparse
import ast
import csv
import hashlib
import json
import re
import sqlite3
import struct
import sys
from pathlib import Path
from typing import Any

try:  # pragma: no cover - import style depends on invocation
    from .common import (
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )
except ImportError:  # pragma: no cover
    from common import (  # type: ignore
        DEFAULT_DATA_ROOT,
        NormalizedBatch,
        json_compact,
        resolve_data_root,
        selftest_cli,
    )

# ---------------------------------------------------------------------------
# Licenses (read from local LICENSE / README files; never empty)
# ---------------------------------------------------------------------------
# data/bmw/bmw-unified-db/LICENSE -> MIT (with provenance caveat in LICENSE)
LIC_BMW_UNIFIED = "MIT"
# data/bmw/bmw-pid-data/README.md -> educational/development, no explicit license
LIC_BMW_PID = "unspecified"
# data/bmw/gtsulaia-bimmercode/README.md -> no license file / no license grant found
LIC_BIMMERCODE = "unspecified"
# data/bmw/wp18_deep_hunt/nbtevo-diag/LICENSE -> Apache License 2.0
LIC_NBTEVO = "Apache-2.0"
# data/mercedes/wp18_deep_hunt/mercedes-mcp/LICENSE -> MIT (cbf + enrichment + cache)
LIC_MERCEDES_MCP = "MIT"
# data/mercedes/mbux-port/ -> no LICENSE file / no license grant in README
LIC_MBUX = "unspecified"
# data/mercedes/w203-canbus/LICENSE -> MIT
LIC_W203 = "MIT"
# data/mercedes/wp18_deep_hunt/vs30-dbc/ -> no LICENSE file, README has no grant
LIC_VS30 = "unspecified"
# data/mercedes/w246/LICENSE -> MIT
LIC_W246 = "MIT"
# data/mercedes/mblink/LICENSE -> GPL-3.0
LIC_MBLINK = "GPL-3.0"
# data/mercedes/sprinter/ttarlov-gauge/LICENSE -> MIT
LIC_SPRINTER_KT = "MIT"
# data/mercedes/wp18_deep_hunt/mercedes-w212-coding/LICENSE -> MIT
LIC_W212 = "MIT"

CONF = "imported_unverified"
CBF_CACHE_SCHEMA = "mercedes_cbf_parsed/v1"


# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------
def _src_key(root: Path, path: Path) -> str:
    try:
        rel = path.relative_to(root).as_posix()
    except ValueError:
        rel = path.resolve().relative_to(root.resolve()).as_posix()
    return "data/" + rel


def _make_source_key(rel: str) -> str:
    rel = rel.replace("\\", "/").lstrip("/")
    return rel if rel.startswith("data/") else "data/" + rel


def _canon_code(value: Any) -> str:
    if value is None:
        return ""
    s = str(value).strip().upper()
    if s.startswith("0X"):
        s = s[2:].strip()
    return s


def _fix_mojibake(s: str) -> str:
    if not s or ("Â" not in s and "Ã" not in s):
        return s
    try:
        return s.encode("latin-1").decode("utf-8")
    except Exception:
        return s


def _json_or_none(value: Any) -> Any:
    if value is None:
        return None
    if isinstance(value, (str, int, float, bool)):
        return value
    return json.loads(json_compact(value))


# ---------------------------------------------------------------------------
# 1. BMW unified SQLite
# ---------------------------------------------------------------------------
_BMW_DTC_EN_SCOPE = "en"
_BMW_DTC_DE_SCOPE = "de"
_BMW_DTC_UNKNOWN_SCOPE = "unknown"


def _ingest_bmw_sqlite(batch: NormalizedBatch, root: Path) -> None:
    db_path = root / "bmw" / "bmw-unified-db" / "bmw.sqlite"
    if not db_path.exists():
        batch.add_quarantine("data/bmw/bmw-unified-db/bmw.sqlite", "bmw.sqlite not present")
        return
    src = "data/bmw/bmw-unified-db/bmw.sqlite"
    try:
        resolved = db_path.resolve()
    except Exception:
        resolved = db_path
    con = sqlite3.connect(f"file:{resolved.as_posix()}?mode=ro", uri=True)
    con.execute("PRAGMA query_only = ON")
    records = 0
    seen_ecus: set[tuple] = set()
    seen_dids: set[tuple] = set()
    seen_fdl: set[tuple] = set()
    seen_opt: set[tuple] = set()
    seen_meas: set[tuple] = set()
    seen_std: set[tuple] = set()
    seen_chassis: set[tuple] = set()
    seen_canmsg: set[tuple] = set()
    seen_cansig: set[tuple] = set()
    seen_dtc: set[tuple] = set()

    try:
        # ---- ECU variants -------------------------------------------------
        cur = con.execute(
            "SELECT sgbd, ecu_name, chassis, revision, comment, package, language, protocol, "
            "is_uds, job_count, table_count, has_coding, has_flash, has_dtc, has_actuator, "
            "file_kind, ecu_family, coding_example_count, has_coding_data, has_routing, "
            "is_stub, has_local_binary FROM ecu_variant"
        )
        for r in cur:
            (sgbd, ecu_name, chassis, revision, comment, package, language, protocol,
             is_uds, job_count, table_count, has_coding, has_flash, has_dtc, has_actuator,
             file_kind, ecu_family, coding_example_count, has_coding_data, has_routing,
             is_stub, has_local_binary) = r
            ident = str(sgbd or "")
            if not ident:
                continue
            key = ("bmw_ecu", ident, "bmw", "bmw_unified_db")
            if key in seen_ecus:
                continue
            seen_ecus.add(key)
            platform = None
            if chassis not in (None, "", "[]"):
                try:
                    cv = json.loads(chassis) if isinstance(chassis, str) and chassis.startswith("[") else chassis
                    if isinstance(cv, list):
                        platform = ",".join(str(x) for x in cv if x) or None
                    else:
                        platform = str(cv)
                except Exception:
                    platform = str(chassis)
            extra = {
                "format": "bmw_unified_db_ecu_variant",
                "sgbd": sgbd,
                "chassis": chassis,
                "revision": revision,
                "comment": comment,
                "package": package,
                "language": language,
                "is_uds": is_uds,
                "job_count": job_count,
                "table_count": table_count,
                "has_coding": has_coding,
                "has_flash": has_flash,
                "has_dtc": has_dtc,
                "has_actuator": has_actuator,
                "file_kind": file_kind,
                "ecu_family": ecu_family,
                "coding_example_count": coding_example_count,
                "has_coding_data": has_coding_data,
                "has_routing": has_routing,
                "is_stub": is_stub,
                "has_local_binary": has_local_binary,
            }
            aliases = [ecu_family] if ecu_family else []
            batch.add_row(
                "ecus",
                {
                    "kind": "bmw_ecu",
                    "identifier": ident,
                    "name": ecu_name or ident,
                    "brand": "bmw",
                    "scope": "bmw_unified_db",
                    "platform": platform,
                    "protocol": protocol,
                    "aliases": aliases,
                    "extra": extra,
                },
                source=src,
                license=LIC_BMW_UNIFIED,
                confidence=CONF,
            )
            records += 1

        # ---- chassis 107 ------------------------------------------------
        for code, variant_count in con.execute("SELECT code, variant_count FROM chassis"):
            ident = str(code or "").strip()
            if not ident:
                continue
            key = ("bmw_chassis", ident, "bmw", "chassis")
            if key in seen_chassis:
                continue
            seen_chassis.add(key)
            batch.add_row(
                "ecus",
                {
                    "kind": "bmw_chassis",
                    "identifier": ident,
                    "name": ident,
                    "brand": "bmw",
                    "scope": "chassis",
                    "platform": ident,
                    "extra": {"format": "bmw_unified_db_chassis", "code": ident,
                              "variant_count": variant_count},
                },
                source=src,
                license=LIC_BMW_UNIFIED,
                confidence=CONF,
            )
            records += 1

        # ---- v_did view 7,683 rows -------------------------------------
        cur = con.execute("SELECT sgbd, job, service, did, did_norm, standard_name FROM v_did")
        did_rows = 0
        for sgbd, job, service, did, did_norm, standard_name in cur:
            ident = str(did_norm or did or "").strip()
            if not ident:
                continue
            scope = str(sgbd or "")
            k = ("bmw_did", ident, "bmw", scope)
            if k in seen_dids:
                suffix = f"@{job or ''}:{service or ''}"
                ident2 = ident + suffix
                n = 2
                while ("bmw_did", ident2, "bmw", scope) in seen_dids:
                    ident2 = f"{ident}{suffix}#{n}"
                    n += 1
                ident = ident2
                k = ("bmw_did", ident, "bmw", scope)
            seen_dids.add(k)
            desc_parts = [str(x) for x in (job, service) if x]
            batch.add_row(
                "dids_pids",
                {
                    "kind": "bmw_did",
                    "identifier": ident,
                    "name": standard_name or str(job or did or ident),
                    "description": " / ".join(desc_parts) or None,
                    "brand": "bmw",
                    "scope": scope,
                    "header": service,
                    "ecu": sgbd,
                    "aliases": [str(did)] if did and str(did) != ident else [],
                    "extra": {
                        "format": "bmw_unified_db_v_did",
                        "sgbd": sgbd,
                        "job": job,
                        "service": service,
                        "did": did,
                        "did_norm": did_norm,
                        "standard_name": standard_name,
                    },
                },
                source=src,
                license=LIC_BMW_UNIFIED,
                confidence=CONF,
            )
            did_rows += 1
            records += 1

        # ---- uds_did_standard 58 ---------------------------------------
        for did, name, range_note, source_note, did_norm in con.execute(
            "SELECT did, name, range_note, source, did_norm FROM uds_did_standard"
        ):
            ident = str(did_norm or did or "").strip()
            if not ident:
                continue
            k = ("bmw_did_standard", ident, "bmw", "iso14229")
            if k in seen_std:
                continue
            seen_std.add(k)
            batch.add_row(
                "dids_pids",
                {
                    "kind": "bmw_did_standard",
                    "identifier": ident,
                    "name": name,
                    "description": range_note,
                    "brand": "bmw",
                    "scope": "iso14229",
                    "header": "0x22",
                    "aliases": [str(did)] if did and str(did) != ident else [],
                    "extra": {
                        "format": "bmw_unified_db_uds_did_standard",
                        "did": did,
                        "source_note": source_note,
                    },
                },
                source=src,
                license=LIC_BMW_UNIFIED,
                confidence=CONF,
            )
            records += 1

        # ---- fdl_code 2,674 rows --------------------------------------
        cur = con.execute(
            'SELECT chassis_family, ecu_or_cafd, ecu, cafd, fsw_label, value_label, value_hex, '
            'meaning, "group", byte_start, byte_end, mask, raw_value, series, comment FROM fdl_code'
        )
        for r in cur:
            (chassis_family, ecu_or_cafd, ecu, cafd, fsw_label, value_label, value_hex,
             meaning, group, byte_start, byte_end, mask, raw_value, series, comment) = r
            ident = f"{ecu_or_cafd or ecu or 'fdl'}:{fsw_label or ''}".rstrip(":")
            scope = str(chassis_family or series or "unknown")
            platform = str(series or chassis_family or "")
            k = ("bmw_fdl_code", ident, platform, scope)
            if k in seen_fdl:
                suffix = f":{value_label or value_hex or ''}:{byte_start or ''}-{byte_end or ''}:{mask or ''}"
                ident2 = ident + suffix
                n = 2
                while ("bmw_fdl_code", ident2, platform, scope) in seen_fdl:
                    ident2 = f"{ident}{suffix}#{n}"
                    n += 1
                ident = ident2
                k = ("bmw_fdl_code", ident, platform, scope)
            seen_fdl.add(k)
            try:
                byte_index = int(byte_start) if byte_start is not None and str(byte_start).strip().lstrip("-").isdigit() else None
            except Exception:
                byte_index = None
            values_json = {
                "format": "bmw_unified_db_fdl_code",
                "chassis_family": chassis_family,
                "ecu_or_cafd": ecu_or_cafd,
                "ecu": ecu,
                "cafd": cafd,
                "fsw_label": fsw_label,
                "value_label": value_label,
                "value_hex": value_hex,
                "meaning": meaning,
                "group": group,
                "byte_start": byte_start,
                "byte_end": byte_end,
                "mask": mask,
                "raw_value": raw_value,
                "series": series,
                "comment": comment,
            }
            batch.add_row(
                "proxi_coding",
                {
                    "kind": "bmw_fdl_code",
                    "identifier": ident,
                    "brand": "bmw",
                    "platform": platform,
                    "scope": scope,
                    "byte_index": byte_index,
                    "bit_mask": mask,
                    "feature": meaning or value_label or fsw_label,
                    "values_json": values_json,
                    "notes": comment or meaning,
                    "aliases": [str(x) for x in (fsw_label, value_label) if x],
                    "extra": {
                        "format": "bmw_unified_db_fdl_code",
                        "chassis_family": chassis_family,
                        "series": series,
                        "ecu_or_cafd": ecu_or_cafd,
                        "fsw_label": fsw_label,
                        "value_label": value_label,
                        "group": group,
                    },
                },
                source=src,
                license=LIC_BMW_UNIFIED,
                confidence=CONF,
            )
            records += 1

        # ---- unique BMW DTC union (english_dtc + dtc) ------------------
        merged: dict[str, dict] = {}

        def _merge_dtc(raw_code, sgbd, text, event_dtc, source_table, lang):
            code = _canon_code(raw_code)
            if not code:
                return
            d = merged.get(code)
            if d is None:
                d = {
                    "en": set(),
                    "de": set(),
                    "sgbs": set(),
                    "ev": set(),
                    "tables": set(),
                }
                merged[code] = d
            if text is not None:
                t = str(text).strip()
                if t:
                    d[lang].add(t)
            if sgbd:
                d["sgbs"].add(str(sgbd))
            if event_dtc not in (None, "", 0, "0"):
                d["ev"].add(str(event_dtc))
            if source_table:
                d["tables"].add(str(source_table))

        for raw_code, sgbd, text, ev, tbl in con.execute(
            "SELECT code, sgbd, location_text_en, event_dtc, source_table FROM english_dtc"
        ):
            _merge_dtc(raw_code, sgbd, text, ev, tbl, "en")
        for raw_code, sgbd, text, ev, tbl in con.execute(
            "SELECT code, sgbd, location_text, event_dtc, source_table FROM dtc"
        ):
            _merge_dtc(raw_code, sgbd, text, ev, tbl, "de")

        dtc_en_codes = 0
        dtc_de_codes = 0
        dtc_unknown = 0
        for code in sorted(merged):
            d = merged[code]
            en_list = sorted(d["en"])
            de_list = sorted(d["de"])
            sgbs = sorted(d["sgbs"])
            if en_list:
                scope = _BMW_DTC_EN_SCOPE
                title = en_list[0]
                description = en_list[0]
                dtc_en_codes += 1
            elif de_list:
                scope = _BMW_DTC_DE_SCOPE
                title = de_list[0]
                description = de_list[0]
                dtc_de_codes += 1
            else:
                scope = _BMW_DTC_UNKNOWN_SCOPE
                title = code
                description = None
                dtc_unknown += 1
            key = (code, "bmw", scope)
            if key in seen_dtc:
                continue
            seen_dtc.add(key)
            extra = {
                "format": "bmw_unified_db_dtc_union",
                "sgbd_count": len(sgbs),
                "sgbd_sample": sgbs[:8],
                "descriptions": {"en": en_list, "de": de_list},
                "event_dtc": sorted(d["ev"])[:20],
                "event_dtc_count": len(d["ev"]),
                "source_tables": sorted(d["tables"]),
            }
            batch.add_row(
                "dtcs",
                {
                    "code": code,
                    "brand": "bmw",
                    "scope": scope,
                    "title": title,
                    "description": description,
                    "aliases": de_list if scope == _BMW_DTC_EN_SCOPE and de_list and de_list[0] != title else [],
                    "extra": extra,
                },
                source=src,
                license=LIC_BMW_UNIFIED,
                confidence=CONF,
            )
            records += 1

        # ---- option_code 15,662 -> proxi_coding -----------------------
        cur = con.execute(
            "SELECT code, code_raw, fa, meaning, keyword, chassis, kind, section, source, source_file "
            "FROM option_code"
        )
        opt_seen: dict[tuple, int] = {}
        for opt_i, r in enumerate(cur):
            code, code_raw, fa, meaning, keyword, chassis, kind, section, src_note, source_file = r
            base = str(code or code_raw or fa or keyword or "").strip()
            if not base:
                base = f"option_row_{opt_i}"
            platform = str(source_file or "option_code")
            scope = "option_code"
            ident = base
            k = ("bmw_option_code", ident, platform, scope)
            if k in seen_opt:
                cnt = opt_seen.get((base, platform), 1) + 1
                opt_seen[(base, platform)] = cnt
                ident2 = f"{base}#{cnt}"
                while ("bmw_option_code", ident2, platform, scope) in seen_opt:
                    cnt += 1
                    ident2 = f"{base}#{cnt}"
                ident = ident2
                k = ("bmw_option_code", ident, platform, scope)
            else:
                opt_seen[(base, platform)] = 1
            seen_opt.add(k)
            values_json = {
                "format": "bmw_unified_db_option_code",
                "code": code,
                "code_raw": code_raw,
                "fa": fa,
                "meaning": meaning,
                "keyword": keyword,
                "chassis": chassis,
                "kind": kind,
                "section": section,
                "source": src_note,
                "source_file": source_file,
            }
            batch.add_row(
                "proxi_coding",
                {
                    "kind": "bmw_option_code",
                    "identifier": ident,
                    "brand": "bmw",
                    "platform": platform,
                    "scope": scope,
                    "feature": keyword or meaning or base,
                    "values_json": values_json,
                    "notes": meaning,
                    "aliases": [str(x) for x in (fa, keyword) if x],
                    "extra": {
                        "format": "bmw_unified_db_option_code",
                        "code": code,
                        "code_raw": code_raw,
                        "fa": fa,
                        "chassis": chassis,
                        "kind": kind,
                        "source_file": source_file,
                    },
                },
                source=src,
                license=LIC_BMW_UNIFIED,
                confidence=CONF,
            )
            records += 1

        # ---- can_message 337 / can_signal 218 --------------------------
        msg_chassis: dict[int, str] = {}
        for r in con.execute(
            "SELECT chassis, id_dec, id_hex, name, length, tx_node, comment, bus, is_checksum_protected "
            "FROM can_message"
        ):
            chassis, id_dec, id_hex, name, length, tx_node, comment, bus, chk = r
            ident = str(id_hex or (f"0x{int(id_dec):X}" if id_dec is not None else "")).strip()
            if not ident:
                continue
            scope = str(chassis or "bmw_unified")
            k = ("bmw_can_message", ident, "bmw", scope)
            if k in seen_canmsg:
                alt = f"{ident}:{name or tx_node or 'dup'}"
                n = 2
                while ("bmw_can_message", alt, "bmw", scope) in seen_canmsg:
                    alt = f"{ident}:{name or tx_node or 'dup'}#{n}"
                    n += 1
                ident = alt
                k = ("bmw_can_message", ident, "bmw", scope)
            if k in seen_canmsg:
                continue
            seen_canmsg.add(k)
            if id_dec is not None:
                try:
                    msg_chassis[int(id_dec)] = scope
                except Exception:
                    pass
            batch.add_row(
                "can_messages",
                {
                    "kind": "bmw_can_message",
                    "identifier": ident,
                    "name": name,
                    "brand": "bmw",
                    "scope": scope,
                    "bus": bus,
                    "dlc": str(length) if length is not None else None,
                    "content": comment,
                    "vehicle": chassis,
                    "fields_json": {
                        "format": "bmw_unified_db_can_message",
                        "id_dec": id_dec,
                        "id_hex": id_hex,
                        "tx_node": tx_node,
                        "is_checksum_protected": chk,
                    },
                    "extra": {"format": "bmw_unified_db_can_message", "chassis": chassis},
                },
                source=src,
                license=LIC_BMW_UNIFIED,
                confidence=CONF,
            )
            records += 1

        for r in con.execute(
            "SELECT message_id_dec, name, start_bit, length, byte_order, is_signed, factor, "
            "offset, min, max, unit, receivers, comment FROM can_signal"
        ):
            (mid, name, start_bit, length, byte_order, is_signed, factor, offset,
             minv, maxv, unit, receivers, comment) = r
            if mid is None or not name:
                continue
            scope = msg_chassis.get(int(mid), "bmw_unified") if isinstance(mid, int) else "bmw_unified"
            ident = f"{mid}:{name}"
            k = ("bmw_can_signal", ident, "bmw", scope)
            if k in seen_cansig:
                continue
            seen_cansig.add(k)
            batch.add_row(
                "can_messages",
                {
                    "kind": "bmw_can_signal",
                    "identifier": ident,
                    "name": name,
                    "brand": "bmw",
                    "scope": scope,
                    "bus": None,
                    "content": comment,
                    "vehicle": "E8x/E9x" if scope == "E8x_E9x" else None,
                    "fields_json": {
                        "format": "bmw_unified_db_can_signal",
                        "message_id_dec": mid,
                        "start_bit": start_bit,
                        "length": length,
                        "byte_order": byte_order,
                        "is_signed": is_signed,
                        "factor": factor,
                        "offset": offset,
                        "min": minv,
                        "max": maxv,
                        "unit": unit,
                        "receivers": receivers,
                    },
                    "extra": {"format": "bmw_unified_db_can_signal"},
                },
                source=src,
                license=LIC_BMW_UNIFIED,
                confidence=CONF,
            )
            records += 1

        # ---- measurement 7,291 -> dids_pids ----------------------------
        cur = con.execute(
            "SELECT sgbd, screen, job, result, label, unit, scale, source_file, type, format "
            "FROM measurement"
        )
        for r in cur:
            sgbd, screen, job, result, label, unit, scale, source_file, mtype, mformat = r
            if not sgbd and not label and not result:
                continue
            base = f"{screen or ''}:{job or ''}:{result or ''}:{label or ''}".strip(":")
            if not base:
                base = str(result or label or "measurement")
            scope = str(sgbd or "unknown")
            ident = base
            k = ("bmw_measurement", ident, "bmw", scope)
            if k in seen_meas:
                n = 2
                while ("bmw_measurement", f"{base}#{n}", "bmw", scope) in seen_meas:
                    n += 1
                ident = f"{base}#{n}"
                k = ("bmw_measurement", ident, "bmw", scope)
            seen_meas.add(k)
            batch.add_row(
                "dids_pids",
                {
                    "kind": "bmw_measurement",
                    "identifier": ident,
                    "name": label or result or ident,
                    "description": result or job,
                    "brand": "bmw",
                    "scope": scope,
                    "ecu": sgbd,
                    "unit": unit,
                    "formula": scale,
                    "extra": {
                        "format": "bmw_unified_db_measurement",
                        "sgbd": sgbd,
                        "screen": screen,
                        "job": job,
                        "result": result,
                        "label": label,
                        "scale": scale,
                        "source_file": source_file,
                        "type": mtype,
                        "measurement_format": mformat,
                    },
                },
                source=src,
                license=LIC_BMW_UNIFIED,
                confidence=CONF,
            )
            records += 1

        batch.stats["bmw_sqlite"] = {
            "ecus": len(seen_ecus),
            "chassis": len(seen_chassis),
            "dids": did_rows,
            "did_standard": len(seen_std),
            "fdl_code": len(seen_fdl),
            "dtc_english_codes": dtc_en_codes,
            "dtc_german_only_codes": dtc_de_codes,
            "dtc_no_text_codes": dtc_unknown,
            "dtc_total_codes": len(merged),
            "option_codes": len(seen_opt),
            "can_messages": len(seen_canmsg),
            "can_signals": len(seen_cansig),
            "measurements": len(seen_meas),
        }
    finally:
        try:
            con.close()
        except Exception:
            pass
    batch.add_source(
        src,
        kind="sqlite_bmw_unified_db",
        title="bmw-unified-db bmw.sqlite (read-only)",
        license=LIC_BMW_UNIFIED,
        confidence=CONF,
        notes="License from data/bmw/bmw-unified-db/LICENSE (MIT; upstream data provenance noted in LICENSE/CREDITS.md). Read via sqlite URI mode=ro.",
        records=records,
    )


# ---------------------------------------------------------------------------
# 2. BMW PID CSV data
# ---------------------------------------------------------------------------
def _ingest_bmw_pids(batch: NormalizedBatch, root: Path) -> None:
    base = root / "bmw" / "bmw-pid-data"
    if not base.is_dir():
        return
    total = 0
    for path in sorted(base.glob("*.csv")):
        src = _src_key(root, path)
        engine = path.stem.replace("_pid_data", "")
        rows = 0
        text = path.read_text(encoding="utf-8", errors="replace")
        reader = csv.DictReader(text.splitlines())
        seen: set[tuple] = set()
        for row in reader:
            pid = str(row.get("PID") or "").strip()
            if not pid:
                continue
            ident = pid
            k = ("bmw_pid", ident, "bmw", engine)
            if k in seen:
                n = 2
                while ("bmw_pid", f"{pid}#{n}", "bmw", engine) in seen:
                    n += 1
                ident = f"{pid}#{n}"
                k = ("bmw_pid", ident, "bmw", engine)
            seen.add(k)
            desc = _fix_mojibake(str(row.get("Description") or "").strip()) or None
            units = _fix_mojibake(str(row.get("Units") or "").strip()) or None
            data_type = _fix_mojibake(str(row.get("Data Type") or "").strip()) or None
            mul = str(row.get("Multiply") or "").strip()
            div = str(row.get("Divide") or "").strip()
            add = str(row.get("Add") or "").strip()
            formula = None
            if mul or div or add:
                formula = f"raw * {mul or '1'} / {div or '1'} + {add or '0'}"
            batch.add_row(
                "dids_pids",
                {
                    "kind": "bmw_pid",
                    "identifier": ident,
                    "name": desc or ident,
                    "description": desc,
                    "brand": "bmw",
                    "scope": engine,
                    "header": "0x22",
                    "unit": units,
                    "formula": formula,
                    "extra": {
                        "format": "bmw_pid_csv",
                        "engine": engine,
                        "pid": pid,
                        "data_type": data_type,
                        "multiply": mul,
                        "divide": div,
                        "add": add,
                        "file": path.name,
                    },
                },
                source=src,
                license=LIC_BMW_PID,
                confidence=CONF,
            )
            rows += 1
            total += 1
        batch.add_source(
            src,
            kind="bmw_pid_csv",
            title=f"BMW {engine.upper()} PID data",
            license=LIC_BMW_PID,
            confidence=CONF,
            notes="README: educational/development purposes; no explicit LICENSE file in bmw-pid-data.",
            records=rows,
        )
    batch.stats["bmw_pid_rows"] = total


# ---------------------------------------------------------------------------
# 3. BimmerCode data.json
# ---------------------------------------------------------------------------
def _ingest_bimmercode(batch: NormalizedBatch, root: Path) -> None:
    path = root / "bmw" / "gtsulaia-bimmercode" / "data" / "data.json"
    if not path.exists():
        return
    src = _src_key(root, path)
    data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
    entries = data.get("codes") if isinstance(data, dict) else None
    if not isinstance(entries, list):
        return
    seen: set[str] = set()
    rows = 0
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        code = _canon_code(entry.get("code"))
        if not code:
            continue
        if code in seen:
            continue
        seen.add(code)
        title = entry.get("title")
        desc = entry.get("description")
        if isinstance(title, dict):
            title_en = title.get("en") or next((v for v in title.values() if v), None)
        else:
            title_en = title
        if isinstance(desc, dict):
            desc_en = desc.get("en") or next((v for v in desc.values() if v), None)
        else:
            desc_en = desc
        extra = {
            "format": "bimmercode_data_json",
            "original_code": entry.get("code"),
            "translations": {"title": title, "description": desc},
            "category": entry.get("category"),
            "severity": entry.get("severity"),
            "solutions": entry.get("solutions"),
            "applicableModels": entry.get("applicableModels"),
            "engineCodes": entry.get("engineCodes"),
            "software": entry.get("software"),
        }
        if entry.get("pCodes"):
            extra["pCodes"] = entry.get("pCodes")
        aliases: list[str] = []
        pcodes = entry.get("pCodes")
        if isinstance(pcodes, list):
            aliases.extend(str(x) for x in pcodes if x)
        batch.add_row(
            "dtcs",
            {
                "code": code,
                "brand": "bmw",
                "scope": "bimmercode",
                "title": title_en,
                "description": desc_en,
                "system": entry.get("category"),
                "severity": entry.get("severity"),
                "aliases": aliases,
                "extra": extra,
            },
            source=src,
            license=LIC_BIMMERCODE,
            confidence=CONF,
        )
        rows += 1
    batch.add_source(
        src,
        kind="bimmercode_json",
        title="BimmerCodes EN/RU/KA fault code data",
        license=LIC_BIMMERCODE,
        confidence=CONF,
        notes="No LICENSE file or explicit license grant found in gtsulaia-bimmercode README.",
        records=rows,
    )
    batch.stats["bimmercode_rows"] = rows


# ---------------------------------------------------------------------------
# 4. nbtevo-diag signals.py (Apache-2.0) - metadata extraction via AST
# ---------------------------------------------------------------------------
def _ingest_nbtevo_signals(batch: NormalizedBatch, root: Path) -> None:
    path = root / "bmw" / "wp18_deep_hunt" / "nbtevo-diag" / "nbtevo_diag" / "signals.py"
    if not path.exists():
        return
    src = _src_key(root, path)
    try:
        tree = ast.parse(path.read_text(encoding="utf-8", errors="replace"))
    except SyntaxError:
        batch.add_quarantine(src, "nbtevo-diag signals.py syntax error")
        return
    rows = 0
    seen: set[tuple] = set()
    for node in ast.walk(tree):
        if not isinstance(node, ast.Call):
            continue
        func = node.func
        if not (isinstance(func, ast.Name) and func.id == "_sig"):
            continue
        try:
            args = node.args
            key = str(ast.literal_eval(args[0]))
            label = str(ast.literal_eval(args[1]))
            ecu = args[2].id if isinstance(args[2], ast.Name) else str(ast.unparse(args[2]))
            service = args[3].id if isinstance(args[3], ast.Name) else str(ast.unparse(args[3]))
            addr = int(ast.literal_eval(args[4]))
            decode_expr = ast.unparse(args[5]) if len(args) > 5 and not (isinstance(args[5], ast.Constant) and args[5].value is None) else None
            unit = str(ast.literal_eval(args[6])) if len(args) > 6 and isinstance(args[6], ast.Constant) else ""
            group = str(ast.literal_eval(args[7])) if len(args) > 7 and isinstance(args[7], ast.Constant) else ""
            confidence = str(ast.literal_eval(args[8])) if len(args) > 8 and isinstance(args[8], ast.Constant) else ""
        except Exception:
            continue
        kwargs = {}
        for kw in node.keywords:
            if kw.arg:
                try:
                    kwargs[kw.arg] = ast.literal_eval(kw.value)
                except Exception:
                    kwargs[kw.arg] = ast.unparse(kw.value)
        ident = f"{service}:{addr:04X}:{key}"
        k = ("bmw_nbtevo_signal", ident, "bmw", "nbtevo_diag")
        if k in seen:
            n = 2
            while ("bmw_nbtevo_signal", f"{ident}#{n}", "bmw", "nbtevo_diag") in seen:
                n += 1
            ident = f"{ident}#{n}"
            k = ("bmw_nbtevo_signal", ident, "bmw", "nbtevo_diag")
        seen.add(k)
        batch.add_row(
            "dids_pids",
            {
                "kind": "bmw_nbtevo_signal",
                "identifier": ident,
                "name": label,
                "description": kwargs.get("note"),
                "brand": "bmw",
                "scope": "nbtevo_diag",
                "header": service,
                "ecu": ecu,
                "unit": unit,
                "formula": decode_expr,
                "min_value": str(kwargs["lo"]) if kwargs.get("lo") is not None else None,
                "max_value": str(kwargs["hi"]) if kwargs.get("hi") is not None else None,
                "aliases": [key],
                "extra": {
                    "format": "nbtevo_diag_signal",
                    "key": key,
                    "service": service,
                    "addr": addr,
                    "addr_hex": f"0x{addr:04X}",
                    "group": group,
                    "signal_confidence": confidence,
                    "verified": False,
                    "decode_expr": decode_expr,
                    **{k2: v2 for k2, v2 in kwargs.items() if k2 not in ("lo", "hi", "note")},
                },
            },
            source=src,
            license=LIC_NBTEVO,
            confidence=CONF,
        )
        rows += 1
    batch.add_source(
        src,
        kind="python_signal_catalog",
        title="nbtevo-diag signals.py (BMW F30/N57 live signal catalog)",
        license=LIC_NBTEVO,
        confidence=CONF,
        notes="Metadata extracted via AST (never executed); klartext AGPL reference not copied.",
        records=rows,
    )
    batch.stats["nbtevo_signal_rows"] = rows


# ===========================================================================
# Mercedes-Benz CBF parser (stdlib port of cbf-core TS + Caesar xrefs)
# ===========================================================================
_CBF_STUB_HEADER_SIZE = 0x410
_CBF_FRAGMENT_LENGTH_TABLE = (0, 1, 4, 8, 0x10, 0x20, 0x40)


class _CbfError(Exception):
    pass


class _Bitflags:
    __slots__ = ("value",)

    def __init__(self, value: int):
        self.value = int(value)

    def next(self) -> bool:
        b = self.value & 1
        self.value >>= 1
        return bool(b)


class _BinReader:
    __slots__ = ("data", "pos", "n")

    def __init__(self, data: bytes, pos: int = 0):
        self.data = data
        self.pos = pos
        self.n = len(data)

    def seek(self, pos: int) -> None:
        self.pos = pos

    def u8(self) -> int:
        v = self.data[self.pos]
        self.pos += 1
        return v

    def i8(self) -> int:
        v = struct.unpack_from("<b", self.data, self.pos)[0]
        self.pos += 1
        return v

    def u16(self) -> int:
        v = struct.unpack_from("<H", self.data, self.pos)[0]
        self.pos += 2
        return v

    def i16(self) -> int:
        v = struct.unpack_from("<h", self.data, self.pos)[0]
        self.pos += 2
        return v

    def u32(self) -> int:
        v = struct.unpack_from("<I", self.data, self.pos)[0]
        self.pos += 4
        return v

    def i32(self) -> int:
        v = struct.unpack_from("<i", self.data, self.pos)[0]
        self.pos += 4
        return v

    def f32(self) -> float:
        v = struct.unpack_from("<f", self.data, self.pos)[0]
        self.pos += 4
        return v

    def read_bytes(self, n: int) -> bytes:
        if n < 0 or self.pos < 0 or self.pos + n > self.n:
            raise _CbfError(f"readBytes out of range: pos={self.pos} n={n} len={self.n}")
        s = self.data[self.pos:self.pos + n]
        self.pos += n
        return s

    def read_string_at(self, offset: int, virtual_base: int = 0) -> str:
        saved = self.pos
        p = offset + virtual_base
        if p < 0 or p >= self.n:
            self.pos = saved
            return ""
        end = self.data.find(b"\x00", p)
        if end < 0:
            end = self.n
        s = self.data[p:end].decode("utf-8", errors="replace")
        self.pos = saved
        return s

    def rb_i32(self, f: _Bitflags, dflt: int = 0) -> int:
        return self.i32() if f.next() else dflt

    def rb_u32(self, f: _Bitflags, dflt: int = 0) -> int:
        return self.u32() if f.next() else dflt

    def rb_i16(self, f: _Bitflags, dflt: int = 0) -> int:
        return self.i16() if f.next() else dflt

    def rb_u16(self, f: _Bitflags, dflt: int = 0) -> int:
        return self.u16() if f.next() else dflt

    def rb_u8(self, f: _Bitflags, dflt: int = 0) -> int:
        return self.u8() if f.next() else dflt

    def rb_i8(self, f: _Bitflags, dflt: int = 0) -> int:
        return self.i8() if f.next() else dflt

    def rb_f32(self, f: _Bitflags, dflt: float = 0.0) -> float:
        return self.f32() if f.next() else dflt

    def rb_string(self, f: _Bitflags, virtual_base: int) -> str | None:
        if not f.next():
            return None
        offset = self.i32()
        return self.read_string_at(offset, virtual_base)

    def rb_dump(self, f: _Bitflags, size: int, virtual_base: int) -> bytes:
        if not f.next():
            return b""
        offset = self.i32()
        saved = self.pos
        if size < 0 or size > 16 * 1024 * 1024:
            size = 0
        self.pos = offset + virtual_base
        out = self.read_bytes(size)
        self.pos = saved
        return out


def _cbf_get_string(strings: list[str], idx: int | None) -> str:
    if idx is None or idx < 0 or idx >= len(strings):
        return ""
    return strings[idx] or ""


def _cbf_parse_stub(raw: bytes) -> tuple[dict, list[str]]:
    warnings: list[str] = []
    if len(raw) < _CBF_STUB_HEADER_SIZE:
        raise _CbfError("File too small for CBF stub header")
    if raw[0x401] != 3:
        warnings.append(f"Unexpected CBF target-release magic at 0x401: {raw[0x401]}")
    blob = raw[:_CBF_STUB_HEADER_SIZE].decode("ascii", errors="replace")
    kv: dict[str, str] = {}
    for raw_line in blob.split("\n"):
        line = raw_line.split("\x00", 1)[0].strip()
        if ":" not in line:
            continue
        k, v = line.split(":", 1)
        kv[k.strip()] = v.strip()
    return {
        "translatorVersion": kv.get("CBF-TRANSLATOR-VERSION", ""),
        "targetRelease": kv.get("TARGET-RELEASE", ""),
        "date": kv.get("DATE", ""),
        "gpdVersion": kv.get("GPD-TRANSLATOR-VERSION", ""),
        "fingerprint": kv.get("FINGERPRINT", ""),
        "cbfName": kv.get("CBF", ""),
        "language": kv.get("LANGUAGE", ""),
    }, warnings


def _cbf_parse_cff_header(r: _BinReader) -> dict:
    r.seek(_CBF_STUB_HEADER_SIZE)
    cff_header_size = r.i32()
    base = r.pos
    f = _Bitflags(r.u16())
    caesar = r.rb_i32(f)
    gpd = r.rb_i32(f)
    ecu_count = r.rb_i32(f)
    ecu_offset = r.rb_i32(f)
    ctf_offset = r.rb_i32(f)
    string_pool_size = r.rb_i32(f)
    r.rb_i32(f)  # dsc offset
    r.rb_i32(f)  # dsc count
    r.rb_i32(f)  # dsc entry size
    cbf_version = r.rb_string(f, base)
    gpd_version = r.rb_string(f, base)
    if caesar < 400:
        raise _CbfError(f"Unhandled Caesar version: {caesar}")
    return {
        "cffHeaderSize": cff_header_size,
        "baseAddress": base,
        "caesarVersion": caesar,
        "gpdVersion": gpd,
        "ecuCount": ecu_count,
        "ecuOffset": ecu_offset,
        "ctfOffset": ctf_offset,
        "stringPoolSize": string_pool_size,
        "cbfVersionString": cbf_version or "",
        "gpdVersionString": gpd_version or "",
    }


def _cbf_parse_ctf_language(r: _BinReader, base: int, cff_header_size: int) -> dict:
    r.seek(base)
    f = _Bitflags(r.u16())
    qualifier = r.rb_string(f, base) or ""
    r.rb_i16(f)
    r.rb_i32(f)
    r.rb_i32(f)
    string_count = r.rb_i32(f) or 0
    string_table_offset = cff_header_size + _CBF_STUB_HEADER_SIZE + 4
    strings: list[str] = []
    for i in range(max(0, min(string_count, 10_000_000))):
        r.seek(string_table_offset + i * 4)
        off = r.i32()
        strings.append(r.read_string_at(off, string_table_offset))
    return {"qualifier": qualifier, "strings": strings}


def _cbf_parse_ctf_header(r: _BinReader, base: int, cff_header_size: int) -> dict:
    r.seek(base)
    f = _Bitflags(r.u16())
    r.rb_i32(f)
    qualifier = r.rb_string(f, base) or ""
    r.rb_i16(f)
    r.rb_i32(f)
    lang_count = r.rb_i32(f) or 0
    lang_table_offset = r.rb_i32(f) or 0
    r.rb_string(f, base)
    table_base = lang_table_offset + base
    langs = []
    for i in range(max(0, min(lang_count, 1000))):
        r.seek(table_base + i * 4)
        entry_addr = r.i32() + table_base
        langs.append(_cbf_parse_ctf_language(r, entry_addr, cff_header_size))
    return {"qualifier": qualifier, "languages": langs}


def _cbf_parse_scale(r: _BinReader, base: int) -> dict:
    r.seek(base)
    f = _Bitflags(r.u16())
    low = r.rb_i32(f)
    high = r.rb_i32(f)
    r.rb_i32(f)
    r.rb_i32(f)
    mul = r.rb_f32(f)
    add = r.rb_f32(f)
    r.rb_i32(f)
    r.rb_i32(f)
    r.rb_i32(f)
    r.rb_i32(f)
    desc_id = r.rb_i32(f, -1)
    return {
        "enum_low_bound": low,
        "enum_up_bound": high,
        "multiply_factor": mul,
        "add_const_offset": add,
        "enum_description_id": desc_id,
    }


def _cbf_parse_presentation(r: _BinReader, base: int) -> dict:
    r.seek(base)
    f = _Bitflags(r.u32())
    ext = _Bitflags(r.u16())
    qualifier = r.rb_string(f, base)
    desc_id = r.rb_i32(f, -1)
    scale_table_offset = r.rb_i32(f, -1)
    scale_count = r.rb_i32(f) or 0
    r.rb_i32(f, -1)
    r.rb_i32(f); r.rb_i32(f); r.rb_i32(f)
    r.rb_i32(f); r.rb_i32(f); r.rb_i32(f); r.rb_i32(f)
    r.rb_i16(f); r.rb_i16(f); r.rb_i16(f)
    unit_id = r.rb_i32(f, -1)
    r.rb_i32(f); r.rb_i32(f)
    enum_max = r.rb_i32(f)
    r.rb_i32(f, -1)
    r.rb_i32(f)
    desc2_id = r.rb_i32(f, -1)
    r.rb_i32(f, -1)
    r.rb_i32(f)
    r.rb_i32(f, -1)
    type_length = r.rb_i32(f, -1)
    internal_data_type = r.rb_i8(f, -1)
    type_1c = r.rb_i8(f, -1)
    r.rb_i8(f)
    sign_bit = r.rb_i8(f)
    byte_order = r.rb_i8(f)
    r.rb_i32(f)
    type_length_bytes = r.rb_i32(ext)
    scales = []
    if scale_table_offset is not None and scale_table_offset >= 0:
        st_base = base + scale_table_offset
        for i in range(max(0, min(scale_count, 10000))):
            r.seek(st_base + i * 4)
            rel = r.i32()
            scales.append(_cbf_parse_scale(r, st_base + rel))
    return {
        "qualifier": qualifier,
        "descriptionId": desc_id,
        "unitId": unit_id,
        "description2Id": desc2_id,
        "enumMaxValue": enum_max,
        "typeLength": type_length,
        "typeLengthBytes": type_length_bytes,
        "internalDataType": internal_data_type,
        "type1c": type_1c,
        "signBit": sign_bit,
        "byteOrder": byte_order,
        "scaleCount": scale_count,
        "scales": scales,
    }


def _cbf_parse_ecu_header(r: _BinReader, base_address: int, cff: dict) -> dict:
    r.seek(base_address)
    f = _Bitflags(r.u32())
    ext = _Bitflags(r.u16())
    r.i32()
    qualifier = r.rb_string(f, base_address) or ""
    name_id = r.rb_i32(f, -1)
    desc_id = r.rb_i32(f, -1)
    r.rb_string(f, base_address)
    r.rb_i32(f); r.rb_i32(f); r.rb_i32(f); r.rb_i32(f)
    r.rb_string(f, base_address); r.rb_string(f, base_address); r.rb_string(f, base_address)
    dbo = cff["stringPoolSize"] + _CBF_STUB_HEADER_SIZE + cff["cffHeaderSize"] + 4
    r.rb_i16(f); r.rb_i16(f); r.rb_i16(f); r.rb_i32(f); r.rb_i16(f); r.rb_i32(f)

    def pool(ff: _Bitflags) -> dict:
        off = (r.rb_i32(ff) or 0) + dbo
        cnt = r.rb_i32(ff) or 0
        esz = r.rb_i32(ff) or 0
        bsz = r.rb_i32(ff) or 0
        return {"blockOffset": off, "entryCount": cnt, "entrySize": esz, "blockSize": bsz}

    variants = pool(f)
    diag_job = pool(f)
    dtc = pool(f)
    env = {
        "blockOffset": (r.rb_i32(f) or 0) + dbo,
        "entryCount": r.rb_i32(f) or 0,
        "entrySize": r.rb_i32(f) or 0,
        "blockSize": 0,
    }
    env["blockSize"] = r.rb_i32(ext) or 0
    vc_domains = pool(ext)
    presentations = pool(ext)
    internal_presentations = pool(ext)
    pool(ext)
    r.rb_i32(ext)
    return {
        "qualifier": qualifier,
        "nameId": name_id,
        "descriptionId": desc_id,
        "variants": variants,
        "diagJob": diag_job,
        "dtc": dtc,
        "env": env,
        "vcDomains": vc_domains,
        "presentations": presentations,
        "internalPresentations": internal_presentations,
    }


def _cbf_read_pool_items(r: _BinReader, pool: dict, entry_head: int = 8) -> list[tuple[int, int]]:
    out: list[tuple[int, int]] = []
    count = max(0, min(pool["entryCount"], 1_000_000))
    stride = pool["entrySize"] or entry_head
    base = pool["blockOffset"]
    for i in range(count):
        r.seek(base + i * stride)
        off = r.i32()
        size = r.i32()
        out.append((off + base, size))
    return out


def _cbf_parse_vc_subfragment(r: _BinReader, base: int, dump_size: int) -> dict:
    r.seek(base)
    f = _Bitflags(r.u16())
    name_id = r.rb_i32(f, -1)
    dump = r.rb_dump(f, dump_size, base)
    desc_id = r.rb_i32(f, -1)
    qualifier = r.rb_string(f, base)
    r.rb_i32(f, -1)
    r.rb_i16(f, -1)
    supplement = r.rb_string(f, base)
    return {
        "nameId": name_id,
        "descriptionId": desc_id,
        "dump": dump.hex().upper(),
        "qualifier": qualifier,
        "supplementKey": supplement,
    }


def _cbf_find_fragment_size(
    implementation_type: int,
    raw_bit_length: int,
    info_pool_index: int,
    internal_pres: list[dict],
    warnings: list[str],
    qualifier: str | None,
) -> tuple[int, bool]:
    upper = implementation_type & 0xFF0
    lower = implementation_type & 0xF
    if lower > 6:
        warnings.append(f"fragment lower > 6 for {qualifier}: {implementation_type}")
        return 0, True
    if upper > 0x420:
        if info_pool_index < 0 or info_pool_index >= len(internal_pres):
            return 0, True
        pres = internal_pres[info_pool_index]
        bit_len = pres["typeLength"] if pres["typeLength"] > 0 else pres["typeLengthBytes"]
        if pres["type1c"] == 0:
            bit_len *= 8
        return bit_len, False
    if upper in (0x420, 0x320):
        return _CBF_FRAGMENT_LENGTH_TABLE[lower], False
    if upper == 0x330:
        return raw_bit_length, False
    if upper == 0x340:
        warnings.append(f"Fragment {qualifier} requires ITT; marking unparseable")
        return 0, True
    warnings.append(f"Unknown fragment length format for {qualifier}: 0x{upper:x}")
    return 0, True


def _cbf_parse_vc_fragment(
    r: _BinReader, table_base: int, index: int, internal_pres: list[dict], warnings: list[str]
) -> dict:
    r.seek(table_base + 10 * index)
    rel = r.i32()
    bit_pos = r.i32()
    impl_type = r.u16()
    base = table_base + rel
    r.seek(base)
    f = _Bitflags(r.u32())
    name_id = r.rb_i32(f, -1)
    desc_id = r.rb_i32(f, -1)
    read_access = r.rb_u8(f)
    write_access = r.rb_u8(f)
    byte_order = r.rb_u16(f)
    raw_bit_length = r.rb_i32(f)
    r.rb_i32(f)
    info_pool_index = r.rb_i32(f, -1)
    meaning_b = r.rb_i32(f, -1)
    r.rb_i32(f, -1)
    r.rb_i16(f, -1)
    varcode_dump_size = r.rb_i32(f) or 0
    r.rb_dump(f, varcode_dump_size, base)
    sf_count = r.rb_i32(f) or 0
    sf_offset = r.rb_i32(f) or 0
    qualifier = r.rb_string(f, base)
    sf_table = base + sf_offset
    subs = []
    for i in range(max(0, min(sf_count, 100000))):
        r.seek(sf_table + i * 4)
        sf_addr = r.i32() + sf_table
        subs.append(_cbf_parse_vc_subfragment(r, sf_addr, varcode_dump_size))
    bit_len, unparseable = _cbf_find_fragment_size(
        impl_type, raw_bit_length, info_pool_index, internal_pres, warnings, qualifier
    )
    return {
        "qualifier": qualifier or "",
        "nameId": name_id,
        "descriptionId": desc_id,
        "bitPos": bit_pos,
        "bitLen": bit_len,
        "byteOrder": byte_order,
        "readAccessLevel": read_access,
        "writeAccessLevel": write_access,
        "implementationType": impl_type,
        "infoPoolIndex": info_pool_index,
        "meaningB": meaning_b,
        "unparseable": unparseable,
        "subfragments": subs,
    }


def _cbf_parse_vc_domain(
    r: _BinReader, base: int, internal_pres: list[dict], warnings: list[str]
) -> dict:
    r.seek(base)
    f = _Bitflags(r.u16())
    qualifier = r.rb_string(f, base)
    name_id = r.rb_i32(f, -1)
    desc_id = r.rb_i32(f, -1)
    read_service = r.rb_string(f, base)
    write_service = r.rb_string(f, base)
    frag_count = r.rb_i32(f) or 0
    frag_table = (r.rb_i32(f) or 0) + base
    dump_size = r.rb_i32(f) or 0
    default_count = r.rb_i32(f) or 0
    string_table_offset = r.rb_i32(f) or 0
    fragments = []
    for i in range(max(0, min(frag_count, 100000))):
        fragments.append(_cbf_parse_vc_fragment(r, frag_table, i, internal_pres, warnings))
    defaults = []
    if default_count > 0:
        table_base = string_table_offset + base
        for i in range(max(0, min(default_count, 10000))):
            r.seek(table_base + i * 4)
            off = r.i32()
            str_base = table_base + off
            r.seek(str_base)
            sf = _Bitflags(r.u16())
            r.rb_i32(sf, -1)
            offset_to_blob = r.rb_i32(sf, 0) or 0
            blob_size = r.rb_i32(sf, 0) or 0
            value_type_id = r.rb_i32(sf, -1)
            r.rb_string(sf, str_base)
            r.rb_i32(sf, -1)
            r.rb_i16(sf)
            r.rb_string(sf, str_base)
            blob = b""
            if blob_size > 0:
                r.seek(str_base + offset_to_blob)
                blob = r.read_bytes(blob_size)
            defaults.append({"valueTypeId": value_type_id, "dump": blob.hex().upper()})
    return {
        "qualifier": qualifier or "",
        "nameId": name_id,
        "descriptionId": desc_id,
        "readServiceName": read_service,
        "writeServiceName": write_service,
        "dumpSize": dump_size,
        "fragments": fragments,
        "defaults": defaults,
    }


def _cbf_parse_preparation(r: _BinReader, addr: int) -> dict:
    try:
        r.seek(addr)
        f = _Bitflags(r.u32())
        qualifier = r.rb_string(f, addr)
        name_id = r.rb_i32(f, -1)
        r.rb_u8(f)
        r.rb_u8(f)
        alt_bit_width = r.rb_i32(f)
        r.rb_i32(f)
        info_pool_index = r.rb_i32(f)
        pres_pool_index = r.rb_i32(f)
        r.rb_i32(f)
        system_param = r.rb_i16(f, -1)
        dump_mode = r.rb_i16(f)
        dump_size = r.rb_i32(f) or 0
        dump = r.rb_dump(f, dump_size, addr)
        return {
            "qualifier": qualifier or "",
            "nameId": name_id,
            "alternativeBitWidth": alt_bit_width,
            "infoPoolIndex": info_pool_index,
            "presPoolIndex": pres_pool_index,
            "systemParam": system_param,
            "dumpMode": dump_mode,
            "dump": dump.hex().upper(),
        }
    except Exception as exc:  # noqa: BLE001
        return {"qualifier": "", "error": str(exc)}


def _cbf_parse_service(r: _BinReader, base: int) -> dict:
    r.seek(base)
    f = _Bitflags(r.u32())
    ext = _Bitflags(r.u32())
    qualifier = r.rb_string(f, base)
    name_id = r.rb_i32(f, -1)
    desc_id = r.rb_i32(f, -1)
    service_type = r.rb_u16(f)
    is_exec = r.rb_u16(f)
    client_access = r.rb_u16(f)
    sec_access = r.rb_u16(f)
    r.rb_i32(f); r.rb_i32(f)
    r.rb_i32(f); r.rb_i32(f)
    r.rb_i32(f); r.rb_i32(f)
    input_ref_name = r.rb_string(f, base)
    u_count = r.rb_i32(f) or 0
    u_offset = r.rb_i32(f) or 0
    r.rb_i32(f); r.rb_i32(f)
    req_count = r.rb_u16(f) or 0
    req_offset = r.rb_i32(f) or 0
    w_count = r.rb_i32(f) or 0
    w_offset = r.rb_i32(f) or 0
    field50 = r.rb_u16(f)
    neg_resp = r.rb_string(f, base)
    r.rb_string(f, base)
    r.rb_string(f, base)
    r.rb_i32(f); r.rb_i32(f)
    r.rb_i32(f); r.rb_i32(f)
    r.rb_u16(f); r.rb_i32(f)
    r.rb_i32(ext); r.rb_i32(ext)
    r.rb_i32(ext); r.rb_i32(ext)
    r.rb_i32(ext); r.rb_i32(ext)
    req_bytes = b""
    if req_count > 0 and req_offset >= 0:
        r.seek(base + req_offset)
        req_bytes = r.read_bytes(req_count)
    input_preps = []
    if u_count > 0:
        table = base + u_offset
        for i in range(max(0, min(u_count, 5000))):
            r.seek(table + i * 10)
            prep_off = r.i32()
            bit_pos = r.i32()
            mode = r.u16()
            prep = _cbf_parse_preparation(r, table + prep_off)
            prep["bitPosition"] = bit_pos
            prep["modeConfig"] = mode
            input_preps.append(prep)
    output_preps = []
    if w_count > 0:
        out_base = base + w_offset
        for i in range(max(0, min(w_count, 2000))):
            r.seek(out_base + i * 8)
            cnt = r.i32()
            off = r.i32()
            inner_table = out_base + off
            for j in range(max(0, min(cnt, 5000))):
                r.seek(inner_table + j * 10)
                prep_off = r.i32()
                bit_pos = r.i32()
                mode = r.u16()
                prep = _cbf_parse_preparation(r, inner_table + prep_off)
                prep["bitPosition"] = bit_pos
                prep["modeConfig"] = mode
                output_preps.append(prep)
    return {
        "qualifier": qualifier or "",
        "nameId": name_id,
        "descriptionId": desc_id,
        "serviceType": service_type,
        "isExecutable": bool(is_exec),
        "clientAccessLevel": client_access,
        "securityAccessLevel": sec_access,
        "inputRefName": input_ref_name,
        "requestBytes": req_bytes.hex().upper(),
        "field50": field50,
        "negativeResponseName": neg_resp,
        "inputPreparations": input_preps,
        "outputPreparations": output_preps,
    }


def _cbf_parse_dtc(r: _BinReader, base: int) -> dict:
    r.seek(base)
    f = _Bitflags(r.u16())
    qualifier = r.rb_string(f, base)
    desc_id = r.rb_i32(f, -1)
    ref_id = r.rb_i32(f, -1)
    return {
        "qualifier": qualifier or "",
        "descriptionId": desc_id,
        "referenceId": ref_id,
    }


def _cbf_parse_variant(r: _BinReader, base: int, block_size: int) -> dict:
    block = r.data[base:base + block_size]
    if len(block) < block_size:
        raise _CbfError("variant block out of range")
    br = _BinReader(block)
    f = _Bitflags(br.u32())
    br.i32()
    qualifier = br.rb_string(f, 0)
    name_id = br.rb_i32(f, -1)
    desc_id = br.rb_i32(f, -1)
    br.rb_string(f, 0)
    br.rb_string(f, 0)
    br.rb_i32(f)
    pairs = []
    for _ in range(8):
        cnt = br.rb_i32(f) or 0
        off = br.rb_i32(f) or 0
        pairs.append((cnt, off))
    vc_count = br.rb_i32(f) or 0
    vc_offset = br.rb_i32(f) or 0
    br.rb_string(f, 0)
    br.rb_i8(f)
    domain_refs: list[int] = []
    if vc_count > 0 and 0 <= vc_offset < len(block):
        br.seek(vc_offset)
        for _ in range(min(vc_count, 10000)):
            domain_refs.append(br.i32())
    service_indices: list[int] = []
    svc_cnt, svc_off = pairs[4]
    if svc_cnt > 0 and 0 <= svc_off < len(block) and svc_off + svc_cnt * 4 <= len(block):
        br.seek(svc_off)
        for _ in range(min(svc_cnt, 200000)):
            service_indices.append(br.i32())
    dtc_bounds: list[tuple[int, int, int]] = []
    dtc_cnt, dtc_off = pairs[5]
    if dtc_cnt > 0 and 0 <= dtc_off < len(block) and dtc_off + dtc_cnt * 12 <= len(block):
        br.seek(dtc_off)
        for _ in range(min(dtc_cnt, 200000)):
            actual = br.i32()
            xstart = br.i32()
            xcount = br.i32()
            dtc_bounds.append((actual, xstart, xcount))
    return {
        "qualifier": qualifier or "",
        "nameId": name_id,
        "descriptionId": desc_id,
        "domainRefs": domain_refs,
        "serviceIndices": service_indices,
        "dtcBounds": dtc_bounds,
    }


def _cbf_parse_file(cbf_path: Path) -> dict:
    """Parse one .cbf into a compact normalized JSON-serializable model."""
    raw = cbf_path.read_bytes()
    stub, warnings = _cbf_parse_stub(raw)
    r = _BinReader(raw)
    cff = _cbf_parse_cff_header(r)
    if cff["ctfOffset"] == 0:
        raise _CbfError("CBF has no CTF header")
    ctf = _cbf_parse_ctf_header(r, cff["baseAddress"] + cff["ctfOffset"], cff["cffHeaderSize"])
    lang = ctf["languages"][0]["strings"] if ctf["languages"] else []
    ecu_table = cff["ecuOffset"] + cff["baseAddress"]
    ecus_out: list[dict] = []
    for idx in range(max(0, min(cff["ecuCount"], 1000))):
        r.seek(ecu_table + idx * 4)
        off = r.i32()
        ecu_base = ecu_table + off
        header = _cbf_parse_ecu_header(r, ecu_base, cff)
        # presentations pool
        pres_items = _cbf_read_pool_items(r, header["presentations"])
        g_pres_raw = []
        for addr, _size in pres_items:
            try:
                p = _cbf_parse_presentation(r, addr)
                p["description"] = _cbf_get_string(lang, p["descriptionId"])
                p["unit"] = _cbf_get_string(lang, p["unitId"])
                p["description2"] = _cbf_get_string(lang, p["description2Id"])
                for s in p["scales"]:
                    s["enum_description"] = _cbf_get_string(lang, s["enum_description_id"])
                g_pres_raw.append(p)
            except Exception as exc:  # noqa: BLE001
                warnings.append(f"presentation parse error @0x{addr:X}: {exc}")
        ipres_items = _cbf_read_pool_items(r, header["internalPresentations"])
        g_ipres_raw = []
        for addr, _size in ipres_items:
            try:
                g_ipres_raw.append(_cbf_parse_presentation(r, addr))
            except Exception as exc:  # noqa: BLE001
                warnings.append(f"internal presentation parse error @0x{addr:X}: {exc}")
        # services
        services_raw = []
        for addr, _size in _cbf_read_pool_items(r, header["diagJob"]):
            try:
                services_raw.append(_cbf_parse_service(r, addr))
            except Exception as exc:  # noqa: BLE001
                warnings.append(f"service parse error @0x{addr:X}: {exc}")
        env_raw = []
        for addr, _size in _cbf_read_pool_items(r, header["env"]):
            try:
                env_raw.append(_cbf_parse_service(r, addr))
            except Exception as exc:  # noqa: BLE001
                warnings.append(f"env service parse error @0x{addr:X}: {exc}")
        # dtcs
        dtcs_raw = []
        for addr, _size in _cbf_read_pool_items(r, header["dtc"]):
            try:
                dtcs_raw.append(_cbf_parse_dtc(r, addr))
            except Exception as exc:  # noqa: BLE001
                warnings.append(f"dtc parse error @0x{addr:X}: {exc}")
        # coding domains
        domains_raw = []
        for addr, _size in _cbf_read_pool_items(r, header["vcDomains"]):
            try:
                domains_raw.append(_cbf_parse_vc_domain(r, addr, g_ipres_raw, warnings))
            except Exception as exc:  # noqa: BLE001
                warnings.append(f"domain parse error @0x{addr:X}: {exc}")
        # variants
        variants_raw = []
        vpool = header["variants"]
        stride = vpool["entrySize"] or 10
        vbase = vpool["blockOffset"]
        for i in range(max(0, min(vpool["entryCount"], 100000))):
            r.seek(vbase + i * stride)
            off = r.i32()
            size = r.i32()
            try:
                r.u16()
            except Exception:
                pass
            try:
                variants_raw.append(_cbf_parse_variant(r, off + vbase, size))
            except Exception as exc:  # noqa: BLE001
                warnings.append(f"variant parse error @0x{off + vbase:X}: {exc}")

        # ---- normalize to compact JSON model ----------------------------
        presentations = []
        for p in g_pres_raw:
            presentations.append({
                "qualifier": p.get("qualifier") or "",
                "description": p.get("description") or "",
                "unit": p.get("unit") or "",
                "description2": p.get("description2") or "",
                "enum_max_value": p.get("enumMaxValue"),
                "type_length": p.get("typeLength"),
                "type_length_bytes": p.get("typeLengthBytes"),
                "internal_data_type": p.get("internalDataType"),
                "type1c": p.get("type1c"),
                "sign_bit": p.get("signBit"),
                "byte_order": p.get("byteOrder"),
                "scale_count": p.get("scaleCount"),
                "scales": [
                    {
                        "enum_low_bound": s.get("enum_low_bound"),
                        "enum_up_bound": s.get("enum_up_bound"),
                        "multiply_factor": s.get("multiply_factor"),
                        "add_const_offset": s.get("add_const_offset"),
                        "enum_description": s.get("enum_description") or "",
                    }
                    for s in p.get("scales", [])
                ],
            })

        def norm_service(sv: dict) -> dict:
            def norm_prep(p: dict) -> dict:
                out = {
                    "qualifier": p.get("qualifier") or "",
                    "name": _cbf_get_string(lang, p.get("nameId")),
                    "bit_position": p.get("bitPosition"),
                    "mode_config": p.get("modeConfig"),
                    "alternative_bit_width": p.get("alternativeBitWidth"),
                    "info_pool_index": p.get("infoPoolIndex"),
                    "pres_pool_index": p.get("presPoolIndex"),
                    "system_param": p.get("systemParam"),
                    "dump_mode": p.get("dumpMode"),
                    "dump": p.get("dump") or "",
                }
                if p.get("error"):
                    out["error"] = p["error"]
                return out
            return {
                "qualifier": sv.get("qualifier") or "",
                "name": _cbf_get_string(lang, sv.get("nameId")),
                "description": _cbf_get_string(lang, sv.get("descriptionId")),
                "service_type": sv.get("serviceType"),
                "is_executable": bool(sv.get("isExecutable")),
                "client_access_level": sv.get("clientAccessLevel"),
                "security_access_level": sv.get("securityAccessLevel"),
                "input_ref_name": sv.get("inputRefName"),
                "request_bytes": sv.get("requestBytes") or "",
                "field50": sv.get("field50"),
                "negative_response_name": sv.get("negativeResponseName"),
                "input_preparations": [norm_prep(p) for p in sv.get("inputPreparations", [])],
                "output_preparations": [norm_prep(p) for p in sv.get("outputPreparations", [])],
            }

        services = [norm_service(sv) for sv in services_raw]
        env_services = [norm_service(sv) for sv in env_raw]
        dtcs = [
            {
                "qualifier": d.get("qualifier") or "",
                "description": _cbf_get_string(lang, d.get("descriptionId")),
                "reference": _cbf_get_string(lang, d.get("referenceId")),
            }
            for d in dtcs_raw
        ]
        domains = []
        for d in domains_raw:
            frags = []
            for fr in d.get("fragments", []):
                subs = []
                for sf in fr.get("subfragments", []):
                    subs.append({
                        "qualifier": sf.get("qualifier"),
                        "label": _cbf_get_string(lang, sf.get("descriptionId")),
                        "name": _cbf_get_string(lang, sf.get("nameId")),
                        "dump": sf.get("dump") or "",
                        "supplement_key": sf.get("supplementKey"),
                    })
                frags.append({
                    "qualifier": fr.get("qualifier") or "",
                    "name": _cbf_get_string(lang, fr.get("nameId")),
                    "description": _cbf_get_string(lang, fr.get("descriptionId")),
                    "bit_pos": fr.get("bitPos"),
                    "bit_len": fr.get("bitLen"),
                    "byte_order": fr.get("byteOrder"),
                    "read_access_level": fr.get("readAccessLevel"),
                    "write_access_level": fr.get("writeAccessLevel"),
                    "implementation_type": fr.get("implementationType"),
                    "info_pool_index": fr.get("infoPoolIndex"),
                    "meaning_b": fr.get("meaningB"),
                    "unparseable": bool(fr.get("unparseable")),
                    "subfragments": subs,
                })
            domains.append({
                "qualifier": d.get("qualifier") or "",
                "name": _cbf_get_string(lang, d.get("nameId")),
                "description": _cbf_get_string(lang, d.get("descriptionId")),
                "dump_size": d.get("dumpSize"),
                "read_service_name": d.get("readServiceName"),
                "write_service_name": d.get("writeServiceName"),
                "defaults": [
                    {
                        "label": _cbf_get_string(lang, df.get("valueTypeId")),
                        "dump": df.get("dump") or "",
                    }
                    for df in d.get("defaults", [])
                ],
                "fragments": frags,
            })
        variants = []
        for v in variants_raw:
            svc_idxs = []
            for i in v.get("serviceIndices", []):
                if isinstance(i, int) and 0 <= i < len(services):
                    svc_idxs.append(i)
            dtc_idxs = []
            for actual, _xs, _xc in v.get("dtcBounds", []):
                if isinstance(actual, int) and 0 <= actual < len(dtcs):
                    dtc_idxs.append(actual)
            variants.append({
                "qualifier": v.get("qualifier") or "",
                "name": _cbf_get_string(lang, v.get("nameId")),
                "description": _cbf_get_string(lang, v.get("descriptionId")),
                "domain_refs": [int(x) for x in v.get("domainRefs", []) if isinstance(x, int)],
                "service_indices": sorted(set(svc_idxs)),
                "dtc_indices": sorted(set(dtc_idxs)),
            })
        ecus_out.append({
            "qualifier": header["qualifier"] or cbf_path.stem,
            "name": _cbf_get_string(lang, header["nameId"]),
            "description": _cbf_get_string(lang, header["descriptionId"]),
            "variants": variants,
            "services": services,
            "env_services": env_services,
            "dtcs": dtcs,
            "coding_domains": domains,
            "presentations": presentations,
        })
    return {
        "schema": CBF_CACHE_SCHEMA,
        "file": cbf_path.name,
        "sha256": hashlib.sha256(raw).hexdigest(),
        "size": len(raw),
        "header": {
            **stub,
            "cbfVersionString": cff["cbfVersionString"],
            "gpdVersionString": cff["gpdVersionString"],
        },
        "languages": [l["qualifier"] for l in ctf["languages"]],
        "ecus": ecus_out,
        "warnings": warnings,
    }


def _cbf_load_or_parse(cbf_path: Path, cache_path: Path) -> dict:
    """Return parsed model from cache if valid; otherwise parse and write cache."""
    try:
        cbf_size = cbf_path.stat().st_size
        cbf_sha = _sha256_file(cbf_path)
    except OSError:
        cbf_size = -1
        cbf_sha = ""
    if cache_path.exists():
        try:
            cached = json.loads(cache_path.read_text(encoding="utf-8"))
            if (
                isinstance(cached, dict)
                and cached.get("schema") == CBF_CACHE_SCHEMA
                and cached.get("size") == cbf_size
                and cached.get("sha256") == cbf_sha
                and isinstance(cached.get("ecus"), list)
                and cached.get("ecus")
            ):
                return cached
        except Exception:
            pass
    model = _cbf_parse_file(cbf_path)
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    tmp = cache_path.with_suffix(cache_path.suffix + ".tmp")
    tmp.write_text(
        json.dumps(model, ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )
    tmp.replace(cache_path)
    return model


def _sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


# ---------------------------------------------------------------------------
# 5. Mercedes CBF ingestion (from derived cache)
# ---------------------------------------------------------------------------
_SERVICE_TYPE_NAMES = {
    5: "Data",
    7: "Download",
    10: "DiagnosticFunction",
    19: "DiagnosticJob",
    21: "Session",
    22: "StoredData",
    23: "Routine",
    24: "IoControl",
    26: "VariantCodingWrite",
    27: "VariantCodingRead",
}


def _enrichment_content_hash(qualifier: str, labels: list[str]) -> str:
    v = sorted(set(labels))
    text = json.dumps({"q": qualifier.strip(), "v": v}, ensure_ascii=False, separators=(",", ":"))
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def _cbf_protocol(summary: list[dict]) -> str:
    uds = 0
    kwp = 0
    for sv in summary:
        req = str(sv.get("request_bytes") or "").strip()
        if len(req) < 2:
            continue
        try:
            b0 = int(req[:2], 16)
        except ValueError:
            continue
        if b0 in (0x22, 0x2E, 0x31, 0x19, 0x10, 0x27, 0x3E, 0x2F):
            uds += 1
        elif b0 in (0x21, 0x1A, 0x30, 0x34, 0x3B):
            kwp += 1
    if uds and kwp:
        return "UDS+KWP2000"
    if uds:
        return "UDS"
    if kwp:
        return "KWP2000"
    return "CBF diagnostic database"


def _cbf_presentation_formula(presentations: list, preps: list) -> tuple[str | None, str | None]:
    """Join output/input preps to presentations and build formula/unit."""
    formulas: list[str] = []
    units: list[str] = []
    for prep in preps or []:
        if not isinstance(prep, dict):
            continue
        idx = prep.get("pres_pool_index")
        if not isinstance(idx, int) or not (0 <= idx < len(presentations)):
            continue
        pres = presentations[idx]
        if not isinstance(pres, dict):
            continue
        unit = str(pres.get("unit") or "").strip()
        if unit and unit not in units:
            units.append(unit)
        scales = pres.get("scales") or []
        desc2 = str(pres.get("description2") or "").strip()
        expr_parts: list[str] = []
        enums: list[str] = []
        seen_expr = set()
        for sc in scales:
            if not isinstance(sc, dict):
                continue
            mul = sc.get("multiply_factor")
            off = sc.get("add_const_offset")
            expr = "raw"
            try:
                mval = float(mul) if mul is not None else 1.0
            except Exception:
                mval = 1.0
            try:
                oval = float(off) if off is not None else 0.0
            except Exception:
                oval = 0.0
            if mval not in (0.0, 1.0):
                expr = f"({expr} * {mval:g})"
            if oval != 0.0:
                expr = f"({expr} {'+' if oval > 0 else '-'} {abs(oval):g})"
            if expr not in seen_expr:
                seen_expr.add(expr)
                expr_parts.append(expr)
            ed = str(sc.get("enum_description") or "").strip()
            if ed:
                lo = sc.get("enum_low_bound")
                hi = sc.get("enum_up_bound")
                key = f"{lo}" if lo == hi else f"{lo}..{hi}"
                enums.append(f"{key}={ed}")
        if expr_parts:
            expr_all = " | ".join(expr_parts)
            if enums:
                expr_all += " enum{" + "; ".join(dict.fromkeys(enums)) + "}"
            formulas.append(expr_all)
        elif desc2:
            formulas.append(f"enum{{{desc2}}}")
        elif enums:
            formulas.append("enum{" + "; ".join(dict.fromkeys(enums)) + "}")
    formula = "; ".join(dict.fromkeys(formulas)) if formulas else None
    unit = units[0] if units else None
    return formula, unit


def _ingest_mercedes_cbf(
    batch: NormalizedBatch,
    root: Path,
    enrichment_contexts: dict[str, set[tuple[str, str, str, str]]],
) -> None:
    cbf_dir = root / "mercedes" / "wp18_deep_hunt" / "mercedes-mcp" / "cbf"
    if not cbf_dir.is_dir():
        return
    cache_dir = root / "mercedes" / "cbf_parsed"
    cache_dir.mkdir(parents=True, exist_ok=True)
    cbf_files = sorted(p for p in cbf_dir.iterdir() if p.is_file() and p.suffix.lower() == ".cbf")
    per_file: dict[str, dict] = {}
    seen_keys: dict[str, set[tuple]] = {
        "ecus": set(),
        "dids_pids": set(),
        "dtcs": set(),
        "proxi_coding": set(),
    }
    seen_cbf_routine_ids: set[str] = set()
    seen_cbf_seedkey_ids: set[str] = set()

    def uniq(table: str, kind: str, ident: str, brand: str, scope: str, platform: str | None = None) -> str:
        seen = seen_keys[table]
        if table == "proxi_coding":
            k = (kind, ident, brand, platform or "", scope)
        elif table == "ecus":
            k = (kind, ident, brand, scope)
        else:
            k = (kind, ident, brand, scope)
        if k not in seen:
            seen.add(k)
            return ident
        n = 2
        while True:
            ident2 = f"{ident}#{n}"
            if table == "proxi_coding":
                k2 = (kind, ident2, brand, platform or "", scope)
            else:
                k2 = (kind, ident2, brand, scope)
            if k2 not in seen:
                seen.add(k2)
                return ident2
            n += 1

    for cbf_path in cbf_files:
        stem = cbf_path.stem
        cache_path = cache_dir / f"{stem}.json"
        model = _cbf_load_or_parse(cbf_path, cache_path)
        cbf_src = _src_key(root, cbf_path)
        cache_src = _src_key(root, cache_path)
        before = {t: len(batch.rows[t]) for t in ("ecus", "dids_pids", "dtcs", "proxi_coding")}
        n_variants = 0
        n_services = 0
        n_dids = 0
        n_dtcs = 0
        n_domains = 0
        n_frags = 0

        for ecu in model.get("ecus", []):
            ecu_q = str(ecu.get("qualifier") or stem)
            ecu_name = ecu.get("name") or ecu_q
            ecu_desc = ecu.get("description") or ""
            variants = ecu.get("variants") or []
            services = ecu.get("services") or []
            env_services = ecu.get("env_services") or []
            dtcs = ecu.get("dtcs") or []
            domains = ecu.get("coding_domains") or []
            presentations = ecu.get("presentations") or []
            n_variants += len(variants)
            n_domains += len(domains)

            domain_variants: dict[int, list[str]] = {}
            service_variants: dict[int, list[str]] = {}
            dtc_variants: dict[int, list[str]] = {}
            for v in variants:
                vq = str(v.get("qualifier") or "")
                for ref in v.get("domain_refs") or []:
                    try:
                        domain_variants.setdefault(int(ref), []).append(vq)
                    except Exception:
                        pass
                for idx in v.get("service_indices") or []:
                    try:
                        service_variants.setdefault(int(idx), []).append(vq)
                    except Exception:
                        pass
                for idx in v.get("dtc_indices") or []:
                    try:
                        dtc_variants.setdefault(int(idx), []).append(vq)
                    except Exception:
                        pass

            protocol = _cbf_protocol(services + env_services)
            scope_ecu = f"{stem}:{ecu_q}"
            variants_summary = [
                {
                    "qualifier": v.get("qualifier") or "",
                    "name": v.get("name") or "",
                    "description": v.get("description") or "",
                    "domain_refs": v.get("domain_refs") or [],
                    "service_count": len(v.get("service_indices") or []),
                    "dtc_count": len(v.get("dtc_indices") or []),
                }
                for v in variants
            ]
            extra_ecu = {
                "format": "mercedes_cbf_ecu",
                "kind": "mercedes_cbf_ecu",
                "cbf_file": model.get("file") or cbf_path.name,
                "parsed_cache": cache_src,
                "header": model.get("header") or {},
                "languages": model.get("languages") or [],
                "description": ecu_desc or None,
                "variants": variants_summary,
                "service_count": len(services),
                "environment_context_count": len(env_services),
                "dtc_count": len(dtcs),
                "coding_domain_count": len(domains),
                "coding_fragment_count": sum(len(d.get("fragments") or []) for d in domains),
                "presentation_count": len(presentations),
                "warnings": model.get("warnings") or [],
            }
            ident_ecu = uniq("ecus", "mercedes_cbf_ecu", ecu_q, "mercedes", stem)
            batch.add_row(
                "ecus",
                {
                    "kind": "mercedes_cbf_ecu",
                    "identifier": ident_ecu,
                    "name": ecu_name or ident_ecu,
                    "brand": "mercedes",
                    "scope": stem,
                    "platform": stem,
                    "protocol": protocol,
                    "aliases": [v.get("qualifier") for v in variants if v.get("qualifier")],
                    "extra": extra_ecu,
                },
                source=cbf_src,
                license=LIC_MERCEDES_MCP,
                confidence=CONF,
            )

            # ---- services / DIDs / params ------------------------------
            did_agg: dict[str, dict] = {}
            for role, svc_list in (("service", services), ("environment", env_services)):
                for svc_idx, svc in enumerate(svc_list):
                    qual = str(svc.get("qualifier") or f"{role}_{svc_idx}")
                    req_hex = str(svc.get("request_bytes") or "")
                    svc_type = svc.get("service_type")
                    svc_variants = sorted(set(service_variants.get(svc_idx, []))) if role == "service" else []
                    ident_svc = uniq(
                        "dids_pids",
                        "mercedes_cbf_service",
                        qual if role == "service" else f"{qual}[env]",
                        "mercedes",
                        scope_ecu,
                    )
                    pres_formula, pres_unit = _cbf_presentation_formula(
                        presentations,
                        (svc.get("output_preparations") or []) + (svc.get("input_preparations") or []),
                    )
                    extra_svc = {
                        "format": "mercedes_cbf_service",
                        "kind": "mercedes_cbf_service",
                        "role": role,
                        "cbf_file": model.get("file") or cbf_path.name,
                        "parsed_cache": cache_src,
                        "service_type": svc_type,
                        "service_type_name": _SERVICE_TYPE_NAMES.get(svc_type, str(svc_type)),
                        "is_executable": svc.get("is_executable"),
                        "client_access_level": svc.get("client_access_level"),
                        "security_access_level": svc.get("security_access_level"),
                        "input_ref_name": svc.get("input_ref_name"),
                        "request_bytes": req_hex,
                        "field50": svc.get("field50"),
                        "negative_response_name": svc.get("negative_response_name"),
                        "input_preparations": svc.get("input_preparations") or [],
                        "output_preparations": svc.get("output_preparations") or [],
                        "params": [
                            {
                                "direction": "input",
                                "qualifier": p.get("qualifier"),
                                "name": p.get("name"),
                                "bit_position": p.get("bit_position"),
                                "mode_config": p.get("mode_config"),
                                "system_param": p.get("system_param"),
                                "dump": p.get("dump"),
                            }
                            for p in (svc.get("input_preparations") or [])
                        ] + [
                            {
                                "direction": "output",
                                "qualifier": p.get("qualifier"),
                                "name": p.get("name"),
                                "bit_position": p.get("bit_position"),
                                "mode_config": p.get("mode_config"),
                                "system_param": p.get("system_param"),
                                "dump": p.get("dump"),
                            }
                            for p in (svc.get("output_preparations") or [])
                        ],
                        "variants": svc_variants,
                    }
                    header_val = f"0x{int(req_hex[:2], 16):02X}" if len(req_hex) >= 2 else None
                    batch.add_row(
                        "dids_pids",
                        {
                            "kind": "mercedes_cbf_service",
                            "identifier": ident_svc,
                            "name": svc.get("name") or qual,
                            "description": svc.get("description") or None,
                            "brand": "mercedes",
                            "scope": scope_ecu,
                            "header": header_val,
                            "ecu": ecu_q,
                            "unit": pres_unit,
                            "formula": pres_formula,
                            "aliases": [req_hex] if req_hex else [],
                            "extra": extra_svc,
                        },
                        source=cbf_src,
                        license=LIC_MERCEDES_MCP,
                        confidence=CONF,
                    )
                    n_services += 1
                    # Route active CBF services into routines + 0x27 into seedkey refs.
                    req_bytes = b""
                    if role == "service" and req_hex and len(req_hex) % 2 == 0:
                        try:
                            req_bytes = bytes.fromhex(req_hex)
                        except ValueError:
                            req_bytes = b""
                    if req_bytes:
                        sid = req_bytes[0]
                        if role == "service" and sid in (0x31, 0x2E, 0x3B, 0x2F, 0x30, 0x14, 0x11):
                            cat = {
                                0x14: "clear_dtc",
                                0x2E: "write_config",
                                0x2F: "actuator",
                                0x30: "actuator",
                                0x31: "routine",
                                0x3B: "write_config",
                                0x11: "ecu_reset",
                            }.get(sid, "routine")
                            rid = req_bytes[1:3].hex().upper() if len(req_bytes) >= 3 else None
                            base_rt = f"{scope_ecu}:{qual}:{req_hex}"
                            ident_rt = base_rt
                            n_rt_dup = 2
                            while ident_rt in seen_cbf_routine_ids:
                                ident_rt = f"{base_rt}#{n_rt_dup}"
                                n_rt_dup += 1
                            seen_cbf_routine_ids.add(ident_rt)
                            batch.add_row(
                                "routines",
                                {
                                    "kind": "mercedes_cbf_routine",
                                    "identifier": ident_rt,
                                    "name": svc.get("name") or qual,
                                    "description": svc.get("description") or f"Mercedes CBF service 0x{sid:02X}",
                                    "ecu": ecu_q,
                                    "routine_id": rid,
                                    "options": req_hex,
                                    "procedure": f"0x{sid:02X} request {req_hex}",
                                    "brand": "mercedes",
                                    "scope": scope_ecu,
                                    "extra": {
                                        "format": "mercedes_cbf_routine",
                                        "category": cat,
                                        "service_id": f"0x{sid:02X}",
                                        "request_hex": req_hex,
                                        "cbf_file": model.get("file") or cbf_path.name,
                                        "service_type": svc.get("service_type"),
                                        "security_access_level": svc.get("security_access_level"),
                                        "vehicle_verified": False,
                                        "license": LIC_MERCEDES_MCP,
                                    },
                                },
                                source=cbf_src,
                                license=LIC_MERCEDES_MCP,
                                confidence=CONF,
                            )
                        elif role == "service" and sid == 0x27:
                            key_hex = req_bytes[2:].hex().upper() if len(req_bytes) > 2 else req_hex
                            base_sk = f"{scope_ecu}:{qual}:{req_hex}"
                            ident_sk = base_sk
                            n_sk_dup = 2
                            while ident_sk in seen_cbf_seedkey_ids:
                                ident_sk = f"{base_sk}#{n_sk_dup}"
                                n_sk_dup += 1
                            seen_cbf_seedkey_ids.add(ident_sk)
                            batch.add_row(
                                "seedkey_refs",
                                {
                                    "kind": "mercedes_cbf_seedkey",
                                    "identifier": ident_sk,
                                    "name": svc.get("name") or qual,
                                    "provider": "mercedes_cbf",
                                    "access_level": svc.get("security_access_level"),
                                    "seed_length": None,
                                    "key_length": None,
                                    "brand": "mercedes",
                                    "scope": scope_ecu,
                                    "keys": [req_hex],
                                    "extra": {
                                        "format": "mercedes_cbf_seedkey",
                                        "request_hex": req_hex,
                                        "key_bytes": key_hex,
                                        "cbf_file": model.get("file") or cbf_path.name,
                                        "vehicle_verified": False,
                                        "license": LIC_MERCEDES_MCP,
                                    },
                                },
                                source=cbf_src,
                                license=LIC_MERCEDES_MCP,
                                confidence=CONF,
                            )

                    # Derive DID rows from readable identifiers in request bytes
                    if role == "service" and req_hex and len(req_hex) % 2 == 0:
                        try:
                            req = bytes.fromhex(req_hex)
                        except ValueError:
                            req = b""
                        mode = None
                        did = None
                        if len(req) >= 3 and req[0] in (0x22, 0x2E):
                            mode = f"0x{req[0]:02X}"
                            did = req[1:3].hex().upper()
                        elif len(req) >= 2 and req[0] == 0x21:
                            mode = "0x21"
                            did = req[1:3].hex().upper() if len(req) >= 3 else req[1:].hex().upper()
                        if mode and did:
                            agg = did_agg.setdefault(
                                did,
                                {
                                    "did": did,
                                    "modes": set(),
                                    "services": [],
                                    "request_bytes": set(),
                                    "variants": set(),
                                    "names": [],
                                    "formulas": [],
                                    "units": [],
                                    "presentations": [],
                                },
                            )
                            agg["modes"].add(mode)
                            agg["services"].append(qual)
                            agg["request_bytes"].add(req_hex)
                            agg["variants"].update(svc_variants)
                            if pres_formula:
                                agg["formulas"].append(pres_formula)
                            if pres_unit:
                                agg["units"].append(pres_unit)
                            if svc.get("output_preparations"):
                                agg["presentations"].append(svc.get("output_preparations"))
                            nm = svc.get("name") or qual
                            if nm and nm not in agg["names"]:
                                agg["names"].append(nm)
            for did, agg in sorted(did_agg.items()):
                ident_did = uniq("dids_pids", "mercedes_cbf_did", did, "mercedes", scope_ecu)
                modes = sorted(agg["modes"])
                extra_did = {
                    "format": "mercedes_cbf_did",
                    "kind": "mercedes_cbf_did",
                    "did": did,
                    "modes": modes,
                    "services": agg["services"],
                    "request_bytes": sorted(agg["request_bytes"]),
                    "variants": sorted(agg["variants"]),
                    "cbf_file": model.get("file") or cbf_path.name,
                    "parsed_cache": cache_src,
                    "ecu": ecu_q,
                    "presentation_count": len(agg["presentations"]),
                }
                batch.add_row(
                    "dids_pids",
                    {
                        "kind": "mercedes_cbf_did",
                        "identifier": ident_did,
                        "name": agg["names"][0] if agg["names"] else f"DID {did}",
                        "description": f"Mercedes CBF identifier {did} ({', '.join(modes)})",
                        "brand": "mercedes",
                        "scope": scope_ecu,
                        "header": ",".join(modes),
                        "ecu": ecu_q,
                        "unit": (agg["units"][0] if agg["units"] else None),
                        "formula": ("; ".join(dict.fromkeys(agg["formulas"])) if agg["formulas"] else None),
                        "aliases": agg["services"][:8],
                        "extra": extra_did,
                    },
                    source=cbf_src,
                    license=LIC_MERCEDES_MCP,
                    confidence=CONF,
                )
                n_dids += 1

            # ---- DTCs ---------------------------------------------------
            scope_dtc = f"mercedes_cbf:{stem}"
            for di, dtc in enumerate(dtcs):
                qual = str(dtc.get("qualifier") or "").strip().upper()
                if not qual:
                    qual = f"DTC_{di}"
                ident_code = uniq("dtcs", "mercedes_cbf_dtc", qual, "mercedes", scope_dtc)
                desc_text = dtc.get("description") or dtc.get("reference") or qual
                extra_dtc = {
                    "format": "mercedes_cbf_dtc",
                    "kind": "mercedes_cbf_dtc",
                    "cbf_file": model.get("file") or cbf_path.name,
                    "parsed_cache": cache_src,
                    "ecu": ecu_q,
                    "qualifier": qual,
                    "reference": dtc.get("reference") or None,
                    "variants": sorted(set(dtc_variants.get(di, []))),
                }
                batch.add_row(
                    "dtcs",
                    {
                        "code": ident_code,
                        "brand": "mercedes",
                        "scope": scope_dtc,
                        "title": dtc.get("description") or qual,
                        "description": desc_text,
                        "extra": extra_dtc,
                    },
                    source=cbf_src,
                    license=LIC_MERCEDES_MCP,
                    confidence=CONF,
                )
                n_dtcs += 1

            # ---- coding domains / fragments / scales / presentations ----
            scope_coding = f"{stem}:{ecu_q}"
            for dj, dom in enumerate(domains):
                dq = dom.get("qualifier") or f"domain_{dj}"
                dom_meta = {
                    "qualifier": dq,
                    "name": dom.get("name") or "",
                    "description": dom.get("description") or "",
                    "dump_size": dom.get("dump_size"),
                    "read_service_name": dom.get("read_service_name"),
                    "write_service_name": dom.get("write_service_name"),
                    "defaults": dom.get("defaults") or [],
                }
                dom_variants = sorted(set(domain_variants.get(dj, [])))
                for fj, frag in enumerate(dom.get("fragments") or []):
                    fq = frag.get("qualifier") or ""
                    fn = frag.get("name") or ""
                    base_id = fq or fn or f"fragment_{fj}"
                    candidate_id = base_id
                    if (
                        "mercedes_cbf_coding",
                        candidate_id,
                        "mercedes",
                        stem,
                        scope_coding,
                    ) in seen_keys["proxi_coding"]:
                        candidate_id = f"{base_id}[{dq}:{fj}]"
                    ident_frag = uniq(
                        "proxi_coding",
                        "mercedes_cbf_coding",
                        candidate_id,
                        "mercedes",
                        scope_coding,
                        platform=stem,
                    )
                    meaning_b = frag.get("meaning_b")
                    pres = None
                    if isinstance(meaning_b, int) and 0 <= meaning_b < len(presentations):
                        pres = presentations[meaning_b]
                    subs = []
                    for sf in frag.get("subfragments") or []:
                        subs.append({
                            "label": sf.get("label") or "",
                            "name": sf.get("name") or "",
                            "qualifier": sf.get("qualifier"),
                            "dump": sf.get("dump") or "",
                            "supplement_key": sf.get("supplement_key"),
                        })
                    values_json = {
                        "format": "mercedes_cbf_coding",
                        "domain": dom_meta,
                        "fragment": {
                            "qualifier": fq,
                            "name": fn,
                            "description": frag.get("description") or "",
                            "bit_pos": frag.get("bit_pos"),
                            "bit_len": frag.get("bit_len"),
                            "byte_order": frag.get("byte_order"),
                            "read_access_level": frag.get("read_access_level"),
                            "write_access_level": frag.get("write_access_level"),
                            "implementation_type": frag.get("implementation_type"),
                            "unparseable": bool(frag.get("unparseable")),
                        },
                        "subfragments": subs,
                        "presentation": pres,
                        "variants": dom_variants,
                    }
                    bit_pos = frag.get("bit_pos")
                    byte_index = None
                    if isinstance(bit_pos, int) and bit_pos >= 0:
                        byte_index = bit_pos // 8
                    extra_frag = {
                        "format": "mercedes_cbf_coding",
                        "kind": "mercedes_cbf_coding",
                        "cbf_file": model.get("file") or cbf_path.name,
                        "parsed_cache": cache_src,
                        "ecu": ecu_q,
                        "domain_index": dj,
                        "fragment_index": fj,
                        "domain_qualifier": dq,
                        "bit_pos": frag.get("bit_pos"),
                        "bit_len": frag.get("bit_len"),
                        "unparseable": bool(frag.get("unparseable")),
                        "variant_qualifiers": dom_variants,
                    }
                    batch.add_row(
                        "proxi_coding",
                        {
                            "kind": "mercedes_cbf_coding",
                            "identifier": ident_frag,
                            "brand": "mercedes",
                            "platform": stem,
                            "scope": scope_coding,
                            "byte_index": byte_index,
                            "bit_mask": None,
                            "feature": fn or frag.get("description") or fq or base_id,
                            "values_json": values_json,
                            "notes": frag.get("description") or dom.get("description") or None,
                            "aliases": [x for x in (fq, dq) if x],
                            "extra": extra_frag,
                        },
                        source=cbf_src,
                        license=LIC_MERCEDES_MCP,
                        confidence=CONF,
                    )
                    n_frags += 1

                    # collect enrichment match contexts (hash of qualifier + value labels)
                    labels = [sf.get("label") or "" for sf in subs]
                    labels = [x for x in labels if x]
                    h = _enrichment_content_hash(fq, labels)
                    enrichment_contexts.setdefault(h, set()).add((stem, ecu_q, dq, fq))

        after = {t: len(batch.rows[t]) for t in before}
        row_counts = {
            "ecus": after["ecus"] - before["ecus"],
            "dids_services": n_services,
            "dids_dids": n_dids,
            "dids_pids": after["dids_pids"] - before["dids_pids"],
            "dtcs": after["dtcs"] - before["dtcs"],
            "proxi_coding": after["proxi_coding"] - before["proxi_coding"],
            "rows": sum(after[t] - before[t] for t in before),
        }
        try:
            cache_bytes = cache_path.stat().st_size
        except OSError:
            cache_bytes = 0
        per_file[stem] = {
            "cbf_file": cbf_path.name,
            "cache_file": cache_path.name,
            "ecus": len(model.get("ecus") or []),
            "variants": n_variants,
            "services": n_services,
            "dids": n_dids,
            "dtcs": n_dtcs,
            "coding_domains": n_domains,
            "coding_fragments": n_frags,
            "rows": row_counts["rows"],
            "rows_by_table": row_counts,
            "cache_bytes": cache_bytes,
            "warnings": len(model.get("warnings") or []),
        }
        batch.add_source(
            cbf_src,
            kind="mercedes_cbf_binary",
            title=f"Mercedes CBF {cbf_path.name}",
            license=LIC_MERCEDES_MCP,
            confidence=CONF,
            notes=f"Parsed locally via tools/ingestors/bmw_mb.py; derived cache {cache_src}; mercedes-mcp MIT.",
            records=row_counts["rows"],
        )
        batch.add_source(
            cache_src,
            kind="derived_json_cache",
            title=f"Parsed CBF cache {cache_path.name}",
            license=LIC_MERCEDES_MCP,
            confidence=CONF,
            notes=f"Derived gitignored cache for {cbf_src}; generated by bmw_mb.py.",
            records=row_counts["rows"],
        )
    batch.stats["cbf_per_file"] = per_file
    batch.stats["cbf_parsed_dir"] = str(cache_dir)
    batch.stats["cbf_file_count"] = len(cbf_files)


# ---------------------------------------------------------------------------
# 6. Mercedes coding enrichment.json
# ---------------------------------------------------------------------------
def _ingest_mercedes_enrichment(
    batch: NormalizedBatch,
    root: Path,
    contexts: dict[str, set[tuple[str, str, str, str]]],
) -> None:
    path = (
        root / "mercedes" / "wp18_deep_hunt" / "mercedes-mcp" / "packages" / "knowledge"
        / "data" / "enrichment.json"
    )
    if not path.exists():
        return
    src = _src_key(root, path)
    data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
    entries = data.get("entries") if isinstance(data, dict) else None
    if not isinstance(entries, dict):
        return
    rows = 0
    for key in sorted(entries):
        entry = entries[key]
        if not isinstance(entry, dict):
            continue
        literal = entry.get("literalMeaning") or ""
        synonyms = entry.get("synonyms") or {}
        matched = sorted(contexts.get(key, set()))
        matched_cbfs = sorted({c[0] for c in matched})
        matched_ecus = sorted({c[1] for c in matched})
        platform = matched_cbfs[0] if matched_cbfs else "mercedes_cbf"
        scope = "enrichment"
        values_json = {
            "format": "mercedes_coding_enrichment",
            "literalMeaning": literal,
            "synonyms": synonyms,
            "enthusiastEffect": entry.get("enthusiastEffect"),
            "confidence": entry.get("confidence"),
            "uncertain": entry.get("uncertain"),
            "source": entry.get("source"),
            "valueGlosses": entry.get("valueGlosses") or [],
        }
        extra = {
            "format": "mercedes_coding_enrichment",
            "entry_key": key,
            "platform": matched_cbfs,
            "ecu": matched_ecus,
            "matched_cbfs": matched_cbfs,
            "matched_ecus": matched_ecus,
            "matched_count": len(matched),
            "matched_contexts": [list(c) for c in matched],
            "enricher_id": data.get("enricherId"),
            "schema_version": data.get("schemaVersion"),
            "literal_meaning": literal,
            "synonyms_en": synonyms.get("en") or [],
            "synonyms_de": synonyms.get("de") or [],
            "synonyms_ru": synonyms.get("ru") or [],
            "confidence": entry.get("confidence"),
            "uncertain": entry.get("uncertain"),
            "source": entry.get("source"),
            "valueGlosses": entry.get("valueGlosses") or [],
        }
        batch.add_row(
            "proxi_coding",
            {
                "kind": "mercedes_coding_enrichment",
                "identifier": key,
                "brand": "mercedes",
                "platform": platform,
                "scope": scope,
                "feature": literal or key,
                "values_json": values_json,
                "notes": literal or None,
                "aliases": [literal] if literal else [],
                "extra": extra,
            },
            source=src,
            license=LIC_MERCEDES_MCP,
            confidence=CONF,
        )
        rows += 1
    batch.add_source(
        src,
        kind="mercedes_coding_enrichment_json",
        title="Mercedes CBF coding enrichment EN/DE/RU",
        license=LIC_MERCEDES_MCP,
        confidence=CONF,
        notes="Paid LLM-enriched coding descriptions from mercedes-mcp (MIT); matched to parsed CBF fragments by content hash.",
        records=rows,
    )
    batch.stats["enrichment_rows"] = rows
    batch.stats["enrichment_matched"] = len(contexts)


# ---------------------------------------------------------------------------
# 7. Decoded CAN datasets
# ---------------------------------------------------------------------------
_MBUX_FILE_INFO = {
    "204/BODY_BUS.txt": ("W204", "BODY_BUS"),
    "204/CHASSIS_BUS.txt": ("W204", "CHASSIS_BUS"),
    "204/HEADUNIT_BUS.txt": ("W204", "HEADUNIT_BUS"),
    "204/POWERTRAIN.txt": ("W204", "POWERTRAIN"),
    "203_b.txt": ("W203", "CAN_B"),
    "203_c.txt": ("W203", "CAN_C"),
    "215_b.txt": ("W215", "CAN_B"),
    "215_c.txt": ("W215", "CAN_C"),
}


def _parse_mbux_file(path: Path) -> list[dict]:
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    frames: list[dict] = []
    section = ""
    cur_frame: dict | None = None
    cur_sig: dict | None = None

    def finish_frame():
        nonlocal cur_frame, cur_sig
        if cur_frame is not None:
            frames.append(cur_frame)
        cur_frame = None
        cur_sig = None

    for lineno, raw in enumerate(lines, 1):
        stripped = raw.strip()
        if not stripped:
            continue
        if not raw[0].isspace():
            section = stripped
            continue
        m = re.match(r"^FRAME\s+([^\s\u200b(]+)", stripped)
        if m:
            idm = re.search(r"\((0[xX][^)]*)\)", stripped)
            finish_frame()
            fid_raw = idm.group(1) if idm else ""
            if re.fullmatch(r"0[xX][0-9A-Fa-f]+", fid_raw):
                fid = f"0x{int(fid_raw, 16):04X}"
            elif fid_raw:
                fid = "0x" + fid_raw[2:].upper()
            else:
                fid = ""
            cur_frame = {
                "frame_id": fid,
                "frame_name": m.group(1),
                "section": section,
                "line": lineno,
                "signals": [],
            }
            continue
        if cur_frame is None:
            continue
        m = re.match(r"^([EBI]):\s*([^,]+?),\s*OFFSET\s+(\d+)\s+LEN\s+(\d+)(.*)$", stripped)
        if m:
            kind, name, off, length, rest = m.groups()
            desc = rest.strip()
            if desc.startswith("-"):
                desc = desc[1:].strip()
            cur_sig = {
                "kind": kind,
                "name": name.strip(),
                "offset": int(off),
                "length": int(length),
                "description": desc,
                "values": [],
            }
            cur_frame["signals"].append(cur_sig)
            continue
        m = re.match(r"^RAW:\s*([^-]+?)\s+-\s*(.*)$", stripped)
        if m and cur_sig is not None:
            val = m.group(1).strip()
            meaning = m.group(2).strip()
            item = {"raw": val, "meaning": meaning}
            if " / " in meaning:
                parts = meaning.split(" / ", 1)
                item["meaning_en"] = parts[0].strip()
                item["meaning_de"] = parts[1].strip()
            cur_sig["values"].append(item)
            continue
    finish_frame()
    return frames


def _ingest_mbux_can(batch: NormalizedBatch, root: Path) -> None:
    base = root / "mercedes" / "mbux-port"
    if not base.is_dir():
        return
    total_frames = 0
    total_lines = 0
    for rel, (model, bus) in sorted(_MBUX_FILE_INFO.items()):
        path = base / rel
        if not path.exists():
            continue
        src = _src_key(root, path)
        frames = _parse_mbux_file(path)
        file_lines = len(path.read_text(encoding="utf-8", errors="replace").splitlines())
        total_lines += file_lines
        scope = f"mbux:{model}:{bus}"
        seen_ids: dict[str, int] = {}
        file_rows = 0
        for fr in frames:
            ident_base = fr["frame_id"]
            cnt = seen_ids.get(ident_base, 0) + 1
            seen_ids[ident_base] = cnt
            ident = ident_base if cnt == 1 else f"{ident_base}:{fr['frame_name']}#{cnt}"
            signals = fr["signals"]
            content_lines = []
            for sig in signals:
                line = f"{sig['kind']}: {sig['name']}, OFFSET {sig['offset']} LEN {sig['length']} - {sig['description']}".rstrip(" -")
                content_lines.append(line)
                for v in sig["values"]:
                    content_lines.append(f"  RAW: {v['raw']} - {v['meaning']}")
            batch.add_row(
                "can_messages",
                {
                    "kind": "mercedes_can_frame",
                    "identifier": ident,
                    "name": fr["frame_name"],
                    "brand": "mercedes",
                    "scope": scope,
                    "bus": bus,
                    "content": "\n".join(content_lines) or None,
                    "vehicle": model,
                    "fields_json": {
                        "format": "mbux_port_decoded_can",
                        "frame_id": fr["frame_id"],
                        "frame_name": fr["frame_name"],
                        "section": fr["section"],
                        "signals": signals,
                    },
                    "extra": {
                        "format": "mbux_port_decoded_can",
                        "file": src,
                        "line": fr["line"],
                        "section": fr["section"],
                        "signal_count": len(signals),
                        "model": model,
                        "bus": bus,
                    },
                },
                source=src,
                license=LIC_MBUX,
                confidence=CONF,
            )
            file_rows += 1
        total_frames += file_rows
        batch.add_source(
            src,
            kind="mbux_decoded_can_txt",
            title=f"MBUX-Port decoded CAN {model} {bus}",
            license=LIC_MBUX,
            confidence=CONF,
            notes="No LICENSE file in mbux-port; README has no explicit license grant.",
            records=file_rows,
        )
    batch.stats["mbux_frames"] = total_frames
    batch.stats["mbux_lines"] = total_lines


_W203_FILE_INFO = {
    "906 CAN B ENGLISH.txt": ("W906", "CAN_B"),
    "w203_w209 CAN B ENGLISH.txt": ("W203_W209", "CAN_B"),
    "w203_w209 CAN C ENGLISH.txt": ("W203_W209", "CAN_C"),
    "w211_w219 CAN B ENGLISH.txt": ("W211_W219", "CAN_B"),
    "w211_w219 CAN C ENGLISH.txt": ("W211_W219", "CAN_C"),
}


def _parse_w203_file(path: Path) -> list[dict]:
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    frames: list[dict] = []
    cur: dict | None = None

    def finish():
        nonlocal cur
        if cur is not None:
            frames.append(cur)
        cur = None

    for lineno, raw in enumerate(lines, 1):
        if raw.startswith("ECU NAME:"):
            finish()
            m = re.match(
                r"ECU NAME:\s*([^,]+?),\s*ID:\s*(0x[0-9A-Fa-f]+)\.\s*MSG COUNT:\s*(\d+)\s*$",
                raw,
            )
            if not m:
                continue
            ecu_name, fid_raw, msg_count = m.groups()
            try:
                fid = f"0x{int(fid_raw, 16):04X}"
            except ValueError:
                fid = fid_raw.upper()
            cur = {
                "frame_id": fid,
                "ecu_name": ecu_name.strip(),
                "msg_count": int(msg_count),
                "line": lineno,
                "signals": [],
            }
            continue
        if cur is not None and "MSG NAME:" in raw:
            rest = raw.split("MSG NAME:", 1)[1].strip()
            m = re.match(
                r"^(.*?)\s+-\s*(.*),\s*OFFSET\s+(\d+),\s*LENGTH\s+(\d+)\s*$",
                rest,
            )
            if not m:
                continue
            sig_name, desc, off, length = m.groups()
            cur["signals"].append({
                "name": sig_name.strip(),
                "description": desc.strip(),
                "offset": int(off),
                "length": int(length),
            })
    finish()
    return frames


def _ingest_w203_can(batch: NormalizedBatch, root: Path) -> None:
    base = root / "mercedes" / "w203-canbus" / "DAT_TRANSLATOR" / "DECODED"
    if not base.is_dir():
        return
    total_frames = 0
    for rel, (model, bus) in sorted(_W203_FILE_INFO.items()):
        path = base / rel
        if not path.exists():
            continue
        src = _src_key(root, path)
        frames = _parse_w203_file(path)
        slug = path.stem.replace(" ENGLISH", "").replace(" ", "_").lower()
        scope = f"w203can:{slug}:{bus}"
        seen_ids: dict[str, int] = {}
        file_rows = 0
        for fr in frames:
            base_id = fr["frame_id"]
            cnt = seen_ids.get(base_id, 0) + 1
            seen_ids[base_id] = cnt
            ident = base_id if cnt == 1 else f"{base_id}:{fr['ecu_name']}#{cnt}"
            signals = fr["signals"]
            content_lines = [
                f"MSG NAME: {s['name']} - {s['description']}, OFFSET {s['offset']}, LENGTH {s['length']}"
                for s in signals
            ]
            batch.add_row(
                "can_messages",
                {
                    "kind": "mercedes_can_frame",
                    "identifier": ident,
                    "name": fr["ecu_name"],
                    "brand": "mercedes",
                    "scope": scope,
                    "bus": bus,
                    "content": "\n".join(content_lines) or None,
                    "vehicle": model,
                    "fields_json": {
                        "format": "w203_canbus_decoded_can",
                        "frame_id": fr["frame_id"],
                        "ecu_name": fr["ecu_name"],
                        "declared_msg_count": fr["msg_count"],
                        "signals": signals,
                    },
                    "extra": {
                        "format": "w203_canbus_decoded_can",
                        "file": src,
                        "line": fr["line"],
                        "signal_count": len(signals),
                        "model": model,
                        "bus": bus,
                    },
                },
                source=src,
                license=LIC_W203,
                confidence=CONF,
            )
            file_rows += 1
        total_frames += file_rows
        batch.add_source(
            src,
            kind="w203_decoded_can_txt",
            title=f"W203-canbus decoded CAN {model} {bus}",
            license=LIC_W203,
            confidence=CONF,
            notes="English decoded CAN tables from w203-canbus (MIT, Ashcon Mohseninia).",
            records=file_rows,
        )
    batch.stats["w203_frames"] = total_frames


def _ingest_vs30_dbc(batch: NormalizedBatch, root: Path) -> None:
    path = root / "mercedes" / "wp18_deep_hunt" / "vs30-dbc" / "vs30_canb_psm.dbc"
    if not path.exists():
        return
    src = _src_key(root, path)
    text = path.read_text(encoding="utf-8", errors="replace")
    messages: list[dict] = []
    msg_by_id: dict[int, dict] = {}
    sig_by_key: dict[tuple[int, str], dict] = {}
    signal_comments: list[tuple[int, str, str]] = []
    cur: dict | None = None
    for raw in text.splitlines():
        line = raw.strip()
        if not line:
            continue
        m = re.match(r"^BO_\s+(\d+)\s+(\w+)\s*:\s*(\d+)\s+(\S+)", line)
        if m:
            mid = int(m.group(1))
            cur = {
                "id": mid,
                "id_hex": f"0x{mid:03X}",
                "name": m.group(2),
                "dlc": int(m.group(3)),
                "transmitter": m.group(4),
                "signals": [],
                "comment": None,
            }
            messages.append(cur)
            msg_by_id[mid] = cur
            continue
        m = re.match(
            r"^SG_\s+(\w+)(?:\s+\S+)?\s*:\s*(\d+)\|(\d+)@(\d)([+-])\s*"
            r"\(([^,]+),([^)]+)\)\s*\[([^|]+)\|([^\]]+)\]\s*\"([^\"]*)\"\s*(.*)$",
            line,
        )
        if m and cur is not None:
            sig = {
                "name": m.group(1),
                "start_bit": int(m.group(2)),
                "length": int(m.group(3)),
                "byte_order": "little_endian" if m.group(4) == "1" else "big_endian",
                "signed": m.group(5) == "-",
                "factor": float(m.group(6)),
                "offset": float(m.group(7)),
                "min": float(m.group(8)),
                "max": float(m.group(9)),
                "unit": m.group(10),
                "receivers": [r.strip() for r in m.group(11).split(",") if r.strip() and r.strip() != "Vector__XXX"],
                "comment": None,
                "values": {},
            }
            cur["signals"].append(sig)
            sig_by_key[(cur["id"], sig["name"])] = sig
            continue
        m = re.match(r"^CM_\s+BO_\s+(\d+)\s+\"(.*)\"\s*;", line)
        if m:
            mid = int(m.group(1))
            if mid in msg_by_id:
                msg_by_id[mid]["comment"] = m.group(2)
            continue
        m = re.match(r"^CM_\s+SG_\s+(\d+)\s+(\w+)\s+\"(.*)\"\s*;", line)
        if m:
            key = (int(m.group(1)), m.group(2))
            if key in sig_by_key:
                sig_by_key[key]["comment"] = m.group(3)
            signal_comments.append((int(m.group(1)), m.group(2), m.group(3)))
            continue
        m = re.match(r"^VAL_\s+(\d+)\s+(\w+)\s+(.*?)\s*;", line)
        if m:
            key = (int(m.group(1)), m.group(2))
            if key in sig_by_key:
                vals = {}
                for vm in re.finditer(r"(\d+)\s+\"([^\"]*)\"", m.group(3)):
                    vals[vm.group(1)] = vm.group(2)
                sig_by_key[key]["values"] = vals
    msg_rows = 0
    sig_rows = 0
    defined_sig_rows = 0
    for msg in messages:
        fields = {
            "format": "vs30_dbc",
            "id_dec": msg["id"],
            "id_hex": msg["id_hex"],
            "transmitter": msg["transmitter"],
            "signals": msg["signals"],
        }
        batch.add_row(
            "can_messages",
            {
                "kind": "dbc_message",
                "identifier": msg["id_hex"],
                "name": msg["name"],
                "brand": "mercedes",
                "scope": "vs30",
                "bus": "CAN_B",
                "dlc": str(msg["dlc"]),
                "content": msg["comment"],
                "vehicle": "Sprinter VS30 (W907/W910)",
                "fields_json": fields,
                "extra": {
                    "format": "vs30_dbc",
                    "source_file": path.name,
                    "signal_count": len(msg["signals"]),
                },
            },
            source=src,
            license=LIC_VS30,
            confidence=CONF,
        )
        msg_rows += 1
        for sig in msg["signals"]:
            ident = f"{msg['id_hex']}:{sig['name']}"
            batch.add_row(
                "can_messages",
                {
                    "kind": "dbc_signal",
                    "identifier": ident,
                    "name": sig["name"],
                    "brand": "mercedes",
                    "scope": "vs30",
                    "bus": "CAN_B",
                    "content": sig["comment"],
                    "vehicle": "Sprinter VS30 (W907/W910)",
                    "fields_json": {
                        "format": "vs30_dbc_signal",
                        "message_id_dec": msg["id"],
                        "message_id_hex": msg["id_hex"],
                        "message_name": msg["name"],
                        "start_bit": sig["start_bit"],
                        "length": sig["length"],
                        "byte_order": sig["byte_order"],
                        "signed": sig["signed"],
                        "factor": sig["factor"],
                        "offset": sig["offset"],
                        "min": sig["min"],
                        "max": sig["max"],
                        "unit": sig["unit"],
                        "receivers": sig["receivers"],
                        "values": sig["values"],
                    },
                    "extra": {
                        "format": "vs30_dbc_signal",
                        "record_type": "signal_definition",
                        "source_file": path.name,
                    },
                },
                source=src,
                license=LIC_VS30,
                confidence=CONF,
            )
            sig_rows += 1
            defined_sig_rows += 1
    # CM_ SG_ annotations are signal-scoped DBC records (the file's ` SG_ ` lines =
    # 42 signal definitions + 19 comment annotations = 61).  Keep comments searchable as
    # dbc_signal records with record_type=signal_comment (never fabricating new signals).
    for mid, sname, comment in signal_comments:
        msg = msg_by_id.get(mid)
        id_hex = msg["id_hex"] if msg else f"0x{mid:03X}"
        ident = f"{id_hex}:{sname}:comment"
        batch.add_row(
            "can_messages",
            {
                "kind": "dbc_signal",
                "identifier": ident,
                "name": sname,
                "brand": "mercedes",
                "scope": "vs30",
                "bus": "CAN_B",
                "content": comment,
                "vehicle": "Sprinter VS30 (W907/W910)",
                "fields_json": {
                    "format": "vs30_dbc_signal_comment",
                    "message_id_dec": mid,
                    "message_id_hex": id_hex,
                    "message_name": msg["name"] if msg else None,
                    "signal_name": sname,
                    "comment": comment,
                    "record_type": "signal_comment",
                },
                "extra": {
                    "format": "vs30_dbc_signal_comment",
                    "record_type": "signal_comment",
                    "source_file": path.name,
                },
            },
            source=src,
            license=LIC_VS30,
            confidence=CONF,
        )
        sig_rows += 1
    batch.add_source(
        src,
        kind="dbc_file",
        title="Mercedes Sprinter VS30 CAN-B PSM DBC",
        license=LIC_VS30,
        confidence=CONF,
        notes="No LICENSE file in vs30-dbc; README has no explicit license grant (default unspecified).",
        records=msg_rows + sig_rows,
    )
    batch.stats["vs30_dbc_messages"] = msg_rows
    batch.stats["vs30_dbc_defined_signals"] = defined_sig_rows
    batch.stats["vs30_dbc_signal_comments"] = len(signal_comments)
    batch.stats["vs30_dbc_signals"] = sig_rows


# ---------------------------------------------------------------------------
# 8. W246, MBLink, Sprinter, W212
# ---------------------------------------------------------------------------
def _ingest_w246(batch: NormalizedBatch, root: Path) -> None:
    base = root / "mercedes" / "w246"
    if not base.is_dir():
        return
    total = 0

    # dids.csv -> mercedes_w246_did
    path = base / "data" / "dids.csv"
    if path.exists():
        src = _src_key(root, path)
        n = 0
        text = path.read_text(encoding="utf-8", errors="replace")
        for row in csv.DictReader(text.splitlines()):
            did = str(row.get("did") or "").strip().upper()
            if not did:
                continue
            batch.add_row(
                "dids_pids",
                {
                    "kind": "mercedes_w246_did",
                    "identifier": did,
                    "name": row.get("name") or did,
                    "description": row.get("notes") or None,
                    "brand": "mercedes",
                    "scope": "w246",
                    "header": "0x7E0",
                    "ecu": "SID307/SID310 (OM607)",
                    "unit": row.get("unit") or None,
                    "formula": row.get("formula") or None,
                    "extra": {
                        "format": "mercedes_w246_dids_csv",
                        "did": did,
                        "category": row.get("category"),
                        "confidence": row.get("confidence"),
                        "source": row.get("source"),
                        "notes": row.get("notes"),
                    },
                },
                source=src,
                license=LIC_W246,
                confidence=CONF,
            )
            n += 1
            total += 1
        batch.add_source(
            src,
            kind="csv_dids",
            title="W246 OM607 UDS DID catalog",
            license=LIC_W246,
            confidence=CONF,
            notes="w246 LICENSE MIT.",
            records=n,
        )

    # torque_pro_w246.csv
    path = base / "data" / "torque_pro_w246.csv"
    if path.exists():
        src = _src_key(root, path)
        n = 0
        text = path.read_text(encoding="utf-8-sig", errors="replace")
        for row in csv.DictReader(text.splitlines()):
            short = str(row.get("ShortName") or "").strip()
            mode_pid = str(row.get("ModeAndPID") or "").strip()
            if not short and not mode_pid:
                continue
            ident = mode_pid or short
            did = ident[2:] if len(ident) > 2 and ident.upper().startswith("22") else ident
            batch.add_row(
                "dids_pids",
                {
                    "kind": "mercedes_w246_torque_pid",
                    "identifier": ident,
                    "name": row.get("Name") or short or ident,
                    "description": row.get("ShortName") or None,
                    "brand": "mercedes",
                    "scope": "w246",
                    "header": row.get("OBD Header") or "0x7E0",
                    "formula": row.get("Equation") or None,
                    "min_value": row.get("Min Value") or None,
                    "max_value": row.get("Max Value") or None,
                    "unit": row.get("Units") or None,
                    "aliases": [did] if did and did != ident else [],
                    "extra": {
                        "format": "mercedes_w246_torque_pro_csv",
                        "short_name": short,
                        "mode_and_pid": mode_pid,
                        "did": did,
                    },
                },
                source=src,
                license=LIC_W246,
                confidence=CONF,
            )
            n += 1
            total += 1
        batch.add_source(
            src,
            kind="torque_pro_csv",
            title="W246 Torque Pro PIDs",
            license=LIC_W246,
            confidence=CONF,
            records=n,
        )

    # sensor-map.md -> W246 DIDs
    path = base / "docs" / "sensor-map.md"
    if path.exists():
        src = _src_key(root, path)
        n = 0
        seen_dids: set[str] = set()
        for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
            if not line.startswith("|"):
                continue
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            if len(cells) < 5:
                continue
            m = re.match(r"^`([0-9A-Fa-f]{4})`$", cells[0])
            if not m:
                continue
            did = m.group(1).upper()
            ident = did
            if ident in seen_dids:
                k = 2
                while f"{did}#{k}" in seen_dids:
                    k += 1
                ident = f"{did}#{k}"
            seen_dids.add(ident)
            conf = cells[4].replace("**", "").strip() if len(cells) > 4 else None
            batch.add_row(
                "dids_pids",
                {
                    "kind": "mercedes_w246_sensor_map",
                    "identifier": ident,
                    "name": cells[1],
                    "description": cells[6] if len(cells) > 6 else None,
                    "brand": "mercedes",
                    "scope": "w246",
                    "header": "0x7E0",
                    "ecu": "SID307/SID310 (OM607)",
                    "formula": cells[2].strip("`") if len(cells) > 2 else None,
                    "unit": cells[3] if len(cells) > 3 else None,
                    "aliases": [did] if ident != did else [],
                    "extra": {
                        "format": "mercedes_w246_sensor_map_md",
                        "did": did,
                        "confidence": conf,
                        "evidence_source": cells[5] if len(cells) > 5 else None,
                        "notes": cells[6] if len(cells) > 6 else None,
                    },
                },
                source=src,
                license=LIC_W246,
                confidence=CONF,
            )
            n += 1
            total += 1
        batch.add_source(
            src,
            kind="markdown_sensor_map",
            title="W246 OM607 sensor map (DIDs)",
            license=LIC_W246,
            confidence=CONF,
            records=n,
        )

    # fault-codes.md -> dtcs
    path = base / "docs" / "fault-codes.md"
    if path.exists():
        src = _src_key(root, path)
        n = 0
        seen_codes: set[str] = set()
        for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
            if not line.startswith("|"):
                continue
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            if len(cells) < 2:
                continue
            codes = re.findall(r"\b[PBCU][0-9A-Fa-f]{4}\b", cells[0])
            if not codes:
                continue
            meaning = cells[1]
            for raw_code in codes:
                code = _canon_code(raw_code)
                if not code or code in seen_codes:
                    continue
                seen_codes.add(code)
                aliases = [c for c in codes if _canon_code(c) != code]
                batch.add_row(
                    "dtcs",
                    {
                        "code": code,
                        "brand": "mercedes",
                        "scope": "w246_om607",
                        "title": meaning,
                        "description": meaning,
                        "aliases": aliases,
                        "extra": {
                            "format": "mercedes_w246_fault_codes_md",
                            "source_file": src,
                            "table_row": cells,
                        },
                    },
                    source=src,
                    license=LIC_W246,
                    confidence=CONF,
                )
                n += 1
                total += 1
        batch.add_source(
            src,
            kind="markdown_fault_codes",
            title="W246 OM607 fault codes",
            license=LIC_W246,
            confidence=CONF,
            records=n,
        )
    batch.stats["w246_rows"] = total


def _ingest_mblink(batch: NormalizedBatch, root: Path) -> None:
    base = root / "mercedes" / "mblink"
    if not base.is_dir():
        return
    total = 0
    path = base / "data" / "mercedes" / "did-lab.json"
    if path.exists():
        src = _src_key(root, path)
        data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
        entries = data.get("entries") if isinstance(data, dict) else []
        n = 0
        for entry in entries or []:
            if not isinstance(entry, dict):
                continue
            stable = entry.get("stable_key") or ""
            did = entry.get("did")
            ident = str(did or stable or f"entry_{n}")
            factor = entry.get("factor")
            offset = entry.get("offset")
            formula = None
            if factor is not None or offset is not None:
                formula = f"raw * {factor if factor is not None else 1} + {offset if offset is not None else 0}"
            batch.add_row(
                "dids_pids",
                {
                    "kind": "mercedes_mblink_did",
                    "identifier": ident.upper() if str(ident).lower().startswith("0x") else ident,
                    "name": entry.get("name") or ident,
                    "description": entry.get("source") or entry.get("status") or None,
                    "brand": "mercedes",
                    "scope": "mblink_did_lab",
                    "header": entry.get("service"),
                    "formula": formula,
                    "unit": entry.get("unit"),
                    "aliases": [stable] if stable and stable != ident else [],
                    "extra": {
                        "format": "mercedes_mblink_did_lab",
                        **entry,
                        "policy": data.get("policy") if isinstance(data, dict) else None,
                    },
                },
                source=src,
                license=LIC_MBLINK,
                confidence=CONF,
            )
            n += 1
            total += 1
        batch.add_source(
            src,
            kind="mblink_did_lab_json",
            title="MBLink Mercedes DID lab catalog",
            license=LIC_MBLINK,
            confidence=CONF,
            notes="mblink LICENSE GPL-3.0.",
            records=n,
        )

    path = base / "data" / "mercedes" / "mbsdk-signal-catalog.json"
    if path.exists():
        src = _src_key(root, path)
        data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
        entries = data.get("entries") if isinstance(data, dict) else []
        n = 0
        for entry in entries or []:
            if not isinstance(entry, dict):
                continue
            stable = str(entry.get("stable_key") or entry.get("backend_key") or f"entry_{n}")
            batch.add_row(
                "dids_pids",
                {
                    "kind": "mercedes_mblink_did",
                    "identifier": stable,
                    "name": entry.get("name") or stable,
                    "description": entry.get("applicability") or entry.get("unit_family") or None,
                    "brand": "mercedes",
                    "scope": "mblink_sdk_catalog",
                    "header": "backend",
                    "aliases": [str(entry.get("backend_key"))] if entry.get("backend_key") else [],
                    "extra": {
                        "format": "mercedes_mblink_mbsdk_signal_catalog",
                        **entry,
                        "source_meta": data.get("source") if isinstance(data, dict) else None,
                    },
                },
                source=src,
                license=LIC_MBLINK,
                confidence=CONF,
            )
            n += 1
            total += 1
        batch.add_source(
            src,
            kind="mblink_mbsdk_signal_catalog_json",
            title="MBLink MBSDK backend semantic signal catalog",
            license=LIC_MBLINK,
            confidence=CONF,
            records=n,
        )
    batch.stats["mblink_rows"] = total


def _ingest_sprinter(batch: NormalizedBatch, root: Path) -> None:
    path = (
        root / "mercedes" / "sprinter" / "ttarlov-gauge" / "core" / "protocol" / "src"
        / "main" / "kotlin" / "com" / "revel" / "obdgauge" / "protocol"
        / "MercedesPidRegistry.kt"
    )
    if not path.exists():
        return
    src = _src_key(root, path)
    text = path.read_text(encoding="utf-8", errors="replace")
    m = re.search(r"val\s+TRANS_TEMP_CODE\s*:\s*XGaugeCode\s*=\s*XGaugeCode\((.*?)\)", text, re.S)
    fields: dict[str, str] = {}
    if m:
        for fm in re.finditer(r"(\w+)\s*=\s*\"([^\"]*)\"", m.group(1)):
            fields[fm.group(1)] = fm.group(2)
    m2 = re.search(r"val\s+transTemp\s*:\s*Mode22PidSpec\s*=\s*spec\(\s*PidIds\.(\w+)\s*,\s*\"([^\"]*)\"", text)
    pid_id = m2.group(1) if m2 else "TRANS_TEMP"
    label = m2.group(2) if m2 else "Trans"
    txd = fields.get("txd", "")
    can_id = txd[2:5] if len(txd) >= 5 else txd[:3]
    req_bytes = txd[5:] if len(txd) > 5 else ""
    request_mode = req_bytes[:2].upper() if len(req_bytes) >= 2 else ""
    request_ident = req_bytes[2:].upper() if len(req_bytes) > 2 else ""
    rxf = fields.get("rxf", "")
    rxd = fields.get("rxd", "")
    mth = fields.get("mth", "")
    rows = 0
    if req_bytes:
        ident = request_ident or request_mode
        batch.add_row(
            "dids_pids",
            {
                "kind": "mercedes_sprinter_pid",
                "identifier": ident.upper(),
                "name": "Transmission fluid temperature (722.6 7G-Tronic)",
                "description": "KWP2000 readDataByLocalIdentifier 0x21 0x30 via ECU 0x7E1 -> 0x7E9; published degC = raw - 50 (retired X-Gauge trans channel per OBD-55; TcuRecordRegistry owns transTemp)",
                "brand": "mercedes",
                "scope": "sprinter_w906_om642_7226",
                "header": f"0x{can_id}" if can_id else "0x7E1",
                "ecu": "722.6 transmission controller (7E1)",
                "unit": "degC",
                "formula": "raw - 50",
                "min_value": "-50",
                "max_value": "205",
                "aliases": [f"{request_mode} {request_ident}".strip(), str(pid_id)],
                "extra": {
                    "format": "mercedes_sprinter_kotlin_pid_registry",
                    "pid_id": pid_id,
                    "label": label,
                    "x_gauge": {"name": fields.get("name"), "txd": txd, "rxf": rxf, "rxd": rxd, "mth": mth},
                    "can_id": can_id,
                    "request_bytes": req_bytes,
                    "request_mode": f"0x{request_mode}" if request_mode else None,
                    "request_ident": f"0x{request_ident}" if request_ident else None,
                    "response_header": f"0x{int(can_id, 16) + 8:03X}" if can_id and re.fullmatch(r"[0-9A-Fa-f]+", can_id) else None,
                    "data_byte_index": 0,
                    "data_byte_count": 1,
                    "verified": False,
                    "source_note": "Kotlin registry marks verified=false; unit normalized to degC by app's XGaugeDecode.celsiusOffset.",
                },
            },
            source=src,
            license=LIC_SPRINTER_KT,
            confidence=CONF,
        )
        rows += 1
    batch.add_source(
        src,
        kind="kotlin_pid_registry",
        title="Sprinter W906 MercedesPidRegistry.kt",
        license=LIC_SPRINTER_KT,
        confidence=CONF,
        notes="ttarlov-gauge LICENSE MIT.",
        records=rows,
    )
    batch.stats["sprinter_rows"] = rows


def _ingest_w212_coding(batch: NormalizedBatch, root: Path) -> None:
    path = root / "mercedes" / "wp18_deep_hunt" / "mercedes-w212-coding" / "README.md"
    if not path.exists():
        return
    src = _src_key(root, path)
    rows = 0
    seen: set[tuple] = set()
    for lineno, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
        if not line.startswith("|"):
            continue
        cells = [c.strip() for c in line.strip().strip("|").split("|")]
        if len(cells) != 5:
            continue
        if cells[0] in ("Fitur",) or set(cells[0]) <= set("-: "):
            continue
        fitur, modul, domain_param, nilai, ket = cells
        if "->" in domain_param:
            domain, param = [x.strip().strip("`*") for x in domain_param.split("->", 1)]
        else:
            domain, param = domain_param.strip("`*"), ""
        module = modul.replace("`", "").replace("**", "").strip()
        feature_name = fitur.replace("**", "").strip()
        new_value = nilai.replace("`", "").strip()
        description = ket.strip()
        ident = f"{module}:{domain}:{param or feature_name}".strip(":")
        k = ("mercedes_w212_coding", ident, "W212", "w212_coding_readme")
        if k in seen:
            n = 2
            while ("mercedes_w212_coding", f"{ident}#{n}", "W212", "w212_coding_readme") in seen:
                n += 1
            ident = f"{ident}#{n}"
            k = ("mercedes_w212_coding", ident, "W212", "w212_coding_readme")
        seen.add(k)
        batch.add_row(
            "proxi_coding",
            {
                "kind": "mercedes_w212_coding",
                "identifier": ident,
                "brand": "mercedes",
                "platform": "W212",
                "scope": "w212_coding_readme",
                "feature": f"{module} {param or feature_name}".strip(),
                "values_json": {
                    "format": "mercedes_w212_coding_readme",
                    "feature": feature_name,
                    "module": module,
                    "domain": domain,
                    "parameter": param,
                    "new_value": new_value,
                    "description": description,
                    "row": cells,
                },
                "notes": description,
                "aliases": [x for x in (module, domain, param, feature_name) if x],
                "extra": {
                    "format": "mercedes_w212_coding_readme",
                    "source_file": src,
                    "line": lineno,
                },
            },
            source=src,
            license=LIC_W212,
            confidence=CONF,
        )
        rows += 1
    batch.add_source(
        src,
        kind="markdown_variant_coding_table",
        title="Mercedes W212 variant coding table",
        license=LIC_W212,
        confidence=CONF,
        notes="mercedes-w212-coding LICENSE MIT.",
        records=rows,
    )
    batch.stats["w212_coding_rows"] = rows


# ---------------------------------------------------------------------------
# Main ingest
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch("bmw_mb")

    _ingest_bmw_sqlite(batch, root)
    _ingest_bmw_pids(batch, root)
    _ingest_bimmercode(batch, root)
    _ingest_nbtevo_signals(batch, root)

    enrichment_contexts: dict[str, set[tuple[str, str, str, str]]] = {}
    _ingest_mercedes_cbf(batch, root, enrichment_contexts)
    _ingest_mercedes_enrichment(batch, root, enrichment_contexts)
    _ingest_mbux_can(batch, root)
    _ingest_w203_can(batch, root)
    _ingest_vs30_dbc(batch, root)
    _ingest_w246(batch, root)
    _ingest_mblink(batch, root)
    _ingest_sprinter(batch, root)
    _ingest_w212_coding(batch, root)

    return batch


# ---------------------------------------------------------------------------
# Selftest
# ---------------------------------------------------------------------------
def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows
    ecus = rows["ecus"]
    dids = rows["dids_pids"]
    proxi = rows["proxi_coding"]
    dtcs = rows["dtcs"]
    can = rows["can_messages"]

    def count_where(table_rows, **conds) -> int:
        out = 0
        for r in table_rows:
            ok = True
            for k, v in conds.items():
                val = r.get(k)
                if isinstance(v, (tuple, list, set)):
                    if val not in v:
                        ok = False
                        break
                elif callable(v):
                    if not v(val):
                        ok = False
                        break
                elif val != v:
                    ok = False
                    break
            if ok:
                out += 1
        return out

    bmw_ecus = count_where(ecus, kind="bmw_ecu", brand="bmw")
    bmw_dids = count_where(dids, kind="bmw_did", brand="bmw")
    bmw_fdl = count_where(proxi, kind="bmw_fdl_code", brand="bmw")
    bmw_en_dtcs = count_where(dtcs, brand="bmw", scope="en")
    bmw_en_unique = len({r.get("code") for r in dtcs if r.get("brand") == "bmw" and r.get("scope") == "en"})
    bmw_all_sqlite_dtcs = count_where(dtcs, brand="bmw", scope=("en", "de", "unknown"))
    bmw_pids = count_where(dids, kind="bmw_pid", brand="bmw")
    bimmer_dtcs = count_where(dtcs, brand="bmw", scope="bimmercode")

    cbf_cache_dir = Path(data_root) / "mercedes" / "cbf_parsed"
    cache_files = sorted(cbf_cache_dir.glob("*.json")) if cbf_cache_dir.is_dir() else []
    cbf_ecus = count_where(ecus, kind="mercedes_cbf_ecu")
    cbf_services = count_where(dids, kind="mercedes_cbf_service")
    cbf_dids = count_where(dids, kind="mercedes_cbf_did")
    cbf_dids_total = cbf_services + cbf_dids
    cbf_dtcs = count_where(dtcs, brand="mercedes", scope=lambda s: isinstance(s, str) and s.startswith("mercedes_cbf:"))
    cbf_coding = count_where(proxi, kind="mercedes_cbf_coding")
    cbf_rows_total = cbf_ecus + cbf_dids_total + cbf_dtcs + cbf_coding

    enrichment_rows = count_where(proxi, kind="mercedes_coding_enrichment", brand="mercedes")
    mbux_frames = count_where(can, kind="mercedes_can_frame", brand="mercedes",
                              source=lambda s: isinstance(s, str) and "mbux-port" in s)
    w203_frames = count_where(can, kind="mercedes_can_frame", brand="mercedes",
                              source=lambda s: isinstance(s, str) and "w203-canbus" in s)
    vs30_msgs = count_where(can, kind="dbc_message", brand="mercedes",
                            source=lambda s: isinstance(s, str) and "vs30-dbc" in s)
    vs30_sigs = count_where(can, kind="dbc_signal", brand="mercedes",
                            source=lambda s: isinstance(s, str) and "vs30-dbc" in s)
    w246_rows = sum(1 for t in ("dids_pids", "dtcs") for r in rows[t]
                    if isinstance(r.get("source"), str) and "mercedes/w246/" in r["source"])
    mblink_rows = sum(1 for r in rows["dids_pids"]
                      if isinstance(r.get("source"), str) and "mercedes/mblink/" in r["source"])
    sprinter_rows = sum(1 for r in rows["dids_pids"]
                        if isinstance(r.get("source"), str) and "mercedes/sprinter/" in r["source"])

    # ---- print detailed breakdown --------------------------------------
    print("BMW / Mercedes bmw_mb selftest breakdown:")
    print(f"  bmw_ecu={bmw_ecus} bmw_did={bmw_dids} bmw_fdl_code={bmw_fdl} "
          f"bmw_dtc_en={bmw_en_dtcs} (unique={bmw_en_unique}) bmw_dtc_sqlite_total={bmw_all_sqlite_dtcs} "
          f"bmw_pid={bmw_pids} bimmercode_dtc={bimmer_dtcs}")
    print(f"  cbf_cache_files={len(cache_files)} cbf_ecus={cbf_ecus} cbf_services={cbf_services} "
          f"cbf_dids={cbf_dids} cbf_dtcs={cbf_dtcs} cbf_coding={cbf_coding} cbf_rows_total={cbf_rows_total}")
    print(f"  enrichment={enrichment_rows} mbux_frames={mbux_frames} w203_frames={w203_frames} "
          f"vs30_messages={vs30_msgs} vs30_signals={vs30_sigs} "
          f"(defined={batch.stats.get('vs30_dbc_defined_signals')} "
          f"comments={batch.stats.get('vs30_dbc_signal_comments')}) "
          f"w246_rows={w246_rows} mblink_rows={mblink_rows} sprinter_rows={sprinter_rows}")
    per_file = batch.stats.get("cbf_per_file") or {}
    if per_file:
        print("Per-CBF parsed summary:")
        print("  CBF            ecus var svc  dids dtc  dom  frag  rows cacheB warn")
        for stem in sorted(per_file):
            d = per_file[stem]
            print(
                f"  {stem:<14} {d['ecus']:>4} {d['variants']:>3} {d['services']:>4} "
                f"{d['dids']:>5} {d['dtcs']:>4} {d['coding_domains']:>4} {d['coding_fragments']:>5} "
                f"{d['rows']:>5} {d['cache_bytes']:>6} {d['warnings']:>4}"
            )

    # ---- assertions ----------------------------------------------------
    assert bmw_ecus >= 3083, f"bmw ecus {bmw_ecus} < 3083"
    assert bmw_dids >= 7683, f"bmw dids {bmw_dids} < 7683"
    assert bmw_fdl >= 2674, f"bmw fdl {bmw_fdl} < 2674"
    assert bmw_en_unique >= 40000, f"bmw English unique DTCs {bmw_en_unique} < 40000"
    assert bmw_pids >= 1996, f"bmw pids {bmw_pids} < 1996"
    assert bimmer_dtcs >= 9876, f"bimmercode dtcs {bimmer_dtcs} < 9876"
    assert len(cache_files) == 21, f"cbf cache files {len(cache_files)} != 21"
    cbf_dir = Path(data_root) / "mercedes" / "wp18_deep_hunt" / "mercedes-mcp" / "cbf"
    expected_stems = sorted(p.stem for p in cbf_dir.iterdir() if p.is_file() and p.suffix.lower() == ".cbf")
    actual_stems = sorted(p.stem for p in cache_files)
    assert actual_stems == expected_stems, f"cbf cache stems mismatch: {actual_stems} != {expected_stems}"
    assert cbf_ecus > 0 and cbf_dids_total > 0 and cbf_dtcs > 0 and cbf_coding > 0, (
        f"cbf rows missing: ecus={cbf_ecus} dids={cbf_dids_total} dtcs={cbf_dtcs} coding={cbf_coding}"
    )
    assert len(per_file) == 21, f"per_file CBF count {len(per_file)} != 21"
    for stem, d in per_file.items():
        assert d["rows"] > 0, f"cbf {stem} produced 0 rows"
    assert enrichment_rows >= 4546, f"enrichment rows {enrichment_rows} < 4546"
    assert mbux_frames >= 1931, f"mbux frames {mbux_frames} < 1931"
    assert w203_frames >= 985, f"w203 frames {w203_frames} < 985"
    assert vs30_msgs >= 21, f"vs30 messages {vs30_msgs} < 21"
    assert vs30_sigs >= 61, f"vs30 signals {vs30_sigs} < 61"
    assert w246_rows > 0, "w246 rows == 0"
    assert mblink_rows > 0, "mblink rows == 0"
    assert sprinter_rows > 0, "sprinter rows == 0"
    for table, table_rows in rows.items():
        for r in table_rows:
            assert r.get("source") and str(r["source"]).startswith("data/"), (
                f"{table} bad source: {r.get('source')!r}"
            )
            assert r.get("license"), f"{table} empty license"
            assert r.get("vehicle_verified") == 0
            assert r.get("confidence") == "imported_unverified", (
                f"{table} unexpected confidence {r.get('confidence')!r}"
            )
    print("bmw_mb.selftest assertions OK")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="BMW/Mercedes WP18-B ingestor")
    parser.add_argument("--selftest", action="store_true", help="ingest real local data and assert thresholds")
    parser.add_argument("--json", action="store_true", help="print batch counts as JSON (non-selftest)")
    args = parser.parse_args(argv)
    if args.selftest:
        return selftest_cli(ingest, "bmw_mb", _selftest_checks)
    batch = ingest()
    if args.json:
        print(json.dumps({
            "counts": batch.counts(),
            "sources": len(batch.sources),
            "stats": batch.stats,
        }, ensure_ascii=False, indent=2, default=str))
    else:
        print(batch.summary())
    return 0


if __name__ == "__main__":
    sys.exit(main())
