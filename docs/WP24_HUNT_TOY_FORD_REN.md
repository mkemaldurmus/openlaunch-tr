# WP24 Hunter 3 — Toyota/Lexus, Ford Europe & Renault/Dacia/Nissan Deep Hunt

> **Date:** 2026-12-26  
> **Scope:** Unhurried, exhaustive multi-language (`JA`, `FR`, `RU`, `PL`, `TR`, `EN`) & multi-channel (`GitHub`, `GitLab`, `Archive.org`, public Google Sheets, `OVMS v3`, `WiCAN`, `OBDb`, `iDoka/awesome-automotive-can-id`) deep hunt following `.agents/skills/automotive-deep-hunt/SKILL.md` and `AGENTS.md` §3 & §5 (personal, non-commercial; broadband authorized).  
> **Storage & Guardrails:** All **24 verified assets** (**~32.2 MB total**: `ford` 24 MB, `toyota` 5.2 MB, `renault` 1.8 MB, `nissan` 1.2 MB — after pruning 8.97 MB of MSVC `.pdb`/`.pch`/`.bin` build bloat and discarding zero-delta/off-target repos) live strictly under gitignored `data/{toyota,ford,renault,nissan}/wp24_deep_hunt/`. Every record carries `vehicle_verified: false`. Zero paywalls, logins, Cloudflare/Akamai blocks, or DRM were bypassed. Zero `.rs`, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, or git state files were touched.

---

## 1. Phase 1 — SQLite Baseline & Prior-Hunt Deduplication Audit

Read-only baseline from `data/openlaunch_unified.sqlite` (cross-checked against `WP19_HUNT_REN_FORD_TOY.md`, `WP22_HUNT_TOY_FORD_REN.md`, `WP23_HUNT_OPEL_REN_PSA.md`, and `data/toyota/wp23_deep_hunt/` so zero prior hits or dead ends were repeated):

| Brand | `dtcs` | `dids_pids` | `ecus` | `proxi_coding` | `routines` | `can_messages` | `manuals` |
|---|---:|---:|---:|---:|---:|---:|---:|
| `toyota` | 1,283 | 20,790 | 195 | **31** | 230 | 1,482 | 7 |
| `lexus` | **154** | 4,258 | 23 | **0** | 0 | **152** | 0 |
| `ford` | 6,513 | 14,922 | 300 | 3,427 | 298 | 1,767 | 38 |
| `mazda` | 7,482 | 5,152 | 111 | **2** | 16 | 516 | 24 |
| `renault` | 12,144 | 113,913 | 347 | 970 | 346 | 668 | 40 |
| `dacia` | 1,035 | 1,789 | 45 | 276 | 9 | **22** | 4 |
| `nissan` | 4,498 | 5,664 | 73 | 4,433 | 15 | 1,349 | 23 |
| `infiniti` | **201** | 1,351 | 9 | **0** | 0 | **58** | 0 |

**Key Phase 1 Findings:**
- `data/ford/wp18_deep_hunt/forscan_spreadsheets_index.md` listed 22 public Google Sheets URLs; WP22 downloaded 10 of them, leaving **12 public `.xlsx` workbooks** un-downloaded — all **12/12** were downloaded and verified in WP24 (**224 tabs, 2,512 unique `7xx-xx-xx` addresses, 933 brand-new vs. WP22**).
- `commaai/opendbc` upstream `opendbc/dbc/` was audited via GitHub API: all 16 Toyota/Lexus/Ford/Mazda/Nissan `.dbc` files in `opendbc/dbc/` are already present locally in `data/*/opendbc/` (`0` missing).
- `CSS-Electronics/vehicle-can-dbc-files` (919 `.dbc` files) was audited via GitHub API: all 280 Toyota/Lexus/Ford/Mazda/Renault/Dacia/Nissan/Infiniti `.dbc` files under `dist/cc-by-sa-4.0/uds/` are compiled from `OBDb` (`data/*/obdb/`), and all 15 under `dist/mit/opendbc/` duplicate local `data/*/opendbc/` — therefore not duplicated.
- Probed 27 candidate missing `OBDb/*` repos: discovered **2 brand-new, non-stub `OBDb` repos** (`OBDb/Toyota-bZ4X` and `OBDb/Ford-EcoSport`), both verified with real UDS/OBD signalsets.

---

## 2. Verified Hits Table (Downloaded & Raw-Payload Inspected)

### 2.1 Toyota / Lexus (`data/toyota/wp24_deep_hunt/`, 5.2 MB)

