# WP18 Deep ECU Hunt — BMW & Mercedes-Benz

> **Scope:** Personal, non-commercial research & inventory pass for WP18. All downloaded upstream datasets live strictly under gitignored `data/bmw/` and `data/mercedes/`. All records keep `vehicle_verified: false` until verified on real hardware (`SafetyMode::RealReadOnly` / bench ECU). No paywalls, logins, or CAPTCHAs bypassed.

---

## 1. `gediz/bmw-unified-db` (`v1.2.0`) — Downloaded & Verified

- **Source:** `https://github.com/gediz/bmw-unified-db/releases/download/v1.2.0/bmw.sqlite.gz`
- **Local paths:**
  - `/home/kemal/Desktop/openlaunch-tr/data/bmw/bmw-unified-db/bmw.sqlite.gz` (135,593,698 B / 130 MB — `SHA256SUMS` verified `OK`)
  - `/home/kemal/Desktop/openlaunch-tr/data/bmw/bmw-unified-db/bmw.sqlite` (684,425,216 B / 653 MB unpacked)
- **Totals:** **47 tables + 8 views**, **4,883,156 total table rows** (inspected read-only via `sqlite3` URI `mode=ro`).

### Exact Table & View Row Counts

| Category | Table / View | Rows | Key Columns / Notes |
| --- | --- | ---: | --- |
| **ECUs & Chassis** | `ecu_variant` | 3,083 | 2,466 decoded ECUs + 617 stubs; **1,041 KWP, 715 UDS, 4 DS2**, 1,322 unknown/stub |
| | `chassis` | 107 | Includes **50 F/G/I/U-series** chassis (`F01:80`, `G11:46`, `F10:33`, `G05:30`, `F20:24`, `I01:20`, `F15:19`, `F56:16`, `F25:15`, `G30:12`, `G20:6`, `F30:6`, ...) |
| | `chassis_variant` | 1,894 | `chassis, sgbd` |
| | `vehicle_ecu` | 4,140 | E-series + MINI SP-DATEN mapping (`E89:831`, `E60:755`, `E65:552`, `E70:396`, `E46:265`, `R56:224`, ...) |
| | `ecu_alias` | 18,640 | `alias_type, alias, sgbd` |
| | `ecu_node` / `ecu_family_dim` / `ecu_group` | 698 / 660 / 395 | Normalized ECU dimensions |
| | `ecu_bus` / `ecu_engine` / `routing` | 1,735 / 242 / 1,264 | Bus topology, engine mappings, `T_GRTB.PRG` diag addresses |
| **Jobs & UDS/DIDs** | `job` | 121,615 | `sgbd, name, description, mode, uds_services, raw_services` |
| | `job_arg` | 95,415 | `sgbd, job, name, type, comment, ord` |
| | `job_result` | 899,177 | `sgbd, job, name, type, comment, ord` |
| | `uds_service` | 61,829 | `$22` KWP (9,493), `$22` UDS (7,367), `$31` KWP (7,263), `$1A` (4,586), `$30` (3,627), `$2E` KWP/UDS (4,526), `$31` UDS (2,189), `$86` UDS (1,634) |
| | `v_did` (view) | 7,683 | `sgbd, job, service, did, did_norm, standard_name` (e.g., `0x3F30` IDENT) |
| | `uds_did_standard` | 58 | ISO 14229 standard DIDs (`0xF180`–`0xF19E`, etc.) |
| | `ecu_table` / `table_row` | 86,492 / 2,066,853 | Full SGBD lookup tables (`FORTTEXTE`, `FARTTEXTE`, `FUMWELTTEXTE`, etc.) |
| **Faults / DTCs** | `dtc` | 326,161 | Across **1,489 distinct SGBDs**; 16,430 (5.0%) have `location_text_en` (rest German) |
| | `english_dtc` / `english_job` | 192,250 / 358 | From `EnglishEcu` binaries (`bmw-advanced-tools`) |
| | `dtc_env` / `dtc_type` / `dtc_class` | 122,329 / 42,415 / 2,235 | Freeze-frame env params (with `mul/div/add_offset/unit`), fault symptoms, classes |
| | `generic_dtc` / `ds2_fault` / `ds2_job` | 3,071 / 347 / 69 | Standard OBD-II + MS43 DS2 |
| **Coding & FDL** | `coding_variant` | 120,186 | SP-DATEN / NCS CVT chassis-wide coding variants |
| | `coding_label` / `coding_example` / `coding_netto` | 4,651 / 11,957 / 530 | NCS labels, applied E70/E82 TRC examples, NETTODAT |
| | `fdl_code` | 2,674 | F/G/I-series CAFD cheats (`F:1,636`, `G:268`, `F,G:77`, `I:50`, `None:618`) from `packetpilot/bmw-f` |
| | `translation` | 28,595 | German→English coding tokens (NCS Dummy / BMW Coding Tool) |
| **Hardware & Flash** | `ecu_hwnr` | 9,043 | WinKFP hardware part numbers (`hwnr, ecu_type, sgbd, at_hwnr, ep_tsnr`) |
| | `flash_map` | 619 | Reference-only WinKFP flash/program map (NEVER flash) |
| | `option_code` | 15,662 | FA/VO option codes (cars + Motorrad) |
| **Live Data & CAN** | `measurement` / `obd_signal` | 7,291 / 663 | INPA measurement scripts + OBDb CC-BY-SA-4.0 signals |
| | `can_message` / `can_signal` / `can_value` / `can_checksum_algo` | 337 / 218 / 100 / 8 | E8x/E9x `opendbc` + checksum algorithms |
| | `vin_wmi` / `vin_position` / `data_source` / `meta` | 24 / 47 / 20 / 1 | Provenance & VIN decoding |
| **Search & Views** | `search` (FTS5) | 626,998 | Full-text index across ECUs/jobs/DTCs/coding |
| | `v_ecu`, `v_fault`, `v_coding`, `v_coding_all`, `v_measurement`, `v_resolve`, `v_vehicle_ecu` | 3,083 / 326,161 / 120,186 / 134,782 / 7,954 / 18,640 / 4,140 | Pre-joined query views |

