# WP18 Deep Hunt Report — VAG (VW / Audi / Škoda / SEAT / Cupra)

**Date:** 2026-12-26  
**Scope:** Exhaustive audit of already-local `data/vag/` (+ `data/global/tumftm-uds-decoder/`) assets, multi-language (EN/DE/RU/PL) web hunt for new public VAG ECU/UDS/ODX/coding datasets, verified lightweight downloads under gitignored `data/vag/wp18_deep_hunt/` (**21.61 MB** total), dead-end ledger, and prioritized WP18 integration steps.  
**Policy:** Personal non-commercial project; all upstream downloads remain strictly under gitignored `data/vag/wp18_deep_hunt/` (never committed); all imported records keep `vehicle_verified: false`.

---

## 1. Local VAG Goldmine Audit (Already on Disk)

| Local Asset Path | Exact Files / Size | Real Diagnostic Content & Schema | Linked in `openlaunch-core` (Rust)? | Linked in `build_unified_sqlite.py`? |
| :--- | :--- | :--- | :--- | :--- |
| `data/vag/vagdroid/` | **545 files** (2.16 MB): **517 `.lbl`/`.LBL`** (506 lower + **11 uppercase `.LBL`**), **19 `.xpl`**, **4 `.scl`**, 3 `.cfg`, 1 `.md`, 1 `.txt` | **17,887** measuring-block lines (288 files), **1,536** `Cxx` coding lines (142 files), **3,439** `Axx` adaptation lines (73 files), **152** `REDIRECT` tables, **5** `Sxx` security-access files; **19 `.xpl`** byte/bit long-coding definitions; **4 `.scl`** scaling tables (`357-907-311-A.SCL`, `3B0-907-552-BA.SCL`, `4B0-907-552-F.SCL`, `OBD.SCL`) | **Partial** — `oem_vag.rs` parses `.lbl` (unit-tested only via explicit `--oem-dir` / test path); **does NOT parse `.xpl` or `.scl`** | **NO** (0 indexed) |
| `data/vag/gnits-vag-labels/` | **4 files** (31.1 KB): **3 `.lbl`**, 1 `.md` | VW Touareg 7L Engine (`070-906-016-DE.lbl`, 493 lines; `070-906-016-DD.lbl`) & Park Assist (`7L0-919-283-F.lbl`) | **Partial** — `oem_vag.rs` unit-tested only | **NO** (0 indexed) |
| `data/vag/vag-blocks/` | **3 files** (65.9 KB): **1 `.lbl`**, `COPYING` (GPLv3), `README.md` | 2.0L TDI-PPD Engine (`03G-906-018-DT.lbl`, 755 lines: A3 8P / Golf V 1K / Passat 3C / Octavia 1Z / Leon 1P) | **Partial** — `oem_vag.rs` unit-tested only | **NO** (0 indexed) |
| `data/global/tumftm-uds-decoder/python_can_recorder/ids.txt` | **1 file** (26.2 KB, 252 lines) + `labels.p` (32.7 KB) | **211** UDS `0x22` entries (**200** unique ECU+DID pairs) across **8 VW MEB ECUs** (`0x17FC0076`, `0x17FC007B`, `0x17FC007C`, `0x17FE00B9`, `0x710`, `0x744`, `0x746`, `0x7B0`) with exact bit-offset/endianness/scaling (`TYPE={+,24,16,MSB},CONV={1,1,1000}`) | **NO** | **NO** |
| `data/vag/meb-ev-can/` | **2 files** (41.7 KB): `VW MEB UDS PIDs list.csv` (198 lines), `README.md` | **193** data rows (**160 `Ready`**) of VW ID.3/ID.4/MEB UDS `0x22` PIDs with 29-bit TX/RX headers (`17FC00xx`), formulas, units, groups | **YES** (`community_sheets.rs`) | **NO** |
| `data/vag/vw_eup_carscanner.csv` | **1 file** (2.5 KB, 35 lines) | **34** VW e-Up! UDS `0x22` PIDs (semicolon-delimited: `Name;ShortName;ModeAndPID;Equation;...;Units;Header`, mostly `7E0`) | **YES** (`community_sheets.rs`) | **NO** |
| `data/vag/mqb-simos-logs/` | **2 files** (2.1 KB): `exportedPIDs.csv` (15 lines), `README.md` | **13** MQB Simos18 UDS `0x22` PIDs (`7E0`, Torque CSV format) | **YES** (`community_sheets.rs`) | **YES** (line 2967) |
| `data/vag/vw-gte-contactorbox/` | **5 files** (12.0 MB): `VW-ContactorBox.dbc` (76 lines), `NegativeAndPositiveFaults.csv` (219,268 frames, 12.3 MB), `.ino`, `.md` | **7** CAN messages / **13** signals for VW GTE HV E-Box (`Control_Message`, `Feedback*`, `Flags`, `HybridCan`, `IsolationTestResult`) + real fault CAN log | **NO** | **NO** |
| `data/vag/goingelectric_obd2_pids.json` | **1 file** (**2 bytes** — empty stub) | Empty JSON stub (`[]`/`{}`). Companion `goingelectric_eup_wiki.txt` (5.2 KB) holds real e-Up! ECU addresses & is linked in `community_sheets.rs`. | **NO** (empty stub; `.txt` is YES) | **NO** |
| `data/vag/vag-looker/` | **31 files** (218.1 KB): 22 `.js`, 3 `.css`, 2 `.json` (`package*.json`), 2 `.html` | Browser-based VCDS `.lbl` parser (ISC license). **Zero embedded label data**; useful grammar reference (`CreateTableAD/BS/CO/LC/SA/SelAC.js`). | **NO** (reference tool) | **NO** |
| `data/vag/pyvcds/` | **5 files** (7.8 KB): `blocks.json`, `bus.txt`, `vwtp.txt`, `README.md`, `LICENSE` | Archived GPLv2+ PoC. `blocks.json` has only 15 generic Engine (`0x01`) measuring-block group names; `bus.txt`/`vwtp.txt` have brief Passat 3C 100 kbps CAN notes. | **NO** (reference only) | **NO** |
| `data/vag/mqb-steering-controller/` | **335 files** (106.5 MB): 190 ESP32 `.bin`, 59 `.json` (58 ESP32 release manifests + 1 `library.json`), 31 `.cpp`/`.h`, 19 `.png`, 4 `.ino`, 4 `.stl` | ESP32 LIN/CAN retrofit bridge for MQB steering wheel buttons on PQ platforms. **No diagnostic DID/DTC/coding tables** (firmware/hardware repo). | **NO** (hardware bridge) | **NO** |

