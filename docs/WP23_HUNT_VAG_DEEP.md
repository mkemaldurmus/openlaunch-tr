# WP23 Deep Hunt Report — VAG MQB-Evo / PQ35 / MLB / DSG / Haldex / BAP / KWP1281 & Public SSPs

**Date:** 2026-12-26  
**Hunter:** WP23 Hunter 2 (`automotive-deep-hunt` Phases 1–4, Multi-Language `DE`/`RU`/`PL`/`CS`/`SK`/`ES`/`ZH`/`EN`, Multi-Channel `GitHub`/`GitLab`/`Codeberg`/`Gitee`/`Archive.org`/Public VW SSP Archives)  
**Scope:** Hunt net-new VAG (`VW`/`Audi`/`Škoda`/`SEAT`/`Cupra`/`Porsche`) diagnostic datasets beyond WP18/WP19/WP22:
1. Multi-language repos covering **VW TP 2.0 / KWP1281** measuring-block formulas, **DSG** (`DQ200`/`DQ250`/`DQ381`/`DQ500`/`DL501`) CAN/UDS DIDs & definitions, **Haldex** (`0AY`/`0CQ`/VAQ), **ABS/ESP**, **MIB2/MIB3**, **Virtual Cockpit**, and **Climatronic** (BAP).
2. **Public VAG SSP (*Selbststudienprogramm*)** & official commercial-vehicle body-builder PDFs (VW Crafter/Transporter/Caddy CAN/network topology) and open `.dbc`/CAN KMatrix spreadsheets not yet downloaded.
3. **Škoda / SEAT / Cupra / Audi** specific UDS DIDs, CAN DBCs, and protocol datasets beyond `vag-coding-net` and `vag-extras-hu` already in `wp22_deep_hunt/`.

**Policy & Guardrails:** Personal / non-commercial (`AGENTS.md` §5); unlimited broadband authorized (`AGENTS.md` §3); all downloads strictly under gitignored `data/vag/wp23_deep_hunt/` (**15 directories, 1,431 files, 561.69 MB**, `lfs_stubs=0`); **ZERO** Ross-Tech `.clb`/`.rod` cracking code (`pashokitsme/vagcan` purged on discovery); **ZERO** paywall/login/Cloudflare bypasses; **no edits** to `.rs`, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, or git state; all imported records keep `vehicle_verified: false`.

---

## 1. Phase 1 — Deduplication Baseline vs. Existing `data/vag/`

Before downloading, existing `data/vag/` assets (including `wp18_deep_hunt/`, `wp19_deep_hunt/`, `wp22_deep_hunt/`, `opendbc/`, `obdb/`, `vagdroid/`, `ross-tech/`, `community_coding/`, `vw-flash/`) were verified to prevent duplication:
- **Existing `data/vag/opendbc/opendbc/dbc/` baseline:** `vw_mlb.dbc` (145 msgs / 1,352 sigs), `vw_mqb.dbc` (113 msgs / 1,322 sigs), `vw_mqbevo.dbc` (136 msgs / 1,176 sigs), `vw_pq.dbc` (86 msgs / 1,248 sigs), `_vw_meb_common.dbc` (126 msgs / 1,620 sigs), `vw_meb.dbc` (6 msgs / 104 sigs), `vw_meb_2024.dbc` (6 msgs / 104 sigs).
- **Real gaps confirmed:**
  - **Audi C6 (A6) & full Audi B8/Q5/D4/C7 MLB CAN matrices** (missing `audi_c6` completely; `vw_mlb.dbc` had only 145 msgs vs 227 in full OEM MLB DBC).
  - **OEM CAN KMatrix Excel spreadsheets** (`PQ35_46_ACAN_KMatrix`, `D4_C7_ACAN`, `A4_B8_Can`) and **VAG BAP (*Bedien- und Anzeigeprotokoll*)** structured JSON catalogues (Climatronic, OPS, Virtual Cockpit/BC, MIB2, ACC, Navigation).
  - **DSG (`02E`/`DQ250`) & Haldex (`0AY`/`0CQ`)** structured UDS `0x22` DIDs, real vehicle CAN logs, and parameter definitions.
  - **KWP1281 measuring-block formula tables** (182 hex formula handlers) + KWP1281↔TP 2.0 converter reference.
  - **Official public VW/Audi SSP PDFs** (VW Crafter, Transporter T5, DSG 02E, Haldex, CAN Bus I, VAS/OBD, Audi A6/Q7/TT electrical topologies).