**Crucial Deduplication Finding:** Per `bmw.sqlite`'s `data_source` and `meta` tables, `bmw.sqlite` **already ingests and unifies** `data/bmw/ediabasx-docs-sgbd`, `data/bmw/bmw-advanced-tools`, `data/bmw/bmw-f`, `data/bmw/bmw-coding`, `data/bmw/diesel-x5m`, `opendbc` E8x/E9x, and `obdb`. Querying `bmw.sqlite` directly avoids parsing 2.8 GB of raw `.md`/`.prg`/`.ipo`/`.grp` files at runtime!

---

## 2. Audit of Already-Local Unlinked Assets (`data/bmw/` & `data/mercedes/`)

### BMW Local Assets

| Local Path | Size / Files | Content Summary | In `bmw.sqlite`? | WP18 Value |
| --- | --- | --- | --- | --- |
| `data/bmw/ediabasx-docs-sgbd/` | 290.66 MB / 2,472 files (`2,470 .md`) | Full SGBD Markdown docs | **YES** (fully ingested) | Archive/reference only; use `bmw.sqlite` |
| `data/bmw/bmw-advanced-tools/` | 2,500.60 MB / 12,015 files (`3,638 .prg`, `3,241 .ipo`, `914 .grp`, `598 .ini`) | SP-DATEN, WinKFP, INPA, EnglishEcu, `T_GRTB.PRG` | **YES** (metadata/tables ingested) | Binary `.prg` corpus for BEST/2 VM or offline cross-check |
| `data/bmw/ediabaslib/` | 115.64 MB / 4,375 files (`3,214 .cs`, `102 .xml`) | C# EDIABAS/BEST/2 engine, DeepOBD, `BMW.Rheingold.CoreFramework.Localization.xml` (5.39 MB), 3 test `.prg`s | **NO** | Reference protocol/BEST/2 impl + 5.39 MB ISTA localization XML |
| `data/bmw/bmw-f/` | 0.94 MB / 24 files (`21 .xml`) | F/G-series CAFD FDL coding cheat XMLs | **YES** (`fdl_code`, 2,674 rows) | Already in `bmw.sqlite` |
| `data/bmw/bmw-pid-data/` | 0.32 MB / 16 files (`6 .csv`, `7 .h`) | **1,996 modern BMW engine PIDs**: `b48` (326), `b58` (543), `n55` (313), `n63` (247), `s55` (319), `s63` (248) with `Multiply/Divide/Add/Units` | **NO** | **HIGH** — plug directly into WP18 BMW F/G live-data catalog |
| `data/bmw/gtsulaia-bimmercode/` | 20.88 MB / 214 files (`data.json` 19.16 MB, `codes.json` 258 KB) | **9,876 BMW 6-hex-digit fault codes** (`102613`, etc.) in **EN/RU/KA** + 74 generic codes | **NO** | **HIGH** — fills English F/G-series BMW DTC gap (where `bmw.sqlite` is 95% German) |
| `data/bmw/bmw-e65-canbus/` | 5.23 MB / 16 files (`5 .csv`, `2 .pdf`, `1 .ods`) | E65 PT-CAN traces (`pt_can1_keyin_ignon.csv` 1.1 MB), `E65_Codes.ods`, Bosch bus PDFs | **NO** | Medium — E65 CAN signal/replay reference |
| `data/bmw/node-bmw-ref/` | 1.27 MB / 78 files (`63 .txt`, `4 .csv`) | `e90-tool32-ids.csv` (24 KB), I-Bus command libraries (`fmt-bus-lib-clean.csv` 256 KB), E46/E53/E60 CAN/I-Bus notes | **NO** | Medium — E46/E53/E60/E90 Tool32 & I-Bus reference |
| `data/bmw/klemme15/` | 0.15 MB / 22 files (`16 .json`) | App UI strings (`en/faults.json`, `coding.json`, etc.) & README only (no ECU DB) | **NO** | Low — UI reference only |
| `data/bmw/bimmer-json/` | 0.22 MB / 13 files (`7 .json`) | Decompiled B1V→JSON tool + 6 example JSONs (`me9_4n`, `mev9n46`, `ms430ds0`) | **NO** | Low — parser reference |

