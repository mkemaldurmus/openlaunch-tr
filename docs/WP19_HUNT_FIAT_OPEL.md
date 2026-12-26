# WP19 Hunter 2 — Fiat / Alfa Romeo / Opel / Stellantis TR Deep Hunt

> **Date:** 2026-12-26  
> **Scope:** Exhaustive 4-phase hunt (`automotive-deep-hunt` skill) across local `data/`, IT/PL/RU/TR/EN multi-language queries, and multi-channel sources (GitHub, GitHub Gists, GitLab, Codeberg, SourceForge, Archive.org, enthusiast forums, RE extractors) for **Fiat, Alfa Romeo, Lancia, Opel/Vauxhall, GM Europe, and Stellantis TR**.  
> **Policy & Safety:** Personal / non-commercial (`AGENTS.md` §5). All downloaded repos live strictly under gitignored `data/gm/wp19_deep_hunt/` (**9.8 MB**) and `data/stellantis/wp19_deep_hunt/` (**7.9 MB**) — **17.7 MB total** (well under 100 MB cap). All imported records MUST carry `vehicle_verified: false`. Zero `.rs` files, `PLAN.md`, `AGENTS.md`, `tools/`, or `openlaunch_unified.sqlite` were modified.

---

## 1. Phase 1 — Current SQLite Baseline & Local `data/` Audit

### 1.1 Exact Gaps in `data/openlaunch_unified.sqlite` (read-only query)

| Brand | `dtcs` | `dids_pids` | `ecus` | `proxi_coding` | `routines` | `can_messages` | `manuals` |
|---|---:|---:|---:|---:|---:|---:|---:|
| `fiat` | 747 | 4,452 | 941 | **98** | 187 | 50 | 7 |
| `alfaromeo` | **52** | 740 | 111 (+9 `alfa`) | **0** | 0 | 17 | 0 |
| `lancia` | **0** | 0 | 69 | **0** | 0 | 0 | 0 |
| `opel` | **152** | **783** | **5** | **0** | 0 | 43 | 7 |
| `vauxhall` | **0** | 3,076 | **0** | **0** | 0 | 0 | 0 |
| `gm` | 7,922 | 1,404 | 58 | 6 | 39 | 0 | 0 |
| `stellantis` | 10,417 | 8 | 53 | 2,966 | 0 | 0 | 0 |
| `peugeot` / `citroen` | 512 / 509 | 4,881 / 944 | 18 / 9 | 0 / 0 | 0 / 0 | 43 / 1 | 3 / 0 |
| `iveco` | 22 | 484 | 53 | 1 | 14 | 0 | 0 |

### 1.2 Local `data/` Unlinked / Partially Linked Assets Already on Disk
- `data/gm/car-can-message-db/Opel/Astra/H/` (8 files: `LS-CAN/*.md`, `MS-CAN/*.md` for Body, Buttons, Info-Display, TPMS, SteeringWheelButtons) — **currently unlinked** (markdown reference tables for Astra H).
- `data/gm/astra-h-public/` (71 files: Arduino LS-CAN / MS-CAN modules) — unlinked firmware/reference code (contains 1 APK blob, do not execute).
- `data/gm/gocan/` (34 files: Go GMLAN library) — reference-only protocol code.
- `data/stellantis/fiat_tr/forums/` (38 saved HTML pages from `clubalfa.it`, `fiatklubpolska.pl`, `fiat-tipo.eu`, `tipo-forum.de`, `fiat500-forum.de`, `etpsolutions`) — already mined into `forum_proxi_snippets.json` (81 rows), `fiat_proxi_bytes_verified.json` (16 rows), and `clubalfa_obd2_pids_raw.json`.
- `data/stellantis/fiat_tr/wp18_deep_hunt/bosch-edc16c39-cf5-kwp2000/` (MIT) — already indexed in SQLite (`129` LIDs in `dids_pids`).
- `data/stellantis/fiatmon/` & `data/stellantis/x290-body-can/` — reference STM32/ESP32 firmware + CSV.gz sample traces.

---

## 2. Verified Hits Table (Downloaded & Raw-Payload Inspected)

All 7 repositories below were cloned with `--depth 1` into gitignored `data/*/wp19_deep_hunt/` and inspected byte-for-byte.