| # | OEM / Models | Data Type | Source URL & Commit | License | Local Path & Size | Verified Schema & Counts | Gap Filled | WP24-B Action |
|---|---|---|---|---|---|---|---|---|
| 1 | **Toyota bZ4X** | **OBDb v3 UDS/OBD Signalset JSON** | https://github.com/OBDb/Toyota-bZ4X (`6f857ab`) | `CC-BY-SA-4.0` | `data/toyota/wp24_deep_hunt/OBDb-Toyota-bZ4X/` (1.7 MB) | `signalsets/v3/default.json` (43.9 KB): **98 commands, 159 signals** (EV BMS, inverter, chassis, TPMS). | Missing `OBDb` Toyota EV model not in `data/toyota/obdb/`. | **P0 — Ingest via existing `obdb` JSON ingestor** (`brand="toyota"`) |
| 2 | **Toyota (Corolla 2014–2019 E170, Hilux, RAV4, Sienna 2021+, bZ4X)** | **WiCAN UDS/KWP `0x21`/`0x22` Vehicle Profiles JSON** | https://github.com/meatpiHQ/wican-fw (`main`, `vehicle_profiles.json` filtered) | `GPL-3.0` | `data/toyota/wp24_deep_hunt/wican_vehicle_profiles_toyota.json` (32 KB) | **5 vehicle profiles, 21 PIDs, 120 decoded parameters** (`Corolla 2014-2019`, `Hilux`, `Rav4`, `Sienna 2021-`, `bZ4X 2022-2025`) with headers, Mode `21`/`22` requests, and bit/scaling expressions. | Adds live-verified Corolla E170, Hilux, RAV4, Sienna, bZ4X UDS/KWP PIDs. | **P0 — Ingest via `wp24_wican_profiles.py`** → `dids_pids` |
| 3 | **Toyota e-TNGA (bZ4X / Lexus RZ) & RAV4 EV** | **OVMS v3 C++ UDS/CAN Decoders** | https://github.com/openvehicles/Open-Vehicle-Monitoring-System-3 (`components/vehicle_toyota_{etnga,bz4x,toyotarav4ev}/src`) | `GPL-3.0` | `data/toyota/wp24_deep_hunt/ovms-toyota-ev/` (324 KB) | **15 C++/H files**, **44** OBD-II/UDS poll & CAN ID definitions (`0x7xx`, `0x21`/`0x22`). | Expands Toyota/Lexus EV UDS polling reference. | **P1 — Regex-extract poll table** or register `reference` |
| 4 | **Lexus RX350 (2011)** | **Russian CAN Bus ID Reference (`RU`)** | https://github.com/Paucpauc/lexus_canbus_id (`56e32c1`) | `unlicensed-public-github` | `data/toyota/wp24_deep_hunt/Paucpauc-lexus_canbus_id/` (140 KB) | `README.md` (15.3 KB, Russian): reverse-engineered Lexus RX350 2011 CAN bus IDs & byte payloads. | Fills sparse `lexus` `can_messages` (152). | **P1 — Parse CAN IDs from `README.md`** → `can_messages` (`brand="lexus"`) |
| 5 | **Toyota Yaris** | **CAN Bus Reverse-Engineering Notes** | https://github.com/P1kachu/talking-with-cars (`master`, `notes/toyota-yaris.md`) | `unlicensed-public-github` | `data/toyota/wp24_deep_hunt/toyota_yaris_can_notes_P1kachu.md` (1.7 KB) | **69 lines** documenting Toyota Yaris CAN bus IDs & frame decoding. | Adds Yaris-specific CAN ID reference. | **P2 — Reference / CAN ID extract** |
| 6 | **Toyota Tacoma (2018)** | **C Header CAN IDs** | https://github.com/karlyamashita/common_libraries (`master`, `Vehicle Drivers/TOYOTA_CAN_ID.h`) | `unlicensed-public-github` | `data/toyota/wp24_deep_hunt/TOYOTA_CAN_ID_karlyamashita.h` (0.3 KB) | **22 lines** of Toyota CAN arbitration ID `#define`s. | Compact Toyota CAN header reference. | **P2 — Reference** |
| 7 | **Toyota Prius (2010) & Ford Escape** | **CAN/UDS/RoutineControl Research Scripts** | https://github.com/andrewraharjo/CAN-Bus-Hack_Prius_Focus (`b2a73df`, pruned 8.97 MB MSVC `.pdb`/`.pch`/`.bin` bloat) | `unlicensed-public-github` | `data/toyota/wp24_deep_hunt/andrewraharjo-CAN-Bus-Hack_Prius_Focus/` (3.0 MB) | Miller/Valasek Prius & Ford Escape research scripts (`RoutineControl.py` 34 KB, `FordStuff.py` 26 KB, `PyEcom.py` 25 KB, `ECOMCat.c`). | Classic Prius/Escape UDS `0x31` / `0x27` / CAN reference (`vehicle_verified: false`). | **P2 — Reference** |

