# WP22 Hunter 3 — Fiat / Alfa Romeo PROXI (0..235) Community Maps & Opel / GM Open Tables

> **Date:** 2026-12-26  
> **Scope:** Exhaustive multi-language (`IT`, `PL`, `RU`, `TR`, `DE`, `EN`) and multi-channel (`GitHub`, `GitLab`, `Codeberg`, `Archive.org`, public forums/wikis: `giuliatech.com`, `vk2.net`, `clubtipo.eu`, `egeaclub.com`, `fiatklubpolska.pl`, `alfaowner.com`, `fiatforum.com`) deep hunt following `.agents/skills/automotive-deep-hunt/SKILL.md`.  
> **Policy & Guardrails:** Strictly personal / non-commercial (`AGENTS.md` §5). Zero cracks, decrypters, paywall/login/Cloudflare bypasses, or commercial OP-COM/VauxCom/MultiECUScan encrypted binary extraction. All downloaded datasets live strictly under gitignored `data/gm/wp22_deep_hunt/` (**15 MB**) and `data/stellantis/wp22_deep_hunt/` (**4.7 MB**) — **19.7 MB total** (well below the 100 MB cap). All records carry `vehicle_verified: false`. Zero `.rs` files, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, or git state were modified.

---

## 1. Phase 1 — Baseline & Deduplication Audit (No Duplicates of Existing Repos)

Read-only audit of `data/openlaunch_unified.sqlite` and existing `data/stellantis/` + `data/gm/` directories before hunting:

| Brand | `dtcs` | `dids_pids` | `proxi_coding` | `ecus` | `can_messages` | Key Existing Local Assets (Avoided Duplicating) |
|---|---:|---:|---:|---:|---:|---|
| `fiat` | 747 | 4,452 | 98 | 982 | 50 | `fiat_tr/` (`akhu_proxi_gist.txt`, `forum_proxi_snippets.json`, 38 saved HTML pages), `bosch-edc16c39`, `iaw-scan-3`, `x290-body-can`, `fiatmon`, `fiatcan` |
| `alfaromeo` | 52 | 740 | **0** | 114 (+9 `alfa`) | 17 | `alfa-giulia-stelvio-pids`, `alfix`, `OBDb/Alfa-Romeo-*` |
| `jeep` | 504 | 3,019 | **0** | 26 | 62 | `OBDb/Jeep-Renegade` (already in `data/stellantis/obdb/`) |
| `lancia` | **0** | **0** | **0** | 71 | **0** | `iaw-scan-3` (WP19) |
| `opel` | 152 | 783 | **0** | 5 | 43 | `astra-h-public`, `car-can-message-db`, `GM-ECU-Simulator`, `opencom`, `OpelDiag`, `maxpfeif-GMLAN`, `opel-astra-h-odb2-display`, `arduino-gmlan`, `opel-dpf-monitor` |
| `vauxhall` | **0** | 3,076 | **0** | **0** | **0** | `data/gm/obdb/` had `VauxhallOpel-Astra`, `VauxhallOpel-Ampera`, `Vauxhall-Mokka-e` (**0 signals**!), and was **missing Corsa & Mokka** |
| `gm` | 7,922 | 2,129 | 6 | 58 | **0** | `gocan`, `obd2core`, `opendbc`, `GM-ECU-Simulator` (WP19) |

**Primary Gaps Targeted:**
1. **`alfaromeo` `proxi_coding = 0`**, **`jeep` `proxi_coding = 0`**, and incomplete Fiat `0..235` PROXI byte coverage beyond CarPlay/AA snippets.
2. **Opel / Vauxhall missing models** (`Corsa`, `Mokka`, `Astra J`, `Corsa D`, `Insignia`, `Zafira`) — especially UDS `0x22` / GMW3110 `0x1A` DIDs and CAN bus IDs.

---

## 2. Verified Hits Table (Downloaded & Raw-Payload Inspected)

Every entry below was downloaded into gitignored `data/*/wp22_deep_hunt/` and verified byte-for-byte (exact file counts, schemas, commits, licenses, and SQLite deltas).

