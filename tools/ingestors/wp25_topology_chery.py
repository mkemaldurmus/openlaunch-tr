#!/usr/bin/env python3
"""WP25/WP26 ingestor: Chery/Jaecoo DIDs + verified ECU TX/RX topologies.

Reads only local, gitignored files under ``data/`` (never writes upstream
``data/`` bytes, never touches the network, stdlib only) and emits a
:class:`NormalizedBatch` following ``tools/ingestors/common.py``.  Every row
keeps ``source``, ``license``, ``confidence`` and ``vehicle_verified=0``.

What is ingested
----------------
1. ``data/global/wp25_deep_hunt/`` (new WP25 downloads)
   * ``igor-kim0__dash_t7``: 5 JSON profiles -> 7 Chery TX/RX pairs in
     ``ecu_topology`` (brand ``chery``, 11-bit) and 87 unique
     ``(header, 0x22 DID, name)`` UDS parameter rows + 41 named Mode 01 PID
     rows (32 unique commands) in ``dids_pids``.
   * ``TechTinkerer101__jaecoo-j5-wican``: core + extended WiCAN profiles ->
     40 unique UDS ``0x22`` requests / 61 decoded signals for ``chery``
     (model ``Jaecoo J5 EV MY26``) + BMS/MCU topology rows from
     ``docs/mapping.md`` (HVAC 74B/75B and ABS 720/730 already come from
     dash_t7 and are deduplicated by brand+TX+RX).
   * ``test3210-d__Chery-eq1-bms``: 2 TX/RX pairs (BMS 706/716, TPMS 728/738)
     + read-only trace metadata (``10 03``, ``27 03``, ``2E 34`` observed;
     no write instructions) + 23 passive BMS voltage frames from README.md.
   * ``scapy__gmlan/gmlan.py``: verified GMLAN protocol reference (GPL-2.0) for
     service IDs 0xA9 ReadDiagnosticInformation, 0x1A ReadDataByIdentifier,
     0x22 ReadDataByParameterIdentifier, 0x27 SecurityAccess and ISO-TP
     transport; used as the source/license of Opel GMLAN body-node metadata.
2. Verified topology additions from ``WP25_HUNT_TOPOLOGY_CHERY_MG.md``
   (tables hardcoded here; the untracked doc is NOT required at runtime):
   * Toyota 32 standard 11-bit pairs (parsed from caruspex toyota.csv) + 7
     ``0x750/0x758`` ISO-TP extended-address sub-ECUs (sub-addr 0x0F, 0x2A,
     0x2C, 0x40, 0x5F, 0x6D, 0xC7) stored as ``addressing='11bit'`` with
     ``extra.extended_addressing=true`` + ``extra.sub_addr``.
   * Honda 22 TX/RX pairs (21x 29-bit + 1x 11-bit) from caruspex honda.csv,
     plus Ldalvik HondaCAN B-CAN DBC frames as ``can_messages``.
   * Opel 34 TX/RX pairs: 10 PSA-EMP2 from opel.csv, 17 new GM/GMLAN/Global-B
     from gm.csv, 4 GMLAN body nodes from scapy/gmlan.py (GPL-2.0), and 3
     PSA-EMP2 shared rows from psa.csv (BSI 752/652, gear selector 74D/64D,
     front radar 6B6/696).
   * Fiat 40 TX/RX pairs incl. all 22 doc 29-bit modules (fiat.csv +
     FIAT.full.json + 5 local wp23 AlfaRaceX/GiUCAN evidence rows), legacy
     KWP-PSA2000 7B0/7C0 etc. and PSA-EMP2 E-Doblo crossovers.
   * MG 21 11-bit TX/RX pairs exactly from caruspex mg.csv.

Deterministic key schemes (``dids_pids`` UNIQUE(kind, identifier, brand, scope))
--------------------------------------------------------------------------------
* dash_t7 UDS rows: ``kind='did'``, ``identifier='22XXXX'`` (the 6-char
  request).  ``scope='chery_dash_t7_<header>'`` because the same DID can be
  queried on several headers (7E0/7E1/7E2/7E4/7E6/720/740/74B).  When several
  distinct parameter names share one ``(header, DID)`` (e.g. 101A/01A4 have
  4 cylinder names each), rows are sorted by name and get suffix ``_v1``,
  ``_v2`` ... so all 87 named rows are retained.  ``name`` is the parameter
  name, ``header`` the 3-hex CAN id, ``formula``/``unit``/``min_value``/
  ``max_value`` from the first sorted profile; all per-profile variants are
  preserved in ``extra.profile_details`` and ``extra.profiles``.
* dash_t7 Mode 01 rows: ``kind='pid'``, ``identifier='01XX'``, same scope
  scheme with prefix ``chery_dash_t7_pid_<header>`` (41 named rows covering
  32 unique PIDs; variant suffix when names differ).
* jaecoo requests: ``kind='did'``, ``identifier='22XXXX'``,
  ``scope='jaecoo_j5_ev'`` (40 unique).
* jaecoo signals: ``kind='did_signal'``, ``identifier=<signal name>``,
  ``scope='jaecoo_j5_ev_<22XXXX>'`` (61 unique decoded parameters).

Usage::

    python3 -B tools/ingestors/wp25_topology_chery.py --selftest
    python3 -B tools/ingestors/wp25_topology_chery.py --json
"""

from __future__ import annotations

import argparse
import csv
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

try:
    from .common import (
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        resolve_data_root,
    )
except (ImportError, ValueError):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        ALLOWED_CONFIDENCE,
        NormalizedBatch,
        resolve_data_root,
    )

MODULE = "wp25_topology_chery"
CONF = "imported_unverified"

LIC_MIT = "MIT"
LIC_APACHE = "Apache-2.0"
LIC_GPL2 = "GPL-2.0"
LIC_CC_BY = "CC-BY-4.0"
LIC_CC_BY_SA = "CC-BY-SA-4.0"
LIC_CC_BY_NC = "CC-BY-NC-4.0"
LIC_UNLIC = "unlicensed-public-github"
LIC_CARUSPEX_CSV = "MIT / CC-BY-SA-4.0"

DP = "data/global/wp25_deep_hunt"
DASH_REL = f"{DP}/igor-kim0__dash_t7/app/src/main/assets/profiles"
DASH_REL_PREFIX = DASH_REL + "/"
JAECOO_REL = f"{DP}/TechTinkerer101__jaecoo-j5-wican"
JAECOO_CORE = f"{JAECOO_REL}/wican/jaecoo-j5-ev-core.json"
JAECOO_EXT = f"{JAECOO_REL}/wican/jaecoo-j5-ev-extended.json"
JAECOO_MAP = f"{JAECOO_REL}/docs/mapping.md"
EQ1_REL = f"{DP}/test3210-d__Chery-eq1-bms"
EQ1_IDS = f"{EQ1_REL}/can-dagnostic-id.txt"
EQ1_TPMS = f"{EQ1_REL}/tpms.txt"
EQ1_README = f"{EQ1_REL}/README.md"
SCAPY_GMLAN = f"{DP}/scapy__gmlan/gmlan.py"

TOYOTA_CSV = "data/toyota/caruspex/ecus/toyota.csv"
TOYOTA_VALUES = "data/global/opendbc-car/opendbc/car/toyota/values.py"
TOYOTA_FP = "data/global/opendbc-car/opendbc/car/toyota/fingerprints.py"
TOYOTA_750_MD = "data/toyota/refs/etnga-obd/messages/0x750.md"
HONDA_CSV = "data/honda/caruspex/data/ecus/honda.csv"
HONDA_OBDB_BCM = "data/honda/obdb/Honda/signalsets/v3/default.json"
HONDA_DBC_FIN = f"{DP}/Ldalvik__HondaCAN/dbc/finished.dbc"
HONDA_DBC_WIP = f"{DP}/Ldalvik__HondaCAN/dbc/wip.dbc"
OPEL_CSV = "data/stellantis/caruspex/ecus/opel.csv"
GM_CSV = "data/gm/caruspex/ecus/gm.csv"
PSA_CSV = "data/stellantis/caruspex/ecus/psa.csv"
FIAT_CSV = "data/stellantis/caruspex/ecus/fiat.csv"
FIAT_FULL_JSON = "data/stellantis/psa-re-parsed/ecu/FIAT.full.json"
ALFA_TELEM_C = (
    "data/stellantis/wp23_deep_hunt/AriotaG__AlfaRaceX-Framework/src/core/"
    "arx_telemetry_db.c"
)
ALFA_QV_C = (
    "data/stellantis/wp23_deep_hunt/AriotaG__AlfaRaceX-Framework/src/features/"
    "arx_qv_exhaust.c"
)
ALFA_AWD_C = (
    "data/stellantis/wp23_deep_hunt/AriotaG__AlfaRaceX-Framework/src/features/"
    "arx_awd.c"
)
ALFA_ROUTE_H = (
    "data/stellantis/wp23_deep_hunt/AriotaG__AlfaRaceX-Framework/include/arx/"
    "features/arx_route_service.h"
)
GIUCAN_DASH_H = "data/stellantis/wp23_deep_hunt/anegrin__GiUCAN/inc/dashboard.h"
MG_CSV = "data/rising/caruspex/ecus/mg.csv"

_DASH_T7_NAMES = {
    "ECM": "Engine Control (ECM)",
    "TCM": "Transmission Control (TCM / DCT)",
    "TCU_diag": "TCU Diagnostic Channel",
    "DCT": "DCT Sub-Diagnostic Channel",
    "ABS_ESP": "ABS / ESP",
    "TPMS": "TPMS (Tire Pressure Monitoring)",
    "HVAC": "Climate Control (HVAC)",
}

_JAECOO_MODULE_LABELS = {
    (0x7E5, 0x7ED): "BMS",
    (0x7E3, 0x7EB): "MCU",
    (0x74B, 0x75B): "HVAC",
    (0x720, 0x730): "ABS",
}

_JAECOO_MAP_NAMES = {
    "BMS": "HV Battery (BMS — Jaecoo J5 EV MY26)",
    "MCU": "Drive Motor / Inverter (MCU — Jaecoo J5 EV MY26)",
    "HVAC": "Climate Control (HVAC — Jaecoo J5 EV MY26)",
    "ABS": "ABS / ESP (Jaecoo J5 EV MY26)",
}

# 7 Toyota ISO-TP extended-address sub-ECUs behind gateway 0x750 / 0x758.
# (ecu_name, sub_addr, source_rel, license, evidence_note, evidence_token)
_TOYOTA_EXT_ROWS = [
    (
        "Forward Radar (GW ext 0x0F)",
        0x0F,
        TOYOTA_FP,
        LIC_MIT,
        "opendbc toyota/fingerprints.py (Ecu.fwdRadar, 0x750, 0xf)",
        "0x750, 0xf",
    ),
    (
        "TPMS (GW ext 0x2A)",
        0x2A,
        TOYOTA_750_MD,
        LIC_CC_BY,
        "etnga-obd messages/0x750.md sub-target table: 0x2A TPMS",
        "0x2A",
    ),
    (
        "Electronic Parking Brake (GW ext 0x2C)",
        0x2C,
        TOYOTA_VALUES,
        LIC_MIT,
        "opendbc toyota/values.py extra_ecus comment (0x750, 0x2c)",
        "0x750, 0x2c",
    ),
    (
        "Main Body ECU / BCM (GW ext 0x40)",
        0x40,
        TOYOTA_VALUES,
        LIC_MIT,
        "opendbc toyota/values.py extra_ecus comment (0x750, 0x40)",
        "0x750, 0x40",
    ),
    (
        "Central Gateway (GW ext 0x5F)",
        0x5F,
        TOYOTA_VALUES,
        LIC_MIT,
        "opendbc toyota/values.py extra_ecus comment (0x750, 0x5f)",
        "0x750, 0x5f",
    ),
    (
        "Forward Camera (GW ext 0x6D)",
        0x6D,
        TOYOTA_FP,
        LIC_MIT,
        "opendbc toyota/fingerprints.py (Ecu.fwdCamera, 0x750, 0x6d)",
        "0x750, 0x6d",
    ),
    (
        "Telematics / DCM (GW ext 0xC7)",
        0xC7,
        TOYOTA_VALUES,
        LIC_MIT,
        "opendbc toyota/values.py extra_ecus comment (0x750, 0xc7)",
        "0x750, 0xc7",
    ),
]

# Opel GMLAN body nodes not present in gm.csv; derived from GMLAN addressing
# scheme (request 0x240+x, response 0x640+x) and attributed to scapy/gmlan.py
# protocol reference (GPL-2.0).
_OPEL_GMLAN_NODES = [
    ("Theft Deterrent / Secondary Body (TDM)", 0x242, 0x642),
    ("Radio / Infotainment / EHPS", 0x244, 0x644),
    ("Instrument / Infotainment Control (IPC/ICM)", 0x247, 0x647),
    ("SDM Airbag / Body Sub-node", 0x248, 0x648),
]

