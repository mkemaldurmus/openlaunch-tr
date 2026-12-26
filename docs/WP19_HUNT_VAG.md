# WP19 Deep Hunt Report — VAG Multi-Brand & ODX/CLB (`VW / Audi / Škoda / SEAT / Cupra`)

**Date:** 2026-12-26  
**Hunter:** WP19 Hunter 1 (`automotive-deep-hunt` Phases 1–4)  
**Scope:** Close SQLite gaps for `audi` (128 DTCs, 0 coding), `skoda` / `seat` / `cupra` (0 DTCs, 0 coding), and deepen `.clb`/`.lbl`/`.odx`/`.pdx`/`.frf`/`.sgo` + DSG (`DQ200`/`DQ250`/`DQ381`/`DQ500`/`DL382`/`DL501`) and `MQB`/`MQB-Evo`/`PQ25`/`PQ35`/`MEB` coverage.  
**Policy:** Personal / non-commercial (`AGENTS.md` §5); all downloaded repos remain strictly under gitignored `data/vag/wp19_deep_hunt/` (**~19.4 MB** total, well under the 100 MB mobile-data cap); **no `.rs`, `PLAN.md`, `AGENTS.md`, `tools/`, or `openlaunch_unified.sqlite` edits**; all imported records keep `vehicle_verified: false`.

---

## 1. Current SQLite Gap Baseline (Read-Only Query on `data/openlaunch_unified.sqlite`)

| Brand | `dtcs` | `dids_pids` | `proxi_coding` | `ecus` | `can_messages` | `manuals` |
|---|---:|---:|---:|---:|---:|---:|
| `volkswagen` | 13,825 | 43,414 | 7,533 | 585 | 1,466 | 1,140 |
| `vag` | 615 | 5,897 | 180 | 117 | — | — |
| `audi` | **128** | 22,835 | **0** | 33 | 478 | 2 |
| `skoda` | **0** | 2,628 | **0** | 11 | 39 | 0 |
| `seat` | **0** | 7,162 | **0** | 8 | 79 | 0 |
| `cupra` | **0** | 2,681 | **0** | 6 | 49 | 0 |
| `porsche` | 260 | 9,446 | 31 | 136 | 79 | 0 |
| `bentley` | 54 | 1,341 | 2 | 47 | 9 | 0 |
| `lamborghini` | 0 | 353 | 0 | 0 | 0 | 0 |

*(Note: `routines` holds 876 `vag`, 280 `porsche`, 14 `bentley`, plus 18 cross-brand VAG entries.)*

---

## 2. Phase 1 — Local `data/vag/` Unlinked / Mis-Tagged Brand Audit (Zero Downloads)

Before touching the web, auditing existing local files revealed why `audi`, `skoda`, `seat`, and `cupra` look empty in `dtcs` and `proxi_coding`: **substantial multi-brand VAG content is already on disk** under `data/vag/`, either unindexed or attributed only to `volkswagen`/`vag`!

| Local Asset Path | Exact Size / Files | Brand / Platform Mentions Verified on Disk | Real Gap vs. SQLite |
|---|---|---|---|
| `data/vag/ross-tech/fault_codes_full.json` | 688,853 chars | `audi: 179`, `seat: 85`, `skoda: 8`, `dsg: 12`, `mqb: 11`, `pq35: 9`, `pq25: 4` | DTCs exist, but brand tags are collapsed into `volkswagen`/`vag` (not mirrored/aliased to `audi`/`seat`/`skoda`). |
| `data/vag/ross-tech/procedures_and_coding.json` | 708,683 chars | **`audi: 721`, `seat: 360`, `skoda: 87`, `cupra: 2`, `dsg: 36`, `dq500: 2`, `mqb: 23`, `pq35: 4`, `pq25: 3`, `meb: 1`** | **Unindexed for `audi`/`skoda`/`seat`/`cupra` in `proxi_coding`!** |
| `data/vag/community_coding/carscanner_coding_guides.json` | 96,721 chars | **`seat: 130`, `skoda: 113`, `audi: 69`, `cupra: 2`, `mqb: 14`, `dq200: 3`, `dq250: 3`, `dq381: 1`, `dq500: 3`, `dsg: 4`** | Multi-brand coding guides + DSG mentions already parsed locally. |
| `data/vag/community_coding/mrfix_vag_posts.json` | 66,294 chars | `audi: 82`, `seat: 40`, `skoda: 23`, `dsg: 2`, `mqb: 1` | Ready for brand-alias tagging in `proxi_coding`/`manuals`. |
| `data/vag/community_coding/carscanner_posts.json` | 40,011 chars | `seat: 35`, `skoda: 27`, `audi: 16`, `cupra: 1`, `mqb: 6` | Same. |
| `data/vag/wp18_deep_hunt/kanaduchi-vwcoding/docs/` | 202 `.md` files | **`seat: 167`, `audi: 112`, `a6: 76`, `octavia: 75`, `a3: 23`, `superb: 14`, `dsg: 14`, `fabia: 12`, `leon: 10`, `cupra: 8`, `skoda: 7`, `formentor: 6`, `kodiaq: 4`, `q7: 4`** | Platform guides already present locally — brand/model extraction yields immediate `audi`/`skoda`/`seat`/`cupra` coding coverage. |
| `data/vag/vw-flash/data/dtcs.csv` | **657 rows** (+ header) | Schema: `code,pcode,name,symbol` (e.g., `14823,P060600,ECM/PCM Processor,SV_ERR_SYM_ACQ_KNK.14823`) | VAG Simos 5-digit decimal ↔ 7-char P-code ↔ firmware symbol mapping. |
| `data/vag/vw-flash/data/box_codes.csv` | **435 rows** (+ header) | Schema: `box_code,box_version,engine_name,cboot_version,asw_version,cal_version,ecm3_address_start,ecm3_address_end,allowed_boxcodes` | Simos10/12/18 ECU box-code matrix for VW/Audi/Škoda/SEAT. |
| `data/vag/vagdroid/labels/` | 517 `.lbl`/`.LBL` | **Only 2 transmission labels** (`02E-300-0xx.lbl`, `09G-927-750.lbl`) | Confirms genuine **DSG label gap** (`DQ200`/`0AM`/`0CW`, `DQ381`/`0GC`, `DQ500`/`0BH`/`0BT`, `DL501`/`0B5`, `DL382`). |