### Mercedes-Benz Local Assets

| Local Path | Size / Files | Content Summary | WP18 Value |
| --- | --- | --- | --- |
| `data/mercedes/mbux-port/` | 54.06 MB / 431 files | **Decoded CAN bus frame+signal+enum tables**: W204 `BODY_BUS.txt` (5,093 lines / 429 frames), `CHASSIS_BUS.txt` (4,179 lines / 351 frames), `POWERTRAIN.txt` (2,013 lines / 129 frames), `HEADUNIT_BUS.txt` (759 lines / 97 frames), plus `203_b/c.txt` (405 frames) and `215_b/c.txt` (520 frames) = **1,931 decoded frames / 19,047 lines** | **VERY HIGH** — direct parser input for W204/W203/W215 CAN catalogs |
| `data/mercedes/w203-canbus/` | 15.17 MB / 198 files | `DAT_TRANSLATOR/DECODED/` EN+DE tables: **W211/W219 CAN B & C** (545 frames / 4,197 EN lines), **W203/W209 CAN B & C** (405 frames / 2,019 EN lines), **W906 Sprinter CAN B** (35 frames / 233 lines) | **VERY HIGH** — clean structured text, trivial Python/Rust importer |
| `data/mercedes/open-vehicle-diag/` | 2.46 MB / 124 files (`81 .rs`) | Pure **Rust `CBFParser`** + `SCHEMA.md` (OVD JSON v1.0 spec for ECU variants, DTCs, services, params, connections) | **VERY HIGH** — Rust CBF parser + JSON schema already local! |
| `data/mercedes/caesar-suite/` | 9.54 MB / 149 files (`82 .cs`) | C# `Caesar` CBF parser + **`Trafo` (CBF→JSON converter)** + `Diogenes` | **HIGH** — reference/cross-check parser for `.cbf` files |
| `data/mercedes/mercedes-hacking-docs/` | 12.98 MB / 27 files (`10 .md`) | 9 chapters on MB bus protocols, CGW filtering, non-standard UDS IDs, SAM/ECU/ICE architecture | Medium — protocol & addressing guide |
| `data/mercedes/7226ctrl/` | 10.82 MB / 66 files | 722.6 NAG1 TCU open-source controller + `ajo.csv` (327 KB drive log) | Medium — 722.6 TCU CAN/telemetry reference |
| `data/mercedes/w246/` | 0.03 MB / 5 files | W246 `dids.csv` (9.4 KB), `torque_pro_w246.csv` (8.4 KB), `fault-codes.md`, `sensor-map.md` | High (lightweight) — W246 UDS DIDs + DTCs |
| `data/mercedes/mblink/` | 0.08 MB / 5 files | `did-lab.json` (15 KB), `mbsdk-signal-catalog.json` (13 KB), `MERCEDES-ME-DATA-IDS.md` | High (lightweight) — MB UDS DID catalog |
| `data/mercedes/sprinter/` | 0.03 MB / 5 files | W906 `sprinter-w906.md` + `MercedesPidRegistry.kt` (13.6 KB) | High (lightweight) — Sprinter PIDs |
| `data/mercedes/openstar/` & `mbseedkey/` | 0.02 MB & 0.15 MB | `ecu_suppliers.rs`, DAS `thesaur.rs`, `DaimlerBugs.md`, Seed-Key DLL runner | Medium — MB supplier IDs & Seed-Key ref |