**Key Audit Takeaway:** Out of 12 audited local VAG assets, **only 1** (`mqb-simos-logs/exportedPIDs.csv`, 13 rows) is currently indexed into the unified SQLite database. Linking `vagdroid` + `gnits-vag-labels` + `vag-blocks` (**521 `.lbl`/`.LBL` files**), `tumftm-uds-decoder/ids.txt` (**211 MEB UDS DIDs**), `meb-ev-can` (**193 MEB UDS PIDs**), `vw_eup_carscanner.csv` (**34 e-Up! PIDs**), and `vw-gte-contactorbox` (**7 DBC messages**) immediately unlocks **>23,000 structured VAG diagnostic records already sitting on disk**.

---

## 2. Newly Downloaded VAG Datasets (`data/vag/wp18_deep_hunt/`)

All 11 repositories below were downloaded, verified as real non-HTML / non-LFS-pointer content, and trimmed of huge firmware/media blobs (`.pdx`/`.odx`/`.frf` >5 MB and 7 LFS `.parquet` stubs removed). **Total footprint: 21.61 MB across 772 files.**

| Local Path (`data/vag/wp18_deep_hunt/...`) | Upstream Source URL | License / Status | Exact Files & Size | Verified Diagnostic Data Inside |
| :--- | :--- | :--- | :--- | :--- |
| `vag-uds-ids/` | `https://github.com/ConnorHowell/vag-uds-ids` | Unlicensed (public GitHub, non-commercial personal use) | 1 file (`readme.md`), 8.2 KB | **90** ODIS-extracted VAG UDS ECU Logical Links (`LL_EnginContrModul1UDS`, `LL_GatewUDS`, `LL_Brake1UDS`, `LL_ParkiAssis2UDS`, etc.) mapped to exact CAN Request/Response IDs (`0x700`–`0x7FF`) |
| `kanaduchi-vwcoding/` | `https://github.com/Kanaduchi/vwcoding` | Unlicensed (public GitHub, 149 stars, RU/EN) | 268 files (205 `.md`, 14 `.html`, 13 `.pre`, 7 `.js`), 6.14 MB *(images + 6 large `.frf`/`.odx`/`.pdx` blobs excluded)* | **205** coding/adaptation guides across **6 VAG platforms**: **MQB (60)**, **PQ26 (32)**, **MQB-Evo (28)**, **PQ35 (22)**, **MLB-Evo (18)**, **MEB (12)**, plus **20** utility docs and JS calculators (`longCoding.js`, `dataset.js`, `tiresGenerator.js`, `fecGenerator.js`, `xor.js`, `crc.min.js`) |
| `tumftm-ev-uds-dataset/` | `https://github.com/TUMFTM/electric-vehicle-uds-dataset` | Custom academic (TUM FTM, non-commercial research) | 333 files (**286 `.json`**, **1 `.csv`**, **17 `.sql`**, 13 `.py`), 13.06 MB *(7 LFS `.parquet` pointers removed)* | `data/value_overview.csv` (**29** real-world MEB UDS variable definitions EN+DE with units, min/max, sampling intervals) + **286** real-vehicle MEB (VW ID.3 / Cupra Born) JSON charging/driving histogram files + 17 CAN/UDS DB schemas |
| `simos-high-speed-logger/` | `https://github.com/joeFischetti/SimosHighSpeedLogger` | Unlicensed (public GitHub) | 11 files (3 `.yaml`, 1 `.py`, 3 `.service`, 1 `.sh`), 58.1 KB | `parameters.yaml` (**46** Simos18 RAM/UDS `$23`/`$2C` parameters with address, length, signedness, scaling, units) + `tapp_parameters.yaml` (**117** Simos18 engine parameters) |
| `odis-project-explorer/` | `https://github.com/kartoffelpflanze/ODIS-project-explorer` | Unlicensed (public GitHub, 51 stars) | 116 files (106 `.py`, 2 `.jar`, 1 `.dll`), 2.34 MB | Complete Python ODIS MCD Runtime Project dumper (`dumpAdaptations.py`, `dumpCoding.py`, `dumpDTC.py`, `dumpECUVariantPatterns.py`, `dumpFreezeFrames.py`, `dumpMWB.py`, `parseMWB.py`) for local user-supplied ODIS databases |
| `mk60ec1-longcode/` | `https://github.com/pandolfipedro/mk60ec1-longcode` | Unlicensed (public GitHub) | 5 files (`index.html`, `PRESETS.md`, `README.md`, 2 `.png`), 224.4 KB | Offline MK60EC1 ABS/ESP 18/19-byte long-coding bit definitions & presets (PQ35/PQ46) |
| `bosch-mk60ec1-builder/` | `https://github.com/Leproide/Bosch-MK60EC1-long-coding-builder` | Open-source (`LICENSE` included) | 6 files (`index.html`, 2 `.md`), 85.9 KB | Complementary Bosch MK60EC1 ABS/ESP long-coding bit calculator & rules |
| `ultimate-pq35-upgrades/` | `https://github.com/EliasKotlyar/Ultimate-PQ35-Upgrades` | Unlicensed (public GitHub) | 11 files (10 `.md`), 3.4 KB | PQ35 ECU part-number compatibility matrix (ABS, ACC, BCM, Camera, Gauge, SteeringWheel, Connectors) |
| `svcdec/` | `https://github.com/isublimity/SVCdec` | Unlicensed (public GitHub) | 2 files (`SVCdec.php`, `README.md`), 24.3 KB | Legacy VCDS `.clb` XOR/key-size decryption reference (historical `.clb` only; does NOT decrypt modern VCDS `.clb`/`.rod`) |
| `pq-flasher/` | `https://github.com/I-CAN-hack/pq-flasher` | Open-source (`LICENSE` included) | 14 files (8 `.py`, 1 `.yaml`), 34.4 KB | PQ35 KWP2000 / VW TP 2.0 protocol reference (`kwp2000.py`, dump/flash/session sequences) |
| `mqbcan/` | `https://github.com/jrjoaoramos/mqbcan` | Unlicensed (public GitHub) | 6 files (`README.md`, `readme.png`), 145.2 KB | Lightweight MQB CAN platform intro (Seat Leon 5F / Golf 7 / A3 8V); minimal data beyond README |