*(Note: `data/vag/obdb/` already holds 90 VAG model dirs including `Audi-*`, `Cupra-{Born,Formentor,Leon,Tavascan,Terramar}`, `Porsche-*`, and `Skoda`/`Seat` — already reflected in `dids_pids`.)*

---

## 3. Verified Downloaded Hits (`data/vag/wp19_deep_hunt/`, ~19.4 MB total)

All 8 repositories below were shallow-cloned (`GIT_LFS_SKIP_SMUDGE=1`) and verified against raw files (non-HTML, non-LFS).

| Local Path (`data/vag/wp19_deep_hunt/...`) | Upstream URL & HEAD SHA | License | Exact Size / Schema & Counts | Gap Filled & Value |
|---|---|---|---|---|
| `sgo-reader/` | `https://github.com/calledit/SGML_Object_File_reader` (`abfea7ff904b`) | `MIT` | **3.9 MB**, 11 files: `read_sgo.php` + **5 real `.sgo` test fixtures** (`3T0907379C_0106.sgo` 823 KB Škoda Superb 3T ABS/ESP MK60EC1; `lh0013501*.sgo` 353 KB × 3; `lh0023305.sgo` 37 KB) + 3 `.bin` outputs | **SGO v2 parser + real Škoda `.sgo` fixtures** for cross-testing an OpenLaunch SGO reader. |
| `unpacksgo/` | `https://github.com/prj/unpacksgo` (`72627c047e94`) | `AGPL-3.0` | **228 KB**, 13 files: `sgounpack.py` + **10 ECU memory maps** (`edc15`, `edc15_flash_only`, `edc15_total`, `edc16_2mb`, `edc17cp14_separate`, `gs19`, `med17`, `med9_2.5mb_separate`, `med9_2.5mb_winols`, `unknown`) | **VAG SGO XOR unpacker + ECU memory map reference** (covers EDC15/16/17, MED9/17, GS19). |
| `vag-frf-extractor/` | `https://github.com/kolyandex/VAG-FRF-Extractor` (`9d4c99fd07bb`) | `unlicensed-public-github` | **224 KB**, 15 files: C# `.frf` decryptor (`Key.cs`, `Form1.cs`, `.sln`) | Independent `.frf` → `.odx` decryption reference alongside `vw-flash/frf/decryptfrf.py`. |
| `frfdumper/` | `https://github.com/trick77/frfdumper` (`c5eecb42d2ce`) | `unlicensed-public-github` | **184 KB**, 11 files: Java Maven `.frf` → ODX metadata dumper (`FrfDumper.java`, `OdxHandler.java`, `OdxData.java`, `Security.java`) | Third independent `.frf` ODX metadata parser reference (great for cross-verifying ODX XML extraction). |
| `mqb-dataset-parser/` | `https://github.com/OneB1t/MQBDatasetParser` (`f01d3148e011`) | `MIT` | **1.9 MB**, 20 files: C# MQB XML dataset parser (`DatasetXml.cs`, `DatasetXmlGerman.cs`, `CRC16Reversed.cs`, `CRC32Reversed.cs`) + `release.zip` | **MQB parameterization dataset XML/CRC parser** (useful for read-only dataset inspection). |
| `dq250-mqb-bench-flash/` | `https://github.com/TheFlashBold/DQ250-MQB-Bench-Flash` (`c890031501da`) | `GPL-3.0` | **344 KB**, 4 files: `dq250_bench_flash.py` (**3,216 lines**) + `README.md` | **Rich DQ250-MQB (TC1766) UDS/CAN protocol reference** (CAN IDs, session sequences, memory layout; read-only reference only — never enables flashing in `--mode real`). |
| `ergissvag-can-esp32/` | `https://github.com/axon003/ergissvag-can-esp32` (`2b0b43547a91`) | `GPL-3.0` | **3.4 MB**, 56 files: ESP32 OBD-II/UDS/TP2.0 firmware (`tp20.cpp` 414 lines, `veh.cpp` 219 lines with `0x2203`/`0x2206`/`0x2212`/`0x10E6`/`0x121C`/`0x18DA`/`0x2006`/`0x2050`/`0x20A8`, `obd_pid.cpp`, `dtcall.cpp`) | Compact **VW/SEAT/Škoda/Audi TP 2.0 + UDS `0x22` reference** for cross-testing `vw_tp20.rs`. |
| `dtc-database/` | `https://github.com/Wal33D/dtc-database` (`6b5944b6bac7`) | `MIT` | **9.2 MB** (`data/dtc_codes.db` 3.2 MB SQLite + `data/source-data/*.txt`; duplicate Android asset copy): **18,655 rows** (9,341 generic + 9,314 OEM incl. `VOLKSWAGEN`: 528, `OTHER`: 2,620) | **Overlap audit: 0 new DTC codes** vs. existing `openlaunch_unified.sqlite` (all 528 VW & all 9,314 non-generic codes already exist in our DB). Keep as **secondary cross-check / confidence source** only; do **not** double-import. |

