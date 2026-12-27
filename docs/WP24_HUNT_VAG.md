# WP24 Deep Hunt Report — VAG Remaining Deep Gaps (Škoda / SEAT / Cupra / Audi, EDC17 / MD1 / Simos / MED17 DIDs & Modern SSP PDFs)

**Date:** 2026-12-26 / 2026-12-27  
**Hunter:** WP24 Hunter 1 (`automotive-deep-hunt` Phases 1–4, Multi-Language `DE`/`CS`/`SK`/`PL`/`ES`/`RU`/`EN` + `TR`, Multi-Channel `GitHub`/`GitLab`/`Codeberg`/`Gitee`/`Archive.org`/Public SSP Mirrors)  
**Scope:** Close remaining VAG diagnostic gaps beyond WP18/WP19/WP22/WP23:
1. **Škoda / SEAT / Cupra / Audi** specific DTCs, UDS `0x22` DIDs, and MQB-Evo / MEB / MLB-Evo CAN/LIN protocols not yet in `data/vag/`.
2. **VAG Diesel / Petrol ECU (`EDC17C46/C64/C74`, `MD1CS004`, `Simos 12/18/19`, `MED17.5`)** public UDS `0x22` DID / measuring-block / XDF / ECU pinout & RE datasets (especially DPF/SCR/AdBlue/turbo/injector channels popular in Turkey).
3. **Public VW / Audi / Škoda / SEAT SSP PDFs** (MQB, MQB-Evo, MEB, MLB-Evo, DSG `DQ200`/`DQ381`/`DQ500`, `EA288`/`EA288evo`, `EA888` Gen 3/Evo4, `1.0`/`1.5 TSI`, `1.6 TDI`, SCR/AdBlue).

**Policy & Guardrails:** Personal / non-commercial (`AGENTS.md` §5); unlimited broadband authorized (`AGENTS.md` §3); all downloads strictly under gitignored `data/vag/wp24_deep_hunt/` (**8 directories, 988 files, 512.40 MB**, `lfs_stubs=0`, `crack_hits=0`); **ZERO** Ross-Tech `.clb`/`.rod` cracking code (`vag-ecu-re/core/vcds/` purged on discovery); **ZERO** paywall/login/Cloudflare bypasses; **no edits** to `.rs`, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, or git state; all imported records keep `vehicle_verified: false`.

---

## 1. Phase 1 — SQLite Baseline & Deduplication Audit

Read-only query on `data/openlaunch_unified.sqlite` before hunting confirmed exact remaining gaps:
- **Brand totals:** `volkswagen` (14,353 DTCs / 43,480 DIDs / 1,141 manuals), `vag` (1,284 / 5,912 / 8), `audi` (128 / 22,835 / 2), `skoda` (**0 DTCs** / 2,628 DIDs / **0 manuals**), `seat` (**0 DTCs** / 7,162 DIDs / **0 manuals**), `cupra` (**0 DTCs** / 2,681 DIDs / **0 manuals**).
- **Subsystem DID counts in SQLite:** `dpf: 390`, `soot: 252`, `adblue: 15`, `scr: 97`, `nox: 32`, `edc17: 0`, `md1: 0`, `med17: 0`, `simos: 181`, `turbo: 187`, `injector: 1,205`, `dq200: 93`, `dq381: 16`.
- **Deduplication checks performed:**
  - `meatpiHQ/wican-fw` is already present at `data/global/meatpi-wican-fw/` — **skipped**.
  - `bri3d/MQBSimosLogVariables` (`exportedPIDs.csv`, 1,272 bytes) is **byte-for-byte identical** to already-local `data/vag/mqb-simos-logs/exportedPIDs.csv` — **removed after diff verification**.
  - `wp23_deep_hunt/vag-ssp-pdfs/` already holds 13 older SSPs (`202`–`382`) from `volkspage.net` — **zero overlap** with WP24's 29 modern SSPs (`390`–`755`).

---

## 2. Verified Downloaded Hits (`data/vag/wp24_deep_hunt/`, 8 dirs, 988 files, 512.40 MB, `lfs_stubs=0`)

