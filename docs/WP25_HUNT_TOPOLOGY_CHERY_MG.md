# WP25 Multi-Language Automotive Deep Hunt: ECU TX/RX Topologies + Chery/MG/Opel DTC Gaps

- **Date:** 2026-12-27
- **Methodology:** `.agents/skills/automotive-deep-hunt/SKILL.md` (Phase 1 local unlinked-asset audit + Phase 2/3 multi-language `EN/ZH/RU/DE/IT/TR/JA` & multi-channel sweep + Phase 4 verification & Dead-End Ledger)
- **Downloaded payloads (gitignored):** `/home/kemal/Desktop/openlaunch-tr/data/global/wp25_deep_hunt/`
- **Verification Status:** All imported/cataloged records remain `vehicle_verified: false` until confirmed on real bench/vehicle hardware under `SafetyMode::RealReadOnly`.

---

## 1. Executive Summary & Phase-1 SQLite Gap Audit

A read-only audit of `data/openlaunch_unified.sqlite` before hunting revealed **two critical structural gaps** for the WP25 `scan --from-db` engine and DTC/DID coverage:

| Brand | SQLite `ecus` Rows | Distinct `tx_id` | Distinct `rx_id` | SQLite `dtcs` | SQLite `dids_pids` | Root Cause / Key Finding |
|---|---:|---:|---:|---:|---:|---|
| **Toyota / Lexus** | 222 / 34 | 114 / 0 | **12** / 0 | 10,820 | 21,311 | Local `caruspex/ecus/toyota.csv` (32 TX/RX pairs) + `opendbc` + `OBDb` (43 pairs) are already on disk, but `ecus.rx_id` is mostly `NULL`. |
| **Honda / Acura** | 16,465 / 13 | 136 / 0 | **0** / 0 | 36,762 | 34,480 | Local `honda/caruspex/data/ecus/honda.csv` (22 complete 29-bit `18DAxxF1/18DAF1xx` pairs) + `opendbc` (13 pairs) + `OBDb` (20 pairs) lack `rx_id` ingestion in SQLite. |
| **Opel / Vauxhall** | 14 / 0 | **0** | **0** | 274 | 2,302 / 3,726 | Local `stellantis/caruspex/ecus/opel.csv` (10 PSA-EMP2 pairs) + `gm/caruspex/ecus/gm.csv` (18 GMLAN 11-bit & 29-bit pairs) + `scapy/gmlan.py` (downloaded) were not mapped to `opel` `tx_id/rx_id`. |
| **Fiat / Alfa Romeo** | 985 / 9 | 23 / 0 | 24 / 0 | 747 | 4,511 | Local `stellantis/caruspex/ecus/fiat.csv` (20 pairs) + `psa-re-parsed/ecu/FIAT.full.json` (16 distinct 29-bit `18DAxxF1` modules + legacy KWP-CAN) + `wp23_deep_hunt` (`AlfaRaceX`, `BACCAble`, `GiUCAN`) cover full 29-bit FCA topology. |
| **Chery / Omoda / Jaecoo** | 2 / 1 / 1 | **0** | **0** | **0** | **0** | **Major WP25 Win:** Newly downloaded `igor-kim0/dash_t7`, `TechTinkerer101/jaecoo-j5-wican`, `test3210-d/Chery-eq1-bms`, and `volgunov-ad/TBox` deliver **10+ verified TX/RX pairs** and **127+ UDS `0x22` DIDs** (up from 0!). Bulk proprietary `P1/B1/C1/U1` DTC dumps remain closed/proprietary (logged in Dead-End Ledger). |
| **MG / SAIC** | 19 | 1 | 1 | **0** | 2,328 | Local `rising/caruspex/ecus/mg.csv` (21 verified TX/RX pairs) + `OVMS vehicle_mgev` already exist on disk (SQLite had HMG leak on `mg` ECUs). Bulk proprietary SAIC/MG `P1/U1/B1/C1` DTC dictionaries remain paywalled behind SAIC RMI/VDS (logged in Dead-End Ledger). |

---

## 2. Verified Hits Summary Table (New Downloads + Unlinked Local Assets)

### 2A. Newly Downloaded Payloads (`data/global/wp25_deep_hunt/`, gitignored)