---

## 3. Verified Dead Ends & Closed Sources (Do Not Re-Search)

1. **`dspl1236/simos-suite` & `dspl1236/VAG-CP-Docs` (GitHub):** Both returned **HTTP 404 / Repository not found** on 2026-12-26 (deleted or made private).
2. **Bulk plaintext VCDS `.lbl` / modern `.clb` / `.rod` archives on GitHub, GitLab, and Archive.org:** Ross-Tech encrypts modern `.clb` and ASAM `.rod` label files; no open bulk plaintext `.lbl` archive larger than our already-local `vagdroid/labels/` (517 files) exists on public GitHub/GitLab/Archive.org. `isublimity/SVCdec` only targets legacy XOR-obfuscated `.clb` files. Archive.org only hosts VCDS user-manual PDFs explaining `.lbl` naming conventions.
3. **Raw ODIS ASAM ODX/PDX databases (`EV_ECM*`, `EV_BCM*`, `EV_Gatew*`):** Proprietary VAG IP; not redistributable in public Git repos. The legitimate path for users who own ODIS locally is `odis-project-explorer` (`dumpMWB.py` / `dumpAdaptations.py` / `dumpCoding.py` / `dumpDTC.py`) or `odxtools`.
4. **Forums (`drive2.ru`, `motor-talk.de`, `stemei.de`, `mhhauto.com`):** Either login/paywall-gated (`mhhauto.com`), anti-bot/Cloudflare-protected, or unstructured prose; **already distilled cleanly** into structured Markdown/JS in `kanaduchi-vwcoding/` (which directly aggregates Drive2.ru + German coding knowledge across 6 platforms).
5. **`TUMFTM/electric-vehicle-uds-dataset` `.parquet` telemetry blobs:** Hosted via Git LFS (multi-hundred-MB driving time series); intentionally skipped (`GIT_LFS_SKIP_SMUDGE=1`) and pointer stubs removed — all diagnostic metadata (`value_overview.csv`, 286 JSON histograms, 17 SQL schemas) is preserved locally.
6. **`data/vag/goingelectric_obd2_pids.json`:** Confirmed 2-byte empty file on disk; treat as quarantined/empty stub (use `goingelectric_eup_wiki.txt` + `vw_eup_carscanner.csv` instead).