| Local Path (`data/vag/wp24_deep_hunt/...`) | OEM / Scope | Data Type | Source URL & HEAD SHA / Manifest | License | Verified Payload, Schema & Counts | Gap Filled & Recommended Path |
|---|---|---|---|---|---|---|
| `vag-ssp-pdfs-modern/` | **VW / Audi** *(shared across Škoda/SEAT/Cupra MQB/MEB/EA288/EA888/EA211/DSG)* | **29 official public VAG SSP PDFs** (`390`–`755`) + SHA-256 `manifest.json` | `https://superetka.com/ssp/` (`manifest.json` with per-file SHA-256 & URL) | `oem-manual-local` | **468.21 MB**, **30 files** (**29** verified `%PDF-` manuals + `manifest.json`): **DSG** `SSP 390` (DQ200 0AM), `SSP 454` (DQ500 0BT), `SSP 556` (DQ381 0GC); **TDI/EA288/SCR** `SSP 442` (1.6 TDI CR), `SSP 514` (EA288), `SSP 526` (EA288 EU6), `SSP 540` (SCR AdBlue), `SSP 595` (EA288 EVO), `SSP 671` (Audi EA288evo), `SSP 722` (2.0 TDI MAR SCR); **TSI/EA888/EA211** `SSP 522` (2.0 TSI), `SSP 539` (1.0 TSI), `SSP 555` (1.5 TSI EVO), `SSP 606` (Audi EA888 Gen3), `SSP 683` (Audi EA888 Evo4), `SSP 704` (1.0 TSI EVO), `SSP 733` (1.5 TSI EVO2); **MQB/MQB-Evo/MEB/MLB-Evo** `SSP 517` (Golf 7 MQB Electrics), `SSP 518` (MIB1), `SSP 634` (Audi Q7 4M), `SSP 646` (Audi A4 8W), `SSP 679` (MIB3), `SSP 680` (Audi A3 8Y), `SSP 684` (e-tron GT), `SSP 685` (Q4 e-tron MEB), `SSP 706` (Golf 8 MQB-Evo), `SSP 709` (ID.3 MEB), `SSP 718` (ID.4 MEB), `SSP 755` (Passat/Tiguan 2024 Electrics) | **Completely fills** the modern VAG SSP gap (MQB-Evo, MEB, MLB-Evo, DQ200, DQ381, EA288, EA888, 1.0/1.5 TSI, 1.6 TDI, SCR/AdBlue). Index `manifest.json` into `manuals` (`confidence="oem_manual"`, `vehicle_verified=0`); ready for `tools/ocr_schematics.py`. |
| `can-octy-ea288/` | **Škoda Octavia III (5E) / VW / SEAT / Audi (EA288 1.6 TDI, EDC17C64)** | **26 structured UDS `0x22` DIDs** (DPF / Turbo / Injector / EGR / EGT) + MQB CAN/UDS scanner | `https://github.com/basararr/Can-Octy` (`cc818e46ac7f`) | `unlicensed-public-github` | **1.10 MB**, 52 files (`vag_pico_custom_query.ino` 64 KB, `vag_mfd_display.ino` 19 KB, `vag_module_scanner.ino` 22 KB, `VAG_DID_Tester.ino`): **26** structured EA288 1.6 TDI UDS `0x22` DIDs with exact byte lengths & scaling formulas (`0x114F` Soot Calc `u16/100`, `0x114E` Soot Meas `s16/100`, `0x14F5` DPF dP `s16/10`, `0x178C` Oil Ash `u16/10`, `0x1156` Dist/Regen, `0x115E` Time/Regen, `0x11F6` DPF Limit, `0x11B6` Regen Count, `0x1347` Regen Dur, `0x11B2`/`0x10F9` EGT Pre/Post, `0x181A` Rel Boost `(raw*0.25-1000)/1000`, `0x163A`/`0x163B`/`0x167D` Main/Post2/Post3 Injection, `0x1314` LP-EGR, `0x11BE` Oil Temp, `0xF405` Coolant, `0x105E` Battery, `0x16A9` Odometer, etc.) + `0x710`/`0x77A` DID `0x04A0` | **Direct Turkey-market bullseye** for Škoda Octavia / Golf 7 / Leon 5F / A3 8V 1.6 TDI EA288 DPF, turbo, and injector live diagnostics (`brand="skoda"`, `vag_group_shared`, `vehicle_verified=0`). |
| `audi-etron-gt-obd-ref/` | **Audi e-tron GT (J1) / Porsche Taycan** | **40 UDS `0x22` DIDs** (11-bit & 29-bit CAN) + module scan + OBDb Taycan corrections | `https://github.com/anohman77-hub/etron-gt-obd-reference` (`42d95bb96c08`) | `CC-BY-4.0` | **0.05 MB**, 3 files (`FINDINGS.md` 568 lines / 31 KB, `README.md`, `LICENSE`): **40** indexed UDS `0x22` DIDs across 11-bit & 29-bit modules (Power, Launch/Speed, Thermal preconditioning, 29-bit Suspension `4500`–`45FF`, Dashboard) + explicit corrections to OBDb Taycan formulas | Net-new **Audi J1 (e-tron GT)** 11-bit/29-bit UDS DID reference (`brand="audi"`, `license="CC-BY-4.0"`, `vehicle_verified=0`). |
| `vag-ecu-re/` *(purged `core/vcds/`)* | **Audi / VW (MLB/MQB: MED17, Simos18, Simos8.5, ESP8, AL551 ZF8HP, EPB, EPS, ACC, Gateway)** | **33 structured CSVs (9,280 data rows)** + KWP2000/CAN/ECU RE docs across **11 VAG ECUs** | `https://github.com/oscarmcnulty/vag-ecu-re` (`b31500b8b00b`) | `NOASSERTION` *(public GitHub)* | **7.82 MB**, 538 files *(purged `core/vcds/` on discovery per zero-CLB guardrail)*: **33 CSVs** totaling **9,280 rows** (`med17/maps/cal_objects.csv`, `med17/analysis/symbols_merged.csv`, `simos85/analysis/symbols_merged.csv`, `esp8/analysis/can_id_vs_dbc.csv`, `esp8/8R0907379BG/decode/can_inventory.csv`, `al551/analysis/can_signals.csv`, `al551/analysis/can_map.csv`, `epb/analysis/can_rx_matrix.csv`, `epb/analysis/can_tx_matrix.csv`) + KWP2000 service maps & MED17 CAN signal maps | **Major MED17 + Audi MLB (AL551 / ESP8 / EPB / Simos8.5)** CAN/calibration/KWP2000 reference (`brand="audi"`, `vag_group_shared`, `vehicle_verified=0`). |
| `simos-definitions/` | **VW / Audi / Škoda / SEAT (MQB Simos18)** | **6 Simos18 TunerPro `.xdf` definitions** | `https://github.com/joeFischetti/SimosDefinitions` (`c7910a427eba`) | `unlicensed-public-github` | **1.18 MB**, 7 files *(removed Windows `.dll`)*: `8v0906264L.xdf` (118t/4c), `SC8H64_5G0906259A_0006.xdf` (19t/4c), `SC8H80_5G0906259D_0002.xdf` (64t/12c), `SC8S30_8v0906264L.xdf` (193t/4c), `SC8S50_8V0906259K.xdf` (143t/0c), `SC8S50_openflex_simplewgdc.xdf` (216t/4c) = **753 tables + 28 constants** | Read-only Simos18 ECU parameter/scaling catalog (`5G0`/`8V0` Golf 7 GTI/R & Audi S3/A3; offline metadata only, `vehicle_verified=0`). |
| `bosch-ecu-pinout/` | **VAG (37 dirs: Audi/VW/Škoda/SEAT/Porsche) + 74 cross-OEM Bosch ECUs** | **111 Bosch ECU connector pinouts** (`EDC17C46/C54/CP04/CP14/CP20/CP24/CP44/U01/U05`, `ME`, `M`) | `https://github.com/typhoniks/Bosch-ECU-Pinout` (`7267eba34be4`) | `unlicensed-public-github` | **30.30 MB**, 319 files (**111** `.md` pinout tables + 204 `.jpg` connector diagrams): **37 VAG EDC17 folders** covering `EDC17C46`, `EDC17C54`, `EDC17CP04`, `EDC17CP14`, `EDC17CP20`, `EDC17CP24`, `EDC17CP44`, `EDC17U01`, `EDC17U05` across Audi, VW, Škoda, SEAT, Porsche | Fills **Bosch EDC17 bench/OBD pinout gap** for VW/Audi/Škoda/SEAT (`manuals`/`ecus`, `kind="ecu_pinout"`, `vehicle_verified=0`). |
| `audi-mlb-evo-lin/` | **Audi MLB-Evo (B9 A4/A5/Q5/Q7)** | Reverse-engineered **LIN bus** protocol + rolling-counter spec | `https://github.com/wiskiw/audi-mlb-evo-lin` (`caecab317cf8`) | `CC-BY-SA-4.0` | **3.16 MB**, 12 files: `e791-switch-panel/protocol.md` (17 KB), `rolling-counter.md` (3.6 KB), `connection.md` | Net-new **Audi MLB-Evo B9** sub-bus LIN protocol reference (`NON_DATA_CODE` / `reference`). |
| `tcu-frf-sgo-unpacker/` | **VAG DSG / TCU (`DQ200`, `DQ381`, `DL382`, `DL501`)** | Python `.frf` / `.sgo` / `.odx` unpacker & table/identity reader | `https://github.com/lsdlsd88/TCU-FRF-SGO-UNPACKER` (`2fc3103f6330`) | `MIT` | **0.58 MB**, 27 files *(trimmed 17.7 MB `dist/*.exe` & `sgo_fast.dll`)*: 15 Python modules (`sgo_frf.py`, `sgo_unpack.py`, `sgo_tables.py`, `sgo_identity.py`, `sgo_hex.py`, `sgo_index.py`, `crc_regions.py`) | Clean MIT Python reference for reading VAG TCU `.frf`/`.sgo` containers (`DQ200`/`DQ381`/`DL382`/`DL501`; offline inspection only, never wired to flash in `--mode real`). |