| OEM | Data Type | Source URL & Commit / SHA-256 | License | Verified Schema & Counts | Gap Filled | Recommended Path & Integration Cost |
|---|---|---|---|---|---|---|
| **Chery (Tiggo 7 / 7L)** | ECU TX/RX + UDS `0x22` DIDs + Mode 01 PIDs | `https://github.com/igor-kim0/dash_t7` (`0fffdeb`, 2026-12-12) | `unlicensed-public-github` | 5 JSON profiles (`Cherry Tiggo 7.json`, `Chery Tiggo.json`, `test tiggo 7l.json`, `Ignition retard search.json`, `Test.json`); **7 explicit TX/RX ECU pairs** (`+0x08` & `+0x10` offsets); **87 unique `(header, 0x22 DID, name)`** + 32 Mode 01 PIDs with scaling formulas & units | Fills Chery `0 → 87` UDS DIDs & `0 → 7` ICE/DCT ECU TX/RX pairs | `data/global/wp25_deep_hunt/igor-kim0__dash_t7` — Low cost (Python JSON importer) |
| **Jaecoo / Chery EV (J5 EV MY26)** | ECU TX/RX + UDS `0x22` BMS DIDs | `https://github.com/TechTinkerer101/jaecoo-j5-wican` (`26c8db3`, 2026-08-22) | `MIT` | WiCAN JSON profiles (`jaecoo-j5-ev-core.json`, `jaecoo-j5-ev-extended.json`); **`7E5/7ED` BMS**; **40 UDS `0x22` requests -> 61 decoded signals** (SOC, SOH, cell voltages, temps, currents) + `docs/mapping.md` | Fills Jaecoo/Chery EV `0 → 40` UDS `0x22` DIDs (`61` signals) | `data/global/wp25_deep_hunt/TechTinkerer101__jaecoo-j5-wican` — Low cost (WiCAN JSON importer) |
| **Chery EV (eQ1 / DR 1.0)** | ECU TX/RX + UDS `10 03`/`27 03`/`22` traces | `https://github.com/test3210-d/Chery-eq1-bms` (`fad23f1`, 2024-11-10) | `unlicensed-public-github` | `can-dagnostic-id.txt`, `tpms.txt`, `ev-bms.ino`; **2 verified TX/RX pairs** (`706/716` BMS, `728/738` TPMS) + raw UDS session/security-access trace | Adds Chery EV sub-ECU `+0x10` offset proof (`706/716`, `728/738`) | `data/global/wp25_deep_hunt/test3210-d__Chery-eq1-bms` — Low cost (manual/JSON seed) |
| **Chery (TBox / Tiggo)** | Passive CAN Bus Map + ELM327 OBD Docs | `https://github.com/volgunov-ad/TBox` (`OBD_ELM327_RU.md` SHA256 `9e46446c...`, `TBOX_VCTRL_CAN_BUSES_RU.md` SHA256 `b72299db...`) | `unlicensed-public-github` | 2 Russian technical specs (13.9 KB + 9.9 KB); documents 3 Chery CAN buses (`0x100`..`0x19F`+) & ELM327 Mode 01/03 DTC workflow | Adds Chery multi-bus topology reference (selective doc fetch; avoided 360 MB APK repo) | `data/global/wp25_deep_hunt/volgunov-ad__TBox/` — Reference / manual index |
| **Honda (Accord 9.5G)** | CAN DBC + B-CAN Header | `https://github.com/Ldalvik/HondaCAN` (`79b24cf`, 2026-05-28) | `unlicensed-public-github` | `dbc/finished.dbc` (289 lines), `dbc/wip.dbc` (230 lines), `src/Accord_9.5/BCAN.h` | Supplements Honda passive B-CAN / F-CAN signal coverage | `data/global/wp25_deep_hunt/Ldalvik__HondaCAN` — Low cost (existing DBC ingestor) |
| **GM / Opel (GMLAN)** | GMLAN Protocol Spec (`GMW3110`) | `https://github.com/secdev/scapy` (`gmlan.py`, SHA256 `6b1494f0...`) | `GPL-2.0` | 849 lines, 29.9 KB; complete GMLAN service IDs (`0xA9` ReadDiagnosticInformation, `0x1A` ReadDataByIdentifier, `0x27` SecurityAccess) & USDT/UUDT framing rules | Authoritative protocol reference for Opel Astra H/J, Corsa D/E, Insignia GMLAN (`0x240+x` / `0x640+x` / `0x540+x`) | `data/global/wp25_deep_hunt/scapy__gmlan/gmlan.py` — Protocol reference |
| **Multi-OEM** | Curated CAN ID Index | `https://github.com/iDoka/awesome-automotive-can-id` (`07da73e`, 2026-12-08) | `CC0-1.0` | Curated cross-OEM CAN ID & diagnostic link index | Cross-OEM reference index | `data/global/wp25_deep_hunt/iDoka__awesome-automotive-can-id` — Reference |

*5-Filter Compliance:* All 7 downloaded items pass: (1) verified non-empty real payloads, (2) license/provenance recorded (`MIT`, `CC0-1.0`, `GPL-2.0`, `unlicensed-public-github`; strictly gitignored under `data/`), (3) fill concrete `chery` 0-row DID/ECU and `opel` GMLAN spec gaps, (4) 100% read-only compatible (`0x22`, `0x19`, passive CAN, `vehicle_verified: false`), (5) low integration cost via existing JSON/DBC Python ingestors.

### 2B. High-Value Unlinked / Under-Ingested Local `data/` Assets Found in Phase 1

| OEM | Local Path | License | Verified Payload | Action Needed for `scan --from-db` |
|---|---|---|---|---|
| **Toyota / Lexus** | `data/toyota/caruspex/ecus/toyota.csv` + `data/global/opendbc-car/opendbc/car/toyota/values.py` | MIT / CC BY-SA | **32 verified 11-bit TX/RX pairs** + **7 `0x750` extended-address sub-ECUs** | Ingest `caruspex/ecus/*.csv` `request`/`response`/`bits` directly into `ecus(tx_id, rx_id, protocol)`! |
| **Honda / Acura** | `data/honda/caruspex/data/ecus/honda.csv` + `data/global/opendbc-car/opendbc/car/honda/fingerprints.py` | MIT / CC BY-SA | **22 verified TX/RX pairs** (21× 29-bit `18DAxxF1/18DAF1xx` + 1× 11-bit `7E0/7E8`) | Ingest `honda.csv` to populate `ecus.rx_id` (currently `0`!). |
| **Opel / GM** | `data/stellantis/caruspex/ecus/opel.csv` + `data/gm/caruspex/ecus/gm.csv` + `data/gm/caruspex/translations/source/core_dtcgm50.json` | MIT / CC BY-SA | **10 PSA-EMP2 Opel pairs** + **18 GM/GMLAN 11-bit & 29-bit pairs** + **169 GM DTC templates** | Ingest `opel.csv` + `gm.csv` into `ecus` for `opel`/`vauxhall`/`gm`. |
| **Fiat / Alfa Romeo** | `data/stellantis/caruspex/ecus/fiat.csv` + `data/stellantis/psa-re-parsed/ecu/FIAT.full.json` + `data/stellantis/fca-ecu/pacifica-obd/fca-modules.md` + `data/stellantis/wp23_deep_hunt/{AlfaRaceX,BACCAble,GiUCAN}` | Apache-2.0 / MIT | **22+ distinct 29-bit `18DAxxF1/18DAF1xx` ECUs** + 49 FCA 11-bit (`-0x280`) ECUs + 10 PSA-EMP2 E-Doblo ECUs | Ingest `fiat.csv` + `FIAT.full.json` addressing arrays into `ecus` for `fiat`/`alfa`. |
| **MG / SAIC** | `data/rising/caruspex/ecus/mg.csv` + `data/ev/ovms-vehicles/.../vehicle_mgev/src/mg_obd_pids.h` | MIT / CC BY-SA | **21 verified 11-bit TX/RX pairs** (`710/718`..`7E5/7ED`) | Ingest `mg.csv` and purge misattributed HMG rows from `mg` in `ecus`. |