---

## 3. Deep Web Hunt Results — New Verified Downloads & Dead Ends

### Newly Downloaded Datasets (all `<100 MB`, under gitignored `wp18_deep_hunt/`)

1. **`data/mercedes/wp18_deep_hunt/mercedes-mcp`** (`Matrix-aas/mercedes-mcp`, MIT, 54.13 MB working tree / 76 MB with `.git`) — **MAJOR FIND**:
   - **21 real Mercedes-Benz `.cbf` binary databases** covering **W204 / W212 / W172 / W166 / R231**:
     `ABR2XT.cbf`, `CGW_212.cbf`, `IC_204.cbf`, `MED177.cbf` (M276/M278/M157 engine), `MPC212.cbf`, `SAMF_172.cbf`, `SAMR_231.cbf`, `SIM271DE20.cbf` (M271 engine), `VGSNAG2.CBF` (722.9 7G-Tronic), `ars310.cbf`, `dmfl_212.cbf`, `dmfr_212.cbf`, `dmrl_212.cbf`, `dmrr_212.cbf`, `eis_204.cbf`, `fscm212.cbf`, `hlc166.cbf`, `hvac_204.cbf`, `pts_212.cbf`, `sccm166.cbf`, `tslm_204.cbf`.
   - **`packages/cbf-core`**: Clean MIT TypeScript CBF binary parser (container, CTF strings, ECU variants, VC domains/fragments/subfragments, scales, presentations) with unit tests.
   - **`packages/knowledge/data/enrichment.json`** (6.88 MB): **4,546 pre-enriched Mercedes CBF coding entries** with English/German/Russian meanings & synonyms!
2. **`data/mercedes/wp18_deep_hunt/vs30-dbc`** (`bistromath/vs30-dbc`, 144 KB):
   - `vs30_canb_psm.dbc`: **21 CAN messages (`BO_`), 61 signals (`SG_`)** for modern Sprinter VS30 (W907/W910) CAN-B PSM bus.
