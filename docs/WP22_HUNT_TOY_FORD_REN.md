# WP22 Deep Hunt — Toyota/Lexus, Ford & Renault/Dacia/Nissan Deep Gaps

> **Date:** 2026-12-26  
> **Scope:** WP22 Hunter 4 — Multi-language (`JA`, `FR`, `RU`, `PL`, `TR`, `EN`, `ZH`) & multi-channel (`GitHub`, `GitLab`, `Codeberg`, `Gitee`, `Archive.org`, `HuggingFace`, public Google Sheets, `IH8MUD`, `PriusChat`, `FORScan` public forum, `Drive2.ru`, `Planete-Renault`) hunt per `.agents/skills/automotive-deep-hunt/SKILL.md` and `AGENTS.md` §5 (personal, non-commercial).  
> **Download Budget:** **47 MB total** (`ford`: 29 MB, `nissan`: 18 MB, `renault`: 308 KB, `toyota`: 244 KB) — strictly under gitignored `data/{toyota,ford,renault,nissan}/wp22_deep_hunt/`.  
> **Safety & Provenance:** Every downloaded/referenced record carries `vehicle_verified: false` until confirmed on real hardware. No paywalls, logins, Toyota TIS DRM, Cloudflare/Akamai blocks, or CAPTCHAs were bypassed. No `.rs`, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, or git state was modified.

---

## 1. Phase 1 — Existing Local Inventory & Deduplication Audit

Verified on disk prior to web sweep so zero existing repositories were duplicated:

- **Toyota / Lexus (`data/toyota/`):** `ddb2cat`, `Toyota-DDB-Info`, `TechstreamReader`, `toyota-telemetry-tools`, `gon7187-techstream`, `yaris-xp90-repair` (93 DTCs), `pids/{obd2-logger,obdruid,prius-gen1-torque,prius-gen2-torque,toyota-telemetry-xa50,parhipov_cars_toyota.json}`, `dtc/` (6 dictionaries: `kierandrewett`, `opendiag`, `parhipov`, `driveforgelabs`, `dsoprea`, `libre`), `obdb/` (93 JSONs), `opendbc/`, `caruspex/`, `gr-yaris/`, `kaikozlov_techstream.md`.
- **Ford / Mazda (`data/ford/`):** `cyanlabs/` (55 modules / 221 As-Built blocks), `asbuilt-explorer/` (18 CSVs / 1,656 rows), `apim-asbuilt-decode/` (7,761 lines SYNC 3), `asbuilt-browser/` (87 module IDs), `libretuner-mazda/` (6,665 DTCs), `wp18_deep_hunt/{forscan_spreadsheets_index.md,synemu3,wican-profiles}`, `wp19_deep_hunt/{openRS_,FocusIPCCtrl}`, `dtc/`, `obdb/` (65 JSONs), `opendbc/`, `van-hack-transit/`, `fiesta-mk5-ms-can/`.
  - **Key Phase 1 Discovery:** `data/ford/wp18_deep_hunt/forscan_spreadsheets_index.md` indexed 23 public Google Sheets URLs but had **not** downloaded the actual `.xlsx` workbooks. Testing all 23 URLs via Google Sheets' standard public `/export?format=xlsx` endpoint confirmed **22/23 return HTTP 200 valid `.xlsx` files** (10 highest-ROI EU/global workbooks + 1 Archive.org workbook downloaded in WP22).
- **Renault / Dacia (`data/renault/` + `data/ddt4all/`):** `ddt4all/ecu-json/` (5,676 JSONs — sampled 200 JSONs and confirmed `0` `DFxxx` codes; DDT2000 uses hex DTCs while `DFxxx` belongs to CLIP XMLs), `pyren/`, `pyren-obd2/`, `pyclip/` (confirmed `0` hardcoded `DF001`/`DF002`/`DF004` strings — CLIP XMLs are external user-supplied DBs), `leverandco_df_dtc_pcode.html` + `renault_df_dtc_pcode_leverandco.json` (61 `DFxxx` ↔ `P-code` mappings), `canze/`, `canze-plus/`, `cansee/`, `k9k-pids/`, `renault-5-e-tech-obd/`, `obdb/`, `wp19_deep_hunt/{zoeweb,Renault_Studio}`.
- **Nissan (`data/nissan/`):** `wp19_deep_hunt/{openconsult,PiConsult,nissan-qashqai-can-info,Arduino-Nissan-Consult-Library}`, `leaf-can-bus-messages/`, `nisprog/`, `howroyd-elevate/`, `dtc/`, `obdb/`, `opendbc/`.