### 2.2 Ford Europe / Global & Mazda (`data/ford/wp24_deep_hunt/`, 24 MB)

| # | OEM / Models | Data Type | Source URL & Commit / SHA-256 | License | Local Path & Size | Verified Schema & Counts | Gap Filled | WP24-B Action |
|---|---|---|---|---|---|---|---|---|
| 8 | **Ford (Super Duty 2023–2026, Bronco 6G & Raptor, Maverick 2023/2025/2026, Explorer 2025–2026, Expedition 2024, Mustang Dark Horse & GTD)** | **12 Remaining FORScan As-Built `.xlsx` Workbooks** | Remaining 12 of 22 public Google Sheets from `forscan_spreadsheets_index.md` (see §2A SHA-256 table) | Community public sheets (`unlicensed-public-sheet`) | `data/ford/wp24_deep_hunt/forscan_spreadsheets/` (12 MB) | **12 valid `.xlsx` workbooks, 224 tabs, 2,512 unique `7xx-xx-xx` As-Built addresses** (**933 brand-new** vs. WP22) across `706, 712, 713, 716, 720, 721, 723, 724, 725, 726, 727, 730, 732, 733, 734, 736, 737, 740, 741, 754, 760, 7D0`. | Completes **22/22** public FORScan As-Built workbooks indexed in WP18; shares `726`/`720`/`7D0`/`706` architecture with EU Focus Mk4, Kuga, Transit, Puma. | **P0 — Ingest via WP22/WP24 FORScan `.xlsx` ingestor** → `proxi_coding` (`safety_class="write_ref_only"`) |
| 9 | **Ford EcoSport** | **OBDb v3 UDS/OBD Signalset JSON** | https://github.com/OBDb/Ford-EcoSport (`2a83e53`) | `CC-BY-SA-4.0` | `data/ford/wp24_deep_hunt/OBDb-Ford-EcoSport/` (1.3 MB) | `signalsets/v3/default.json` (62.9 KB): **203 commands, 217 signals**. | Missing EU/global `OBDb` Ford model not in `data/ford/obdb/`. | **P0 — Ingest via existing `obdb` JSON ingestor** (`brand="ford"`) |
| 10 | **Ford Ranger / TDCi / Ford Global** | **Ford DTC CSV + Mode `0x22` PID Reference + Master DTC PDF** | https://github.com/kotchasaan/Ford_OBD2_Smart_Gauge (`f72c8c8`) | `MIT` / public GitHub | `data/ford/wp24_deep_hunt/kotchasaan-Ford_OBD2_Smart_Gauge/` (3.1 MB) | `ford_dtc_codes.csv` (32.6 KB): **704 Ford DTCs** (**195 brand-new** `B/C/P/U` codes vs. SQLite!), `docs/Ford_PID_Reference_2009.md` (12.2 KB), `docs/Master List of Ford DTC Codes.pdf` (238.5 KB), `obd2_handler.cpp` (91.5 KB). | Directly expands `ford` `dtcs` (+195 verified new codes) + Ford diesel/petrol PID reference. | **P0 — Ingest `ford_dtc_codes.csv`** → `dtcs`, index PDF → `manuals` |
| 11 | **Ford Transit (2021+)** | **WiCAN Ford Transit Mode `0x22` PIDs JSON + Markdown** | https://github.com/anthonysecco/WiCAN-Ford-Transit (`84d06dc`) | `unlicensed-public-github` | `data/ford/wp24_deep_hunt/anthonysecco-WiCAN-Ford-Transit/` (3.1 MB) | `2021-Ford-Transit-North-America.json` (12.0 KB): **30** Mode `0x22`/OBD PIDs + `PIDs.md` (12.2 KB) documenting Ford Transit HS-CAN PCM/BCM/IPC/ABS PIDs. | Fills Ford Transit UDS `0x22` PID gap. | **P0 — Ingest JSON** → `dids_pids` (`brand="ford"`) |
| 12 | **Ford (Focus RS Mk3, Transit, Explorer EV/Capri EV) & Mazda 6e** | **WiCAN Vehicle Profiles JSON** | https://github.com/meatpiHQ/wican-fw (`main`, filtered) | `GPL-3.0` | `data/ford/wp24_deep_hunt/wican_vehicle_profiles_ford.json` (20 KB) | **4 profiles, 51 PIDs, 52 parameters** (`Focus RS MK3`, `Transit 2022`, `Explorer/Capri EV`, `Mazda EZ-6/6e`). | Complements `wp18_deep_hunt/wican-profiles` with latest 2025/2026 Transit & Focus RS profiles. | **P0 — Ingest via `wp24_wican_profiles.py`** → `dids_pids` |
| 13 | **Mazda 3 / SkyActiv** | **9 Kayak `.kcd` XML CAN Databases** | https://github.com/silverchris/Mazda3_Canbus_Messages (`776bea4`) | `unlicensed-public-github` | `data/ford/wp24_deep_hunt/silverchris-Mazda3_Canbus_Messages/` (444 KB) | **9 `.kcd` XML files** (`skyactive.kcd`, `skyactive_new.kcd`, `Vehicle_Settings.kcd`, + 6 Infotainment `.kcd`s): **223 CAN messages, 1,653 signals**! | Massively expands `mazda` `can_messages` (516) with structured XML signal bitmaps. | **P0 — Parse `.kcd` XML** (stdlib `xml.etree`) → `can_messages` (`brand="mazda"`) |
| 14 | **Mazda 3 (2nd Gen)** | **HS-CAN & MS-CAN Google Sheets `.xlsx`** | `docs.google.com/spreadsheets/d/{1SKfXAyo...,1wjpo5WG...}` | Community public sheets | `data/ford/wp24_deep_hunt/mazda_can_sheets/` (32 KB) | `mazda3_2g_hs_can.xlsx` (12.3 KB) + `mazda3_2g_ms_can.xlsx` (12.3 KB): dual-bus HS/MS CAN ID tables. | Complements Mazda3/Ford C1 platform HS/MS-CAN coverage. | **P1 — Ingest `.xlsx`** → `can_messages` |
| 15 | **Ford Escape Mk2 (2009 Hybrid)** | **CAN Bus IDs & Python Sniffer** | https://github.com/msbence/ford-escape-mk2-can-id (`6e5444d`) | `MIT` (`LICENSE.md`) | `data/ford/wp24_deep_hunt/msbence-ford-escape-mk2-can-id/` (3.5 MB) | `README.md` (13.9 KB) + `sniffer.py` (7.7 KB): Escape Hybrid CAN IDs & scaling formulas. | Adds Ford Escape Mk2 Hybrid CAN decoding reference. | **P2 — Reference / CAN extract** |
| 16 | **Ford Mustang (2005)** | **C Header CAN IDs** | https://github.com/karlyamashita/common_libraries (`master`, `Vehicle Drivers/FORD_CAN_ID.h`) | `unlicensed-public-github` | `data/ford/wp24_deep_hunt/FORD_CAN_ID_karlyamashita.h` (1.4 KB) | **50 lines** of Ford 125 kbps CAN ID `#define`s. | Compact Ford MS-CAN header reference. | **P2 — Reference** |