---

## 2. Verified Downloaded Hits (`data/vag/wp23_deep_hunt/`, 561.69 MB, 1,431 files, `lfs_stubs=0`)

Every directory below was audited for raw payload validity (non-HTML, non-LFS, zero cracking code). Bulky non-diagnostic hardware/media blobs (`PCB/`, `Enclosure/`, `Releases/`, `.bin` firmware, `media/` GIFs) were trimmed cleanly.

| Local Path (`data/vag/wp23_deep_hunt/...`) | OEM / Scope | Data Type | Source URL & HEAD SHA / Manifest | License | Verified Payload, Schema & Counts | Gap Filled & Recommended Path |
|---|---|---|---|---|---|---|
| `rusefi-vag-oem-docs/` *(sparse `OEM-Docs/VAG`)* | **VW / Audi / Porsche (PQ35, PQ46, MLB, C6, D4, C7, B8)** | OEM CAN DBCs, KMatrix Excel sheets, Wiring/Funktionsrahmen PDFs, DSG CAN logs | `https://github.com/rusefi/rusefi_documentation` (`b841c0a58965`) | `GPL-3.0` | **455.95 MB**, 663 files (`OEM-Docs/VAG`: 221 files / 454.39 MB): **`B8_Q5_D4_C7_MLB.dbc`** (**227 msgs / 1,822 sigs — 93 net-new CAN IDs** vs `opendbc/vw_mlb.dbc`), **`audi_c6_acan_497_01.dbc`** (**202 msgs / 786 sigs — 100% net-new Audi C6!**), **4 OEM Excel matrices** (`PQ35_46_ACAN_KMatrix_V5.20.6F_20160530_MH.xlsx` 995 KB, `D4_C7_ACAN_6.9.13_02.xls` 1,036 KB, `A4_B8_Can.xlsx` 279 KB, `Audi R8 2010 V10 ECUs Pinout.xlsx` 55 KB), **`DSG_logs/candata_2025-01-22_160840.csv`** (491 KB), **45 `.trc` CAN traces**, **64 OEM PDFs** (`MED17 2.0TSI.pdf`, `MED9.1 TFSI.pdf`, `A3-2006` wiring, `14GolfTdiECUwiring.pdf`, `2018 VW GTI` / `Audi Q5` / `Porsche Macan` ECU diagrams, `SSP_923603`, `Porsche SIT_982`) | **Massive CAN/ECU motherlode** for Audi MLB/C6/B8/D4/C7, PQ35/46 KMatrix, DSG CAN trace & OEM wiring PDFs. Ingest the 2 DBCs + 4 Excel sheets into `openlaunch_unified.sqlite`; keep PDFs/traces gitignored as `oem_manual`/`RAW_TRACE`. |
| `vag-bap-re/` | **VW / Audi / Škoda / SEAT (PQ & MQB)** | VAG **BAP** (*Bedien- und Anzeigeprotokoll*) structured JSON catalogues & MIB2 ASG specs | `https://github.com/MIGINC/BAP_RE` (`f18e1adb17d6`) | `MIT` | **0.90 MB**, 273 files: **105 LSG catalogue JSONs** (`data/catalogue/*.json`) defining **2,234 BAP functions** across Climatronic (`lsg01-klima1`), Board Computer/Virtual Cockpit (`lsg0F-bc`), OPS Park Assist (`lsg0A-ops`), Navigation (`lsg32`), Telefon (`lsg28`), ACC, etc. + **`data/asg_requests_mib2.json`** (**210** structured MIB2 ASG request definitions) + 134 Markdown protocol docs + 30 `.crtd` captures | **Brand-new VAG subsystem layer** (Climatronic, Virtual Cockpit, MIB2, OPS) in clean MIT-licensed JSON. Direct Python ingestor into `dids_pids` / `proxi_coding` (`protocol="vag_bap"`). |
| `vag-ssp-pdfs/` | **VW / Audi (Commercial & Passenger)** | Curated official public **VAG SSP PDFs** (CAN, DSG 02E, Haldex, Crafter, T5, OBD, Audi A6/Q7/TT) | `https://www.volkspage.net/technik/ssp/` (`manifest.json` with exact SHA-256 per file) | `oem-manual-local` | **26.10 MB**, **13 verified `%PDF-` files** + `manifest.json`: `ssp_202.pdf` (VAS 5051), `ssp_204.pdf` (ESP), `ssp_206.pdf` (Haldex), `ssp_231.pdf` (Euro OBD), `ssp_238.pdf` (CAN Bus I), **`ssp_308.pdf` (DSG 02E / DQ250)**, **`ssp_311.pdf` (VW Transporter T5 Electrical)**, `ssp_315.pdf` (Euro OBD Diesel), `ssp_326.pdf` (Audi A6 2005 Electrical), **`ssp_333.pdf` (4motion Haldex 2004)**, `ssp_364.pdf` (Audi Q7 Electrical), **`ssp_370.pdf` (VW Crafter Electrical)**, `ssp_382.pdf` (Audi TT 2007 Electrical & Infotainment) | Fills public VAG SSP & **VW Crafter / Transporter T5** CAN/electrical topology gap. Index `manifest.json` metadata into `manuals` (`confidence="oem_manual"`, `vehicle_verified=0`); ready for local `tools/ocr_schematics.py`. |
| `golf7-gtd-dsg-pids/` | **VW / Audi / Škoda / SEAT (MQB / DSG / TDI)** | MQB Engine + **DSG** + DPF UDS `0x22` Custom PIDs CSV | `https://github.com/SaulGoodman1337/Golf7_GTD_Torque_Custom_PIDS` (`edeb762a2432`) | `unlicensed-public-github` | **0.03 MB**, 7 files: **`research/vag_mqb_did_candidates.csv`** (**40** curated UDS `0x22` rows across `engine`, `dsg`, `dpf` with `request_header` `7E0`/`7E1`, `response_header` `7E8`/`7E9`, `mode_pid`, `required_session` `03`/`default`, `formula`, `unit`, `source`) + `Torque_customPID_Golf_7_GTD_DSG.csv` | Direct DSG (`7E1`/`7E9`, `222104` DSG oil temp) + MQB TDI DPF UDS `0x22` DID additions. Direct CSV importer into `dids_pids` (`vehicle_verified=0`). |
| `openhaldex-c6/` | **VW / Audi / Škoda / SEAT (PQ & MQB Haldex)** | **Haldex** Gen 1/2/4/5 (`0AY`, `0CQ`, VAQ) CAN/UDS decoders + 22 real vehicle CAN logs | `https://github.com/Forbes-Automotive/OpenHaldex-C6` (`7fe6af9b13d1`) | `MIT` | **55.17 MB**, 174 files *(trimmed PCB/STL/Releases `.bin`)*: **22 real Haldex CAN/UDS vehicle logs** (`documents/vehicle-logs/vw-mqb/0CQ*.csv`, `vw-pq/0AY*.csv`, `haldex.csv`, etc.) + 62 C++/H files implementing Haldex CAN frame parsing & UDS/KWP2000 diagnostic queries + `OpenHaldex-C6-Installation-Manual.pdf` | Fills **Haldex AWD (`0AY`/`0CQ`/VAQ)** CAN & UDS gap with real MQB/PQ traces and MIT C++ reference decoders (`RAW_TRACE` + `NON_DATA_CODE`). |
| `dq250-defs/` | **VW / Audi / Škoda / SEAT (DQ250 / 02E DSG)** | **DQ250 DSG** TCU parameter & calibration definition files (XDF/XML) | `https://github.com/amiriello/DQ250Defs` (`c972ba5d41ff`) | `unlicensed-public-github` | **0.38 MB**, 4 files: `F45M_DSG.xdf` (**95 tables, 8 constants**), `F49M_DSG.xdf` (**115 tables, 16 constants**), `F50M_DSG.xdf` (**6 tables, 2 constants**), `F49M_DSG_conv.xml` (35 KB) = **216 DSG tables + 26 constants** | Read-only DQ250 TCU parameter/scaling reference (offline metadata only; never wired to write/flash in `--mode real`). |
| `kline-kwp1281-lib/` | **VAG Legacy K-Line (PQ34/PQ35/B5/B6/Octavia 1U)** | **KWP1281** protocol library & complete measuring-block formula decoder table | `https://github.com/domnulvlad/KLineKWP1281Lib` (`84f90a9a1dc2`) | `GPL-3.0` | **5.52 MB**, 48 files (32 `.h`, 6 `.ino`): **182 distinct hex KWP1281 formula/case handlers** (`src/units.h`, `KLineKWP1281Lib.cpp`) covering measuring-block scaling, units, DTC reading, adaptation & coding over K-Line | Cross-test & formula-completeness reference for `openlaunch-core` K-Line/KWP1281 measuring-block decoder (`NON_DATA_CODE`). |
| `kwp1281-vwtp20-converter/` | **VAG (K-Line ↔ TP 2.0)** | **KWP1281 ↔ VW TP 2.0** protocol bridge reference (ESP32) | `https://github.com/domnulvlad/KWP1281-VWTP2.0_converter_ESP32` (`fc5c63e3c09b`) | `GPL-3.0` | **0.15 MB**, 12 files (8 `.h`, 1 `.cpp`, 1 `.ino`): Complete VW TP 2.0 channel setup (`0x200`/`0x201`+), timing parameters, ACK/keepalive & KWP1281 framing bridge | Cross-test protocol reference for `vw_tp20.rs` & KWP1281 (`NON_DATA_CODE`). |
| `fisblocks-kwp1281/` | **VAG (Audi/VW/Škoda FIS/DIS clusters)** | **KWP1281** measuring-block reader & FIS cluster display mapper | `https://github.com/ibanezgomez/FISBlocks` (`511968e726c7`) | `unlicensed-public-github` | **0.06 MB**, 9 files *(trimmed 17 MB `media/` GIFs)*: 3 `.cpp` + 3 `.h` KWP1281 measuring-block polling & FIS 3LB protocol code | Secondary KWP1281 measuring-block reference (`NON_DATA_CODE`). |
| `pq35-cluster-simulator/` | **VW / Audi / Škoda / SEAT (PQ35)** | PQ35 instrument cluster CAN simulator + `vw_pq.dbc` (+1 net-new CAN ID) | `https://github.com/EliasTuning/PQ35-ClusterSimulator` (`14b77e4da833`) | `unlicensed-public-github` | **0.10 MB**, 20 files (16 `.py`, `vw_pq.dbc` 84.1 KB: 87 msgs / 1,224 sigs — **1 net-new CAN ID `1024 mLicht_1_alt`** vs `opendbc/vw_pq.dbc`) | PQ35 cluster CAN frame simulator & 1 net-new lighting CAN message. |
| `pq35-abs-emulator/` | **VW / Audi / Škoda / SEAT (PQ35/PQ46)** | MK60EC1 ABS/ESP CAN frame emulator (`Bremse_*`) | `https://github.com/pandolfipedro/pq35-abs-emulator` (`33c43fb40cde`) | `MIT` | **0.15 MB**, 4 files: ESP32/MCP2515 MK60EC1 CAN emulator `.ino` + `docs/vw_pq.dbc` (**0 net-new** vs `data/vag/opendbc/opendbc/dbc/vw_pq.dbc` -> mark `.dbc` `DUPLICATE_OF:data/vag/opendbc/opendbc/dbc/vw_pq.dbc`) | Clean MIT MK60EC1 `Bremse_*` CAN frame reference. |
| `pidash-mqb-dbc/` | **VW / Audi / Škoda / SEAT (MQB)** | MQB Python/QML dashboard CAN decoder + `vw_mqb_v4.dbc` | `https://github.com/aarons3/PiDash` (`099d660ea9a5`) | `MIT` | **0.05 MB**, 9 files: `vw_mqb_v4.dbc` (17 msgs / 40 sigs; **0 net-new IDs** vs `opendbc/vw_mqb.dbc` -> mark `DUPLICATE_OF`), `my_car.dbc` (2 msgs / 4 sigs) | Lightweight MIT MQB CAN dashboard reference. |
| `vagbit-mibridge/` | **VW / Škoda / SEAT (PQ25/PQ35 ↔ MQB MIB)** | MQB MIB infotainment ↔ PQ25/PQ35 CAN gateway bridge + Polo 6C `Kombi_02` trace | `https://github.com/VAGbit/VAGbit-MIBridge` (`9299189feeb8`) | `unlicensed-public-github` | **11.51 MB**, 149 files: 42 `.ino` + 36 `.md` + `Polo6C_Kombi02_0x6B7_temperature_trace.csv` (5.8 KB) mapping `Kombi_01`/`Kombi_02`/`Climatronic` PQ↔MQB CAN translations | PQ25/PQ35 ↔ MQB CAN translation reference (`NON_DATA_CODE` + `RAW_TRACE`). |
| `canbus-radio-vag/` | **Škoda Octavia 1Z / VW / Audi / SEAT** | VAG CAN-Bus radio/DSP amplifier control protocol | `https://github.com/AugustoS97/CanBus-Radio-VAG` (`3a77839719d9`) | `unlicensed-public-github` | **5.62 MB**, 38 files *(trimmed KiCad `Electronic/` & `Images/`)*: 9 `.ino` + 9 `.md` documenting VAG CAN infotainment/DSP wake & volume frames (tested on Škoda Octavia 1Z) | Škoda Octavia / PQ35 infotainment CAN protocol reference (`NON_DATA_CODE`). |
| `mqb-crc-padding-finder/` | **VW / Audi / Škoda / SEAT (MQB)** | MQB CAN CRC-8 AUTOSAR padding-byte finder + 5 real MQB CAN frame samples | `https://github.com/ronaldocordeiro/MQB_CRC_padding_byte_finder` (`9d378711aa28`) | `unlicensed-public-github` | **0.01 MB**, 7 files: Python CRC-8 calculator + 5 real MQB frame logs (`esp_21.txt`, `esp_24.txt`, `klemmen_status_01.txt`, `motor_code_01.txt`, `tsk_07.txt`) | MQB CAN checksum/CRC verification reference (`NON_DATA_CODE`). |

