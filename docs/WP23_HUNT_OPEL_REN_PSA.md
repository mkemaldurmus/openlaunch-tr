# WP23 Hunter 3 — Opel / Vauxhall / PSA / Renault / Dacia Deep Hunt

> **Date:** 2026-12-26  
> **Scope:** Exhaustive multi-language (`DE`, `FR`, `RU`, `PL`, `TR`, `EN`) and multi-channel (`GitHub`, `GitLab`, `Gitee`, `Archive.org`, public OEM/enthusiast PDF archives) deep hunt following `.agents/skills/automotive-deep-hunt/SKILL.md` and `AGENTS.md` §3 & §5 (strictly personal, non-commercial; broadband authorized; zero raw unparsed logs/LFS stubs/firmware bloat retained; zero paywall/login/Cloudflare/DRM bypasses).  
> **Storage & Guardrails:** All 24 verified assets live strictly under gitignored `data/{gm,renault,stellantis}/wp23_deep_hunt/` (**~92 MB total** after pruning 1.2+ GB of raw driving logs, binary calibrations, `.exe`s, and PCB/3D bloat). Every record carries `vehicle_verified: false`. Zero `.rs`, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, or git state files were modified.

---

## 1. Phase 1 — Current SQLite Baseline & Deduplication Audit

Read-only snapshot of `data/openlaunch_unified.sqlite` before hunting (and cross-checked against `WP19_HUNT_FIAT_OPEL.md`, `WP19_HUNT_REN_FORD_TOY.md`, `WP22_HUNT_FIAT_OPEL_EXT.md`, and `WP22_HUNT_TOY_FORD_REN.md` so zero prior hits or dead ends were duplicated):

| Brand | `dtcs` | `dids_pids` | `ecus` | `proxi_coding` | `routines` | `can_messages` | `manuals` |
|---|---:|---:|---:|---:|---:|---:|---:|
| `opel` | 152 | 783 | 5 | **0** | 0 | 43 | 13 |
| `vauxhall` | **0** | 3,726 | **0** | **0** | 0 | **0** | 2 |
| `gm` | 7,922 | 2,129 | 58 | 6 | 39 | **0** | 0 |
| `renault` | 12,144 | 113,913 | 347 | 970 | 346 | 668 | 40 |
| `dacia` | 1,035 | 1,789 | 45 | 276 | 9 | 22 | 4 |
| `peugeot` | 512 | 4,881 | 18 | **0** | 0 | 43 | 3 |
| `citroen` | 509 | 944 | 9 | **0** | 0 | **1** | 0 |
| `ds` | **0** | 888 | **0** | **0** | 0 | **0** | 0 |
| `stellantis` | 10,417 | 8 | 53 | 2,966 | 0 | **0** | 0 |

**Key Local Deduplication Findings:**
- `data/stellantis/obdb/` already contains `VauxhallOpel-Zafira-B`, `Peugeot-{208,308,2008,3008,508,Partner,E-208}`, `Citroen-{C3,C4,Berlingo,E-C4,Jumper}`, and `DS-7` — skipped re-cloning.
- `data/renault/canze-plus/app/src/main/assets/Spring/` already holds all **56 Dacia Spring CSVs (18,746 rows: 16,151 fields + 967 DTCs)**. Confirmed `iboboc/CanZE` (`d8189f4`) is a 100% duplicate (`0` unique files/rows) and pruned it. Also noted: SQLite currently indexes `canze-plus/Spring` DTCs + only `414` `dids_pids` (so `~15.7k` Spring fields in `canze-plus` remain a local unlinked-asset opportunity).

---

## 2. Verified Hits Table (Downloaded & Raw-Payload Inspected)

### 2.1 Opel / Vauxhall / GM (`data/gm/wp23_deep_hunt/`, ~12 MB)