---

## 3. Verified Online Reference Candidates (Not Downloaded)

| Source URL | OEM / Type | License | Verified Status | Why Not Downloaded |
|---|---|---|---|---|
| `https://superetka.com/ssp/` | Full VAG SSP archive (**769** VW/Audi SSPs up to SSP 778, EN/DE/RU) | Public web archive | `200 OK` (real `%PDF-`) | Downloaded the 29 highest-priority MQB/MQB-Evo/MEB/MLB-Evo/DSG/EA288/EA888/EA211/SCR SSPs (`vag-ssp-pdfs-modern/`). Remaining ~740 SSPs can be fetched on demand via `tools/manuals_fetch.py`. |
| `https://github.com/TheFlashBold/tune-editor` | Web React/TS ECU/TCU map editor (`olsParser.ts`, 71★) | `GPL-3.0` | `200 OK` | Inspected git tree: frontend UI code only; contains zero bundled A2L/XDF/JSON diagnostic tables. |
| `https://github.com/ConnorHowell/medc17-checksum-tool` | Bosch MED17/EDC17 checksum analyzer/corrector (65★) | `MIT` | `200 OK` | Binary checksum tool for firmware editing — not a read-only diagnostic DID/DTC dataset. |
| `https://github.com/iDoka/awesome-automotive-can-id` | Curated CAN ID link list (1,057★) | `CC0-1.0` | `200 OK` | Link directory only (VAG entries already point to `opendbc`/`OBDb` which we have locally). |

