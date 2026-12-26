# WP22 Deep Hunt Report — Škoda / SEAT / Cupra / Audi DTCs, Model Coding & Open `.lbl` / ASAM `.odx` Ecosystems

**Date:** 2026-12-26  
**Hunter:** WP22 Hunter 2 (`automotive-deep-hunt` Phases 1–4, Multi-Language `DE`/`RU`/`PL`/`CS`/`ES`/`EN` + `HU`, Multi-Channel `GitHub`/`GitLab`/`Codeberg`/`Gitee`/`Archive.org`/Public Wikis)  
**Scope:** Expand Škoda, SEAT, Cupra, and Audi DTCs, model-specific VCDS/OBDeleven coding & adaptation tables (`Octavia`, `Superb`, `Fabia`, `Kodiaq`, `Leon`, `Ibiza`, `Ateca`, `Formentor`, `A3`, `A4`, `Q3`, `Q5`), VAG PR-code dictionaries, and open plaintext `.lbl` / ASAM `.odx` / `.odx-d` / `.pdx` parser ecosystems — without duplicating existing WP18/WP19 repos.  
**Policy & Guardrails:** Personal / non-commercial (`AGENTS.md` §5); strictly under gitignored `data/vag/wp22_deep_hunt/` (**15 MB** total, well below 100 MB cap); **zero** cracks/decrypters/DRM-bypass tools for Ross-Tech encrypted `.clb`/`.rod`; **zero** paywall/login/Cloudflare bypasses; **no edits** to `.rs`, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, or git state; all imported records keep `vehicle_verified: false`.

---

## 1. Phase 1 — Current SQLite Baseline & Existing `data/vag/` Deduplication Audit

Read-only query on `data/openlaunch_unified.sqlite` (2026-12-26):

| Brand | `dtcs` | `dids_pids` | `proxi_coding` | `ecus` | `can_messages` | `manuals` |
|---|---:|---:|---:|---:|---:|---:|
| `volkswagen` | 14,353 | 43,414 | 7,533 | 1,020 | 1,466 | 1,140 |
| `vag` | 1,284 | 5,912 | 354 | 127 | — | 8 |
| `audi` | **128** | 22,835 | **373** | 33 | 478 | 2 |
| `skoda` | **0** | 2,628 | **129** | 11 | 39 | 0 |
| `seat` | **0** | 7,162 | **189** | 8 | 79 | 0 |
| `cupra` | **0** | 2,681 | **13** | 6 | 49 | 0 |
| `porsche` | 260 | 9,446 | 31 | 136 | 79 | 0 |

**Existing local `data/vag/` assets verified and NOT duplicated:**
- `vagdroid` (517 `.lbl`/`.LBL` + 19 `.xpl` + 4 `.scl`), `gnits-vag-labels` (3 `.lbl`), `vag-blocks` (1 `.lbl`), `ross-tech`, `community_coding`, `mcd-diag-rs`, `vw-flash`, `wp18_deep_hunt/` (`kanaduchi-vwcoding`, `vag-uds-ids`, `odis-project-explorer`, `mk60ec1-longcode`, `bosch-mk60ec1-builder`, etc.), and `wp19_deep_hunt/` (`sgo-reader`, `unpacksgo`, `vag-frf-extractor`, `frfdumper`, `mqb-dataset-parser`, `dq250-mqb-bench-flash`, `ergissvag-can-esp32`, `dtc-database`).
- **Key Gap Confirmed:** While VW/Audi/Škoda/SEAT/Cupra share VAG 5-digit & SAE OBD-II DTCs at the group level, `skoda`/`seat`/`cupra` still have `0` brand-specific DTC rows and relatively thin model-specific coding/adaptation coverage (`cupra: 13`, `skoda: 129`, `seat: 189`, `audi: 373`). Additionally, our local `data/vag/odx/` had only 1 `.odx` sample (`VI_VW36X_001001.odx`) and no local open ASAM ODX/PDX parser suites.

---

## 2. Verified Downloaded Hits (`data/vag/wp22_deep_hunt/`, 15 MB total)