---

## 4. Recommended WP18 Integration Steps (Prioritized)

### Priority 1 — Index Local Unlinked VAG Goldmine into `build_unified_sqlite.py` (Zero New External Dependencies)
1. **VCDS `.lbl`/`.LBL` + `.xpl` + `.scl` Importer (`tools/build_unified_sqlite.py`):**
   - Scan `data/vag/vagdroid/labels/` (case-insensitive `*.lbl` to capture all **517** files, including the 11 uppercase `.LBL`!), `data/vag/gnits-vag-labels/` (3 files), and `data/vag/vag-blocks/Labels/` (1 file) = **521 label files**.
   - Parse measuring blocks (`001,1,...` -> 17,887 rows), coding (`C00,...` -> 1,536 rows), adaptations (`A000,...` -> 3,439 rows), redirects (`REDIRECT,...`), security access (`S00,...`), and `vagdroid/labels/*.xpl` (19 long-coding bit maps). Tag all with `brand="vag"`, `vehicle_verified=0`, `confidence="imported_unverified"`.
2. **TUMFTM MEB UDS DID Importer (`data/global/tumftm-uds-decoder/python_can_recorder/ids.txt`):**
   - Parse the **211** `[CCAN=UDS,...]` entries across 8 MEB ECUs (`0x17FC0076`, `0x17FC007B`, `0x17FC007C`, `0x17FE00B9`, `0x710`, `0x744`, `0x746`, `0x7B0`) into SQLite PID/DID tables with exact `REG={0x22,hi,lo}`, `TYPE`, `CONV`, and German/English labels (cross-referenced with `tumftm-ev-uds-dataset/data/value_overview.csv`).
