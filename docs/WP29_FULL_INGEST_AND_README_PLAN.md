# WP29 Execution Plan — Zero-Gap Local Field/Formula/Topology Extraction, WP28 Merge, Hardware Truth Fix & Year-by-Year README Rewrite

> **Date:** 2026-12-27
> **Inputs Synthesized (Zero Assumptions — Every Single Gap Verified by Quantitative Scripts):**
> - [WP28_EXECUTION_PLAN.md](WP28_EXECUTION_PLAN.md) (Tracks 1–4 isolated branches `wp28-1..4` + Track 5 SQLite)
> - [WP29_AUDIT_LOCAL_EURO_OEM.md](WP29_AUDIT_LOCAL_EURO_OEM.md) (7-dimension field audit of `ddt4all`, `renault`, `vag`, `mercedes`, `bmw`, `stellantis`)
> - [WP29_AUDIT_LOCAL_ASIAN_GLOBAL.md](WP29_AUDIT_LOCAL_ASIAN_GLOBAL.md) (7-dimension field audit of `ford`, `gm`, `hyundai`, `toyota`, `honda`, `nissan`, `mitsubishi`, `lada`, `global`, `rising`, `ev`, `obdb`, `staged`)
> - [WP29_HUNT_EURO_LCV_YEARS.md](WP29_HUNT_EURO_LCV_YEARS.md) (`data/staged/wp29_euro_lcv/`: MultiECUScan 6-cable pin×model×year JSON, GM-Opel vs PSA-Opel 1:1 bridge, GitLab `GMLanDebug` +222 IDs, GM A2L +604 Mode `$1A`/`$22` DIDs, `eobd1260` 320 ECU profiles)
> - [WP29_HUNT_ASIAN_FORD_YEARS.md](WP29_HUNT_ASIAN_FORD_YEARS.md) (`data/staged/wp29_asian_ford_years/`: Mondeo Mk4 TDCi real captures, `FORD_LAB` 15 HS/MS-CAN profiles, `opendbc_ecu_year_map.json` 245 model×year ECU/CAN-FD entries)
> - [WP28_README_TRUTH_MATRIX.md](WP28_README_TRUTH_MATRIX.md) (12 brand groups × 4 year eras EN + TR truth tables + `elm327.rs` `vLinker FS` CAN-FD false-positive fix)

---

## Phase 1 — Merge `wp28-1..4` + Hardware Honesty Fix (`crates/openlaunch-core`, `crates/openlaunch-cli`, `tools/byo_import.py`)
1. Merge the 4 tested `WP28` branches into `main`:
   - `wp28-1-kwp-uds-preflight` (ISO 14230-3 2-byte `0x14` fix, UDS `clear_dtcs_group`, `NRC 0x78`, `PreflightProfile` `KOEO`/`>=12.5V`/`KOER`, RAII `IoControlGuard`)
   - `wp28-2-seedkey-sfd-fca` (FCA Marelli `MM10JA` L1 `0x27` vector `90987E36 -> 4CA446E7`, Ford `sid206`/`F111`, legitimate VAG SFD `0x29 0x08` + ODX `IDE13754`/`MAS18157` + user offline token submit)
   - `wp28-3-db-actuation-bridge` (`functions.rs`/`actuation.rs` + CLI `routines-db` / `clear-dtc --group` wired to SQLite, `synthetic_placeholder` filtered out)
   - `wp28-4-byo-odx-fix` (`tools/byo_import.py` multi-byte `CODED-CONST` fix + `.odx-d` + `0x2E`/`0x0600`/`0x2F`/`0x31`/`0x14` + `mcd-extract` JSON bridge)
2. **Fix `vLinker FS` CAN-FD false positive (`crates/openlaunch-core/src/elm327.rs`):**
   - `Vgate vLinker FS USB` (`STN2120` class) supports HS-CAN (`6/14`) + MS-CAN (`3/11`) + FEPS 18V + K-Line Pin 7, **NOT CAN-FD** (only `vLinker FD` / explicit `CAN-FD` adapters support CAN-FD). Update `stn_adapter_supports_can_fd` and its unit test so `doctor` / `auto-connect` never misleads the user.
3. **Wire `mes_adapter_pinout_and_models_wp29.json` & `opel_psa_platform_bridge_wp29.json` into `doctor` / cable guidance** so `doctor fiat` / `doctor opel` tells the user the exact colored cable (`A1` Green, `A2` Red, `A3` Yellow B-CAN, `A4` Purple, `A5` Blue Egea/Ducato, `A6` Grey Ducato MCA) or platform twin (`Doblo K9 = PSA EMP2`, `Movano C = Fiat Ducato X290 + FCA 12+8 SGW`, `Corsa F / Astra L / Mokka B / Combo E = PSA`, `Transit Connect 2022+ = VW MQB + SFD`, `Townstar = Renault 16+32 SGW`).