---

## 4. Dead-End Ledger (2026-12-26 / 2026-12-27)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| VAG DPF Monitor | `https://github.com/v-cu/DPFMonitor` | GitHub API | **REJECTED (77 MB hardware photos only)** — git tree audit showed 17 `.jpg` product photos + 1 `README.md`; zero code and zero UDS DIDs. | 2026-12-27 |
| Bosch EDC17CP44 Platform | `https://github.com/rmn131/edc17-diagnostics-platform` | GitHub | **REJECTED & PURGED (commercial landing page)** — contains only 5 marketing `.md` files (`CAPABILITIES.md`, `ACQUISITION.md`) and 4 `.png`s; zero source code or DID tables. | 2026-12-27 |
| MQB Simos Log Variables | `https://github.com/bri3d/MQBSimosLogVariables` | GitHub | **DUPLICATE (removed)** — `exportedPIDs.csv` (1,272 bytes) is byte-for-byte identical to already-local `data/vag/mqb-simos-logs/exportedPIDs.csv`. | 2026-12-27 |
| Audi MLB-Evo Q5 DIDs | `https://github.com/obd-gauge-cluster/obd-gauge-cluster` | GitHub API | **HTTP 404** — repository deleted or renamed. | 2026-12-27 |
| VAG ECU RE (`core/vcds/`) | `https://github.com/oscarmcnulty/vag-ecu-re/tree/main/core/vcds` | GitHub | **PURGED (`clbinfo.py`, `svcdec.py`)** — removed on discovery per strict zero-Ross-Tech-`.clb`-analysis guardrail; remaining 11 ECU RE folders (`med17`, `esp8`, `al551`, `simos85`, etc.) retained cleanly. | 2026-12-27 |
| VWTS SSP Index & Direct PDFs | `https://vwts.ru/ssp/ssp.htm`, `https://vwts.ru/vw_doc2/vw_ssp_list.html`, `https://vwts.ru/skoda_octavia3_5e.html`, `https://vwts.ru/engine/*.pdf` | Web Archive | **HTTP 404** on SSP index pages; direct `.pdf` URLs return **`<!DOCTYPE html>` anti-hotlink interstitials** instead of `%PDF-` bytes — rejected, never bypassed. | 2026-12-27 |
| Autooo.eu VAG SSP Archive | `https://autooo.eu/02-self-study-programme-ssp/` | Web Archive | **HTTP 404** — page removed. | 2026-12-27 |
| Public MD1CS004 / Simos19 / EDC17C74 Bulk CSV/JSON DID Tables | Multi-language GitHub / GitLab / Codeberg / Gitee / Archive.org sweeps (`DE`/`CS`/`SK`/`PL`/`ES`/`RU`/`EN`) | Code Forges & Web | **No open bulk MD1CS004 or Simos19 UDS `0x22` CSV/JSON tables** exist publicly (commercial apps like Car Scanner / VAG DPF ship compiled proprietary profiles, and ODIS ASAM `.odx` containers remain proprietary). Best public open coverage is now `can-octy-ea288` (26 EA288 1.6 TDI DIDs) + `wp23_deep_hunt/golf7-gtd-dsg-pids` (40 MQB TDI/DSG DIDs) + `vag-ecu-re` (MED17/Simos8.5/ESP8/AL551) + `bosch-ecu-pinout` (37 VAG EDC17 pinouts). | 2026-12-27 |
| Škoda / SEAT Standalone Public SSP PDFs | `scribd.com`, `workshop-manuals.com`, `cardiagn.com`, `archive.org` | Document Hosts | Scribd is paywall/login-gated (never bypassed); Archive.org holds only 10 pre-2006 VW/Audi SSPs (`SSP 001`–`332`). Mechanical/electrical coverage for Škoda/SEAT/Cupra is cleanly served by shared VAG Group SSPs in `vag-ssp-pdfs-modern/` (`MQB`/`MQB-Evo`/`MEB`/`EA288`/`EA888`/`EA211`/`DQ200`/`DQ381`). | 2026-12-27 |