| # | OEM / Scope | Data Type | Source URL & Commit | License | Local Path & Size | Verified Schema & Counts | SQLite Delta / Gap Filled | WP19-B Action |
|---|---|---|---|---|---|---|---|---|
| 1 | **Opel / Vauxhall / GM (Global-A / GMW3110)** + **Ford (bonus)** | **DID / PID Catalogs** (GMW3110 `$1A`, `$22`, `$01` + Ford `$22`) | https://github.com/hjtrbo/GM-ECU-Simulator (`5436835`, 2026-07-04) | **AGPL-3.0** dual license (free for personal, non-commercial use) | `data/gm/wp19_deep_hunt/GM-ECU-Simulator/` (6.3 MB) | `Common/Pids/Mode22Library.bin`: **604** A2L-sourced GM Mode `0x22` PIDs; `Mode1ALibrary.bin`: **37** GMW3110 Mode `0x1A` DIDs; `Mode01Library.bin`: **39** Mode `0x01` PIDs; `Mode22LibraryFord.bin`: **237** Ford UDS `0x22` PIDs. CSV header (gzip + AES-128-CBC with public key/IV documented in `Common/Pids/PidLibrary.cs`): `did,size,flag,a2l_kind,friendly_name,a2l_name,a2l_desc,datatype,lower,upper,conv,unit,slope,offset`. Plus `Common/Protocol/Gmw3110DidNames.cs`: **44** standard GMW3110 §8.3.2 Table 25 `0x1A` DID names. | **+567 / 604 NEW** GM/Opel/Vauxhall `0x22` PIDs (93.9% new vs existing 2,583); **+37 / 37 NEW** `0x1A` DIDs (100% new); **+44** standard `0x1A` DID labels; **+237** Ford `0x22` PIDs (cross-check vs Hunter 3). | **P0 — Write WP19-B ingestor** (exclude `Core/Security/Algorithms/Gm5BytePasswords.bin`!) |
| 2 | **Fiat / Tofaş / Alfa Romeo / Lancia (Magneti Marelli IAW)** | **ECU ISO IDs + Fault Keys + Multilingual Strings** | https://github.com/intilinux-eng/iaw-scan-3 (`cb3e885`, 2026-11-09) | **BSD-3-Clause** | `data/stellantis/wp19_deep_hunt/iaw-scan-3/` (7.9 MB) | `IES_3.Core/ECU/iaw*.cs`: **5** ECU classes (`iaw04k`, `iaw16f`, `iaw18f`, `iaw18fd`, `iaw8f_68`) with **46** 6-byte ISO identification codes — including **4 explicit `TOFAS` Turkey entries** (`Tipo/Tempra 1.6 SPI USA'83 (TOFAS)`, `Tipo/Tempra 1.6 SPI Em.04 (TOFAS)`, `Tipo 1372 SPI ECE 04 (TOFAS)`, `131 Bn/Sw 1.6 SPI USA'83 (TOFAS)`). `IES_3.Core/Res/lang*.resx`: **187** localized strings (**58 `Err*` fault keys**) across **8 languages** (`en`, `de`, `hr`, `it`, `nl`, `pl`, `pt`, `sr`). | **NEW** legacy Magneti Marelli IAW / Tofaş ISO ECU identification table + 58 multilingual fault keys for Fiat/Lancia/Alfa Romeo (not in `multiecuscan` or `psa-re`). | **P1 — Write WP19-B ingestor** (static regex/XML parse of `iaw*.cs` + `lang*.resx`) |
| 3 | **Opel / Vauxhall (OP-COM USB Serial Protocol)** | **Protocol / Wire-Format Reference** (Rust) | https://github.com/TimKritikos/opencom (`8edc25d`, 2026-05-04) | **GPL-3.0** | `data/gm/wp19_deep_hunt/opencom/` (236 KB) | Pure Rust crate communicating directly with OP-COM/VauxCom hardware adapters on Opel Astra G 1.4 (`src/opcom_communication.rs`, `src/engine_submodule.rs`, `src/chassis_submodule.rs`). Documents KWP2000 init (`0x81 0x11 0xF1 0x81`) and Mode `0x21 0x01` live-data byte decoding (9 engine parameters). | Protocol reference only (0 bulk DTC/DID tables); useful if OpenLaunch TR later adds native OP-COM adapter transport. | **P2 — Reference only** (do not ingest as DTC/DID bulk) |
| 4 | **Opel Omega B (Android OBD-II)** | **Reference / Duplicate Check** | https://github.com/KnajZ11/OpelDiag (2.3 MB) | **MIT** | `data/gm/wp19_deep_hunt/OpelDiag/` (2.3 MB) | `docs/DATA-SOURCES.md` confirms DTC table (`dtc_en.txt.gz`) is generated directly from **OBDex `generic.min.json`** (9,533 standard codes — already in OpenLaunch TR!) + 74 Russian generic descriptions. | **~0 DTC delta** (already covered by `data/obdex`). | **Skip ingestion** (mark `reference`) |
| 5 | **GM / Opel GMLAN Bit-Timing** | **Reference C++ Parser** | https://github.com/maxpfeif/GMLAN (`8ee5acf`, 2018-10-01) | **GPL-3.0** | `data/gm/wp19_deep_hunt/maxpfeif-GMLAN/` (232 KB) | `GMLAN_11bit.h`, `GMLAN_29bit.h`, `decode_binary.cpp`, `decodeData.csv` (153 timestamp/bit rows). | Protocol/header reference only; 0 DTC/DID tables. | **Skip ingestion** (mark `reference`) |
| 6 | **Opel Astra H Display** | **Reference Arduino Code** | https://github.com/ManuelW77/opel-astra-h-odb2-display (`b02ef95`, 2025-12-17) | **GPL-3.0** | `data/gm/wp19_deep_hunt/opel-astra-h-odb2-display/` (620 KB) | `Opel Astra Funktionen` lists standard SAE J1979 Mode `0x01` PIDs in German/English. | **0 delta** (standard OBD-II only). | **Skip ingestion** (mark `reference`) |
| 7 | **Opel Vectra C Arduino GMLAN** | **Reference Sketch** | https://github.com/Afterglow/arduino-gmlan (`ffa380d`, 2012-12-16) | `unlicensed-public-github` | `data/gm/wp19_deep_hunt/arduino-gmlan/` (164 KB) | MCP2515 SPI register constants + basic GMLAN sketch. | **0 DTC/DID delta**. | **Skip ingestion** (mark `reference`) |