---

## Phase 2 — Fix ALL Partial-Parse Ingestor Drops (`tools/import_psa_re.py`, `tools/ingestors/*.py`, `tools/build_unified_sqlite.py`)

### 2.1 Restore Dropped `formula` / `unit` / `enum` Scaling Across All Brands
1. **All 16 `OBDb` directories (`tools/ingestors/global_ev_auto.py:parse_obdb_obj`):**
   - Emit one `dids_pids` row **per signal** (stop squashing multi-signal commands!) and synthesize a real `formula` string from `fmt` (`bix`, `len`, `mul`, `div`, `add`, `min`, `max`, plus `fmt.map` enum JSON/summary) and real `unit` — recovering **160,000+ scaled signals**!
2. **PSA-RE (`tools/import_psa_re.py` + `tools/build_unified_sqlite.py:load_psa_re_diag`):**
   - Extract real `scale`/`factor`/`offset`, `unit`, `bits`, and `values` enum tables from the 24,459 YAML files into `dids_pids.formula` & `dids_pids.unit` (fixing `19,041` zero-formula rows).
   - Route `diag/ioctls.json` (**2,888** `0x2F`/`0x30` actuator tests) into `routines` (with `category='actuator'`) instead of leaving them only in `dids_pids`.
3. **Mercedes CBF (`tools/ingestors/bmw_mb.py:_ingest_mercedes_cbf`):**
   - Join `presentations` onto services so `17,105` scaling/enum formulas and `6,601` units populate `dids_pids.formula` & `unit`.
   - Route the **3,709** active `0x31`/`0x2E`/`0x3B`/`0x2F`/`0x30`/`0x11` services into `routines` and **88** `0x27` entries into `seedkey_refs`.
4. **Honda (`tools/ingestors/honda_hkmc.py`):**
   - Store `converters.equation` (**3,607** real formulas) instead of `converters.name` for `hondascan.db`.
5. **Hyundai/Kia `gds4all` (`tools/ingestors/honda_hkmc.py`):**
   - Deduplicate `currentdatanode` on `(index, requestcode, convrule)` instead of `index` alone (+12,782 parameter variants).
6. **Subaru DIT (`tools/ingestors/` / `build_unified_sqlite.py`):**
   - Ingest the **564 PIDs + 719 `<conversion>` formulas** from `data/global/subaru-dit-defs/logger/*.xml` into `dids_pids`.
7. **WiCAN (`meatpi-wican-fw`):**
   - Infer real `brand` (`hyundai`, `kia`, `ford`, `toyota`, `bmw`, `volkswagen`, `renault`, `nissan`, `byd`, `mg`, `chery`, `peugeot`, `opel`, `fiat`, `honda`, etc.) from `car_model` prefix instead of hardcoding `brand='generic'` across 1,902 PIDs and 90 ECUs.
8. **Staged Google Sheets (`tools/build_unified_sqlite.py`):**
   - Parse all rows of `gm_gmlan_bible` (1,622), `nissan_can` (1,694), `volvo_p3_pids`, and `ford_fiesta_mk7_can` (deduplicated CAN IDs/signals) instead of truncating at row 5!

### 2.2 Expand `ecu_topology` from `401` → `3,000+` Real Verified TX/RX ECU Pairs
Deduplicate cleanly on `(brand, tx_id, rx_id, ecu_name, protocol)` (`vehicle_verified = 0`) from all on-disk sources:
- `data/ddt4all/` (`.oem-index.cache.json` / `ecu-json`: 135 unique CAN `(send_id, recv_id)` + 255 K-Line targets across Renault/Dacia/Nissan/Smart/Mercedes/Lada)
- `data/stellantis/psa-re-parsed/ecu/*.json` (`600` TX/RX pairs) + `pypsadiag` (`53`) + `messer/zones.json` (`14`)
- `data/global/css-vehicle-can-dbc-files` (`uds-requests.json`: `1,025` `(make, ecu, tx_id, rx_id)` pairs)
- `data/global/sensei-caruspex/data/ecus/*.csv` (all `625` ECU rows, adding the missing `493`)
- All 16 `OBDb` signalset folders (`411` `(hdr, rax)` ECU TX/RX pairs)
- `data/global/meatpi-wican-fw/vehicle_profiles.json` (`166` `ATSH`/`ATCRA` TX/RX pairs with real inferred brand)
- `data/bmw/bmw-unified-db/bmw.sqlite` (`routing` 139 unique diagnostic addresses / SGBDs) + `node-bmw-ref` (`67`) + `opendiag` (`50`)
- `data/ford/` (`FORScan` `.xlsx` module headers + `ford_uds_studio/ecus.json` 14 ECUs + `FORD_LAB` 15 HS/MS-CAN modules)
- `data/hyundai/gds4all` (`<commset>` 88 `(proto, tester, module)` entries)
- `data/renault/` (`canze`/`zoeweb`/`Spring`/`renault-5` 100+ TX/RX pairs) + `data/lada/lada.json` (9 ECUs)
- `data/staged/wp29_asian_ford_years/opendbc_ecu_year_map.json` (extra verified ECU addresses)