---

## 3. Verified Online Reference Candidates (Not Downloaded)

| Source URL | OEM / Type | License | Verified Status | Why Not Downloaded |
|---|---|---|---|---|
| `https://github.com/CSS-Electronics/vehicle-can-dbc-files` | Cross-OEM DBC aggregator (919 DBCs, 125 VAG DBCs) | `MIT` + `CC-BY-SA-4.0` | Verified locally, then removed | Audited `sources.yaml`: VAG DBCs (`dist/mit/opendbc/*` & `dist/cc-by-sa-4.0/uds/*`) are **derived repackagings of `commaai/opendbc` + `OBDb`**, both already present natively under `data/vag/opendbc/` and `data/vag/obdb/`. Removed to avoid 130+ MB of duplicate files. |
| `https://github.com/meatro/OpenHaldex-S3` | Haldex Gen 1/2/4/5 ESP32-S3 controller | `MIT` | `200 OK` | Sister repo to `Forbes-Automotive/OpenHaldex-C6` (already downloaded with all 22 Haldex vehicle logs). |
| `https://github.com/jilleb/mib2-toolbox` & `https://github.com/mattcabb/mib2std-toolbox` | MIB2 High / MIB2 Standard head-unit modification toolboxes | `GPL-3.0` | `200 OK` | Infotainment shell/patching toolboxes rather than structured CAN/UDS diagnostic tables; keep as online reference only. |
| `https://github.com/MacsInSpace/mib-cluster-map` | MIB2 → Virtual Cockpit (FPK) MOST map renderer | `GPL-3.0` | `200 OK` | MOST/Android Auto cluster projection firmware; no static DID/DTC tables. |
| `https://github.com/ufnalski/lin_bus_vag_rain_light_sensor_g431kb` | Škoda Octavia III LIN-bus rain/light sensor STM32 demo | `MIT` | `200 OK` | Single-sensor LIN demo; reference only. |
| `https://www.volkspage.net/technik/ssp/` | 440 total public VW/Audi SSP PDFs (`index1_eng.php`–`index4_eng.php`) | Public web archive | `200 OK` | Already downloaded the 13 highest-value CAN/DSG/Haldex/OBD/Crafter/T5/Audi electrical SSPs (`vag-ssp-pdfs/`). Remaining ~427 mechanical/engine SSPs can be fetched on demand via `tools/manuals_fetch.py`. |