# Fiat 22 section-3.4 29-bit modules (tx, rx) for selftest coverage.
_FIAT_DOC_29BIT = [
    (0x18DA10F1, 0x18DAF110),
    (0x18DA01F1, 0x18DAF101),
    (0x18DA17F1, 0x18DAF117),
    (0x18DA18F1, 0x18DAF118),
    (0x18DA1AF1, 0x18DAF11A),
    (0x18DA28F1, 0x18DAF128),
    (0x18DA2AF1, 0x18DAF12A),
    (0x18DA30F1, 0x18DAF130),
    (0x18DA31F1, 0x18DAF131),
    (0x18DA40F1, 0x18DAF140),
    (0x18DA4AF1, 0x18DAF14A),
    (0x18DA60F1, 0x18DAF160),
    (0x18DA61F1, 0x18DAF161),
    (0x18DA62F1, 0x18DAF162),
    (0x18DA65F1, 0x18DAF165),
    (0x18DA82F1, 0x18DAF182),
    (0x18DA87F1, 0x18DAF187),
    (0x18DA98F1, 0x18DAF198),
    (0x18DAA1F1, 0x18DAF1A1),
    (0x18DABAF1, 0x18DAF1BA),
    (0x18DAC0F1, 0x18DAF1C0),
    (0x18DAC7F1, 0x18DAF1C7),
]

_FIAT_WP23_EXTRA = [
    {
        "name": "Powertrain / Telemetry Sub-Node",
        "tx": 0x18DA01F1,
        "rx": 0x18DAF101,
        "source": ALFA_TELEM_C,
        "license": LIC_APACHE,
        "note": "AlfaRaceX telemetry DB UDS target 0x01",
    },
    {
        "name": "QV Exhaust Valve Module",
        "tx": 0x18DA17F1,
        "rx": 0x18DAF117,
        "source": ALFA_QV_C,
        "license": LIC_APACHE,
        "note": "AlfaRaceX QV exhaust valve UDS target 0x17",
    },
    {
        "name": "AWD / Transfer Case (DTCM)",
        "tx": 0x18DA1AF1,
        "rx": 0x18DAF11A,
        "source": ALFA_AWD_C,
        "license": LIC_APACHE,
        "note": "AlfaRaceX AWD control UDS target 0x1A",
    },
    {
        "name": "Secondary Chassis / Brake Sub-Node",
        "tx": 0x18DA2AF1,
        "rx": 0x18DAF12A,
        "source": GIUCAN_DASH_H,
        "license": LIC_CC_BY_NC,
        "note": "GiUCAN dashboard steering-angle UDS target 0x2A",
    },
    {
        "name": "Route / Gateway Sub-Node",
        "tx": 0x18DABAF1,
        "rx": 0x18DAF1BA,
        "source": ALFA_ROUTE_H,
        "license": LIC_APACHE,
        "note": "AlfaRaceX route service request/response pair",
    },
]

_GMLAN_REQUIRED = {
    0xA9: "ReadDiagnosticInformation",
    0x1A: "ReadDataByIdentifier",
    0x22: "ReadDataByParameterIdentifier",
    0x27: "SecurityAccess",
}


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------
def _data_path(root: Path, rel: str) -> Path:
    return root / rel[len("data/") :] if rel.startswith("data/") else root / rel


def _read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except UnicodeDecodeError:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def _read_json(path: Path) -> Any:
    return json.loads(_read_text(path))


def _hex_int(value: Any) -> int:
    text = str(value).strip().upper()
    if text.startswith("0X"):
        text = text[2:]
    return int(text, 16)


def _sval(value: Any) -> str | None:
    if value is None:
        return None
    if isinstance(value, bool):
        return "true" if value else "false"
    text = str(value).strip()
    return text if text else None


def _extra_of(row: dict[str, Any]) -> dict[str, Any]:
    extra = row.get("extra")
    if isinstance(extra, dict):
        return extra
    if isinstance(extra, str) and extra.strip():
        try:
            parsed = json.loads(extra)
            return parsed if isinstance(parsed, dict) else {}
        except json.JSONDecodeError:
            return {}
    return {}


def _fields_of(row: dict[str, Any]) -> dict[str, Any]:
    raw = row.get("fields_json")
    if isinstance(raw, dict):
        return raw
    if isinstance(raw, str) and raw.strip():
        try:
            parsed = json.loads(raw)
            return parsed if isinstance(parsed, dict) else {}
        except json.JSONDecodeError:
            return {}
    return {}


def _register(
    batch: NormalizedBatch,
    rel: str,
    *,
    kind: str,
    title: str,
    license: str,
    notes: str | None = None,
) -> None:
    batch.add_source(
        rel,
        kind=kind,
        title=title,
        license=license,
        confidence=CONF,
        notes=notes,
        records=0,
    )


def _sync_source_records(batch: NormalizedBatch) -> None:
    counts = Counter(
        row["source"]
        for rows in batch.rows.values()
        for row in rows
        if row.get("source")
    )
    for rel, entry in batch.sources.items():
        entry["records"] = int(counts.get(rel, 0))


def _read_caruspex_csv(path: Path) -> list[dict[str, str]]:
    lines = [
        line
        for line in _read_text(path).splitlines()
        if line.strip() and not line.lstrip().startswith("#")
    ]
    if not lines:
        return []
    return [dict(row) for row in csv.DictReader(lines)]


def _evidence_line(text: str, token: str) -> int | None:
    for idx, line in enumerate(text.splitlines(), 1):
        if token in line:
            return idx
    return None


class _TopologySink:
    """Collects validated ``ecu_topology`` rows with deterministic dedupe."""

    def __init__(self, batch: NormalizedBatch) -> None:
        self.batch = batch
        self.seen_keys: set[tuple[str, str, str, int, int]] = set()
        self.brand_pairs: dict[tuple[str, int, int], str] = {}
        self.rows: list[dict[str, Any]] = []
        self.skipped_pair_dupes: list[str] = []
        self.skipped_exact_dupes: list[str] = []

    def add(
        self,
        *,
        brand: str,
        ecu_name: str,
        tx_id: int,
        rx_id: int,
        addressing: str,
        protocol: str,
        bus: str,
        scope: str,
        source: str,
        license: str,
        extra: dict[str, Any] | None = None,
        confidence: str = CONF,
        dedupe_pair: bool = False,
    ) -> bool:
        brand = brand.strip().lower()
        tx_id = int(tx_id)
        rx_id = int(rx_id)
        addressing = addressing.strip().lower()
        if addressing == "11bit":
            if not (0 < tx_id <= 0x7FF and 0 < rx_id <= 0x7FF):
                raise ValueError(f"invalid 11bit topology ids: {tx_id:#x}/{rx_id:#x}")
        elif addressing in ("29bit", "bmw_ext"):
            if not (
                0 < tx_id <= 0x1FFFFFFF and 0 < rx_id <= 0x1FFFFFFF
            ):
                raise ValueError(f"invalid 29bit topology ids: {tx_id:#x}/{rx_id:#x}")
        else:
            raise ValueError(f"invalid addressing {addressing!r}")
        pair = (brand, tx_id, rx_id)
        if dedupe_pair and pair in self.brand_pairs:
            self.skipped_pair_dupes.append(
                f"{brand}:{tx_id:#x}/{rx_id:#x} -> {ecu_name}"
            )
            return False
        key = (brand, ecu_name, addressing, tx_id, rx_id)
        if key in self.seen_keys:
            self.skipped_exact_dupes.append(
                f"{brand}:{ecu_name}:{addressing}:{tx_id:#x}/{rx_id:#x}"
            )
            return False
        row = {
            "brand": brand,
            "ecu_name": ecu_name,
            "protocol": protocol,
            "tx_id": tx_id,
            "rx_id": rx_id,
            "addressing": addressing,
            "bus": bus,
            "scope": scope,
            "extra": extra or {},
            "source": source,
            "license": license,
            "confidence": confidence,
        }
        normalized = self.batch.add_row(
            "ecu_topology",
            row,
            source=source,
            license=license,
            confidence=confidence,
        )
        self.seen_keys.add(key)
        self.brand_pairs.setdefault(pair, ecu_name)
        self.rows.append(normalized)
        return True


def _assign_source(
    profiles_present: list[str],
    assigned_counts: Counter[str],
    rel_order: dict[str, int],
) -> str:
    """Deterministically pick the least-used profile containing a row."""
    candidates = sorted(
        set(profiles_present),
        key=lambda rel: (assigned_counts[rel], rel_order.get(rel, 10**6), rel),
    )
    chosen = candidates[0]
    assigned_counts[chosen] += 1
    return chosen