### 2.3 Deduplicated `ddt4all` Deep Extraction + Remaining Coding/Routine/DTC Gaps
1. **`data/ddt4all/ecu-json/` (5,674 ECUs — Smart Deduplicated Extraction so SQLite stays fast & compact):**
   - Deduplicate across ECU file revisions by `(protocol, code_or_request_hex, name)`:
     - Unique non-zero `devices` DTCs -> `dtcs`
     - Unique `0x22`/`0x21` read requests + `data` `scaled` formula/`unit`/`lists` -> `dids_pids`
     - Unique `0x14`/`0x2E`/`0x2F`/`0x30`/`0x31`/`0x3B` active service/routine/actuator requests (categorized: `oil_reset`, `dpf`, `epb`, `injector`, `bms`, `sas`, `tba`, `abs_bleed`, `clear_dtc`, `actuator`, `write_config`) -> `routines`
     - `0x27` requests -> `seedkey_refs`
     - Enrich `ecus` with `autoidents` (`diagversion`/`supplier`/`soft`/`version`) & full `send_id`/`recv_id`
2. **Remaining Euro/Asian Coding, Routine & DTC Fixes:**
   - `Ford FORScan .xlsx`: expand As-Built regex `^7` -> `^[67]` (+90 `6xx-xx-xx` blocks).
   - `PSA messer/zones.json`: ingest all **614** zones into `proxi_coding` + 14 module keys into `seedkey_refs`.
   - `PSA arduino-psa-diag/dtc/*.md`: extract **8,391** DTC entries into `dtcs` (not just `manuals`).
   - `BMW bmw.sqlite`: extract active `uds_service` (`$31/$2E/$3B/$2F/$30/$14`, ~23K) into `routines`, `ecu_hwnr` part numbers into `ecus`, and `347` `ds2_fault` into `dtcs`.
   - `VAG`: extract `vagdroid` **50** `S` Security Access entries into `seedkey_refs`, `vw-flash` **485** Simos18 parameters into `dids_pids`, `mqb_contitool` `dtc_j533.py` (782 lines MQB J533 24-bit DTCs) into `dtcs`, and `wp28_odx_hunt/extratone-obd` (Audi Q8 / Superb iV / Passat ODX & BCM `09` adaptations + long-coding metadata) into `ecus` / `proxi_coding`.
   - `Renault`: route `zoeweb` `0x14`/`0x30` into `routines` and stop putting `zoeweb_test_row` FTBs into `dids_pids`.
   - `Manuals`: wire `turkey_public_manuals.json` (9 manuals) & `ocr_schematics.json` (2 schematics) into `load_manuals()`.
3. **Ingest All Net-New WP28 & WP29 Staged Datasets + Reconcile `file_ledger`:**
   - `data/stellantis/wp28_proxi_hunt/` (`+23` net-new PROXI bytes -> `56` total indices, `fca_uds_write_routines_wp28.json`, `baccable/UDS_parameters.xlsx` 109 DIDs)
   - `data/staged/wp28_write_routines/` (`BSI_Write_Bench.csv`, `espmk100-uds.csv`, `ford_uds_studio`, `sid206-toolkit`)
   - `data/staged/wp29_euro_lcv/` (`mes_adapter_pinout_and_models_wp29.json`, `opel_psa_platform_bridge_wp29.json`, GitLab `GMLanDebug` +222 CAN IDs, GM A2L +604 Mode `$1A`/`$22` DIDs, `eobd1260` 320 ECU profiles)
   - `data/staged/wp29_asian_ford_years/` (`mondeo-mk4-tdci-obd`, `FORD_LAB` 15 modules, `opendbc_ecu_year_map.json`)
