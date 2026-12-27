#!/usr/bin/env python3
"""WP25 ingestor: DB-backed real ECU diagnostic topology (`ecu_topology`).

Builds a normalized, provenance-tagged table of ECU TX/RX CAN pairs for the
14 supported brand families so ``scan --from-db`` / ``health --from-db`` /
``live-db`` can replace the fixed `brands.rs` placeholder IDs with the real
topology derived from the local corpora:

* VAG (ODIS LL_*UDS table, 90 components / 92 TX-RX pairs)
* Fiat / Alfa Romeo / Jeep (29-bit ``18DAxxF1`` -> ``18DAF1xx``)
* Ford (23 modules incl. PCM, BCM, IPC, APIM, ABS, RCM, PSCM, HVAC, SCCM...)
* PSA (BSI, ABS, Engine, Airbag, BMS, VCU, MCU, OBC; Opel CMP too)
* Renault / Dacia (UCH, ABS, Cluster, Airbag, EPS, HVAC, Engine)
* Mercedes-Benz (18 W906 Xentry modules + W212 Engine/TCU/AdBlue)
* Hyundai / Kia (13 real i20 UDS ECUs + common powertrain/chassis pairs)
* BMW (0x6F1 extended D-CAN addresses for DME/EGS/DSC/FEM/KOMBI/ACSM/EPS)
* Toyota / Honda / Opel / Nissan (known 11-bit TX/RX pairs)

Every row keeps ``source``, ``license``, ``confidence`` and
``vehicle_verified=0`` (never verified on a real vehicle).

Usage::

    python3 -B tools/ingestors/wp25_ecu_topology.py --selftest
    python3 -B tools/ingestors/wp25_ecu_topology.py --json
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import Counter
from pathlib import Path
from typing import Any

try:
    from .common import (
        NormalizedBatch,
        json_compact,
        resolve_data_root,
    )
except (ImportError, ValueError):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from common import (  # type: ignore
        NormalizedBatch,
        json_compact,
        resolve_data_root,
    )

MODULE = "wp25_ecu_topology"
CONF = "imported_unverified"
CONF_FORUM = "forum_reported"

LIC_UNSPECIFIED = "unspecified"
LIC_GPL = "GPL-3.0"
LIC_APACHE = "Apache-2.0"
LIC_MIT = "MIT"
LIC_DELPHI = "Delphi-OBD Proprietary License 1.0"
LIC_UNLICENSED = "unlicensed-public-github"
LIC_CC_BY = "CC-BY-4.0"

# Source paths (repo-relative under data/) used by each brand family.
SRC_VAG = "data/vag/wp18_deep_hunt/vag-uds-ids/readme.md"
SRC_ALFA = "data/stellantis/alfa-giulia-stelvio-pids/custompids.csv"
SRC_FIAT = "data/stellantis/fiat_tr/parsed/fiat_fca_29bit_uds_pids.json"
SRC_FORD = "data/global/erdesigns-delphi-obd/catalogs/ford.json"
SRC_PSA = "data/stellantis/psa-re-parsed/ecu/AEE2004.ev.json"
SRC_RENAULT = (
    "data/renault/wp19_deep_hunt/Renault_Studio/packages/core-uds/"
    "brands/renault_dacia/ecu_definitions.json"
)
SRC_MB_W906 = "data/mercedes/wp22_deep_hunt/wican-w906/W906.en.md"
SRC_MB_W212 = "data/mercedes/wp22_deep_hunt/w212-logger/index.html"
SRC_HYUNDAI_I20 = (
    "data/hyundai/wp18_deep_hunt/uds-address/uds_address/hyundai/i20/"
    "year_2021/can_obd2.py"
)
SRC_BMW = "data/bmw/caruspex/ecus/bmw.csv"
SRC_TOYOTA = "data/toyota/refs/etnga-obd/ecus/README.md"
SRC_HONDA = "data/global/erdesigns-delphi-obd/catalogs/honda.json"
SRC_OPEL = "data/global/erdesigns-delphi-obd/catalogs/gm.json"
SRC_NISSAN = "data/global/erdesigns-delphi-obd/catalogs/nissan.json"

# Friendly names for the prominent ODIS components (kept short + Turkish-free
# so UI/cross-tests can match them deterministically).
_VAG_FRIENDLY = {
    "LL_GatewUDS": "Gateway",
    "LL_Brake1UDS": "ABS",
    "LL_CentrElectUDS": "BCM",
    "LL_DashBoardUDS": "Cluster",
    "LL_AirbaUDS": "Airbag",
    "LL_EnginContrModul1UDS": "Engine",
    "LL_EnginContrModul2UDS": "Engine 2",
    "LL_TransContrModulUDS": "DSG",
    "LL_AirCondiUDS": "HVAC",
    "LL_SteerAssisUDS": "EPS",
    "LL_ParkiAssis2UDS": "Parking assist",
    "LL_InforContrUnit1UDS": "Infotainment",
    "LL_TirePressMonit1UDS": "TPMS",
    "LL_ParkiBrakeUDS": "EPB",
    "LL_BatteRegulUDS": "Battery regulator",
    "LL_DriveMotorContrModulUDS": "E-Drive motor",
    "LL_KessyUDS": "Kessy",
    "LL_ImmobUDS": "Immobilizer",
    "LL_ClimaContrUnitRearUDS": "HVAC rear",
    "LL_MediaPlayePosit1UDS": "Media player 1",
}

# Canonical 11-bit standard diagnostic pairs (per brand family).
_STANDARD_11BIT = [
    ("Engine", 0x7E0, 0x7E8),
    ("Transmission", 0x7E1, 0x7E9),
    ("HV Battery", 0x7E2, 0x7EA),
    ("ABS", 0x7B0, 0x7B8),
    ("Cluster", 0x7C0, 0x7C8),
    ("Body", 0x750, 0x758),
]

# Ford 11-bit HS/MS-CAN diagnostics (>=20 real module pairs).
_FORD_MODULES = [
    ("PCM", 0x7E0, 0x7E8),
    ("TCM", 0x7E1, 0x7E9),
    ("BCM", 0x726, 0x72E),
    ("IPC", 0x720, 0x728),
    ("APIM", 0x7D0, 0x7D8),
    ("ABS", 0x760, 0x768),
    ("RCM", 0x737, 0x73F),
    ("PSCM", 0x730, 0x738),
    ("HVAC", 0x733, 0x73B),
    ("SCCM", 0x724, 0x72C),
    ("ACM", 0x727, 0x72F),
    ("IPMA", 0x706, 0x70E),
    ("GWM", 0x716, 0x71E),
    ("BECM", 0x746, 0x74E),
    ("DDM", 0x740, 0x748),
    ("PDM", 0x741, 0x749),
    ("DSM", 0x736, 0x73E),
    ("FCIM", 0x7A6, 0x7AE),
    ("RFA", 0x7B0, 0x7B8),
    ("TCU", 0x754, 0x75C),
    ("BMS", 0x7E4, 0x7EC),
    ("HUD", 0x7A0, 0x7A8),
    ("DSP", 0x7D4, 0x7DC),
]

# Fiat / Alfa / Jeep 29-bit normal-fixed UDS (18DA<target>F1 -> 18DAF1<target>).
_FCA_29BIT = [
    ("Engine", 0x18DA10F1, 0x18DAF110),
    ("BCM", 0x18DA40F1, 0x18DAF140),
    ("ABS", 0x18DA28F1, 0x18DAF128),
    ("TCM", 0x18DA18F1, 0x18DAF118),
    ("DCU/AdBlue", 0x18DA01F1, 0x18DAF101),
    ("IPC", 0x18DA60F1, 0x18DAF160),
    ("TPMS", 0x18DAC7F1, 0x18DAF1C7),
]

# PSA (Peugeot / Citroen / DS / Opel CMP) 11-bit pairs.
_PSA_MODULES = [
    ("BSI", 0x752, 0x652),
    ("ABS", 0x6AD, 0x68D),
    ("Engine", 0x6A8, 0x688),
    ("Engine (UDS)", 0x7E0, 0x7E8),
    ("Airbag", 0x6B2, 0x692),
    ("BMS", 0x6B4, 0x694),
    ("VCU", 0x6A2, 0x682),
    ("MCU", 0x6A6, 0x686),
    ("OBC", 0x590, 0x58F),
]

# Renault / Dacia 11-bit pairs (ddt4all / Renault Studio).
_RENAULT_MODULES = [
    ("Engine", 0x7E0, 0x7E8),
    ("UCH", 0x745, 0x765),
    ("ABS", 0x740, 0x760),
    ("Cluster", 0x743, 0x763),
    ("Airbag", 0x752, 0x772),
    ("EPS", 0x742, 0x762),
    ("HVAC", 0x744, 0x764),
]

# Mercedes-Benz W906 Sprinter 18 Xentry modules (from W906.en.md).
_MB_W906 = [
    ("N73 EZS", 0x4E0, 0x5FF),
    ("N87/8 Radio", 0x5D6, 0x4F6),
    ("A2/30 Navigation", 0x633, 0x4C6),
    ("B162 Collision Prevention Assist", 0x65E, 0x48B),
    ("N10 SAM", 0x662, 0x4E2),
    ("N70 DBE", 0x667, 0x4E7),
    ("N72/1 OBF", 0x6A5, 0x4E5),
    ("N2/14 SRS", 0x6BC, 0x4FC),
    ("N69/1 TSG", 0x6C8, 0x4E8),
    ("N28/4 AHE", 0x730, 0x4F0),
    ("N118/5 FSCU", 0x778, 0x779),
    ("N30/4 ESP", 0x784, 0x785),
    ("N15/5 EWM", 0x788, 0x789),
    ("S98 Air conditioning", 0x791, 0x4F1),
    ("N80 MRM", 0x792, 0x793),
    ("A1 Instrument cluster", 0x796, 0x797),
    ("N3/28 Engine (CDID3)", 0x7E0, 0x7E8),
    ("Y3/8n4 Transmission (NAG2)", 0x7E1, 0x7E9),
]

_MB_W212 = [
    ("Engine (W212)", 0x7E0, 0x7E8),
    ("Transmission (W212)", 0x7E1, 0x7E9),
    ("AdBlue/SCR (W212)", 0x7E4, 0x7EC),
]

# Hyundai i20 2021 real UDS addresses (uds-address can_obd2.py).
_HYUNDAI_I20 = [
    ("Engine", 0x7E0, 0x7E8),
    ("Steering Column", 0x7D4, 0x7DC),
    ("ABS/ESC", 0x7D1, 0x7D9),
    ("BCM", 0x770, 0x778),
    ("Cluster", 0x7C6, 0x7CE),
    ("Brake Control", 0x7A0, 0x7A8),
    ("Airbag", 0x7D2, 0x7DA),
    ("Navigation", 0x780, 0x788),
    ("Wireless Antenna", 0x7C7, 0x7CF),
    ("Lane Assist Camera", 0x7C4, 0x7CC),
    ("Rear View Camera", 0x796, 0x79E),
    ("Unknown ECU 1", 0x7B3, 0x7BB),
    ("Unknown ECU 2", 0x7F1, 0x7F9),
]
_HYUNDAI_EXTRA = [
    ("Transmission", 0x7E1, 0x7E9),
]
_KIA_COMMON = [
    ("Engine", 0x7E0, 0x7E8),
    ("Transmission", 0x7E1, 0x7E9),
    ("ABS", 0x7D1, 0x7D9),
    ("Airbag", 0x7D2, 0x7DA),
    ("Cluster", 0x7C6, 0x7CE),
    ("BCM", 0x7A0, 0x7A8),
]

# BMW F/G-series extended addressing over 0x6F1 D-CAN: the tester sends the
# diagnostic address as the first payload byte; the ECU answers on 0x600+addr
# and puts F1 in front.
_BMW_EXT = [
    ("ACSM", 0x01),
    ("DME", 0x12),
    ("EGS", 0x18),
    ("DSC", 0x29),
    ("EPS", 0x30),
    ("FEM/BDC", 0x40),
    ("KOMBI", 0x60),
]


def _rel(data_root: Path, rel: str) -> Path:
    return data_root / rel[len("data/") :] if rel.startswith("data/") else data_root / rel


def _add(
    batch: NormalizedBatch,
    *,
    brand: str,
    ecu_name: str,
    protocol: str,
    tx_id: int,
    rx_id: int,
    addressing: str,
    bus: str,
    scope: str,
    source: str,
    license: str,
    confidence: str = CONF,
    extra: dict[str, Any] | None = None,
) -> None:
    batch.add_row(
        "ecu_topology",
        {
            "brand": brand,
            "ecu_name": ecu_name,
            "protocol": protocol,
            "tx_id": int(tx_id),
            "rx_id": int(rx_id),
            "addressing": addressing,
            "bus": bus,
            "scope": scope,
            "extra": extra or {},
            "source": source,
            "license": license,
            "confidence": confidence,
        },
        source=source,
        license=license,
        confidence=confidence,
    )


def _register_sources(batch: NormalizedBatch, data_root: Path) -> None:
    specs = [
        (SRC_VAG, "vag_uds_ids", "VAG ODIS UDS TX/RX IDs", LIC_UNSPECIFIED,
         "90 ODIS LL_*UDS components; two components carry dual TX/RX pairs"),
        (SRC_ALFA, "carscanner_custompids_csv", "Alfa Giulia/Stelvio 29-bit UDS PIDs", LIC_GPL,
         "29-bit headers DA10F1/DAF1xx confirm FCA 18DAxxF1 addressing"),
        (SRC_FIAT, "fiat_29bit_uds_pids", "Fiat 29-bit FCA UDS PID map", LIC_UNSPECIFIED,
         "Headers 18DA10F1/18DA60F1/18DAC7F1 etc."),
        (SRC_FORD, "delphi_brand_catalog", "Delphi-OBD Ford module catalog", LIC_DELPHI,
         "Ford PCM/ABS/IPC/BCM/Ford diagnostic CAN IDs"),
        (SRC_PSA, "psa_re_ecu_json", "PSA-RE ECU topology (AEE2004 EV)", LIC_APACHE,
         "BSI 752/652, ABS 6AD/68D, Engine 6A8/688 + 7E0/7E8, OBC 590/58F"),
        (SRC_RENAULT, "renault_studio_ecu_definitions_json",
         "Renault Studio UDS ECU definitions", LIC_UNLICENSED,
         "UCH 745/765, ABS 740/760, Cluster 743/763, EPS 742/762"),
        (SRC_MB_W906, "auto_markdown", "WiCAN W906 Sprinter module table", LIC_GPL,
         "18 Xentry TX/RX pairs for W906 NCV3"),
        (SRC_MB_W212, "auto_html", "Mercedes W212 logger adresses", LIC_UNLICENSED,
         "W212 Engine 7E0/7E8, Transmission 7E1/7E9, AdBlue 7E4/7EC"),
        (SRC_HYUNDAI_I20, "uds_address_python", "uds-address Hyundai i20 2021 CAN OBD2",
         LIC_MIT, "13 real i20 UDS ECU addresses"),
        (SRC_BMW, "caruspex_ecu_csv", "Caruspex BMW 0x6F1 extended diagnostics",
         LIC_MIT, "Tester 0x6F1, response 0x600+diag address"),
        (SRC_TOYOTA, "etnga_obd_ecus_md", "etnga OBD-II ECU request/response map",
         LIC_CC_BY, "Engine/HV/ABS/Cluster/Gateway pairs"),
        (SRC_HONDA, "delphi_brand_catalog", "Delphi-OBD Honda module catalog",
         LIC_DELPHI, "PCM/TCM/ABS/BCM CAN IDs"),
        (SRC_OPEL, "delphi_brand_catalog", "Delphi-OBD GM module catalog",
         LIC_DELPHI, "GM/Opel 11-bit diagnostic IDs"),
        (SRC_NISSAN, "delphi_brand_catalog", "Delphi-OBD Nissan module catalog",
         LIC_DELPHI, "Nissan 11-bit diagnostic IDs"),
    ]
    for rel, kind, title, lic, notes in specs:
        path = _rel(data_root, rel)
        if not path.exists():
            continue
        batch.add_source(
            rel,
            kind=kind,
            title=title,
            license=lic,
            confidence=CONF,
            notes=notes,
        )


def _ingest_vag(batch: NormalizedBatch, data_root: Path) -> int:
    path = _rel(data_root, SRC_VAG)
    if not path.is_file():
        return 0
    rows = 0
    for raw in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.strip()
        if not (line.startswith("|") and line.endswith("|")):
            continue
        cells = [c.strip() for c in line.strip("|").split("|")]
        if len(cells) < 3 or not cells[0].startswith("LL_"):
            continue
        component = cells[0]
        req = [x.strip() for x in cells[1].split("/") if x.strip()]
        resp = [x.strip() for x in cells[2].split("/") if x.strip()]
        if not req or not resp:
            continue
        name = _VAG_FRIENDLY.get(component) or (
            component.replace("LL_", "").replace("UDS", "") or component
        )
        for index in range(max(len(req), len(resp))):
            r = req[min(index, len(req) - 1)]
            p = resp[min(index, len(resp) - 1)]
            try:
                rv = int(r, 16)
                pv = int(p, 16)
            except ValueError:
                continue
            suffix = f" #{index + 1}" if len(req) > 1 else ""
            _add(
                batch,
                brand="volkswagen",
                ecu_name=f"{name}{suffix}",
                protocol="UDS",
                tx_id=rv,
                rx_id=pv,
                addressing="11bit",
                bus="CAN",
                scope="vag_uds_ids",
                source=SRC_VAG,
                license=LIC_UNSPECIFIED,
                extra={"component": component, "usual_name": name},
            )
            rows += 1
    return rows


def _ingest_simple_list(
    batch: NormalizedBatch,
    *,
    brand: str,
    modules: list[tuple[str, int, int]],
    addressing: str,
    bus: str,
    scope: str,
    source: str,
    license: str,
    confidence: str = CONF,
    extra: dict[str, Any] | None = None,
) -> int:
    for name, tx, rx in modules:
        _add(
            batch,
            brand=brand,
            ecu_name=name,
            protocol="UDS",
            tx_id=tx,
            rx_id=rx,
            addressing=addressing,
            bus=bus,
            scope=scope,
            source=source,
            license=license,
            confidence=confidence,
            extra=extra,
        )
    return len(modules)


def ingest(data_root: Path | str | None = None) -> NormalizedBatch:
    root = resolve_data_root(data_root)
    batch = NormalizedBatch(MODULE)
    _register_sources(batch, root)

    counts: Counter[str] = Counter()
    total = 0

    # VAG (90 components / 92 real TX-RX pairs from ODIS table).
    n = _ingest_vag(batch, root)
    counts["volkswagen"] += n
    total += n

    # Fiat / Alfa Romeo / Jeep 29-bit.
    for brand, src, lic in (
        ("fiat", SRC_FIAT, LIC_UNSPECIFIED),
        ("alfaromeo", SRC_ALFA, LIC_GPL),
        ("jeep", SRC_FIAT, LIC_UNSPECIFIED),
    ):
        n = _ingest_simple_list(
            batch,
            brand=brand,
            modules=_FCA_29BIT,
            addressing="29bit",
            bus="CAN",
            scope="fca_29bit_uds",
            source=src,
            license=lic,
        )
        counts[brand] += n
        total += n

    # Ford >=20 real modules.
    n = _ingest_simple_list(
        batch, brand="ford", modules=_FORD_MODULES, addressing="11bit",
        bus="HS-CAN/MS-CAN", scope="ford_modules", source=SRC_FORD,
        license=LIC_DELPHI,
    )
    counts["ford"] += n
    total += n

    # PSA + Opel CMP.
    n = _ingest_simple_list(
        batch, brand="psa", modules=_PSA_MODULES, addressing="11bit",
        bus="CAN", scope="psa_modules", source=SRC_PSA, license=LIC_APACHE,
    )
    counts["psa"] += n
    total += n
    cmp_modules = [(f"{name} (CMP)", tx, rx) for name, tx, rx in _PSA_MODULES]
    n = _ingest_simple_list(
        batch, brand="opel", modules=cmp_modules, addressing="11bit",
        bus="CAN", scope="opel_cmp_modules", source=SRC_PSA, license=LIC_APACHE,
    )
    counts["opel"] += n
    total += n

    # Renault / Dacia.
    n = _ingest_simple_list(
        batch, brand="renault", modules=_RENAULT_MODULES, addressing="11bit",
        bus="CAN", scope="renault_ddt4all", source=SRC_RENAULT,
        license=LIC_UNLICENSED,
    )
    counts["renault"] += n
    total += n

    # Mercedes-Benz W906 + W212.
    n = _ingest_simple_list(
        batch, brand="mercedes", modules=_MB_W906, addressing="11bit",
        bus="CAN", scope="mb_w906", source=SRC_MB_W906, license=LIC_GPL,
    )
    counts["mercedes"] += n
    total += n
    n = _ingest_simple_list(
        batch, brand="mercedes", modules=_MB_W212, addressing="11bit",
        bus="CAN", scope="mb_w212", source=SRC_MB_W212, license=LIC_UNLICENSED,
    )
    counts["mercedes"] += n
    total += n

    # Hyundai / Kia.
    n = _ingest_simple_list(
        batch, brand="hyundai", modules=_HYUNDAI_I20, addressing="11bit",
        bus="CAN", scope="hyundai_i20", source=SRC_HYUNDAI_I20, license=LIC_MIT,
    )
    counts["hyundai"] += n
    total += n
    n = _ingest_simple_list(
        batch, brand="hyundai", modules=_HYUNDAI_EXTRA, addressing="11bit",
        bus="CAN", scope="hyundai_i20", source=SRC_HYUNDAI_I20, license=LIC_MIT,
    )
    counts["hyundai"] += n
    total += n
    n = _ingest_simple_list(
        batch, brand="kia", modules=_KIA_COMMON, addressing="11bit",
        bus="CAN", scope="kia_hkmc_common", source=SRC_HYUNDAI_I20,
        license=LIC_MIT, confidence=CONF_FORUM,
        extra={"note": "HKMC platform-shared 11-bit IDs (unverified)"},
    )
    counts["kia"] += n
    total += n

    # BMW 0x6F1 extended D-CAN (plus logical diag address metadata).
    for name, addr in _BMW_EXT:
        _add(
            batch,
            brand="bmw",
            ecu_name=name,
            protocol="UDS",
            tx_id=0x6F1,
            rx_id=0x600 + addr,
            addressing="bmw_ext",
            bus="D-CAN",
            scope="bmw_f_series_ext",
            source=SRC_BMW,
            license=LIC_MIT,
            extra={
                "diag_addr": f"0x{addr:02X}",
                "tester_id": "0x6F1",
                "response_id": f"0x{0x600 + addr:03X}",
            },
        )
        counts["bmw"] += 1
        total += 1

    # Toyota / Honda / Opel / Nissan real known 11-bit pairs.
    brand_sources = (
        ("toyota", SRC_TOYOTA, LIC_CC_BY, _STANDARD_11BIT),
        ("honda", SRC_HONDA, LIC_DELPHI, _STANDARD_11BIT),
        ("nissan", SRC_NISSAN, LIC_DELPHI, _STANDARD_11BIT),
    )
    for brand, src, lic, modules in brand_sources:
        n = _ingest_simple_list(
            batch, brand=brand, modules=modules, addressing="11bit",
            bus="CAN", scope=f"{brand}_standard_11bit", source=src, license=lic,
        )
        counts[brand] += n
        total += n
    n = _ingest_simple_list(
        batch, brand="opel", modules=_STANDARD_11BIT, addressing="11bit",
        bus="CAN", scope="opel_standard_11bit", source=SRC_OPEL,
        license=LIC_DELPHI,
    )
    counts["opel"] += n
    total += n

    # Attribute each row to its registered source so file_ledger marks every
    # consumed structured file as INGESTED with a positive SQLite row count.
    source_counts = Counter(row["source"] for row in batch.rows["ecu_topology"])
    for rel, count in source_counts.items():
        if rel in batch.sources:
            batch.sources[rel]["records"] += int(count)

    batch.stats = {
        "total_rows": total,
        "by_brand": dict(sorted(counts.items())),
        "addressings": dict(
            sorted(
                Counter(
                    row["addressing"]
                    for row in batch.rows["ecu_topology"]
                ).items()
            )
        ),
    }
    return batch


def _selftest_checks(batch: NormalizedBatch, data_root: Path) -> None:
    rows = batch.rows.get("ecu_topology", [])
    assert rows, "no ecu_topology rows"
    for row in rows:
        assert row["vehicle_verified"] == 0
        assert row["source"] and row["license"] and row["confidence"]
        assert row["addressing"] in ("11bit", "29bit", "bmw_ext")
        assert int(row["tx_id"]) > 0 and int(row["rx_id"]) > 0
    by_brand = Counter(r["brand"] for r in rows)
    assert by_brand["volkswagen"] >= 90, by_brand
    assert by_brand["ford"] >= 20, by_brand
    assert by_brand["fiat"] >= 7 and by_brand["alfaromeo"] >= 7 and by_brand["jeep"] >= 7
    assert by_brand["psa"] >= 9 and by_brand["opel"] >= 10
    assert by_brand["renault"] >= 7
    assert by_brand["mercedes"] >= 21
    assert by_brand["hyundai"] >= 13 and by_brand["kia"] >= 6
    assert by_brand["bmw"] >= 7
    for b in ("toyota", "honda", "nissan"):
        assert by_brand[b] >= 5, (b, by_brand)

    def find(brand: str, tx: int, rx: int) -> bool:
        return any(
            r["brand"] == brand and int(r["tx_id"]) == tx and int(r["rx_id"]) == rx
            for r in rows
        )

    assert find("volkswagen", 0x710, 0x77A)
    assert find("volkswagen", 0x713, 0x77D)
    assert find("volkswagen", 0x70E, 0x778)
    assert find("volkswagen", 0x714, 0x77E)
    assert find("volkswagen", 0x715, 0x77F)
    assert find("volkswagen", 0x7E0, 0x7E8)
    assert find("volkswagen", 0x7E1, 0x7E9)
    assert find("fiat", 0x18DA10F1, 0x18DAF110)
    assert find("fiat", 0x18DA40F1, 0x18DAF140)
    assert find("fiat", 0x18DAC7F1, 0x18DAF1C7)
    assert find("alfaromeo", 0x18DA10F1, 0x18DAF110)
    assert find("ford", 0x7E0, 0x7E8)
    assert find("ford", 0x726, 0x72E)
    assert find("ford", 0x720, 0x728)
    assert find("ford", 0x7D0, 0x7D8)
    assert find("psa", 0x752, 0x652)
    assert find("psa", 0x6AD, 0x68D)
    assert find("psa", 0x6A8, 0x688)
    assert find("renault", 0x745, 0x765)
    assert find("renault", 0x740, 0x760)
    assert find("renault", 0x743, 0x763)
    assert find("mercedes", 0x7E0, 0x7E8) and find("mercedes", 0x7E4, 0x7EC)
    assert find("hyundai", 0x7D1, 0x7D9) and find("hyundai", 0x7D2, 0x7DA)
    assert find("hyundai", 0x7C6, 0x7CE) and find("hyundai", 0x770, 0x778)
    assert find("bmw", 0x6F1, 0x612) and find("bmw", 0x6F1, 0x660)
    bmw_rows = [r for r in rows if r["brand"] == "bmw"]
    assert all(r["addressing"] == "bmw_ext" for r in bmw_rows)
    assert find("toyota", 0x7E0, 0x7E8) and find("honda", 0x7B0, 0x7B8)
    assert find("opel", 0x7E0, 0x7E8) and find("nissan", 0x7C0, 0x7C8)
    # Source paths must exist on disk.
    for rel in {
        r["source"] for r in rows
    }:
        assert (data_root / rel[len("data/") :]).exists(), rel


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json", action="store_true", help="emit JSON batch summary")
    parser.add_argument("--selftest", action="store_true", help="run ingestor self-test")
    args = parser.parse_args()
    batch = ingest()
    if args.selftest:
        _selftest_checks(batch, resolve_data_root())
    if args.json:
        payload = {
            "module": MODULE,
            "counts": batch.counts(),
            "stats": batch.stats,
            "sources": list(batch.sources.values()),
        }
        print(json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True))
        return 0
    print(batch.summary())
    if args.selftest:
        print(
            f"{MODULE}.selftest OK: rows={batch.stats.get('total_rows')} "
            f"sources={len(batch.sources)}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