---

## 4. Verified Online Reference & Tooling Candidates (Not Downloaded)

| Source URL | Type / License | Verified Status (2026-12-26) | Why Useful / Why Not Downloaded |
|---|---|---|---|
| `https://github.com/mercedes-benz/odxtools` | Python ASAM ODX/PDX library (`MIT`, 345★, 4.8 MB) | `200 OK` | Industry-standard ISO-22901 ODX/PDX parser for user-supplied VAG ODX files (external CLI bridge candidate). |
| `https://github.com/eclipse-opensovd/odx-converter` | Java ODX → MDD converter (`Apache-2.0`, 13★, 648 KB) | `200 OK` | Alternative ODX compiler for lightweight runtime stacks. |
| `https://github.com/life-challenge/DiagTools` | Python+PyQt6 CAN/UDS + DBC/ODX/A2L (`MIT`, 8★, 1.1 MB) | `200 OK` | Cross-test UDS/ODX reference. |
| `https://github.com/perkthefox/mqb-kshutz-kaput` | MQB CP/SWaP `.frf`/`.odx-f` tool (`NOASSERTION`, 63★, 104 KB) | `200 OK` | Read-only research reference on MQB `.odx-f`/`.frf` containers (never expose write/patch in `--mode real`). |
| `https://github.com/sadred/mqb-gateway-cp-swap-studyosu` | Turkish-language MQB J533 (`3Q0 907 530`) study (`NOASSERTION`, 3★, 373 KB) | `200 OK` | Turkish community reference for MQB Gateway. |
| `https://github.com/jilleb/mqb-soundaktor` | 010 Editor template for MQB Soundaktor (`MIT`, 75★, 2.0 MB) | `200 OK` | Template reference only (binary parameterization). |
| `https://github.com/Matrix-aas/simemu` | TriCore ECU/TCU emulator (`DQ200_G2` / `0CW`) | `200 OK` | Interesting future simulator/cross-test target for DQ200 `0CW`. |
| `https://www.volkspage.net/technik/ssp/` | Public VW SSP PDF archive (SSP 308 DQ250/02E, SSP 390 DQ200/0AM, SSP 454 DQ500/0BT) | `200 OK` | Public PDF target for `tools/manuals_fetch.py` / `tools/ocr_schematics.py` when desired (keep PDFs local & gitignored). |
| `https://vwcoding.ru/` | RU MQB/PQ coding guide wiki | `200 OK` | Already largely distilled in `data/vag/wp18_deep_hunt/kanaduchi-vwcoding/` (202 `.md` files). |

---