| # | OEM / Models | Data Type | Source URL & Commit | License | Local Path & Size | Verified Schema & Counts | Gap Filled | WP23 Action |
|---|---|---|---|---|---|---|---|---|
| 1 | **Opel Ampera / Chevy Volt** | **CAN DBC + BMS CSV** | https://github.com/damienmaguire/AmperaBattery (`6409bfd`) | `MIT` | `data/gm/wp23_deep_hunt/damienmaguire-AmperaBattery/` (4.2 MB) | `Volt_BMS.dbc`: **39 CAN messages, 112 signals** (cell voltages `Cells_01_to_03`.., temps, BMS status) + `Volt_BMS_Master.csv` (25 rows). | Fills `gm`/`opel` HV BMS CAN DBC coverage (`gm` `can_messages=0`). | **P0 — Ingest `.dbc`** into `can_messages` (`brand="opel"`, alias `"gm"`) |
| 2 | **Opel Ampera / Chevy Volt** | **CAN DBC** (OBC) | https://github.com/damienmaguire/AmperaCharger (`e0a38ba`) | `MIT` | `data/gm/wp23_deep_hunt/damienmaguire-AmperaCharger/` (152 KB) | `charger_ampera.dbc`: **2 CAN messages, 6 signals** (`HV_LV_msgs`, `AC_msgs`). | Complements Ampera OBC CAN decoding. | **P0 — Ingest `.dbc`** into `can_messages` |
| 3 | **Opel Insignia / GM Haldex Gen4/5** | **C++ CAN IDs & UDS DIDs** | https://github.com/Forbes-Automotive/OpenHaldex-C6 (`7fe6af9`, pruned 264 MB firmware/PCB/enclosure bloat) | `MIT` | `data/gm/wp23_deep_hunt/Forbes-OpenHaldex-C6/` (5.9 MB) | `src/CAN/CANID.h`: **334** `#define` CAN/UDS IDs + `src/CAN/Standalone/GM.cpp` (803 lines), `Chassis.cpp` (1,824 lines), `Haldex.cpp` (1,206 lines). | First structured **Opel Insignia AWD/Haldex** CAN ID & chassis reference. | **P1 — Parse `CANID.h` + `GM.cpp`** or mark `reference` |
| 4 | **GM / Opel GMLAN** | **C Header CAN IDs** | https://github.com/karlyamashita/common_libraries (`Vehicle Drivers/GMLAN_CAN_ID*.h`) | `unlicensed-public-github` | `data/gm/wp23_deep_hunt/karlyamashita-gmlan/` (8 KB) | `GMLAN_CAN_ID.h` (78 lines) + `GMLAN_CAN_ID_V2.h` (21 lines). | Clean GMLAN arbitration ID header reference. | **P2 — Reference** |
| 5 | **Opel / Vauxhall Corsa D** | **C++ CAN Adapter** | https://github.com/adamczykpiotr/CAN_Stereo_Adapter (`fa4468f`) | `unlicensed-public-github` | `data/gm/wp23_deep_hunt/adamczykpiotr-CAN_Stereo_Adapter/` (392 KB) | `CAN_Stereo_Adapter.ino` + 9 `.hpp/.cpp` Corsa D (2006–2014) CAN bus decoder files. | Complements WP22 `corsa-d-swc` with full Corsa D head-unit/CAN framing. | **P2 — Reference** |
| 6 | **Opel Insignia A Facelift (2015)** | **STM32 LIN / SW-CAN** | https://github.com/ufnalski/lin_bus_insignia_lift_climatronic_panel_g431kb (`a366e56`) | `MIT` | `data/gm/wp23_deep_hunt/ufnalski-insignia-climatronic/` (1.3 MB) | 29 `.c/.h` files documenting Insignia A Facelift Climatronic LIN/SW-CAN frames. | First **Opel Insignia A** climate-bus RE reference. | **P2 — Reference** |

### 2.2 Renault / Dacia (`data/renault/wp23_deep_hunt/`, ~26.6 MB)