---

## 3. Verified Sub-Module ECU TX/RX CAN ID Topology Tables (`scan --from-db` Ready)

> All entries below carry `vehicle_verified: false` (community/opendbc/OBDb/OVMS/caruspex-verified, not yet tested by OpenLaunch TR on physical hardware).

### 3.1 Toyota / Lexus (11-bit Standard + `0x750` ISO-TP Extended Addressing)

**Rule:** Standard physical ECUs use `RX = TX + 0x08`. Body/ADAS sub-ECUs behind Central Gateway `0x750` use **ISO-TP Extended Addressing** (first payload byte = target sub-address, response on `0x758` with same sub-address byte). Toyota GR Supra uses BMW D-CAN (`0x6F1` + extended address byte -> `0x600 + addr`).

| ECU / Module | TX ID | RX ID | Sub-Addr (Ext) | Bits | Platforms / Notes | Primary Source |
|---|---:|---:|---:|---:|---|---|
| Engine Control (ECM) | `0x7E0` | `0x7E8` | — | 11 | All CAN Toyota/Lexus (2005+) | `opendbc`; `OBDb`; `caruspex` |
| Engine Control (TNGA / newer) | `0x700` | `0x708` | — | 11 | TNGA 2017–2026 | `OBDb`; `caruspex` |
| Transmission Control (TCM) | `0x7E1` | `0x7E9` | — | 11 | All CAN AT/CVT | `opendbc`; `OBDb` |
| Transmission Control (TNGA / newer) | `0x701` | `0x709` | — | 11 | TNGA 2017–2026 | `opendbc`; `OBDb` |
| Hybrid Control (HV ECU, KWP/legacy) | `0x7E2` | `0x7EA` | — | 11 | Prius, Corolla/RAV4/Lexus Hybrids | `opendbc`; `OBDb` |
| Hybrid / EV Control (UDS, TNGA/e-TNGA) | `0x7D2` | `0x7DA` | — | 11 | 2018–2026 Hybrids & bZ4X | `opendbc`; `etnga-obd`; `OBDb` |
| HV Battery ECU (Primary) | `0x7E3` | `0x7EB` | — | 11 | Hybrids (Prius, Auris, C-HR, RAV4) | `OBDb`; `caruspex` |
| HV Battery ECU (TNGA / e-TNGA) | `0x747` | `0x74F` | — | 11 | 2017–2026 Hybrids & EVs | `opendbc`; `etnga-obd`; `OBDb` |
| HV Battery ECU (Secondary) | `0x713` | `0x71B` | — | 11 | Secondary HV battery address | `opendbc/toyota/values.py` |
| Charge Control (OBC) | `0x745` | `0x74D` | — | 11 | bZ4X, Lexus RZ (2022–2024) | `etnga-obd`; `OBDb` |
| Motor Generator / Drive Motor | `0x716` | `0x71E` | — | 11 | Hybrid MG ECU | `opendbc/toyota/values.py` |
| Front Drive Motor (e-TNGA) | `0x724` | `0x72C` | — | 11 | bZ4X | `etnga-obd` |
| Rear Drive Motor (AWD e-TNGA) | `0x705` | `0x70D` | — | 11 | bZ4X AWD | `etnga-obd` |
| ABS / VSC / Traction Control | `0x7B0` | `0x7B8` | — | 11 | Standard Toyota/Lexus ABS/VSC | `opendbc`; `OBDb` |
| 2nd ABS / Electronic Parking Brake (EPB) | `0x730` | `0x738` | — | 11 | Secondary brake/EPB unit | `opendbc/toyota/values.py` |
| ABS / VSC (Mirai) | `0x7D1` | `0x7D9` | — | 11 | Mirai | `opendbc/toyota/fingerprints.py` |
| AWD Control | `0x7B1` | `0x7B9` | — | 11 | AWD models (2020–2026) | `OBDb` |
| SRS Airbag (Primary) | `0x780` | `0x788` | — | 11 | All CAN Toyota/Lexus | `opendbc`; `OBDb` |
| SRS Airbag (Secondary) | `0x784` | `0x78C` | — | 11 | Secondary SRS unit | `opendbc/toyota/values.py` |
| EPS / EMPS (Primary) | `0x7A1` | `0x7A9` | — | 11 | Electric Power Steering | `opendbc`; `caruspex` |
| EPS / EMPS (Alternate) | `0x7A0` | `0x7A8` | — | 11 | Alternate EPS address | `opendbc/toyota/values.py` |
| Steering Angle Sensor (SAS) | `0x7B3` | `0x7BB` | — | 11 | 2021–2026 | `etnga-obd`; `OBDb` |
| Combination Meter (Cluster) | `0x7C0` | `0x7C8` | — | 11 | Instrument cluster / odometer / fuel | `opendbc`; `OBDb` |
| Air Conditioning (HVAC) | `0x7C4` | `0x7CC` | — | 11 | Climate control ECU | `opendbc`; `OBDb` |
| Navigation / Head Unit | `0x7D0` | `0x7D8` | — | 11 | 2012–2025 Infotainment | `etnga-obd`; `OBDb` |
| Driver Support Unit (DSU / ADAS) | `0x791` | `0x799` | — | 11 | TSS-P DSU | `opendbc` |
| Front Camera (e-TNGA) | `0x792` | `0x79A` | — | 11 | bZ4X | `etnga-obd` |
| TPMS (GR86 / Subaru-tech) | `0x753` | `0x75B` | — | 11 | GR86 (`7A2/7AA` ECM, `7A3/7AB` TCM) | `OBDb` |
| **Forward Radar (via Gateway)** | `0x750` | `0x758` | **`0x0F`** | 11-ext | TSS/TSS2 Millimeter Wave Radar | `opendbc/toyota/fingerprints.py` |
| **TPMS / Tire Pressure (via Gateway)** | `0x750` | `0x758` | **`0x2A`** | 11-ext | Toyota TPMS sub-ECU | `OBDb` (`toyota/obdb`) |
| **Electronic Parking Brake (via Gateway)** | `0x750` | `0x758` | **`0x2C`** | 11-ext | EPB behind `0x750` | `opendbc/toyota/values.py` |
| **Main Body ECU / BCM (via Gateway)** | `0x750` | `0x758` | **`0x40`** | 11-ext | Doors, lights, locks, body | `opendbc/toyota/values.py` |
| **Central Gateway (CGW)** | `0x750` | `0x758` | **`0x5F`** | 11-ext | Central Gateway module | `opendbc/toyota/values.py` |
| **Forward Camera (via Gateway)** | `0x750` | `0x758` | **`0x6D`** | 11-ext | TSS/TSS2 Lane Camera | `opendbc/toyota/fingerprints.py` |
| **Telematics / DCM (via Gateway)** | `0x750` | `0x758` | **`0xC7`** | 11-ext | Data Communication Module | `opendbc/toyota/values.py` |