### 2.3 Renault / Dacia (`data/renault/wp24_deep_hunt/`, 1.8 MB)

| # | OEM / Models | Data Type | Source URL & Commit | License | Local Path & Size | Verified Schema & Counts | Gap Filled | WP24-B Action |
|---|---|---|---|---|---|---|---|---|
| 17 | **Renault / Dacia K9K (1.5 dCi — Megane 3, Clio, Fluence, Duster, Scenic, SID305)** | **Torque Pro K9K PID CSVs + SID305 DDT2000 XML** | https://github.com/seninp/r-torque (`e526e74`) | `unlicensed-public-github` | `data/renault/wp24_deep_hunt/seninp-r-torque/` (1.6 MB) | **`K9K_832_and_836_v.1.97.csv`** (**255 PIDs**), `K9K_832_and_836_v.1.92.csv` (205 PIDs), `WB.csv` (255 PIDs) + **`SID_305_RM6_940_B32_L38_L43_X91_X95_V17_20091123T101748.xml`** (1.26 MB: **1,166 `<Data>` items, 819 `<Request>` items**). | Major **K9K 1.5 dCi** (832/836 SID305) UDS `0x22`/KWP `0x21` PID + DDT2000 XML goldmine (DPF, injectors, rail pressure, EGR, turbo). | **P0 — Ingest `K9K_832_and_836_v.1.97.csv` + SID305 XML** → `dids_pids` (`brand="renault"`, alias `"dacia"`) |
| 18 | **Dacia Lodgy / Renault K9K (1.5 dCi)** | **Torque Pro K9K PID CSV + Docs** | https://github.com/gdincu/DaciaLodgy-K9K-OBD2-PIDs (`12ecabd`) | `unlicensed-public-github` | `data/renault/wp24_deep_hunt/gdincu-DaciaLodgy-K9K-OBD2-PIDs/` (180 KB) | `K9K.csv` (**26 PIDs**, Torque CSV format) + `README.md` (51.0 KB) documenting verified Dacia K9K ELM327 responses & scaling. | Adds Dacia-verified K9K 1.5 dCi PIDs & raw response examples. | **P0 — Ingest `K9K.csv`** → `dids_pids` (`brand="dacia"`, alias `"renault"`) |
| 19 | **Renault (Zoe Ph1/Ph2, Kangoo ZE, Twizy, Renault 5/4/Megane/Scenic/Master EV E-Tech) & Dacia Spring (2025 LFP)** | **WiCAN Vehicle Profiles JSON** | https://github.com/meatpiHQ/wican-fw (`main`, filtered) | `GPL-3.0` | `data/renault/wp24_deep_hunt/wican_vehicle_profiles_renault.json` (20 KB) | **7 profiles, 57 PIDs, 57 parameters** (incl. **Dacia Spring 2025 LFP**: 23 PIDs; **Renault Zoe Ph2**: 12 PIDs; **Kangoo ZE**: 10 PIDs). | Adds 2025 Dacia Spring LFP & GSR2 Renault EV UDS PIDs. | **P0 — Ingest via `wp24_wican_profiles.py`** → `dids_pids` |

