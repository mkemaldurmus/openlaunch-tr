# WP21 Independent Read-Only Local Audit (`EXTERNAL_TOOL` + `NO_USABLE_DATA`)

Independent, exhaustive, strictly read-only audit of all **45 `EXTERNAL_TOOL`** and **27 `NO_USABLE_DATA`** entries (72 total) listed in `data/openlaunch_unified.sqlite` → `dataset_ledger` (snapshot `synced_at: 2026-12-26T21:06:58Z`).

No files under `data/`, `.rs`, `tools/`, `PLAN.md`, `AGENTS.md`, or `openlaunch_unified.sqlite` were modified.

---

## Executive Summary

| Verdict | Count | Highlights |
|---|---|---|
| **`EXTRACT`** | **9** | `stellantis/x290-body-can`, `global/volvo-ddd`, `global/volvo-can`, `bmw/refs`, `stellantis/esco-ev-obd-scanner` (missed `volvo-v70-2008.json`), `bmw/bimmer-json`, `vag/vw-eup-obd-can-logs` (2 CarScanner PID CSVs), `test_tools/uds_emulators` (3 extra DBCs: Hyundai/Kia UDS, VW/Skoda/Audi UDS, SCU), `bmw/node-bmw-ref` (`e90-tool32-ids.csv`, `module-diag-ids.csv`, `fmt-bus-lib-clean.csv`) |
| **`LOW_VALUE_REF`** | **9** | `ev/byd-dolphin-hacking`, `ev/battery-emulator`, `ford/abraham-dbc` (`lincoln_mkz.dbc`), `vag/mcd-diag-rs` (2 fixture `.odx`), `vag/mqb-steering-controller` (LIN logs), `mercedes/7226ctrl`, `mercedes/openstar`, `mercedes/caesar-suite`, `bmw/ediabaslib` (test `.prg` + `devices.db` + `Localization.xml`) |
| **`DUPLICATE`** | **9** | `bmw/bmw-f`, `bmw/bmw-coding`, `global/automotive9-dtc-codes`, `global/pyobd` (`dtc_codes.json`: 2,066 DTCs, 0 new), `mercedes/cbf_parsed`, `mercedes/open-vehicle-diag` (`codes.rs`: 3,071 DTCs, 0 new), `stellantis/psa-ecu`, `stellantis/psa-re`, `bmw/ediabaslib` (`ActivityCommon.cs`: 774 DTCs, 0 new — noted separately below) |
| **`TRUE_NON_DATA`** | **46** | `toyota/gon7187-techstream` (148,433 `OPEN` / 38 `implemented` tracking items), `ford/van-hack-transit`, all pure firmware/tool/test-harness/doc/empty/venv folders |