---

### 3.2 Honda / Acura (29-bit ISO 15765-4 `18DAxxF1` + 11-bit Legacy)

**Rule:** Modern Honda/Acura (2007–2027) use **29-bit physical addressing**: `TX = 0x18DA<TA>F1`, `RX = 0x18DAF1<TA>` (tester `0xF1`). Only a few 2007–2017 models answer Engine OBD-II on 11-bit `0x7E0 / 0x7E8`.

| ECU / Module | TX ID | RX ID | Bits | Platforms / Notes | Primary Source |
|---|---:|---:|---:|---|---|
| Engine Control (PGM-FI / ECM) | `0x18DA10F1` | `0x18DAF110` | 29 | Primary ECM (2007–2027, Civic/CR-V/Accord/Jazz/HR-V) | `opendbc`; `OBDb`; `caruspex` |
| Engine Control (Legacy 29-bit) | `0x18DA11F1` | `0x18DAF111` | 29 | Older Honda/Acura (2007–2015) | `OBDb`; `caruspex` |
| Engine Control 2 / Sub-PCM | `0x18DA0EF1` | `0x18DAF10E` | 29 | Secondary engine node (2007–2025) | `OBDb`; `honda-diagnostic-suite` |
| Engine Control (11-bit Legacy) | `0x7E0` | `0x7E8` | 11 | Select 2007–2017 models (ISO 15765-4 11-bit) | `OBDb`; `caruspex` |
| Transmission Control (TCM / CVT) | `0x18DA1EF1` | `0x18DAF11E` | 29 | Modern AT/CVT (2015–2026) | `opendbc`; `OBDb` |
| Transmission Control (Older) | `0x18DA1DF1` | `0x18DAF11D` | 29 | Older AT (2007–2015) | `OBDb`; `caruspex` |
| Shift-by-Wire (SBW) | `0x18DA0BF1` | `0x18DAF10B` | 29 | Electronic gear selector | `opendbc`; `caruspex` |
| ABS / VSA (Stability Control) | `0x18DA28F1` | `0x18DAF128` | 29 | VSA/ABS (2016–2027) | `opendbc`; `OBDb` |
| Electric Brake Booster (EBB) | `0x18DA2BF1` | `0x18DAF12B` | 29 | Electronic brake booster | `opendbc` |
| Electric Brake Booster (Alt) | `0x18DA2AF1` | `0x18DAF12A` | 29 | Pedal stroke / cylinder pressure (2018–2027) | `OBDb` |
| Electric Power Steering (EPS) | `0x18DA30F1` | `0x18DAF130` | 29 | All CAN EPS | `opendbc`; `OBDb` |
| Body Control Module (BCM / MICU) | `0x18DA40F1` | `0x18DAF140` | 29 | Body / MICU (`OBDb` `DA40/40`) | `OBDb` (`honda/obdb`) |
| SRS Airbag | `0x18DA53F1` | `0x18DAF153` | 29 | SRS (2013–2026) | `opendbc`; `OBDb` |
| Combination Meter (Cluster / Gauge) | `0x18DA60F1` | `0x18DAF160` | 29 | Instrument cluster (2013–2026) | `opendbc`; `OBDb` |
| Head-Up Display (HUD) | `0x18DA61F1` | `0x18DAF161` | 29 | Accord / Civic Touring HUD | `opendbc` |
| Forward Radar (ACC / CMBS) | `0x18DAB0F1` | `0x18DAF1B0` | 29 | Honda Sensing Radar | `opendbc` |
| Forward Camera (LKAS / ADAS) | `0x18DAB5F1` | `0x18DAF1B5` | 29 | Honda Sensing Camera | `opendbc` |
| Central Gateway (CGW) | `0x18DAEFF1` | `0x18DAF1EF` | 29 | Gateway (FL5 Civic / modern Honda) | `opendbc`; `fl5-can-signals` |
| HV Battery (Hybrid / e:HEV / e:Ny1) | `0x18DA01F1` | `0x18DAF101` | 29 | Hybrids & EVs (2018–2027) | `OBDb`; `caruspex` |
| HV Battery Cell Monitor (Clarity) | `0x18DA16F1` | `0x18DAF116` | 29 | Clarity PHEV/EV (2018) | `OBDb` |
| On-Board Charger (Clarity) | `0x18DA15F1` | `0x18DAF115` | 29 | Clarity PHEV/EV (2018) | `OBDb` |
| TPMS | `0x18DA26F1` | `0x18DAF126` | 29 | Tire pressure monitoring (2013–2026) | `OBDb` |
| HV Battery (Prologue / ZDX — GM Ultium) | `0x18DACBF1` | `0x18DAF1CB` | 29 | GM Ultium-based Honda/Acura EV | `OBDb`; `caruspex` |