# ---------------------------------------------------------------------------
# 1a. Chery / Tiggo 7 dash_t7 profiles (5 JSON profiles)
# ---------------------------------------------------------------------------
def _ingest_dash_t7(
    batch: NormalizedBatch,
    root: Path,
    sink: _TopologySink,
) -> dict[str, Any]:
    base = _data_path(root, DASH_REL)
    profile_paths = sorted(base.glob("*.json"), key=lambda p: p.name) if base.is_dir() else []
    profiles: list[tuple[str, str, dict[str, Any]]] = []
    for path in profile_paths:
        rel = f"{DASH_REL_PREFIX}{path.name}"
        data = _read_json(path)
        if not isinstance(data, dict):
            continue
        profiles.append((rel, path.name, data))
        profile_name = str(data.get("profile_name") or path.stem)
        _register(
            batch,
            rel,
            kind="chery_dash_t7_profile",
            title=f"dash_t7 profile: {path.name}",
            license=LIC_UNLIC,
            notes=(
                f"Chery Tiggo 7/7L diagnostic profile JSON ({profile_name}); "
                "explicit diagnostic_addresses + UDS 0x22 DID / Mode 01 PID "
                "parameter definitions, read-only metadata."
            ),
        )
    rel_order = {rel: idx for idx, (rel, _, _) in enumerate(profiles)}

    # ---- topology pairs (explicit diagnostic_addresses) ----------------
    topo_entries: dict[tuple[int, int], dict[str, Any]] = {}
    for rel, _name, data in profiles:
        addresses = data.get("diagnostic_addresses")
        if not isinstance(addresses, dict):
            continue
        for module_key, pair in addresses.items():
            if not isinstance(pair, dict):
                continue
            req = pair.get("request")
            resp = pair.get("response")
            if req is None or resp is None:
                continue
            try:
                tx = _hex_int(req)
                rx = _hex_int(resp)
            except ValueError:
                continue
            entry = topo_entries.setdefault(
                (tx, rx),
                {
                    "keys": set(),
                    "profiles": set(),
                    "diagnostic_addresses": {},
                },
            )
            entry["keys"].add(str(module_key))
            entry["profiles"].add(rel)
            entry["diagnostic_addresses"][str(module_key)] = {
                "request": str(req).upper(),
                "response": str(resp).upper(),
            }
    topo_added = 0
    for (tx, rx), entry in sorted(topo_entries.items()):
        keys = sorted(entry["keys"])
        module_key = keys[0]
        name = _DASH_T7_NAMES.get(module_key, module_key)
        if len(keys) > 1:
            name = f"{name} ({'/'.join(keys)})"
        source_rel = sorted(entry["profiles"])[0]
        added = sink.add(
            brand="chery",
            ecu_name=name,
            tx_id=tx,
            rx_id=rx,
            addressing="11bit",
            protocol="UDS",
            bus="CAN 11-bit 500 kbit/s",
            scope="chery_dash_t7",
            source=source_rel,
            license=LIC_UNLIC,
            dedupe_pair=True,
            extra={
                "format": "chery_dash_t7_diagnostic_address",
                "module_key": module_key,
                "module_keys": keys,
                "request_hex": f"0x{tx:03X}",
                "response_hex": f"0x{rx:03X}",
                "offset": rx - tx,
                "profiles": sorted(entry["profiles"]),
                "diagnostic_addresses": entry["diagnostic_addresses"],
                "profile_connection_protocol": "CAN_11bit_500",
            },
        )
        if added:
            topo_added += 1

    # ---- UDS 0x22 DIDs + Mode 01 PIDs -----------------------------------
    assigned_counts: Counter[str] = Counter()

    def collect(prefix: str) -> list[dict[str, Any]]:
        found: dict[tuple[str, str, str], dict[str, Any]] = {}
        for rel, _name, data in profiles:
            default_header = None
            conn = data.get("connection_settings")
            if isinstance(conn, dict):
                default_header = conn.get("default_header")
            params = data.get("parameters")
            if not isinstance(params, dict):
                continue
            for category, items in params.items():
                if not isinstance(items, list):
                    continue
                for item in items:
                    if not isinstance(item, dict):
                        continue
                    cmd = str(item.get("command") or "").strip().upper()
                    if not re.fullmatch(rf"{prefix}[0-9A-F]{{2,4}}", cmd):
                        continue
                    if prefix == "22" and len(cmd) != 6:
                        continue
                    if prefix == "01" and len(cmd) != 4:
                        continue
                    raw_header = item.get("header")
                    header_raw = raw_header if raw_header is not None else default_header
                    if header_raw is None:
                        continue
                    try:
                        header = f"{_hex_int(header_raw):03X}"
                    except ValueError:
                        continue
                    name = str(item.get("name") or item.get("short_name") or cmd).strip()
                    if not name:
                        continue
                    key = (header, cmd, name)
                    entry = found.setdefault(
                        key,
                        {
                            "header": header,
                            "command": cmd,
                            "name": name,
                            "profiles": set(),
                            "profile_details": [],
                            "categories": set(),
                        },
                    )
                    entry["profiles"].add(rel)
                    entry["categories"].add(str(category))
                    entry["profile_details"].append(
                        {
                            "profile": rel,
                            "profile_file": rel.rsplit("/", 1)[-1],
                            "profile_name": str(data.get("profile_name") or ""),
                            "category": str(category),
                            "short_name": _sval(item.get("short_name")),
                            "formula": _sval(item.get("formula")),
                            "unit": _sval(item.get("unit")),
                            "min": item.get("min"),
                            "max": item.get("max"),
                            "precision": item.get("precision"),
                            "header": header,
                            "header_explicit": raw_header is not None,
                            "response_header": _sval(item.get("response_header")),
                            "display_as_hex": item.get("display_as_hex"),
                            "note": _sval(item.get("note")),
                        }
                    )
        entries = list(found.values())
        for entry in entries:
            entry["profile_details"].sort(
                key=lambda d: (
                    rel_order.get(d["profile"], 10**6),
                    d["profile"],
                    d["category"],
                )
            )
        # Scope disambiguation for named variants sharing (header, command).
        grouped: dict[tuple[str, str], list[dict[str, Any]]] = defaultdict(list)
        for entry in entries:
            grouped[(entry["header"], entry["command"])].append(entry)
        for (header, command), group in grouped.items():
            group.sort(key=lambda e: e["name"])
            if len(group) == 1:
                group[0]["scope"] = (
                    f"chery_dash_t7_{header}"
                    if prefix == "22"
                    else f"chery_dash_t7_pid_{header}"
                )
                group[0]["variant_index"] = None
                group[0]["variant_total"] = 1
            else:
                for index, entry in enumerate(group, 1):
                    base_scope = (
                        f"chery_dash_t7_{header}"
                        if prefix == "22"
                        else f"chery_dash_t7_pid_{header}"
                    )
                    entry["scope"] = f"{base_scope}_v{index}"
                    entry["variant_index"] = index
                    entry["variant_total"] = len(group)
        entries.sort(
            key=lambda e: (
                e["command"],
                e["header"],
                e["name"],
            )
        )
        return entries

    did_entries = collect("22")
    did_added = 0
    for entry in did_entries:
        details = entry["profile_details"]
        canonical = details[0]
        profiles_sorted = sorted(entry["profiles"], key=lambda r: (rel_order.get(r, 10**6), r))
        source_rel = _assign_source(profiles_sorted, assigned_counts, rel_order)
        formulas = sorted({str(d["formula"]) for d in details if d["formula"] is not None})
        units = sorted({str(d["unit"]) for d in details if d["unit"] is not None})
        ranges = sorted(
            {
                (str(d["min"]) if d["min"] is not None else "",
                 str(d["max"]) if d["max"] is not None else "")
                for d in details
            }
        )
        did_hex = entry["command"][2:]
        short_name = canonical.get("short_name")
        desc = f"Chery UDS 0x22 DID 0x{did_hex} via header 0x{entry['header']}"
        if short_name:
            desc += f" ({short_name})"
        extra: dict[str, Any] = {
            "format": "chery_dash_t7_did",
            "did": did_hex,
            "command": entry["command"],
            "header": entry["header"],
            "profile": source_rel,
            "profiles": profiles_sorted,
            "profile_count": len(profiles_sorted),
            "profile_details": details,
            "categories": sorted(entry["categories"]),
            "short_name": short_name,
            "precision": canonical.get("precision"),
            "note": canonical.get("note"),
            "variant_index": entry["variant_index"],
            "variant_total": entry["variant_total"],
            "formula_variants": formulas,
            "unit_variants": units,
            "range_variants": [
                {"min": mn or None, "max": mx or None} for mn, mx in ranges
            ],
            "profile_names": {
                d["profile"]: d["profile_name"]
                for d in details
                if d.get("profile_name")
            },
        }
        row = {
            "kind": "did",
            "identifier": entry["command"],
            "name": entry["name"],
            "description": desc,
            "brand": "chery",
            "scope": entry["scope"],
            "header": entry["header"],
            "ecu": None,
            "unit": canonical.get("unit"),
            "formula": canonical.get("formula"),
            "min_value": _sval(canonical.get("min")),
            "max_value": _sval(canonical.get("max")),
            "extra": extra,
        }
        batch.add_row(
            "dids_pids",
            row,
            source=source_rel,
            license=LIC_UNLIC,
            confidence=CONF,
        )
        did_added += 1

    pid_entries = collect("01")
    pid_added = 0
    pid_commands: set[str] = set()
    for entry in pid_entries:
        details = entry["profile_details"]
        canonical = details[0]
        profiles_sorted = sorted(entry["profiles"], key=lambda r: (rel_order.get(r, 10**6), r))
        source_rel = _assign_source(profiles_sorted, assigned_counts, rel_order)
        pid_commands.add(entry["command"])
        formulas = sorted({str(d["formula"]) for d in details if d["formula"] is not None})
        units = sorted({str(d["unit"]) for d in details if d["unit"] is not None})
        ranges = sorted(
            {
                (str(d["min"]) if d["min"] is not None else "",
                 str(d["max"]) if d["max"] is not None else "")
                for d in details
            }
        )
        short_name = canonical.get("short_name")
        desc = (
            f"Chery Mode 01 PID 0x{entry['command'][2:]} via header "
            f"0x{entry['header']}"
        )
        if short_name:
            desc += f" ({short_name})"
        extra = {
            "format": "chery_dash_t7_pid",
            "pid": entry["command"][2:],
            "command": entry["command"],
            "header": entry["header"],
            "profile": source_rel,
            "profiles": profiles_sorted,
            "profile_count": len(profiles_sorted),
            "profile_details": details,
            "categories": sorted(entry["categories"]),
            "short_name": short_name,
            "precision": canonical.get("precision"),
            "note": canonical.get("note"),
            "variant_index": entry["variant_index"],
            "variant_total": entry["variant_total"],
            "formula_variants": formulas,
            "unit_variants": units,
            "range_variants": [
                {"min": mn or None, "max": mx or None} for mn, mx in ranges
            ],
        }
        row = {
            "kind": "pid",
            "identifier": entry["command"],
            "name": entry["name"],
            "description": desc,
            "brand": "chery",
            "scope": entry["scope"],
            "header": entry["header"],
            "ecu": None,
            "unit": canonical.get("unit"),
            "formula": canonical.get("formula"),
            "min_value": _sval(canonical.get("min")),
            "max_value": _sval(canonical.get("max")),
            "extra": extra,
        }
        batch.add_row(
            "dids_pids",
            row,
            source=source_rel,
            license=LIC_UNLIC,
            confidence=CONF,
        )
        pid_added += 1

    return {
        "profiles": len(profiles),
        "profile_files": [rel.rsplit("/", 1)[-1] for rel, _, _ in profiles],
        "topology_pairs": topo_added,
        "did_rows": did_added,
        "did_unique_header_did_name": len(
            {(e["header"], e["command"], e["name"]) for e in did_entries}
        ),
        "did_unique_header_did": len(
            {(e["header"], e["command"]) for e in did_entries}
        ),
        "pid_rows": pid_added,
        "pid_unique_commands": len(pid_commands),
        "profile_row_attribution": dict(sorted(assigned_counts.items())),
    }


# ---------------------------------------------------------------------------
# 1b. Jaecoo J5 EV WiCAN profiles + mapping.md
# ---------------------------------------------------------------------------
def _parse_jaecoo_route(pid_init: str) -> tuple[int | None, int | None]:
    header = None
    response = None
    m = re.search(r"ATSH([0-9A-Fa-f]{3,8})", pid_init or "")
    if m:
        header = int(m.group(1), 16)
    m = re.search(r"ATCRA([0-9A-Fa-f]{3,8})", pid_init or "")
    if m:
        response = int(m.group(1), 16)
    return header, response


def _ingest_jaecoo(
    batch: NormalizedBatch,
    root: Path,
    sink: _TopologySink,
) -> dict[str, Any]:
    profile_specs = [
        ("core", JAECOO_CORE),
        ("extended", JAECOO_EXT),
    ]
    profile_payloads: dict[str, dict[str, Any]] = {}
    for variant, rel in profile_specs:
        path = _data_path(root, rel)
        if not path.is_file():
            continue
        data = _read_json(path)
        if not isinstance(data, dict):
            continue
        profile_payloads[variant] = data
        cars = data.get("cars") if isinstance(data.get("cars"), list) else []
        car_model = cars[0].get("car_model") if cars and isinstance(cars[0], dict) else ""
        _register(
            batch,
            rel,
            kind="jaecoo_j5_wican_profile",
            title=f"Jaecoo J5 EV WiCAN profile ({variant})",
            license=LIC_MIT,
            notes=(
                f"WiCAN vehicle profile ({car_model}); UDS 0x22 ReadDataByIdentifier "
                "requests + decoded parameter expressions, MIT licensed."
            ),
        )

    # Collect unique requests + signals across core/extended.
    requests: dict[str, dict[str, Any]] = {}
    signals: dict[tuple[str, str], dict[str, Any]] = {}
    for variant, _rel in profile_specs:
        data = profile_payloads.get(variant)
        if not data:
            continue
        cars = data.get("cars") if isinstance(data.get("cars"), list) else []
        for car in cars:
            if not isinstance(car, dict):
                continue
            for pid_obj in car.get("pids") or []:
                if not isinstance(pid_obj, dict):
                    continue
                full_pid = str(pid_obj.get("pid") or "").strip().upper()
                if not re.fullmatch(r"22[0-9A-F]{4}[0-9]?", full_pid):
                    continue
                request = full_pid[:6]
                frame_count = (
                    int(full_pid[6]) if len(full_pid) > 6 and full_pid[6].isdigit() else None
                )
                pid_init = str(pid_obj.get("pid_init") or "")
                header, response = _parse_jaecoo_route(pid_init)
                if header is None or response is None:
                    continue
                module = _JAECOO_MODULE_LABELS.get(
                    (header, response), f"ECU {header:03X}->{response:03X}"
                )
                params = pid_obj.get("parameters")
                if not isinstance(params, list):
                    params = []
                names = []
                for par in params:
                    if not isinstance(par, dict):
                        continue
                    pname = str(par.get("name") or "").strip()
                    if not pname:
                        continue
                    names.append(pname)
                    skey = (request, pname)
                    sig = signals.setdefault(
                        skey,
                        {
                            "request": request,
                            "name": pname,
                            "header": header,
                            "response": response,
                            "module": module,
                            "pid": full_pid,
                            "frame_count": frame_count,
                            "pid_init": pid_init,
                            "profiles": set(),
                            "variants": [],
                        },
                    )
                    sig["profiles"].add(variant)
                    sig["variants"].append(
                        {
                            "profile": variant,
                            "expression": _sval(par.get("expression")),
                            "unit": _sval(par.get("unit")),
                            "class": _sval(par.get("class")),
                            "min": _sval(par.get("min")),
                            "max": _sval(par.get("max")),
                            "period": _sval(par.get("period")),
                        }
                    )
                req = requests.setdefault(
                    request,
                    {
                        "request": request,
                        "did": request[2:],
                        "header": header,
                        "response": response,
                        "module": module,
                        "pid": full_pid,
                        "frame_count": frame_count,
                        "pid_init": pid_init,
                        "profiles": set(),
                        "parameter_names": set(),
                    },
                )
                req["profiles"].add(variant)
                req["parameter_names"].update(names)

    request_added = 0
    request_source_counts: Counter[str] = Counter()
    for request in sorted(requests):
        req = requests[request]
        profiles_sorted = sorted(
            req["profiles"],
            key=lambda v: (0 if v == "core" else 1, v),
        )
        source_variant = "core" if "core" in req["profiles"] else "extended"
        source_rel = JAECOO_CORE if source_variant == "core" else JAECOO_EXT
        request_source_counts[source_variant] += 1
        param_names = sorted(req["parameter_names"])
        single = signals.get((request, param_names[0])) if len(param_names) == 1 else None
        canonical_par = None
        if single:
            canonical_par = sorted(
                single["variants"],
                key=lambda v: (0 if v["profile"] == "core" else 1, v["profile"]),
            )[0]
        header = req["header"]
        response = req["response"]
        extra = {
            "format": "jaecoo_j5_wican_request",
            "did": req["did"],
            "request": request,
            "header": f"{header:03X}",
            "response_header": f"{response:03X}",
            "module": req["module"],
            "model": "Jaecoo J5 EV MY26",
            "pid_raw": req["pid"],
            "pid_init": req["pid_init"],
            "frame_count": req["frame_count"],
            "parameter_names": param_names,
            "profiles": [
                "core" if v == "core" else "extended" for v in profiles_sorted
            ],
            "profile_source": source_rel,
        }
        row = {
            "kind": "did",
            "identifier": request,
            "name": " / ".join(param_names) if param_names else request,
            "description": (
                f"Jaecoo J5 EV MY26 UDS 0x22 DID 0x{req['did']} "
                f"({req['module']} {header:03X}->{response:03X})"
            ),
            "brand": "chery",
            "scope": "jaecoo_j5_ev",
            "header": f"{header:03X}",
            "ecu": req["module"],
            "unit": canonical_par.get("unit") if canonical_par else None,
            "formula": canonical_par.get("expression") if canonical_par else None,
            "min_value": canonical_par.get("min") if canonical_par else None,
            "max_value": canonical_par.get("max") if canonical_par else None,
            "extra": extra,
        }
        batch.add_row(
            "dids_pids",
            row,
            source=source_rel,
            license=LIC_MIT,
            confidence=CONF,
        )
        request_added += 1

    signal_added = 0
    signal_source_counts: Counter[str] = Counter()
    for (request, pname) in sorted(signals):
        sig = signals[(request, pname)]
        source_variant = "core" if "core" in sig["profiles"] else "extended"
        source_rel = JAECOO_CORE if source_variant == "core" else JAECOO_EXT
        signal_source_counts[source_variant] += 1
        variants = sorted(
            sig["variants"],
            key=lambda v: (0 if v["profile"] == "core" else 1, v["profile"]),
        )
        canonical = variants[0]
        expression = canonical.get("expression")
        extra = {
            "format": "jaecoo_j5_wican_signal",
            "did": sig["request"][2:],
            "request": sig["request"],
            "header": f"{sig['header']:03X}",
            "response_header": f"{sig['response']:03X}",
            "module": sig["module"],
            "model": "Jaecoo J5 EV MY26",
            "pid_raw": sig["pid"],
            "pid_init": sig["pid_init"],
            "frame_count": sig["frame_count"],
            "expression": expression,
            "class": canonical.get("class"),
            "period": canonical.get("period"),
            "profiles": [
                "core" if v == "core" else "extended"
                for v in sorted(
                    sig["profiles"], key=lambda x: (0 if x == "core" else 1, x)
                )
            ],
            "profile_variants": variants,
            "profile_source": source_rel,
        }
        row = {
            "kind": "did_signal",
            "identifier": pname,
            "name": pname,
            "description": (
                f"Jaecoo J5 EV MY26 DID 0x{sig['request'][2:]} signal {pname} "
                f"({expression or ''})"
            ),
            "brand": "chery",
            "scope": f"jaecoo_j5_ev_{sig['request']}",
            "header": f"{sig['header']:03X}",
            "ecu": sig["module"],
            "unit": canonical.get("unit"),
            "formula": expression,
            "min_value": canonical.get("min"),
            "max_value": canonical.get("max"),
            "extra": extra,
        }
        batch.add_row(
            "dids_pids",
            row,
            source=source_rel,
            license=LIC_MIT,
            confidence=CONF,
        )
        signal_added += 1

    # ---- mapping.md topology table --------------------------------------
    map_path = _data_path(root, JAECOO_MAP)
    topo_added = 0
    topo_seen: list[dict[str, str]] = []
    if map_path.is_file():
        _register(
            batch,
            JAECOO_MAP,
            kind="jaecoo_j5_mapping_doc",
            title="Jaecoo J5 EV diagnostic mapping",
            license=LIC_MIT,
            notes=(
                "Module route table (BMS/MCU/HVAC/ABS) + DID expression evidence; "
                "topology rows deduplicated against dash_t7 pairs."
            ),
        )
        map_text = _read_text(map_path)
        for line in map_text.splitlines():
            if not line.strip().startswith("|"):
                continue
            cells = [c.strip().strip("`") for c in line.strip().strip("|").split("|")]
            if len(cells) < 4:
                continue
            module = cells[0].strip()
            if module not in _JAECOO_MAP_NAMES:
                continue
            req_raw, resp_raw = cells[1].strip().strip("`"), cells[2].strip().strip("`")
            if not (
                re.fullmatch(r"[0-9A-Fa-f]{3}", req_raw)
                and re.fullmatch(r"[0-9A-Fa-f]{3}", resp_raw)
            ):
                continue
            tx, rx = int(req_raw, 16), int(resp_raw, 16)
            topo_seen.append({"module": module, "request": req_raw.upper(), "response": resp_raw.upper()})
            added = sink.add(
                brand="chery",
                ecu_name=_JAECOO_MAP_NAMES[module],
                tx_id=tx,
                rx_id=rx,
                addressing="11bit",
                protocol="UDS",
                bus="CAN 11-bit 500 kbit/s",
                scope="chery_jaecoo_j5_ev",
                source=JAECOO_MAP,
                license=LIC_MIT,
                dedupe_pair=True,
                extra={
                    "format": "jaecoo_j5_mapping_route",
                    "module": module,
                    "model": "Jaecoo J5 EV MY26",
                    "request_hex": f"0x{tx:03X}",
                    "response_hex": f"0x{rx:03X}",
                    "offset": rx - tx,
                    "mapping_doc": JAECOO_MAP,
                    "mapping_protocol_cell": cells[3].strip(),
                },
            )
            if added:
                topo_added += 1

    return {
        "core_requests": sum(
            1
            for r in requests.values()
            if "core" in r["profiles"]
        ),
        "core_signals": sum(
            1 for s in signals.values() if "core" in s["profiles"]
        ),
        "extended_requests": sum(
            1 for r in requests.values() if "extended" in r["profiles"]
        ),
        "extended_signals": sum(
            1 for s in signals.values() if "extended" in s["profiles"]
        ),
        "unique_requests": request_added,
        "unique_signals": signal_added,
        "request_source_counts": {
            "core": request_source_counts["core"],
            "extended": request_source_counts["extended"],
        },
        "signal_source_counts": {
            "core": signal_source_counts["core"],
            "extended": signal_source_counts["extended"],
        },
        "mapping_routes_seen": topo_seen,
        "topology_rows_added": topo_added,
        "topology_rows_deduped_against_dash_t7": len(topo_seen) - topo_added,
    }