| # | OEM / Models | Data Type | Source URL & Commit / SHA-256 | License | Local Path & Size | Verified Schema & Counts | Gap Filled | WP23 Action |
|---|---|---|---|---|---|---|---|---|
| 7 | **Renault Master III / Opel Movano B** | **Official OEM Bodybuilder PDF** (`Aufbaurichtlinie`) | https://www.opel-team-niedersachsen.de/media/files/Aufbaurichtlinie_MovanoB_08_2018_Movano_Teil_1-7.pdf (SHA-256 `32432831d5cf439e9066587b423576a2a5518122df257970a95defd51b138c98`) | `oem-manual-local` (public archive, never commit) | `data/renault/wp23_deep_hunt/bodybuilder_pdfs/Aufbaurichtlinie_MovanoB_08_2018_Movano_Teil_1-7.pdf` (21 MB) | Valid `%PDF-1.7`, **449 pages** (`08/2018`, Teile 1–7). Verified **Sec 4.4 CAN-BUS Netzplan**, **Sec 4.10 Option KC6 CAN-Bus Schnittstelle (Ausgänge & Signale, PIN 1 & 5 CAN)**, **Sec 4.11 2-/6-/16-poliger Stecker**, UCH/ABS/ESP wiring. | Official OEM CAN-bus architecture & bodybuilder connector pinout for **Renault Master III** & **Opel Movano B**. | **P0 — Index metadata into `manuals`** (`brand="renault"`, alias `"opel"`, `confidence="oem_manual"`) |
| 8 | **Renault Fluence ZE / Zoe Ph1** | **CAN DBC + 15-Sheet ISO-TP ODS** | https://github.com/rand12345/Zoe-PH1-EV-CAN-data (`6b61436`, pruned 315 MB raw driving logs) | `GPL-3.0` | `data/renault/wp23_deep_hunt/Zoe-PH1-EV-CAN-data/` (172 KB) | `ZE40.dbc` (**3 messages, 9 signals**) + `CANBUS Fluence ZE40.ods` (**15 sheets, 910 rows**: Free Frames + 13 ISO-TP ECUs `LBC 79B/7BB`, `EVC 7E4/7EC`, `LBC2 796/7B6`, `PEB 75A/77E`, `Telematic 7CA/7DA`, `Park Prox 74E/76E`, `AC 744/764`, `Airbag 752/772`, `UCH 745/765`, `UPC 74D/76D`, `ABS 740/760`, `PAS 742/762`, `IP 743/763`, `Battery`). | First structured **Fluence ZE** 13-ECU CAN & ISO-TP table + `ZE40.dbc`. | **P0 — Ingest `ZE40.dbc` + `.ods`** (Python stdlib `zipfile`+`xml.etree`) into `can_messages` & `dids_pids` |
| 9 | **Renault Zoe Ph2 / ZE50** | **CAN Frames & BMS Modes XLSX + Python** | https://github.com/ljames28/Renault-Zoe-PH2-ZE50-Canbus-LBC-Information (`ceeac79`, pruned 340 MB raw logs/datasheets) | `unlicensed-public-github` | `data/renault/wp23_deep_hunt/Renault-Zoe-PH2-ZE50-Canbus-LBC/` (88 KB) | `Can_frames.xlsx` (**2 sheets `CAN0`/`CAN1`, 154 rows**), `BMS Modes.xlsx` (**11 rows**), `example-code.py` (40 KB). | Structured Zoe Ph2 / ZE50 dual-CAN (`CAN0`/`CAN1`) frame map. | **P0 — Ingest `Can_frames.xlsx`** (stdlib `zipfile`+`xml`) into `can_messages` |
| 10 | **Renault E-Tech Hybrid (Clio 5 / Captur / Arkana / Duster 3 / Jogger)** | **BMS 3-Byte DTC CSV + CAN Notes** | https://github.com/JacobsMess/renault-etech-1.2kwh-pack (`dcc27b9`) | `GPL-3.0` | `data/renault/wp23_deep_hunt/renault-etech-1.2kwh-pack/` (332 KB) | `data/captur_bms_dtcs.csv`: **51** E-Tech 1.2 kWh hybrid BMS 3-byte hex DTCs (`1B0016` → `P1B00-16`) + FTB descriptions + CAN frame timing/checksum docs. | Adds **modern Renault/Dacia E-Tech full-hybrid** BMS DTCs & CAN protocol notes. | **P0 — Ingest `captur_bms_dtcs.csv`** into `dtcs` (`brand="renault"`, alias `"dacia"`) |
| 11 | **Renault Twizy** | **German CAN Object Dictionary CSV** | https://github.com/yeongrokgim/twizy-dbc-for-torque-pro (`ee8f9b9`) | `unlicensed-public-github` | `data/renault/wp23_deep_hunt/twizy-dbc-for-torque-pro/` (140 KB) | `Twizy CANBUS Objektverzeichnis - Objekte.csv`: **81 rows** (`ID, Periode, Drv/Chg, Quelle, Objektname, Länge, Byte(s), Bedeutung, Werte, Bestätigt?`). | Clean structured Twizy CAN bus object dictionary. | **P1 — Ingest CSV** into `can_messages` (`brand="renault"`) |
| 12 | **Renault Zoe Gen1/Gen2 & Kangoo ZE** | **BMS CAN C++ Decoders** | https://github.com/dalathegreat/Battery-Emulator (`main`, 3 Renault files) | `GPL-3.0` | `data/renault/wp23_deep_hunt/dalathegreat-renault-batteries/` (56 KB) | `RENAULT-ZOE-GEN1-BATTERY.cpp` (7 CAN IDs), `RENAULT-ZOE-GEN2-BATTERY.cpp` (33 CAN IDs), `RENAULT-KANGOO-BATTERY.cpp` (5 CAN IDs). | Verified live-car BMS CAN ID decoders incl. **Kangoo ZE**. | **P1 — Regex-extract CAN IDs** or mark `reference` |
| 13 | **Renault (Official / Thales)** | **CAN / ISO-TP / UDS Python Framework** | https://github.com/renault/cananalyze (`103533c`) | `LGPL-3.0` | `data/renault/wp23_deep_hunt/renault-cananalyze/` (3.3 MB) | Official Renault/Thales UDS/ISO-TP gateway testing tool + 2 SSTIC 2020 PDFs + gateway calibration JSONs. | Official OEM security/diagnostic protocol reference & cross-test tool. | **P2 — Reference** |
| 14 | **Renault / Dacia (Duster 1/2, Fluence, Megane, Sandero, Logan 2, Arkana, Kaptur)** | **Russian DDT4ALL Coding Guides** | https://github.com/dimoroz772/DDT4ALL (`41968a8`, pruned 9.4 MB `upgrade.lgu`) | `unlicensed-public-github` | `data/renault/wp23_deep_hunt/dimoroz772-DDT4ALL/` (1.5 MB) | 10 Russian `.docx` coding guides (`RD1G`, `RD2G`, `RF`, `RK`, `RM`, `RS`, `Renault_Arkana`, `Renault_Logan_2G`, `Lada_Vesta`). | Model-specific Russian DDT4ALL activation documentation. | **P2 — Reference** |