---

## 2. Phase 2–4 — Verified New Hits Downloaded (`wp22_deep_hunt/`, 47 MB Total)

| OEM | Data Type | Source URL | Commit / SHA-256 | License | Size | Verified Schema & Counts | Gap Filled | Local Path (gitignored) |
|---|---|---|---|---|---:|---|---|---|
| **Ford** | FORScan As-Built Workbooks (10 public Google Sheets `.xlsx` + 1 Archive.org `.xlsx`) | `docs.google.com/spreadsheets/d/{16AV73Fgx...,1xMiSmVc6...,1BdGAW0e1...,1OL0OSz6I...,1uDSQ1Z5a...,1-_e09lLP...,1gTvJlGf5...,14sSYEErM...,1VgTsz51h...,1iRqm6J73...}` + `archive.org/download/974825410-2010-2019-ford-taurus-as-built-data/...` | See §2A SHA-256 table | Community public sheets (`unlicensed-public-sheet`) | 29.2 MB | **11 valid `.xlsx` workbooks, 267 sheets, 2,046 unique `7xx-xx-xx` As-Built addresses** across `726` (BCM), `720` (IPC), `7D0` (APIM), `724` (SCCM), `727` (ACM), `730` (PSCM), `733` (HVAC), `760` (ABS), `706` (IPMA), etc. | Actual structured multi-tab As-Built hex bitmaps for **Fiesta ST**, **Ranger 6G (Community + Livnitup)**, **Ranger Raptor**, **F-150 2015–2020 (EU Focus/Kuga/Mondeo APIM/IPC/BCM shared ref)**, **F-150 2021–2026**, **Maverick**, **Explorer**, **Mach-E**, **Bronco 6G**, and **Taurus 2010–2019**. | `data/ford/wp22_deep_hunt/forscan_spreadsheets/` |
| **Renault / Ford / Mazda** | EV / Hybrid UDS PIDs JSON (`ev-obd-pids`) | `https://github.com/Iternio-Planning-AB/ev-obd-pids` | `1cb4f34` | `Apache-2.0` | 308 KB | **19 vehicle JSONs** (`renault/zoe.json`: 9 PIDs, `renault/zoe2.json`: 9 PIDs, `renault/twingo_ze.json`: 10 PIDs, `ford/MachE.json`: 13 PIDs, `mazda/mazda6e.json`: 7 PIDs + 14 other EVs) + `obdble_cars.json`. | ABRP-verified UDS `0x22` EV PIDs & scaling formulas for Renault Zoe/Zoe2/Twingo ZE, Ford Mach-E, Mazda 6e. | `data/renault/wp22_deep_hunt/ev-obd-pids/` |
| **Toyota** | Prius Gen 3 (`ZVW30`) Hybrid DTCs + Mode 01 PID Decoders | `https://github.com/srktk/prius-obd` | `2fdcc1e` | `unlicensed-public-github` | 244 KB | `js/dtc.js` (73 lines, **47 Toyota Prius Gen 3 Hybrid/ECM DTCs**: `P0A80`, `P0A7F`, `P0A7E`, `P0A1F`, `P0A93`, `P0AA6`, `P0A0F`, `P0A09`, `P0A94`, `P0A78`, `P0A7A`, `P0A3F`, `P0A4B`, `P0AFA`, `P0A0D`, `P0A1D`, `P3000`, `P3004`, `P3009`, `P3011–P3024`, `P3190`, `P3191`, `P3193`, etc.) + `js/pids.js` (100 lines). | Compact Prius Gen 3 (`ZVW30`) HV battery & inverter DTC reference (`7E8`/HV ECU). | `data/toyota/wp22_deep_hunt/prius-obd/` |
| **Nissan** | Consult-I → CAN Parser & Unit Tests (`cansult`) | `https://github.com/irudoy/cansult` | `7e1b39f` | `MIT` | 18 MB | `firmware/Lib/consult_parser.{c,h}`, `firmware/Core/{Inc,Src}/cansult.{h,c}` (`0x5A` READ_REGISTER, `0xD1` SELF_DIAG, `0xD0` ECU_INFO, CAN `0x668` DTC/heartbeat frame), `firmware/test/test_consult_parser.c` (Unity unit tests). | Independent C parser + unit test vectors for Nissan Consult-I register streaming & self-diag DTC framing. | `data/nissan/wp22_deep_hunt/cansult/` |
| **Nissan** | Juke (`F15`) CAN Frame Reference | `https://github.com/aerodomigue/esp32-canbox-nissan` (`docs/vehicle/nissan-juke-f15/README.md`) | `7d3745e` / `17f37741...` | `unlicensed-public-github` | 6 KB (single file extracted from 114 MB repo) | **143 lines** of Nissan Juke F15 CAN bus IDs & signal decoding notes (RPM, speed, fuel, doors, steering). | Juke F15 CAN reference without keeping 114 MB firmware/media repo bloat. | `data/nissan/wp22_deep_hunt/nissan_juke_f15_can_ref.md` |