### Additional Verified Online Candidates (Not Cloned — Optional Future Reference)
| OEM / Scope | URL | License | Notes |
|---|---|---|---|
| **GM / Opel GMLAN Toolkit** | https://github.com/AKJ7/CANExplorer | Open-source (Python/Qt) | Dedicated GMW3110 diagnostic page (`0x1A`, `0x3B`, `ReadDiagnosticInformation`, `GmlanEcuSimulator`). Useful as **cross-test emulator** in WP19/WP20. |
| **GM / GMLAN Scapy Dissector** | https://github.com/secdev/scapy (`scapy/contrib/automotive/gm/gmlan.py`) | GPL-2.0 | Standard Python GMW3110 service/DTC packet definitions for conformance cross-testing. |
| **Multi-OEM JSON Diag Framework** | https://github.com/AristarhUcolov/universal-diagnostic-tool | Go | JSON-profiled OBD-II/KWP2000/UDS framework; inspect only if needing extra ECU profile examples. |
| **AlfaOBD IAW 49F Automation** | https://github.com/Yurirj7/alfaobd-auto-project | `unlicensed-public-github` (20 MB) | Russian automation wrapper for AlfaOBD + Marelli IAW 49F; **not cloned** (mostly automation binary/screenshots, low structured DTC/DID yield). |
| **OP-COM 1.99 Archive.org** | https://archive.org/details/new-op-com | Proprietary binary | Windows OP-COM 1.99 software + USB drivers (proprietary closed binary; **not downloaded** — proprietary `.dtc`/resource format with no open parser). |

---

## 3. 5-Filter Evaluation Summary (`GM-ECU-Simulator` & `iaw-scan-3`)

1. **Real data / working schema:** Both verified from raw bytes (`Mode22Library.bin`: 604 rows, `Mode1ALibrary.bin`: 37 rows, `Mode01Library.bin`: 39 rows, `Mode22LibraryFord.bin`: 237 rows; `iaw-scan-3`: 46 ISO codes incl. 4 TOFAS + 58 `Err*` keys across 8 languages).
2. **License & provenance:** `GM-ECU-Simulator` = `AGPL-3.0` dual license (free for personal non-commercial use under `AGENTS.md` §5 — keep strictly under gitignored `data/`, never commit extracted CSVs); `iaw-scan-3` = `BSD-3-Clause`.
3. **Deduplication / gap-fill value:** `GM-ECU-Simulator` adds **+567 new GM/Opel `0x22` PIDs** and **+37 new `0x1A` DIDs** (plus 44 standard `0x1A` names + 237 Ford `0x22` PIDs); `iaw-scan-3` adds **46 legacy Magneti Marelli IAW / Tofaş ISO ECUs** and **58 multilingual fault keys**.
4. **Read-only safety compatibility:** Pure read-only PID/DID metadata (`0x01`, `0x1A`, `0x22`) and ECU identification tables. **CRITICAL:** Do **NOT** import `GM-ECU-Simulator/Core/Security/Algorithms/Gm5BytePasswords.bin` or any write/security routines.
5. **Integration cost:** Very low — single Python stdlib ingestor per source (note: `Mode*Library.bin` uses AES-128-CBC with public key/IV from `PidLibrary.cs`, trivial to decrypt via `openssl enc -d -aes-128-cbc` in Python `subprocess` with zero extra pip deps).