4. **Quarantine / Tag ALL Synthetic Placeholders (`tier = 'synthetic_placeholder'`):**
   - `erdesigns-delphi-obd` `0x0301..0x0305` routines, `openRS_` `CAN_0XTBD_*`, `beemuu` `[UNVERIFIED placeholder]`, `zoeweb` `DUMMY`, `mazda3` `FFFFFF MZ Dummy`, `gds4all/TESTN0.xml` — never callable on a real vehicle!

### 2.4 Close the `"not wired / deferred"` `QUARANTINED` Loophole Forever (~600 Real Local Files)
1. **Hard Gate in `tools/sync_data.py --strict` + `tools/test_unified_sqlite.py`:**
   - **FORBID** `"not wired"` and `"deferred"` in `file_ledger.reason` (`exit != 0` if `SELECT COUNT(*) FROM file_ledger WHERE status='QUARANTINED' AND (reason LIKE '%not wired%' OR reason LIKE '%deferred%') > 0`).
   - `QUARANTINED` is ONLY legal for genuinely empty (`0` bytes / `0` records / hollow `commands=[]` / header-only CSV / `{}` stub) or genuinely malformed/corrupt syntax (`libmut/requestID.xml`), whereas UI/hardware BOM/board config JSON/CSVs (`cansult/bom.csv`, `esp32-c6-mini-1-n4.json`, `dashboard_layout.json`) belong in `NON_DATA_CODE` and vehicle log captures (`openhaldex-c6/documents/vehicle-logs/*.csv`, `BETSY/captures/*.json`) belong in `RAW_TRACE`.
2. **Ingest EVERY Real Diagnostic File Previously Cheat-Quarantined as `"not wired"`:**
   - **All DTC JSON/SQLite/CSV sets:** `provrb-obdium/backend/data/code-descriptions.sqlite` (`4,655` DTCs), `mytrile-obd-dtc` (`3,070` DTCs), `pyobd/.../dtc_codes.json` (`2,066`), `erdesigns` `_shared/dtc-extended-generic.json` (`2,460`) + `oem/*/dtcs.json` + `ev-battery/*.json`, `battery-emulator` (`bmw_i3`, `tesla_model3y`, `kia_egmp`, `nissan_ariya`, `mg_dtc`, `cmfa_dacia_spring`), `libre_honda.json`, `kierandrewett_lexus.json`, `ford/dtc/mazda.json`, `staged/troublecodes_net/*.json`, `lucasveneno-dtc/.../j1939_master.json`, `stellantis/pypsadiag/data/DTCFailureType.json`, `sensei-caruspex/tools/dtc/*.csv`.
   - **All PID/DID/CAN/DBC/XLSX sets:** `hyundai/pids/jejusoul/**/*.csv` (`56` EV Torque CSVs with formulas!), `ev/ovms-vehicles` (`44` OVMS JSONs + `vwegolf.dbc`), `honda/opendbc/**/*.dbc` (`8` DBCs), `ford/abraham-dbc/lincoln_mkz.dbc`, `global/css-vehicle-can-dbc-files/dist/obd2-pids.json` & `example-car-uds.dbc`, `ev/dalathegreat-ev-canlogs/.../BMW i3 SME PIDs.xlsx`, `global/talking-with-cars/docs/MKV GTI CAN-BUS data.xlsx`, `gm/wp22_deep_hunt/.../CANsniff.xlsx`, `nissan/leaf-can-bus-messages/canmsgs.xlsx`, `stellantis/wp28_proxi_hunt/baccable/UDS_parameters.xlsx`, `renault/canze-plus/.../Spring/*.csv`, `ev/mg-ev-obd-pid/.../MG ZS EV (Imperial).csv`, `ev/nexon/data/corrections.json`, `openRS_/.../forscan-available-pids.csv`, `maxpfeif-GMLAN/decodeData.csv`, `Charger_uds.csv`, `outlander-2016-4n14.json`, `honda/wp18_deep_hunt/wican-profiles/**/*.json`, `renault/obdb/*/default.json` (flat OBDb), `parhipov` (`suzuki`, `honda`, `china`), `subaru-dit-defs/extras/can/*.{csv,json}`, `stellantis/wp23_deep_hunt` (`stelvio_my20_initial.json`, `Wrangler 4xe` RealDash XML), `accord-can-research` CSV/JSON, `Opel_Astra_H_opc` `knownMess.xml`, `andrewraharjo` `CarLib.xml`.
   - **All ECU / Topology / Label / Manual sets:** all remaining `*/caruspex/**/*.csv` ECU/vehicle tables, `hyundai/gds4all` `SystemTree` XMLs (`518` vehicle->system->commset mappings), `vag/vagdroid` & `gnits-vag-labels` (`221` REDIRECT/CP1252 `.lbl` files), `vag/pyvcds/blocks.json`, `Renault_Studio/.../ecu_capabilities.json`, `staged/manuals_pipeline/*.json` (`archive_146_diag_reports.json`, `turkey_public_manuals.json`, `ocr_schematics.json`).