3. **Mirror Already-Parsed Rust Community CSVs into SQLite:**
   - Add `data/vag/meb-ev-can/VW MEB UDS PIDs list.csv` (**193** rows / **160 Ready**) and `data/vag/vw_eup_carscanner.csv` (**34** rows) to `build_unified_sqlite.py` so CLI/MCP/Web SQLite searches match Rust `community_sheets.rs`.
4. **GTE ContactorBox DBC (`data/vag/vw-gte-contactorbox/VW-ContactorBox.dbc`):**
   - Feed into the existing DBC indexer in `build_unified_sqlite.py` (7 messages, 13 signals).

### Priority 2 — Index Newly Hunted VAG Datasets (`data/vag/wp18_deep_hunt/`)
5. **ODIS UDS ECU Address Table (`vag-uds-ids/readme.md`):**
   - Parse the **90** `LL_*UDS` -> `(tx_id, rx_id)` mappings into both `build_unified_sqlite.py` and (optionally) a static VAG UDS ECU registry in `crates/openlaunch-core/src/oem_vag.rs` to supercharge UDS auto-discovery on MQB/MLB/MEB vehicles.
6. **Multi-Platform VAG Coding & Adaptation Index (`kanaduchi-vwcoding/docs/{MQB,MQB-Evo,PQ35,PQ26,MLB-Evo,MEB}/*.md` + `mk60ec1-longcode`):**
   - Add a lightweight Python parser in `tools/build_unified_sqlite.py` indexing the **205** Markdown coding/adaptation guides (platform, ECU address/name, title, adaptation channel / byte-bit snippets, RU/EN text) into FTS5 `coding_guides` / `documents` so users can search e.g. `"MQB 09 coding lights"` or `"MK60EC1 byte 16"` offline. Keep all write/coding hints strictly read-only informational (`vehicle_verified: false`).
7. **Simos18 Parameter Table (`simos-high-speed-logger/{parameters,tapp_parameters}.yaml`):**
   - Parse the **46 + 117 = 163** Simos18 engine parameters (name, RAM address, length, signedness, scaling, units) into SQLite for Simos18 UDS `$23`/`$2C` reference lookup.

### Priority 3 — Rust (`crates/openlaunch-core`) Enhancements & Hygiene
8. **`oem_vag.rs` Case-Insensitive `.lbl`/`.LBL` + `.xpl` Support:**
   - Ensure `oem_vag.rs` matches `.lbl` case-insensitively (capturing the 11 uppercase `.LBL` files in `vagdroid/labels/`) and add an `.xpl` byte/bit long-coding parser + `Cxx`/`LC,` coding section parser so offline VCDS label lookup works for both measuring blocks and long coding.
9. **Inventory Ledger (`tools/data_inventory.py`):**
   - Register `data/vag/wp18_deep_hunt/` entries and quarantine `data/vag/goingelectric_obd2_pids.json` (2-byte empty stub) so `tools/data_inventory.py --strict` stays at `skipped=0, unaccounted=0`.