---

## 4. Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source / Query | Channel | Status / Reason | Date |
|---|---|---|---|---|
| OP-COM / VauxCom `.dtc`/`.ecu`/`.lbl` open parsers | GitHub API `vauxcom` (`total=0`), `opcom` (112 hits — mostly Romanian energy market `OPCOM PZU`, only 1 automotive repo `TimKritikos/opencom`) | GitHub API / Web | Proprietary compiled/obfuscated resource files inside Windows OP-COM binary; 0 open `.dtc`/`.ecu`/`.lbl` parsers found | 2026-12-26 |
| Fiat / Alfa complete PROXI byte maps (`0..235`) | GitHub API `fiat proxi` (`total=0`), Gists (`Akhu/583ede990d0d4cc17c8b7e30a2e81c66` already saved locally), `alfaowner.com`, `fiatforum.com`, `fiatklubpolska.pl`, `egeaclub.com`, `alfistiturkey.net` | GitHub / Gists / Forums | No open complete 0..235 PROXI JSON/CSV; full tables live in closed commercial tools (`fcaproxitool.com`, MultiECUScan, AlfaOBD) or login-gated forums (`mhhauto.com`). Existing local `fiat_proxi_bytes_verified.json` + `forum_proxi_snippets.json` already cover the public CarPlay/AA/Uconnect/camera bytes | 2026-12-26 |
| Magneti Marelli `MJD6F3` / `MJD8F` / `MJD9DF` public DID/DTC dumps | GitHub / Web multi-language queries (`IT/PL/RU/TR/EN`) | GitHub / Web | 0 public diagnostic JSON/CSV/ODX/A2L dumps (only older `iaw-scan-3` for IAW SPI/MPI and WP18 `bosch-edc16c39-cf5-kwp2000` for EDC16C39). Modern MJD8/9 requires passive CANable capture against MultiECUScan/AlfaOBD on hardware | 2026-12-26 |
| Bosch `EDC17C49` / `EDC17C69` public DTC/DID dumps | GitHub / Web queries | GitHub / Web | 0 open diagnostic tables (tuning/DPF-off sites and login-walled forums like `mhhauto.com` only) | 2026-12-26 |
| GitLab & Codeberg Opel/Fiat/GMLAN/PROXI search | `site:gitlab.com OR site:codeberg.org (fiat OR alfa OR opel OR gmlan OR proxi OR opcom) ...` | GitLab / Codeberg | 0 public indexed matches | 2026-12-26 |
| Drive2.ru combined Russian query | `site:drive2.ru ("прокси" OR "proxi" OR "op-com" OR "opcom") ...` | RU Forum | 0 indexed hits (separate ecosystems; Drive2 indexing heavily restricted) | 2026-12-26 |
| GitHub Search API rate limit | `opel astra can` (after 9 API queries) | GitHub REST API | HTTP 403 unauthenticated rate limit exceeded; remaining searches completed via `search_web` | 2026-12-26 |
| `search_web` long boolean queries | 4 overly complex `(a OR b) (c OR d) (e OR f)` queries | Web Search | `no summary returned from GenerateContent` (re-run with simpler queries, all key topics covered) | 2026-12-26 |
| `alfaobd` crack / spam repos | `ranvirsg/alfaobd-2-5-2-unlocked-edition` | GitHub API | Piracy/crack bait repo — **strictly ignored** | 2026-12-26 |
| `KnajZ11/OpelDiag` DTC table | `data/gm/wp19_deep_hunt/OpelDiag/docs/DATA-SOURCES.md` | GitHub | Duplicate of `data/obdex` (`generic.min.json`, 9,533 standard codes) — 0 unique DTC delta | 2026-12-26 |

---

## 5. Concrete WP19-B Ingestor Instructions

> For the next coding agent (`WP19-B` integration turn). Do **not** commit upstream data; keep all raw & derived files under gitignored `data/`.