| # | OEM / Scope | Data Type | Source URL & Commit / Access | License | Local Path & Size | Verified Schema & Counts | SQLite Delta / Gap Filled | Recommended WP22-B Action |
|---|---|---|---|---|---|---|---|---|
| 1 | **Opel / Vauxhall Corsa** (CMP/e-CMP + ICE) | **UDS `0x22` DIDs & Signals** (`OBDb v3`) | https://github.com/OBDb/VauxhallOpel-Corsa (`75a3a9b`, 2026-12-15) | `CC-BY-NC-SA` (OBDb `LICENSE`) | `data/gm/wp22_deep_hunt/OBDb-VauxhallOpel-Corsa/` (500 KB) | `signalsets/v3/default.json`: **325** UDS `0x22` commands (**286** unique DIDs), **557** scaled signals + 2008–2015 test cases (`command_support.yaml`). | **+286 / 286 (100%) NEW** vs existing `opel`/`vauxhall`/`gm` in SQLite (**+271** new across all brands). Corsa was completely absent from `data/gm/obdb/`. | **P0 — Ingest via existing OBDb ingestor** (`brand="opel"`, alias `"vauxhall"`, `vehicle_verified=0`) |
| 2 | **Opel / Vauxhall Mokka** (B / Mokka-e) | **UDS `0x22` DIDs & Signals** (`OBDb v3`) | https://github.com/OBDb/VauxhallOpel-Mokka (`8a3ba48`, 2026-12-15) | `CC-BY-NC-SA` (OBDb `LICENSE`) | `data/gm/wp22_deep_hunt/OBDb-VauxhallOpel-Mokka/` (648 KB) | `signalsets/v3/default.json`: **325** UDS `0x22` commands (**286** unique DIDs), **557** distinct model-scoped signals + 2013–2023 test cases (`6A2.682.22D*`). | Replaces hollow `data/gm/obdb/Vauxhall-Mokka-e` (**0** cmds/signals) with **325** cmds / **557** signals (shares 325 command IDs with Corsa; union = **1,114** model-scoped signal IDs). | **P0 — Ingest via existing OBDb ingestor** (`brand="opel"`, alias `"vauxhall"`, `vehicle_verified=0`) |
| 3 | **Alfa Romeo Giulia (952) & Stelvio (949)** + **Fiat 500 / Abarth 595 / Tipo** | **Community PROXI Byte & Bit Map (`0..235`)** | `giuliatech.com` public Discourse JSON API (7 topics, 68 posts: `#21, #27, #80, #83, #93, #108, #147`) + `https://vk2.net/articles/Abarth-UConnect%205-to-7-Upgrade.html` | `public-forum-reference` / `public-blog-reference` | `data/stellantis/wp22_deep_hunt/proxi_community_map_wp22.json` + `giuliatech_proxi/` + `vk2_abarth_uconnect_proxi.html` (116 KB) | **22** structured PROXI byte/bit entries (`12` Alfa Romeo Giulia/Stelvio: Bytes `58, 63, 87, 88, 115, 126, 129, 149, 156, 157, 161, 163` covering DNA/Race Mode, Battery AGM/EFB curves, Brembo/QV brakes, EU paddle neutral, Windows comfort, After-wipe, SBL, AA/ACP; `10` Fiat 500/Abarth/Tipo: Bytes `30, 38, 67, 121, 123, 130, 148, 157, 160, 193`). | Fills **`alfaromeo` `proxi_coding` from `0` → `12`** verified community byte/bit maps (with exact bitmasks) + expands Fiat 500/Abarth/Tipo byte map (`30, 38, 67, 193` new vs `fiat_proxi_bytes_verified.json`). | **P0 — Ingest `proxi_community_map_wp22.json` into `proxi_coding`** (`vehicle_verified=0`, `confidence="community_forum_tested"`) |
| 4 | **Opel / Vauxhall / GM (Global-A / A17DTJ / Denso / GMW3110)** | **GMW3110 `0x1A` DID Catalog + Rust/Kotlin Diag Reference** | https://github.com/PabloSoage/opendash (`559db7d`, 2026-12-26) | `GPL-3.0` | `data/gm/wp22_deep_hunt/PabloSoage-opendash/` (4.5 MB) | `android/.../obd/Identifiers.kt`: **50** factory-captured GM/Opel Service `0x1A` local identifiers (`0x42..0xDE`) with `Shape` types (`TEXT`, `NUMBER`, `DATE`, `RAW`) and exact names. Plus `docs/protocol.md` (26 KB) & Rust `core/` ISO-TP/ELM327 bridge (`Catalogue.kt` / `FaultTexts.kt` / `EcuPack.kt` schemas for GDS2 TSVs). | Adds **50** GM/Opel `0x1A` DID definitions with wire data-types (`TEXT`/`NUMBER`/`DATE`/`RAW`), complementing WP19 `GM-ECU-Simulator` (`37` + `44` DIDs). | **P1 — Static regex ingest `Identifiers.kt` (`0x1A` DIDs)**; mark rest of repo as `reference` |
| 5 | **GM / Opel GMLAN (11-bit & 29-bit)** | **GMLAN Arbitration IDs & Header Reference** | https://github.com/mattatcha/gmlan (`c3eb32b`, 2013-04-08) | `unlicensed-public-github` | `data/gm/wp22_deep_hunt/mattatcha-gmlan/` (160 KB) | `GMLAN_11bit.h` (**62** `#define GMLAN_*` constants) + `GMLAN_29bit.h` (**162** `#define GMLAN_*` constants). Diff-verified distinct from WP19 `maxpfeif-GMLAN`. | Expands GMLAN 11-bit/29-bit arbitration ID reference for Opel/GM HS-CAN & SW-CAN decoding. | **P1 — Optional C header parser into `can_messages`** or mark `reference` |
| 6 | **Opel Astra H / OPC (HSCAN 500k + MSCAN)** | **CAN Gauge / Tech2 Live Data & DTC Reference** | https://github.com/sepp89117/Opel-Astra-H-opc-CAN-Gauge (`533ed78`, 2020-12-30) | `unlicensed-public-github` | `data/gm/wp22_deep_hunt/sepp89117-Opel-Astra-H-opc-CAN-Gauge/` (7.6 MB) | `opc3BC_Tech2/opc3BC_Tech2.ino` (1,418 lines): Opel HSCAN (500 kbps) KWP/GMLAN measuring block requests (`0x21`, `0x1A`, `0xA9` DTC read, `0x04`/`0x14` clear, `0x3E` keepalive) and boost/coolant/RPM decoding. | Reference protocol framing for Opel Tech2-style HSCAN live data & DTC read (`0xA9`). | **P2 — Mark `reference`** in `data_inventory.py` |
| 7 | **Opel Astra / Corsa / Zafira (MS-CAN / CID / GID)** | **ESP32 CAN Bus & Display Reference** | https://github.com/PNKP237/EHU32 (`9913783`, 2025-08-21) | `MIT` | `data/gm/wp22_deep_hunt/PNKP237-EHU32/` (1.1 MB) | `src/CAN.ino` (704 lines, **81** unique hex constants/IDs): MS-CAN (95.2 kbps) ISO-TP CID/GID text display, SWC buttons (`0x206`), coolant temp, and battery voltage frames. | Complements `data/gm/car-can-message-db` for Astra/Corsa/Zafira MS-CAN. | **P2 — Mark `reference`** in `data_inventory.py` |
| 8 | **Opel / Vauxhall Astra J** | **OBD Pinout & GMLAN 29-bit Decoder** | https://gitlab.com/C-X1/CAN_Hacking (`1ae2ad4`, 2017-09-07) | `GPL-2.0` | `data/gm/wp22_deep_hunt/C-X1-CAN_Hacking/` (180 KB) | `ASTRA_J_OBD.md` (Astra J OBD-II pinout: Pin 1 SW-CAN 33k, Pin 3 MS-CAN 125k, Pin 6/14 HS-CAN 500k) + `python_tools/gmlan.py` (29-bit GMLAN header bit-unpacker). | First dedicated **Astra J** pinout + GMLAN 29-bit header unpacker from GitLab. | **P2 — Mark `reference`** in `data_inventory.py` |
| 9 | **Opel / Vauxhall Corsa D** | **CAN Bus SWC Reference** | https://gitlab.com/ajwilson/corsa-d-swc (`e264102`, 2021-03-23) | `unlicensed-public-gitlab` | `data/gm/wp22_deep_hunt/ajwilson-corsa-d-swc/` (132 KB) | `corsa-d-swc.ino`: Corsa D MS-CAN (95 kbps) SWC CAN ID `0x206` press/release frame mapping. | First **Corsa D** CAN bus reference from GitLab. | **P2 — Mark `reference`** in `data_inventory.py` |
| 10 | **GM / Opel GMLAN** | **C# GMLAN Analyzer Reference** | https://gitlab.com/GhostTypes/GMLanDebug (`5f82c3e`, 2025-11-19) | `unlicensed-public-gitlab` | `data/gm/wp22_deep_hunt/GhostTypes-GMLanDebug/` (404 KB) | C# WinForms real-time GMLAN CAN analyzer & message decoder (`GMLanMessage.cs`, `GMLanMapping.cs`). | Tooling/protocol reference from GitLab. | **P2 — Mark `reference`** in `data_inventory.py` |
| 11 | **Alfa Romeo Giulia (952)** | **Italian CAN / MultiECUScan Bridge Docs** | https://github.com/ludem-ldm/ludem-alfa-can (`8e74207`, 2026-11-16) | Custom (`LICENSE.md`) | `data/stellantis/wp22_deep_hunt/ludem-alfa-can/` (4.6 MB) | 26 detailed Italian/English markdown guides (`docs/funzioni/multiecuscan.md`, `diagnosi.md`, `android-auto.md`, `salute.md`, `pedale-e-luci.md`) documenting Giulia CAN bus architecture, SGW, and MultiECUScan workflows. | Rich Italian Giulia CAN & MES reference documentation (0 raw byte tables). | **P2 — Mark `reference`** in `data_inventory.py` |