# ---------------------------------------------------------------------------
# 1c. Chery eQ1 BMS/TPMS read-only trace + README voltage frames
# ---------------------------------------------------------------------------
def _ingest_eq1(
    batch: NormalizedBatch,
    root: Path,
    sink: _TopologySink,
) -> dict[str, Any]:
    ids_path = _data_path(root, EQ1_IDS)
    tpms_path = _data_path(root, EQ1_TPMS)
    readme_path = _data_path(root, EQ1_README)

    trace_services: list[str] = []
    tpms_text = _read_text(tpms_path) if tpms_path.is_file() else ""
    for token in ("10 03", "27 03", "2E 34"):
        if token in tpms_text:
            trace_services.append(token)

    for rel, kind, title, notes in (
        (
            EQ1_IDS,
            "chery_eq1_bms_id_list",
            "Chery eQ1 BMS/TPMS diagnostic CAN id list",
            "Explicit TX-RX pairs: 706-716 bms, 728-738 tpms (11-bit, +0x10).",
        ),
        (
            EQ1_TPMS,
            "chery_eq1_bms_tpms_trace",
            "Chery eQ1 TPMS raw UDS trace notes",
            "Read-only trace metadata (10 03, 27 03, 2E 34 observed); no write "
            "procedure or seed-key algorithm emitted.",
        ),
        (
            EQ1_README,
            "chery_eq1_bms_readme",
            "Chery eQ1 BMS research README (passive voltage frames)",
            "Passive BMS voltage frames 0x541-0x557 (23 frames, 16-bit mV words).",
        ),
    ):
        if _data_path(root, rel).is_file():
            _register(
                batch,
                rel,
                kind=kind,
                title=title,
                license=LIC_UNLIC,
                notes=notes,
            )

    # ---- topology rows from can-dagnostic-id.txt ------------------------
    topo_added = 0
    pairs: list[tuple[int, int, str]] = []
    if ids_path.is_file():
        for line in _read_text(ids_path).splitlines():
            m = re.match(
                r"^\s*([0-9A-Fa-f]{3})\s*-\s*([0-9A-Fa-f]{3})\s+(\S+)",
                line,
            )
            if not m:
                continue
            tx = int(m.group(1), 16)
            rx = int(m.group(2), 16)
            label = m.group(3).strip().lower()
            pairs.append((tx, rx, label))
    label_names = {
        "bms": "HV Battery (BMS — eQ1 EV)",
        "tpms": "TPMS (eQ1 EV)",
    }
    for tx, rx, label in pairs:
        extra: dict[str, Any] = {
            "format": "chery_eq1_can_diagnostic_id",
            "model": "Chery eQ1 / DR 1.0",
            "label": label,
            "request_hex": f"0x{tx:03X}",
            "response_hex": f"0x{rx:03X}",
            "offset": rx - tx,
            "offset_note": "+0x10 chassis/body sub-ECU offset",
            "source_files": [EQ1_IDS, EQ1_TPMS, EQ1_README],
            "read_only_metadata": True,
        }
        if label == "tpms":
            extra["trace_services_observed"] = trace_services
            extra["trace_reference"] = EQ1_TPMS
            extra["safety_note"] = (
                "Trace metadata only; no write instructions or security-access "
                "key algorithm emitted."
            )
        else:
            extra["voltage_frames_reference"] = EQ1_README
            extra["passive_readme_frames"] = 23
        added = sink.add(
            brand="chery",
            ecu_name=label_names.get(label, f"ECU {label} (eQ1 EV)"),
            tx_id=tx,
            rx_id=rx,
            addressing="11bit",
            protocol="UDS",
            bus="CAN 11-bit 500 kbit/s",
            scope="chery_eq1_ev",
            source=EQ1_IDS,
            license=LIC_UNLIC,
            dedupe_pair=True,
            extra=extra,
        )
        if added:
            topo_added += 1

    # ---- tpms.txt read-only trace metadata row --------------------------
    trace_rows = 0
    if tpms_path.is_file():
        trace_row = {
            "kind": "chery_eq1_tpms_trace_metadata",
            "identifier": "728->738",
            "name": "eQ1 TPMS UDS trace metadata (read-only)",
            "bus": "CAN 11-bit 500 kbit/s",
            "dlc": 8,
            "period_ms": None,
            "content": (
                "Observed raw trace services on 728->738: 10 03 diagnostic "
                "session, 27 03 security-access request, 2E 34 write-DID frame. "
                "Metadata only; no write instructions or key algorithm emitted."
            ),
            "fields_json": {
                "request_id": "0x728",
                "response_id": "0x738",
                "services_observed": trace_services,
                "write_instructions_emitted": False,
            },
            "brand": "chery",
            "vehicle": "Chery eQ1 / DR 1.0",
            "scope": "chery_eq1_ev_read_only_trace",
            "extra": {
                "format": "chery_eq1_read_only_trace_metadata",
                "source_file": EQ1_TPMS,
                "services_observed": trace_services,
                "write_instructions_emitted": False,
                "safety_note": (
                    "Raw trace provenance only; no write procedure or seed-key "
                    "calculation is provided."
                ),
            },
        }
        batch.add_row(
            "can_messages",
            trace_row,
            source=EQ1_TPMS,
            license=LIC_UNLIC,
            confidence=CONF,
        )
        trace_rows += 1

    # ---- README.md passive BMS voltage frames 0x541..0x557 --------------
    frame_rows = 0
    if readme_path.is_file():
        seen_frames: set[str] = set()
        for line in _read_text(readme_path).splitlines():
            m = re.match(
                r"^\s*([0-9A-Fa-f]{3})\s+(\d+)\s+"
                r"([0-9A-Fa-f]{2}(?:\s+[0-9A-Fa-f]{2})+)\s*$",
                line,
            )
            if not m:
                continue
            frame_id = m.group(1).upper()
            dlc = int(m.group(2))
            data_tokens = m.group(3).split()
            if frame_id in seen_frames or len(data_tokens) != dlc:
                continue
            seen_frames.add(frame_id)
            raw_bytes = bytes(int(tok, 16) for tok in data_tokens)
            words = [
                int.from_bytes(raw_bytes[i : i + 2], "big")
                for i in range(0, len(raw_bytes) - 1, 2)
            ]
            frame_row = {
                "kind": "chery_eq1_bms_voltage_frame",
                "identifier": frame_id,
                "name": f"eQ1 BMS cell-voltage frame 0x{frame_id}",
                "bus": "CAN 11-bit 500 kbit/s",
                "dlc": dlc,
                "period_ms": None,
                "content": (
                    f"0x{frame_id} passive BMS voltage frame raw="
                    f"{' '.join(data_tokens)}; 16-bit BE mV words={words}"
                ),
                "fields_json": {
                    "raw_hex": raw_bytes.hex().upper(),
                    "byte_values": list(raw_bytes),
                    "cell_mv": words,
                    "non_zero_cell_mv": [w for w in words if w != 0],
                },
                "brand": "chery",
                "vehicle": "Chery eQ1 / DR 1.0",
                "scope": "chery_eq1_bms_voltage_frames",
                "extra": {
                    "format": "chery_eq1_readme_voltage_frame",
                    "source_file": EQ1_README,
                    "frame_id_hex": f"0x{frame_id}",
                    "frame_index": len(seen_frames),
                    "byte_count": len(raw_bytes),
                    "passive_read_only": True,
                    "note": (
                        "README notes 0x10C1 = 4289 mV; frames are passive "
                        "CAN voltage broadcasts."
                    ),
                },
            }
            batch.add_row(
                "can_messages",
                frame_row,
                source=EQ1_README,
                license=LIC_UNLIC,
                confidence=CONF,
            )
            frame_rows += 1

    return {
        "topology_pairs": topo_added,
        "pairs_parsed": [
            {"label": label, "request": f"0x{tx:03X}", "response": f"0x{rx:03X}"}
            for tx, rx, label in pairs
        ],
        "trace_services_observed": trace_services,
        "trace_metadata_rows": trace_rows,
        "readme_voltage_frame_rows": frame_rows,
    }