> Note: `bmw/ediabaslib` is counted once in the 72-row table as **`LOW_VALUE_REF`** (its 774 DTCs in `ActivityCommon.cs` are `DUPLICATE`: **0 new** vs SQLite's 149,384 distinct DTC codes).

---

## 1. Deep-Dive Audit of the 7 Focus Candidates

### 1.1 `stellantis/x290-body-can` (1.2 MB, 14 non-git files) — **`EXTRACT`**
- **Platform:** 2018 Citroën Jumper L4 / Fiat Ducato / Peugeot Boxer (X290 body CAN, **50 kbit/s, 29-bit extended IDs**, OBD pins 6/14).
- **Exact usable files:**
  - `docs/CAN_SIGNALS.md` (8,697 B) — structured table of **34+ decoded signals** (confirmed vs marked tests / OBD-II).
  - `tools/decode.py` (6,453 B) — **14 decoder functions** mapped to 29-bit frame IDs (`0x8014000`, `0x6214000`, `0x2214000`, `0x2294000`, `0x621401A`, `0x4214001`, `0x4394000`, `0x63D4000`, `0xA014003`, `0xC054003`, `0xC214003`, `0x6314018`, `0x631401B`, `0x6314000`) + 6-speed gear ratio inference.
  - `docs/OBD_AND_DPF.md` (6,035 B) — **32 advertised Mode 01 PIDs** on 29-bit ECU `18DAF110`, support bitmaps, DPF ΔP loading index formula, and fuel-confirmed regeneration detection method.
  - `samples/2026-11-13-marked-tests.csv.gz` (649,892 B) — **101,991 real CAN frames** (great replay fixture).
- **SQLite overlap check:** **0 / 20** primary X290 29-bit CAN IDs exist in `can_messages.identifier`.
- **Recommendation:** Write a small extractor to ingest all decoded X290 frames/signals into `can_messages` (`brand='Stellantis/FCA/PSA'`, `bus='X290 Body CAN 50k 29-bit'`, `vehicle_verified=false`) and keep `samples/2026-11-13-marked-tests.csv.gz` as a replay fixture.

### 1.2 `ford/van-hack-transit` (0.4 MB, 18 non-git files) — **`TRUE_NON_DATA`**
- **Contents:** Hobby Python scripts attempting to query FordPass API (`connectedcar`), read standard OBD-II via `python-obd` (`obd_test.py`: speed, RPM, throttle, runtime, fuel level, `GET_DTC`), enumerate COM/USB ports, and a PyQt5 UI stub. `read_canbus.py` is **0 bytes**.
- **Diagnostic tables:** **0** custom DIDs, **0** custom CAN IDs, **0** DTC tables.
- **Note:** `README.md` mentions FORScan's `CELL_SIGNAL` PID on the TCU conceptually, with a screenshot (`images/forscan_TCU_cell_signal.PNG`), but provides no hex DID or formula.

### 1.3 `ev/byd-dolphin-hacking` (15.2 MB, 192 non-git files) — **`LOW_VALUE_REF`**
- **Contents:** DiLink 3.0 (Android 10, QCM6125) infotainment research, APK extracts (`DiCarServer_extracted/`), 13 `.proto` files (mostly ADAS/maps/energy settings), browser exploit tooling (`tools/browser-exploit/`), Java ADB probes (`scripts/BydMcuProbe.java`, etc.).
- **Diagnostic data actually present (`docs/driver-display.md`):**
  - BYD internal `DiagnoseManager` UDS-over-MCU bridge frame format (`BYDAutoOtaDevice` `0xAA000140` / `0x99000140`).
  - **6 CAN domains** (Smart Entry, Body, Energy, Chassis, ADAS, Body 2).
  - **3 ECU request/response CAN ID pairs:** Left domain `0x720`/`0x728`, Right domain `0x747`/`0x74F`, IPB `0x782`/`0x78A`.
  - **2 UDS commands:** `3E 80` (Tester Present), `10 05` (Extended Session).
- **Missing:** Explicitly states *"UDS service IDs for feature coding — NOT YET KNOWN."* **0** bulk DID/DTC/DBC tables.
- **Recommendation:** Do **not** build an ingestor. Optionally add the 3 CAN ID pairs + frame-format note as reference documentation only.

### 1.4 `mercedes/7226ctrl` (21 MB, 66 non-git files) — **`LOW_VALUE_REF`**
- **Contents:** Standalone Arduino/STM32 hardware controller firmware + KiCad/Gerber PCB zips (`pcb/revH.zip`, `revI.zip`, `revK.zip`, `bom_*.xls`) for Mercedes 722.6 automatic transmission solenoid/pressure control.
- **README explicitly states:** *"Canbus interface is also supported on pcb but I have not yet utilized in any meaningful fashion."*
- **Source scan:** **0** 11-bit CAN ID hex constants in `.h`/`.cpp`/`.ino`.
- **Other files:** `dataviz/backend/ajo.csv` (326 KB) is a semicolon-delimited raw analog/sensor log (no header, no CAN/UDS frames).
- **Recommendation:** Keep as hardware/transmission reference only; **0** diagnostic table extraction value.

### 1.5 `global/volvo-ddd` (14.3 MB, 41 non-git files) — **`EXTRACT`**
- **Contents:** Arduino Due dual-CAN display firmware for Volvo P2 (2005 XC70 `B5254T2` / `AW55` US).
- **High-value file:** `data/2005_xc70_b5254t2_aw55_us.h` (13,672 B):
  - **7 declared modules:** `ECM` (`0x7A`, `0x01200021`, HS), `TCM` (`0x6E`, `0x01200005`, HS), `DEM` (`0x1A`, `0x01204001`, HS), `REM` (`0x46`, `0x00800401`, LS), `SWM` (`0x00`, `0x0131726C`, LS), `CEM` (`0x00`, `0x02803008`, LS), `CCM` (`0x29`, `0x00801001`, LS).
  - **51 declared sensors**, of which **42 have real KWP/Volvo-UDS diagnostic request byte arrays** (`0xA6`/`0xA5` requests) with exact C scaling formulas (coolant, boost, MAF, STFT/LTFT, VVT angles, fuel pressure/duty, ATF temp, S1–S5 solenoids, SLT/SLS/SLU currents, Haldex oil pressure/temp, CCM evap/cabin/blower).
- **Recommendation:** Extract the 7 modules + 42 real DID/formula definitions into `ecus` and `dids_pids` (`brand='Volvo'`, `vehicle='2005 XC70 B5254T2 AW55'`, `vehicle_verified=false`).

### 1.6 `global/volvo-can` (9.4 MB, 30 non-git files) — **`EXTRACT`**
- **Contents:** Arduino Nano/MCP2515 firmware + KiCad schematic + 6 decoded module bitfield notes.
- **Exact usable files:**
  - `VolvoCan/include/VolvoCan.h` (6,858 B) & `doc/VolvoModules/{ccm,cem,gearbox,lsm,rem,swm}.txt`.
  - **6 decoded 29-bit Volvo CAN frames:** `0x3003028` (Gearbox), `0x00E00442` (CCM), `0x01E0522E` (REM parking distance), `0x00617FF8` (CEM key/lights), `0x00404066` (SWM steering buttons), `0x02605020` (LSM brightness).
- **SQLite overlap check:** **0 / 6** CAN IDs exist in `can_messages.identifier`.
- **Recommendation:** Extract all 6 decoded 29-bit frames + bitfield descriptions into `can_messages` (`brand='Volvo'`, `vehicle_verified=false`).

### 1.7 `bmw/refs` (1.8 MB, 16 non-git files) — **`EXTRACT`**
- **Exact usable files:**
  - `ediabaslib/VehicleSeries.xml` (1,636,216 B, version `4.62.30`) — **245 BMW series, 322 VSI variants, 16,923 ECU entries** (diagnostic address `DA`, name `Nm`, SGBD/group `GS`, bus type `BT`).
  - `opendiag/bmw-chassis.json` (99,336 B) — **124 chassis records** (models, years, engine families, transport).
  - `opendiag/bmw-modules.json` (17,813 B) — **50 module diagnostic addresses** (`E`-series focus, confidence/source metadata).
  - `idrive7_dpf_app/kit_runtime_ecus.js` (1,257 B) — compact G20/F-series diagnostic address → name map.
  - `ediabaslib/{E61,E90,G31}_*.ccpage` (5 files) — EDIABAS DeepOBD sample job pages.
  - `opendiag/dtc-sources-bmw.md` (54 KB) — research memo only (no fault texts).
- **SQLite check:** `ecus` currently has 9,911 rows matching `%BMW%`, and `sources` has **0** hits for `VehicleSeries.xml` or `bmw/refs`.
- **Recommendation:** Parse `ediabaslib/VehicleSeries.xml` (16,923 ECU entries) + `opendiag/bmw-modules.json` + `kit_runtime_ecus.js` into `ecus` (deduplicated against existing BMW rows, preserving `version=4.62.30` and `vehicle_verified=false`).

### 1.8 `toyota/gon7187-techstream` (142 MB, 468 non-git files) — **`TRUE_NON_DATA`**
- **Verified JSON contents (`docs/native-operations.json`, 37.4 MB):**
  - `schema`: `techstream-native-operations-v1`
  - `universe`: 2,454 binary DLL/EXE entries
  - `operations`: **148,471** total status entries → **`148,433 OPEN`**, **`38 implemented`** (tracking reverse-engineering tasks, **not** diagnostic DIDs/DTCs/formulas).
  - `claims`: 6 items; `contracts`: 171 items.
- **Other JSONs:** `graphify-out/graph.json` (47.6 MB code call-graph), `graphify-out/source-manifest.json` (67 KB), `docs/offline-coverage.json` (27 KB), and 7 tiny session examples (242 B–4.3 KB).
- **Python source check (all 296 `.py` files):** Only **34 quoted DTC code literals** in total, overwhelmingly inside unit tests (`tests/test_toyota_session.py`: 12, `tests/test_diagnostics.py`: 9, etc.; `techstream.py`: 2).
- **Conclusion:** Ledger label is accurate. **Zero** bulk diagnostic DTC/DID/formula database exists here.

---

## 2. Hidden Data Discovered in the Sweep of the Other 64 Folders

### 2.1 High-Value `EXTRACT` Candidates Found Outside the Focus List

| Dataset | Verdict | Exact File(s) | Verified Counts & SQLite Overlap |
|---|---|---|---|
| `stellantis/esco-ev-obd-scanner` | **`EXTRACT`** | `EscoEvObdScanner/cars/volvo-v70-2008.json` (54 KB, `CC-BY-4.0`) | **MISSED!** Other 3 car JSONs (`kia-eniro.json`, `kia-niro-ev-2022.json`, `stellantis-ecmp.json`) are already in SQLite under `esco-ev-obd/`. `volvo-v70-2008.json` is **NOT** in SQLite: **4 ECUs** (`ecm` 0x7E0, `cem` 0x726, `abs` 0x760, `epb` 0x756), **65 DIDs** (40+9+10+6), **22 discovered DIDs**, **6 live PIDs**. |
| `bmw/bimmer-json` | **`EXTRACT`** | `assets/example/{me9_4n,mev9n46,ms430ds0}_output_full.json` | **90 KWP/DS2 requests, 432 parameters** across 3 BMW DMEs (`me9_4n`: 5/41, `mev9n46`: 42/216, `ms430ds0`: 43/175). Not in SQLite `sources`. |
| `test_tools/uds_emulators` | **`EXTRACT`** | `EcuBus-Pro/test/dbc/can1-hyundai-kia-uds-v2.4.dbc` (9.7 KB)<br>`EcuBus-Pro/test/dbc/can1-vw-skoda-audi-uds-v2.5.dbc` (4.7 KB)<br>`EcuBus-Pro/test/dbc/SCU.dbc` (48.9 KB) | `can1-hyundai-kia-uds-v2.4.dbc`: **3 BO_ / 71 SG_** (0 hits in SQLite).<br>`can1-vw-skoda-audi-uds-v2.5.dbc`: **4 BO_ / 27 SG_** (0 hits in SQLite).<br>`SCU.dbc`: **28 BO_ / 151 SG_**.<br>*(Note: `Model3CAN.dbc` is already indexed twice from `css-vehicle-can-dbc-files` and `opendbc`.)* |
| `vag/vw-eup-obd-can-logs` | **`EXTRACT`** | `carscanner.csv` (2.5 KB), `carscanner_7E5.csv` (1.4 KB) | **51 VAG e-Up Mode 22 PIDs** (34 on `7E0`, 17 on `7E5`) with scaling equations & units. (Rest of folder is raw `.asc` replay logs.) |
| `bmw/node-bmw-ref` | **`EXTRACT`** | `canbus/e90-tool32-ids.csv` (24 KB, 408 lines)<br>`canbus/module-diag-ids.csv` (658 B, 68 lines)<br>`ibus/fmt-bus-lib-clean.csv` (255 KB, 2,873 lines) | Clean structured CSV tables of BMW E90 Tool32 ARBIDs, 67 module diagnostic addresses, and I-Bus messages. |

### 2.2 Notable `LOW_VALUE_REF` / `DUPLICATE` Findings

- **`mercedes/open-vehicle-diag`** — Source sweep found **3,071 DTCs** in `app_rust/src/commapi/protocols/obd2/codes.rs`. Overlap check: **`0 NOT in SQLite`** (100% duplicate of our 149,384 distinct DTC codes).
- **`bmw/ediabaslib`** — Source sweep found **774 DTCs** in `BmwDeepObd/ActivityCommon.cs`. Overlap check: **`0 NOT in SQLite`** (100% duplicate). Also holds 7 test `.prg` files, `devices.db` (2.18 MB), and `BMW.Rheingold.CoreFramework.Localization.Localization.xml` (5.39 MB localization XML — low diagnostic value).
- **`global/pyobd`** — Found `pyOBD-Mobile/PyOBDMobile/Resources/dtc_codes.json` (119 KB, **2,066 DTCs**). Overlap check: **`0 NOT in SQLite`** (100% duplicate).
- **`ev/battery-emulator`** — Contains **68 EV battery pack CAN decoder `.cpp` files** under `Software/src/battery/` (756 unique 3-hex-digit constants). Rich reference if OpenLaunch later adds an EV BMS pack-level CAN parser, but C++ code (not data tables).
- **`ford/abraham-dbc`** — Contains `lincoln_mkz.dbc` (1.88 KB): **1 message (`BO_ 131 Misc_Report`), 11 signals** (EPAS/cruise/high-beam buttons). Tiny; low priority.
- **`vag/mcd-diag-rs`** — 2 small ODX test fixtures (`legacy.odx` 6.3 KB, `modern.odx` 3.4 KB) — test fixtures only.
- **`vag/mqb-steering-controller`** — Contains 2 `.csv` + ~58 LIN monitor JSON snippets + 190 firmware `.bin` files — hardware/LIN reference only.

---

## 3. Complete Verdict Table (All 72 Entries)

### 3.1 `EXTERNAL_TOOL` (45 entries)

| Dataset | Verdict | Key Finding |
|---|---|---|
| `bmw/bimmer-json` | `EXTRACT` | 3 BMW DME full JSONs: 90 KWP/DS2 requests, 432 params |
| `bmw/ediabaslib` | `LOW_VALUE_REF` | 7 test `.prg`, `devices.db`, Localization XML; 774 DTCs in `ActivityCommon.cs` are **0 new** (`DUPLICATE`) |
| `bmw/refs` | `EXTRACT` | `VehicleSeries.xml` (245 series / 322 VSI / 16,923 ECUs), `bmw-chassis.json` (124), `bmw-modules.json` (50), `kit_runtime_ecus.js` |
| `ev/battery-emulator` | `LOW_VALUE_REF` | 68 EV BMS `.cpp` CAN decoders in `Software/src/battery/` (reference code) |
| `ev/byd-dolphin-hacking` | `LOW_VALUE_REF` | UDS bridge frame format + 6 domains + 3 CAN ID pairs (`0x720/728`, `0x747/74F`, `0x782/78A`) in `driver-display.md`; no DID/DTC tables |
| `ev/refs` | `TRUE_NON_DATA` | 10 C++ header snippets |
| `ev/saic-python-client-ng` | `TRUE_NON_DATA` | Cloud API Python client (0 DTC, 1 hex3) |
| `ford/elm327-obd-for-mac` | `TRUE_NON_DATA` | Rust ELM327 bridge (12 DTC, 47 hex3) |
| `ford/van-hack-transit` | `TRUE_NON_DATA` | Hobby FordPass/python-obd scripts; `read_canbus.py` empty |
| `global/karlyamashita-can` | `TRUE_NON_DATA` | STM32 CAN firmware library |
| `global/opendbc-car` | `TRUE_NON_DATA` | Python car fingerprint code (runtime-consumed by Rust) |
| `global/pyobd` | `DUPLICATE` | `dtc_codes.json` has 2,066 DTCs — **0 NOT in SQLite** |
| `global/volvo-can` | `EXTRACT` | 6 decoded 29-bit Volvo CAN frames (**0/6** in SQLite) |
| `global/volvo-ddd` | `EXTRACT` | `2005_xc70_b5254t2_aw55_us.h`: 7 modules, 51 sensors (42 real DIDs + C formulas) |
| `gm/gocan` | `TRUE_NON_DATA` | Go CAN adapter tool |
| `honda/honda-diagnostic-suite` | `TRUE_NON_DATA` | Rust app source (13 DTC, 13 hex3) |
| `hyundai/hyundai-can` | `TRUE_NON_DATA` | Python receiver + 393 B `receive.ini` |
| `lada/carlab` | `TRUE_NON_DATA` | TS source ref; derived DTCs already in `lada/dtc` |
| `mercedes/7226ctrl` | `LOW_VALUE_REF` | 722.6 gearbox PCB/firmware; CAN unused; 0 hex3 CAN IDs |
| `mercedes/caesar-suite` | `LOW_VALUE_REF` | CBF parser library/tooling (no `.cbf` data) |
| `mercedes/mbseedkey` | `TRUE_NON_DATA` | C++/QML seed-key tool |
| `mercedes/open-vehicle-diag` | `DUPLICATE` | Rust tool; `codes.rs` has 3,071 DTCs — **0 NOT in SQLite** |
| `mercedes/openstar` | `LOW_VALUE_REF` | 5 small Rust snippet files |
| `nissan/community` | `TRUE_NON_DATA` | 4 Rust Consult source files |
| `nissan/nisprog` | `TRUE_NON_DATA` | C flash tool + 2 tiny `.ini` |
| `renault/cansee` | `TRUE_NON_DATA` | ESP32 CANSee firmware |
| `renault/pyclip` | `TRUE_NON_DATA` | Python diagnostic tool (no data tables) |
| `renault/pyren` | `TRUE_NON_DATA` | Python diagnostic tool (no data tables) |
| `renault/pyren-obd2` | `TRUE_NON_DATA` | Python diagnostic tool (no data tables) |
| `stellantis/alfix` | `TRUE_NON_DATA` | 10 small scripts/files |
| `stellantis/esco-ev-obd-scanner` | `EXTRACT` | `volvo-v70-2008.json` (CC-BY-4.0: 4 ECUs, 65+22 DIDs) **was missed** when copying the other 3 JSONs |
| `stellantis/fiatmon` | `TRUE_NON_DATA` | STM32 firmware (Eclipse XML configs only) |
| `stellantis/x290-body-can` | `EXTRACT` | 34+ decoded 29-bit body CAN signals, 14 `decode.py` decoders (**0/20** in SQLite), 32 Mode 01 PIDs/DPF guide, 101,991-line CSV.gz |
| `test_tools/can-utils` | `TRUE_NON_DATA` | C CLI utilities |
| `test_tools/conformance` | `TRUE_NON_DATA` | ISO-TP conformance test suites |
| `test_tools/elm_kline_doip` | `TRUE_NON_DATA` | Emulators + small test scenario JSONs (`bmw_g30.json` 4 KB) |
| `test_tools/fuzz_replay` | `TRUE_NON_DATA` | UDS fuzz/replay tooling |
| `test_tools/j2534_seedkey_win` | `TRUE_NON_DATA` | Windows J2534/seed-key tooling (Tauri/C# JSON configs) |
| `test_tools/uds_emulators` | `EXTRACT` | 3 unindexed DBCs (`can1-hyundai-kia-uds-v2.4.dbc`, `can1-vw-skoda-audi-uds-v2.5.dbc`, `SCU.dbc`) + 6 `.pdx` test fixtures (`Model3CAN.dbc` is duplicate) |
| `toyota/ddb2cat` | `TRUE_NON_DATA` | Python `.ddb` converter tool |
| `toyota/gon7187-techstream` | `TRUE_NON_DATA` | `native-operations.json`: 148,433 `OPEN` / 38 `implemented` tracking items; 34 quoted DTCs in test `.py` |
| `vag/mcd-diag-rs` | `LOW_VALUE_REF` | 2 tiny `.odx` test fixtures (`legacy.odx`, `modern.odx`) |
| `vag/mqb-steering-controller` | `LOW_VALUE_REF` | 190 `.bin` + LIN monitor CSV/JSON logs |
| `vag/pyvcds` | `TRUE_NON_DATA` | 5 snippet/note files (`blocks.json` 414 B) |
| `vag/vag-looker` | `TRUE_NON_DATA` | JS web app source (only `package.json`/`package-lock.json`) |

### 3.2 `NO_USABLE_DATA` (27 entries)

| Dataset | Verdict | Key Finding |
|---|---|---|
| `(root)` | `TRUE_NON_DATA` | Generated `openlaunch_unified.sqlite` output |
| `bmw/bmw-coding` | `DUPLICATE` | NCS `.TRC` traces; summarized in `bmw.sqlite` |
| `bmw/bmw-f` | `DUPLICATE` | 21 FDL cheat XMLs; already in `bmw.sqlite` (`fdl_code`) |
| `bmw/diesel-x5m` | `TRUE_NON_DATA` | Raw `.trc` CAN logs |
| `bmw/klemme15` | `TRUE_NON_DATA` | 16 UI localization JSONs |
| `bmw/node-bmw-ref` | `EXTRACT` | `e90-tool32-ids.csv` (408 rows), `module-diag-ids.csv` (68 rows), `fmt-bus-lib-clean.csv` (2,873 rows) |
| `bmw/pids` | `TRUE_NON_DATA` | `parhipov_cars_bmw.json` (`commands=[]`, 0 PIDs) |
| `ford/abraham-dbc` | `LOW_VALUE_REF` | Raw candump logs + tiny `lincoln_mkz.dbc` (1 BO_, 11 SG_) |
| `global/automotive9-dtc-codes` | `DUPLICATE` | Raw copy of `data/automotive9/*.json` (already indexed) |
| `global/volvo-v50-can` | `TRUE_NON_DATA` | 16 raw CAN CSV logs (replay fixtures) |
| `hyundai/refs` | `TRUE_NON_DATA` | LICENSE + README only |
| `lada` | `TRUE_NON_DATA` | `SOURCES.md` only |
| `mercedes/cbf_parsed` | `DUPLICATE` | Build cache JSONs; source `.cbf` already indexed |
| `mercedes/mb-can-bus` | `TRUE_NON_DATA` | README/`.gitattributes` only |
| `mercedes/mercedes-hacking-docs` | `TRUE_NON_DATA` | Markdown/images only |
| `nissan` | `TRUE_NON_DATA` | Single 649 B TXT excerpt |
| `nissan/howroyd-elevate` | `TRUE_NON_DATA` | Vehicle drive-cycle simulation CSV/TSV |
| `staged/awesome-automotive-can-id` | `TRUE_NON_DATA` | Awesome-list markdown |
| `stellantis/psa-ecu` | `DUPLICATE` | Byte-identical 56-file subset of `pypsadiag` |
| `stellantis/psa-re` | `DUPLICATE` | Raw YAML source; parsed JSON already indexed |
| `test_tools` | `TRUE_NON_DATA` | Harness reports (`last_cross_test_report.json`) |
| `test_tools/.venv` | `TRUE_NON_DATA` | Python virtualenv (5,218 files) |
| `toyota` | `TRUE_NON_DATA` | Single Markdown Techstream guide |
| `toyota/toyotamanuals` | `TRUE_NON_DATA` | HTML/CSS skeleton |
| `toyota/wp19_deep_hunt` | `TRUE_NON_DATA` | Empty directory |
| `vag/q8-flexray-dumps` | `TRUE_NON_DATA` | 716 MB raw FlexRay/CAN dumps |
| `vag/vw-eup-obd-can-logs` | `EXTRACT` | `carscanner.csv` (34 PIDs, `7E0`) + `carscanner_7E5.csv` (17 PIDs, `7E5`) — 51 real VAG e-Up Mode 22 PIDs |

---

## 4. Prioritized Action List for OpenCode Main Agent

1. **Quick Win #1 (copy + existing ingestor):** Copy `data/stellantis/esco-ev-obd-scanner/EscoEvObdScanner/cars/volvo-v70-2008.json` (`CC-BY-4.0`) into the existing `esco-ev-obd` PID ingest pipeline → gains **4 ECUs + 65 DIDs + 22 discovered DIDs + 6 live PIDs** for Volvo P3.
2. **Quick Win #2 (new small ingestors, zero SQLite overlap):**
   - `stellantis/x290-body-can/tools/decode.py` + `docs/CAN_SIGNALS.md` → **34+ signals / 14 29-bit frames** (Stellantis Ducato/Boxer/Jumper).
   - `global/volvo-ddd/data/2005_xc70_b5254t2_aw55_us.h` → **7 modules + 42 real DIDs/formulas** (Volvo P2).
   - `global/volvo-can/VolvoCan/include/VolvoCan.h` + `doc/VolvoModules/*.txt` → **6 decoded 29-bit CAN frames**.
3. **Quick Win #3 (CSV / DBC reuse with existing parsers):**
   - `vag/vw-eup-obd-can-logs/carscanner.csv` + `carscanner_7E5.csv` → **51 VAG e-Up Mode 22 PIDs**.
   - `test_tools/uds_emulators/EcuBus-Pro/test/dbc/{can1-hyundai-kia-uds-v2.4.dbc,can1-vw-skoda-audi-uds-v2.5.dbc,SCU.dbc}` → **35 BO_ / 249 SG_**.
4. **Medium Win (ECU & DME maps):**
   - `bmw/refs/ediabaslib/VehicleSeries.xml` (16,923 ECU entries) + `opendiag/bmw-modules.json` (50) + `idrive7_dpf_app/kit_runtime_ecus.js` → enrich `ecus` (dedupe against 9,911 existing BMW rows).
   - `bmw/bimmer-json/assets/example/*_output_full.json` → **90 KWP/DS2 requests / 432 params** (`me9_4n`, `mev9n46`, `ms430ds0`).
   - `bmw/node-bmw-ref/canbus/{e90-tool32-ids.csv,module-diag-ids.csv}` + `ibus/fmt-bus-lib-clean.csv`.
5. **Do NOT waste time on:** `toyota/gon7187-techstream`, `ford/van-hack-transit`, `mercedes/7226ctrl`, `mercedes/open-vehicle-diag/codes.rs` (0 new DTCs), `global/pyobd/dtc_codes.json` (0 new DTCs), `bmw/ediabaslib/ActivityCommon.cs` (0 new DTCs).