---

## 3. 5-Filter Evaluation Summary (Top Ingestion Candidates)

1. **Real data / working schema:** Verified byte-for-byte — `OBDb-VauxhallOpel-Corsa` (`325` cmds / `557` signals), `OBDb-VauxhallOpel-Mokka` (`325` cmds / `557` signals), `proxi_community_map_wp22.json` (`22` structured Alfa/Fiat PROXI byte/bit entries from public `giuliatech.com` + `vk2.net`), and `PabloSoage-opendash/Identifiers.kt` (`50` GM/Opel `0x1A` DIDs with types).
2. **License & provenance:** `CC-BY-NC-SA` (OBDb), `GPL-3.0` (`opendash`), `MIT` (`EHU32`), `GPL-2.0` (`C-X1/CAN_Hacking`), `public-forum-reference` (`giuliatech.com`, `vk2.net`). All acceptable for gitignored local runtime data under `AGENTS.md` §5; never commit upstream blobs to git.
3. **Deduplication / gap-fill value:**
   - **Opel / Vauxhall:** **+286 unique UDS `0x22` DIDs** (100% new vs existing `opel`/`vauxhall`/`gm` in SQLite; +271 new across all brands) + **50** typed `0x1A` DIDs.
   - **Alfa Romeo PROXI:** Fills `alfaromeo` `proxi_coding` from **0 → 12** bit-documented entries (Giulia 952 / Stelvio 949) + **10** Fiat 500/Abarth/Tipo entries (4 new byte indices `30, 38, 67, 193`).