# ---------------------------------------------------------------------------
# 1d. scapy GMLAN reference facts (GPL-2.0)
# ---------------------------------------------------------------------------
def _ingest_scapy_reference(batch: NormalizedBatch, root: Path) -> dict[str, Any]:
    path = _data_path(root, SCAPY_GMLAN)
    facts: dict[str, Any] = {
        "file": SCAPY_GMLAN,
        "license": LIC_GPL2,
        "present": path.is_file(),
        "services_verified": {},
        "services_required_present": False,
        "isotp_transport": False,
        "usdt_uudt_framing": (
            "GMLAN diagnostics run over ISO-TP (class GMLAN(ISOTP)): USDT "
            "request/response messages use ISO-TP segmentation and UUDT "
            "periodic broadcasts are passive; verified from GMLAN(ISOTP) "
            "inheritance in scapy gmlan.py and GMW3110 service table."
        ),
    }
    if not path.is_file():
        return facts
    text = _read_text(path)
    services: dict[int, str] = {}
    for m in re.finditer(r"0x([0-9a-fA-F]{2})\s*:\s*'([^']+)'", text):
        services.setdefault(int(m.group(1), 16), m.group(2))
    verified = {
        f"0x{code:02X}": services.get(code) for code in sorted(_GMLAN_REQUIRED)
    }
    facts["services_verified"] = verified
    facts["services_required_present"] = all(
        services.get(code) == name for code, name in _GMLAN_REQUIRED.items()
    )
    facts["isotp_transport"] = "class GMLAN(ISOTP)" in text
    _register(
        batch,
        SCAPY_GMLAN,
        kind="gmlan_protocol_reference",
        title="Scapy GMLAN protocol module (GMW3110 reference)",
        license=LIC_GPL2,
        notes=(
            "Verified service IDs: 0xA9 ReadDiagnosticInformation, 0x1A "
            "ReadDataByIdentifier, 0x22 ReadDataByParameterIdentifier, 0x27 "
            "SecurityAccess; GMLAN(ISOTP) transport. Used as provenance/license "
            "for Opel GMLAN body-node topology metadata."
        ),
    )
    return facts


# ---------------------------------------------------------------------------
# 2a. Toyota / Lexus: 32 standard 11-bit pairs + 7 gateway sub-ECUs
# ---------------------------------------------------------------------------
def _ingest_toyota(
    batch: NormalizedBatch,
    root: Path,
    sink: _TopologySink,
) -> dict[str, Any]:
    csv_path = _data_path(root, TOYOTA_CSV)
    standard = 0
    if csv_path.is_file():
        _register(
            batch,
            TOYOTA_CSV,
            kind="caruspex_ecus_csv",
            title="Caruspex Toyota/Lexus ECU TX/RX CSV",
            license=LIC_CARUSPEX_CSV,
            notes=(
                "32 verified 11-bit TX/RX pairs (2005+ Toyota/Lexus incl. TNGA, "
                "hybrid/EV, GR86, Yaris iA). Header cites opendbc MIT, OBDb "
                "CC-BY-SA-4.0 and etnga-obd documentation CC-BY-4.0; body "
                "sub-ECUs behind 0x750 are excluded in the CSV and added from "
                "opendbc/etnga-obd sources."
            ),
        )
        for row in _read_caruspex_csv(csv_path):
            try:
                tx = _hex_int(row.get("request"))
                rx = _hex_int(row.get("response"))
            except (TypeError, ValueError):
                continue
            bits = str(row.get("bits") or "").strip()
            addressing = "29bit" if bits == "29" or tx > 0x7FF else "11bit"
            name_en = (row.get("name_en") or row.get("kind") or f"Toyota ECU {tx:03X}").strip()
            added = sink.add(
                brand="toyota",
                ecu_name=name_en,
                tx_id=tx,
                rx_id=rx,
                addressing=addressing,
                protocol="UDS",
                bus="CAN 11-bit",
                scope="toyota_caruspex_ecus",
                source=TOYOTA_CSV,
                license=LIC_CARUSPEX_CSV,
                dedupe_pair=True,
                extra={
                    "format": "caruspex_ecu_csv",
                    "family": row.get("family"),
                    "kind": row.get("kind"),
                    "name_de": row.get("name_de"),
                    "name_en": name_en,
                    "bits": int(bits) if bits.isdigit() else None,
                    "note": row.get("note"),
                    "scan": row.get("scan"),
                    "request_hex": f"0x{tx:03X}",
                    "response_hex": f"0x{rx:03X}",
                },
            )
            if added:
                standard += 1

    # Register extended-address sources (all exist; each carries evidence token).
    for rel, kind, title, lic, notes in (
        (
            TOYOTA_VALUES,
            "opendbc_toyota_values",
            "opendbc Toyota values.py (gateway sub-ECUs)",
            LIC_MIT,
            "extra_ecus comments: 0x750/0x2c EPB, 0x40 BCM, 0x5f CGW, "
            "0xc7 telematics.",
        ),
        (
            TOYOTA_FP,
            "opendbc_toyota_fingerprints",
            "opendbc Toyota fingerprints.py (gateway sub-ECUs)",
            LIC_MIT,
            "Gateway sub-addresses: (0x750, 0xf) fwdRadar and (0x750, 0x6d) "
            "fwdCamera.",
        ),
        (
            TOYOTA_750_MD,
            "etnga_obd_gateway_doc",
            "etnga-obd 0x750 gateway sub-target table",
            LIC_CC_BY,
            "22 sub-targets behind 0x750/0x758; 0x2A TPMS entry used here.",
        ),
    ):
        if _data_path(root, rel).is_file():
            _register(
                batch,
                rel,
                kind=kind,
                title=title,
                license=lic,
                notes=notes,
            )

    ext_added = 0
    ext_rows: list[dict[str, Any]] = []
    for name, sub, source_rel, lic, note, token in _TOYOTA_EXT_ROWS:
        path = _data_path(root, source_rel)
        text = _read_text(path) if path.is_file() else ""
        evidence_found = bool(text) and (token in text)
        added = sink.add(
            brand="toyota",
            ecu_name=name,
            tx_id=0x750,
            rx_id=0x758,
            addressing="11bit",
            protocol="UDS",
            bus="CAN 11-bit (ISO-TP extended addressing)",
            scope="toyota_gateway_ext",
            source=source_rel,
            license=lic,
            dedupe_pair=False,
            extra={
                "format": "toyota_gateway_extended_addressing",
                "extended_addressing": True,
                "addressing_mode": "ISO-TP mixed addressing (1 address-extension byte)",
                "sub_addr": f"0x{sub:02X}",
                "sub_addr_int": sub,
                "gateway_request_id": "0x750",
                "gateway_response_id": "0x758",
                "response_echoes_sub_addr": True,
                "evidence": note,
                "evidence_token": token,
                "evidence_found": evidence_found,
            },
        )
        if added:
            ext_added += 1
            ext_rows.append(
                {
                    "ecu_name": name,
                    "sub_addr": f"0x{sub:02X}",
                    "source": source_rel,
                    "evidence_found": evidence_found,
                }
            )
    return {
        "standard_pairs": standard,
        "gateway_ext_sub_ecus": ext_added,
        "gateway_ext_rows": ext_rows,
        "total_rows": standard + ext_added,
    }


# ---------------------------------------------------------------------------
# 2b. Honda / Acura: 22 TX/RX pairs + Ldalvik HondaCAN DBC frames
# ---------------------------------------------------------------------------
_DBC_BO_RE = re.compile(r"^BO_\s+(\d+)\s+(\S+)\s*:\s*(\d+)\s+(\S+)")
_DBC_SG_RE = re.compile(r"^\s+SG_\s+(.*)$")


def _parse_dbc_messages(text: str) -> list[dict[str, Any]]:
    messages: list[dict[str, Any]] = []
    current: dict[str, Any] | None = None
    for raw in text.splitlines():
        m = _DBC_BO_RE.match(raw)
        if m:
            current = {
                "id": int(m.group(1)),
                "name": m.group(2).rstrip(":"),
                "dlc": int(m.group(3)),
                "sender": m.group(4),
                "raw_header": raw.strip(),
                "signals": [],
            }
            messages.append(current)
            continue
        sm = _DBC_SG_RE.match(raw)
        if sm and current is not None:
            rest = sm.group(1).strip()
            sig_name = rest.split(":", 1)[0].strip()
            if sig_name:
                current["signals"].append(
                    {"name": sig_name, "definition": rest}
                )
    return messages


def _ingest_honda(
    batch: NormalizedBatch,
    root: Path,
    sink: _TopologySink,
) -> dict[str, Any]:
    csv_path = _data_path(root, HONDA_CSV)
    topology_rows = 0
    if csv_path.is_file():
        _register(
            batch,
            HONDA_CSV,
            kind="caruspex_ecus_csv",
            title="Caruspex Honda/Acura ECU TX/RX CSV",
            license=LIC_CARUSPEX_CSV,
            notes=(
                "22 verified TX/RX pairs: 21x 29-bit 18DAxxF1/18DAF1xx + 1x "
                "11-bit 7E0/7E8. Header cites opendbc MIT and OBDb "
                "CC-BY-SA-4.0."
            ),
        )
        for row in _read_caruspex_csv(csv_path):
            try:
                tx = _hex_int(row.get("request"))
                rx = _hex_int(row.get("response"))
            except (TypeError, ValueError):
                continue
            bits = str(row.get("bits") or "").strip()
            addressing = "29bit" if bits == "29" or tx > 0x7FF else "11bit"
            name_en = (row.get("name_en") or row.get("kind") or f"Honda ECU {tx:X}").strip()
            added = sink.add(
                brand="honda",
                ecu_name=name_en,
                tx_id=tx,
                rx_id=rx,
                addressing=addressing,
                protocol="UDS" if addressing == "29bit" else "ISO 15765-4",
                bus="CAN 29-bit" if addressing == "29bit" else "CAN 11-bit",
                scope="honda_caruspex_ecus",
                source=HONDA_CSV,
                license=LIC_CARUSPEX_CSV,
                dedupe_pair=True,
                extra={
                    "format": "caruspex_ecu_csv",
                    "family": row.get("family"),
                    "kind": row.get("kind"),
                    "name_de": row.get("name_de"),
                    "name_en": name_en,
                    "bits": int(bits) if bits.isdigit() else None,
                    "note": row.get("note"),
                    "request_hex": f"0x{tx:X}",
                    "response_hex": f"0x{rx:X}",
                },
            )
            if added:
                topology_rows += 1

    # honda.csv omits the BCM row (doc section 3.2 lists `40` with OBDb
    # `DA40/40`); add it from the local OBDb Honda signal set (CC-BY-SA-4.0)
    # with the response derived by the Honda 18DAF1<TA> convention.
    bcm_added = 0
    obdb_path = _data_path(root, HONDA_OBDB_BCM)
    if obdb_path.is_file():
        obdb_text = _read_text(obdb_path)
        if '"hdr": "DA40"' in obdb_text:
            added = sink.add(
                brand="honda",
                ecu_name="Body Control Module (BCM / MICU)",
                tx_id=0x18DA40F1,
                rx_id=0x18DAF140,
                addressing="29bit",
                protocol="UDS",
                bus="CAN 29-bit",
                scope="honda_obdb_ecus",
                source=HONDA_OBDB_BCM,
                license=LIC_CC_BY_SA,
                dedupe_pair=True,
                extra={
                    "format": "obdb_v3_hdr_route",
                    "obdb_hdr": "DA40",
                    "obdb_type": "bodyControl",
                    "request_hex": "0x18DA40F1",
                    "response_hex": "0x18DAF140",
                    "response_derived_by_scheme": True,
                    "response_scheme": "TX=0x18DA<TA>F1 -> RX=0x18DAF1<TA>",
                    "note": (
                        "Doc section 3.2 BCM row cites OBDb DA40/40; "
                        "response id 18DAF140 follows the Honda convention."
                    ),
                },
            )
            if added:
                bcm_added += 1
        _register(
            batch,
            HONDA_OBDB_BCM,
            kind="obdb_honda_signalset",
            title="OBDb Honda fallback signal set (DA40 bodyControl)",
            license=LIC_CC_BY_SA,
            notes=(
                "Used only to source the Honda BCM 29-bit route (OBDb hdr "
                "DA40, response by 18DAF1<TA> convention)."
            ),
        )

    dbc_rows = 0
    dbc_stats: dict[str, Any] = {}
    for rel, stem, label in (
        (HONDA_DBC_FIN, "finished", "finished.dbc"),
        (HONDA_DBC_WIP, "wip", "wip.dbc"),
    ):
        path = _data_path(root, rel)
        if not path.is_file():
            continue
        messages = _parse_dbc_messages(_read_text(path))
        seen_ids: set[int] = set()
        rows_for_file = 0
        duplicates: list[int] = []
        for msg in messages:
            if msg["id"] in seen_ids:
                duplicates.append(msg["id"])
                continue
            seen_ids.add(msg["id"])
            ident = f"0X{msg['id']:X}"
            designations = ", ".join(s["name"] for s in msg["signals"][:8])
            content = f"{msg['name']} ({msg['sender']}) signals={len(msg['signals'])}"
            if designations:
                content += ": " + designations
            row = {
                "kind": "honda_bcan_dbc",
                "identifier": ident,
                "name": msg["name"],
                "bus": "B-CAN",
                "dlc": msg["dlc"],
                "period_ms": None,
                "content": content,
                "fields_json": {
                    "sender": msg["sender"],
                    "raw_bo_line": msg["raw_header"],
                    "signals": msg["signals"],
                },
                "brand": "honda",
                "vehicle": "Honda Accord 9.5G (2016-2017)",
                "scope": f"honda_bcan_ldalvik_{stem}",
                "extra": {
                    "format": "ldalvik_hondacan_dbc",
                    "file": rel,
                    "raw_id_decimal": msg["id"],
                    "raw_id_hex": f"0x{msg['id']:X}",
                    "sender": msg["sender"],
                    "signal_count": len(msg["signals"]),
                },
            }
            batch.add_row(
                "can_messages",
                row,
                source=rel,
                license=LIC_UNLIC,
                confidence=CONF,
            )
            rows_for_file += 1
        dbc_rows += rows_for_file
        dbc_stats[label] = {
            "rows": rows_for_file,
            "messages_parsed": len(messages),
            "duplicate_ids_skipped": duplicates,
        }
        _register(
            batch,
            rel,
            kind="ldalvik_hondacan_dbc",
            title=f"Ldalvik HondaCAN {label}",
            license=LIC_UNLIC,
            notes=(
                f"{rows_for_file} unique B-CAN messages parsed from {label}; "
                "passive CAN DBC companion to Honda diagnostic topology."
            ),
        )

    return {
        "topology_rows": topology_rows,
        "obdb_bcm_rows": bcm_added,
        "topology_total": topology_rows + bcm_added,
        "dbc_rows": dbc_rows,
        "dbc": dbc_stats,
    }