---

## 4. Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| VAG Commercial Body Builder PDFs (Crafter / Transporter / Caddy) | `https://www.customized-solution.com/en/en/models/crafter/technical-information` (and `umbauportal.de`) | Official VW Portal | **Login-gated (SAML 2.0 SSO redirect to `grp.volkswagenag.com/isam/sps/globalb2x/saml20/logininitial`)** — never bypassed. Public Crafter & Transporter T5 electrical SSPs (`SSP_370.pdf`, `SSP_311.pdf`) obtained legally from `volkspage.net` instead. | 2026-12-26 |
| VAG Rust UDS / VCDS Tool | `https://github.com/pashokitsme/vagcan` | GitHub | **REJECTED & PURGED** — audited locally and found embedded Ross-Tech `.clb`/`.rod` cracking code (`research/.archive/clb-crack/`, `crates/data/vag-data-labels/src/rod/crack.rs`, `research/vcds-registry/scripts/crack_driver.py`) plus 2 Git LFS stubs (`vendor/vcds-*.zip`). Strictly violates zero-DRM-bypass guardrail. | 2026-12-26 |
| VAG PQ35/46 CAN Glossary | `https://github.com/FIS-Display/PQ35_46_ACAN_Glossary_DE_EN` | GitHub | **HTTP 404** — repository deleted or renamed. (Actual `PQ35_46_ACAN_KMatrix_V5.20.6F_20160530_MH.xlsx` obtained from `rusefi/rusefi_documentation` instead.) | 2026-12-26 |
| VAG KWP1281 Tool | `https://github.com/vwradio/kwp1281_tool` & `https://github.com/mnaberez/kwp1281_tool` | GitHub | **HTTP 404** — repository not found at either path. (`domnulvlad/KLineKWP1281Lib` obtained instead with 182 formula handlers.) | 2026-12-26 |
| VAG MQB FPA Dataset | `https://github.com/MQB-FPA/fpa_dataset` | GitHub | **HTTP 404** — repository deleted or private. | 2026-12-26 |
| VAG PQ35 Cluster Tools | `https://github.com/EliasTuning/PQ35ClusterTools` | GitHub | **Removed after audit** — contains only 3 compiled Windows `.exe` binaries (`cluster-*.exe`) and 1 `README.md`; zero structured diagnostic data. | 2026-12-26 |
| VAG SSPs 269 / 390 / 454 (VolksPage) | `https://www.volkspage.net/technik/ssp/ssp/SSP_{269,390,454}.pdf` & `index5_eng.php` | Web Archive | **HTTP 404** — `volkspage.net` archive ends around SSP 385 (`index4_eng.php`). | 2026-12-26 |
| VAG MQB/DSG/VC SSPs (517, 518, 390, 454, 429, 628, 647) | `scribd.com`, `chomikuj.pl` | Document Hosts | **Paywall / login-gated** — never bypassed. | 2026-12-26 |
| Gitee / GitLab / Codeberg VAG DBC/UDS | `gitee.com`, `gitlab.com`, `codeberg.org` searches | Code Forges | **0 net-new VAG-specific DBC/DID/DTC datasets** found beyond generic UDS stacks or mirrors of `commaai/opendbc`. | 2026-12-26 |