### 2.3 PSA — Peugeot / Citroën / DS / Opel CMP & EMP2 (`data/stellantis/wp23_deep_hunt/`, ~53.7 MB across Hunter 3 folders)

| # | OEM / Models | Data Type | Source URL & Commit | License | Local Path & Size | Verified Schema & Counts | Gap Filled | WP23 Action |
|---|---|---|---|---|---|---|---|---|
| 15 | **PSA (Peugeot / Citroën / DS — AEE2004/AEE2010)** | **CAN DBCs** (Comfort + Inter-System) | https://github.com/prototux/PSA-CAN-RE-old (`d09c912`) | `LGPL-3.0` | `data/stellantis/wp23_deep_hunt/prototux-PSA-CAN-RE-old/` (780 KB) | `can_confort.dbc`: **66 CAN messages, 40 signals**; `can_is.dbc`: **8 CAN messages, 61 signals** (**74 messages, 101 signals** total). | Directly expands `peugeot` (`43`) and `citroen` (`1`) `can_messages` with standard `.dbc` files! | **P0 — Ingest both `.dbc` files** into `can_messages` (`brand="peugeot"`, aliases `["citroen","ds"]`) |
| 16 | **PSA / Opel (208, 2008, 308, 3008, 508, 5008, Berlingo K9, C3/C4/C5, DS 7, Corsa-e)** | **NAC / CIROCCO / Digital Cluster Telecoding Zone Maps** | https://github.com/ludwig-v/arduino-psa-nac_rcc_cirocco (`d21cc90`, pruned 279 MB binary `Calibrations/` + `.exe`) | `unlicensed-public-github` | `data/stellantis/wp23_deep_hunt/ludwig-v-psa-nac-rcc/` (156 KB) | `Configs/`: **38 plain-text `.nac`/`.cmb` zone maps** (`2100..2131` hex `ZONE=HEX` pairs) across 20+ Peugeot/Citroën/DS/Opel models (incl. `208_P21E`, `308_T9`, `3008`, `508_R8`, `BERLINGO_K9`, `C4_III_C41`, `C5_AIRCROSS`, `DS7`, `CORSA-E`). | Fills **`peugeot`/`citroen`/`ds`/`opel` `proxi_coding = 0`** with verified real-car NAC/CIROCCO UDS `0x22`/`0x2E` zone baselines! | **P0 — Ingest `Configs/**/*.{nac,cmb}`** into `proxi_coding` (`safety_class="write_ref_only"`, `vehicle_verified=0`) |
| 17 | **Citroën Ami / Opel Rocks-e** | **CAN DBC + XLSX** | https://github.com/stwoowts/Citroen-Ami-Opel-Rocks-e-OBD (`8095b29`) | `unlicensed-public-github` | `data/stellantis/wp23_deep_hunt/Citroen-Ami-Opel-Rocks-e-OBD/` (196 KB) | `Ami_Rocks-e.dbc` (**2 messages, 9 signals**) + `Ami,Rocks-e Canbus.xlsx` (**2 sheets `CAN ID`/`Datenbeschreibung`, 187 rows**). | Adds Citroën Ami / Opel Rocks-e CAN database (`citroen` `can_messages=1`). | **P0 — Ingest `.dbc` + `.xlsx`** into `can_messages` |
| 18 | **Citroën Ami / Opel Rocks-e** | **CAN DBC + PCAN `.sym`** | https://github.com/flrahe/AMI-Display (`dfb035c`) | `MIT` | `data/stellantis/wp23_deep_hunt/flrahe-AMI-Display/` (1.7 MB) | `CAN_information/Ami_Rocks-e.dbc` (**7 messages**) + `Ami_Rocks-e.sym` (PCAN symbol file). | Expands Ami / Rocks-e CAN IDs (odometer, OBC, BMS, display). | **P1 — Ingest `.dbc`/`.sym`** into `can_messages` |
| 19 | **Stellantis e-CMP (e-208, e-2008, ë-C4, Corsa-e, Mokka-e, DS 3)** | **e-CMP BMS CAN C++ Decoder** | https://github.com/dalathegreat/Battery-Emulator (`main`, `ECMP-BATTERY.{cpp,h}`) | `GPL-3.0` | `data/stellantis/wp23_deep_hunt/dalathegreat-ecmp-battery/` (100 KB) | `ECMP-BATTERY.cpp` (1,621 lines, **65 CAN message `case 0x...:` handlers** for CATL/e-CMP pack). | Largest open-source **Stellantis e-CMP** CAN ID decoder across Peugeot/Citroën/Opel/DS. | **P1 — Regex-extract 65 CAN IDs** into `can_messages` |
| 20 | **Peugeot 207** | **IPC CAN DBC** | https://github.com/ufnalski/peugeot_207_ipc_barebone (`4119e94`) | `MIT` | `data/stellantis/wp23_deep_hunt/ufnalski-peugeot-207-ipc/` (980 KB) | `Assets/DBC/peugeot_207.dbc`: **4 CAN messages, 6 signals**. | Adds Peugeot 207 IPC `.dbc`. | **P1 — Ingest `.dbc`** into `can_messages` |
| 21 | **PSA (AEE2004 ↔ AEE2010)** | **C++ CAN Structs** | https://github.com/morcibacsi/PSACANBridge (`4e644d9`) | `GPL-3.0` | `data/stellantis/wp23_deep_hunt/morcibacsi-PSACANBridge/` (3.6 MB) | **43** C++ CAN struct headers & converters mapping AEE2004↔AEE2010 frames. | Rich C++ bitfield reference for PSA comfort/body CAN. | **P2 — Reference** |
| 22 | **PSA (AEE2001 VAN / AEE2004 / AEE2010)** | **C++ VAN/CAN/BSI Structs** | https://github.com/morcibacsi/PSAVanCanBridge (`9457425`) | `unlicensed-public-github` | `data/stellantis/wp23_deep_hunt/morcibacsi-PSAVanCanBridge/` (45 MB) | **22** C++ VAN/CAN/BSI struct headers & display/BSI handlers. | Legacy VAN + AEE2004/2010 BSI frame reference. | **P2 — Reference** |
| 23 | **PSA (CAN2004 ↔ CAN2010)** | **Arduino Comfort CAN Adapter** | https://github.com/ludwig-v/arduino-psa-comfort-can-adapter (`b54faf8`) | `GPL-3.0` | `data/stellantis/wp23_deep_hunt/ludwig-v-psa-comfort-can/` (856 KB) | `arduino-psa-comfort-can-adapter.ino` documenting comfort-bus frame IDs & byte translations. | Complements `arduino-psa-diag` with comfort CAN frame mappings. | **P2 — Reference** |
| 24 | **Peugeot 407 / Citroën C4** | **PSA CAN Bus RE Docs** | https://github.com/autowp/autowp.github.io (`c69d613`) | `LGPL-3.0` | `data/stellantis/wp23_deep_hunt/autowp-psa-can/` (392 KB) | `index.html`, `messages/036.txt`, `messages/30D.txt` — PSA comfort/BSI CAN message docs. | Legacy PSA 407/C4 CAN reference. | **P2 — Reference** |

