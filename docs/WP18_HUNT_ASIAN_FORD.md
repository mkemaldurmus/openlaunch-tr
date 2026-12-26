# WP18 Deep ECU Hunt — Asian (Honda, Hyundai/Kia, Toyota) & Ford/Mazda

> **Scope:** Personal, non-commercial research & local corpus audit under gitignored `data/{honda,hyundai,toyota,ford}/`. All imported/derived records remain `vehicle_verified: false` until confirmed on real hardware. No paywalls, logins, or CAPTCHAs bypassed; no upstream `data/` bytes modified.

## Executive Summary

| Brand / Target | Primary Artifact / Repo | Local Path (gitignored) | Size | Key Exact Counts | WP18 Value |
|---|---|---|---:|---|---|
| **Honda** | `huhwhatbruh/HondaDiagnosticSuite` (`hondascan.db`, GPL-3.0) | `data/honda/wp18_deep_hunt/HondaDiagnosticSuite/hondascan/data/hondascan.db` | 20.43 MiB (repo 48 MB) | **17 tables, 164,751 rows**: 182 systems, 118 CAN probe rules, 909 CAN DID packets, 25,833 signal parts (9,987 unique symbols), 36,000 DTCs (5,509 SAE+subcode / 8,325 Honda codes), 16,031 ECU ID patterns, 35,397 help texts | **Tier-0 (Immediate SQLite ingest)** — plaintext SQLite 3 directly in repo! |
| **Hyundai / Kia** | `OpenGK-org/gds4all` (unlicensed public repo) | `data/hyundai/gds4all/` | 208 MB | **2,981 XMLs** (2,975 `systemtree`, `vehiclesdata_HME/KME` = 47 Hyundai + 33 Kia models 1989–2011, `DTCALL-ENG.xml` = 2,892 codes) + **579 LUTs**; **188,697 `dtcitemtree`** (5,705 unique DTCs), **114,309 `currentdatanode`** (5,715 unique titles), **24,852 active tests**, **257,422 `convrule`** | **Tier-0 (Immediate XML/LUT parser)** — covers 31 TR-popular Hyundai/Kia models (i10/i20/i30/Tucson/Elantra/Accent/Getz/Sportage/Ceed/Rio/Cerato) |
| **Hyundai / Kia (2020+)** | `uds-address`, `kona-ev-dbc`, `wican-fw` profiles + existing `hyundai/obdb` | `data/hyundai/wp18_deep_hunt/{uds-address,kona-ev-dbc,wican-profiles}/` | 1.8 MB | `i20 (2021)` 13 UDS ECU addresses + part numbers; Kona EV 16 UDS RX/TX IDs + 4 DBCs; WiCAN 14 HKMC EV/HEV JSONs (386 params); existing `hyundai/obdb` = 72 JSONs (26 TR hits) | **Tier-1 (Modern UDS address + PID layer)** |
| **Toyota / Lexus** | `brlumen/ddb2cat` (MIT), `4piu/toyota-telemetry-tools` (MIT), `Toyota-DDB-Info`, `TechstreamReader` (MIT) + existing `pids/`, `yaris-xp90-repair/`, `gon7187-techstream/`, `obdb/` | `data/toyota/{ddb2cat,wp18_deep_hunt/*,pids,yaris-xp90-repair,gon7187-techstream}/` | ~136 MB total | `ddb2cat` + `TisDatabase.cs` (C# `.ddb` parser, no Toyota `.ddb` shipped); `toyota-telemetry-xa50/signals.csv` = 2,792 signals; `prius` CSVs = 405 rows; `obd2-logger` = 40 PIDs; `yaris-xp90` = 93 DTCs; `wican` = 5 JSONs (120 params); existing `toyota/obdb` = 93 JSONs (20 TR hits) | **Tier-1 (Import local CSV/JSON/OBDb + keep `.ddb` importer ready for user-supplied Techstream DB)** |
| **Ford / Mazda** | Existing `cyanlabs`, `libretuner-mazda`, `asbuilt-explorer`, `apim-asbuilt-decode`, `asbuilt-browser`, `obdb/` + new `synemu3`, `wican-profiles`, `forscan_spreadsheets_index.md` | `data/ford/{cyanlabs,libretuner-mazda,asbuilt-*,apim-asbuilt-decode,wp18_deep_hunt/*}/` | ~21 MB total | `libretuner-mazda/codes.xml` = **6,665 DTCs** + 50 Mazda ECU JSONs; `cyanlabs` = 55 modules / 221 As-Built blocks; `asbuilt-explorer` = 18 FORScan CSVs (1,656 rows); `asbuilt-browser` = 87 hex module IDs; `apim-asbuilt-decode` = 7,761-line SYNC 3 decoder; `wican` = Focus RS Mk3 + Transit 2022 + Mazda EZ-6 (38 params); existing `ford/obdb` = 65 JSONs (13 TR hits) | **Tier-1 (DTC + As-Built + OBDb/WiCAN UDS PIDs)** |

---

## 1. Honda: `huhwhatbruh/HondaDiagnosticSuite` (`hondascan.db`)

- **Downloaded path:** `/home/kemal/Desktop/openlaunch-tr/data/honda/wp18_deep_hunt/HondaDiagnosticSuite/` (48 MB; license: **GPL-3.0**)
- **Comparison with existing repo:** Existing `data/honda/honda-diagnostic-suite/` did **not** contain `hondascan/data/hondascan.db`; the fresh clone contains the full **21,422,080-byte (20.43 MiB)** database.
- **Format & Encryption Analysis (`dbcrypt.rs` + `release-key.txt`):**
  - The repository ships **plaintext SQLite 3** (`SQLite format 3`, 5,230 pages, UTF-8, schema v4) at `hondascan/data/hondascan.db`.
  - SHA-256: `a50f4e3265bfecf016421455d046d74bf5cd93bfe2ba8a978c70683e2b1d05eb`.
  - Release tarballs/zips (e.g. `v0.12.0`) seal the DB as `hondascan.db.enc` using `MAGIC ("HDB2") | nonce(12) | ChaCha20-Poly1305(plaintext, aad="HDB2")` with the public key in `hondascan/release-key.txt` (`ac052f049961ad4222803eb6ee7c3fba1b952674f4618c8934dc5abe333b934a`). Per `dbcrypt.rs`, this is strictly integrity checking, not secrecy; source builds read plain `hondascan.db` directly.
- **Provenance (`meta` table):** `source = 'HDS 3.105.12 decoded tables (hds-xref)'`.
- **Exact Schema & Row Counts (17 tables, 164,751 total rows):**

| Table | Rows | Columns / Purpose |
|---|---:|---|
| `systems` | 182 | `name, display, family, props (JSON: ADDRESS, PROTOCOL_TYPE, DTC_METHOD, ...), type` — families: `VCAN` (67), `VKWP` (58), `HONDA` (55), `VVAG` (2) |
| `can_addresses` | 118 | `address, system_type, rule, db_system_hint` — DID probe rules for ECU auto-identification |
| `can_packets` | 909 | `system, did, size, kind` — 909 unique `(system, did)` packets |
| `can_packet_usage` | 627 | `system, usage ('DataList'...), did` |
| `can_signal_parts` | 25,833 | `system, did, signal, symbol, description, unit, part, offset, mask, converters` — 9,987 unique symbols |
| `converters` | 3,607 | `id, equation, name (formula string), out_unit` |
| `converter_coefficients` | 6,581 | `converter, idx, value` |
| `converter_map` | 11,947 | `converter, idx, x, y` (piecewise linear lookup tables) |
| `converter_states` | 11,448 | `converter, idx, low, high, text, led` (enumerated states) |
| `units` | 99 | `id, name` |
| `dtc` | 36,000 | `system, sae, subcode, honda_code, description, help_key, temporary, priority` — 172 systems, 5,509 distinct `sae-subcode`, 8,325 distinct `honda_code` |
| `diagh_dtc_map` | 1,984 | `system, honda_main, honda_sub, symbol, address, mask` (K-Line/DiagH bitmapped DTCs) |
| `ecus` | 16,031 | `system, id_pattern, name` |
| `help` | 35,397 | `key, text` (function test & diagnostic help guides) |
| `signal_help` | 9,373 | `key, body, stopped` |
| `signal_help_links` | 4,614 | `system, symbol, key` |
| `meta` | 1 | `key, value` |

---

## 2. Hyundai / Kia: `OpenGK-org/gds4all`

- **Downloaded path:** `/home/kemal/Desktop/openlaunch-tr/data/hyundai/gds4all/` (208 MB; license: none specified — public community repo)
- **File Inventory:**
  - `decrypted_xef/`: **2,982 files** total = **2,981 `.xml`** + 1 manifest (`hyundai_gds_decrypted_definitions_filelist.txt`).
    - **2,975** `<systemtree>` ECU definition XMLs
    - **2** `<vehiclesdata>` vehicle trees:
      - `vehiclesdata_HME.xml`: **47 Hyundai models** (1989–2011), **651 unique ECU codes** (`ENGINE` 794, `AT` 771, `AIRBAG` 688, `IMMO` 629, `ABS` 489, `CODE` 473, `EPS` 313, `AIRCON` 239, `ESP` 187, `BCM` 171)
      - `vehiclesdata_KME.xml`: **33 Kia models** (1990–2010), **509 unique ECU codes** (`ENGINE` 510, `AT` 453, `IMMO` 429, `AIRBAG` 416, `CODE` 314, `ABS` 310, `AIRCON` 165, `BCM` 153, `EPS` 109, `ESP` 89)
    - **1** `DTCALL-ENG.xml` (`<dtc-all>`): **2,892 English DTCs** (`P`: 2,087, `C`: 328, `U`: 261, `B`: 216)
    - **1** `CarNameList.xml` (`<CarNameList>`)
    - **2 XML parse quirks** (must handle gracefully or quarantine in WP17/WP18):
      - `DTC-CZE.xml`: invalid XML character reference at line 2954 col 43
      - `KindOfVehicles.xml`: multi-byte encoding (`euc-kr`) rejected by strict UTF-8 ElementTree
  - `Lut/`: **579 lookup tables** (case-mixed extensions: `278 .lut` + `300 .LUT` + `1 .luT` [`232.luT`]) — plain text enum state tables (e.g. `1.lut` = `OFF / ON`).
- **Aggregated Counts Across 2,975 `<systemtree>` XMLs:**
  - `dtcitemtree`: **188,697** total entries (**5,705 unique DTC codes**)
  - `currentdatanode`: **114,309** live data parameter definitions (**5,715 unique titles**)
  - `convrule`: **257,422** scaling/conversion rules
  - `actuationtestnode`: **24,852** active tests (`starttest`/`stoptest`/`endtest`)
  - `ecuinfonode`: **7,075** ECU ID read definitions
  - `commset`: **2,907** protocol blocks — top `protocolid` values: `0x04` (1,272 — ISO 14230/KWP2000 K-Line), `0x06` (578 — ISO 15765 CAN), `0x010001` (525), `0x100003` (189), `0x100005` (82), `0x100022` (33), `0x100020` (25).
- **Turkey-Popular Models Confirmed in `vehiclesdata_HME/KME` (31 models):**
  - Hyundai (21): `ACCENT(X3/LC/MC)`, `ELANTRA(J1/RD/XD/HD)`, `GETZ(TB)`, `i10(PA)`, `i20(PB)`, `i30/ELANTRA NEOS(FD)`, `TUCSON(JM)`, `TUCSON/ix35(LM/EL)`, `SANTAFE(SM/CM)`, `SONATA(Y2/Y3/EF/NF/YF)`, `SANTAMO(M2)`.
  - Kia (10): `Cee'd(ED)`, `CERATO(LD)`, `CERATO/FORTE(TD)`, `PICANTO(SA)`, `RIO(BC/JB)`, `SORENTO(BL/XM)`, `SPORTAGE(KM/AL)`.

---

## 3. Toyota & Ford Existing + Cloned Repos Audit

### 3A. Toyota
1. **`data/toyota/ddb2cat/`** (`brlumen/ddb2cat`, 180 KB, **MIT**):
   - Zero-dependency Python 3.9+ parser for Techstream `<region>/DB/*.ddb` (EU/JP/NA; Okumura LZSS decompression, KWP-on-CAN "P4" `21 LID` verified on 2018 Passo 16 ECUs, UDS "P5" `22 DID` + `19 02` DTCs + gateway `750/xx` parsed). **Ships no `.ddb` data.**
2. **`data/toyota/gon7187-techstream/`** (130.51 MB, **MIT**, 468 files):
   - Reverse-engineering / native-reimplementation workspace for Techstream.
   - **Important audit finding:** `docs/native-operations.json` (36.6 MB, 148,465 entries) is a **reverse-engineering task tracker** of Techstream DLL exports (`status: "OPEN"`), **NOT** a diagnostic PID/DTC catalog! `docs/offline-coverage.json` has 49 protocol operations. Useful for protocol/session reference, **not** a bulk ECU data source.
3. **`data/toyota/yaris-xp90-repair/`** (1.34 MB, **MIT**, 81 files):
   - Python diagnostic toolkit (`diag/`) + repair KB (`repair-kb/`). `repair-kb/engine/DTC_FULL_DATABASE.md` contains **93 unique DTCs** (2,126 lines).
4. **`data/toyota/pids/`** (0.51 MB, 20 files):
   - `toyota-telemetry-xa50/signals.csv`: **2,792** RAV4 XA50 UDS/CAN signals + `PROTOCOL.md`.
   - `prius-gen1-torque/nhw11.csv`: **146** rows; `prius-gen2-torque/nhw20-{metric,us}.csv`: **123 + 136** rows.
   - `obd2-logger/*.json`: **40** entries across Camry 2018+, RAV4 2019+, Lexus RX450hL 2020, Generic Toyota Hybrid.
   - `parhipov_cars_toyota.json` (59.8 KB) + `obdruid/toyota.toml` (24.3 KB).
5. **Existing `data/toyota/obdb/`**: **93 JSON signalsets** (20 Turkey-popular hits: Corolla, Corolla Hybrid, Corolla Cross, Yaris, Yaris Cross, C-HR, Auris, RAV4, Camry, Hilux, Prius).

### 3B. Ford / Mazda
1. **`data/ford/libretuner-mazda/`** (5.83 MB, 124 files, no LICENSE file):
   - `ui/resources/codes.xml` (470.5 KB): **6,665 Ford/Mazda DTC codes** (`<code code="B1200">...</code>`) — high-value immediate DTC ingest!
   - `ui/resources/definitions/`: **50 Mazda ECU JSONs** (Mazdaspeed6 + MX-5 NC; e.g. `mx5_nc/main.json` has 1,026 tuning tables + 576 axes).
2. **`data/ford/cyanlabs/`** (1.39 MB, 2 JSONs):
   - `asbuilt_blocks.json` (1.21 MB, source `cyanlabs.net/asbuilt-db/`): **55 Ford modules, 221 As-Built blocks**.
   - `asbuilt_db.json` (214.6 KB): 55 module metadata entries.
3. **`data/ford/asbuilt-explorer/`** (4.75 MB, 101 files, no LICENSE file):
   - `CustomCSV/`: **18 FORScan As-Built CSVs, 1,656 rows** (Focus ST 2017, Fusion 2G, F-150, Super Duty, Expedition, SJB, CommonCodes).
4. **`data/ford/apim-asbuilt-decode/`** (0.58 MB, **GPL-3.0**):
   - `src/statics.py` (**7,761 lines**, 211 KB) + `src/{apim,asbuilt,encoder}.py` — complete Ford SYNC 3 APIM As-Built bitfield dictionary.
5. **`data/ford/asbuilt-browser/`** (0.30 MB, **MIT**):
   - `src/constants/moduleMapping.ts`: **87 Ford hex module IDs** + checksum/diff logic (`asbuilt.ts`, `checksum.ts`).
6. **Existing `data/ford/obdb/`**: **65 JSON signalsets** (13 Turkey-popular hits: Focus, Fiesta, Kuga, Transit, Transit Custom, Transit Connect, Mondeo, Puma, EcoSport, Ranger).

---

## 4. Deep Web Hunt Results (EN / RU / JA / KO / ZH / GitHub / Archive.org)

### 4A. Newly Downloaded Lightweight Public Finds

| Brand | Repo / Source | Local Path | Size | License | Verified Contents |
|---|---|---|---:|---|---|
| **Toyota** | `4piu/toyota-telemetry-tools` | `data/toyota/wp18_deep_hunt/toyota-telemetry-tools/` | 3.8 MB | MIT | `backends/Telemetry.TisDb/TisDatabase.cs` (24.6 KB C# `.ddb` parser), `docs/protocols.md` (8.4 KB), J2534 log parser (`parse-j2534-log.py`), ISO-TP/UDS/extended addressing tests |
| **Toyota** | `gazlan/Toyota-DDB-Info` | `data/toyota/wp18_deep_hunt/Toyota-DDB-Info/` | 240 KB | None | C++ `.ddb` binary header/layout analyzer (`ddb_info.cpp`) |
| **Toyota** | `Daxxn/TechstreamReader` | `data/toyota/wp18_deep_hunt/TechstreamReader/` | 208 KB | MIT | C# Techstream file reader reference |
| **Toyota** | `meatpiHQ/wican-fw` (Toyota subset) | `data/toyota/wp18_deep_hunt/wican-profiles/toyota/` | 24 KB | GPL-3.0 | 5 JSONs (`bz4x` 99 params, `corolla` 6, `hilux` 1, `rav4` 3, `sienna` 11 = **120 params**) |
| **Hyundai/Kia** | `mdabrowski1990/uds-address` | `data/hyundai/wp18_deep_hunt/uds-address/` | 224 KB | MIT | **Hyundai i20 (2021)** exact UDS CAN addresses + OEM ECU part numbers (**13 ECUs**: ABS, Airbag, BCM, Brake, Engine, Front/Rear Camera, Cluster, Nav, Steering, Antenna, + 2 extra `0x7B3/0x7F1`) |
| **Hyundai/Kia** | `projectgus/kona-ev-dbc` | `data/hyundai/wp18_deep_hunt/kona-ev-dbc/` | 208 KB | MIT/BSD-style | `Diagnostics.md` (**16 UDS RX/TX module IDs**) + 4 DBCs (`pcan.dbc` 43.6 KB, `bcan.dbc`, `ccan.dbc`, `comp_can.dbc`) |
| **Hyundai/Kia** | `meatpiHQ/wican-fw` (sparse `vehicle_profiles`) | `data/hyundai/wp18_deep_hunt/wican-profiles/` | 1.4 MB | GPL-3.0 | 14 Hyundai/Kia/Genesis JSONs (**386 params**: Ioniq 5/6/9, Ioniq EV/HEV, Kona, Niro EV/PHEV, Soul, Genesis) |
| **Honda** | `meatpiHQ/wican-fw` (Honda subset) | `data/honda/wp18_deep_hunt/wican-profiles/honda/` | 8 KB | GPL-3.0 | 2 JSONs (`clarity-2018`, `prologue` — 3 params) |
| **Ford/Mazda** | `carp3/synemu3` | `data/ford/wp18_deep_hunt/synemu3/` | 8.0 MB | See `LICENSE` | SYNC 3 emulator + `web/asbuilt.py` + `config/asbuilt.example.json` + FORScan/UCDS `.ab` import/export |
| **Ford/Mazda** | `meatpiHQ/wican-fw` (Ford/Mazda subset) | `data/ford/wp18_deep_hunt/wican-profiles/{ford,mazda}/` | 12 KB | GPL-3.0 | 3 JSONs (`focus_rs_mk3` 12 params, `transit` 2022 24 params, `mazda/ez6` 2 params = **38 params**) |
| **Ford** | `phnahes` FORScan Coding Index Gist | `data/ford/wp18_deep_hunt/forscan_spreadsheets_index.md` | 8 KB | Public Gist | Curated index of community FORScan spreadsheets (Fiesta ST, Fusion 2G, Ranger 5G/6G, F-150, Explorer, Mach-E) |

### 4B. Verified Dead Ends & Proprietary Boundaries (Do Not Re-Search)
1. **Toyota Techstream `.ddb` binary dumps (EN/RU/JA/ZH/Archive.org):** No public GitHub repo or Archive.org item hosts extracted raw `.ddb` / full Techstream SQLite/JSON catalogs — Techstream `.ddb` files are copyrighted OEM binaries distributed only inside Techstream installers (and Archive.org only has unrelated podcasts/text mentions). Both `brlumen/ddb2cat` and `4piu/toyota-telemetry-tools` explicitly exclude `.ddb` files and require user-supplied local Techstream installs.
2. **Hyundai/Kia GDS-Mobile / KDS 2012–2025 encrypted databases (EN/KO/RU/ZH):** No public decrypted 2012–2025 GDS/KDS XML/SQLite dump exists on GitHub/Archive.org. `OpenGK-org/gds4all` stops at **2010–2011** (`vehiclesdata_HME/KME`). For 2012–2025 ICE/HEV/EV models (i20 BC3, i30 PD, Tucson NX4, Sportage NQ5, Elantra CN7), public open coverage comes from `OBDb` (72 models already local), `elantra-cn7-pids`, `uds-address`, `jejusoul-hkmc-evs`, and `wican-fw`.
3. **Ford FORScan / UCDS / IDS raw internal databases (EN/RU):** FORScan and UCDS internal module/DID/DTC databases are closed/proprietary; Russian forums (`drive2.ru`) only post per-feature As-Built screenshots/snippets, not structured bulk DID/DTC dumps. Best public structured Ford data is `OBDb` (65 models), `libretuner-mazda/codes.xml` (6,665 DTCs), `cyanlabs` (55 modules / 221 blocks), `asbuilt-explorer` (18 CSVs / 1,656 rows), `apim-asbuilt-decode`, and `asbuilt-browser`.
4. **GitHub Search API unauthenticated rate limit:** Hits HTTP 403 after 10 search requests/min; use `search_web` or authenticated `gh` if needed in future passes.

---

## 5. Exact WP18 Integration Priorities & Steps

All parsers should write derived/normalized outputs strictly into the unified local SQLite index (gitignored) with `vehicle_verified: false`, preserving `source`, `license`, and `confidence`, without touching upstream `data/` bytes.

1. **Priority 1 — Honda `hondascan.db` Direct SQLite Importer (Highest ROI, ~164k rows):**
   - Read `data/honda/wp18_deep_hunt/HondaDiagnosticSuite/hondascan/data/hondascan.db` directly via `sqlite3` (no decryption needed; optionally support `HDB2` ChaCha20-Poly1305 `.enc` with `release-key.txt` if a user points to a release bundle).
   - Map `systems` + `can_addresses` -> ECU catalog; `dtc` (36,000 rows) -> Honda DTC table; `can_packets` + `can_signal_parts` (25,833 rows) + `converters*` + `units` -> UDS/CAN live-data PIDs; `ecus` (16,031 patterns) -> ECU fingerprint matcher. Tag `license: "GPL-3.0"`, `confidence: "oem_derived_hds"`, `vehicle_verified: false`.
2. **Priority 2 — Hyundai/Kia `gds4all` XML + LUT Importer (~310k+ records across 80 models):**
   - Parse `vehiclesdata_HME.xml` + `vehiclesdata_KME.xml` -> model/year/engine/ECU tree; `DTCALL-ENG.xml` (2,892 codes) + `<systemtree>` `dtcitemtree` (5,705 unique DTCs) -> Hyundai/Kia DTC catalog; `currentdatanode` (114,309 nodes) + `convrule` + case-insensitive `Lut/*.{lut,LUT,luT}` (579 files) -> KWP/CAN live-data catalog.
   - Quarantine `DTC-CZE.xml` (invalid char ref) and decode `KindOfVehicles.xml` with `euc-kr` (or quarantine) so `tools/data_inventory.py --strict` stays `skipped=0, unaccounted=0`.
   - Merge modern 2020+ UDS addresses from `uds-address` (i20 2021) + `kona-ev-dbc` + `wican-profiles` + existing `hyundai/obdb` (72 JSONs).
3. **Priority 3 — Ford/Mazda DTC + As-Built + UDS PID Unification:**
   - Ingest `data/ford/libretuner-mazda/ui/resources/codes.xml` (**6,665 DTCs**) into the local Ford/Mazda DTC table.
   - Ingest `data/ford/cyanlabs/asbuilt_blocks.json` (55 modules / 221 blocks) + `data/ford/asbuilt-browser/src/constants/moduleMapping.ts` (87 hex module IDs) + `data/ford/asbuilt-explorer/CustomCSV/*.csv` (1,656 rows) into a read-only As-Built reference table (strictly read-only decoding; never auto-write `0x2E`).
   - Ingest `data/ford/wp18_deep_hunt/wican-profiles/{ford,mazda}/*.json` alongside existing `data/ford/obdb/` (65 JSONs).
4. **Priority 4 — Toyota Local PIDs/DTCs + Optional User-Supplied `.ddb` Hook:**
   - Ingest existing `data/toyota/pids/toyota-telemetry-xa50/signals.csv` (2,792 signals), `prius-gen{1,2}-torque/*.csv` (405 rows), `obd2-logger/*.json`, `yaris-xp90-repair/repair-kb/engine/DTC_FULL_DATABASE.md` (93 DTCs), `wican-profiles/toyota/*.json` (120 params), and `data/toyota/obdb/` (93 JSONs).
   - Expose an explicit user-triggered CLI/tool hook wrapping `data/toyota/ddb2cat/ddb2cat.py` (MIT) so users who own a local Techstream install can import their own `*.ddb` files on demand (never bundled).