---

## 5. WP23 Ingestor Specs & File-Level Ledger (`file_ledger`) Rules (For WP23-B Implementation)

All newly ingested records MUST preserve `source`, `license`, `confidence`, and `vehicle_verified: false` (never weaken `--mode real` or MCP read-only safety gates).

### Priority 1 — High-Value Structured Ingestors (`tools/build_unified_sqlite.py`)
1. **Audi MLB & C6 OEM DBCs (`rusefi-vag-oem-docs/OEM-Docs/VAG/`):**
   - Feed `B8_Q5_D4_C7_MLB.dbc` (**227 msgs / 1,822 sigs**, 93 net-new CAN IDs) and `audi_c6_acan_497_01.dbc` (**202 msgs / 786 sigs**) into the existing DBC ingestor (`brand="audi"`, `license="GPL-3.0"`, `confidence="oem_can_dbc"`, `vehicle_verified=0`).
   - Also ingest `pq35-cluster-simulator/vw_pq.dbc` (extracting net-new `1024 mLicht_1_alt` or full deduplicated upsert).
2. **OEM CAN KMatrix Excel Spreadsheets (`rusefi-vag-oem-docs/OEM-Docs/VAG/`):**
   - Parse `.xlsx` files using Python stdlib `zipfile` + `xml.etree.ElementTree` (no external `openpyxl` required):
     - `PQ35_46_ACAN_KMatrix_V5.20.6F_20160530_MH.xlsx` (`brand="vag"`, `platform="PQ35/PQ46"`)
     - `A4_B8_Can.xlsx` (`brand="audi"`, `platform="B8"`)
     - `Audi R8 2010 V10 ECUs Pinout.xlsx` (`brand="audi"`, `kind="ecu_pinout"`)
   - Note: `D4_C7_ACAN_6.9.13_02.xls` is legacy OLE2 binary `.xls` — if no stdlib parser is wired, label it cleanly in `file_ledger` (`reference` / `QUARANTINED` with reason `legacy_ole2_xls_use_B8_Q5_D4_C7_MLB_dbc`) since its CAN IDs are already represented in `B8_Q5_D4_C7_MLB.dbc`.
