#!/usr/bin/env python3
"""WP32 ingestor: Fiat/Alfa/Jeep IMA/DPF/oil/PROXI, Ford BMS/LFSR/EcoBlue,
GM-Opel/Saab openLAN93ng GMLAN $AE/$3B + GDS2 EGR, and VAG Ross-Tech guides.

Reads only local, gitignored files under ``data/`` (plus the committed WP32
research report for community-cited Ford EcoBlue DIDs).  Never modifies
upstream ``data/`` bytes and never uses the network.  Every emitted row keeps
``source``, ``license``, ``confidence`` and ``vehicle_verified = 0``.

Sections
--------
* Fiat / Alfa / Jeep (:mod:`data/staged/wp32_deep_hunt/fiat/fiat_ima_dpf_oil_routines_wp32.json`,
  Apache-2.0 local PSA-RE extraction):
  - 36 injector IMA DID/LID rows -> ``dids_pids`` (``wp32_fiat_injector_ima``)
  - 80 DPF/oil read DID/LID rows -> ``dids_pids`` (``wp32_fiat_dpf_oil_did``)
  - 108 DPF/service routine rows -> ``routines`` (``wp32_fiat_dpf_service_routine``)
  - 4 BCM variant data records -> ``proxi_coding`` (``wp32_fiat_bcm_proxi_did``)
* Ford:
  - sourced BMS reset sequence + tool-free fallback -> ``routines``
    (``wp32_ford_bms_reset``, GPL-3.0 Open-Source-OBDII-Scan-Tool doc)
  - vbflasher Ford 3-byte LFSR fixedbytes + algorithm -> ``seedkey_refs``
    (``ford_vbflasher_lfsr*``, GPL-3.0)
  - EcoBlue/TDCi DIDs 22 05 79 / 22 05 08 / 22 05 4B -> ``dids_pids``
    (``wp32_ford_ecoblue_did``, community-cited in WP32 report)
* GM-Opel / Saab:
  - all 12 openLAN93ng MIT clean-room repos: parsed ``$AE`` actuator tables
    -> ``routines`` (``gmlan_ae_device_control``) and ``$3B`` config bitfields
    -> ``proxi_coding`` (``gmlan_3b_config``)
  - local PabloSoage-opendash ActuatorsTest.kt GDS2-captured EGR valve ->
    ``routines`` (``gmlan_ae_device_control``, ``AE 1C 80 vv 00 00 00``)
* VW / VAG:
  - Ross-Tech procedures_and_coding.json SRI/TBA/EPB/DPF/BMS channel metadata
    -> ``routines`` (``vag_ross_tech_guide``, guided entries, no raw hex)

Usage::

    python3 -B tools/ingestors/wp32_ingest.py --selftest
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter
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

MODULE = "wp32_ingest"
CONF = "imported_unverified"
CONF_FORUM = "forum_reported"

LIC_APACHE = "Apache-2.0"
LIC_GPL3 = "GPL-3.0"
LIC_MIT = "MIT"
LIC_OPENDASH = "GPL-3.0"
LIC_UNSPEC = "unspecified"

FIAT_REL = "staged/wp32_deep_hunt/fiat/fiat_ima_dpf_oil_routines_wp32.json"
FORD_DOC_REL = "docs/WP32_HUNT_FORD_DPF_BMS_EPB.md"
FORD_BMS_REL = (
    "staged/wp32_deep_hunt/ford/Open-Source-OBDII-Scan-Tool/"
    "docs/SERVICE-PROCEDURES.md"
)
FORD_VBFLASHER_REL = "staged/wp32_deep_hunt/ford/vbflasher/ford/uds.py"
OPEL_EGR_REL = (
    "gm/wp22_deep_hunt/PabloSoage-opendash/android/src/test/java/"
    "com/varuna/opendash/obd/ActuatorsTest.kt"
)
ROSS_TECH_REL = "vag/ross-tech/procedures_and_coding.json"
OPENLAN_MANIFEST_REL = "staged/wp32_deep_hunt/opel_vw/manifest.json"

# 12 openLAN93ng MIT clean-room repositories: (relative dir, short repo key,
# module label, diagnostics TX, diagnostics RX, README license).
OPENLAN_REPOS: tuple[tuple[str, str, str, str, str, str], ...] = (
    ("jbsanderson92-openECU", "openECU", "ECM", "0x7E0", "0x7E8", LIC_MIT),
    ("openlan93ng/openTCS", "openTCS", "TCS/ESP", "0x243", "0x643", LIC_MIT),
    ("openlan93ng/openMIU", "openMIU", "MIU", "", "", LIC_MIT),
    ("openlan93ng/openBCM", "openBCM", "BCM", "0x242", "0x642", LIC_MIT),
    ("openlan93ng/openEUC", "openEUC", "UEC", "0x24F", "0x64F", LIC_MIT),
    ("openlan93ng/openREC", "openREC", "REC", "0x249", "0x649", LIC_MIT),
    ("openlan93ng/openTCM", "openTCM", "TCM", "", "", LIC_MIT),
    ("openlan93ng/openAHL", "openAHL", "AHL", "0x249", "0x649", LIC_MIT),
    ("openlan93ng/openACC", "openACC", "ACC", "0x245", "0x645", LIC_MIT),
    ("openlan93ng/openACM", "openACM", "ACM", "0x257", "0x657", LIC_MIT),
    ("openlan93ng/openEHPS", "openEHPS", "EHPS", "0x244", "", LIC_MIT),
    ("openlan93ng/openLAN93ng", "openLAN93ng", "LAN", "", "", LIC_MIT),
)


# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------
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
    except (ValueError, TypeError, OSError):
        return None


def _rel(data_root: Path, path: Path) -> str:
    try:
        return "data/" + path.resolve().relative_to(data_root.resolve()).as_posix()
    except Exception:
        return "data/" + path.relative_to(data_root).as_posix()


def _hex_id(value: Any) -> str:
    """Canonical uppercase hex identifier without 0x prefix/backticks/bold."""
    s = str(value or "").strip()
    s = s.replace("**", "").replace("`", "").strip()
    s = re.sub(r"^0[xX]", "", s)
    s = re.sub(r"[^0-9A-Fa-f]", "", s)
    return s.upper()


def _clean_cell(cell: str) -> str:
    s = str(cell or "").replace("**", "").replace("`", "")
    s = s.replace("\\|", "|")
    return re.sub(r"\s+", " ", s).strip()


def _split_md_row(line: str) -> list[str]:
    raw = line.strip()
    if not raw.startswith("|"):
        return []
    parts = raw.split("|")
    if parts and not parts[0].strip():
        parts = parts[1:]
    if parts and not parts[-1].strip():
        parts = parts[:-1]
    return [_clean_cell(p) for p in parts]


def _is_separator(cells: list[str]) -> bool:
    return bool(cells) and all(re.fullmatch(r":?-{2,}:?", c.replace(" ", "")) for c in cells)


def _extract_md_tables(text: str) -> list[tuple[list[str], list[list[str]]]]:
    """Return [(header_cells, data_rows)] for every markdown pipe table."""
    lines = text.splitlines()
    tables: list[tuple[list[str], list[list[str]]]] = []
    i = 0
    while i < len(lines):
        line = lines[i]
        if "|" not in line or not line.strip().startswith("|"):
            i += 1
            continue
        header = _split_md_row(line)
        if not header or i + 1 >= len(lines):
            i += 1
            continue
        sep = _split_md_row(lines[i + 1])
        if not _is_separator(sep):
            i += 1
            continue
        rows: list[list[str]] = []
        j = i + 2
        while j < len(lines):
            row_line = lines[j]
            if not row_line.strip().startswith("|") or "|" not in row_line:
                break
            cells = _split_md_row(row_line)
            if cells and not _is_separator(cells):
                rows.append(cells)
            j += 1
        tables.append((header, rows))
        i = j
    return tables


def _fmt_ae_command(cpid: str, param_hex: str, param_len: Any) -> str | None:
    """Compose the GMLAN $AE request byte text from CPID + param hex."""
    raw = str(param_hex or "").strip()
    if not raw or raw in ("—", "-", "–", "n/a", "N/A"):
        return None
    digits = _hex_id(raw)
    if not digits:
        return None
    try:
        plen = int(str(param_len).strip())
    except (TypeError, ValueError):
        plen = None
    if plen is not None and plen > 0:
        digits = digits.zfill(plen * 2)
    elif len(digits) % 2:
        digits = digits.zfill(len(digits) + 1)
    cpid_digits = _hex_id(cpid).zfill(2)
    payload = " ".join(digits[k : k + 2] for k in range(0, len(digits), 2))
    return f"AE {cpid_digits} {payload}".strip()


def _short_slug(text: str, limit: int = 48) -> str:
    s = re.sub(r"[^A-Za-z0-9]+", "_", str(text or "").strip().lower()).strip("_")
    return (s[:limit] or "row").strip("_")


# ---------------------------------------------------------------------------
# 1. Fiat / Alfa / Jeep WP32 staged JSON (228 Apache-2.0 records)
# ---------------------------------------------------------------------------
def _ingest_fiat(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    path = data_root / FIAT_REL
    data = _read_json(path)
    if not isinstance(data, dict):
        batch.add_quarantine(_rel(data_root, path), "missing or malformed WP32 Fiat staged JSON")
        return {}
    src = _rel(data_root, path)
    counts: Counter[str] = Counter()

    ima_rows = data.get("injector_ima_coding") or []
    for entry in ima_rows:
        if not isinstance(entry, dict):
            continue
        ident = _hex_id(entry.get("identifier"))
        if not ident:
            continue
        ecu_model = str(entry.get("ecu_model") or "").strip()
        scope = ecu_model.lower()
        protocol = str(entry.get("protocol") or "").strip()
        services = str(entry.get("services") or "").strip()
        access = str(entry.get("access") or "").strip()
        length = entry.get("length_bytes")
        name = str(entry.get("name") or f"{ecu_model} injector IMA code {ident}").strip()
        params = entry.get("params") or {}
        batch.add_row(
            "dids_pids",
            {
                "kind": "wp32_fiat_injector_ima",
                "identifier": ident,
                "name": name,
                "description": (
                    f"{ecu_model} {protocol} enact injector IMA code {entry.get('identifier')} "
                    f"({services}); {length} bytes; {access}"
                ),
                "brand": "fiat",
                "scope": scope,
                "header": protocol or None,
                "ecu": ecu_model or None,
                "unit": "bytes" if length else None,
                "formula": f"{length} raw bytes" if length else None,
                "aliases": [f"{ecu_model}:{ident}", services] if services else [f"{ecu_model}:{ident}"],
                "extra": {
                    "format": "wp32_fiat_injector_ima",
                    "work_package": "WP32",
                    "license_source": LIC_APACHE,
                    "ecu_model": ecu_model,
                    "protocol": protocol,
                    "services": services,
                    "access": access,
                    "length_bytes": length,
                    "params": params,
                    "original_source": entry.get("source"),
                    "applicable_brands": ["fiat", "alfa_romeo", "jeep"],
                    "vehicle_verified": False,
                },
            },
            source=src,
            license=LIC_APACHE,
            confidence=CONF,
            tier="wp32_deep_hunt",
        )
        counts["injector_ima_coding"] += 1

    for entry in data.get("dpf_oil_dids_lids") or []:
        if not isinstance(entry, dict):
            continue
        ident = _hex_id(entry.get("identifier"))
        if not ident:
            continue
        ecu_model = str(entry.get("ecu_model") or "").strip()
        protocol = str(entry.get("protocol") or "").strip()
        service = str(entry.get("service") or "").strip()
        access = str(entry.get("access") or "").strip()
        length = entry.get("length_bytes")
        name = str(entry.get("name") or f"{ecu_model} DPF/oil DID {ident}").strip()
        batch.add_row(
            "dids_pids",
            {
                "kind": "wp32_fiat_dpf_oil_did",
                "identifier": ident,
                "name": name,
                "description": (
                    f"{ecu_model} {protocol} {service} {entry.get('identifier')} "
                    f"({length} bytes, {access}) - {name}"
                ),
                "brand": "fiat",
                "scope": ecu_model.lower(),
                "header": protocol or None,
                "ecu": ecu_model or None,
                "unit": None,
                "aliases": [f"{ecu_model}:{ident}", f"{service} {entry.get('identifier')}".strip()],
                "extra": {
                    "format": "wp32_fiat_dpf_oil_did",
                    "work_package": "WP32",
                    "license_source": LIC_APACHE,
                    "ecu_model": ecu_model,
                    "protocol": protocol,
                    "service": service,
                    "access": access,
                    "length_bytes": length,
                    "params": entry.get("params") or {},
                    "original_source": entry.get("source"),
                    "applicable_brands": ["fiat", "alfa_romeo", "jeep"],
                    "vehicle_verified": False,
                },
            },
            source=src,
            license=LIC_APACHE,
            confidence=CONF,
            tier="wp32_deep_hunt",
        )
        counts["dpf_oil_dids_lids"] += 1

    for entry in data.get("routines") or []:
        if not isinstance(entry, dict):
            continue
        code = _hex_id(entry.get("code"))
        if not code:
            continue
        ecu_model = str(entry.get("ecu_model") or "").strip()
        controls = [str(c) for c in (entry.get("control") or []) if c]
        name = str(entry.get("name") or f"{ecu_model} routine {code}").strip()
        protocol = str(entry.get("protocol") or "").strip()
        is_uds = ecu_model.upper().endswith("_UDS") or "8DF" in ecu_model.upper() or "9DF" in ecu_model.upper() or ecu_model.upper() == "SID208" or ecu_model.upper() == "DCM62_F"
        routine_id_txt = str(entry.get("code") or code)
        rid_digits = _hex_id(routine_id_txt).zfill(2)
        if len(rid_digits) % 2:
            rid_digits = rid_digits.zfill(len(rid_digits) + 1)
        rid_bytes = " ".join(rid_digits[k : k + 2] for k in range(0, len(rid_digits), 2))
        proc_lines = [
            f"{ecu_model} RoutineControl service 0x31 routine {routine_id_txt} controls: {', '.join(controls) or 'unspecified'}.",
        ]
        if is_uds:
            proc_lines.append(
                "UDS byte forms: start=31 01 "
                + rid_bytes
                + "; stop=31 02 "
                + rid_bytes
                + "; results=31 03 "
                + rid_bytes
                + "."
            )
        else:
            proc_lines.append(
                "KWP2000 RoutineControl 0x31 routine forms: start=31 01 "
                + rid_bytes
                + "; stop=31 02 "
                + rid_bytes
                + "; results=31 03 "
                + rid_bytes
                + "."
            )
        proc_lines.append(
            "All writes/executions require SafetyMode::RealWrite (--allow-write) + live-VIN backup; vehicle_verified=false."
        )
        batch.add_row(
            "routines",
            {
                "kind": "wp32_fiat_dpf_service_routine",
                "identifier": code,
                "name": name,
                "description": (
                    f"{ecu_model} routine {entry.get('code')} ({', '.join(controls) or 'start'}); {name}"
                ),
                "ecu": ecu_model or None,
                "routine_id": routine_id_txt,
                "options": json_compact({"control": controls}),
                "procedure": "\n".join(proc_lines),
                "brand": "fiat",
                "scope": ecu_model.lower(),
                "extra": {
                    "format": "wp32_fiat_dpf_service_routine",
                    "work_package": "WP32",
                    "license_source": LIC_APACHE,
                    "ecu_model": ecu_model,
                    "code": routine_id_txt,
                    "control": controls,
                    "params": entry.get("params") or {},
                    "results": entry.get("results") or {},
                    "protocol": protocol or ("UDS" if is_uds else "KWP2000"),
                    "original_source": entry.get("source"),
                    "applicable_brands": ["fiat", "alfa_romeo", "jeep"],
                    "vehicle_verified": False,
                },
            },
            source=src,
            license=LIC_APACHE,
            confidence=CONF,
            tier="wp32_deep_hunt",
        )
        counts["routines"] += 1

    for idx, entry in enumerate(data.get("bcm_rw_dids") or []):
        if not isinstance(entry, dict):
            continue
        ident = _hex_id(entry.get("identifier"))
        if not ident:
            continue
        name = str(entry.get("name") or f"BCM data record {ident}").strip()
        length = entry.get("length_bytes")
        param_count = entry.get("param_count")
        batch.add_row(
            "proxi_coding",
            {
                "kind": "wp32_fiat_bcm_proxi_did",
                "identifier": ident,
                "brand": "fiat",
                "platform": "fiat_bcm",
                "scope": f"bcm_{ident.lower()}_{idx}",
                "byte_index": None,
                "bit_mask": None,
                "feature": name,
                "values_json": {
                    "did": entry.get("identifier"),
                    "services": entry.get("services"),
                    "access": entry.get("access"),
                    "length_bytes": length,
                    "param_count": param_count,
                    "protocol": entry.get("protocol"),
                },
                "notes": (
                    f"Fiat/Alfa/Jeep BCM PROXI variant data record {entry.get('identifier')} "
                    f"({length} bytes, {param_count} parameters, access={entry.get('access')}); "
                    "Ducato/Jumper/Boxer platform; vehicle_verified=false."
                ),
                "aliases": [f"BCM:{ident}", str(entry.get("services") or "")],
                "extra": {
                    "format": "wp32_fiat_bcm_proxi_did",
                    "work_package": "WP32",
                    "license_source": LIC_APACHE,
                    "ecu_model": entry.get("ecu_model") or "BCM",
                    "protocol": entry.get("protocol"),
                    "services": entry.get("services"),
                    "access": entry.get("access"),
                    "length_bytes": length,
                    "param_count": param_count,
                    "original_source": entry.get("source"),
                    "applicable_brands": ["fiat", "alfa_romeo", "jeep"],
                    "vehicle_verified": False,
                },
            },
            source=src,
            license=LIC_APACHE,
            confidence=CONF,
            tier="wp32_deep_hunt",
        )
        counts["bcm_rw_dids"] += 1

    total = sum(counts.values())
    if total:
        batch.add_source(
            src,
            kind="wp32_fiat_ima_dpf_oil_json",
            title="WP32 Fiat/Alfa/Jeep IMA, DPF/oil DID and routine staged extraction (Apache-2.0)",
            license=LIC_APACHE,
            confidence=CONF,
            records=total,
            notes=(
                "Local PSA-RE FIAT.full/CMM/BCM extraction: 36 IMA + 80 DPF/oil DIDs + "
                "108 routines + 4 BCM PROXI data records; vehicle_verified=false."
            ),
        )
    batch.stats["fiat"] = dict(counts)
    return dict(counts)


# ---------------------------------------------------------------------------
# 2. Ford: sourced BMS reset, vbflasher LFSR, EcoBlue/TDCi DIDs
# ---------------------------------------------------------------------------
def _ingest_ford_bms(batch: NormalizedBatch, data_root: Path) -> int:
    path = data_root / FORD_BMS_REL
    text = _read_text(path)
    if "bcm-bms-reset" not in text and "31 01 20 1A" not in text:
        return 0
    src = _rel(data_root, path)
    procedure = (
        "Ford BMS (Battery Monitoring System) reset — BCM 0x726 TX / 0x72E RX (HS-CAN 500 kbps).\n"
        "UDS sequence (Community-reported): 10 03 (extended session) -> 31 01 20 1A "
        "(RoutineControl start routine 0x201A) -> wait 15 s (TesterPresent 3E 80 keep-alive every 2 s) "
        "-> 10 01 (default session).\n"
        "Prerequisites: new fully charged battery; battery charger DISCONNECTED (Ford TSB); "
        "ignition ON, engine OFF (KOEO); doors closed; leave vehicle undisturbed ~8 hours afterwards.\n"
        "Battery type (Flooded/AGM/EFB) is NOT changed by routine 0x201A; check BCM As-Built "
        "726-04-01 / 726-05-01 first if type changed.\n"
        "Manual fallback (tool-free): 1) ignition ON, engine OFF; 2) within 10 s flash high beams "
        "5 times ending off; 3) press/release brake pedal 3 times; 4) battery warning light flashes "
        "3 times within ~15 s when reset succeeds.\n"
        "Safety: requires SafetyMode::RealWrite (--allow-write) + live-VIN backup; vehicle_verified=false."
    )
    batch.add_row(
        "routines",
        {
            "kind": "wp32_ford_bms_reset",
            "identifier": "201A",
            "name": "Ford BMS (Battery Monitoring System) Reset — BCM 0x726/0x72E",
            "description": (
                "BCM 0x726/0x72E BMS reset: 10 03 -> 31 01 20 1A -> wait 15 s -> 10 01; "
                "manual fallback: high beams 5x + brake pedal 3x within 10 s (KOEO)."
            ),
            "ecu": "BCM (BdyCM) 0x726/0x72E",
            "routine_id": "0x201A",
            "options": json_compact(
                {
                    "requests": ["10 03", "31 01 20 1A", "wait 15 s", "10 01"],
                    "keep_alive": "3E 80 every 2 s",
                    "manual_fallback": "high beams 5x, brake pedal 3x within 10 s (KOEO)",
                }
            ),
            "procedure": procedure,
            "brand": "ford",
            "scope": "bcm_0x726",
            "extra": {
                "format": "wp32_ford_bms_reset",
                "work_package": "WP32",
                "tx": "0x726",
                "rx": "0x72E",
                "routine_id": "0x201A",
                "session_sequence": ["10 03", "31 01 20 1A", "wait 15 s", "10 01"],
                "manual_fallback": [
                    "KOEO ignition ON engine OFF",
                    "flash high beams 5 times within 10 s (ending off)",
                    "press/release brake pedal 3 times",
                    "battery lamp flashes 3 times within ~15 s",
                ],
                "prerequisites": [
                    "new fully charged battery",
                    "battery charger disconnected",
                    "KOEO",
                    "doors closed",
                    "undisturbed ~8 h afterwards",
                ],
                "confidence_source": "community (Ford engineering post / f150forum / NHTSA TSB MC-10249755-0001)",
                "source_doc": src,
                "snapshot_sha_prefix": "539ab7920d28c941",
                "bmr_note": "31 01 20 1A does not change battery type",
                "vehicle_verified": False,
            },
        },
        source=src,
        license=LIC_GPL3,
        confidence=CONF,
        tier="community_reported",
    )
    batch.add_source(
        src,
        kind="wp32_ford_bms_service_procedure",
        title="Ford BMS reset service procedure (Open-Source-OBDII-Scan-Tool)",
        license=LIC_GPL3,
        confidence=CONF,
        records=1,
        notes="Community-cited Ford BMS reset 10 03 -> 31 01 20 1A -> wait 15 s -> 10 01 + tool-free fallback.",
    )
    return 1


def _ingest_ford_vbflasher(batch: NormalizedBatch, data_root: Path) -> int:
    path = data_root / FORD_VBFLASHER_REL
    text = _read_text(path)
    if not text:
        return 0
    m_block = re.search(r"fixedbytes\s*=\s*\{(.*?)\n\}", text, flags=re.S)
    fixed: dict[int, dict[int, int]] = {}
    if m_block:
        for em in re.finditer(
            r"0x([0-9A-Fa-f]+)\s*:\s*\{([^}]*)\}", m_block.group(1), flags=re.S
        ):
            ecu = int(em.group(1), 16)
            levels: dict[int, int] = {}
            for lm in re.finditer(
                r"0x([0-9A-Fa-f]+)\s*:\s*0x([0-9A-Fa-f]+)", em.group(2)
            ):
                levels[int(lm.group(1), 16)] = int(lm.group(2), 16)
            if levels:
                fixed[ecu] = levels
    init_m = re.search(r"temp1\s*=\s*0x([0-9A-Fa-f]+)", text)
    poly_m = re.search(r"\^\s*0x([0-9A-Fa-f]+)\s*\*", text)
    iter_m = re.search(r"for\s+i\s+in\s+range\((\d+)\)", text)
    init_val = int(init_m.group(1), 16) if init_m else 0xC541A9
    poly_val = int(poly_m.group(1), 16) if poly_m else 0x109028
    iterations = int(iter_m.group(1)) if iter_m else 64
    if not fixed:
        return 0
    src = _rel(data_root, path)
    common_extra = {
        "format": "wp32_ford_vbflasher_lfsr",
        "work_package": "WP32",
        "algorithm": "ford_3byte",
        "init": f"0x{init_val:06X}",
        "poly": f"0x{poly_val:06X}",
        "iterations": iterations,
        "challenge_layout": "5-byte fixedbytes + 3-byte seed reversed",
        "file": src,
        "commit": "616aa07809ca69d194836687be0582530f80e6a5",
        "license_source": LIC_GPL3,
        "vehicle_verified": False,
    }
    rows = 0
    for ecu in sorted(fixed):
        for level in sorted(fixed[ecu]):
            magic = fixed[ecu][level]
            ident = f"0X{ecu:03X}:L{level:X}:0X{magic:06X}"
            batch.add_row(
                "seedkey_refs",
                {
                    "kind": "ford_vbflasher_lfsr_fixedbytes",
                    "identifier": ident,
                    "name": f"Ford ECU 0x{ecu:03X} security level 0x{level:02X} (vbflasher fixedbytes)",
                    "provider": "vbflasher",
                    "access_level": f"0x{level:02x}",
                    "seed_length": 3,
                    "key_length": 3,
                    "brand": "ford",
                    "scope": "ford_uds_py",
                    "keys": [f"0x{magic:06X}", "ford_3byte"],
                    "aliases": [f"0x{ecu:03X}", f"level={level}"],
                    "extra": {
                        **common_extra,
                        "tx": f"0x{ecu:03X}",
                        "level": f"0x{level:02x}",
                        "magic": f"0x{magic:06X}",
                    },
                },
                source=src,
                license=LIC_GPL3,
                confidence=CONF,
                tier="upstream_source",
            )
            rows += 1
    # One algorithm-level reference row as well.
    batch.add_row(
        "seedkey_refs",
        {
            "kind": "ford_vbflasher_lfsr",
            "identifier": f"FORD_3BYTE_LFSR_0X{init_val:06X}_0X{poly_val:06X}",
            "name": "Ford 3-byte LFSR seed-key algorithm (vbflasher upstream source)",
            "provider": "vbflasher",
            "access_level": None,
            "seed_length": 3,
            "key_length": 3,
            "brand": "ford",
            "scope": "ford_uds_py",
            "keys": [f"0x{init_val:06X}", f"0x{poly_val:06X}", "ford_3byte"],
            "aliases": ["ford_3byte", "vbflasher", "LFSR"],
            "extra": {
                **common_extra,
                "name": "24-bit Galois LFSR keygen (unchanged from ford_uds_studio upstream)",
            },
        },
        source=src,
        license=LIC_GPL3,
        confidence=CONF,
        tier="upstream_source",
    )
    rows += 1
    batch.add_source(
        src,
        kind="wp32_ford_vbflasher_uds",
        title="vbflasher ford/uds.py (GPL-3.0 Ford LFSR seed-key + VBF routine refs)",
        license=LIC_GPL3,
        confidence=CONF,
        records=rows,
        notes=(
            "Original upstream of Ford 3-byte LFSR (init 0xC541A9, poly 0x109028, 64 iterations) "
            "and fixedbytes for 0x703/0x726/0x727/0x730/0x731/0x760."
        ),
    )
    return rows


def _ingest_ford_dids(batch: NormalizedBatch, data_root: Path) -> int:
    # Community-cited in the committed WP32 Ford report (CSS Electronics Ford
    # Transit/EcoBlue reference; 22 05 4B also present in OBDb).
    doc = (data_root.parent / FORD_DOC_REL).resolve()
    if not doc.is_file():
        return 0
    src = FORD_DOC_REL
    src_path = doc
    dids = (
        (
            "0579",
            "DPF_SOOT_LOAD",
            "EcoBlue/TDCi DPF soot load (%) read via UDS 22 05 79 on PCM 0x7E0/0x7E8 "
            "(CSS Electronics Ford Transit/EcoBlue community reference).",
            "%",
            None,
        ),
        (
            "0508",
            "CALC_SOOT_OIL",
            "EcoBlue/TDCi calculated soot in engine oil / oil dilution read via UDS "
            "22 05 08 on PCM 0x7E0/0x7E8 (CSS Electronics Ford Transit/EcoBlue community reference).",
            None,
            None,
        ),
        (
            "054B",
            "PCM_ENG_OIL_LIFE_REM",
            "EcoBlue/TDCi engine oil life remaining (%) read via UDS 22 05 4B on PCM "
            "0x7E0/0x7E8; OBDb reports 56 rows (clamp A, max=100).",
            "%",
            "clamp(A, max=100)",
        ),
    )
    rows = 0
    for did, name, desc, unit, formula in dids:
        batch.add_row(
            "dids_pids",
            {
                "kind": "wp32_ford_ecoblue_did",
                "identifier": did,
                "name": name,
                "description": desc,
                "brand": "ford",
                "scope": "ecoblue_tdci_0x7e0",
                "header": "7E0",
                "ecu": "PCM",
                "unit": unit,
                "formula": formula,
                "aliases": [f"22 {did[:2]} {did[2:]}", f"22{did}"],
                "extra": {
                    "format": "wp32_ford_ecoblue_did",
                    "work_package": "WP32",
                    "service": "22",
                    "did": did,
                    "request": f"22 {did[:2]} {did[2:]}",
                    "tx": "0x7E0",
                    "rx": "0x7E8",
                    "reference": "CSS Electronics Ford Transit/EcoBlue (community)",
                    "source_doc": FORD_DOC_REL,
                    "vehicle_verified": False,
                },
            },
            source=src_path,
            license=LIC_GPL3,
            confidence=CONF,
            tier="community_reported",
        )
        rows += 1
    batch.add_source(
        src_path,
        kind="wp32_ford_ecoblue_did_doc",
        title="WP32 Ford deep hunt report (EcoBlue/TDCi DID citations)",
        license=LIC_GPL3,
        confidence=CONF,
        records=rows,
        notes="Committed WP32 research report; community-cited CSS Electronics Ford Transit DIDs.",
    )
    return rows


# ---------------------------------------------------------------------------
# 3. GM-Opel / Saab openLAN93ng $AE/$3B + GDS2 EGR
# ---------------------------------------------------------------------------
def _ingest_openlan93ng(batch: NormalizedBatch, data_root: Path) -> dict[str, int]:
    manifest_path = data_root / OPENLAN_MANIFEST_REL
    manifest = _read_json(manifest_path)
    commits: dict[str, dict[str, Any]] = {}
    if isinstance(manifest, dict):
        for entry in manifest.get("entries") or []:
            if isinstance(entry, dict) and entry.get("path"):
                commits[str(entry["path"])] = entry
    counts: Counter[str] = Counter()
    base = data_root / "staged/wp32_deep_hunt/opel_vw"

    for rel_dir, repo_key, module, tx, rx, lic in OPENLAN_REPOS:
        repo_dir = base / rel_dir
        readme = repo_dir / "README.md"
        text = _read_text(readme)
        if not text:
            continue
        src = _rel(data_root, readme)
        manifest_path_key = "data/staged/wp32_deep_hunt/opel_vw/" + rel_dir
        meta = commits.get(manifest_path_key) or {}
        commit = str(meta.get("commit") or "")
        source_url = str(meta.get("source_url") or "")
        repo_rows = 0

        tables = _extract_md_tables(text)

        # ---- $AE DeviceControl actuator tables -> routines ----
        for header, rows in tables:
            if not header or header[0].strip().upper() != "CPID":
                continue
            hlow = [h.lower() for h in header]
            if not any("actuator" in h or "control function" in h for h in hlow):
                continue
            if any("valid range" in h for h in hlow):
                continue
            # Resolve column indexes (consistent across the openLAN suite).
            idx = {name: i for i, name in enumerate(hlow)}
            def _col(cells: list[str], *needles: str) -> str:
                for needle in needles:
                    for i, h in enumerate(hlow):
                        if needle in h and i < len(cells):
                            return cells[i]
                return ""
            for row_i, cells in enumerate(rows):
                if len(cells) < 3:
                    continue
                cpid_raw = _col(cells, "cpid")
                cpid = _hex_id(cpid_raw)
                if not cpid:
                    continue
                func = _col(cells, "actuator", "control function") or f"{module} actuator CPID {cpid}"
                param_len = _col(cells, "param_len", "param len")
                activate = _col(cells, "activate")
                release = _col(cells, "release")
                session = _col(cells, "session")
                gate = _col(cells, "$27", "27 gate")
                keepalive = _col(cells, "keep-alive", "keep alive")
                try:
                    plen_val: Any = int(param_len) if param_len.strip().isdigit() else param_len
                except Exception:
                    plen_val = param_len
                act_cmd = _fmt_ae_command(cpid, activate, plen_val)
                rel_cmd = _fmt_ae_command(cpid, release, plen_val)
                cmd_desc = []
                if act_cmd:
                    cmd_desc.append(f"activate={act_cmd}")
                if rel_cmd:
                    cmd_desc.append(f"release={rel_cmd}")
                procedure = (
                    f"{module} GMLAN $AE DeviceControl CPID 0x{cpid} ({func}). "
                    f"param_len={param_len or '-'}; activate={activate or '-'}; release={release or '-'}; "
                    f"session={session or '-'}; $27 gate={gate or '-'}; keep-alive={keepalive or '-'}. "
                    + (f"Request bytes: {'; '.join(cmd_desc)}. " if cmd_desc else "")
                    + "All actuator overrides are write-class (SafetyMode::RealWrite) and vehicle_verified=false."
                )
                batch.add_row(
                    "routines",
                    {
                        "kind": "gmlan_ae_device_control",
                        "identifier": cpid,
                        "name": func,
                        "description": (
                            f"{module} GMLAN $AE DeviceControl CPID 0x{cpid}: {func} "
                            f"(param_len={param_len or '-'}, activate={activate or '-'}, release={release or '-'})"
                        ),
                        "ecu": f"{module} {tx}/{rx}".strip(),
                        "routine_id": f"0x{cpid}",
                        "options": json_compact(
                            {
                                "param_len": plen_val,
                                "activate": activate,
                                "release": release,
                                "session": session,
                                "security_access": gate,
                                "keep_alive": keepalive,
                            }
                        ),
                        "procedure": procedure,
                        "brand": "saab",
                        "scope": f"{repo_key}:ae:{row_i:03d}",
                        "extra": {
                            "format": "gmlan_ae_device_control",
                            "work_package": "WP32",
                            "lane": "gm_opel",
                            "brand_family": ["gm", "opel", "saab"],
                            "repo": repo_key,
                            "repo_dir": rel_dir,
                            "repo_commit": commit,
                            "source_url": source_url,
                            "module": module,
                            "tx": tx or None,
                            "rx": rx or None,
                            "cpid": f"0x{cpid}",
                            "function": func,
                            "param_len": plen_val,
                            "activate": activate,
                            "release": release,
                            "activate_cmd": act_cmd,
                            "release_cmd": rel_cmd,
                            "session": session,
                            "security_access": gate,
                            "keep_alive": keepalive,
                            "license_source": lic,
                            "vehicle_verified": False,
                        },
                    },
                    source=src,
                    license=lic,
                    confidence=CONF,
                    tier="community_spec",
                )
                counts["ae"] += 1
                repo_rows += 1

        # ---- $3B THALIS configuration bitfields -> proxi_coding ----
        for header, rows in tables:
            if not header or header[0].strip().upper() != "DID":
                continue
            hlow = [h.lower() for h in header]
            if not any("len" in h for h in hlow) and not any("mask" in h for h in hlow):
                continue
            if not any("configuration" in h or "parameter" in h for h in hlow):
                continue
            for row_i, cells in enumerate(rows):
                if len(cells) < 5:
                    continue
                def _col3(cells: list[str], *needles: str) -> str:
                    for needle in needles:
                        for i, h in enumerate(hlow):
                            if needle in h and i < len(cells):
                                return cells[i]
                    return ""
                did_raw = _col3(cells, "did")
                did = _hex_id(did_raw)
                if not did:
                    continue
                length_raw = _col3(cells, "len")
                byte_raw = _col3(cells, "byte")
                mask_raw = _col3(cells, "mask")
                param = _col3(cells, "configuration", "parameter")
                options_txt = _col3(cells, "option", "encoded")
                session = _col3(cells, "session")
                gate = _col3(cells, "$27", "27 gate")
                try:
                    byte_idx = int(re.sub(r"[^0-9]", "", byte_raw) or row_i)
                except ValueError:
                    byte_idx = row_i
                mask_m = re.search(r"0[xX]([0-9A-Fa-f]+)", mask_raw)
                mask = f"0x{mask_m.group(1).upper()}" if mask_m else (mask_raw or None)
                shift_m = re.search(r">>\s*(\d+)", mask_raw)
                shift = f">>{shift_m.group(1)}" if shift_m else None
                try:
                    length_val = int(re.sub(r"[^0-9]", "", length_raw)) if length_raw else None
                except ValueError:
                    length_val = None
                feature = param or f"{module} $3B DID 0x{did} byte {byte_idx}"
                batch.add_row(
                    "proxi_coding",
                    {
                        "kind": "gmlan_3b_config",
                        "identifier": did,
                        "brand": "saab",
                        "platform": module,
                        "scope": f"{repo_key}:b{byte_idx}:{mask or 'none'}:{row_i:03d}",
                        "byte_index": byte_idx,
                        "bit_mask": mask,
                        "feature": feature,
                        "values_json": {
                            "did": f"0x{did}",
                            "length_bytes": length_val,
                            "byte": byte_idx,
                            "mask": mask,
                            "shift": shift,
                            "encoded_options": options_txt,
                            "session": session,
                            "security_access": gate,
                        },
                        "notes": (
                            f"{module} GMLAN $3B THALIS write DID 0x{did} (len={length_raw or '-'}) "
                            f"byte {byte_idx} mask {mask or '-'} {shift or ''}: {feature} -> "
                            f"{options_txt or '-'} (session={session or '-'}, $27={gate or '-'}); vehicle_verified=false."
                        ),
                        "aliases": [f"3B {did}", f"{module}:{did}", feature],
                        "extra": {
                            "format": "gmlan_3b_config",
                            "work_package": "WP32",
                            "lane": "gm_opel",
                            "brand_family": ["gm", "opel", "saab"],
                            "repo": repo_key,
                            "repo_dir": rel_dir,
                            "repo_commit": commit,
                            "source_url": source_url,
                            "module": module,
                            "did": f"0x{did}",
                            "length_bytes": length_val,
                            "byte": byte_idx,
                            "mask": mask,
                            "shift": shift,
                            "encoded_options": options_txt,
                            "session": session,
                            "security_access": gate,
                            "license_source": lic,
                            "vehicle_verified": False,
                        },
                    },
                    source=src,
                    license=lic,
                    confidence=CONF,
                    tier="community_spec",
                )
                counts["3b"] += 1
                repo_rows += 1

        batch.add_source(
            src,
            kind="wp32_openlan93ng_readme",
            title=f"openLAN93ng {repo_key} clean-room GMLAN spec ({module})",
            license=lic,
            confidence=CONF,
            records=repo_rows,
            url=source_url or None,
            notes=(
                f"MIT clean-room Saab 9-3/GM Epsilon spec; parsed $AE actuator and $3B "
                f"configuration tables ({repo_rows} rows); vehicle_verified=false."
            ),
        )
    batch.stats["openlan93ng"] = dict(counts)
    return dict(counts)


def _ingest_opel_egr(batch: NormalizedBatch, data_root: Path) -> int:
    path = data_root / OPEL_EGR_REL
    text = _read_text(path)
    if "EGR" not in text or "AE" not in text:
        return 0
    src = _rel(data_root, path)
    procedure = (
        "GMLAN $AE DeviceControl EGR valve command captured from GDS2 on Opel/GM ECM 0x7E0/0x7E8.\n"
        "Bytes: AE 1C 80 vv 00 00 00 (CPID 0x1C, 0x80 = commanded, vv = value byte).\n"
        "Range 0..100 %, scale 0.3922 %/count; verified capture bytes: 50% -> 0x7F, 95% -> 0xF2, "
        "clamped to 0..FF.\n"
        "Source test asserts exact byte arrays in PabloSoage-opendash ActuatorsTest.kt; "
        "requires SafetyMode::RealWrite (--allow-write), engine idle/parked; vehicle_verified=false."
    )
    batch.add_row(
        "routines",
        {
            "kind": "gmlan_ae_device_control",
            "identifier": "1C",
            "name": "Opel/GM ECM EGR Valve (GDS2 capture)",
            "description": (
                "Opel/GM ECM 0x7E0 GDS2-captured EGR valve: AE 1C 80 vv 00 00 00; "
                "range 0..100 %, scale 0.3922 %/count (50% -> 0x7F, 95% -> 0xF2)."
            ),
            "ecu": "ECM 0x7E0/0x7E8",
            "routine_id": "0x1C",
            "options": json_compact(
                {
                    "control": "AE 1C 80 vv 00 00 00",
                    "range": {"min": 0, "max": 100, "scale": 0.3922, "unit": "%"},
                    "capture_points": {"50%": "0x7F", "95%": "0xF2"},
                }
            ),
            "procedure": procedure,
            "brand": "opel",
            "scope": "pablo_opendash:actuators_test_kt:egr",
            "extra": {
                "format": "gmlan_ae_device_control",
                "work_package": "WP32",
                "lane": "gm_opel",
                "brand_family": ["gm", "opel"],
                "repo": "PabloSoage-opendash",
                "module": "ECM",
                "tx": "0x7E0",
                "rx": "0x7E8",
                "cpid": "0x1C",
                "control": "80 vv 00 00 00",
                "full_command": "AE 1C 80 vv 00 00 00",
                "range": {"min": 0, "max": 100, "scale_per_count": 0.3922, "unit": "%"},
                "evidence": "GDS2 capture asserted in ActuatorsTest.kt (50% -> 0x7F, 95% -> 0xF2)",
                "source_file": src,
                "license_source": LIC_OPENDASH,
                "vehicle_verified": False,
            },
        },
        source=src,
        license=LIC_OPENDASH,
        confidence=CONF,
        tier="gds2_capture",
    )
    batch.add_source(
        src,
        kind="wp32_opel_egr_gds2_capture",
        title="PabloSoage-opendash ActuatorsTest.kt GDS2 EGR valve capture",
        license=LIC_OPENDASH,
        confidence=CONF,
        records=1,
        notes="GDS2-captured Opel/GM ECM EGR valve AE 1C 80 vv 00 00 00 (0.3922 %/count).",
    )
    return 1


# ---------------------------------------------------------------------------
# 4. VW / VAG Ross-Tech guided channel metadata
# ---------------------------------------------------------------------------
def _ingest_vag_guides(batch: NormalizedBatch, data_root: Path) -> int:
    path = data_root / ROSS_TECH_REL
    data = _read_json(path)
    if not isinstance(data, dict):
        return 0
    pages = data.get("pages") or []
    by_title: dict[str, str] = {}
    for page in pages:
        if isinstance(page, dict):
            title = str(page.get("title") or "").strip()
            if title:
                by_title[title] = str(page.get("summary") or "")
    src = _rel(data_root, path)
    base_url = str(data.get("source") or "https://wiki.ross-tech.com")

    def _page_excerpt(title: str, limit: int = 900) -> str:
        text = by_title.get(title, "")
        text = re.sub(r"<br\s*/?>", "\n", text, flags=re.I)
        text = re.sub(r"'{2,}", "", text)
        text = re.sub(r"\[/?[^\]]+\]", "", text)
        text = re.sub(r"\s+", " ", text).strip()
        return text[:limit]

    guides: list[dict[str, Any]] = [
        {
            "identifier": "SRI_KWP2000_17_CHANNELS",
            "name": "VAG SRI Reset — KWP2000 17-Instruments channel guide",
            "description": (
                "Ross-Tech guided SRI (Service Reminder Interval) reset metadata for KWP2000 "
                "17-Instruments: channel 02 (Reset=0), 40 (km since service ×100), "
                "41 (days since service), 42 (min km), 43 (max km), 45 (oil quality)."
            ),
            "procedure": (
                "Ross-Tech SRI Reset guided procedure (17-Instruments, KWP2000): read adaptation "
                "channels 40/41/42/43/45 and reset channel 02=0 via VCDS [SRI Reset] or Adaptation. "
                "Raw KWP hex frames require ODIS/VCDS trace capture; vehicle_verified=false.\n"
                f"Ross-Tech page synopsis: {_page_excerpt('SRI Reset Procedure')}"
            ),
            "options": json_compact(
                {
                    "protocol": "KWP2000",
                    "module": "17-Instruments",
                    "channels": {
                        "02": "Reset (0 = reset)",
                        "40": "km since service ×100",
                        "41": "days since service",
                        "42": "min km",
                        "43": "max km",
                        "45": "oil quality",
                    },
                }
            ),
            "extra": {
                "format": "vag_ross_tech_guide",
                "work_package": "WP32",
                "category": "SRI",
                "protocol": "KWP2000",
                "module": "17-Instruments",
                "channels": ["02", "40", "41", "42", "43", "45"],
                "raw_hex_available": False,
                "page_titles": ["SRI Reset Procedure"],
                "source_url": base_url,
                "vehicle_verified": False,
            },
        },
        {
            "identifier": "WIV_ESI_UDS_17_IDE",
            "name": "VAG WIV/ESI Service Reset — UDS 17-Instruments IDE guide",
            "description": (
                "Ross-Tech / ODIS guided WIV/ESI metadata for UDS 17-Instruments (0x714/0x77E): "
                "IDE00342 (ESI: Resetting ESI -> Reset), IDE03349 (max distance until next "
                "mileage-related inspection), IDE03351/IDE03352 (distance/time since last)."
            ),
            "procedure": (
                "UDS 17-Instruments (0x714 / 0x77E): extended session, read/write IDE00342 "
                "('ESI: Resetting ESI' -> Reset) with IDE03349 (FIX max distance) and "
                "IDE03351/IDE03352 (distance/time since last inspection). Raw 0x2E/0x31 "
                "2-byte DID mapping is not published in open GitHub; needs ODX/VCDS trace capture. "
                "vehicle_verified=false."
            ),
            "options": json_compact(
                {
                    "protocol": "UDS",
                    "module": "17-Instruments",
                    "tx_rx": "0x714/0x77E",
                    "ide": {
                        "IDE00342": "ESI: Resetting ESI -> Reset",
                        "IDE03349": "FIX: Max distance until next mileage-related inspection",
                        "IDE03351": "Distance since last inspection",
                        "IDE03352": "Time since last inspection",
                    },
                }
            ),
            "extra": {
                "format": "vag_ross_tech_guide",
                "work_package": "WP32",
                "category": "WIV_ESI",
                "protocol": "UDS",
                "module": "17-Instruments",
                "tx": "0x714",
                "rx": "0x77E",
                "ide": ["IDE00342", "IDE03349", "IDE03351", "IDE03352"],
                "raw_hex_available": False,
                "page_titles": ["SRI Reset Procedure"],
                "source_url": base_url,
                "vehicle_verified": False,
            },
        },
        {
            "identifier": "TBA_01_ENGINE_BASICSETTINGS",
            "name": "VAG Throttle Body Alignment (TBA) guide",
            "description": (
                "Ross-Tech Throttle Body Alignment (TBA) guided procedure for VW/Audi DBW "
                "gasoline engines: 01-Engine Basic Settings, cycle throttle through idle/part/WOT "
                "to relearn positions; prerequisites no DTCs, battery >= 11.5 V, throttle at idle."
            ),
            "procedure": (
                "VAG TBA guided procedure (01-Engine): ignition ON/engine OFF, no engine DTCs, "
                "battery >= 11.5 V, throttle at idle, transmission in P/N, A/C off, coolant at "
                "operating temp; run Basic Settings group 060 and observe ADP OK / throttle "
                "adaptation fields. Raw KWP/UDS hex frames not published. vehicle_verified=false.\n"
                f"Ross-Tech page synopsis: {_page_excerpt('Throttle Body Alignment (TBA)')}"
            ),
            "options": json_compact(
                {
                    "protocol": "KWP2000/UDS",
                    "module": "01-Engine",
                    "basic_settings_group": "060",
                    "prerequisites": [
                        "no engine DTCs",
                        "battery >= 11.5 V",
                        "throttle at idle",
                        "engine off / ignition on",
                    ],
                }
            ),
            "extra": {
                "format": "vag_ross_tech_guide",
                "work_package": "WP32",
                "category": "TBA",
                "protocol": "KWP2000/UDS",
                "module": "01-Engine",
                "basic_settings_group": "060",
                "raw_hex_available": False,
                "page_titles": ["Throttle Body Alignment (TBA)"],
                "source_url": base_url,
                "vehicle_verified": False,
            },
        },
        {
            "identifier": "EPB_MQB_03ABS_40168",
            "name": "VAG MQB EPB Service Mode — 03-ABS Security Access 40168 guide",
            "description": (
                "Ross-Tech guided EPB service mode: MQB Golf 7/Octavia 03-ABS Brakes (0x713/0x77D) "
                "Security Access 40168, Basic Settings Start/End lining change mode, DTC C1011; "
                "older PQ35 uses 53-Parking Brake."
            ),
            "procedure": (
                "VAG MQB EPB service procedure: connect 03-ABS Brakes (0x713/0x77D, Golf VII / "
                "Octavia MQB), Security Access - 16 login 40168, Basic Settings - 04 "
                "Start lining change mode / End lining change mode, then clear/check DTC C1011. "
                "For PQ35 cars use address 53 - Parking Brake. Do not run with brake calipers "
                "disassembled; battery charger connected. Raw hex not published in open GitHub; "
                "vehicle_verified=false.\n"
                f"Ross-Tech page synopsis: {_page_excerpt('VW Golf VII (5G/AU) ABS Brakes')}"
            ),
            "options": json_compact(
                {
                    "protocol": "UDS",
                    "module": "03-ABS Brakes",
                    "tx_rx": "0x713/0x77D",
                    "platform": "MQB",
                    "security_access": "40168",
                    "basic_settings": [
                        "Start lining change mode",
                        "End lining change mode",
                    ],
                    "dtc": "C1011",
                    "legacy_module": "53-Parking Brake (PQ35)",
                }
            ),
            "extra": {
                "format": "vag_ross_tech_guide",
                "work_package": "WP32",
                "category": "EPB",
                "protocol": "UDS",
                "module": "03-ABS Brakes",
                "platform": "MQB",
                "tx": "0x713",
                "rx": "0x77D",
                "security_access": "40168",
                "raw_hex_available": False,
                "page_titles": [
                    "VW Golf VII (5G/AU) ABS Brakes",
                    "Working on the Electro-Mechanical Parking Brake (EPB)",
                    "VW Passat (3C) Parking Brake",
                ],
                "source_url": base_url,
                "vehicle_verified": False,
            },
        },
        {
            "identifier": "DPF_EMERGENCY_REGEN_01_ENGINE",
            "name": "VAG DPF Emergency Regeneration — 01-Engine Coding-II guide",
            "description": (
                "Ross-Tech guided diesel particle filter emergency regeneration: 01-Engine "
                "Coding-II login 21295 (1.4/1.9/2.0 R4 & 2.5 R5 PD/PPD-TDI) or 10016 "
                "(some 3.0 V6 / 4.2 V8 TDI), MVB groups 070 & 075, driving-cycle prerequisites."
            ),
            "procedure": (
                "VAG DPF emergency regeneration guided procedure (01-Engine): prerequisites "
                "ignition ON, engine ON at idle, coolant > 50 C, particle filter load below "
                "spec (MVB 075 field 3), consumers ON; [Coding-II - 11] enter 21295 (or 10016 on "
                "3.0 V6 / 4.2 V8 TDI pages), then [Meas. Blocks - 08] groups 070 and 075; drive "
                "30-60 km/h / 1500-2500 rpm for 15-20 min with EGT before turbo > 700 C. "
                "Raw hex frames not published; vehicle_verified=false.\n"
                f"Ross-Tech page synopsis: {_page_excerpt('Diesel Particle Filter Emergency Regeneration')}"
            ),
            "options": json_compact(
                {
                    "protocol": "KWP2000",
                    "module": "01-Engine",
                    "coding_ii_login": ["21295", "10016"],
                    "measuring_value_blocks": [70, 75],
                    "prerequisites": [
                        "coolant > 50 C",
                        "PF load below spec",
                        "consumers ON",
                        "driving cycle 30-60 km/h / 1500-2500 rpm / 15-20 min",
                    ],
                }
            ),
            "extra": {
                "format": "vag_ross_tech_guide",
                "work_package": "WP32",
                "category": "DPF",
                "protocol": "KWP2000",
                "module": "01-Engine",
                "coding_ii_login": ["21295", "10016"],
                "mvb_groups": [70, 75],
                "raw_hex_available": False,
                "page_titles": [
                    "Diesel Particle Filter Emergency Regeneration",
                    "2.0L CR TDI",
                    "3.0l V6 TDI (BKS/BMK/BUN)",
                    "4.2l V8 TDI (BMC/BTR/BVN)",
                ],
                "source_url": base_url,
                "vehicle_verified": False,
            },
        },
        {
            "identifier": "BMS_BATTERY_REPLACEMENT_CODING",
            "name": "VAG Battery Replacement / BMS coding guide",
            "description": (
                "Ross-Tech guided battery replacement / BMS coding: 61-Battery Regulation "
                "(4F0-910-181) battery coding (part number, serial, vendor); MQB/other chassis "
                "use Battery Replacement adaptations; key ON engine OFF before coding."
            ),
            "procedure": (
                "VAG battery replacement guided procedure: install new VW/Audi battery (valid "
                "part number, 10-digit serial, vendor code); key ON engine OFF; for separate "
                "battery management module select 61-Battery Regulation -> Coding - 07 -> "
                "Battery Coding and enter part/serial/vendor; for MQB/other vehicles use "
                "Battery Replacement adaptation procedure (see Ross-Tech page). "
                "Raw hex frames not published; vehicle_verified=false.\n"
                f"Ross-Tech page synopsis: {_page_excerpt('Battery Replacement')}"
            ),
            "options": json_compact(
                {
                    "protocol": "KWP2000/UDS",
                    "module": "61-Battery Regulation / BMS",
                    "coding_fields": ["battery_part_number", "battery_serial", "battery_vendor"],
                    "prerequisites": ["new battery installed", "key ON engine OFF"],
                }
            ),
            "extra": {
                "format": "vag_ross_tech_guide",
                "work_package": "WP32",
                "category": "BMS",
                "protocol": "KWP2000/UDS",
                "module": "61-Battery Regulation",
                "raw_hex_available": False,
                "page_titles": ["Battery Replacement"],
                "source_url": base_url,
                "vehicle_verified": False,
            },
        },
    ]

    rows = 0
    for entry in guides:
        batch.add_row(
            "routines",
            {
                "kind": "vag_ross_tech_guide",
                "identifier": entry["identifier"],
                "name": entry["name"],
                "description": entry["description"],
                "ecu": entry["extra"].get("module"),
                "routine_id": None,
                "options": entry["options"],
                "procedure": entry["procedure"],
                "brand": "vag",
                "scope": "ross_tech_procedures",
                "extra": entry["extra"],
            },
            source=src,
            license=LIC_UNSPEC,
            confidence=CONF,
            tier="guide",
        )
        rows += 1
    if rows:
        batch.add_source(
            src,
            kind="wp32_vag_ross_tech_guides",
            title="Ross-Tech procedures_and_coding.json SRI/TBA/EPB/DPF/BMS guided metadata",
            license=LIC_UNSPEC,
            confidence=CONF,
            records=rows,
            notes=(
                "6 guided VAG service entries (SRI KWP2000 channels, WIV/ESI IDE, TBA, "
                "MQB EPB 40168, DPF emergency regen, BMS battery replacement); raw hex not published."
            ),
        )
    return rows


# ---------------------------------------------------------------------------
# Entry point
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    fiat = _ingest_fiat(batch, root)
    ford_bms = _ingest_ford_bms(batch, root)
    ford_lfsr = _ingest_ford_vbflasher(batch, root)
    ford_dids = _ingest_ford_dids(batch, root)
    openlan = _ingest_openlan93ng(batch, root)
    egr = _ingest_opel_egr(batch, root)
    vag = _ingest_vag_guides(batch, root)

    batch.stats.update(
        {
            "fiat": fiat,
            "ford_bms_routines": ford_bms,
            "ford_vbflasher_seedkey_refs": ford_lfsr,
            "ford_ecoblue_dids": ford_dids,
            "openlan93ng": openlan,
            "opel_egr_routines": egr,
            "vag_ross_tech_guides": vag,
        }
    )
    return batch


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    counts = batch.counts()
    # Fiat 228 records
    fiat_ima = sum(1 for r in batch.rows["dids_pids"] if r.get("kind") == "wp32_fiat_injector_ima")
    fiat_dpf = sum(1 for r in batch.rows["dids_pids"] if r.get("kind") == "wp32_fiat_dpf_oil_did")
    fiat_rout = sum(1 for r in batch.rows["routines"] if r.get("kind") == "wp32_fiat_dpf_service_routine")
    fiat_bcm = sum(1 for r in batch.rows["proxi_coding"] if r.get("kind") == "wp32_fiat_bcm_proxi_did")
    assert fiat_ima == 36, f"fiat IMA expected 36, got {fiat_ima}"
    assert fiat_dpf == 80, f"fiat DPF/oil expected 80, got {fiat_dpf}"
    assert fiat_rout == 108, f"fiat routines expected 108, got {fiat_rout}"
    assert fiat_bcm == 4, f"fiat BCM proxi expected 4, got {fiat_bcm}"
    # Ford
    assert any(r.get("kind") == "wp32_ford_bms_reset" for r in batch.rows["routines"]), "Ford BMS row missing"
    lfsr = [r for r in batch.rows["seedkey_refs"] if str(r.get("kind", "")).startswith("ford_vbflasher")]
    assert len(lfsr) == 12, f"vbflasher seedkey rows expected 12, got {len(lfsr)}"
    ecoblue = [r for r in batch.rows["dids_pids"] if r.get("kind") == "wp32_ford_ecoblue_did"]
    assert len(ecoblue) == 3, f"Ford EcoBlue DIDs expected 3, got {len(ecoblue)}"
    # openLAN93ng
    ae = [r for r in batch.rows["routines"] if r.get("kind") == "gmlan_ae_device_control"]
    b3 = [r for r in batch.rows["proxi_coding"] if r.get("kind") == "gmlan_3b_config"]
    assert len(ae) == 121, f"GMLAN $AE rows expected 121 (120 openLAN + 1 EGR), got {len(ae)}"
    assert len(b3) == 163, f"GMLAN $3B rows expected 163, got {len(b3)}"
    assert any(
        r.get("identifier") == "1C" and "AE 1C 80" in (r.get("procedure") or "")
        for r in ae
    ), "GDS2 EGR row missing"
    # VAG guides
    vag = [r for r in batch.rows["routines"] if r.get("kind") == "vag_ross_tech_guide"]
    assert len(vag) == 6, f"VAG guides expected 6, got {len(vag)}"
    assert all(r.get("vehicle_verified") == 0 for table in batch.rows.values() for r in table)
    print(f"wp32_ingest selftest counts: {json_compact(counts)}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="WP32 ingestor")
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