### 2.5 Permanent Zero-Repeat Web & Local Proof Architecture (`web_url_ledger` + `extraction_audit_ledger` + `tools/url_ledger.py`)
1. **`web_url_ledger` Table in `openlaunch_unified.sqlite` + `tools/url_ledger.py`:**
   - Canonicalize and index all **1,323+ unique scanned URLs**, **599+ GitHub/GitLab/Codeberg repos**, and **286 cloned `.git` folders** across `docs/*.md`, `PLAN.md`, `tools/*.py`, and `data/**/{.git/config,*manifest*.json}`.
   - Columns: `canonical_url PRIMARY KEY`, `domain`, `repo_slug`, `source_type`, `status` (`DOWNLOADED_INGESTED`, `DOWNLOADED_TOOL_OR_REF`, `CHECKED_NO_DATA`, `REJECTED_POLICY`, `DEAD_END_HTTP_OR_PAYWALL`), `local_path`, `sqlite_rows`, `first_seen_in`, `notes`, `updated_at`.
   - Cross-join every `local_path` against `dataset_ledger` & `file_ledger` so any downloaded repo with `0` rows that isn't explicitly verified `DOWNLOADED_TOOL_OR_REF` fails `tools/url_ledger.py --strict`!
   - CLI commands:
     - `python3 tools/url_ledger.py check <url...>` -> instant `SKIP (already scanned: <status>, rows=<n>)` vs `NEW_URL` so future web agents NEVER re-scan the same URL/repo!
     - `python3 tools/url_ledger.py sync --strict` -> rebuilds `web_url_ledger` + `docs/WEB_URL_LEDGER_SUMMARY.md` and fails if any downloaded data repo is uningested.
   - Codify mandatory `python3 tools/url_ledger.py check` before any web fetch in `.agents/skills/automotive-deep-hunt/SKILL.md` & `AGENTS.md`, and surface `web_url_ledger` totals in `openlaunch-cli data-status`.
2. **`extraction_audit_ledger` Table & Formula Assertions in `tools/test_unified_sqlite.py`:**
   - Assert non-null `formula` coverage thresholds on `OBDb` (`> 80%`), `psa-re` (`> 25%`), `mercedes/cbf_parsed` (`> 40%`), `hondascan` (`> 3,000` equations), `subaru-dit` (`>= 500` PIDs), `ecu_topology` (`>= 2,500` real TX/RX pairs), and `0` `"not wired"` / `"deferred"` `QUARANTINED` files!

---

## Phase 3 — Rewrite `README.md` & `README.tr.md` (100% Honest, Year-by-Year, Zero Fake "100%")
Using [WP28_README_TRUTH_MATRIX.md](WP28_README_TRUTH_MATRIX.md) updated with the exact post-WP29 SQLite/test counts:
1. Replace stale `WP18-B` numbers (`965,827` rows, `240/240` ledger, `967` tests, obsolete "license-less sources blocked" lines) with exact live post-WP29 metrics.
2. Add the **Purchased Hardware Capability & Limit Matrix** (`Vgate vLinker FS USB` + `MultiECUScan 6-Cable Set A1–A6` + `Delphi DS150E` reference comparator — explicitly showing what works out of the box vs what needs `12+8`/`16+32` SGW bypass, `FT232RL KKL`, `SW-CAN`, `CAN-FD`, or `ENET`).
3. Add the **12-Brand × 4-Era (`<2004`, `2004–2017`, `2018–2023`, `2024–2026`) Honest Capability Matrix** covering **Read DTC/Live**, **Clear DTC**, **Active Service/Routines/Actuators**, **Coding/PROXI**, **Adapter/Cable**, and explicit status badges (`✅ Sim/Cross-Test Proven Protocol` · `🟡 OEM/Community Data Ready — Unverified on Real Car (vehicle_verified:0)` · `🔴 Physical SGW / SFD2 / Proprietary OEM Limit`), including platform twins (`Doblo K9 = PSA`, `Movano C = Fiat Ducato X290`, `Corsa F/Astra L = PSA`, `Transit Connect 2022+ = VW MQB`, `Proace = PSA`, `Townstar = Renault`) and honest zero-OEM-data status for `Togg`.