3. **`data/mercedes/wp18_deep_hunt/mercedes-w212-coding`** (`dwisuryon123-hub/mercedes-w212-coding`, MIT, 140 KB):
   - W212 pre-facelift & facelift variant coding table (`CGW212`, `IC212`, etc. domains/parameters).
4. **`data/mercedes/wp18_deep_hunt/c350e-dtc-clear`** (`dvantage/c350e-dtc-clear`, MIT, 284 KB):
   - W205 C350e PHEV CAN/UDS DTC-read/clear C++ reference (`dtc_controller.cpp`, `can_logger.cpp`).
5. **`data/bmw/wp18_deep_hunt/klartext`** (`HadiCherkaoui/klartext`, AGPL-3.0, 2.18 MB / 3.3 MB with `.git`):
   - Native-Rust BMW F-series ENET/HSFZ/UDS stack (`crates/hsfz`, `crates/uds`, `crates/sgbd`, `crates/best/src/exec.rs` 192 KB BEST/2 VM, `crates/semantic/src/catalog.rs` 56 KB) + read-only MCP server. Ships no BMW data itself (architecture & protocol reference).
6. **`data/bmw/wp18_deep_hunt/nbtevo-diag`** (`FreZZZeR/nbtevo-diag`, Apache-2.0, 0.20 MB):
   - Python BMW F30/N57 NBT EVO diagnostics: `sgbd.py` (374 lines) + `signals.py` (316 lines) with live sensor & fault-code definitions.

### Verified Candidate Repos (Not Cloned — Metadata Recorded)
- `CSS-Electronics/vehicle-can-dbc-files` (★28, 13 MB, NOASSERTION): multi-brand OBD2/UDS request lists & DBC templates.
- `ParkWardRR/bmw-ista-llm-bridge` (★16, 1 MB, BlueOak-1.0.0): ISTA `DiagDocDb.sqlite` & XML session bridge (no bundled ISTA DB).
- `egzey0/svietlik` (★25, 64 KB, MIT): BMW light module ENET HSFZ/DoIP UDS TypeScript reference.
- `dvjcodec/Mercedes-Benz-CAN-BUS` (★21, 22 KB, no license): bench CAN-bus starter code.