### 2A. Ford FORScan `.xlsx` Workbook Breakdown & SHA-256 Checksums

| File (`data/ford/wp22_deep_hunt/forscan_spreadsheets/`) | Size | Sheets | Unique `7xx-xx-xx` Addrs | Sample Module Prefixes | SHA-256 (prefix) |
|---|---:|---:|---:|---|---|
| `fiesta_st_forscan.xlsx` | 153.9 KB | 3 | 11 | `724, 726, 7D0` | `77c53209d226fd68...` |
| `ranger_6g_2024_community.xlsx` | 1,901.9 KB | 47 | 1,366 | `706, 720, 721, 724, 725, 726, 727, 730, 733, 734` | `5836718c688f5cab...` |
| `ranger_6g_2024_livnitup.xlsx` | 807.7 KB | 19 | 1,208 | `706, 720, 724, 725, 726, 727, 730, 733, 734, 737` | `94edf5329f9dbb7d...` |
| `ranger_raptor.xlsx` | 23.1 KB | 2 | 23 | `706, 720, 726, 730, 733, 760, 7D0` | `c21da6fd9a1b7d8e...` |
| `f150_2015_2020_common_eu_ref.xlsx` | 19,283.8 KB | 55 | 375 | `706, 712, 714, 720, 724, 726, 727, 730, 736, 737` | `41601090399ec091...` |
| `f150_2021_2026_livnitup.xlsx` | 2,990.8 KB | 76 | 1,388 | `706, 712, 720, 721, 724, 725, 726, 727, 730, 733` | `ef6ab7152b69b490...` |
| `maverick_2022_2024_community.xlsx` | 26.2 KB | 1 | 26 | `706, 720, 724, 726, 727, 730, 733, 740, 741, 7D0` | `30585612930c0b56...` |
| `explorer_2020_2024_livnitup.xlsx` | 1,651.0 KB | 22 | 1,147 | `706, 720, 724, 726, 727, 730, 733, 734, 736, 740` | `e1bc08d744ceffdb...` |
| `mustang_mache_2023_livnitup.xlsx` | 659.0 KB | 14 | 576 | `706, 720, 724, 726, 727, 730, 733, 734, 740, 744` | `e893a68aa42eebc7...` |
| `bronco_6g_2021_livnitup.xlsx` | 930.5 KB | 19 | 936 | `706, 720, 724, 726, 727, 730, 733, 736, 740, 754` | `211f42debbf9b86d...` |
| `taurus_2010_2019_asbuilt.xlsx` | 740.1 KB | 9 | 34 | `714, 720, 724, 726, 727, 730, 7D0` | `fa5fe58901629f0f...` |

---

## 3. Over-100 MB Candidates Logged (Not Retained on Disk)

Per WP22 `<100 MB` budget rules, these repositories were inspected and **pruned/not retained** on disk:

| OEM | Source URL | Size | Contents & Reason Not Kept |
|---|---|---:|---|
| **Multi (Toyota/Ford/Renault/Nissan)** | `https://github.com/CSS-Electronics/vehicle-can-dbc-files` (`d8d6c97`) | 144 MB | Aggregates `OBDb` + `opendbc` + `OVMS` (`CC-BY-SA-4.0` / `Apache-2.0` / `MIT`); overlaps heavily with existing `data/*/obdb/` and `data/*/opendbc/`. |
| **Toyota** | `https://github.com/Tombasium/OBD2-Prius3-Python` (`c491b58`) | 200 MB | Mostly large raw Prius Gen 3 CAN driving logs; only small Python parsing scripts (`Basic_parsing.py`, `from web Camry 2010.txt`, `value_ranges_by_code.csv`). |
| **Nissan** | `https://github.com/ukoda/NissanLeafCANData` (`fec9053`) | 348 MB | Mostly raw `.crtd` LeafSpy CAN logs; its single `.dbc` (`2011_ze0_ev_dala_0x11a_to_0x68c.dbc`) duplicates `data/nissan/leaf-can-bus-messages/`. |
| **Nissan** | `https://github.com/aerodomigue/esp32-canbox-nissan` (`7d3745e`) | 114 MB | Full ESP32 project with media/binaries; extracted only the 6 KB `docs/vehicle/nissan-juke-f15/README.md` into `data/nissan/wp22_deep_hunt/nissan_juke_f15_can_ref.md`. |
| **Toyota** | `https://archive.org/details/ToyotaLexusScionTECHSTREAMTIS8.10.0214.2013.8611012.TPB` | 127 MB | >100 MB + proprietary Toyota Techstream v8.10 software package (not downloaded; commercial DRM/TIS software). |

---

## 4. Multi-Language & Multi-Channel Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| **Ford (Mondeo Mk5 / Fusion 2G)** | `https://docs.google.com/spreadsheets/d/1yax6zfhZYj2joBczEeruqKh9X5Qhee3C0ngilqwTA7E/{export?format=xlsx,pubhtml}` | Google Sheets | `/export` returned **HTTP 401**; `/pubhtml` returned a 63 KB Google HTML wrapper with **`0` `7xx-xx-xx` addresses** (rejected as empty/gated shell). | 2026-12-26 |
| **Ford** | `https://github.com/ericmedium/Ford-Sync3-AsBuilt-Decoder` | GitHub (`git ls-remote`) | **404 / Repository not found** (note: `data/ford/apim-asbuilt-decode` already covers SYNC 3 APIM). | 2026-12-26 |
| **Ford** | `https://github.com/jakka351/forscan_tools`, `https://github.com/ford/forscan_tools` | GitHub (`git ls-remote`) | **404 / Repository not found**. | 2026-12-26 |
| **Ford (Focus Mk3/Mk4, Kuga, Transit, Courier)** | `forscan.org/forum`, `fordownersclub.com`, `drive2.ru` (`EN`/`RU`/`TR`) | Forums | No standalone public Focus Mk3/Mk4, Kuga, Transit, or Courier Google Sheets `.xlsx` export found; European models rely on FORScan Plain-English mode, Motorcraft VIN `.ab` diffing, or shared `7D0`/`720`/`726` tables (covered by `f150_2015_2020_common_eu_ref.xlsx` + `fiesta_st_forscan.xlsx` + `data/ford/cyanlabs/` + `data/ford/asbuilt-explorer/`). | 2026-12-26 |
| **Multi-OEM (Generic DTCs)** | `https://github.com/mytrile/obd-trouble-codes` (`24e3ca8`) | GitHub (inspected & discarded) | **Rejected as duplicate**: 3,071 generic SAE J2012 OBD-II codes already covered by `data/automotive9`. | 2026-12-26 |
| **Toyota / Lexus** | Public Techstream `.ddb` dumps, C-BEST (`カスタマイズ`) CSV/JSON/XML tables, and standalone Gen 3/4/Corolla/Auris/Yaris/C-HR/Hilux/Land Cruiser Torque PID CSV repos (`JA`/`RU`/`EN`/`ZH`) | GitHub / GitLab / Gitee / PriusChat / IH8MUD / Archive.org | **Proprietary / Forum-fragmented**: Techstream `.ddb` and C-BEST tables remain behind Toyota TIS paywall (`techinfo.toyota.com`). Forum PIDs on PriusChat/IH8MUD (`01B4`, `2182`, `21C3`) are inline forum posts/attachments rather than structured open repos; best structured open corpora remain local `data/toyota/obdb/` (93 JSONs), `data/toyota/pids/toyota-telemetry-xa50/signals.csv` (2,792 signals), and `data/toyota/ddb2cat/` (ready for user-supplied `.ddb`). | 2026-12-26 |
| **Renault / Dacia** | Independent `DF001..DF999` ↔ `P-code` JSON/CSV dictionaries (`FR`/`RU`/`PL`/`TR`/`EN`) | GitHub / GitLab / Planete-Renault / Drive2.ru / Archive.org | **ECU-dependent & CLIP-proprietary**: `DFxxx` codes are ECU-specific (e.g., `DF001` = Coolant Temp in Injection vs. Internal Unit in Airbag vs. UCH config fault). Confirmed `data/ddt4all/ecu-json/` has `0` `DFxxx` codes and `data/renault/pyren/` has `0` hardcoded `DFxxx` tables (requires external CLIP XML DB). Scribd PDFs are paywall/login-gated (never bypassed); best local verified mapping remains `data/renault/renault_df_dtc_pcode_leverandco.json` (61 codes). | 2026-12-26 |
| **All OEMs** | `https://codeberg.org/api/v1/repos/search` | Codeberg REST API | **HTTP 429 Too Many Requests** (anonymous rate limit). | 2026-12-26 |
| **All OEMs** | `site:gitee.com` (`ZH`: `丰田`/`日产`/`福特`/`雷诺` + `故障码`/`DBC`) | Gitee | Only generic STM32/ELM327/CAN analyzers (`cnsilan/obd47-fleet-cloud`, `CanAnalyzer`) and `opendbc` mirrors; no OEM-specific DTC/PID/As-Built datasets. | 2026-12-26 |
| **All OEMs** | `https://huggingface.co/api/datasets` | HuggingFace Datasets | No structured Toyota/Ford/Renault/Nissan OEM diagnostic datasets (only financial trusts, generic OBD fine-tune sets, or unrelated repos). | 2026-12-26 |