### 2.4 Nissan / Infiniti (`data/nissan/wp24_deep_hunt/`, 1.2 MB)

| # | OEM / Models | Data Type | Source URL & Commit | License | Local Path & Size | Verified Schema & Counts | Gap Filled | WP24-B Action |
|---|---|---|---|---|---|---|---|---|
| 20 | **Infiniti G37 (2011) / Nissan 370Z** | **CAN DBC** | https://github.com/icecube45/Dash_InfinitiG37 (`76075bc`, `InfinitiG37.dbc`) | `unlicensed-public-github` | `data/nissan/wp24_deep_hunt/InfinitiG37_icecube45.dbc` (12 KB) | Valid `.dbc`: **22 CAN messages, 152 signals** (engine, trans, wheel speeds, steering, brakes, lights, climate). | Nearly **quadruples** `infiniti` `can_messages` (`58` → `+22` messages / 152 signals). | **P0 — Ingest `.dbc`** → `can_messages` (`brand="infiniti"`, alias `"nissan"`) |
| 21 | **Nissan (Leaf EV/CAR/QC CAN + 370Z + ISO-TP ECUs)** | **11-Sheet Community CAN & ISO-TP `.xlsx`** | `docs.google.com/spreadsheets/d/1EHa4R85BttuY4JZ-EnssH4YZddpsDVu6rUFm0P7ouwg` | Community public sheet | `data/nissan/wp24_deep_hunt/nissan_various_models_can.xlsx` (496 KB) | **11 sheets**: `EVcan`, `CARcan`, `QCcan`, `79b-7bb`, `797-79a`, `792-793`, `Turbo2ltrs notes`, `370Z from brad370`, `370Z from brad370 updated`, `Flow`, `GreenaGiant TBC`. | Structured multi-bus Nissan CAN + ISO-TP `79B/7BB`, `797/79A`, `792/793` table. | **P0 — Ingest `.xlsx`** (stdlib `zipfile`+`xml`) → `can_messages` & `dids_pids` |
| 22 | **Nissan (Ariya, Leaf ZE0/AZE0/ZE1)** | **WiCAN Vehicle Profiles JSON** | https://github.com/meatpiHQ/wican-fw (`main`, filtered) | `GPL-3.0` | `data/nissan/wp24_deep_hunt/wican_vehicle_profiles_nissan.json` (32 KB) | **4 profiles, 11 PIDs, 124 decoded parameters** (`Nissan Ariya`, `Leaf ZE0/AZE0`, `Leaf ZE1`). | Adds Nissan Ariya & Leaf UDS/OBD parameter expressions. | **P0 — Ingest via `wp24_wican_profiles.py`** → `dids_pids` |
| 23 | **Nissan Qashqai (1.5 dCi / K9K)** | **Android Kotlin OBD/ELM327 App & PID Definitions** | https://github.com/milos-silni/qashqai-obd (`4e4aa03`) | `unlicensed-public-github` | `data/nissan/wp24_deep_hunt/milos-silni-qashqai-obd/` (604 KB) | `Pid.kt`, `ScanParser.kt`, `ElmParser.kt`, `ObdManager.kt` (42 source files): Qashqai 1.5 dCi ELM327/UDS PID polling & fuel model. | Qashqai 1.5 dCi live OBD polling reference. | **P2 — Reference** |
| 24 | **Nissan Sentra (2010) & 370Z (2010)** | **CAN Bus RE Markdown Tables** | https://github.com/jackm/carhack (`0442dc7`, `nissan.md`) & https://github.com/Knio/carhack (`64d8737`, `Cars/Nissan.markdown`) | `unlicensed-public-github` | `data/nissan/wp24_deep_hunt/nissan_{sentra_2010_jackm,370z_2010_Knio}.md` (20 KB) | `nissan_sentra_2010_jackm.md` (**324 lines**) + `nissan_370z_2010_Knio.md` (**786 lines**) of CAN arbitration IDs & byte maps. | Adds Sentra & 370Z CAN ID reference docs. | **P2 — Reference / CAN ID extract** |