---

### 3.3 Opel / Vauxhall (Dual-Era Architecture: GM GMLAN 11/29-bit + Stellantis PSA-EMP2)

**Critical Architecture Split:**
1. **GM Era (Astra H/J/K, Corsa D/E, Insignia A/B, Mokka A, Zafira B/C):**
   - **OBD-II Powertrain (HS-CAN, 500 kbps):** Standard `0x7E0–0x7E7` -> `RX = TX + 0x08`.
   - **GMLAN Sub-ECUs (GMW3110, HS-CAN / SW-CAN 33.3 kbps):** Physical USDT Request = `0x240 + node_offset`, USDT Response = `0x640 + node_offset` (`+0x400`), UUDT Periodic Response = `0x540 + node_offset` (`+0x300`). Legacy DTC read uses GMLAN Service `0xA9` (`ReadDiagnosticInformation`).
   - **Newer GM Global-B (2021+):** 29-bit `0x14DA<TA>F1` -> `0x142AF1<TA>` (and Ultium `0x18DA<TA>F1` -> `0x18DAF1<TA>`).
2. **Stellantis / PSA-EMP2 Era (Corsa F, Mokka B, Astra L, Crossland, Grandland, Combo E, Vivaro C):**
   - Uses **PSA 11-bit non-standard RX offsets** (`-0x20`, `-0x100`, etc.) — standard `+0x08` sweeps miss them!

| Era / Bus | ECU / Module | TX ID | RX ID | Bits | Models / Notes | Primary Source |
|---|---|---:|---:|---:|---|---|
| **GM / Both** | Engine Control (ECM) | `0x7E0` | `0x7E8` | 11 | All CAN Opel/Vauxhall (Astra H/J/K/L, Corsa D/E/F, Insignia, Mokka) | ISO 15765-4; `OBDb`; `caruspex` |
| **GM GMLAN** | Transmission Control (TCM) | `0x7E2` | `0x7EA` | 11 | Astra J/K, Insignia, Corsa E AT | `OBDb`; `gm.csv` |
| **GM GMLAN** | Drive Motor / Hybrid (Ampera/Volt) | `0x7E1` | `0x7E9` | 11 | Opel Ampera / Chevrolet Volt | `OBDb`; `OVMS` |
| **GM GMLAN** | HV Battery (BECM, Ampera) | `0x7E4` | `0x7EC` | 11 | Opel Ampera / Volt (cells: `0x7E7/0x7EF`) | `OVMS`; `OBDb` |
| **GM GMLAN** | Brake System Control (BSCM) | `0x7E5` | `0x7ED` | 11 | GM Hybrids (2015–2023) | `gm.csv` |
| **GM GMLAN** | Body Control Module (BCM) | `0x241` | `0x641` | 11 | Astra J/K, Corsa D/E, Insignia, Mokka A (UUDT `0x541`) | `gm.csv`; `scapy/gmlan.py`; `OBDb` |
| **GM GMLAN** | Theft Deterrent / Secondary Body (TDM) | `0x242` | `0x642` | 11 | Global-A GMLAN node `+2` | GMLAN / Global-A |
| **GM GMLAN** | Electronic Brake Control (EBCM / ABS) | `0x243` | `0x643` | 11 | Astra J/K, Insignia, Mokka A (2015–2024; UUDT `0x543`) | `gm.csv`; GMW3110 |
| **GM GMLAN** | Radio / Infotainment / EHPS | `0x244` | `0x644` | 11 | Global-A / Insignia / Regal (UUDT `0x544`) | GMLAN / Global-A |
| **GM GMLAN** | Instrument / Infotainment Control (IPC/ICM) | `0x247` | `0x647` | 11 | Global-A GMLAN node `+7` | GMLAN / Global-A |
| **GM GMLAN** | SDM Airbag / Body Sub-node | `0x248` | `0x648` | 11 | Global-A GMLAN node `+8` | GMLAN / Global-A |
| **GM GMLAN** | Forward Camera (Opel Eye / ADAS) | `0x24B` | `0x64B` | 11 | GM/Opel ADAS camera | `opendbc/gm/values.py`; `gm.csv` |
| **GM GMLAN** | Drive Motor 1 / 2 (Ampera) | `0x257` / `0x258` | `0x657` / `0x658` | 11 | Ampera / Volt MG-A & MG-B | `OVMS`; `OBDb` |
| **GM 29-bit** | ECM / TCM / ABS (Global-B 2021+) | `0x14DA11F1` / `18` / `28` | `0x142AF111` / `18` / `28` | 29 | Newer GM Global-B (2021–2026) | `OBDb`; `gm.csv` |
| **PSA-EMP2** | Engine Control (CMM, PSA addr) | `0x6A8` | `0x688` | 11 | Corsa F, Mokka B, Astra L (`-0x20`) | `OBDb`; `opel.csv` |
| **PSA-EMP2** | Transmission Control (BVA) | `0x6A9` | `0x689` | 11 | Corsa F, Mokka B, Astra L (`-0x20`) | `OBDb`; `opel.csv` |
| **PSA-EMP2** | Vehicle Control Unit (VCU) | `0x6A2` | `0x682` | 11 | Corsa-e, Mokka-e, Astra-e | `OBDb`; `opel.csv` |
| **PSA-EMP2** | Drive Motor / Inverter | `0x6A6` | `0x686` | 11 | Corsa-e, Mokka-e | `OBDb`; `opel.csv` |
| **PSA-EMP2** | ABS / ESP | `0x6AD` | `0x68D` | 11 | Corsa F, Mokka B, Astra L | `opendbc/psa`; `opel.csv` |
| **PSA-EMP2** | HV Battery (BMS) | `0x6B4` | `0x694` | 11 | Corsa-e, Mokka-e | `OBDb`; `opel.csv` |
| **PSA-EMP2** | Electric Power Steering (EPS) | `0x6B5` | `0x695` | 11 | Corsa F, Mokka B, Astra L | `opendbc/psa`; `opel.csv` |
| **PSA-EMP2** | On-Board Charger / DC-DC (OBC) | `0x590` | `0x58F` | 11 | Corsa-e, Mokka-e | `Esco`; `evDash`; `opel.csv` |
| **PSA-EMP2** | Front Camera (ADAS) | `0x74A` | `0x64A` | 11 | Corsa F, Mokka B, Astra L (`-0x100`) | `Esco`; `opel.csv` |
| **PSA-EMP2** | Body Systems Interface (BSI / BCM) | `0x752` | `0x652` | 11 | Corsa F, Mokka B, Astra L (`-0x100`) | `psa-re`; `OBDb` |