---

## 5. Post-Import Verification Reminders (For Next Implementation Phase)

1. **Ford FORScan `.xlsx` Ingestor (Highest ROI):** Parse all 11 workbooks in `data/ford/wp22_deep_hunt/forscan_spreadsheets/*.xlsx` using Python stdlib (`zipfile` + `xml.etree.ElementTree`, zero external deps) into `proxi_coding` (`brand: "ford"`, `confidence: "forscan_community_sheet"`, `vehicle_verified: 0`, `safety_class: "write_ref_only"`).
2. **`ev-obd-pids` (`Apache-2.0`):** Ingest `renault/{zoe,zoe2,twingo_ze}.json`, `ford/MachE.json`, and `mazda/mazda6e.json` into `dids_pids` (`vehicle_verified: 0`).
3. **`prius-obd` (`js/dtc.js`):** Ingest the 47 Toyota Prius Gen 3 Hybrid/ECM DTCs into `dtcs` (`brand: "toyota"`, deduplicating against existing 1,236 Toyota DTCs, `vehicle_verified: 0`).
4. **`cansult` (`MIT`) + `nissan_juke_f15_can_ref.md`:** Index `cansult` Consult-I protocol/CAN frame definitions and Juke F15 CAN IDs into `can_messages` / protocol references (`brand: "nissan"`, `vehicle_verified: 0`).
5. **Inventory & SQLite Checks:** Update `tools/data_inventory.py` / `tools/data_tags.json`, verify `python3 -B tools/data_inventory.py --strict` (`skipped=0`, `unaccounted=0`), rebuild & test `openlaunch_unified.sqlite` via `tools/build_unified_sqlite.py` and `tools/test_unified_sqlite.py`, and confirm `data/*/wp22_deep_hunt/` remains gitignored.