---

## 3. Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source / Query | Channel | Status / Reason | Date |
|---|---|---|---|---|
| **PSA** | `https://github.com/psa-diagbox/diagbox-ecu-programming` | GitHub (`git ls-remote`) | **404 / Repository not found** (indexed by search engine, removed/non-existent). | 2026-12-26 |
| **Opel Astra H** | `https://github.com/alex161rus/Opel-Astra-H` (linked in `awesome-automotive-can-id`) | GitHub (`git clone`) | **404 / Repository not found** (dead upstream link). | 2026-12-26 |
| **Renault Austral & Clio V (`OBDb`)** | `https://github.com/OBDb/Renault-Austral` (`0646f50`), `https://github.com/OBDb/Renault-Clio-V` (`6af1982`) | GitHub (cloned & verified) | **Hollow stubs (`0` commands, `0` signals)** in `signalsets/v3/default.json` — deleted from disk. | 2026-12-26 |
| **Missing `OBDb` Models** | `OBDb/{Peugeot-Rifter,Peugeot-e-2008,Peugeot-2008-e,Citroen-C-Elysee,Citroen-C5,Citroen-C5-Aircross,DS-3,DS-4,Dacia-Jogger,Dacia-Logan,Renault-Fluence,Renault-Kangoo,Renault-Kangoo-E-Tech,Renault-Master,Renault-Arkana,Renault-Taliant,Opel-Mokka}` | GitHub (`git ls-remote`) | **404 / Repository not found** (17 probes confirmed non-existent on 2026-12-26). | 2026-12-26 |
| **Dacia Spring (`iboboc/CanZE`)** | `https://github.com/iboboc/CanZE` (`d8189f4`) | GitHub (cloned & diffed) | **100% duplicate** of existing `data/renault/canze-plus/app/src/main/assets/Spring/` (56/56 files, 18,746/18,746 rows, `0` unique delta) — deleted from disk. | 2026-12-26 |
| **Renault Master / Trafic Official Bodybuilder Portals** | `bbportal.renault-trucks.com`, `pro.renault.com`, `renaultnet.com`, Stellantis `Convertool` / `vauxhall.co.uk` | Official OEM Portals | **Registration / B2B login-gated** (never bypassed). Official **Opel Movano B (= Renault Master III)** 449-page Aufbaurichtlinie PDF was obtained legally from public German archive `opel-team-niedersachsen.de` instead; `vivaro_b`/`combo_d` pages had no Aufbaurichtlinie PDFs. | 2026-12-26 |
| **Renault / PSA / Opel on Gitee** | `site:gitee.com` (`ZH`/`EN` queries for `标致`/`雪铁龙`/`雷诺`/`欧宝` + `dbc`/`uds`/`故障码`) | Gitee | **0 OEM-specific datasets** (only `awesome-canbus` mirrors and generic STM32 AUTOSAR demos). | 2026-12-26 |
| **Renault / PSA / Opel on GitLab** | `gitlab.com/api/v4/projects?search=...` (10 queries) | GitLab API | `renault can/dbc`, `citroen can`, `psa diag`, `dacia can`, `insignia can`, `opel dtc` = **0 hits**; `pyren` = forks of already-local `py_ren/pyren`; `opel can` = already-cloned WP22 `C-X1/CAN_Hacking` + `ajwilson/corsa-d-swc`; `peugeot can` = 2 small Arduino CD-changer sketches (`Loso81/*`, low diagnostic value). | 2026-12-26 |
| **Archive.org** | `archive.org/advancedsearch.php` (`renault master bodywork`, `renault trafic bodybuilder`, `peugeot bsi diagnostic`, `opel gmlan`) | Archive.org API | `0` OEM bodywork/diagnostic PDFs (only 2 snapshots of `awesome-canbus`). | 2026-12-26 |
| **Renault Twizy (`Battery-Emulator`)** | `dalathegreat/Battery-Emulator/.../RENAULT-TWIZY-BATTERY.cpp` | GitHub Raw | **404** (not present; Twizy covered instead by `twizy-dbc-for-torque-pro` 81-row CSV). | 2026-12-26 |