3. **VAG BAP Protocol Catalogue (`vag-bap-re/data/`):**
   - Parse all **105** `data/catalogue/*.json` files (**2,234 BAP functions**) and `data/asg_requests_mib2.json` (**210 MIB2 ASG requests**) into `dids_pids` / `proxi_coding` with `brand="vag"`, `protocol="vag_bap"`, `license="MIT"`, `confidence="community_re"`, `vehicle_verified=0`.
4. **Golf 7 GTD / MQB DSG & DPF UDS `0x22` CSV (`golf7-gtd-dsg-pids/`):**
   - Parse `research/vag_mqb_did_candidates.csv` (**40 rows**) and `Torque_customPID_Golf_7_GTD_DSG.csv` into `dids_pids` (`brand="volkswagen"`, `vag_group_shared`, `license="unlicensed-public-github"`, `vehicle_verified=0`).
5. **DQ250 DSG XDF Parameter Catalog (`dq250-defs/`):**
   - Parse `F45M_DSG.xdf`, `F49M_DSG.xdf`, `F50M_DSG.xdf` (**216 tables + 26 constants**) via stdlib `xml.etree.ElementTree` into read-only reference metadata (`manuals` / `dids_pids`, `subsystem="dsg_dq250"`, `vehicle_verified=0`).