### 5.1 New Ingestor 1: `tools/ingestors/gm_ecu_sim_pids.py` (`--selftest`)
- **Input:** `data/gm/wp19_deep_hunt/GM-ECU-Simulator/Common/Pids/`:
  - `Mode1ALibrary.bin` (**37** GMW3110 `$1A` DIDs → `brand="gm"`, aliases `["opel","vauxhall"]`, `kind="did"`, `identifier="1A" + did_hex[2:].zfill(2)`)
  - `Mode22Library.bin` (**604** GMW3110 `$22` PIDs → `brand="gm"`, aliases `["opel","vauxhall"]`, `kind="pid"`, `identifier="22" + did_hex[2:].zfill(4)`)
  - `Mode01Library.bin` (**39** `$01` PIDs — optional cross-check; tag `a2l_name`/`a2l_desc` as enrichment only if not duplicating SAE J1979)
  - `Mode22LibraryFord.bin` (**237** Ford `$22` PIDs → `brand="ford"`, `kind="pid"`, deduplicate against existing Ford `dids_pids`)
- **Input (static C# parse):** `data/gm/wp19_deep_hunt/GM-ECU-Simulator/Common/Protocol/Gmw3110DidNames.cs`:
  - Parse `0xNN => "..."` switch arms (**44** standard GMW3110 §8.3.2 Table 25 `$1A` DID names) into `dids_pids` (`brand="gm"`, `kind="did"`).
- **Decryption spec (from `Common/Pids/PidLibrary.cs`):**
  - `AES-128-CBC` (PKCS#7) with public obfuscation key `6F8B3DA24C71E55DB088192C7EAA04D3` and IV `3A09C57F9164B8220EF56DAB501A47CC`, followed by `gzip.decompress` → UTF-8 CSV (`did,size,flag,a2l_kind,friendly_name,a2l_name,a2l_desc,datatype,lower,upper,conv,unit,slope,offset`).
  - Use stdlib `subprocess` calling `openssl enc -d -aes-128-cbc -K ... -iv ...` + stdlib `gzip`/`csv` (no new Python deps).
- **Hard Exclusion:** NEVER read, decrypt, or index `Core/Security/Algorithms/Gm5BytePasswords.bin`.
- **Provenance tags:** `source="data/gm/wp19_deep_hunt/GM-ECU-Simulator"`, `license="AGPL-3.0 (personal non-commercial dual license)"`, `confidence="a2l_derived_community"`, `vehicle_verified=0`.

### 5.2 New Ingestor 2: `tools/ingestors/iaw_scan3_ecus.py` (`--selftest`)
- **Input:** `data/stellantis/wp19_deep_hunt/iaw-scan-3/IES_3.Core/`:
  - Parse `ECU/iaw*.cs` (`iaw04k`, `iaw16f`, `iaw18f`, `iaw18fd`, `iaw8f_68`) regex `\{\"([0-9A-Fa-f]{12})\",\s*\"([^\"]+)\"\}` → **46** ECU rows in `ecus` (`brand="fiat"` — or `"alfaromeo"` / `"lancia"` when model string starts with `Alfa` / `Lancia`; preserve `(TOFAS)` in `vehicle` and `platform`).
  - Parse `Res/lang.resx` (EN) + `lang.it.resx` + `lang.pl.resx` + `lang.de.resx` XML `<data name="Err*">` → **58** fault keys stored in `translations` (or `dtcs` with `code="IAW:<key>"`, `scope="legacy_kwp_marelli"`).
- **Provenance tags:** `source="data/stellantis/wp19_deep_hunt/iaw-scan-3"`, `license="BSD-3-Clause"`, `confidence="open_source_tool_def"`, `vehicle_verified=0`.

### 5.3 Inventory & Post-Import Verification Commands
- Classify `OpelDiag`, `maxpfeif-GMLAN`, `opel-astra-h-odb2-display`, `arduino-gmlan`, and `opencom` as `reference` in `tools/data_inventory.py` so `--strict` stays clean.
- After WP19-B import, run:
  ```bash
  python3 -B tools/sync_data.py --strict
  python3 -B tools/data_inventory.py --strict
  python3 -B tools/test_unified_sqlite.py
  ```
- **Honesty reminder:** Software parsing proves schema/framing only (~95–99%). All GM/Opel GMW3110 PIDs and Fiat/Tofaş/Alfa/Lancia IAW records remain `vehicle_verified: false` until confirmed on real ECU/bench hardware.
