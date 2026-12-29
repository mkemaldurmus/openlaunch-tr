#!/usr/bin/env python3
"""WP34 ingestor: Fiat PROXI, Opel GMLAN/PSA routines, VAG KWP/DTC,
and HKMC gds4all decoding.

Reads only local, gitignored files under ``data/staged/wp34_*`` and emits
normalized rows into the unified SQLite tables via :class:`NormalizedBatch`.
Every row keeps ``source``, ``license``, ``confidence``, ``tier`` and
``vehicle_verified=0``.

Strict safety/licence notes:
* Smart69 Seat/Skoda DTC lists are all-rights-reserved/unlicensed and are
  intentionally NOT imported here (quarantined in file_ledger instead).
* All rows are reference-only; no real vehicle/bench verification is claimed.
* Never touches the network or modifies upstream ``data/`` bytes.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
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

MODULE = "wp34_ingest"
CONF = "imported_unverified"

# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------
def _rel(data_root: Path, path: Path) -> str:
    try:
        return "data/" + path.resolve().relative_to(Path(data_root).resolve()).as_posix()
    except Exception:
        try:
            return "data/" + path.relative_to(data_root).as_posix()
        except Exception:
            return "data/" + path.name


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


def _orig_conf(value: Any) -> str | None:
    if value is None:
        return None
    s = str(value).strip()
    return s or None


def _canon_conf(value: Any, default: str = CONF) -> str:
    """Map a research confidence string into the allowed SQLite enum."""
    if value is None:
        return default
    raw = str(value).strip()
    if raw in ALLOWED_CONFIDENCE:
        return raw
    low = raw.lower()
    if "multi_source" in low:
        return "multi_source_confirmed"
    if "oem_manual" in low:
        return "oem_manual"
    if "forum" in low or "community" in low or "public_web" in low:
        return "forum_reported"
    return default


def _slug(text: Any, limit: int = 64) -> str:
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
    first = s.split("/")[0].strip()
    try:
        return int(first, 0)
    except ValueError:
        try:
            return int(first, 16)
        except ValueError:
            return None


def _source(
    batch: NormalizedBatch,
    src: str,
    kind: str,
    title: str,
    lic: str,
    records: int,
    *,
    confidence: str = CONF,
    tier: str = "wp34",
    url: str | None = None,
    notes: str | None = None,
) -> None:
    if records > 0:
        batch.add_source(
            src,
            kind=kind,
            title=title,
            license=lic,
            confidence=confidence if confidence in ALLOWED_CONFIDENCE else CONF,
            tier=tier,
            url=url,
            notes=notes,
            records=records,
        )


def _extra(record: dict, keep: list[str] | None = None, **add: Any) -> dict:
    if keep is None:
        out = {k: v for k, v in record.items() if v is not None}
    else:
        out = {k: record.get(k) for k in keep if record.get(k) is not None}
    out["vehicle_verified"] = False
    out.update({k: v for k, v in add.items() if v is not None})
    return out


# ---------------------------------------------------------------------------
# 1. Fiat / Alfa / Jeep PROXI (602 deduplicated byte maps)
# ---------------------------------------------------------------------------
def _ingest_fiat_proxi(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged/wp34_fiat_proxi/extracted"
    p = base / "wp34_proxi_deduped.json"
    data = _read_json(p)
    stats: dict[str, int] = {}
    if not isinstance(data, dict):
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 Fiat PROXI deduped JSON")
        return stats
    src = _rel(data_root, p)
    entries = data.get("entries") or []
    rows: list[dict] = []
    for entry in entries:
        if not isinstance(entry, dict):
            continue
        ident = entry.get("identifier") or entry.get("id")
        if not ident:
            continue
        dataset = str(entry.get("dataset") or "")
        local = dataset == "local_psa_re" or entry.get("confidence") == "imported_unverified"
        scope = "wp34_fiat_proxi_local_psa_re" if local else "wp34_fiat_proxi_web"
        values = entry.get("values") if isinstance(entry.get("values"), dict) else {}
        extra = {
            "work_package": "WP34",
            "dataset": dataset or ("local_psa_re" if local else "web_hunt"),
            "record_type": entry.get("record_type"),
            "models": entry.get("models"),
            "platform": entry.get("platform"),
            "layout_variant": entry.get("layout_variant"),
            "byte_span": entry.get("byte_span"),
            "bit_range": entry.get("bit_range"),
            "type": entry.get("type"),
            "access": entry.get("access"),
            "config_record": entry.get("config_record"),
            "config_length_bytes": entry.get("config_length_bytes"),
            "allowed_values_count": entry.get("allowed_values_count"),
            "source_local_path": entry.get("source_local_path"),
            "source_url": entry.get("source_url"),
            "source_commit": entry.get("source_commit"),
            "source_sha256": entry.get("source_sha256"),
            "source_quote": entry.get("source_quote"),
            "confidence_detail": entry.get("confidence_detail"),
            "existing_sqlite_byte_index_overlap": entry.get("existing_sqlite_byte_index_overlap"),
            "original_confidence": entry.get("confidence"),
            "origin_source": entry.get("source"),
            "notes": entry.get("notes"),
            "corroborating_urls": entry.get("corroborating_urls"),
            "fetched_via": entry.get("fetched_via"),
            "vehicle_verified": False,
        }
        extra = {k: v for k, v in extra.items() if v is not None}
        feature = entry.get("feature") or entry.get("param_name") or ""
        aliases = [x for x in (entry.get("param_name"), entry.get("feature")) if x]
        notes = entry.get("notes") or entry.get("description") or entry.get("source_quote") or ""
        rows.append({
            "kind": "wp34_fiat_proxi_byte",
            "identifier": str(ident),
            "brand": entry.get("brand") or "fiat",
            "platform": entry.get("platform") or "",
            "scope": scope,
            "byte_index": entry.get("byte_index"),
            "bit_mask": entry.get("bit_mask"),
            "feature": feature,
            "values_json": values,
            "notes": notes,
            "aliases": aliases,
            "extra": extra,
            "license": entry.get("license") or "unspecified",
            "confidence": _canon_conf(entry.get("confidence")),
            "tier": "wp34_fiat_proxi",
        })
    batch.add_rows(
        "proxi_coding", rows, source=src,
        license="Apache-2.0; public-forum-reference",
        confidence=CONF, tier="wp34_fiat_proxi",
    )
    _source(
        batch, src, "wp34_fiat_proxi_deduped",
        "WP34 Fiat/Alfa/Jeep deduplicated PROXI byte maps (552 local PSA-RE + 50 web)",
        "Apache-2.0; public-forum-reference", len(rows), tier="wp34_fiat_proxi",
        notes="Local PSA-RE Apache-2.0 maps (552) + public web/forum PROXI maps (50), all vehicle_verified=false.",
    )
    stats["fiat_proxi_rows"] = len(rows)
    return stats


# ---------------------------------------------------------------------------
# 2. Opel: GM GMLAN owner CSV + Corsa E IPC + PyPSADiag + PSA-RE + TELEMAT
# ---------------------------------------------------------------------------
def _ingest_opel(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged/wp34_opel/extracted"
    stats: dict[str, int] = {}

    # --- 2.1 GM GMLAN owner CSV commands (186) ---------------------------
    p = base / "opel_gm_gmlan_commands.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str(data.get("license") or "public owner-shared CSV; no explicit license")
        gmlan_rows: list[dict] = []
        for rec in data.get("records") or []:
            if not isinstance(rec, dict):
                continue
            source_file = str(rec.get("source_file") or "")
            line = rec.get("csv_line") or 0
            stem = Path(source_file).stem if source_file else "gmlan"
            payload = rec.get("payload_bytes_spaced") or rec.get("elm_payload_hex_raw") or ""
            ident = f"{stem}#L{int(line) if str(line).isdigit() else 0:04d}"
            header_info = rec.get("header_info") if isinstance(rec.get("header_info"), dict) else {}
            gmlan_rows.append({
                "kind": "wp34_opel_gm_gmlan_command",
                "identifier": ident,
                "name": rec.get("name_en") or rec.get("name_original_ru") or payload,
                "description": rec.get("name_original_ru") or rec.get("name_en"),
                "ecu": header_info.get("ecu") or rec.get("header_elm"),
                "routine_id": rec.get("service_hex") or "",
                "options": {
                    "service_hex": rec.get("service_hex"),
                    "header_elm": rec.get("header_elm"),
                    "cpid_hex": rec.get("cpid_hex"),
                    "did_hex": rec.get("did_hex"),
                    "category": rec.get("category"),
                    "write_class": rec.get("write_class"),
                    "active_service": rec.get("active_service"),
                    "equation": rec.get("equation"),
                    "units": rec.get("units"),
                },
                "procedure": payload,
                "brand": "opel",
                "scope": "wp34_opel_gm_gmlan_owner_csv",
                "extra": {
                    "source_file_original": source_file,
                    "csv_line": line,
                    "name_original_ru": rec.get("name_original_ru"),
                    "name_en": rec.get("name_en"),
                    "elm_payload_hex_raw": rec.get("elm_payload_hex_raw"),
                    "service_hex": rec.get("service_hex"),
                    "header_elm": rec.get("header_elm"),
                    "header_info": header_info,
                    "cpid_hex": rec.get("cpid_hex"),
                    "did_hex": rec.get("did_hex"),
                    "category": rec.get("category"),
                    "write_class": rec.get("write_class"),
                    "active_service": rec.get("active_service"),
                    "start_diagnostic_column": rec.get("start_diagnostic_column"),
                    "stop_diagnostic_column": rec.get("stop_diagnostic_column"),
                    "equation": rec.get("equation"),
                    "units": rec.get("units"),
                    "original_confidence": _orig_conf(data.get("confidence")),
                    "vehicle_verified": False,
                },
                "license": lic,
                "confidence": CONF,
                "tier": "owner_csv_community",
            })
        batch.add_rows(
            "routines", gmlan_rows, source=src, license=lic,
            confidence=CONF, tier="owner_csv_community",
        )
        _source(
            batch, src, "wp34_opel_gm_gmlan_commands",
            "WP34 Opel GM GMLAN owner CSV commands (186 rows: $AE/$3B/$04/$3E)",
            lic, len(gmlan_rows), tier="owner_csv_community",
            notes="Owner-shared Drive2/Google Drive CSV extraction; confidence owner_csv/imported_unverified; no live ECU verification.",
        )
        stats["opel_gm_gmlan_commands"] = len(gmlan_rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 Opel GM GMLAN commands JSON")

    # --- 2.2 Corsa E IPC coding catalog (670 options / 742 named bits) ----
    p = base / "corsa_e_ipc_coding.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str((data.get("source") or {}).get("license") or "unlicensed-public-github")
        target = str(data.get("target") or "Opel/Vauxhall Corsa E IPC")
        opt_rows: list[dict] = []
        for opt in data.get("options") or []:
            if not isinstance(opt, dict):
                continue
            did = str(opt.get("did") or "")
            byte = opt.get("byte")
            mask_dec = int(opt.get("mask_dec") or 0)
            did_hex = did[2:] if did.lower().startswith("0x") else did
            ident = f"CORSAE-{did_hex}-B{int(byte or 0):02d}-M{mask_dec:02X}"
            opt_rows.append({
                "kind": "wp34_opel_corsa_e_ipc_option",
                "identifier": ident,
                "brand": "opel",
                "platform": target,
                "scope": "wp34_opel_corsa_e_ipc",
                "byte_index": byte,
                "bit_mask": opt.get("mask"),
                "feature": opt.get("name") or "",
                "values_json": {
                    "did": did,
                    "did_title": opt.get("did_title"),
                    "did_size_bytes": opt.get("did_size_bytes"),
                    "mask_binary": opt.get("mask_binary"),
                    "bit": opt.get("bit"),
                    "bit_positions": opt.get("bit_positions"),
                    "named_bits": opt.get("named_bits"),
                    "kind": opt.get("kind"),
                    "tags": opt.get("tags"),
                },
                "notes": (
                    f"Corsa E IPC DID {did} ({opt.get('did_title')}) byte {byte} "
                    f"mask {opt.get('mask')} ({opt.get('mask_binary')}) kind={opt.get('kind')}; "
                    "unknown bits preserved; reference-only."
                ),
                "aliases": [opt.get("name")] if opt.get("name") else [],
                "extra": {
                    "did": did,
                    "did_title": opt.get("did_title"),
                    "did_size_bytes": opt.get("did_size_bytes"),
                    "mask_dec": mask_dec,
                    "mask_binary": opt.get("mask_binary"),
                    "bit": opt.get("bit"),
                    "bit_positions": opt.get("bit_positions"),
                    "named_bits": opt.get("named_bits"),
                    "kind": opt.get("kind"),
                    "tags": opt.get("tags"),
                    "source_repo": (data.get("source") or {}).get("repo"),
                    "source_commit": (data.get("source") or {}).get("commit"),
                    "original_confidence": _orig_conf(data.get("confidence")),
                    "vehicle_verified": False,
                },
                "license": lic,
                "confidence": CONF,
                "tier": "wp34_opel",
            })
        batch.add_rows(
            "proxi_coding", opt_rows, source=src, license=lic,
            confidence=CONF, tier="wp34_opel",
        )
        _source(
            batch, src, "wp34_opel_corsa_e_ipc_coding",
            "WP34 Corsa E IPC configuration options (670 options / 742 named bits)",
            lic, len(opt_rows), tier="wp34_opel",
            notes="Decoded OptionCatalogue.h/Options.h from CorsaEIPC; all 670 options, 742 named bits, unknown bits preserved.",
        )
        stats["opel_corsa_e_ipc_options"] = len(opt_rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 Opel Corsa E IPC coding JSON")

    # --- 2.3 PyPSADiag Opel/Vauxhall coding options (47) ------------------
    p = base / "pypsadiag_opel_coding.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str(data.get("license") or "GPL-2.0")
        rows: list[dict] = []
        for idx, rec in enumerate(data.get("records") or []):
            if not isinstance(rec, dict):
                continue
            ecu = str(rec.get("ecu_name") or "")
            zone = str(rec.get("zone_id") or "")
            field_path = str(rec.get("field_path") or "")
            field_leaf = field_path.split("/")[-1] if field_path else "FIELD"
            ident = f"{ecu}-Z{zone}-{field_leaf}-{idx:02d}"
            byte_raw = rec.get("byte")
            try:
                byte_idx = int(byte_raw) if byte_raw is not None else None
            except (TypeError, ValueError):
                byte_idx = None
            if byte_idx is not None and not (0 <= byte_idx <= 255):
                byte_idx = None
            rows.append({
                "kind": "wp34_opel_pypsadiag_coding",
                "identifier": ident,
                "brand": "opel",
                "platform": f"{ecu} {rec.get('protocol') or ''} {rec.get('tx_id') or ''}/{rec.get('rx_id') or ''}".strip(),
                "scope": "wp34_opel_pypsadiag",
                "byte_index": byte_idx,
                "bit_mask": rec.get("field_mask"),
                "feature": rec.get("field_name") or field_path,
                "values_json": {
                    "option_name": rec.get("option_name"),
                    "option_value_hex": rec.get("option_value_hex"),
                    "option_mask_bits": rec.get("option_mask_bits"),
                    "matched_keywords": rec.get("matched_keywords"),
                },
                "notes": rec.get("zone_name"),
                "aliases": rec.get("matched_keywords") if isinstance(rec.get("matched_keywords"), list) else [],
                "extra": _extra(rec, keep=[
                    "source_file", "ecu_name", "tx_id", "rx_id", "protocol",
                    "zone_id", "zone_name", "field_path", "field_id", "field_name",
                    "byte", "field_type", "form_type", "field_mask", "zoneLength",
                    "option_name", "option_value_hex", "option_mask_bits",
                    "matched_keywords",
                ], original_confidence=_orig_conf(data.get("confidence"))),
                "license": lic,
                "confidence": CONF,
                "tier": "wp34_opel",
            })
        batch.add_rows("proxi_coding", rows, source=src, license=lic, confidence=CONF, tier="wp34_opel")
        _source(
            batch, src, "wp34_opel_pypsadiag_coding",
            "WP34 PyPSADiag Opel/Vauxhall option byte values (47 records)",
            lic, len(rows), tier="wp34_opel",
        )
        stats["opel_pypsadiag_coding"] = len(rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 Opel PyPSADiag coding JSON")

    # --- 2.4 PSA-RE Opel platform routines (379) + ioctls (332) -----------
    p = base / "psa_re_opel_platform_routines.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str(data.get("license") or "Apache-2.0")
        routine_rows: list[dict] = []
        ioctl_rows: list[dict] = []
        for kind, key, dest in (
            ("wp34_opel_psa_re_routine", "routines", routine_rows),
            ("wp34_opel_psa_re_ioctl", "ioctls", ioctl_rows),
        ):
            for rec in data.get(key) or []:
                if not isinstance(rec, dict):
                    continue
                ident = f"{rec.get('platform')}/{rec.get('path')}/{rec.get('code')}/{rec.get('name')}"
                dest.append({
                    "kind": kind,
                    "identifier": ident,
                    "name": rec.get("display_name_en") or rec.get("name") or rec.get("code"),
                    "description": rec.get("display_name_fr") or rec.get("name"),
                    "ecu": rec.get("node") or rec.get("model"),
                    "routine_id": rec.get("code") or "",
                    "options": {
                        "platform": rec.get("platform"),
                        "model": rec.get("model"),
                        "node": rec.get("node"),
                        "path": rec.get("path"),
                        "params": rec.get("params"),
                        "results": rec.get("results"),
                        "controls": rec.get("controls"),
                        "opel_car_files_with_model": rec.get("opel_car_files_with_model"),
                        "uds_request_candidate": rec.get("uds_request_candidate"),
                    },
                    "procedure": rec.get("uds_request_candidate") or rec.get("name") or "",
                    "brand": "opel",
                    "scope": f"wp34_opel_psa_re_{'routines' if key == 'routines' else 'ioctls'}",
                    "extra": _extra(rec, keep=[
                        "source_file", "platform", "path", "model", "node", "code",
                        "name", "display_name_en", "display_name_fr", "param_count",
                        "result_count", "test_count", "value_count",
                        "opel_car_files_with_model", "uds_request_candidate",
                    ]),
                    "license": rec.get("license") or lic,
                    "confidence": CONF,
                    "tier": "wp34_opel",
                })
        rows = routine_rows + ioctl_rows
        batch.add_rows("routines", rows, source=src, license=lic, confidence=CONF, tier="wp34_opel")
        _source(
            batch, src, "wp34_opel_psa_re_platform_routines",
            "WP34 PSA-RE Opel platform routines (379) + ioctls (332)",
            lic, len(rows), tier="wp34_opel",
        )
        stats["opel_psa_re_routines"] = len(routine_rows)
        stats["opel_psa_re_ioctls"] = len(ioctl_rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 Opel PSA-RE routines JSON")

    # --- 2.5 TELEMAT EHU active tests (38) --------------------------------
    p = base / "telematic_ehu_active_commands.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str(data.get("license") or "GPL-3.0")
        rows: list[dict] = []
        for idx, rec in enumerate(data.get("records") or []):
            if not isinstance(rec, dict):
                continue
            family = str(rec.get("ecu_family") or "TELEMAT")
            cmd = str(rec.get("command_hex") or "")
            rows.append({
                "kind": "wp34_opel_telematic_ehu_command",
                "identifier": f"{family.replace('/', '_')}-{idx:02d}-{cmd}",
                "name": rec.get("description") or cmd,
                "description": rec.get("source_section"),
                "ecu": family,
                "routine_id": cmd,
                "options": {
                    "service_prefix": rec.get("service_prefix"),
                    "protocol_guess": rec.get("protocol_guess"),
                    "tx_rx_hint": rec.get("tx_rx_hint"),
                    "applies_to_psa_opel_platform_twins": rec.get("applies_to_psa_opel_platform_twins"),
                },
                "procedure": cmd,
                "brand": "opel",
                "scope": "wp34_opel_telematic_ehu",
                "extra": _extra(rec, keep=[
                    "ecu_family", "source_section", "command_hex", "description",
                    "service_prefix", "protocol_guess", "tx_rx_hint",
                    "applies_to_psa_opel_platform_twins",
                ]),
                "license": lic,
                "confidence": CONF,
                "tier": "wp34_opel",
            })
        batch.add_rows("routines", rows, source=src, license=lic, confidence=CONF, tier="wp34_opel")
        _source(
            batch, src, "wp34_opel_telematic_ehu_active_commands",
            "WP34 PSA TELEMAT EHU active test commands (38 rows)",
            lic, len(rows), tier="wp34_opel",
        )
        stats["opel_telematic_ehu_commands"] = len(rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 Opel TELEMAT JSON")

    # --- 2.6 Corsa E GMLAN active commands/frames/reference --------------
    p = base / "corsa_e_gmlan_commands.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = "unlicensed-public-github + GPL-3.0"
        cmd_rows: list[dict] = []
        for idx, rec in enumerate(data.get("active_commands") or []):
            if not isinstance(rec, dict):
                continue
            req = str(rec.get("request_hex") or "")
            cmd_rows.append({
                "kind": "wp34_opel_corsa_e_gmlan_command",
                "identifier": f"CORSAE-GMLAN-{idx:02d}-{req}",
                "name": rec.get("name") or req,
                "description": rec.get("service"),
                "ecu": rec.get("ecu") or "IPC",
                "routine_id": req,
                "options": {
                    "tx_id": rec.get("tx_id"),
                    "pci_payload_hex": rec.get("pci_payload_hex"),
                    "source": rec.get("source"),
                },
                "procedure": req,
                "brand": "opel",
                "scope": "wp34_opel_corsa_e_gmlan",
                "extra": _extra(rec, keep=[
                    "ecu", "service", "tx_id", "request_hex", "pci_payload_hex",
                    "name", "source", "note",
                ]),
                "license": lic,
                "confidence": CONF,
                "tier": "wp34_opel",
            })
        batch.add_rows("routines", cmd_rows, source=src, license=lic, confidence=CONF, tier="wp34_opel")
        frame_rows: list[dict] = []
        for rec in data.get("bus_frames") or []:
            if not isinstance(rec, dict):
                continue
            frame_rows.append({
                "kind": "wp34_opel_corsa_e_bus_frame",
                "identifier": str(rec.get("id") or ""),
                "name": rec.get("meaning") or "",
                "bus": "GMLAN SWCAN 33.3kbps",
                "dlc": rec.get("dlc"),
                "period_ms": None,
                "content": rec.get("data_hex") or "",
                "fields_json": {
                    "extended": rec.get("extended"),
                    "meaning": rec.get("meaning"),
                    "source": rec.get("source"),
                },
                "brand": "opel",
                "vehicle": "Opel Corsa E",
                "scope": "wp34_opel_corsa_e_gmlan",
                "extra": _extra(rec, keep=[
                    "id", "extended", "dlc", "data_hex", "meaning", "source",
                ]),
                "license": lic,
                "confidence": CONF,
                "tier": "wp34_opel",
            })
        batch.add_rows("can_messages", frame_rows, source=src, license=lic, confidence=CONF, tier="wp34_opel")
        ref_content = json_compact({
            "wiring_pinout_corsa_e_cluster": data.get("wiring_pinout_corsa_e_cluster"),
            "do_not_touch": data.get("do_not_touch"),
            "transport": data.get("transport"),
        })
        ref_rows = [{
            "kind": "wp34_opel_corsa_e_reference",
            "identifier": "CORSAE-CLUSTER-WIRING-PINOUT",
            "title": "Opel Corsa E IPC wiring pinout + do-not-touch CAN IDs",
            "path": src,
            "chars": len(ref_content),
            "keywords": {"wiring": "pinout", "do_not_touch": "0x10EC8040"},
            "content": ref_content,
            "brand": "opel",
            "scope": "wp34_opel_corsa_e_gmlan",
            "extra": {
                "wiring_pinout_corsa_e_cluster": data.get("wiring_pinout_corsa_e_cluster"),
                "do_not_touch": data.get("do_not_touch"),
                "vehicle_verified": False,
            },
            "license": lic,
            "confidence": CONF,
            "tier": "wp34_opel",
        }]
        batch.add_rows("manuals", ref_rows, source=src, license=lic, confidence=CONF, tier="wp34_opel")
        total = len(cmd_rows) + len(frame_rows) + len(ref_rows)
        _source(
            batch, src, "wp34_opel_corsa_e_gmlan_commands",
            "WP34 Corsa E GMLAN active commands + bus frames + pinout reference",
            lic, total, tier="wp34_opel",
        )
        stats["opel_corsa_e_gmlan_commands"] = len(cmd_rows)
        stats["opel_corsa_e_bus_frames"] = len(frame_rows)
        stats["opel_corsa_e_reference"] = len(ref_rows)

    # --- 2.7 OpenLAN Saab/Opel cross-label reference note -----------------
    p = base / "openlan_opel_family_crosslabel.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str(data.get("license") or "MIT")
        content = json_compact({
            "counts": data.get("counts"),
            "target_platform": data.get("target_platform"),
            "notes": data.get("notes"),
            "key_commands": data.get("key_commands"),
        })
        rows = [{
            "kind": "wp34_opel_openlan_crosslabel_note",
            "identifier": "OPENLAN-SAAB-OPEL-CROSSLABEL",
            "title": "OpenLAN Saab 9-3 GM Epsilon cross-label note (not copied as Opel brand)",
            "path": src,
            "chars": len(content),
            "keywords": {"cross_reference": "opel/saab", "counts": "120 routines + 163 proxi"},
            "content": content,
            "brand": "opel",
            "scope": "wp34_opel_openlan_crosslabel",
            "extra": {
                "target_platform": data.get("target_platform"),
                "counts": data.get("counts"),
                "vehicle_verified": False,
            },
            "license": lic,
            "confidence": CONF,
            "tier": "wp34_opel",
        }]
        batch.add_rows("manuals", rows, source=src, license=lic, confidence=CONF, tier="wp34_opel")
        _source(
            batch, src, "wp34_opel_openlan_crosslabel_note",
            "WP34 OpenLAN Saab/Opel GM Epsilon cross-label reference note",
            lic, len(rows), tier="wp34_opel",
        )
        stats["opel_openlan_crosslabel_ref"] = len(rows)

    return stats


# ---------------------------------------------------------------------------
# 3. VAG: labels, procedures, UDS routines, KWP1281 frames, CAN ID map, DTCs
# ---------------------------------------------------------------------------
def _ingest_vag(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged/wp34_vag/extracted"
    stats: dict[str, int] = {}

    # --- 3.1 VCDS label commands (70) + Ross-Tech procedures (36) ---------
    p = base / "03_vag_kwp_vci_and_service_commands.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        label_rows: list[dict] = []
        for rec in data.get("vcds_label_commands") or []:
            if not isinstance(rec, dict):
                continue
            applies = str(rec.get("applies_to") or "")
            has_seat = "Seat" in applies
            has_skoda = "Skoda" in applies
            has_other = any(tok in applies for tok in ("VW", "Volkswagen", "Audi"))
            if has_seat and not has_skoda and not has_other:
                brand = "seat"
            elif has_skoda and not has_seat and not has_other:
                brand = "skoda"
            else:
                brand = "vag"
            source_file = str(rec.get("source_file") or "")
            ident = f"{Path(source_file).name}:{rec.get('source_line')}:{rec.get('channel_or_group')}"
            label_rows.append({
                "kind": "wp34_vag_vcds_label_command",
                "identifier": ident,
                "name": rec.get("name") or rec.get("channel_or_group") or ident,
                "description": rec.get("note"),
                "ecu": rec.get("ecu_or_module"),
                "routine_id": rec.get("channel_or_group") or "",
                "options": {
                    "applies_to": rec.get("applies_to"),
                    "protocol": rec.get("protocol"),
                    "tx": rec.get("tx"),
                    "rx": rec.get("rx"),
                    "source_file": source_file,
                    "source_line": rec.get("source_line"),
                },
                "procedure": rec.get("channel_or_group") or "",
                "brand": brand,
                "scope": "wp34_vag_vcds_label",
                "extra": {
                    **{k: v for k, v in rec.items() if v is not None},
                    "vehicle_verified": False,
                },
                "license": rec.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp34_vag",
            })
        batch.add_rows(
            "routines", label_rows, source=src,
            license="mixed VAG label licenses (GPL-3.0/unspecified)",
            confidence=CONF, tier="wp34_vag",
        )
        proc_rows: list[dict] = []
        for idx, rec in enumerate(data.get("ross_tech_and_public_procedures") or [], 1):
            if not isinstance(rec, dict):
                continue
            ident = f"{idx:02d}-{_slug(rec.get('name') or rec.get('category') or 'procedure')}"
            proc_rows.append({
                "kind": "wp34_vag_ross_tech_procedure",
                "identifier": ident,
                "name": rec.get("name") or ident,
                "description": rec.get("note"),
                "ecu": rec.get("ecu_or_module"),
                "routine_id": rec.get("identifier") or "",
                "options": {
                    "category": rec.get("category"),
                    "protocol": rec.get("protocol"),
                    "tx": rec.get("tx"),
                    "rx": rec.get("rx"),
                    "raw_hex_available": rec.get("raw_hex_available"),
                    "source": rec.get("source"),
                    "source_file": rec.get("source_file"),
                    "source_line": rec.get("source_line"),
                },
                "procedure": rec.get("identifier") or rec.get("note") or "",
                "brand": "vag",
                "scope": "wp34_vag_ross_tech_procedures",
                "extra": {
                    **{k: v for k, v in rec.items() if v is not None},
                    "vehicle_verified": False,
                },
                "license": rec.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp34_vag",
            })
        batch.add_rows(
            "routines", proc_rows, source=src,
            license="Ross-Tech / public web reference (per-row license)",
            confidence=CONF, tier="wp34_vag",
        )
        _source(
            batch, src, "wp34_vag_kwp_vci_service_commands",
            "WP34 VAG VCDS label commands (70) + Ross-Tech/public procedures (36)",
            "mixed per-row VAG label/Ross-Tech license", len(label_rows) + len(proc_rows),
            tier="wp34_vag",
        )
        stats["vag_vcds_label_commands"] = len(label_rows)
        stats["vag_ross_tech_procedures"] = len(proc_rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 VAG KWP/procedures JSON")

    # --- 3.2 UDS routine RIDs + CAN ID map --------------------------------
    p = base / "02_vag_uds_routines_and_ecu_ids.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows_routines: list[dict] = []
        rows_dids: list[dict] = []

        # Scapy generic VAG RID map (10)
        for rec in data.get("scapy_vag_routine_identifier_map") or []:
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("routine_id_hex") or rec.get("routine_id") or "").upper()
            rows_routines.append({
                "kind": "wp34_vag_scapy_uds_routine",
                "identifier": rid or _slug(rec.get("name")),
                "name": rec.get("name") or rid,
                "description": rec.get("note"),
                "ecu": "VAG generic (Scapy definitions)",
                "routine_id": rid,
                "options": {
                    "service": rec.get("service"),
                    "request_frame_template": rec.get("request_frame_template"),
                    "request_frame_confirmed": rec.get("request_frame_confirmed"),
                    "target_service_match": rec.get("target_service_match"),
                    "source_file": rec.get("source_file"),
                    "source_line": rec.get("source_line"),
                },
                "procedure": rec.get("request_frame_template") or "",
                "brand": "vag",
                "scope": "wp34_vag_scapy_uds_routines",
                "extra": {**{k: v for k, v in rec.items() if v is not None}, "vehicle_verified": False},
                "license": rec.get("license") or "GPL-2.0-only",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp34_vag",
            })

        # J533 MQB gateway UDS 0x31 real commands (12)
        for rec in data.get("mqb_contitool_j533_routines") or []:
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("routine_id") or "").replace("0x", "").replace("0X", "").upper()
            rows_routines.append({
                "kind": "wp34_vag_j533_uds_routine",
                "identifier": f"J533-{rid}" if rid else f"J533-{_slug(rec.get('name'))}",
                "name": rec.get("name") or rid,
                "description": rec.get("note"),
                "ecu": rec.get("ecu") or "J533 gateway",
                "routine_id": rid,
                "options": {
                    "tx": rec.get("tx"),
                    "rx": rec.get("rx"),
                    "service": rec.get("service"),
                    "session": rec.get("session"),
                    "security_access": rec.get("security_access"),
                    "request_hex": rec.get("request_hex"),
                    "poll_or_stop_hex": rec.get("poll_or_stop_hex"),
                    "source": rec.get("source"),
                    "source_file": rec.get("source_file"),
                    "source_line": rec.get("source_line"),
                },
                "procedure": rec.get("request_hex") or "",
                "brand": "vag",
                "scope": "wp34_vag_j533_uds_routines",
                "extra": {**{k: v for k, v in rec.items() if v is not None}, "vehicle_verified": False},
                "license": rec.get("license") or "PolyForm Noncommercial 1.0.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp34_vag",
            })

        # J533 other services (3)
        for idx, rec in enumerate(data.get("mqb_contitool_j533_other_services") or [], 1):
            if not isinstance(rec, dict):
                continue
            rows_routines.append({
                "kind": "wp34_vag_j533_service",
                "identifier": f"J533-SVC-{idx:02d}-{_slug(rec.get('name'))}",
                "name": rec.get("name") or f"J533 service {idx}",
                "description": rec.get("note"),
                "ecu": rec.get("ecu") or "J533 gateway",
                "routine_id": str(rec.get("service") or ""),
                "options": {
                    "tx": rec.get("tx"),
                    "rx": rec.get("rx"),
                    "service": rec.get("service"),
                    "request_hex": rec.get("request_hex"),
                    "source": rec.get("source"),
                    "source_file": rec.get("source_file"),
                    "source_line": rec.get("source_line"),
                },
                "procedure": rec.get("request_hex") or "",
                "brand": "vag",
                "scope": "wp34_vag_j533_services",
                "extra": {**{k: v for k, v in rec.items() if v is not None}, "vehicle_verified": False},
                "license": rec.get("license") or "PolyForm Noncommercial 1.0.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp34_vag",
            })

        # vagcan ODIS/VCDS registry evidence (4)
        for idx, rec in enumerate(data.get("vagcan_rod_evidence") or [], 1):
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("routine_id") or "").replace("0x", "").replace("0X", "").upper()
            rows_routines.append({
                "kind": "wp34_vag_vagcan_rod_evidence",
                "identifier": f"VAGCAN-{idx:02d}-{rid or _slug(rec.get('name') or 'rod')}",
                "name": rec.get("name") or f"vagcan rod evidence {idx}",
                "description": rec.get("note"),
                "ecu": rec.get("ecu"),
                "routine_id": rid,
                "options": {
                    "tx": rec.get("tx"),
                    "rx": rec.get("rx"),
                    "service": rec.get("service"),
                    "raw_hex_available": rec.get("raw_hex_available"),
                    "source": rec.get("source"),
                    "source_file": rec.get("source_file"),
                    "source_line": rec.get("source_line"),
                },
                "procedure": rec.get("note") or "",
                "brand": "vag",
                "scope": "wp34_vag_vagcan_rod_evidence",
                "extra": {**{k: v for k, v in rec.items() if v is not None}, "vehicle_verified": False},
                "license": rec.get("license") or "PolyForm Noncommercial 1.0.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp34_vag",
            })

        # AL551 TCU UDS 0x31 routines (4) + DPF read DIDs (8)
        for rec in data.get("vag_ecu_re_uds_routines_and_dpf_read_dids") or []:
            if not isinstance(rec, dict):
                continue
            service = str(rec.get("service") or "")
            if "0x22" in service:
                req = str(rec.get("request_hex") or "")
                did_hex = re.sub(r"\s+", "", req)
                if did_hex.upper().startswith("22"):
                    did_hex = did_hex[2:]
                rows_dids.append({
                    "kind": "wp34_vag_dpf_read_did",
                    "identifier": did_hex or _slug(rec.get("name")),
                    "name": rec.get("name") or did_hex,
                    "description": rec.get("note"),
                    "brand": "vag",
                    "scope": "wp34_vag_dpf_read_dids",
                    "header": rec.get("tx"),
                    "ecu": rec.get("ecu"),
                    "unit": None,
                    "formula": None,
                    "min_value": None,
                    "max_value": None,
                    "aliases": [],
                    "extra": {**{k: v for k, v in rec.items() if v is not None}, "vehicle_verified": False},
                    "license": rec.get("license") or "unspecified",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp34_vag",
                })
            else:
                rid = str(rec.get("routine_id") or "").replace("0x", "").replace("0X", "").upper()
                rows_routines.append({
                    "kind": "wp34_vag_al551_uds_routine",
                    "identifier": f"AL551-{rid}" if rid else f"AL551-{_slug(rec.get('name'))}",
                    "name": rec.get("name") or rid,
                    "description": rec.get("note"),
                    "ecu": rec.get("ecu") or "Audi AL551 TCU",
                    "routine_id": rid,
                    "options": {
                        "tx": rec.get("tx"),
                        "rx": rec.get("rx"),
                        "service": rec.get("service"),
                        "request_hex": rec.get("request_hex"),
                        "source": rec.get("source"),
                        "source_file": rec.get("source_file"),
                        "source_line": rec.get("source_line"),
                    },
                    "procedure": rec.get("request_hex") or "",
                    "brand": "audi",
                    "scope": "wp34_vag_al551_uds_routines",
                    "extra": {**{k: v for k, v in rec.items() if v is not None}, "vehicle_verified": False},
                    "license": rec.get("license") or "MIT",
                    "confidence": _canon_conf(rec.get("confidence")),
                    "tier": "wp34_vag",
                })

        batch.add_rows(
            "routines", rows_routines, source=src,
            license="GPL-2.0-only / PolyForm Noncommercial / MIT (per-row)",
            confidence=CONF, tier="wp34_vag",
        )
        batch.add_rows(
            "dids_pids", rows_dids, source=src,
            license="public community research note (per-row)", confidence=CONF, tier="wp34_vag",
        )

        # UDS CAN ID map (90 unique component TX/RX mappings) -> ecu_topology
        idmap = data.get("uds_can_id_maps") if isinstance(data.get("uds_can_id_maps"), dict) else {}
        primary_map = idmap.get("ddieseljohnny_Remote_Diag") or []
        other_map = idmap.get("ConnorHowell_vag_uds_ids") or []
        other_by_component = {str(x.get("component")): x for x in other_map if isinstance(x, dict)}
        topo_rows: list[dict] = []
        for idx, rec in enumerate(primary_map):
            if not isinstance(rec, dict):
                continue
            comp = str(rec.get("component") or rec.get("name") or f"UDS_{idx}")
            tx_raw = str(rec.get("tx") or "")
            rx_raw = str(rec.get("rx") or "")
            tx_id = _hex_int(tx_raw)
            rx_id = _hex_int(rx_raw)
            if tx_id is None or rx_id is None:
                continue
            addressing = "11bit" if tx_id <= 0x7FF and rx_id <= 0x7FF else "29bit"
            other = other_by_component.get(comp) or {}
            topo_rows.append({
                "brand": "vag",
                "ecu_name": comp,
                "protocol": "UDS",
                "tx_id": tx_id,
                "rx_id": rx_id,
                "addressing": addressing,
                "bus": "CAN",
                "scope": "wp34_vag_uds_can_ids",
                "extra": {
                    "component": comp,
                    "tx_raw": tx_raw,
                    "rx_raw": rx_raw,
                    "alternate_source_file": other.get("source_file"),
                    "source_file": rec.get("source_file"),
                    "source_line": rec.get("source_line"),
                    "note": rec.get("note"),
                    "license": rec.get("license"),
                    "confidence": rec.get("confidence"),
                    "vehicle_verified": False,
                },
                "license": rec.get("license") or "unspecified",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp34_vag",
            })
        batch.add_rows(
            "ecu_topology", topo_rows, source=src,
            license="unspecified (community ODIS-derived mapping)",
            confidence=CONF, tier="wp34_vag",
        )
        _source(
            batch, src, "wp34_vag_uds_routines_and_ecu_ids",
            "WP34 VAG UDS 0x31 RIDs (10 Scapy + 12 J533 + 4 AL551) + KWP/DPF DIDs + 90 CAN IDs",
            "mixed per-row GPL-2.0-only / PolyForm Noncommercial / MIT", len(rows_routines) + len(rows_dids) + len(topo_rows),
            tier="wp34_vag",
        )
        stats["vag_scapy_uds_routines"] = sum(1 for r in rows_routines if r["kind"] == "wp34_vag_scapy_uds_routine")
        stats["vag_j533_uds_routines"] = sum(1 for r in rows_routines if r["kind"] == "wp34_vag_j533_uds_routine")
        stats["vag_al551_uds_routines"] = sum(1 for r in rows_routines if r["kind"] == "wp34_vag_al551_uds_routine")
        stats["vag_dpf_read_dids"] = len(rows_dids)
        stats["vag_uds_can_ids"] = len(topo_rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 VAG UDS routines JSON")

    # --- 3.3 KWP1281 raw frames (17) --------------------------------------
    p = base / "04_vag_kwp1281_raw_frames.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        rows: list[dict] = []
        for idx, rec in enumerate(data.get("frames") or [], 1):
            if not isinstance(rec, dict):
                continue
            rows.append({
                "kind": "wp34_vag_kwp1281_frame",
                "identifier": f"KWP1281-{idx:02d}-{_slug(rec.get('title') or rec.get('meaning') or 'frame')}",
                "name": rec.get("title") or rec.get("meaning") or f"KWP1281 frame {idx}",
                "description": rec.get("meaning"),
                "ecu": rec.get("ecu_or_module") or "VAG K-Line ECU",
                "routine_id": rec.get("title") or "",
                "options": {
                    "direction": rec.get("direction"),
                    "protocol": rec.get("protocol"),
                    "tx": rec.get("tx"),
                    "rx": rec.get("rx"),
                    "raw_hex": rec.get("raw_hex"),
                    "raw_hex_available": rec.get("raw_hex_available"),
                    "source_file": rec.get("source_file"),
                    "source_line": rec.get("source_line"),
                },
                "procedure": rec.get("raw_hex") or "",
                "brand": "vag",
                "scope": "wp34_vag_kwp1281_frames",
                "extra": {**{k: v for k, v in rec.items() if v is not None}, "vehicle_verified": False},
                "license": rec.get("license") or "GPL-3.0",
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp34_vag",
            })
        batch.add_rows("routines", rows, source=src, license="GPL-3.0", confidence=CONF, tier="wp34_vag")
        _source(
            batch, src, "wp34_vag_kwp1281_raw_frames",
            "WP34 VAG KWP1281 raw frames (17 frames)",
            "GPL-3.0", len(rows), tier="wp34_vag",
        )
        stats["vag_kwp1281_frames"] = len(rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 VAG KWP1281 frames JSON")

    # --- 3.4 TR VAG dictionary (10,153 codes) + Typhoniks CAN/U (56) ------
    p = data_root / "staged/wp34_vag/repos/bbbb-basa-vag-ariza-sozluk/dtc_sozluk.json"
    data = _read_json(p)
    if isinstance(data, dict) and isinstance(data.get("kodlar"), dict):
        src = _rel(data_root, p)
        lic = (
            "no root LICENSE file; README attributes 9,533 CC0 (OBDex) + "
            "620 MIT (Wal33D); repo-wide Turkish translations no explicit license"
        )
        kaynaklar = data.get("kaynaklar") if isinstance(data.get("kaynaklar"), dict) else {}
        default_source = data.get("varsayilan_kaynak")
        rows = []
        for code, title in data["kodlar"].items():
            trans = kaynaklar.get(code) if isinstance(kaynaklar, dict) else None
            translated = bool(trans)
            extra: dict[str, Any] = {
                "format": "wp34_vag_tr_dictionary",
                "version": data.get("surum"),
                "repo": "bbbb-basa/vag-ariza-sozluk",
                "combined_vag_dictionary": True,
                "combined_vag_groups": ["volkswagen", "audi", "seat", "skoda"],
                "turkish_title_translation": translated,
                "default_source": default_source,
                "vehicle_verified": False,
            }
            if isinstance(trans, dict):
                extra["translation_note"] = trans.get("kaynak")
                extra["translation_verified"] = trans.get("dogrulandi")
            rows.append({
                "code": str(code),
                # Combined VAG dictionary; canonical brand is volkswagen so
                # unified brand-group queries return a canonical brand value
                # (combined scope is preserved in extra/scope).
                "brand": "volkswagen",
                "scope": "wp34_vag_tr_dictionary",
                "title": str(title),
                "title_tr": str(title) if translated else None,
                "description": None,
                "description_tr": None,
                "system": None,
                "category": None,
                "severity": None,
                "aliases": [],
                "related_codes": [],
                "extra": extra,
                "license": lic,
                "confidence": CONF,
                "tier": "wp34_vag_tr_dict",
            })
        batch.add_rows(
            "dtcs", rows, source=src, license=lic, confidence=CONF, tier="wp34_vag_tr_dict",
        )
        _source(
            batch, src, "wp34_vag_tr_dictionary",
            "WP34 TR VAG combined DTC dictionary (10,153 codes; 971 Turkish titles)",
            lic, len(rows), tier="wp34_vag_tr_dict",
            notes="Combined VAG dictionary (not seat/skoda brand-splittable); all vehicle_verified=false.",
        )
        stats["vag_tr_dictionary"] = len(rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 TR VAG dictionary JSON")

    p = data_root / "staged/wp34_vag/repos/typhoniks-can-bus-fault-codes/data/fault-codes.json"
    data = _read_json(p)
    if isinstance(data, list):
        src = _rel(data_root, p)
        brand_map = {
            "Generic": "generic",
            "VW Group": "volkswagen",
            "Toyota": "toyota",
            "Mercedes-Benz": "mercedes",
        }
        rows = []
        for rec in data:
            if not isinstance(rec, dict):
                continue
            applies = str(rec.get("applies_to") or "")
            rows.append({
                "code": str(rec.get("code") or ""),
                "brand": brand_map.get(applies, "generic"),
                "scope": "wp34_vag_typhoniks_can_u",
                "title": rec.get("meaning"),
                "title_tr": None,
                "description": rec.get("check_first"),
                "description_tr": None,
                "system": "CAN/U",
                "category": applies or None,
                "severity": None,
                "aliases": [],
                "related_codes": [],
                "extra": {
                    "format": "wp34_vag_typhoniks_can_u",
                    "applies_to": applies,
                    "guide": rec.get("guide"),
                    "repo": "typhoniks/can-bus-fault-codes",
                    "vehicle_verified": False,
                },
                "license": "MIT",
                "confidence": CONF,
                "tier": "wp34_vag_typhoniks",
            })
        batch.add_rows("dtcs", rows, source=src, license="MIT", confidence=CONF, tier="wp34_vag_typhoniks")
        _source(
            batch, src, "wp34_vag_typhoniks_can_u",
            "WP34 Typhoniks CAN/U fault codes (56 codes: 22 VW Group + 28 Generic + 3 Toyota + 3 Mercedes)",
            "MIT", len(rows), tier="wp34_vag_typhoniks",
        )
        stats["vag_typhoniks_can_u"] = len(rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 Typhoniks CAN/U JSON")

    return stats


# ---------------------------------------------------------------------------
# 4. HKMC gds4all decoding + EOL/TSB/reference corpora
# ---------------------------------------------------------------------------
def _ingest_hkmc(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    base = data_root / "staged/wp34_hkmc_coding/extracted"
    stats: dict[str, int] = {}

    # --- 4.1 gds4all ADD-ENG/ADD-TUR labels (393) -------------------------
    p = base / "gds4all_addfunction_labels_i18n.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str(data.get("license") or "gds4all repo license; OEM GDS local reference")
        rows = []
        for idx, lab in enumerate(data.get("labels") or [], 1):
            if not isinstance(lab, dict):
                continue
            desc = str(lab.get("fuctiondesc") or f"IDX{idx}")
            ident = f"GDS4ALL-LABEL-{desc}"
            content = lab.get("label_tr")
            rows.append({
                "kind": "wp34_hkmc_gds4all_label",
                "identifier": ident,
                "title": lab.get("label_en") or desc,
                "path": src,
                "url": None,
                "chars": len(str(content or lab.get("label_en") or "")),
                "keywords": {
                    "fuctiondesc": lab.get("fuctiondesc"),
                    "categories": lab.get("categories"),
                    "rows": lab.get("rows"),
                    "modules": lab.get("modules"),
                },
                "content": content,
                "brand": "generic",
                "scope": "wp34_hkmc_gds4all_labels",
                "extra": {
                    "fuctiondesc": lab.get("fuctiondesc"),
                    "label_en": lab.get("label_en"),
                    "label_tr": lab.get("label_tr"),
                    "categories": lab.get("categories"),
                    "rows": lab.get("rows"),
                    "modules": lab.get("modules"),
                    "unique_modules": lab.get("unique_modules"),
                    "original_source": lab.get("source"),
                    "original_license": lab.get("license"),
                    "original_confidence": lab.get("confidence"),
                    "applies_to_brands": ["hyundai", "kia"],
                    "vehicle_verified": False,
                },
                "license": lab.get("license") or lic,
                "confidence": _canon_conf(lab.get("confidence")),
                "tier": "wp34_hkmc",
            })
        batch.add_rows("manuals", rows, source=src, license=lic, confidence=CONF, tier="wp34_hkmc")
        _source(
            batch, src, "wp34_hkmc_gds4all_labels",
            "WP34 HKMC gds4all ADD-ENG/ADD-TUR decoded labels (393)",
            lic, len(rows), tier="wp34_hkmc",
            notes="393 unique ADD-ENG labels with available ADD-TUR translations; combined Hyundai/Kia GDS XML dictionary.",
        )
        stats["hkmc_gds4all_labels"] = len(rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 HKMC gds4all labels JSON")

    # --- 4.2 gds4all named addfunction index (7918 matched rows) + high ---
    p_named = base / "gds4all_named_addfunction_index.json"
    p_high = base / "gds4all_high_value_service_routines.json"
    p_sel = base / "hkmc_selected_service_hex.json"
    named = _read_json(p_named)
    high = _read_json(p_high)
    sel = _read_json(p_sel)
    if isinstance(named, dict):
        src_named = _rel(data_root, p_named)
        lic_named = str(named.get("license") or "gds4all repo license; OEM GDS local reference")
        high_map: dict[str, dict] = {}
        if isinstance(high, dict):
            for rec in high.get("routines") or []:
                if not isinstance(rec, dict):
                    continue
                for db_id in rec.get("db_identifiers") or []:
                    high_map[str(db_id).upper()] = rec
        selected_map: dict[str, dict] = {}
        if isinstance(sel, dict):
            for rec in sel.get("selections") or []:
                if not isinstance(rec, dict):
                    continue
                for db_id in rec.get("db_identifiers") or []:
                    selected_map[str(db_id).upper()] = rec
        primary_rows: list[dict] = []
        emitted_ids: set[str] = set()
        brand_by_id: dict[str, str] = {}
        for rec in named.get("routines") or []:
            if not isinstance(rec, dict):
                continue
            for raw_id in rec.get("db_identifiers") or []:
                db_id = str(raw_id).upper()
                if not db_id or db_id in emitted_ids:
                    continue
                emitted_ids.add(db_id)
                hv = high_map.get(db_id)
                cu = selected_map.get(db_id)
                brand = rec.get("brand_db") or "generic"
                brand_by_id[db_id] = brand
                label_en = rec.get("label_en")
                label_tr = rec.get("label_tr")
                categories = rec.get("categories") or []
                opts = {
                    "fuctiondesc": rec.get("fuctiondesc"),
                    "fuctionindex": rec.get("fuctionindex"),
                    "label_en": label_en,
                    "label_tr": label_tr,
                    "categories": categories,
                    "protocolid": rec.get("protocolid"),
                    "datarate": rec.get("datarate"),
                    "request_can_ids": rec.get("request_can_ids") or [],
                    "response_can_ids": rec.get("response_can_ids") or [],
                    "unique_requests": rec.get("unique_requests") or [],
                    "step_count": rec.get("step_count"),
                    "vehicle_match_count": rec.get("vehicle_match_count"),
                    "wp34_decoded": True,
                    "high_value": bool(hv),
                    "high_value_categories": (hv.get("categories") if hv else []) or [],
                    "curated_service_hex": bool(cu),
                    "curated_category": cu.get("category") if cu else None,
                    "source_file": rec.get("source_file"),
                }
                desc_bits = [
                    f"GDS4ALL {rec.get('systemid')}#{rec.get('fuctionindex')}",
                    f"label={label_en or 'unlabeled'}",
                ]
                if categories:
                    desc_bits.append("categories=" + ",".join(str(c) for c in categories))
                if hv:
                    desc_bits.append("high_value=true")
                primary_rows.append({
                    "kind": "gds4all_addfunction",
                    "identifier": db_id,
                    "name": label_en if label_en else None,
                    "description": " | ".join(desc_bits),
                    "routine_id": rec.get("fuctionindex") or None,
                    "options": opts,
                    "brand": brand,
                    "scope": "gds4all",
                    "license": rec.get("license") or lic_named,
                    "confidence": _canon_conf(rec.get("confidence"), CONF),
                    "tier": "wp34_hkmc_gds4all",
                })
        batch.add_rows(
            "routines", primary_rows, source=src_named, license=lic_named,
            confidence=CONF, tier="wp34_hkmc_gds4all",
        )
        _source(
            batch, src_named, "wp34_hkmc_gds4all_named_index",
            "WP34 HKMC gds4all decoded addfunction index (7,918 matched DB rows)",
            lic_named, len(primary_rows), tier="wp34_hkmc_gds4all",
            notes="7,918 of 7,923 gds4all_addfunction rows matched 1:1 with local XML + ADD-ENG/ADD-TUR labels.",
        )
        stats["hkmc_gds4all_matched_rows"] = len(primary_rows)
        stats["hkmc_gds4all_high_value"] = sum(1 for r in primary_rows if r["options"]["high_value"])

        # High-value provenance rows (2379) keep both files in sources[].
        if isinstance(high, dict):
            src_high = _rel(data_root, p_high)
            lic_high = str(high.get("license") or lic_named)
            prov_rows: list[dict] = []
            for db_id, rec in high_map.items():
                prov_rows.append({
                    "kind": "gds4all_addfunction",
                    "identifier": db_id,
                    "brand": brand_by_id.get(db_id) or rec.get("brand_db") or "generic",
                    "scope": "gds4all",
                    "license": rec.get("license") or lic_high,
                    "confidence": CONF,
                    "tier": "wp34_hkmc_gds4all",
                })
            batch.add_rows(
                "routines", prov_rows, source=src_high, license=lic_high,
                confidence=CONF, tier="wp34_hkmc_gds4all",
            )
            _source(
                batch, src_high, "wp34_hkmc_gds4all_high_value",
                "WP34 HKMC gds4all high-value KWP/CAN routines (2,379 full-step records)",
                lic_high, len(prov_rows), tier="wp34_hkmc_gds4all",
            )
            stats["hkmc_gds4all_high_value_provenance"] = len(prov_rows)
        else:
            batch.add_quarantine(_rel(data_root, p_high), "missing/malformed WP34 HKMC high-value routines JSON")

        # Curated 48 provenance rows.
        if isinstance(sel, dict):
            src_sel = _rel(data_root, p_sel)
            lic_sel = str(sel.get("license") or lic_named)
            prov_rows = []
            for db_id, rec in selected_map.items():
                prov_rows.append({
                    "kind": "gds4all_addfunction",
                    "identifier": db_id,
                    "brand": brand_by_id.get(db_id) or "generic",
                    "scope": "gds4all",
                    "license": rec.get("license") or lic_sel,
                    "confidence": CONF,
                    "tier": "wp34_hkmc_gds4all",
                })
            batch.add_rows(
                "routines", prov_rows, source=src_sel, license=lic_sel,
                confidence=CONF, tier="wp34_hkmc_gds4all",
            )
            _source(
                batch, src_sel, "wp34_hkmc_selected_service_hex",
                "WP34 HKMC curated 48 high-value service module selections",
                lic_sel, len(prov_rows), tier="wp34_hkmc_gds4all",
            )
            stats["hkmc_selected_service_hex"] = len(prov_rows)
        else:
            batch.add_quarantine(_rel(data_root, p_sel), "missing/malformed WP34 HKMC selected service hex JSON")
    else:
        batch.add_quarantine(_rel(data_root, p_named), "missing/malformed WP34 HKMC named addfunction index JSON")

    # --- 4.3 EOL coding evidence (EV6 17 rows + 5 cluster examples) + Sorento
    p = base / "hkmc_eol_coding_evidence.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic_default = str(data.get("license") or "Mixed: see per-item source; local reference only")
        examples = data.get("examples") if isinstance(data.get("examples"), dict) else {}
        eol_rows: list[dict] = []
        ev6 = examples.get("kia_ev6_cv_23my_acu_eol_codes") if isinstance(examples.get("kia_ev6_cv_23my_acu_eol_codes"), dict) else {}
        for idx, row in enumerate(ev6.get("rows") or [], 1):
            if not isinstance(row, dict):
                continue
            old_code = str(row.get("old_code") or "")
            new_code = str(row.get("new_code") or "")
            old_part = str(row.get("old_acu_part") or "")
            new_part = str(row.get("new_acu_part") or "")
            ident = f"EV6-CV-{old_part}-{old_code}-TO-{new_code}-{idx:02d}"
            eol_rows.append({
                "kind": "wp34_hkmc_acu_eol_code",
                "identifier": ident,
                "brand": "kia",
                "platform": "Kia EV6 (CV) 2023MY",
                "scope": "wp34_hkmc_ev6_acu_eol",
                "byte_index": None,
                "bit_mask": None,
                "feature": f"ACU variant coding {row.get('airbag_system')}: {old_code} -> {new_code}",
                "values_json": {
                    "airbag_system": row.get("airbag_system"),
                    "old_acu_part": old_part,
                    "old_code": old_code,
                    "new_acu_part": new_part,
                    "new_code": new_code,
                    "dtc": ev6.get("dtc") or "B176200",
                },
                "notes": "Kia Diagnostics Support official 4-byte ASCII ACU EOL coding table; incomplete source rows preserved as published.",
                "aliases": [x for x in (old_code, new_code, old_part, new_part) if x],
                "extra": {
                    "source_url": row.get("source") or ev6.get("source_url"),
                    "model": ev6.get("model"),
                    "codetype": ev6.get("codetype"),
                    "kds_versions": ev6.get("kds_versions"),
                    "original_confidence": row.get("confidence"),
                    "vehicle_verified": False,
                },
                "license": row.get("license") or lic_default,
                "confidence": _canon_conf(row.get("confidence"), "oem_manual"),
                "tier": "wp34_hkmc_eol",
            })

        dap = examples.get("dap4cs_kia_optima_jf_2019_cluster")
        if isinstance(dap, dict):
            obs = dap.get("observed_eol_values") if isinstance(dap.get("observed_eol_values"), dict) else {}
            eol_rows.append({
                "kind": "wp34_hkmc_cluster_eol_example",
                "identifier": "CLUSTER-EOL-DAP4CS-OPTIMA-JF-2019-TPMS",
                "brand": "kia",
                "platform": "Kia Optima JF 2019",
                "scope": "wp34_hkmc_cluster_eol_examples",
                "byte_index": None,
                "bit_mask": None,
                "feature": f"Cluster EOL TPMS ON {obs.get('TPMS_ON')} -> OFF {obs.get('TPMS_OFF')}",
                "values_json": {
                    "eol_bits": 16,
                    "observed_eol_values": obs,
                    "observed_xor": dap.get("observed_xor"),
                },
                "notes": dap.get("finding"),
                "aliases": [obs.get("TPMS_ON"), obs.get("TPMS_OFF")],
                "extra": {**{k: v for k, v in dap.items() if v is not None}, "vehicle_verified": False},
                "license": dap.get("license") or lic_default,
                "confidence": _canon_conf(dap.get("confidence")),
                "tier": "wp34_hkmc_eol",
            })
        for ex in examples.get("can_coder_manual_examples") or []:
            if not isinstance(ex, dict):
                continue
            models = ex.get("models") if isinstance(ex.get("models"), list) else []
            first_model = str(models[0]) if models else "Hyundai/Kia"
            low_models = " ".join(str(m) for m in models).lower()
            if "genesis" in low_models:
                brand = "genesis"
            elif "kia" in low_models:
                brand = "kia"
            elif "hyundai" in low_models:
                brand = "hyundai"
            else:
                brand = "generic"
            obs = ex.get("observed_eol_values")
            val_txt = json_compact(obs) if isinstance(obs, dict) else "no exact values (model coverage only)"
            eol_rows.append({
                "kind": "wp34_hkmc_cluster_eol_example",
                "identifier": f"CLUSTER-EOL-CANCODER-EX{ex.get('example') or '?'}",
                "brand": brand,
                "platform": first_model,
                "scope": "wp34_hkmc_cluster_eol_examples",
                "byte_index": None,
                "bit_mask": None,
                "feature": f"Cluster EOL {ex.get('eol_bits')}-bit example {ex.get('example')}: {val_txt}",
                "values_json": {
                    "eol_bits": ex.get("eol_bits"),
                    "observed_eol_values": obs,
                    "observed_xor": ex.get("observed_xor"),
                    "models": models,
                    "cluster_part_numbers_checked": ex.get("cluster_part_numbers_checked"),
                },
                "notes": "CAN-CODER L2 manual observed example; not a universal bit map (per-model/year/firmware).",
                "aliases": [first_model],
                "extra": {**{k: v for k, v in ex.items() if v is not None}, "vehicle_verified": False},
                "license": ex.get("license") or lic_default,
                "confidence": _canon_conf(ex.get("confidence")),
                "tier": "wp34_hkmc_eol",
            })
        batch.add_rows("proxi_coding", eol_rows, source=src, license=lic_default, confidence=CONF, tier="wp34_hkmc_eol")
        _source(
            batch, src, "wp34_hkmc_eol_coding_evidence",
            "WP34 HKMC EOL evidence: EV6 17-row ACU code table + 5 cluster TPMS EOL examples",
            lic_default, len(eol_rows), tier="wp34_hkmc_eol",
        )
        stats["hkmc_ev6_acu_codes"] = len(ev6.get("rows") or [])
        stats["hkmc_cluster_eol_examples"] = sum(1 for r in eol_rows if r["kind"] == "wp34_hkmc_cluster_eol_example")
        stats["hkmc_eol_rows_total"] = len(eol_rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 HKMC EOL evidence JSON")

    # --- 4.4 Kia OEM support articles (5) + Sorento MQ4 R502->R503 -------
    p = base / "hkmc_kia_support_oem_articles.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str(data.get("license") or "OEM public support articles; local reference only")
        article_rows: list[dict] = []
        sorento_row: dict | None = None
        for art in data.get("articles") or []:
            if not isinstance(art, dict):
                continue
            art_id = str(art.get("id") or "")
            title = str(art.get("title") or art_id)
            low = f"{art_id} {title}".lower()
            brand = "kia" if "kia" in low else "generic"
            content = art.get("content") or ""
            article_rows.append({
                "kind": "wp34_hkmc_oem_article",
                "identifier": art_id,
                "title": title,
                "path": src,
                "url": art.get("url"),
                "chars": len(str(content)),
                "keywords": {
                    "models": art.get("models"),
                    "dtc": art.get("dtc"),
                    "applicable_kds_versions": art.get("applicable_kds_versions"),
                    "table_rows": art.get("table_rows"),
                },
                "content": content,
                "brand": brand,
                "scope": "wp34_hkmc_oem_articles",
                "extra": {
                    "id": art_id,
                    "models": art.get("models"),
                    "dtc": art.get("dtc"),
                    "applicable_kds_versions": art.get("applicable_kds_versions"),
                    "table_rows": art.get("table_rows"),
                    "note": art.get("note"),
                    "local_file": art.get("local_file"),
                    "http_status": art.get("http_status"),
                    "original_confidence": art.get("confidence"),
                    "vehicle_verified": False,
                },
                "license": art.get("license") or lic,
                "confidence": _canon_conf(art.get("confidence")),
                "tier": "wp34_hkmc_oem",
            })
            if "sorento" in low and "r503" in low:
                sorento_row = {
                    "kind": "wp34_hkmc_acu_eol_code",
                    "identifier": "KIA-SORENTO-MQ4-2023-ACU-R502-R503",
                    "brand": "kia",
                    "platform": "Kia Sorento (MQ4) 2023",
                    "scope": "wp34_hkmc_sorento_mq4_acu_eol",
                    "byte_index": None,
                    "bit_mask": None,
                    "feature": "ACU manual variant coding code R502 -> R503",
                    "values_json": {"old_code": "R502", "new_code": "R503"},
                    "notes": art.get("content"),
                    "aliases": ["R502", "R503"],
                    "extra": {
                        "article_id": art_id,
                        "url": art.get("url"),
                        "models": art.get("models"),
                        "applicable_kds_versions": art.get("applicable_kds_versions"),
                        "original_confidence": art.get("confidence"),
                        "vehicle_verified": False,
                    },
                    "license": art.get("license") or lic,
                    "confidence": _canon_conf(art.get("confidence"), "oem_manual"),
                    "tier": "wp34_hkmc_eol",
                }
        batch.add_rows(
            "manuals", article_rows, source=src,
            license="OEM public support articles; local reference only",
            confidence=CONF, tier="wp34_hkmc_oem",
        )
        if sorento_row:
            batch.add_rows(
                "proxi_coding", [sorento_row], source=src,
                license=sorento_row["license"], confidence=CONF, tier="wp34_hkmc_eol",
            )
        _source(
            batch, src, "wp34_hkmc_kia_support_articles",
            "WP34 Kia Diagnostics Support OEM articles (5 articles + Sorento MQ4 R502->R503)",
            lic, len(article_rows) + (1 if sorento_row else 0), tier="wp34_hkmc_oem",
        )
        stats["hkmc_oem_articles"] = len(article_rows)
        stats["hkmc_sorento_acu_eol"] = 1 if sorento_row else 0
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 HKMC OEM articles JSON")

    # --- 4.5 Official TSB procedures (9 documents) ------------------------
    p = base / "hkmc_official_tsb_service_procedures.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str(data.get("license") or "US government / OEM public TSB PDF; local reference only")
        rows = []
        for doc in data.get("documents") or []:
            if not isinstance(doc, dict):
                continue
            facts = doc.get("key_facts") if isinstance(doc.get("key_facts"), list) else []
            content = "\n".join(str(x) for x in facts)
            title = str(doc.get("title") or doc.get("id") or "")
            low = title.lower()
            brand = "kia" if "kia" in low else ("genesis" if "genesis" in low else "hyundai")
            rows.append({
                "kind": "wp34_hkmc_tsb_document",
                "identifier": str(doc.get("id") or _slug(title)),
                "title": title,
                "path": src,
                "url": doc.get("url"),
                "chars": len(content),
                "keywords": {"models": doc.get("models"), "local_pdf": doc.get("local_pdf")},
                "content": content,
                "brand": brand,
                "scope": "wp34_hkmc_tsb_documents",
                "extra": {
                    "id": doc.get("id"),
                    "models": doc.get("models"),
                    "key_facts": facts,
                    "local_pdf": doc.get("local_pdf"),
                    "original_confidence": doc.get("confidence"),
                    "vehicle_verified": False,
                },
                "license": doc.get("license") or lic,
                "confidence": _canon_conf(doc.get("confidence"), "oem_manual"),
                "tier": "wp34_hkmc_oem",
            })
        batch.add_rows("manuals", rows, source=src, license=lic, confidence=CONF, tier="wp34_hkmc_oem")
        _source(
            batch, src, "wp34_hkmc_official_tsb_procedures",
            "WP34 HKMC official TSB/recall service procedures (9 documents)",
            lic, len(rows), tier="wp34_hkmc_oem",
        )
        stats["hkmc_tsb_documents"] = len(rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 HKMC TSB JSON")

    # --- 4.6 CAN-CODER L2 manual extract (48 models + 24 options + 1 note) -
    p = base / "hkmc_can_coder_l2_manual_extract.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str(data.get("license") or "third-party proprietary vendor manual; local reference only")
        model_rows: list[dict] = []
        brand_map = {"HYUNDAI": "hyundai", "KIA": "kia", "GENESIS": "genesis"}
        for idx, rec in enumerate(data.get("supported_models") or [], 1):
            if not isinstance(rec, dict):
                continue
            brand = brand_map.get(str(rec.get("brand") or "").upper(), "generic")
            model = str(rec.get("model") or "")
            year = str(rec.get("year") or "")
            title = f"{rec.get('brand') or ''} {model} {year} — {rec.get('cluster_maker') or ''} {rec.get('cluster_variant') or ''}".strip()
            model_rows.append({
                "kind": "wp34_hkmc_can_coder_model",
                "identifier": f"CANCODER-MODEL-{idx:02d}-{_slug(brand)}-{_slug(model)}",
                "title": title,
                "path": src,
                "url": data.get("source_url"),
                "chars": len(str(rec.get("functions") or "")),
                "keywords": {"cluster_maker": rec.get("cluster_maker"), "cluster_variant": rec.get("cluster_variant")},
                "content": rec.get("functions"),
                "brand": brand,
                "scope": "wp34_hkmc_can_coder_models",
                "extra": {
                    "model": model,
                    "year": year,
                    "cluster_maker": rec.get("cluster_maker"),
                    "cluster_variant": rec.get("cluster_variant"),
                    "functions": rec.get("functions"),
                    "original_confidence": rec.get("confidence"),
                    "vehicle_verified": False,
                },
                "license": rec.get("license") or lic,
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp34_hkmc_can_coder",
            })
        batch.add_rows("manuals", model_rows, source=src, license=lic, confidence=CONF, tier="wp34_hkmc_can_coder")
        opt_rows: list[dict] = []
        for idx, rec in enumerate(data.get("eol_options") or [], 1):
            if not isinstance(rec, dict):
                continue
            name = str(rec.get("name") or f"OPT-{idx}")
            opt_rows.append({
                "kind": "wp34_hkmc_can_coder_option",
                "identifier": f"CANCODER-OPT-{idx:02d}-{_slug(name)}",
                "title": name,
                "path": src,
                "url": data.get("source_url"),
                "chars": len(str(rec.get("meaning") or "")),
                "keywords": {"option": name},
                "content": rec.get("meaning"),
                "brand": "generic",
                "scope": "wp34_hkmc_can_coder_options",
                "extra": {
                    "name": name,
                    "meaning": rec.get("meaning"),
                    "original_confidence": rec.get("confidence"),
                    "vehicle_verified": False,
                },
                "license": rec.get("license") or lic,
                "confidence": _canon_conf(rec.get("confidence")),
                "tier": "wp34_hkmc_can_coder",
            })
        batch.add_rows("manuals", opt_rows, source=src, license=lic, confidence=CONF, tier="wp34_hkmc_can_coder")
        note_payload = {
            "unsupported_or_special_attention": data.get("unsupported_or_special_attention"),
            "eol_type_notes": data.get("eol_type_notes"),
            "service_functions_tabs": data.get("service_functions_tabs"),
        }
        note_rows = [{
            "kind": "wp34_hkmc_can_coder_note",
            "identifier": "CANCODER-L2-NOTES",
            "title": "CAN-CODER L2 model/option warnings and service tab coverage",
            "path": src,
            "url": data.get("source_url"),
            "chars": len(json_compact(note_payload)),
            "keywords": {"eol_types": "16/32-bit", "tabs": "CLU/BCM/IPS/MFC"},
            "content": json_compact(note_payload),
            "brand": "generic",
            "scope": "wp34_hkmc_can_coder_notes",
            "extra": {**note_payload, "vehicle_verified": False},
            "license": lic,
            "confidence": _canon_conf(data.get("confidence")),
            "tier": "wp34_hkmc_can_coder",
        }]
        batch.add_rows("manuals", note_rows, source=src, license=lic, confidence=CONF, tier="wp34_hkmc_can_coder")
        total = len(model_rows) + len(opt_rows) + len(note_rows)
        _source(
            batch, src, "wp34_hkmc_can_coder_l2_manual",
            "WP34 HKMC CAN-CODER L2 manual extract (48 supported models + 24 options + notes)",
            lic, total, tier="wp34_hkmc_can_coder",
        )
        stats["hkmc_can_coder_models"] = len(model_rows)
        stats["hkmc_can_coder_options"] = len(opt_rows)
        stats["hkmc_can_coder_notes"] = len(note_rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 HKMC CAN-CODER JSON")

    # --- 4.7 NEXPEAK function coverage (279 functions) --------------------
    for fname, tag, brand in (
        ("nexpeak_hyundai_v18_3_function_coverage.json", "HYUNDAI", "hyundai"),
        ("nexpeak_kia_v18_3_function_coverage.json", "KIA", "kia"),
    ):
        p = base / fname
        data = _read_json(p)
        if not isinstance(data, dict):
            batch.add_quarantine(_rel(data_root, p), f"missing/malformed WP34 HKMC {fname}")
            continue
        src = _rel(data_root, p)
        lic = str(data.get("license") or "public scan-tool function list PDF; local reference only")
        rows = []
        for code, name in (data.get("functions") or {}).items():
            rows.append({
                "kind": "wp34_hkmc_nexpeak_function",
                "identifier": f"NEXPEAK-{tag}-{code}",
                "title": str(name),
                "path": src,
                "url": data.get("source"),
                "chars": len(str(name)),
                "keywords": {"function_code": code, "brand": brand},
                "content": f"{code}: {name}",
                "brand": brand,
                "scope": f"wp34_hkmc_nexpeak_{brand}",
                "extra": {
                    "function_code": code,
                    "function_name": name,
                    "original_confidence": data.get("confidence"),
                    "vehicle_verified": False,
                },
                "license": lic,
                "confidence": _canon_conf(data.get("confidence")),
                "tier": "wp34_hkmc_reference",
            })
        batch.add_rows("manuals", rows, source=src, license=lic, confidence=CONF, tier="wp34_hkmc_reference")
        _source(
            batch, src, "wp34_hkmc_nexpeak_functions",
            f"WP34 NEXPEAK K1 {brand} function coverage ({len(rows)} functions)",
            lic, len(rows), tier="wp34_hkmc_reference",
        )
        stats[f"hkmc_nexpeak_{brand}_functions"] = len(rows)

    # --- 4.8 G-Scan 2026.11 support list items (2245) ---------------------
    p = base / "gscan_kia_hyundai_support_lists_2026_11.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        total_rows = 0
        for brand in ("kia", "hyundai"):
            bdata = data.get(brand) if isinstance(data.get(brand), dict) else {}
            lic = str(bdata.get("license") or "public G-Scan support list PDF; local reference only")
            rows = []
            for idx, item in enumerate(bdata.get("all_items") or [], 1):
                if not isinstance(item, dict):
                    continue
                rows.append({
                    "kind": "wp34_hkmc_gscan_support_item",
                    "identifier": f"GSCAN-{brand.upper()}-{idx:04d}",
                    "title": str(item.get("item") or ""),
                    "path": src,
                    "url": bdata.get("source_url"),
                    "chars": len(str(item.get("system") or "")),
                    "keywords": {"system": item.get("system"), "occurrences": item.get("occurrences")},
                    "content": item.get("system"),
                    "brand": brand,
                    "scope": f"wp34_hkmc_gscan_{brand}",
                    "extra": {**{k: v for k, v in item.items() if v is not None}, "vehicle_verified": False},
                    "license": item.get("license") or lic,
                    "confidence": _canon_conf(item.get("confidence")),
                    "tier": "wp34_hkmc_reference",
                })
            batch.add_rows("manuals", rows, source=src, license=lic, confidence=CONF, tier="wp34_hkmc_reference")
            total_rows += len(rows)
            stats[f"hkmc_gscan_{brand}_items"] = len(rows)
        _source(
            batch, src, "wp34_hkmc_gscan_support_items",
            "WP34 G-Scan 2026.11 Kia/Hyundai special-function support list items",
            "public G-Scan support list PDF; local reference only", total_rows,
            tier="wp34_hkmc_reference",
        )
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 HKMC G-Scan JSON")

    # --- 4.9 Car OBD read-only PID reference (93 PIDs) --------------------
    p = base / "hkmc_car_obd_readonly_dids.json"
    data = _read_json(p)
    if isinstance(data, dict):
        src = _rel(data_root, p)
        lic = str(data.get("license") or "MIT")
        modules = {}
        for m in data.get("modules") or []:
            if isinstance(m, dict) and m.get("request_can_id"):
                modules[str(m.get("request_can_id"))] = m.get("name")
        pid_rows: list[dict] = []
        seen: set[str] = set()
        for idx, pid in enumerate(data.get("pids") or [], 1):
            if not isinstance(pid, dict):
                continue
            header = str(pid.get("header") or "")
            req = str(pid.get("request") or "")
            name = str(pid.get("name") or f"PID-{idx}")
            ident = f"{header}:{req}:{name}"
            if ident in seen:
                ident = f"{ident}#{idx}"
            seen.add(ident)
            pid_rows.append({
                "kind": "wp34_hkmc_readonly_pid",
                "identifier": ident,
                "name": name,
                "description": pid.get("eq_src") or pid.get("eq"),
                "brand": "hyundai",
                "scope": "wp34_hkmc_car_obd_readonly",
                "header": header,
                "ecu": modules.get(header),
                "unit": pid.get("unit"),
                "formula": pid.get("eq"),
                "min_value": None,
                "max_value": None,
                "aliases": [name],
                "extra": {
                    "header": header,
                    "request": req,
                    "eq": pid.get("eq"),
                    "eq_src": pid.get("eq_src"),
                    "unit": pid.get("unit"),
                    "original_source": pid.get("source"),
                    "original_license": pid.get("license"),
                    "original_confidence": pid.get("confidence"),
                    "safety_note": data.get("note"),
                    "vehicle_verified": False,
                },
                "license": pid.get("license") or lic,
                "confidence": _canon_conf(pid.get("confidence")),
                "tier": "wp34_hkmc_reference",
            })
        batch.add_rows("dids_pids", pid_rows, source=src, license=lic, confidence=CONF, tier="wp34_hkmc_reference")
        _source(
            batch, src, "wp34_hkmc_car_obd_readonly_pids",
            "WP34 HKMC Car OBD read-only PID reference (93 entries; safety note: no unknown DID probes)",
            lic, len(pid_rows), tier="wp34_hkmc_reference",
        )
        stats["hkmc_car_obd_readonly_pids"] = len(pid_rows)
    else:
        batch.add_quarantine(_rel(data_root, p), "missing/malformed WP34 HKMC CAR-OBD readonly JSON")

    return stats


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    fiat = _ingest_fiat_proxi(batch, root)
    opel = _ingest_opel(batch, root)
    vag = _ingest_vag(batch, root)
    hkmc = _ingest_hkmc(batch, root)
    batch.stats.update({
        "fiat": fiat,
        "opel": opel,
        "vag": vag,
        "hkmc": hkmc,
    })
    return batch


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    counts = batch.counts()
    assert counts.get("proxi_coding", 0) >= 602 + 670 + 47 + 22 + 1, f"proxi rows missing: {counts}"
    assert counts.get("routines", 0) >= 186 + 711 + 38 + 70 + 36 + 12 + 4 + 10 + 17 + 8, f"routines missing: {counts}"
    assert counts.get("dtcs", 0) >= 10153 + 56, f"dtcs missing: {counts}"
    assert counts.get("ecu_topology", 0) >= 90, f"can ids missing: {counts}"
    assert counts.get("manuals", 0) >= 393 + 48 + 24 + 1 + 5 + 9 + 279 + 2245, f"manuals missing: {counts}"
    assert counts.get("dids_pids", 0) >= 8 + 93, f"dids missing: {counts}"
    by_kind = {}
    for table, rows in batch.rows.items():
        for row in rows:
            by_kind[(table, row.get("kind"))] = by_kind.get((table, row.get("kind")), 0) + 1
    assert by_kind.get(("proxi_coding", "wp34_fiat_proxi_byte")) == 602
    assert by_kind.get(("routines", "wp34_opel_gm_gmlan_command")) == 186
    assert by_kind.get(("proxi_coding", "wp34_opel_corsa_e_ipc_option")) == 670
    assert by_kind.get(("proxi_coding", "wp34_opel_pypsadiag_coding")) == 47
    assert by_kind.get(("routines", "wp34_opel_psa_re_routine")) == 379
    assert by_kind.get(("routines", "wp34_opel_psa_re_ioctl")) == 332
    assert by_kind.get(("routines", "wp34_opel_telematic_ehu_command")) == 38
    assert by_kind.get(("routines", "wp34_vag_vcds_label_command")) == 70
    assert by_kind.get(("routines", "wp34_vag_ross_tech_procedure")) == 36
    assert by_kind.get(("routines", "wp34_vag_j533_uds_routine")) == 12
    assert by_kind.get(("routines", "wp34_vag_al551_uds_routine")) == 4
    assert by_kind.get(("routines", "wp34_vag_scapy_uds_routine")) == 10
    assert by_kind.get(("routines", "wp34_vag_kwp1281_frame")) == 17
    decoded = sum(
        1
        for r in batch.rows.get("routines", [])
        if r.get("kind") == "gds4all_addfunction"
        and '"wp34_decoded":true' in str(r.get("options") or "")
    )
    assert decoded == 7918, f"gds4all decoded rows: {decoded}"
    assert by_kind.get(("manuals", "wp34_hkmc_gds4all_label")) == 393
    assert by_kind.get(("proxi_coding", "wp34_hkmc_acu_eol_code")) == 18
    assert by_kind.get(("proxi_coding", "wp34_hkmc_cluster_eol_example")) == 5
    for table, rows in batch.rows.items():
        for row in rows:
            assert row.get("vehicle_verified") == 0, f"{table} vehicle_verified != 0"
            assert row.get("source"), f"{table} missing source"
            assert row.get("license"), f"{table} missing license"
            assert row.get("confidence") in ALLOWED_CONFIDENCE, f"{table} bad confidence {row.get('confidence')}"
    print(f"wp34_ingest selftest counts: {json_compact(counts)}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP34 ingestor")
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