## 5. Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| VAG / Simos / DSG | `https://github.com/dspl1236/vag-tcu-tools` | GitHub API | **HTTP 404** — repository deleted or private | 2026-12-26 |
| VAG / Simos | `https://github.com/dspl1236/VAGFlasher` | GitHub API | **HTTP 404** — repository deleted or private | 2026-12-26 |
| VAG / Simos | `https://github.com/dspl1236/simos-suite` | GitHub API | **HTTP 404** — repository deleted or private (re-confirmed) | 2026-12-26 |
| VAG DTC | `https://github.com/OpenVAG` (`OpenVAG/OpenVAG`, `OpenVAG/dtc-api`) | GitHub API | **HTTP 404** — org/repos not found | 2026-12-26 |
| VAG Coding (DE) | `https://www.stemei.de/` | Web | **SSL `CERTIFICATE_VERIFY_FAILED`** (unable to get local issuer certificate) — not bypassed | 2026-12-26 |
| VAG GitHub Search | `https://api.github.com/search/repositories` | GitHub API | **HTTP 403** unauthenticated search rate limit exceeded (shared IP quota) | 2026-12-26 |
| VAG `.clb`/`.rod`/ODIS | Public bulk plaintext VCDS `.clb` / modern `.rod` / ODIS `.odx`/`.pdx` archives | GitHub / Archive.org | Proprietary encrypted VAG/Ross-Tech IP; no legal open bulk archive beyond local `vagdroid` (517 `.lbl`/`.LBL`) | 2026-12-26 |
| VAG Multi-Brand DTC | `Wal33D/dtc-database` (`data/dtc_codes.db`) | GitHub (local clone) | **0 new DTC codes** vs. existing `openlaunch_unified.sqlite` (528 VW + 9,314 non-generic already present) — cross-check only | 2026-12-26 |
| VAG Forums | `mhhauto.com`, `drive2.ru`, `motor-talk.de` | Forum | Login/paywall-gated or Cloudflare/anti-bot (per WP18); never bypassed | 2026-12-26 |

---

## 6. Concrete `WP19-B` Ingestor & Normalization Instructions

1. **Multi-Brand VAG Tagging / Aliasing (Zero Network, Biggest Immediate Win):**
   - Remember that VW, Audi, Škoda, SEAT, and Cupra **share the exact same VAG diagnostic codes and platform ECUs** (MQB/MQB-Evo/PQ25/PQ35/MEB). Combined with `wp19-brand-alias-norm`, queries for `--brand audi`, `--brand skoda`, `--brand seat`, or `--brand cupra` should resolve shared `vag`/`volkswagen` DTCs and coding entries (clearly marked `scope: "vag_group_shared"` and `vehicle_verified: false`).
   - Specifically ingest brand-tagged sections from **already-local** files into `proxi_coding` / `dtcs` / `manuals`:
     - `data/vag/ross-tech/procedures_and_coding.json` (`audi: 721`, `seat: 360`, `skoda: 87`, `cupra: 2`, `dsg: 36`)
     - `data/vag/community_coding/carscanner_coding_guides.json` (`seat: 130`, `skoda: 113`, `audi: 69`, `cupra: 2`, `dq200/250/381/500`)
     - `data/vag/wp18_deep_hunt/kanaduchi-vwcoding/docs/` (extract model→brand tags: `octavia`/`superb`/`kodiaq`/`fabia` → `skoda`, `leon`/`ibiza`/`ateca` → `seat`, `formentor`/`born` → `cupra`, `a3`/`a4`/`a6`/`q5`/`q7` → `audi`)
2. **Simos DTC & Box-Code Tables (Already Local in `data/vag/vw-flash/data/`):**
   - Ingest `data/vag/vw-flash/data/dtcs.csv` (**657 rows**) mapping 5-digit VAG decimal DTC ↔ 7-char P-code ↔ firmware symbol into `dtcs` (`brand="vag"`, `confidence="imported_unverified"`, `vehicle_verified: 0`).
   - Ingest `data/vag/vw-flash/data/box_codes.csv` (**435 rows**) into `ecus` (`kind="simos_box_code"`).
3. **Register `data/vag/wp19_deep_hunt/` in `tools/data_inventory.py`:**
   - Label `sgo-reader`, `unpacksgo`, `vag-frf-extractor`, `frfdumper`, `mqb-dataset-parser`, `dq250-mqb-bench-flash`, `ergissvag-can-esp32` as `reference` / `binary` (for `.sgo`/`.bin` fixtures).
   - Label `dtc-database` as `reference` (do **not** bulk-insert into `dtcs` since delta is 0; optionally note duplicate `android/.../dtc_codes.db`).
   - Verify `python3 -B tools/data_inventory.py --strict` reports `skipped=0, unaccounted=0`.
4. **Safety & Read-Only Guardrails:**
   - `dq250-mqb-bench-flash`, `unpacksgo`, `vag-frf-extractor`, and `mqb-dataset-parser` are strictly offline reference/parser tools — **never** wire flash/write/CP-patch actions into `--mode real` or MCP.
   - All newly indexed rows keep `source`, `license`, `confidence`, and `vehicle_verified: false`.
   - Rebuild/verify SQLite via `python3 -B tools/build_unified_sqlite.py` and `python3 -B tools/test_unified_sqlite.py`.