All 10 datasets/repositories below were verified as real, non-HTML-SPA, non-LFS-pointer payloads (`lfs_stubs=0` across all directories).

| Local Path (`data/vag/wp22_deep_hunt/...`) | OEM / Scope | Data Type | Source URL & Commit / SHA-256 | License | Verified Schema & Counts | Gap Filled & Recommended Path |
|---|---|---|---|---|---|---|
| `vag-coding-net/coding_guides_skoda_seat_cupra_audi.json` | **Audi, Škoda, SEAT, Cupra** | Model-specific VCDS/OBDeleven coding & adaptation guides (EN) | `https://www.vag-coding.net/` (`wp-json/wp/v2/pages`) · SHA-256 `bce00c742d07...` | `public-web-reference` | **3.71 MB** JSON: **2,327** step-by-step EN coding guides across **81 models** (**Audi: 999**, **Škoda: 702**, **SEAT: 566**, **Cupra: 60**), with extracted ECU addresses (`09`, `17`, `19`, `5F`, `44`, `03`, `A5`, etc.) & Security Access codes (`31347`, etc.) | **Massive leap** for `skoda` (+702), `seat` (+566), `cupra` (+60), `audi` (+999) in `proxi_coding` (`vehicle_verified: false`). Direct Python importer into `build_unified_sqlite.py`. |
| `vag-coding-net/fault_codes.json` | **VAG (VW/Audi/Škoda/SEAT/Cupra)** | DTCs (5-digit VAG ↔ SAE OBD-II P-code table) | `https://www.vag-coding.net/tutorials-information/fault-codes/` · SHA-256 `6be0a29ae2f3...` | `public-web-reference` | **696 KB** JSON: **2,075** parsed fault code entries (`vag_code`, `obd_code`, `description`). Overlap audit vs `openlaunch_unified.sqlite`: **164 net-new OBD codes + 1 net-new 5-digit VAG code** + 5-digit ↔ P-code cross-mapping | Fills **165 net-new VAG-group DTCs** & cross-reference mappings (`vehicle_verified: false`). Direct importer into `dtcs`. |
| `vag-extras-hu/vag_extras_coding.json` | **Audi, Škoda, SEAT, Cupra** | Model-specific VCDS/OBDeleven coding & retrofit guides (HU) | `https://vag-extras.hu/` · SHA-256 `68fe61e2f146...` | `public-web-reference` | **517 KB** JSON: **631** structured coding guides across **66 models** (**Škoda: 238**, **Audi: 193**, **SEAT: 150**, **Cupra: 50**) covering Octavia `1U`/`1Z`/`5E`/`NX`, Superb `3U`/`3T`/`3V`/`NZ`, Fabia `6Y`/`5J`/`NJ`/`PJ`, Kodiaq `NS7`/`PS`, Leon `1M`/`1P`/`5F`/`KL`, Ibiza `6L`/`6J`/`6F`, Ateca `KH`, Formentor `KM`, Born `K11`, Tavascan `KV`, Terramar `KX`, A3/A4/Q3/Q5/Q7 | Adds **MQB-Evo / MEB** coverage (Octavia NX, Superb NZ, Formentor KM, Born, Tavascan, Terramar) + multi-language HU coding reference (`vehicle_verified: false`). |
| `obd-tools-pr-codes/pr-codes.ts` | **VAG (VW/Audi/Škoda/SEAT/Cupra)** | VAG 3-character PR-code build-option dictionary | `https://github.com/itsEzz/obd-tools` (`src/lib/pr-codes.ts`) · SHA-256 `0953c599d7fb...` | `MIT` | **1.35 MB** TypeScript array: **14,275** VAG PR-codes (`code`, `codeGroup`, `description`, e.g., `MOT`, `STR`, `BAV`, `LRA`) + `LICENSE.md` | **Brand-new diagnostic dimension** for OpenLaunch TR: PR-codes decode exact brake/ABS/ECU/engine/trim hardware on VW/Audi/Škoda/SEAT/Cupra build stickers! |
| `odxtools/` | **Cross-OEM / VAG ASAM ODX** | Open ASAM ODX/PDX parser (Python) + open sample `.odx-c`/`.pdx` | `https://github.com/mercedes-benz/odxtools` (`f48f3e0a6db9`) | `MIT` | **3.9 MB** (459 files): Full ISO-22901 Python ODX/PDX parser, CLI (`odxtools browse/decode/snoop`), + open sample containers (`examples/data/UDSOnCAN_CPS.odx-c`, `examples/somersault.pdx`, `examples/somersault_modified.pdx`) | Industry-standard external CLI bridge & parser reference for user-supplied VAG `.odx`/`.pdx` databases. |
| `autors-odx/` | **Cross-OEM / VAG ASAM ODX** | Open ASAM ODX/PDX/`odx_flash`/`odx_multifile` parser (Rust) | `https://github.com/H2O2-IO/autors` (`crates/autors-odx`, `683dd7f35b85`) | `Apache-2.0` | **480 KB** (6 files, sparse checkout): `odx.rs`, `odx_flash.rs`, `odx_multifile.rs` (`DOCREF` & PDX zip resolution), `odx_tail.rs`, `error.rs`, `lib.rs` | Pure-Rust ASAM ODX/PDX parser reference (`serde` + `quick-xml`) directly aligned with `openlaunch-core`! |
| `odx-converter/` | **Cross-OEM / ASAM ODX** | Eclipse OpenSOVD ODX → MDD converter + **6 open `.odx-d` schemas** | `https://github.com/eclipse-opensovd/odx-converter` (`20349638ae1c`) | `Apache-2.0` | **2.4 MB** (223 files): Java ODX/PDX compiler + **6 open `.odx-d` XML test schemas** (`base-variant.odx-d`, `ecu-variant.odx-d`, `functional-group.odx-d`, `protocol.odx-d`, `lenient-base.odx-d`, `snref-base.odx-d`) | Open `.odx-d` test fixtures for cross-testing OpenLaunch ODX parsers (previously only 1 `.odx` file locally). |
| `dtcsweep/` | **VW / Audi / Škoda / SEAT** | Read-only MQB/MQB-Evo 11-bit & 29-bit CAN UDS DTC scanner (Python) | `https://github.com/NinjaStyle82/dtcsweep` (`e1d88ae8d333`) | `MIT` | **372 KB** (22 files): `dtcsweep.py`, `tests/sim_car.py` (simulated VAG car!), `tests/fixtures/vcds-sample.txt`, `examples/sample-output.txt`, `docs/interpreting.md` | **Read-only UDS DTC sweep reference + mock VAG car (`sim_car.py`)** for cross-testing our UDS `0x19` scanner. |
| `audi-q3-8u-ads/` | **Audi (Q3 8U)** | ECU dataset hex maps + Gateway RE notes | `https://github.com/mrfixpl/Audi-q3-8u-ADS` (`1a20641250ce`) | `unlicensed-public-github` | **580 KB** (9 files): `datasets/19-gateway/0x1200_*.txt` (3), `datasets/5f-rmc2/0xF00610_*.txt` (2), `gateway_dataset_reverseEngineering.txt` | Concrete Audi Q3 8U `19-Gateway` & `5F-RMC2` parameterization reference (read-only metadata only). |
| `coding-compare/` | **VAG (VCDS)** | VCDS AutoScan parser & coding diff tool (C#) | `https://github.com/online-VCDS/CodingCompare` (`f3bbd48252da`) | `MIT` | **628 KB** (31 files): C# AutoScan parser (`CodingCompare.cs`, `Helper.cs`, DE/EN resources) | Reference grammar for parsing VCDS AutoScan text dumps (ECU address, part number, coding string, fault codes). |
| `vw-mk60ec1-abs-decoder/` | **VW / Audi / Škoda / SEAT** | Bosch MK60EC1 ABS/ESP long-coding decoder (JS) | `https://github.com/phnahes/vw_mk60ec1_abs_decoder` (`a30b0f380aab`) | `unlicensed-public-github` | **172 KB** (5 files): `decoder.js`, `index.html` | Third independent MK60EC1 long-coding bit-definition source for cross-checking `mk60ec1-longcode` & `bosch-mk60ec1-builder`. |

*(Note: `vag-coding-net/` contains both `coding_guides_skoda_seat_cupra_audi.json` and `fault_codes.json` inside the same folder — 10 directories / 11 logical datasets totaling **15 MB**.)*

---

## 3. Verified Online Candidates (Not Downloaded — Reference / >100 MB / External)

| Source URL | OEM / Type | License | Verified Status | Why Not Downloaded |
|---|---|---|---|---|
| `https://github.com/jilleb/mqb-pm` | SEAT / Cupra / Škoda / VW MQB Performance Monitor & FPA coding (`40.9 MB`, 291★) | `GPL-3.0` | `200 OK` | Heavy Android Auto APK/media repo (~41 MB); FPA coding notes are in GitHub Issues rather than structured tables. |
| `https://github.com/riz4d/OpenVAG` | VAG DTC FastAPI server + SQLite schema (`147 KB`, 3★) | `MIT` | `200 OK` | Repo contains `db/schema.sql` and `db/README.md` (describing 995 DTCs / 1,103 variants / 341 components), **but the actual SQLite DB file is gitignored and not attached to any GitHub Release** (0 releases). Schema only. |
| `https://github.com/mrfixpl/mqb-sniffer` | MQB CAN-BUS sniffer (`25 KB`, 97★) | `unlicensed-public-github` | `200 OK` | Lightweight Arduino CAN sniffer sketch; no static DTC/DID/coding table. |
| `https://archive.org/details/2004-skoda-octavia-ii-1z-workshop-manual-gearbox-0am-dsg` (+ `brake-systems`, `gearbox-02s`, `gearbox-0a4`, `1.672-75-kw-mpi-engine`) | Škoda Octavia II (1Z) Workshop Manuals (PDFs) | Public Archive.org Texts | `200 OK` (Archive.org API) | Large copyrighted workshop manual PDFs — log as `tools/manuals_fetch.py` / `tools/ocr_schematics.py` candidates only; do not bulk-download in WP22. |
| `https://gitee.com/dujunqiu/fake_uds_server` & `https://gitee.com/NoSloth/VehicleDiagnostics` | Chinese-language Python UDS ISO-14229 simulator & toolset | Public Gitee | Indexed via web search | Generic UDS tooling (no VAG-specific DTC/ODX payload); good future cross-test simulator candidate. |

---

## 4. Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| Škoda Forums (EN) | `https://www.briskoda.net/forums/forum/23-diagnostics-vcds/` | Forum | **HTTP 403 Forbidden** (anti-bot protection); not bypassed | 2026-12-26 |
| Škoda Forums (DE) | `https://www.skodacommunity.de/` | Forum | **HTTP 403 Forbidden** (anti-bot protection); not bypassed | 2026-12-26 |
| SEAT / Cupra Forums (EN) | `https://www.seatcupra.net/forums/` | Forum | **Cloudflare-fronted (`cf-ray`)** unstructured forum; not bypassed | 2026-12-26 |
| Audi MIB2 Coding | `https://github.com/Toprr/audi-a6-a7-c7-mib2-high-diy-info-database` | GitHub API | **HTTP 404** — repository deleted or renamed | 2026-12-26 |
| VAG DTC API DB | `https://github.com/riz4d/OpenVAG` | GitHub | **Schema only** (`db/schema.sql`) — actual 2.1 MB SQLite DB is gitignored and `0` GitHub Releases exist | 2026-12-26 |
| VAG Diagnostics | `https://github.com/UnicornMotors/Volkswagen.Diagnostics` | GitHub | **Hollow repo** — only 2 files (`LICENSE`, `README.md`), zero diagnostic data | 2026-12-26 |
| VAG Coding | `https://github.com/Korni22/VAG-Coding` | GitHub | **Minimal** — only 1 file (`MQB/Golf 7 FL.md`), already superseded by `vag-coding.net` + `kanaduchi-vwcoding` | 2026-12-26 |
| Audi/VW Diagnostic App | `https://github.com/kodiakbadd/VehicleDiagnostic` | GitHub | **Rejected (synthetic demo data)** — `parameterDatabase.js` (12 KB) contains generic placeholder PIDs (`0x2001 Throttle Response`), not real OEM UDS/VCDS data | 2026-12-26 |
| OBD-II Codes Org | `https://api.github.com/orgs/OBDIICodes/repos` | GitHub API | **HTTP 403** unauthenticated GitHub REST API rate limit exceeded during probe | 2026-12-26 |
| Plaintext VCDS `.lbl` bulk archives | GitHub / GitLab / SourceForge searches for `1K0-907-379`, `5Q0-937-084`, `038-906-019`, `8P0-907-279` `.lbl` | Code Forges | **0 new bulk plaintext `.lbl` archives** found beyond our already-local `data/vag/vagdroid/labels/` (517 `.lbl`/`.LBL`). Modern Ross-Tech `.clb`/`.rod` remain proprietary encrypted (never cracked/bypassed). | 2026-12-26 |
| Czech / Spanish VAG DTC PDFs | `scribd.com` / `autodiagnostika.sk` / `autodoc.cz` | Web / Forums | Paywall/login-gated (`scribd.com`) or generic SAE J2012 P0xxx tables (`autodoc.cz`); not bypassed | 2026-12-26 |

---

## 5. Post-Import Integration & Verification Checklist (For Implementation Agent)

1. **Ingest `vag-coding-net/` & `vag-extras-hu/` into `tools/build_unified_sqlite.py`:**
   - Parse `data/vag/wp22_deep_hunt/vag-coding-net/coding_guides_skoda_seat_cupra_audi.json` (**2,327** EN guides: `audi: 999`, `skoda: 702`, `seat: 566`, `cupra: 60`) and `data/vag/wp22_deep_hunt/vag-extras-hu/vag_extras_coding.json` (**631** HU guides: `skoda: 238`, `audi: 193`, `seat: 150`, `cupra: 50`) into `proxi_coding` with exact `brand`, `model`, `ecu`, `source`, `license="public-web-reference"`, `confidence="community_coding_guide"`, and `vehicle_verified=0`.
   - Parse `data/vag/wp22_deep_hunt/vag-coding-net/fault_codes.json` (**2,075** rows, **165 net-new** codes) into `dtcs` (and cross-tag/alias shared VAG DTCs cleanly for `skoda`, `seat`, `cupra`, `audi` via `vag_group_shared` without duplicating raw rows).
2. **Index VAG PR-Codes (`obd-tools-pr-codes/pr-codes.ts`):**
   - Parse the **14,275** MIT-licensed VAG PR-codes (`code`, `codeGroup`, `description`) into a lookup table (or `proxi_coding` / `manuals` with `kind="vag_pr_code"`, `brand="vag"`, `license="MIT"`, `vehicle_verified=0`) so users can decode any VW/Audi/Škoda/SEAT/Cupra build sticker offline.
3. **Wire Open ODX Parsers & Cross-Test Fixtures:**
   - Use `data/vag/wp22_deep_hunt/odx-converter/converter/src/test/resources/synthetic-odx*/*.odx-d` (**6 `.odx-d` files**) + `odxtools/examples/*.{odx-c,pdx}` (**3 files**) as offline unit-test fixtures for OpenLaunch's ODX reader, using `autors-odx` (`Apache-2.0` Rust) and `odxtools` (`MIT` Python) as architectural / CLI-bridge references.
   - Use `dtcsweep/tests/sim_car.py` as an independent read-only VAG UDS `0x19` cross-test reference.
4. **Inventory & Safety Verification:**
   - Register all `data/vag/wp22_deep_hunt/` directories in `tools/data_inventory.py` (`parsed` / `reference`) and verify `python3 -B tools/data_inventory.py --strict` reports `skipped=0`, `unaccounted=0`.
   - Rebuild and validate `openlaunch_unified.sqlite` via `python3 -B tools/build_unified_sqlite.py` and `python3 -B tools/test_unified_sqlite.py`.
   - Keep all coding/dataset records strictly informational (`vehicle_verified: false`); never weaken `--mode real` or MCP read-only safety gates.