---

## 4. WP23-B Ingestor Specifications

> For the next coding agent. All ingestors use Python stdlib only (`zipfile`, `xml.etree.ElementTree`, `csv`, `re`, `json`), preserve `source`, `license`, `confidence`, and `vehicle_verified: 0`, and never weaken `--mode real` or MCP read-only locks.

1. **`tools/ingestors/wp23_opel_ren_psa_dbc.py` (`.dbc` + `.sym` → `can_messages`)**
   - Parse all 6 new verified `.dbc` files (`Volt_BMS.dbc`, `charger_ampera.dbc`, `ZE40.dbc`, `can_confort.dbc`, `can_is.dbc`, `Ami_Rocks-e.dbc` [both], `peugeot_207.dbc`) — **126 CAN messages, 237+ signals** across `opel`/`gm`, `renault`, `peugeot`, `citroen`.
   - Also parse `Twizy CANBUS Objektverzeichnis - Objekte.csv` (81 rows), `Can_frames.xlsx` (154 rows), `Ami,Rocks-e Canbus.xlsx` (187 rows), and `CANBUS Fluence ZE40.ods` (15 sheets, 910 rows — Free Frames → `can_messages`, 13 ISO-TP ECU sheets → `dids_pids`).
2. **`tools/ingestors/wp23_psa_nac_configs.py` (`Configs/**/*.{nac,cmb}` → `proxi_coding`)**
   - Parse all **38** `.nac`/`.cmb` files under `data/stellantis/wp23_deep_hunt/ludwig-v-psa-nac-rcc/Configs/` (`^([0-9A-Fa-f]{4})=([0-9A-Fa-f]+)$`).
   - Map filename prefix to `brand` (`CORSA-E` → `opel`; `C3/C4/C5/BERLINGO` → `citroen`; `DS7` → `ds`; `208/2008/308/3008/508/5008` → `peugeot`) and store with `safety_class="write_ref_only"`, `confidence="community_vehicle_dump"`, `vehicle_verified=0`.