---

## 5. WP24-B Ingestor Specs & File-Level Ledger (`file_ledger`) Rules

All newly ingested records MUST preserve `source`, `license`, `confidence`, and `vehicle_verified: false` (never weaken `--mode real` or MCP read-only safety gates).

### Priority 1 — High-Value Structured Ingestors (`tools/build_unified_sqlite.py`)
1. **Modern VAG SSP Manifest (`vag-ssp-pdfs-modern/manifest.json`):**
   - Index all **29** verified SSP entries (`ssp_number`, `brand`, `vag_group_shared`, `topic`, `title`, `file`, `sha256`, `source_url`, `license="oem-manual-local"`, `confidence="oem_manual"`, `vehicle_verified=0`) into `manuals`.
2. **Škoda Octavia / EA288 1.6 TDI DPF/Turbo/Injector UDS `0x22` DIDs (`can-octy-ea288/`):**
   - Parse the structured `DidItem` table in `can-octy-ea288/vag_mfd_display/vag_mfd_display.ino` (and cross-check `vag_pico_custom_query/vag_pico_custom_query.ino`) via Python regex into **26** `dids_pids` rows (`brand="skoda"`, `vag_group_shared=True`, `ecu="0x7E0"`, `service="0x22"`, `license="unlicensed-public-github"`, `confidence="community_verified_ino"`, `vehicle_verified=0`) including exact byte lengths & scaling formulas (`FMT_DIV100`, `FMT_DIV10_M2731`, `FMT_BOOST_REL`, etc.).