# ---------------------------------------------------------------------------
# 2c. Opel / Vauxhall: GM GMLAN 11/29-bit + PSA-EMP2 11-bit
# ---------------------------------------------------------------------------
def _ingest_caruspex_topology(
    sink: _TopologySink,
    root: Path,
    *,
    rel: str,
    brand: str,
    scope: str,
    protocol: str,
    bus: str,
    only_pairs: set[tuple[int, int]] | None = None,
    name_overrides: dict[tuple[int, int], str] | None = None,
    extra_base: dict[str, Any] | None = None,
) -> int:
    path = _data_path(root, rel)
    if not path.is_file():
        return 0
    added_count = 0
    for row in _read_caruspex_csv(path):
        try:
            tx = _hex_int(row.get("request"))
            rx = _hex_int(row.get("response"))
        except (TypeError, ValueError):
            continue
        if only_pairs is not None and (tx, rx) not in only_pairs:
            continue
        bits = str(row.get("bits") or "").strip()
        addressing = "29bit" if bits == "29" or tx > 0x7FF or rx > 0x7FF else "11bit"
        family = str(row.get("family") or "").strip()
        kind = str(row.get("kind") or "ecu").strip()
        name_en = (
            (name_overrides or {}).get((tx, rx))
            or row.get("name_en")
            or kind
            or f"{family} ECU {tx:X}"
        ).strip()
        extra: dict[str, Any] = {
            "format": "caruspex_ecu_csv",
            "family": family,
            "kind": kind,
            "name_de": row.get("name_de"),
            "name_en": row.get("name_en"),
            "bits": int(bits) if bits.isdigit() else None,
            "note": row.get("note"),
            "request_hex": f"0x{tx:X}",
            "response_hex": f"0x{rx:X}",
            "request_decimal": tx,
            "response_decimal": rx,
        }
        for opt in ("alarm", "scan"):
            if row.get(opt) is not None:
                extra[opt] = row.get(opt)
        if extra_base:
            extra.update(extra_base)
        added = sink.add(
            brand=brand,
            ecu_name=name_en,
            tx_id=tx,
            rx_id=rx,
            addressing=addressing,
            protocol=protocol,
            bus=bus,
            scope=scope,
            source=rel,
            license=LIC_CARUSPEX_CSV,
            dedupe_pair=True,
            extra=extra,
        )
        if added:
            added_count += 1
    return added_count


def _ingest_opel(
    batch: NormalizedBatch,
    root: Path,
    sink: _TopologySink,
    gmlan_facts: dict[str, Any],
) -> dict[str, Any]:
    for rel, kind, title, notes in (
        (
            OPEL_CSV,
            "caruspex_ecus_csv",
            "Caruspex Opel/Vauxhall PSA-EMP2 ECU TX/RX CSV",
            "10 Opel PSA-EMP2 pairs (Corsa F / Mokka B / Astra L; ISO and "
            "non-+8 PSA offsets).",
        ),
        (
            GM_CSV,
            "caruspex_ecus_csv",
            "Caruspex GM GMLAN/Global-B ECU TX/RX CSV",
            "GM GMLAN 11-bit, 0x24x/0x64x body nodes, Global-B 29-bit "
            "(14DAxxF1/142AF1xx) and Ultium pairs; overlapping 7E0/7E8 with "
            "opel.csv deduped.",
        ),
        (
            PSA_CSV,
            "caruspex_ecus_csv",
            "Caruspex PSA-EMP2 ECU TX/RX CSV",
            "PSA-EMP2 shared rows applied to Opel: BSI 752/652, gear selector "
            "74D/64D, front radar 6B6/696.",
        ),
    ):
        if _data_path(root, rel).is_file():
            _register(
                batch,
                rel,
                kind=kind,
                title=title,
                license=LIC_CARUSPEX_CSV,
                notes=notes,
            )

    dedupe_start = len(sink.skipped_pair_dupes)
    n_opel = _ingest_caruspex_topology(
        sink,
        root,
        rel=OPEL_CSV,
        brand="opel",
        scope="opel_psa_emp2_csv",
        protocol="UDS",
        bus="CAN 11-bit",
        extra_base={"era": "Stellantis PSA-EMP2", "topology_family": "opel_psa_emp2"},
    )
    n_gm = _ingest_caruspex_topology(
        sink,
        root,
        rel=GM_CSV,
        brand="opel",
        scope="opel_gm_gmlan_csv",
        protocol="GMLAN",
        bus="HS-CAN/SW-CAN",
        extra_base={
            "era": "GM GMLAN / Global-B",
            "topology_family": "opel_gm_gmlan",
            "gmlan_protocol_reference": SCAPY_GMLAN,
        },
    )
    n_psa_extra = _ingest_caruspex_topology(
        sink,
        root,
        rel=PSA_CSV,
        brand="opel",
        scope="opel_psa_emp2_shared_csv",
        protocol="UDS",
        bus="CAN 11-bit",
        only_pairs={(0x752, 0x652), (0x74D, 0x64D), (0x6B6, 0x696)},
        name_overrides={
            (0x752, 0x652): "Body Systems Interface (BSI / BCM)",
            (0x74D, 0x64D): "Gear Selector",
            (0x6B6, 0x696): "Front Radar",
        },
        extra_base={
            "era": "Stellantis PSA-EMP2",
            "topology_family": "opel_psa_emp2",
            "psa_shared_platform_row": True,
        },
    )

    n_scapy = 0
    if _data_path(root, SCAPY_GMLAN).is_file():
        for name, tx, rx in _OPEL_GMLAN_NODES:
            added = sink.add(
                brand="opel",
                ecu_name=name,
                tx_id=tx,
                rx_id=rx,
                addressing="11bit",
                protocol="GMLAN",
                bus="HS-CAN/SW-CAN",
                scope="opel_gmlan_body_nodes",
                source=SCAPY_GMLAN,
                license=LIC_GPL2,
                dedupe_pair=True,
                extra={
                    "format": "gmlan_body_node_scheme",
                    "era": "GM GMLAN (GMW3110)",
                    "request_hex": f"0x{tx:03X}",
                    "response_hex": f"0x{rx:03X}",
                    "response_offset": 0x400,
                    "uudt_response_hex": f"0x{tx + 0x300:03X}",
                    "gmlan_reference": SCAPY_GMLAN,
                    "gmlan_reference_license": LIC_GPL2,
                    "gmlan_services_verified": gmlan_facts.get("services_verified"),
                    "usdt_uudt_framing": gmlan_facts.get("usdt_uudt_framing"),
                    "note": (
                        "GMLAN node map: USDT request 0x240+x / response 0x640+x, "
                        "UUDT periodic response 0x540+x; provenance scapy/gmlan.py."
                    ),
                },
            )
            if added:
                n_scapy += 1

    total = n_opel + n_gm + n_psa_extra + n_scapy
    return {
        "opel_csv_rows": n_opel,
        "gm_csv_rows_added": n_gm,
        "psa_csv_rows_added": n_psa_extra,
        "scapy_gmlan_rows": n_scapy,
        "total_rows": total,
        "deduped_pairs": list(sink.skipped_pair_dupes[dedupe_start:]),
    }


# ---------------------------------------------------------------------------
# 2d. Fiat / Alfa Romeo: 22+ 29-bit modules + legacy KWP + PSA E-Doblo
# ---------------------------------------------------------------------------
def _ingest_fiat(
    batch: NormalizedBatch,
    root: Path,
    sink: _TopologySink,
) -> dict[str, Any]:
    n_csv = 0
    if _data_path(root, FIAT_CSV).is_file():
        _register(
            batch,
            FIAT_CSV,
            kind="caruspex_ecus_csv",
            title="Caruspex Fiat/Alfa Romeo/Lancia ECU TX/RX CSV",
            license=LIC_CARUSPEX_CSV,
            notes=(
                "20 pairs incl. 6 29-bit FCA modules, legacy 11-bit and PSA-EMP2 "
                "E-Doblo crossovers (6A2/682, 6B4/694, 752/652 etc.); header "
                "cites OBDb CC-BY-SA-4.0, OVMS/DPFMonitor MIT."
            ),
        )
        n_csv = _ingest_caruspex_topology(
            sink,
            root,
            rel=FIAT_CSV,
            brand="fiat",
            scope="fiat_caruspex_ecus",
            protocol="UDS",
            bus="CAN",
            extra_base={"topology_family": "fiat_caruspex_csv"},
        )

    n_json = 0
    json_pairs_total = 0
    json_skipped_overlap: list[str] = []
    json_path = _data_path(root, FIAT_FULL_JSON)
    if json_path.is_file():
        raw = _read_json(json_path)
        ecus = raw.get("ecus") if isinstance(raw, dict) else raw
        lic = (
            str(raw.get("license") or LIC_APACHE)
            if isinstance(raw, dict)
            else LIC_APACHE
        )
        pair_entries: dict[tuple[int, int], dict[str, Any]] = {}
        if isinstance(ecus, list):
            for ecu in ecus:
                if not isinstance(ecu, dict):
                    continue
                display = ecu.get("display_name")
                if isinstance(display, dict):
                    name = display.get("en") or display.get("fr") or ""
                else:
                    name = str(display or "")
                name = str(name or ecu.get("model") or "").strip()
                for addr in ecu.get("addressing") or []:
                    if not isinstance(addr, dict):
                        continue
                    req_raw = addr.get("request_id")
                    resp_raw = addr.get("response_id")
                    if not req_raw or not resp_raw:
                        continue
                    try:
                        tx = int(str(req_raw), 0)
                        rx = int(str(resp_raw), 0)
                    except ValueError:
                        continue
                    entry = pair_entries.setdefault(
                        (tx, rx),
                        {
                            "names": [],
                            "protocols": [],
                            "buses": [],
                            "cars": [],
                            "platforms": [],
                        },
                    )
                    if name and name not in entry["names"]:
                        entry["names"].append(name)
                    proto = str(addr.get("protocol") or "").strip()
                    if proto and proto not in entry["protocols"]:
                        entry["protocols"].append(proto)
                    bus_name = str(addr.get("bus") or "").strip()
                    if bus_name and bus_name not in entry["buses"]:
                        entry["buses"].append(bus_name)
                    for car in ecu.get("cars") or []:
                        if str(car) not in entry["cars"]:
                            entry["cars"].append(str(car))
                    plat = str(ecu.get("platform") or "")
                    if plat and plat not in entry["platforms"]:
                        entry["platforms"].append(plat)
        json_pairs_total = len(pair_entries)
        for (tx, rx), entry in sorted(pair_entries.items()):
            addressing = "29bit" if tx > 0x7FF or rx > 0x7FF else "11bit"
            protocols = sorted(entry["protocols"])
            protocol = "UDS" if "UDS" in protocols else (protocols[0] if protocols else "UDS")
            names = sorted(entry["names"])
            name = names[0] if names else f"Fiat ECU {tx:X}/{rx:X}"
            cars = sorted(entry["cars"])
            legacy = bool(protocols) and all(p.startswith("KWP") for p in protocols)
            extra = {
                "format": "psa_re_fiat_full_addressing",
                "display_names": names,
                "protocols": protocols,
                "buses": sorted(entry["buses"]),
                "cars": cars,
                "platforms": sorted(entry["platforms"]),
                "request_hex": f"0x{tx:X}",
                "response_hex": f"0x{rx:X}",
                "legacy_kwp_can": legacy or (tx == 0x7B0 and addressing == "11bit"),
                "legacy_kwp_protocols": protocols,
                "source_license": lic,
            }
            added = sink.add(
                brand="fiat",
                ecu_name=name,
                tx_id=tx,
                rx_id=rx,
                addressing=addressing,
                protocol=protocol,
                bus=(sorted(entry["buses"])[0] if entry["buses"] else "CAN"),
                scope="fiat_psa_re_fiat_full",
                source=FIAT_FULL_JSON,
                license=lic,
                dedupe_pair=True,
                extra=extra,
            )
            if added:
                n_json += 1
            else:
                json_skipped_overlap.append(f"0x{tx:X}/0x{rx:X}")
        _register(
            batch,
            FIAT_FULL_JSON,
            kind="psa_re_fiat_full_json",
            title="PSA-RE FIAT.full.json addressing map",
            license=lic,
            notes=(
                f"{json_pairs_total} unique addressing pairs parsed; {n_json} new "
                "rows added for fiat (11x 29-bit, 3x legacy KWP-PSA2000 7B0/7Cx, "
                "1x 11-bit); overlaps deduped against fiat.csv."
            ),
        )

    n_wp23 = 0
    wp23_stats: list[dict[str, Any]] = []
    for spec in _FIAT_WP23_EXTRA:
        source_rel = spec["source"]
        path = _data_path(root, source_rel)
        if not path.is_file():
            continue
        text = _read_text(path)
        tx, rx = int(spec["tx"]), int(spec["rx"])
        tx_token = f"{tx:08X}"
        rx_token = f"{rx:08X}"
        tx_line = _evidence_line(text, tx_token)
        rx_line = _evidence_line(text, rx_token)
        extra = {
            "format": "wp23_fiat_29bit_extra",
            "note": spec["note"],
            "request_hex": f"0x{tx:08X}",
            "response_hex": f"0x{rx:08X}",
            "tx_evidence_token": tx_token,
            "tx_evidence_line": tx_line,
            "rx_evidence_token": rx_token,
            "rx_evidence_line": rx_line,
            "response_derived_by_scheme": rx_line is None,
            "response_scheme": "TX=0x18DA<TA>F1 -> RX=0x18DAF1<TA>",
        }
        added = sink.add(
            brand="fiat",
            ecu_name=spec["name"],
            tx_id=tx,
            rx_id=rx,
            addressing="29bit",
            protocol="UDS",
            bus="CAN 29-bit",
            scope="fiat_wp23_29bit_extra",
            source=source_rel,
            license=spec["license"],
            dedupe_pair=True,
            extra=extra,
        )
        if added:
            n_wp23 += 1
        wp23_stats.append(
            {
                "ecu_name": spec["name"],
                "request": f"0x{tx:08X}",
                "response": f"0x{rx:08X}",
                "source": source_rel,
                "license": spec["license"],
                "tx_evidence_line": tx_line,
                "rx_evidence_line": rx_line,
                "added": added,
            }
        )
        kind_map = {
            ALFA_TELEM_C: "alfa_racex_uds_telemetry_c",
            ALFA_QV_C: "alfa_racex_qv_exhaust_c",
            ALFA_AWD_C: "alfa_racex_awd_c",
            ALFA_ROUTE_H: "alfa_racex_route_service_h",
            GIUCAN_DASH_H: "giucan_dashboard_h",
        }
        _register(
            batch,
            source_rel,
            kind=kind_map.get(source_rel, "fiat_29bit_evidence"),
            title=f"Fiat/Alfa 29-bit topology evidence: {source_rel.rsplit('/', 1)[-1]}",
            license=spec["license"],
            notes=(
                f"Provides 29-bit UDS target 0x{tx:X} for {spec['name']} "
                f"(tx evidence line={tx_line}, rx evidence line={rx_line}; "
                "response id by 18DAF1<TA> convention when not literal)."
            ),
        )

    return {
        "fiat_csv_rows": n_csv,
        "fiat_full_json_pairs": json_pairs_total,
        "fiat_full_json_rows_added": n_json,
        "fiat_full_json_overlaps": json_skipped_overlap,
        "wp23_29bit_rows_added": n_wp23,
        "wp23_rows": wp23_stats,
        "total_rows": n_csv + n_json + n_wp23,
    }