4. **Read-only safety compatibility:** Pure UDS `0x22` / `0x1A` read-only DIDs and reference-only PROXI byte documentation (`vehicle_verified: false`). Zero relaxation of `--mode real` or MCP read-only locks.
5. **Integration cost:** Very low — `OBDb-VauxhallOpel-Corsa` & `Mokka` reuse the existing `OBDb v3` JSON ingestor directly; `proxi_community_map_wp22.json` is already normalized JSON; `Identifiers.kt` requires a 15-line regex parser.

---

## 4. Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source / Query | Channel | Status / Reason | Date |
|---|---|---|---|---|
| GiuliaTech PROXI `.docx` OneDrive attachments | `https://1drv.ms/w/c/b3d9db1b9f4e0b2c/IQCJi7lF13MSTKGhQlj14FfXAT0_DLIl8MY94dXbC8yrFeM` (linked in `giuliatech.com/t/80`) | OneDrive / Forum | **HTTP 401 Unauthorized** (login-gated; not bypassed per policy). Core byte maps from the same thread were extracted cleanly from public Discourse JSON posts instead. | 2026-12-26 |
| `OBDb/VauxhallOpel-Insignia` | `https://github.com/OBDb/VauxhallOpel-Insignia` | GitHub | **Hollow (`0` commands, `0` signals)** — contains only `command_support.yaml` stubs; cloned, verified empty, and removed. | 2026-12-26 |
| `OBDb/VauxhallOpel-Crossland` | `https://github.com/OBDb/VauxhallOpel-Crossland` | GitHub | **Hollow (`0` commands, `0` signals)** — cloned, verified empty, and removed. | 2026-12-26 |
| `OBDb` missing model probes (`VauxhallOpel-Zafira`, `VauxhallOpel-Grandland`, `VauxhallOpel-Combo`, `VauxhallOpel-Vivaro`, `VauxhallOpel-Adam`, `VauxhallOpel-Meriva`, `VauxhallOpel-Vectra`, `Fiat-Tipo`, `Fiat-Ducato`, `Fiat-500L`, `Lancia-Ypsilon`, `Lancia-Delta`) | `git ls-remote https://github.com/OBDb/<model>.git` | GitHub | **404 / Repository not found** (confirmed non-existent on 2026-12-26). Note: `VauxhallOpel-Corsa-e` and `Opel-Corsa` are aliases of `VauxhallOpel-Corsa` (identical HEAD `75a3a9b3`). | 2026-12-26 |
| `sepp89117/Opel_Astra_H_opc-CAN-GaugeV2` | `https://github.com/sepp89117/Opel_Astra_H_opc-CAN-GaugeV2` | GitHub | **404 / Repository not found** (only V1 `Opel-Astra-H-opc-CAN-Gauge` exists and was cloned). | 2026-12-26 |
| Complete open Fiat/Alfa/Jeep PROXI `0..235` full-matrix JSON/CSV (Tipo, Doblo, Ducato, Punto, Giulietta, Renegade) | Multi-language sweep (`IT`, `PL`, `RU`, `TR`, `EN`) across GitHub, GitLab, Gists, Archive.org, `clubtipo.eu`, `egeaclub.com`, `fiatklubpolska.pl`, `alfaowner.com`, `fiatforum.com`, `alfaholicy.org` | Multi-channel | **No single open 0..235 complete matrix exists publicly.** Full tables are proprietary to MultiECUScan, AlfaOBD, and `fcaproxitool.com`, or behind login-gated `mhhauto.com` threads (never bypassed). Public community knowledge exists piecemeal in forum threads (now consolidated across `fiat_tr/` + `wp22_deep_hunt/proxi_community_map_wp22.json`). | 2026-12-26 |
| `forum.multiecuscan.net` search | `site:forum.multiecuscan.net "proxi" byte "custom proxi"` | Web Search | Returned empty summary (`no summary returned from GenerateContent`); public byte findings cross-verified via `giuliatech.com`, `vk2.net`, `clubtipo.eu`, and `egeaclub.com`. | 2026-12-26 |
| Codeberg API (`opel`, `fiat`, `gmlan`) | `https://codeberg.org/api/v1/repos/search?q=...` | Codeberg API | **HTTP 429 Too Many Requests** rate-limited on anonymous API requests. | 2026-12-26 |
| GitHub Search API (unauthenticated) | `api.github.com/search/repositories` | GitHub REST API | **HTTP 403 rate limit exceeded** after initial batch; remaining repo verifications completed cleanly via `git ls-remote` + `git clone --depth 1` + `search_web`. | 2026-12-26 |
| Archive.org (`fiat proxi`, `opel dtc can`) | `archive.org/advancedsearch.php` | Archive.org API | `fiat proxi` = `0` hits; `opel dtc can` = `10` unrelated non-automotive items. | 2026-12-26 |
| `PabloSoage/opendash` GDS2 bulk TSVs (`21,382` Opel params / `faults.tsv.gz`) | `data/gm/wp22_deep_hunt/PabloSoage-opendash/` | GitHub | App ships **parser/schema code + 50 `0x1A` DIDs only**; the actual GDS2 `parameters.tsv` / `faults.tsv.gz` plugins are user-supplied from a local GDS2 installation and are **not** hosted in the repo. | 2026-12-26 |

---

## 5. Post-Import Verification Reminders (For WP22-B Coding Agent)

1. Keep all raw and derived datasets strictly under gitignored `data/gm/wp22_deep_hunt/` and `data/stellantis/wp22_deep_hunt/`.
2. Preserve `source`, `license`, `confidence`, and `vehicle_verified: false` on every ingested row.
3. Register all new directories in `tools/data_inventory.py` (`parsed` for `OBDb-VauxhallOpel-Corsa`, `OBDb-VauxhallOpel-Mokka`, `proxi_community_map_wp22.json`, and `PabloSoage-opendash/Identifiers.kt`; `reference` for the remaining 7 repos + raw forum HTML/JSON dumps) so `python3 -B tools/data_inventory.py --strict` reports `skipped=0, unaccounted=0`.
4. Rebuild and verify `data/openlaunch_unified.sqlite` via `tools/build_unified_sqlite.py` and `tools/test_unified_sqlite.py`.
5. **Honesty reminder:** Software ingestion proves schema/framing only (~95–99%). Every community PROXI byte and Opel/Vauxhall UDS `0x22` / `0x1A` DID remains `vehicle_verified: false` until verified on real bench/vehicle hardware.