3. **Audi e-tron GT (J1) 11-bit & 29-bit UDS DIDs (`audi-etron-gt-obd-ref/FINDINGS.md`):**
   - Parse the `## Complete DID index` Markdown table (**40** DIDs) into `dids_pids` (`brand="audi"`, `model="e-tron GT (J1)"`, `license="CC-BY-4.0"`, `confidence="community_verified_md"`, `vehicle_verified=0`).
4. **VAG ECU RE CSVs (`vag-ecu-re/ecus/**/*.csv`):**
   - Ingest the high-value CAN/calibration CSVs (`al551/analysis/can_signals.csv`, `al551/analysis/can_map.csv`, `esp8/analysis/can_id_vs_dbc.csv`, `esp8/8R0907379BG/decode/can_inventory.csv`, `epb/analysis/can_rx_matrix.csv`, `epb/analysis/can_tx_matrix.csv`, `med17/maps/cal_objects.csv`) into `can_messages` / `dids_pids` / `manuals` (`brand="audi"`, `vag_group_shared=True`, `license="unlicensed-public-github"`, `confidence="community_re"`, `vehicle_verified=0`). Mark remaining internal Ghidra symbol-anchor CSVs (`symbols*.csv`, `shared_cal_anchors.csv`, `b1m_die_pads.csv`) as `NON_DATA_CODE` or ingest into `manuals` (`kind="ecu_re_symbol"`).
5. **Simos18 XDF Parameter Catalog (`simos-definitions/*.xdf`):**
   - Reuse the stdlib `xml.etree.ElementTree` XDF parser (same schema as `wp23_deep_hunt/dq250-defs/*.xdf`) to index all **6 `.xdf` files** (**753 tables + 28 constants**) as read-only reference metadata (`brand="volkswagen"`, `vag_group_shared=True`, `subsystem="simos18"`, `vehicle_verified=0`).
6. **Bosch ECU Pinout Catalog (`bosch-ecu-pinout/*/README.md`):**
   - Parse all **111** `<ECU> (<Brand>)/README.md` pinout tables (**37** VAG EDC17 across Audi/VW/Škoda/SEAT/Porsche + **74** cross-OEM Bosch ECUs) into `manuals` / `ecus` (`kind="ecu_pinout"`, `vehicle_verified=0`).

### Priority 2 — Strict `file_ledger` & `data_inventory.py` Compliance (`AGENTS.md` §6)
To keep `tools/sync_data.py --strict` (`unaccounted_data_files=0`) and `tools/data_inventory.py --strict` (`skipped=0, unaccounted=0`) green:
- **`INGESTED` (`sqlite_rows > 0`):** `vag-ssp-pdfs-modern/manifest.json`, `simos-definitions/*.xdf` (6 files), `vag-ecu-re/ecus/**/*.csv` (selected CAN/cal CSVs; or all 33 if symbol CSVs are indexed as `ecu_re_symbol`), plus derived/parsed rows from `can-octy-ea288` `.ino`, `audi-etron-gt-obd-ref/FINDINGS.md`, and `bosch-ecu-pinout/*/README.md`.
- **`NON_DATA_CODE` / `reference`:** `can-octy-ea288/*.ino`, `audi-mlb-evo-lin/*`, `tcu-frf-sgo-unpacker/*.py`, `vag-ecu-re/**/*.java|py|md`, `bosch-ecu-pinout/**/*.jpg`, `vag-ssp-pdfs-modern/*.pdf` (local OEM manuals, never committed).
- **Never commit** anything under `data/vag/wp24_deep_hunt/` and keep `vehicle_verified: false` on every imported row.