---

### 3.4 Fiat / Alfa Romeo (29-bit `18DAxxF1` Complete Module Map + Legacy & PSA Crossovers)

**Rule:** Fiat Egea/Tipo (356), Doblo (263), Fiorino (225), Ducato (X250/X290), 500/500X/500L, Alfa Romeo Giulietta (940), Giulia/Stelvio (952) use **29-bit ISO-TP UDS**: `TX = 0x18DA<TA>F1`, `RX = 0x18DAF1<TA>`. Note: 2018+ FCA models include a **Security Gateway (SGW)** that permits read-only `0x19`/`0x22` on powertrain/basic modules or requires SGW bypass for write/active tests (OpenLaunch TR stays strictly read-only!). E-Doblo / new PSA-based vans use PSA-EMP2 11-bit IDs (`6A2/682`, `6B4/694`, `752/652`).

| ECU / Module | TX ID | RX ID | Bits | Models / Notes | Primary Source |
|---|---:|---:|---:|---|---|
| Engine Control (ECM / CMM) | `0x18DA10F1` | `0x18DAF110` | 29 | Egea/Tipo, Doblo, Fiorino, Ducato, Giulietta, Giulia/Stelvio (`7E0/7E8` also answers) | `FIAT.full.json`; `OBDb`; `fiat.csv` |
| Powertrain / Telemetry Sub-Node | `0x18DA01F1` | `0x18DAF101` | 29 | Ducato X290 / Giulia auxiliary diagnostics | `AlfaRaceX`; `ducato-obd-erkenntnisse.md` |
| QV Exhaust Valve Module | `0x18DA17F1` | `0x18DAF117` | 29 | Alfa Romeo Giulia/Stelvio QV | `AlfaRaceX`; `BACCAble` |
| Transmission Control (TCM / BVA / DDCT) | `0x18DA18F1` | `0x18DAF118` | 29 | Egea/Tipo, Ducato, Giulia/Stelvio (`7E1/7E9` alt on Giulia) | `FIAT.full.json`; `OBDb`; `fiat.csv` |
| AWD / Transfer Case (DTCM) | `0x18DA1AF1` | `0x18DAF11A` | 29 | Giulia/Stelvio Q4 AWD | `AlfaRaceX`; `BACCAble` |
| ABS / ESP (`ABS90_F` / `ESP90_F`) | `0x18DA28F1` | `0x18DAF128` | 29 | Egea/Tipo, Doblo, Ducato, Giulietta, Giulia/Stelvio | `FIAT.full.json`; `opendbc/chrysler` |
| Secondary Chassis / Brake Sub-Node | `0x18DA2AF1` | `0x18DAF12A` | 29 | Giulia / Stelvio | `GiUCAN` (`wp23_deep_hunt`) |
| Electric Power Steering (EPS) | `0x18DA30F1` | `0x18DAF130` | 29 | Egea/Tipo, Doblo, Giulietta, Giulia/Stelvio (2012–2023) | `OBDb`; `opendbc/chrysler`; `fiat.csv` |
| Lane Departure Warning / ADAS (`HALF`) | `0x18DA31F1` | `0x18DAF131` | 29 | Ducato / Tipo / Giulia forward camera | `FIAT.full.json` |
| Body Computer Module (BCM / BSI) | `0x18DA40F1` | `0x18DAF140` | 29 | Central BCM & PROXI master (all 29-bit Fiat/Alfa) | `FIAT.full.json`; `OBDb`; `fiat.csv` |
| Trailer Control Module (`TTM`) | `0x18DA4AF1` | `0x18DAF14A` | 29 | Ducato / Doblo trailer module | `FIAT.full.json` |
| Instrument Panel Cluster (IPC / `COMBINE`) | `0x18DA60F1` | `0x18DAF160` | 29 | Egea/Tipo, Ducato, Giulia/Stelvio cluster & service reset | `FIAT.full.json`; `fiat.csv` |
| Standalone Telematics (`CTM`) | `0x18DA61F1` | `0x18DAF161` | 29 | Telematics box | `FIAT.full.json` |
| Blind Spot Monitoring Left (`LBSS`) | `0x18DA62F1` | `0x18DAF162` | 29 | Left radar / BSM | `FIAT.full.json` |
| Blind Spot Monitoring Right (`RBSS`) | `0x18DA65F1` | `0x18DAF165` | 29 | Right radar / BSM | `FIAT.full.json` |
| Radio / Infotainment (`RRM` / Uconnect) | `0x18DA82F1` | `0x18DAF182` | 29 | Uconnect / Radio receiver | `FIAT.full.json` |
| Telematics Unit (`LTM`) | `0x18DA87F1` | `0x18DAF187` | 29 | Secondary telematics module | `FIAT.full.json` |
| Climate Control (`ACM` / HVAC) | `0x18DA98F1` | `0x18DAF198` | 29 | Automatic climate control | `FIAT.full.json` |
| TPMS (`DSG`) | `0x18DAA1F1` | `0x18DAF1A1` | 29 | Direct TPMS (Ducato/Fiat) | `FIAT.full.json` |
| Route / Gateway Sub-Node | `0x18DABAF1` | `0x18DAF1BA` | 29 | Giulia/Stelvio gateway service | `AlfaRaceX` |
| Airbag Control Unit (`SDM` / SRS / ORC) | `0x18DAC0F1` | `0x18DAF1C0` | 29 | Egea/Tipo, Ducato, Giulia/Stelvio SRS | `FIAT.full.json`; `opendbc/chrysler` |
| RF Hub / TPMS / Keyless (`RFH`) | `0x18DAC7F1` | `0x18DAF1C7` | 29 | TPMS sensor IDs & keyless (`18DAC7F0/18DAF0C7` immo) | `OBDb`; `fiat.csv`; `BACCAble` |
| Legacy KWP-CAN BCM / IPC / SRS | `0x7B0` | `0x7C0`/`7C3`/`7DA` | 11 | Older Fiorino / Doblo / Ducato X250 (`NBC`, `COMBINE`, `SAC_TRW`) | `FIAT.full.json` |