# ---------------------------------------------------------------------------
# 2e. MG / SAIC: 21 verified 11-bit TX/RX pairs from mg.csv
# ---------------------------------------------------------------------------
def _ingest_mg(
    batch: NormalizedBatch,
    root: Path,
    sink: _TopologySink,
) -> dict[str, Any]:
    csv_path = _data_path(root, MG_CSV)
    rows_added = 0
    if not csv_path.is_file():
        return {"rows_added": 0}
    _register(
        batch,
        MG_CSV,
        kind="caruspex_ecus_csv",
        title="Caruspex MG (SAIC) ECU TX/RX CSV",
        license=LIC_CARUSPEX_CSV,
        notes=(
            "21 verified 11-bit TX/RX pairs (RX=TX+8) from OVMS MIT, OBDb "
            "CC-BY-SA-4.0 and ISO 15765-4; BCM 740/748 flagged alarm-sensitive "
            "when locked."
        ),
    )
    for row in _read_caruspex_csv(csv_path):
        try:
            tx = _hex_int(row.get("request"))
            rx = _hex_int(row.get("response"))
        except (TypeError, ValueError):
            continue
        bits = str(row.get("bits") or "").strip()
        addressing = "29bit" if bits == "29" or tx > 0x7FF else "11bit"
        name_en = (row.get("name_en") or row.get("kind") or f"MG ECU {tx:03X}").strip()
        extra: dict[str, Any] = {
            "format": "caruspex_ecu_csv",
            "family": row.get("family"),
            "kind": row.get("kind"),
            "name_de": row.get("name_de"),
            "name_en": name_en,
            "bits": int(bits) if bits.isdigit() else None,
            "note": row.get("note"),
            "request_hex": f"0x{tx:03X}",
            "response_hex": f"0x{rx:03X}",
        }
        for opt in ("alarm", "scan"):
            if row.get(opt) is not None:
                extra[opt] = row.get(opt)
        if tx == 0x740 and rx == 0x748:
            extra["caution"] = (
                "OVMS manual warns horn/alarm can sound if BCM polled while locked."
            )
        added = sink.add(
            brand="mg",
            ecu_name=name_en,
            tx_id=tx,
            rx_id=rx,
            addressing=addressing,
            protocol="UDS",
            bus="CAN 11-bit",
            scope="mg_caruspex_ecus",
            source=MG_CSV,
            license=LIC_CARUSPEX_CSV,
            dedupe_pair=True,
            extra=extra,
        )
        if added:
            rows_added += 1
    return {"rows_added": rows_added}


# ---------------------------------------------------------------------------
# Main ingest
# ---------------------------------------------------------------------------
def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    sink = _TopologySink(batch)

    dash_stats = _ingest_dash_t7(batch, root, sink)
    jaecoo_stats = _ingest_jaecoo(batch, root, sink)
    eq1_stats = _ingest_eq1(batch, root, sink)
    gmlan_facts = _ingest_scapy_reference(batch, root)
    toyota_stats = _ingest_toyota(batch, root, sink)
    honda_stats = _ingest_honda(batch, root, sink)
    opel_stats = _ingest_opel(batch, root, sink, gmlan_facts)
    fiat_stats = _ingest_fiat(batch, root, sink)
    mg_stats = _ingest_mg(batch, root, sink)

    _sync_source_records(batch)

    topology_rows = batch.rows.get("ecu_topology", [])
    dids_rows = batch.rows.get("dids_pids", [])
    can_rows = batch.rows.get("can_messages", [])
    by_table = {
        table: len(rows) for table, rows in sorted(batch.rows.items()) if rows
    }
    topo_by_brand = dict(
        sorted(Counter(r["brand"] for r in topology_rows).items())
    )
    topo_by_addressing = dict(
        sorted(Counter(r["addressing"] for r in topology_rows).items())
    )
    dids_by_brand = dict(sorted(Counter(r["brand"] for r in dids_rows).items()))
    dids_by_kind = dict(sorted(Counter(r["kind"] for r in dids_rows).items()))
    dids_by_brand_kind = dict(
        sorted(
            Counter(
                f"{r['brand']}:{r['kind']}" for r in dids_rows
            ).items()
        )
    )
    can_by_brand = dict(sorted(Counter(r["brand"] for r in can_rows).items()))
    can_by_kind = dict(sorted(Counter(r["kind"] for r in can_rows).items()))
    chery_dids = [r for r in dids_rows if r["brand"] == "chery"]
    chery_topology = [r for r in topology_rows if r["brand"] == "chery"]

    batch.stats = {
        "total_rows": sum(len(rows) for rows in batch.rows.values()),
        "by_table": by_table,
        "topology_by_brand": topo_by_brand,
        "topology_by_addressing": topo_by_addressing,
        "dids_by_brand": dids_by_brand,
        "dids_by_kind": dids_by_kind,
        "dids_by_brand_kind": dids_by_brand_kind,
        "can_messages_by_brand": can_by_brand,
        "can_messages_by_kind": can_by_kind,
        "chery": {
            "topology_pairs": len(chery_topology),
            "dids_rows_total": len(chery_dids),
            "dash_t7": dash_stats,
            "jaecoo_j5_ev": jaecoo_stats,
            "eq1_ev": eq1_stats,
        },
        "toyota": toyota_stats,
        "honda": honda_stats,
        "opel": opel_stats,
        "fiat": fiat_stats,
        "mg": mg_stats,
        "gmlan_reference": gmlan_facts,
        "deduped_topology_pairs": list(sink.skipped_pair_dupes),
        "skipped_exact_topology_dupes": list(sink.skipped_exact_dupes),
        "sources": {
            rel: {
                "kind": entry["kind"],
                "license": entry["license"],
                "records": entry["records"],
            }
            for rel, entry in sorted(batch.sources.items())
        },
    }
    return batch