3. **`tools/ingestors/wp23_renault_etech_dtcs.py` (`captur_bms_dtcs.csv` → `dtcs`)**
   - Ingest **51** E-Tech 1.2 kWh hybrid BMS DTCs (`brand="renault"`, alias `"dacia"`, `license="GPL-3.0"`, `vehicle_verified=0`).
4. **Manuals & Reference Registration (`tools/data_inventory.py` / `tools/build_unified_sqlite.py`)**
   - Index `data/renault/wp23_deep_hunt/bodybuilder_pdfs/Aufbaurichtlinie_MovanoB_08_2018_Movano_Teil_1-7.pdf` into `manuals` (`brand="renault"`, alias `"opel"`, `confidence="oem_manual"`, `vehicle_verified=0`).
   - Optionally regex-extract CAN IDs from `ECMP-BATTERY.cpp` (65 IDs), `RENAULT-*-BATTERY.cpp` (45 IDs), and `Forbes-OpenHaldex-C6/src/CAN/CANID.h` (334 `#define`s); mark remaining C++/Arduino/DOCX repos as `reference` so `python3 -B tools/data_inventory.py --strict` and `python3 -B tools/sync_data.py --strict` stay 100% green (`skipped=0, unaccounted=0`).
   - **Bonus Phase 1 local gap:** Consider expanding the existing `canze-plus` ingestor to index the remaining ~15.7k Dacia Spring `*_Fields.csv` rows already on disk under `data/renault/canze-plus/app/src/main/assets/Spring/`.