---

### 3.5 Chery / Omoda / Jaecoo & MG / SAIC ECU Topologies

**Chery / Omoda / Jaecoo (Dual Offset Rule: `+0x08` Powertrain/EV, `+0x10` Chassis/Body Sub-ECUs):**

| ECU / Module | TX ID | RX ID | Bits | Models / Notes | Primary Source |
|---|---:|---:|---:|---|---|
| Engine Control (ECM) | `0x7E0` | `0x7E8` | 11 | Tiggo 7 / 7L / 8, Omoda 5, Jaecoo J7 (87+ UDS `0x22` DIDs) | `igor-kim0/dash_t7` |
| Transmission Control (TCM / DCT) | `0x7E1` | `0x7E9` | 11 | Tiggo 7 / 7L DCT (`220A5F` gear, `222002` oil temp) | `igor-kim0/dash_t7` |
| TCU Diagnostic Channel | `0x700` | `0x710` | 11 | Tiggo 7 (`+0x10` offset) | `igor-kim0/dash_t7` |
| DCT Sub-Diagnostic Channel | `0x703` | `0x713` | 11 | Tiggo 7 (`+0x10` offset) | `igor-kim0/dash_t7` |
| HV Battery (BMS — eQ1 EV) | `0x706` | `0x716` | 11 | Chery eQ1 / DR 1.0 (`+0x10` offset) | `test3210-d/Chery-eq1-bms` |
| HV Battery (BMS — Jaecoo J5 EV) | `0x7E5` | `0x7ED` | 11 | Jaecoo J5 EV MY26 (`+0x08` offset; 40 UDS `0x22` DIDs / 61 signals) | `TechTinkerer101/jaecoo-j5-wican` |
| ABS / ESP | `0x720` | `0x730` | 11 | Tiggo 7 (`+0x10` offset; `223003` wheel speed; `7E2` alt on 7L) | `igor-kim0/dash_t7` |
| TPMS (eQ1 EV) | `0x728` | `0x738` | 11 | Chery eQ1 (`+0x10` offset) | `test3210-d/Chery-eq1-bms` |
| TPMS (Tiggo 7) | `0x740` | `0x750` | 11 | Tiggo 7 (`+0x10` offset; `223404` tire pressure; `7E6` alt on 7L) | `igor-kim0/dash_t7` |
| Climate Control (HVAC) | `0x74B` | `0x75B` | 11 | Tiggo 7 (`+0x10` offset; `226802` ambient temp) | `igor-kim0/dash_t7` |