# ---------------------------------------------------------------------------
# Self-test
# ---------------------------------------------------------------------------
def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    allowed_addressing = {"11bit", "29bit", "bmw_ext"}
    assert isinstance(batch, NormalizedBatch)
    assert batch.rows.get("ecu_topology"), "no ecu_topology rows"
    assert batch.rows.get("dids_pids"), "no dids_pids rows"
    assert batch.rows.get("can_messages"), "no can_messages rows"
    # Global provenance / value invariants.
    for table, rows in batch.rows.items():
        for row in rows:
            assert row.get("vehicle_verified") == 0, (table, row)
            assert str(row.get("source") or "").strip(), (table, row)
            assert str(row.get("license") or "").strip(), (table, row)
            assert row.get("confidence") in ALLOWED_CONFIDENCE, (table, row)
            assert row["source"] in batch.sources, (
                f"{table} row source not registered: {row['source']}"
            )
    # Sources exist on disk and have positive record counts.
    for rel, entry in batch.sources.items():
        assert rel.startswith("data/"), rel
        path = data_root / rel[len("data/") :]
        assert path.exists(), f"missing source path {rel}"
        assert entry.get("license"), (rel, entry)
        assert entry.get("kind"), (rel, entry)
        assert int(entry.get("records") or 0) > 0, (
            f"registered source has 0 records: {rel}"
        )

    # Validate topology rows + unique keys.
    topo = batch.rows["ecu_topology"]
    topo_keys: set[tuple] = set()
    for row in topo:
        addressing = row["addressing"]
        assert addressing in allowed_addressing, row
        tx, rx = int(row["tx_id"]), int(row["rx_id"])
        assert tx > 0 and rx > 0, row
        if addressing == "11bit":
            assert 0 < tx <= 0x7FF and 0 < rx <= 0x7FF, row
        else:
            assert 0 < tx <= 0x1FFFFFFF and 0 < rx <= 0x1FFFFFFF, row
        key = (
            row["brand"],
            row["ecu_name"],
            row["addressing"],
            tx,
            rx,
        )
        assert key not in topo_keys, f"duplicate topology key {key}"
        topo_keys.add(key)

    by_brand = Counter(r["brand"] for r in topo)

    def find(
        brand: str,
        tx: int,
        rx: int,
        addressing: str | None = None,
    ) -> bool:
        return any(
            r["brand"] == brand
            and int(r["tx_id"]) == tx
            and int(r["rx_id"]) == rx
            and (addressing is None or r["addressing"] == addressing)
            for r in topo
        )

    # ---- Chery topology + DIDs ------------------------------------------
    assert by_brand["chery"] >= 9, by_brand
    for tx, rx in (
        (0x7E0, 0x7E8),
        (0x7E1, 0x7E9),
        (0x700, 0x710),
        (0x703, 0x713),
        (0x720, 0x730),
        (0x740, 0x750),
        (0x74B, 0x75B),
        (0x706, 0x716),
        (0x728, 0x738),
        (0x7E5, 0x7ED),
        (0x7E3, 0x7EB),
    ):
        assert find("chery", tx, rx, "11bit"), (hex(tx), hex(rx))
    assert all(r["addressing"] == "11bit" for r in topo if r["brand"] == "chery")

    dids = batch.rows["dids_pids"]
    dids_keys: set[tuple] = set()
    for row in dids:
        key = (row["kind"], row["identifier"], row["brand"], row["scope"])
        assert key not in dids_keys, f"duplicate dids_pids key {key}"
        dids_keys.add(key)

    dash_dids = [
        r
        for r in dids
        if r["brand"] == "chery"
        and r["kind"] == "did"
        and r["source"].startswith(DASH_REL_PREFIX)
    ]
    dash_pids = [
        r
        for r in dids
        if r["brand"] == "chery"
        and r["kind"] == "pid"
        and r["source"].startswith(DASH_REL_PREFIX)
    ]
    jaecoo_reqs = [
        r
        for r in dids
        if r["brand"] == "chery"
        and r["kind"] == "did"
        and r["scope"] == "jaecoo_j5_ev"
    ]
    jaecoo_sigs = [
        r
        for r in dids
        if r["brand"] == "chery"
        and r["kind"] == "did_signal"
        and r["scope"].startswith("jaecoo_j5_ev_")
    ]
    assert len(dash_dids) == 87, len(dash_dids)
    assert len({(r["header"], r["identifier"], r["name"]) for r in dash_dids}) == 87
    assert len(dash_pids) == 41, len(dash_pids)
    assert len({r["identifier"] for r in dash_pids}) == 32, (
        len({r["identifier"] for r in dash_pids})
    )
    assert len(jaecoo_reqs) == 40, len(jaecoo_reqs)
    assert len(jaecoo_sigs) == 61, len(jaecoo_sigs)
    chery_uds_rows = len(dash_dids) + len(jaecoo_reqs) + len(jaecoo_sigs)
    assert chery_uds_rows >= 127, chery_uds_rows
    assert sum(1 for r in dids if r["brand"] == "chery") >= 127
    for row in dash_dids:
        assert re.fullmatch(r"22[0-9A-F]{4}", row["identifier"]), row
        assert row["header"] and row["formula"], row
        extra = _extra_of(row)
        assert extra.get("format") == "chery_dash_t7_did", row
        assert extra.get("profiles"), row
    dash_did_ids = {r["identifier"] for r in dash_dids}
    for ident in ("22018A", "220A5F", "223003", "223404", "226802"):
        assert ident in dash_did_ids, ident
    for row in jaecoo_reqs:
        assert re.fullmatch(r"22[0-9A-F]{4}", row["identifier"]), row
        assert row["header"] and row["ecu"], row
        extra = _extra_of(row)
        assert extra.get("model") == "Jaecoo J5 EV MY26", row
    for row in jaecoo_sigs:
        assert row["formula"] and row["header"], row
        extra = _extra_of(row)
        assert extra.get("did") and extra.get("request"), row
        assert row["scope"] == f"jaecoo_j5_ev_{extra['request']}", row
    sig_names = {r["identifier"] for r in jaecoo_sigs}
    assert len(sig_names) == 61
    assert {"BMS_REAL_SOC", "BMS_SOH", "BMS_PACK_VOLTAGE"} <= sig_names

    # ---- Toyota 32 + 7 extended -----------------------------------------
    assert by_brand["toyota"] >= 39, by_brand
    toyota_rows = [r for r in topo if r["brand"] == "toyota"]
    toyota_ext = [
        r
        for r in toyota_rows
        if int(r["tx_id"]) == 0x750 and int(r["rx_id"]) == 0x758
    ]
    assert len(toyota_ext) == 7, len(toyota_ext)
    assert len(toyota_rows) - len(toyota_ext) == 32, len(toyota_rows)
    ext_addrs = set()
    for row in toyota_ext:
        extra = _extra_of(row)
        assert extra.get("extended_addressing") is True, row
        assert extra.get("evidence_found") is True, row
        sub = str(extra.get("sub_addr") or "").upper()
        assert re.fullmatch(r"0X[0-9A-F]{2}", sub), (sub, row)
        ext_addrs.add(sub)
        assert int(extra.get("sub_addr_int", -1)) == int(sub, 16), row
        assert row["addressing"] == "11bit", row
    assert ext_addrs == {"0X0F", "0X2A", "0X2C", "0X40", "0X5F", "0X6D", "0XC7"}, ext_addrs
    for tx, rx in (
        (0x7E0, 0x7E8),
        (0x700, 0x708),
        (0x7D2, 0x7DA),
        (0x747, 0x74F),
        (0x753, 0x75B),
        (0x7A2, 0x7AA),
        (0x7A3, 0x7AB),
        (0x720, 0x728),
        (0x760, 0x768),
    ):
        assert find("toyota", tx, rx, "11bit"), (hex(tx), hex(rx))

    # ---- Honda 22 from CSV + BCM 40 from OBDb = 23 ----------------------
    assert by_brand["honda"] >= 22, by_brand
    honda_rows = [r for r in topo if r["brand"] == "honda"]
    assert len(honda_rows) >= 22, len(honda_rows)
    assert sum(1 for r in honda_rows if r["addressing"] == "29bit") >= 21
    assert find("honda", 0x7E0, 0x7E8, "11bit")
    for tx, rx in (
        (0x18DA10F1, 0x18DAF110),
        (0x18DA11F1, 0x18DAF111),
        (0x18DA0EF1, 0x18DAF10E),
        (0x18DA1EF1, 0x18DAF11E),
        (0x18DA1DF1, 0x18DAF11D),
        (0x18DA0BF1, 0x18DAF10B),
        (0x18DA28F1, 0x18DAF128),
        (0x18DA2BF1, 0x18DAF12B),
        (0x18DA2AF1, 0x18DAF12A),
        (0x18DA30F1, 0x18DAF130),
        (0x18DA40F1, 0x18DAF140),
        (0x18DA53F1, 0x18DAF153),
        (0x18DA60F1, 0x18DAF160),
        (0x18DA61F1, 0x18DAF161),
        (0x18DAB0F1, 0x18DAF1B0),
        (0x18DAB5F1, 0x18DAF1B5),
        (0x18DAEFF1, 0x18DAF1EF),
        (0x18DA01F1, 0x18DAF101),
        (0x18DA16F1, 0x18DAF116),
        (0x18DA15F1, 0x18DAF115),
        (0x18DA26F1, 0x18DAF126),
        (0x18DACBF1, 0x18DAF1CB),
    ):
        assert find("honda", tx, rx, "29bit"), (hex(tx), hex(rx))

    # ---- Opel 34 ---------------------------------------------------------
    assert by_brand["opel"] >= 34, by_brand
    opel_rows = [r for r in topo if r["brand"] == "opel"]
    assert len(opel_rows) == 34, len(opel_rows)
    for tx, rx, addr in (
        (0x7E0, 0x7E8, "11bit"),
        (0x7E2, 0x7EA, "11bit"),
        (0x7E1, 0x7E9, "11bit"),
        (0x7E4, 0x7EC, "11bit"),
        (0x7E5, 0x7ED, "11bit"),
        (0x241, 0x641, "11bit"),
        (0x242, 0x642, "11bit"),
        (0x243, 0x643, "11bit"),
        (0x244, 0x644, "11bit"),
        (0x247, 0x647, "11bit"),
        (0x248, 0x648, "11bit"),
        (0x24B, 0x64B, "11bit"),
        (0x257, 0x657, "11bit"),
        (0x258, 0x658, "11bit"),
        (0x14DA11F1, 0x142AF111, "29bit"),
        (0x14DA18F1, 0x142AF118, "29bit"),
        (0x14DA28F1, 0x142AF128, "29bit"),
        (0x6A8, 0x688, "11bit"),
        (0x6A9, 0x689, "11bit"),
        (0x6A2, 0x682, "11bit"),
        (0x6A6, 0x686, "11bit"),
        (0x6AD, 0x68D, "11bit"),
        (0x6B4, 0x694, "11bit"),
        (0x6B5, 0x695, "11bit"),
        (0x590, 0x58F, "11bit"),
        (0x74A, 0x64A, "11bit"),
        (0x752, 0x652, "11bit"),
    ):
        assert find("opel", tx, rx, addr), (hex(tx), hex(rx), addr)
    # GMLAN body-node rows attributed to scapy/gmlan.py keep GPL-2.0.
    scapy_rows = [r for r in topo if r["source"] == SCAPY_GMLAN]
    assert len(scapy_rows) == 4, len(scapy_rows)
    assert all(r["license"] == LIC_GPL2 for r in scapy_rows)
    facts = batch.stats.get("gmlan_reference") or {}
    assert facts.get("services_required_present") is True, facts
    assert facts.get("isotp_transport") is True, facts
    scapy_text = _read_text(data_root / SCAPY_GMLAN[len("data/") :])
    for name in (
        "ReadDiagnosticInformation",
        "ReadDataByIdentifier",
        "ReadDataByParameterIdentifier",
        "SecurityAccess",
    ):
        assert name in scapy_text, name
    assert "class GMLAN(ISOTP)" in scapy_text

    # ---- Fiat 22+ 29-bit + legacy + PSA ---------------------------------
    assert by_brand["fiat"] >= 22, by_brand
    fiat_rows = [r for r in topo if r["brand"] == "fiat"]
    assert len(fiat_rows) >= 35, len(fiat_rows)
    fiat_29 = [
        r
        for r in fiat_rows
        if r["addressing"] == "29bit"
        and int(r["tx_id"]) > 0x7FF
    ]
    assert len(fiat_29) == 22, len(fiat_29)
    for tx, rx in _FIAT_DOC_29BIT:
        assert find("fiat", tx, rx, "29bit"), (hex(tx), hex(rx))
    for tx, rx in (
        (0x7B0, 0x7C0),
        (0x7B0, 0x7C3),
        (0x7B0, 0x7DA),
    ):
        assert find("fiat", tx, rx, "11bit"), (hex(tx), hex(rx))
    legacy_rows = [
        r
        for r in fiat_rows
        if _extra_of(r).get("legacy_kwp_can") is True
    ]
    assert len(legacy_rows) >= 3, len(legacy_rows)
    for tx, rx in (
        (0x6A2, 0x682),
        (0x6B4, 0x694),
        (0x752, 0x652),
        (0x7E0, 0x7E8),
    ):
        assert find("fiat", tx, rx, "11bit"), (hex(tx), hex(rx))

    # ---- MG 21 exactly ---------------------------------------------------
    assert by_brand["mg"] == 21, by_brand
    mg_rows = [r for r in topo if r["brand"] == "mg"]
    assert len(mg_rows) == 21
    assert all(r["addressing"] == "11bit" for r in mg_rows)
    for tx, rx in (
        (0x7E0, 0x7E8),
        (0x7E5, 0x7ED),
        (0x710, 0x718),
        (0x740, 0x748),
        (0x760, 0x768),
        (0x7E1, 0x7E9),
    ):
        assert find("mg", tx, rx, "11bit"), (hex(tx), hex(rx))

    # ---- eQ1 trace + README frames --------------------------------------
    can_rows = batch.rows["can_messages"]
    can_keys: set[tuple] = set()
    for row in can_rows:
        key = (row["kind"], row["identifier"], row["scope"])
        assert key not in can_keys, f"duplicate can_messages key {key}"
        can_keys.add(key)
    voltage_frames = [
        r for r in can_rows if r["kind"] == "chery_eq1_bms_voltage_frame"
    ]
    assert len(voltage_frames) == 23, len(voltage_frames)
    assert {r["identifier"] for r in voltage_frames} == {
        f"{i:03X}" for i in range(0x541, 0x558)
    }
    trace_rows = [
        r for r in can_rows if r["kind"] == "chery_eq1_tpms_trace_metadata"
    ]
    assert len(trace_rows) == 1, len(trace_rows)
    trace_extra = _extra_of(trace_rows[0])
    assert trace_extra.get("services_observed") == ["10 03", "27 03", "2E 34"]
    assert trace_extra.get("write_instructions_emitted") is False

    # ---- Stats consistency ----------------------------------------------
    stats = batch.stats
    assert stats.get("total_rows") == sum(len(v) for v in batch.rows.values())
    assert stats.get("topology_by_brand") == dict(sorted(by_brand.items()))
    assert stats.get("topology_by_addressing") == dict(
        sorted(Counter(r["addressing"] for r in topo).items())
    )
    assert stats.get("dids_by_brand") == dict(
        sorted(Counter(r["brand"] for r in dids).items())
    )
    assert len(batch.sources) >= 25, len(batch.sources)


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------
def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json", action="store_true", help="emit JSON batch summary")
    parser.add_argument("--selftest", action="store_true", help="run ingestor self-test")
    args = parser.parse_args()
    root = resolve_data_root()
    batch = ingest(root)
    if args.selftest:
        _selftest_checks(batch, root)
    if args.json:
        payload = {
            "module": MODULE,
            "counts": batch.counts(),
            "stats": batch.stats,
            "sources": list(batch.sources.values()),
        }
        print(json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True))
        return 0
    counts = batch.counts()
    total = sum(counts.values())
    if args.selftest:
        print(batch.summary())
        print(
            f"{MODULE}: topology_by_brand="
            + json.dumps(batch.stats["topology_by_brand"], sort_keys=True)
        )
        print(
            f"{MODULE}: dids_by_brand_kind="
            + json.dumps(batch.stats["dids_by_brand_kind"], sort_keys=True)
        )
        print(
            f"{MODULE}: can_messages_by_kind="
            + json.dumps(batch.stats["can_messages_by_kind"], sort_keys=True)
        )
        print(
            f"{MODULE}.selftest OK: rows={total} sources={len(batch.sources)}"
        )
        return 0
    print(batch.summary())
    return 0


if __name__ == "__main__":
    sys.exit(main())