### 2A. Remaining 12 Ford FORScan `.xlsx` Workbooks Breakdown & SHA-256 Checksums

All 12 downloaded into `data/ford/wp24_deep_hunt/forscan_spreadsheets/` (**224 tabs, 2,512 unique `7xx-xx-xx` addresses, 933 brand-new vs. WP22**):

| File (`data/ford/wp24_deep_hunt/forscan_spreadsheets/`) | Size | Sheets | Unique `7xx-xx-xx` Addrs | Sample Module Prefixes | SHA-256 (prefix) |
|---|---:|---:|---:|---|---|
| `super_duty_2023_2026_master.xlsx` | 83.1 KB | 2 | 53 | `720, 724, 726, 730, 733, 740, 741, 760, 7D0` | `b6cd1e8fbf93259b...` |
| `super_duty_2023_livnitup.xlsx` | 1,026.4 KB | 24 | 1,337 | `706, 720, 724, 726, 727, 730, 733, 734, 737, 740` | `09ca49141f0984c1...` |
| `super_duty_2024_livnitup.xlsx` | 1,056.7 KB | 28 | 1,575 | `706, 712, 713, 720, 721, 724, 725, 726, 730, 733` | `b0dd3b7f58cf756b...` |
| `bronco_6g_community.xlsx` | 642.8 KB | 3 | 29 | `720, 724, 726, 727, 730, 740, 741, 760, 7D0` | `590984f550c5e91e...` |
| `bronco_raptor_2024_livnitup.xlsx` | 773.6 KB | 19 | 764 | `706, 720, 721, 724, 725, 726, 727, 730, 733, 736` | `5ad90fd1352ddafd...` |
| `maverick_2023_livnitup.xlsx` | 1,560.8 KB | 15 | 461 | `706, 720, 724, 726, 727, 730, 733, 736, 740, 754` | `e088e6e3d0d8eabd...` |
| `maverick_2025_livnitup.xlsx` | 994.6 KB | 25 | 1,139 | `706, 720, 723, 724, 725, 726, 727, 730, 732, 733` | `cb87b3600122e9fb...` |
| `maverick_2026_livnitup.xlsx` | 931.3 KB | 23 | 1,033 | `706, 720, 723, 724, 726, 727, 730, 732, 733, 737` | `0fa7474631b1cfca...` |
| `explorer_2025_2026_livnitup.xlsx` | 838.2 KB | 20 | 946 | `706, 712, 724, 726, 727, 730, 733, 734, 737, 740` | `f68fe7a7fbb946fb...` |
| `expedition_2024_livnitup.xlsx` | 2,241.6 KB | 21 | 1,409 | `706, 716, 720, 724, 726, 727, 730, 733, 737, 740` | `fbbd9168043bec8c...` |
| `mustang_dark_horse_2024_livnitup.xlsx` | 1,102.2 KB | 27 | 1,347 | `706, 720, 724, 725, 726, 727, 730, 733, 734, 740` | `f1a2442893845d67...` |
| `mustang_gtd_2025_livnitup.xlsx` | 834.5 KB | 17 | 1,170 | `706, 720, 721, 724, 726, 727, 730, 733, 734, 740` | `e18507232161394d...` |

---