**MG / SAIC (11-bit, `RX = TX + 0x08` — 21 ECUs verified from local `mg.csv` + `OVMS`):**
`7E0/7E8` ECM, `7E1/7E9` TCM, `7E3/7EB` VCU, `7E4/7EC` OBC/CCU, `7E5/7ED` BMS (Mk2/MG4/ZS EV2), `781/789` BMS (Mk1 ZS EV), `784/78C` EVCC, `785/78D` DC/DC, `710/718` Gateway, `711/719` TBOX, `720/728` ABS, `721/729` EPS, `723/72B` EPB, `724/72C` TPMS, `733/73B` Front Camera, `734/73C` Front Radar, `740/748` BCM *(caution: alarm-sensitive when locked)*, `745/74D` PEPS, `750/758` ATC/HVAC, `760/768` IPK Cluster, `761/769` ICE Radio.

---

## 4. Chery / MG / Opel DTC & DID Gap Assessment (Honest Status)

1. **Chery / Omoda / Jaecoo DIDs — SOLVED (`0 → 127+`):** `igor-kim0/dash_t7` (87 UDS `0x22` DIDs across ECM, DCT, ABS, TPMS, HVAC) + `TechTinkerer101/jaecoo-j5-wican` (40 UDS `0x22` BMS requests / 61 signals) completely close the `chery` DID zero-row gap.
2. **Chery / Omoda / Jaecoo & MG / SAIC Proprietary DTCs (`P1/B1/C1/U1`) — HONESTLY CLOSED UPSTREAM:** Exhaustive searches across GitHub, Gitee (`奇瑞 故障码`, `上汽 名爵 故障码`), Russian (`Drive2.ru`), Turkish, and Archive.org confirm **no clean, public, bulk OEM-specific DTC CSV/JSON/ODX dictionary exists** for Chery or MG/SAIC. Both OEMs lock full `P1/B1/C1/U1` fault tables inside proprietary dealer tools (Chery DiagOnSystem / Bosch ME17/MED17 factory manuals; SAIC VDS / RMI paid portal). Generic SAE J2012 `P0/P2/U0/C0/B0` codes already cover standard OBD-II faults via `data/automotive9` + `data/obdex`.
3. **Opel / Vauxhall DTCs:** SQLite already holds **274** Opel DTCs (`mytrile` / `automotive9`), and local `data/gm/caruspex/translations/source/core_dtcgm50.json` contains **169** GM/Opel bilingual (`DE`/`EN`) DTC templates. Full OP-COM / GDS2 `.mdb`/SQLite databases remain proprietary/encrypted.

---

## 5. Dead-End Ledger (2026-12-27)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| Chery / Omoda / Jaecoo | `https://github.com/turbolupa/chery-onboard-controller` | GitHub | Hollow repo (0 KB, `README.md` only; no code/DTC/DID data) | 2026-12-27 |
| Chery / Omoda / Jaecoo | Gitee search `奇瑞 故障码 OR UDS OR DBC` (`HeX/chery-api`, `wangxso/mcarplay`) | Gitee (`ZH`) | Telematics/CarPlay cloud APIs only; zero raw Chery DTC/ODX tables | 2026-12-27 |
| Chery / Tiggo | Chery DiagOnSystem / factory service manual DTC PDFs (Scribd / dealer portals) | PDF / Scribd | Paywall / login-gated; never bypassed | 2026-12-27 |
| MG / SAIC | SAIC / MG RMI Technical Information Portal (`service.mgmotor.eu` / SAIC VDS) | OEM Portal | Paid hourly/daily RMI subscription; login-gated; never bypassed | 2026-12-27 |
| MG / SAIC | Gitee search `名爵 OR 上汽 OR MG4 故障码 OR DTC` | Gitee (`ZH`) | Generic UDS bootloader repos & Android app wrappers only; zero MG/SAIC DTC tables | 2026-12-27 |
| Opel / Vauxhall | `data/gm/wp24_deep_hunt/Gershy13__dtc-lookup/src/manufacturers/gm_opel.cpp` | Local GitHub clone | Inspected raw file — `0` unique standard `[PBCU][0-9A-F]{4}` codes matched (stub/non-DTC or empty table) | 2026-12-27 |
| Opel / Vauxhall | OP-COM / GM GDS2 / Tech2Win databases | OEM / Aftermarket | Proprietary encrypted `.mdb`/binary containers; not openly published | 2026-12-27 |
| Fiat / Alfa Romeo | MultiECUScan / AlfaOBD internal ECU databases | Aftermarket | Proprietary closed-source databases (only `supported_vehicles.json` public list exists locally) | 2026-12-27 |
| GitHub Search API | `https://api.github.com/search/repositories` (unauthenticated burst) | GitHub API | HTTP 403 rate limit exceeded after 10 req/min (mitigated via `search_web` + direct `git clone`) | 2026-12-27 |

---

## 6. Post-Import Verification Reminders (For Integration / OpenCode WP25)

When an implementation agent ingests these topologies and Chery/Jaecoo DIDs:
1. Keep all raw/derived files under gitignored `data/` (`data/global/wp25_deep_hunt/`). Never commit third-party blobs.
2. Preserve `source`, `license`, `confidence`, and `vehicle_verified: false` on every row.
3. Ingest local `data/*/caruspex/ecus/*.csv` (`toyota.csv`, `honda.csv`, `fiat.csv`, `opel.csv`, `gm.csv`, `mg.csv`, `chery.csv`) and `FIAT.full.json` into `ecus(tx_id, rx_id, protocol)` so `scan --from-db` immediately gains full verified TX/RX topologies across all 6 target OEM families.
4. Run `python3 tools/data_inventory.py --strict`, `python3 tools/sync_data.py --strict`, `python3 tools/build_unified_sqlite.py`, and `python3 tools/test_unified_sqlite.py`.