### Dead Ends & Negative Results (Do Not Re-Search)
- **Public Mercedes `.smr-d` converted JSON dumps:** **0 public repos found** on GitHub or Archive.org (`mercedes smr-d` → 0 hits on GitHub & Archive.org; `OpenVehicleDiag`'s `SMRParser` was previously DMCA-removed; `jglim/ODB` returns **HTTP 404**). Full `.smr-d` / `.cbf` packs (W205/W213/W222) exist only behind login-gated forums (MHHAuto, CarTechnology) or paid Xentry/DTS Monaco installs — not bypassed.
- **Public BMW ISTA `DiagDocDb.sqlite` dumps:** **0 public dumps** on GitHub or Archive.org (`bmw ista sqlite` → 0 hits; `bmw sgbd prg` → 0 hits). All modern open BMW tools (`klartext`, `bmw-ista-llm-bridge`) require user-supplied ISTA files.
- **German/Russian/Polish forum bulk scrapes (`drive2.ru`, `motor-talk.de`, `elektroda.pl`):** Contain scattered single-chassis CAN ID retrofit posts (W204/W212/W205), no downloadable unified JSON/DBC/UDS database.
- **GitHub unauthenticated Search API:** Rate-limited (`HTTP 403`) after ~10 queries/min.

---

## 4. Exact WP18 Integration Steps (Prioritized)

1. **P0 — BMW Unified SQLite Backend (`data/bmw/bmw-unified-db/bmw.sqlite`):**
   - Wire a read-only SQLite adapter (using existing bundled `rusqlite` in `openlaunch-core` or `tools/build_unified_index.py`) pointing to `bmw.sqlite` (optional/explicit path, never auto-loaded in default `health` if slow, or indexed into the unified SQLite DB).
   - Exposes immediately: **3,083 ECUs, 121,615 jobs, 899,177 results, 326,161 DTCs (+ 192,250 English DTCs + 122,329 env params), 61,829 UDS/KWP services, 7,683 DIDs, 120,186 coding variants, 2,674 F/G FDL codes, 9,043 HWNR part numbers**.
   - Avoids duplicating effort parsing `ediabasx-docs-sgbd` (291 MB) and `bmw-advanced-tools` (2.5 GB).
2. **P0 — BMW F/G English Fault Codes + Modern Engine PIDs:**
   - Ingest `data/bmw/gtsulaia-bimmercode/data/data.json` (**9,876 EN/RU/KA 6-hex BMW DTCs**) into the BMW DTC lookup layer to cover modern F/G-series English fault descriptions (`vehicle_verified: false`).
   - Ingest `data/bmw/bmw-pid-data/*.csv` (**1,996 B48/B58/N55/N63/S55/S63 PIDs** with exact `Multiply/Divide/Add/Units`) into the BMW live-data catalog.
3. **P0 — Mercedes CBF → OVD JSON / SQLite Pipeline (21 Real ECUs!):**
   - Run local `data/mercedes/open-vehicle-diag/CBFParser` (Rust) or `data/mercedes/wp18_deep_hunt/mercedes-mcp/packages/cbf-core` (TS) over all **21 `.cbf` files** in `data/mercedes/wp18_deep_hunt/mercedes-mcp/cbf/` (`MED177`, `SIM271DE20`, `VGSNAG2`, `ABR2XT`, `CGW_212`, `IC_204`, `SAMF_172`, `SAMR_231`, `eis_204`, `hvac_204`, etc.) to generate normalized JSON (ECUs, variants, UDS services, DTCs, variant-coding domains) under gitignored `data/mercedes/cbf_parsed/`.
   - Cross-link with `mercedes-mcp/packages/knowledge/data/enrichment.json` (**4,546 EN/DE/RU coding descriptions**).
4. **P1 — Mercedes Decoded CAN Bus Importer (W203/W204/W209/W211/W215/W219/W906/VS30):**
   - Write a single Python stdlib parser in `tools/` to ingest:
     - `data/mercedes/mbux-port/204/*.txt` + `203_*.txt` + `215_*.txt` (**1,931 frames**)
     - `data/mercedes/w203-canbus/DAT_TRANSLATOR/DECODED/*ENGLISH.txt` (**985 frames** across W203/W209/W211/W219/W906)
     - `data/mercedes/wp18_deep_hunt/vs30-dbc/vs30_canb_psm.dbc` (**21 frames / 61 signals**)
     - `data/mercedes/w246/data/dids.csv`, `data/mercedes/mblink/data/mercedes/did-lab.json`, `data/mercedes/sprinter/ttarlov-gauge/.../MercedesPidRegistry.kt`
5. **P2 — BMW ENET/HSFZ & BEST/2 Reference Alignment:**
   - Use `data/bmw/wp18_deep_hunt/klartext` (AGPL-3.0 — study protocol behavior only, do not copy code into non-AGPL crates) and `nbtevo-diag` (Apache-2.0) + `ediabaslib` to cross-verify OpenLaunch's BMW ENET/HSFZ framing and read-only safety gates.
6. **Inventory Ledger Compliance (WP17):**
   - Run `tools/data_inventory.py --strict` after WP18 ingestion to ensure all new files under `data/bmw/bmw-unified-db/`, `data/bmw/wp18_deep_hunt/`, and `data/mercedes/wp18_deep_hunt/` are cleanly labeled (`linked/parsed/reference/binary`) with `skipped=0, unaccounted=0`.