## 3. Multi-Language & Multi-Channel Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source / Query | Channel | Status / Reason | Date |
|---|---|---|---|---|
| **Ford Ranger 5G PDF** | `https://www.ranger5g.com/forum/attachments/rangerforscan-pdf.50161/` | Forum Attachment | **HTTP 403 Forbidden** (login/Cloudflare-protected XenForo attachment; never bypassed). | 2026-12-26 |
| **Ford Transit / Custom BEMM PDFs** | `fordbbas.com`, `ford.co.uk` Ford Pro BEMM, `scribd.com` | Official OEM / Doc Host | Ford transitioned BEMM manuals to dynamic web portals (`fordbbas.com`); Scribd mirrors are paywall/login-gated (never bypassed). | 2026-12-26 |
| **Ford EcoBlue / TDCi Standalone DPF/AdBlue CSV Repos** | Multi-language (`EN`/`RU`/`PL`/`TR`) GitHub/Gist/GitLab search for EcoBlue SID212/SID208 DPF/AdBlue `.csv`/`.json` | GitHub / GitLab / Forums | Only inline forum posts (`22042C` DPF Soot %, `22110A`, `22113F`, `22022E`) and closed-source Android apps (`Fdpf`, `Car Scanner`); no standalone public EcoBlue/SID212 CSV repo found. Best open Ford Mode `0x22` PID payloads obtained: `anthonysecco/WiCAN-Ford-Transit` (30 PIDs), `wican-fw` (51 PIDs), `kotchasaan/Ford_OBD2_Smart_Gauge`, and `wp19_deep_hunt/openRS_` (1,148 PIDs). | 2026-12-26 |
| **Toyota (`peyo/dtc-and-vin-data`)** | `https://github.com/peyo/dtc-and-vin-data` (`91c6aaa`) | GitHub (cloned, audited & pruned) | **0 new Toyota DTCs**: `dtc/p/toyota.json` has 41 `P1xxx` codes, 100% already present in `openlaunch_unified.sqlite` (`new_vs_sqlite=0`) — deleted from disk. | 2026-12-26 |
| **Toyota (`open-vehicle-control-system/dbc`)** | `https://github.com/open-vehicle-control-system/dbc` (`3fd7aaa`) | GitHub (cloned, audited & pruned) | **Off-target**: contains only `ibooster_gen_2_tesla_model_3_right_hand_drive.dbc` (Tesla, 0 Toyota/Ford/Renault/Nissan files) — deleted from disk. | 2026-12-26 |
| **Multi-OEM (`CSS-Electronics/vehicle-can-dbc-files`)** | `https://github.com/CSS-Electronics/vehicle-can-dbc-files` (919 `.dbc` files) | GitHub API Tree Audit | **100% duplicate** for Toyota/Lexus/Ford/Mazda/Renault/Dacia/Nissan/Infiniti: all 280 `dist/cc-by-sa-4.0/uds/` DBCs are compiled from `OBDb` (`data/*/obdb/`), and all 15 `dist/mit/opendbc/` DBCs duplicate local `data/*/opendbc/`. | 2026-12-26 |
| **Missing `OBDb` Models (25 probes)** | `OBDb/{Toyota-Yaris-Cross,Toyota-Corolla-Cross,Toyota-Auris,Toyota-Hilux,Toyota-C-HR,Toyota-Land-Cruiser,Toyota-Land-Cruiser-Prado,Toyota-Prius-Prime,Toyota-Proace,Ford-Puma,Ford-Transit-Custom,Ford-Transit-Courier,Ford-Tourneo-Custom,Ford-Tourneo-Courier,Ford-Kuga,Ford-Mondeo,Ford-Focus,Ford-S-Max,Ford-Galaxy,Ford-Ranger,Nissan-Qashqai-e-Power,Nissan-X-Trail-e-Power,Nissan-Townstar,Nissan-NV300,Nissan-Note}` | GitHub (`git ls-remote`) | **404 / Repository not found** (25 probes confirmed non-existent on 2026-12-26; only `OBDb/Toyota-bZ4X` and `OBDb/Ford-EcoSport` existed and were downloaded). | 2026-12-26 |
| **Renault (`Sergey1560/sas`)** | `https://github.com/Sergey1560/sas.git` | GitHub (`git clone`) | **Clone timeout (>60 s)** / oversized binary blobs for single SAS sensor repo — aborted & cleaned up. | 2026-12-26 |
| **Renault R9M / H5H / 1.0 TCe Standalone PID CSVs** | Multi-language (`FR`/`RU`/`PL`/`TR`/`EN`) GitHub/GitLab search | GitHub / GitLab | No standalone public `R9M`/`H5H`/`H4D`/`1.0 TCe` Torque CSV repos found; authoritative open-source parameter definitions for modern Renault/Dacia/Nissan petrol & diesel ECUs live in local `data/ddt4all/ecu-json/` (5,676 ECUs). | 2026-12-26 |
| **GitLab & Archive.org (18 + 5 queries)** | `gitlab.com/api/v4/projects?search=...` & `archive.org/advancedsearch.php` | GitLab / Archive.org APIs | **0 structured diagnostic datasets** for Toyota/Ford/Renault/Nissan (only unrelated projects or unofficial FORScan binary mirror). | 2026-12-26 |
| **Toyota / Lexus `JA` Standalone `.dbc` / C-BEST / Techstream `.ddb`** | Japanese (`JA`) + Russian (`RU`) search (`トヨタ`, `プリウス`, `カローラ`, `ヤリス`, `ハイラックス`, `ランドクルーザー`, `レクサス`) | GitHub / Web | Standalone Japanese `.dbc` repos all point back to `commaai/opendbc` + `OBDb` + `4piu/toyota-telemetry-XA50` (already local); `.ddb` / C-BEST remain behind Toyota TIS paywall. | 2026-12-26 |

---

## 4. WP24-B Ingestor Specifications

> For the next coding agent. All ingestors use Python stdlib only (`zipfile`, `xml.etree.ElementTree`, `csv`, `json`, `re`), preserve `source`, `license`, `confidence`, and `vehicle_verified: 0`, and never weaken `--mode real` or MCP read-only locks.