6. **Public VAG SSP PDF Manifest (`vag-ssp-pdfs/manifest.json`):**
   - Index all **13** verified SSP PDF metadata entries (`title`, `source_url`, `sha256`, `file`, `license="oem-manual-local"`, `confidence="oem_manual"`, `vehicle_verified=0`) into `manuals`.

### Priority 2 — Strict `file_ledger` & `data_inventory.py` Compliance (`AGENTS.md` §6)
To guarantee `tools/sync_data.py --strict` (`unaccounted_data_files=0`) and `tools/data_inventory.py --strict` (`skipped=0, unaccounted=0`):
- **`INGESTED` (`sqlite_rows > 0`):** `B8_Q5_D4_C7_MLB.dbc`, `audi_c6_acan_497_01.dbc`, `PQ35_46_ACAN_KMatrix_V5.20.6F_20160530_MH.xlsx`, `A4_B8_Can.xlsx`, `Audi R8 2010 V10 ECUs Pinout.xlsx`, `pq35-cluster-simulator/vw_pq.dbc`, `vag-bap-re/data/catalogue/*.json`, `vag-bap-re/data/asg_requests_mib2.json`, `golf7-gtd-dsg-pids/research/vag_mqb_did_candidates.csv`, `golf7-gtd-dsg-pids/Torque_customPID_Golf_7_GTD_DSG.csv`, `dq250-defs/*.{xdf,xml}`, `vag-ssp-pdfs/manifest.json`.
- **`DUPLICATE_OF:<target>`:**
  - `pq35-abs-emulator/docs/vw_pq.dbc` -> `DUPLICATE_OF:data/vag/opendbc/opendbc/dbc/vw_pq.dbc`
  - `pidash-mqb-dbc/vw_mqb_v4.dbc` -> `DUPLICATE_OF:data/vag/opendbc/opendbc/dbc/vw_mqb.dbc`
- **`RAW_TRACE`:** `openhaldex-c6/documents/vehicle-logs/**/*.csv` (22 Haldex CAN/UDS logs), `rusefi-vag-oem-docs/OEM-Docs/VAG/DSG_logs/*.csv`, `rusefi-vag-oem-docs/OEM-Docs/VAG/**/*.trc` (45 traces), `vagbit-mibridge/**/Polo6C_Kombi02_0x6B7_temperature_trace.csv`, `vag-bap-re/**/*.crtd` (30 captures), `mqb-crc-padding-finder/samples/*.txt`.
- **`NON_DATA_CODE` / `reference`:** `kline-kwp1281-lib`, `kwp1281-vwtp20-converter`, `fisblocks-kwp1281`, `canbus-radio-vag`, `vagbit-mibridge` `.ino`/`.md`, `openhaldex-c6` C++ source, `vag-ssp-pdfs/*.pdf` & `rusefi-vag-oem-docs/OEM-Docs/VAG/**/*.pdf` (local OEM manuals, never committed).