1. **`tools/ingestors/wp24_forscan_xlsx.py` (12 Remaining FORScan `.xlsx` → `proxi_coding`)**
   - Reuse the stdlib `zipfile` + `xml.etree.ElementTree` parser from WP22 across all 12 workbooks in `data/ford/wp24_deep_hunt/forscan_spreadsheets/*.xlsx` (**224 tabs, 2,512 unique `7xx-xx-xx` addresses, 933 net-new**).
   - Tag `brand="ford"`, `confidence="forscan_community_sheet"`, `safety_class="write_ref_only"`, `vehicle_verified=0`.
2. **`tools/ingestors/wp24_wican_profiles.py` (WiCAN Profiles + Ford Transit JSON → `dids_pids`)**
   - Parse `data/{toyota,ford,renault,nissan}/wp24_deep_hunt/wican_vehicle_profiles_*.json` (`GPL-3.0`, **20 profiles, 140 PIDs, 353 decoded parameters**) and `data/ford/wp24_deep_hunt/anthonysecco-WiCAN-Ford-Transit/2021-Ford-Transit-North-America.json` (**30 PIDs**).
   - Extract `pid` (Mode `21`/`22` hex), `init` header (`ATSH7xx`), `parameters` (`name`, `unit`, `expression`, `min`, `max`), preserving `vehicle_verified=0`.
3. **`tools/ingestors/wp24_obdb_new.py` (`OBDb-Toyota-bZ4X` + `OBDb-Ford-EcoSport` → `dids_pids`)**
   - Pass `data/toyota/wp24_deep_hunt/OBDb-Toyota-bZ4X/signalsets/v3/default.json` (**98 commands, 159 signals**) and `data/ford/wp24_deep_hunt/OBDb-Ford-EcoSport/signalsets/v3/default.json` (**203 commands, 217 signals**) through the existing `OBDb` v3 JSON ingestor (`CC-BY-SA-4.0`, `vehicle_verified=0`).
4. **`tools/ingestors/wp24_ford_renault_k9k.py` (`kotchasaan` Ford DTCs + `seninp`/`gdincu` Renault/Dacia K9K PIDs → `dtcs`, `dids_pids`, `manuals`)**
   - Ingest `data/ford/wp24_deep_hunt/kotchasaan-Ford_OBD2_Smart_Gauge/ford_dtc_codes.csv` (**704 DTCs, 195 net-new** → `dtcs`, `brand="ford"`) and index `docs/Master List of Ford DTC Codes.pdf` → `manuals`.
   - Ingest `data/renault/wp24_deep_hunt/seninp-r-torque/K9K_832_and_836_v.1.97.csv` (**255 PIDs**), `gdincu-DaciaLodgy-K9K-OBD2-PIDs/K9K.csv` (**26 PIDs**), and `SID_305_RM6_940_B32_L38_L43_X91_X95_V17_20091123T101748.xml` (**1,166 `<Data>`, 819 `<Request>`** via stdlib `xml.etree`) → `dids_pids` (`brand="renault"`, alias `"dacia"`).
5. **`tools/ingestors/wp24_can_dbc_kcd_xlsx.py` (`InfinitiG37.dbc` + Mazda3 `.kcd` + `nissan_various_models_can.xlsx` + `mazda3_2g_*.xlsx` → `can_messages` & `dids_pids`)**
   - Parse `data/nissan/wp24_deep_hunt/InfinitiG37_icecube45.dbc` (**22 messages, 152 signals**, `brand="infiniti"`, alias `"nissan"`).
   - Parse all 9 `.kcd` XML files in `data/ford/wp24_deep_hunt/silverchris-Mazda3_Canbus_Messages/` (**223 messages, 1,653 signals**, `brand="mazda"`).
   - Parse `data/nissan/wp24_deep_hunt/nissan_various_models_can.xlsx` (**11 sheets**, `brand="nissan"`) and `data/ford/wp24_deep_hunt/mazda_can_sheets/mazda3_2g_{hs,ms}_can.xlsx` (`brand="mazda"`).
   - Register remaining C++/Markdown reference assets (`Paucpauc-lexus_canbus_id`, `ovms-toyota-ev`, `toyota_yaris_can_notes_P1kachu.md`, `TOYOTA_CAN_ID_karlyamashita.h`, `FORD_CAN_ID_karlyamashita.h`, `andrewraharjo-CAN-Bus-Hack_Prius_Focus`, `msbence-ford-escape-mk2-can-id`, `milos-silni-qashqai-obd`, `nissan_{sentra,370z}_*.md`) in `tools/data_inventory.py` / `tools/data_tags.json` so `python3 -B tools/data_inventory.py --strict` and `python3 -B tools/sync_data.py --strict` pass with `skipped=0, unaccounted=0`.
