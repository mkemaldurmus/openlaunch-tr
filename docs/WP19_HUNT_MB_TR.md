# WP19 Deep Hunt — Mercedes CBF/SMR-D/Seed-Key, Turkish (`tr`) DTC Coverage & BMW FDL/CAFD

> **Date:** 2026-12-26  
> **Scope:** WP19 Hunter 4 (Personal, non-commercial research per `AGENTS.md` §5). All downloaded datasets live strictly under gitignored `data/`. All records keep `vehicle_verified: false` until verified on real hardware (`SafetyMode::RealReadOnly` / bench ECU). No paywalls, logins, Cloudflare/Akamai, or CAPTCHAs bypassed. `openlaunch_unified.sqlite`, `.rs`, `PLAN.md`, `AGENTS.md`, `tools/`, and sibling `docs/WP19_HUNT_*.md` were **not** modified.

---

## 1. Local `data/` & SQLite Baseline Audit (Phase 1)

Read-only queries against `data/openlaunch_unified.sqlite`:

| Metric | Current Count | Key Gap / Observation |
| --- | ---: | --- |
| `dtcs` total | **283,746** | |
| `dtcs` with `description_tr` | **17,756 (6.26%)** | **ONLY** `suzuki` (8,220 from `suzuki_dtc.generated.h`) and `generic` (9,533 from `data/obdex/*_enriched.yaml` + 3 in `dtc.rs`). **0 TR rows** on BMW, Honda, VW, Stellantis, Hyundai, Renault, Mercedes, GM, Mazda, Chevrolet, Chrysler, Mitsubishi, Nissan, Ford, PSA, Toyota, Dacia, Jaguar! |
| `translations` table (`locale='tr'`) | **18,329** | `PyPSADiag_translated_tr.qt.ts` (9,888), `suzuki_dtc.generated.h` (8,220), `erdesigns-delphi-obd/languages/tr.json` (221). |
| `ecus` (`brand='mercedes'`) | **55** | 21 `.cbf` files already decoded under `data/mercedes/cbf_parsed/` (W204/W212/W172/W166/R231). |
| `dtcs` (`brand='mercedes'`) | **8,006** | `MED177` (1,964), `SIM271DE20` (972), `ABR2XT` (952), `ars310` (509), `SAMR_231` (466), `VGSNAG2` (356), `SAMF_172` (337), `kierandrewett` (325), etc. |
| `dids_pids` (`brand='mercedes'`) | **33,351** | Heavily populated from the 21 `.cbf` files. |
| `proxi_coding` (`brand='mercedes'`) | **23,832** | Heavily populated from the 21 `.cbf` files. |
| `routines` (`brand='mercedes'`) | **2** | Gap (reference only). |
| `seedkey_refs` (`brand='mercedes'`) | **0** | **Total gap!** Directly closed by `jglim/UnlockECU` below. |
| `can_messages` (`brand='mercedes'`) | **3,121** | From `mbux-port`, `w203-canbus`, `vs30-dbc`. |

### Major Zero-Download Discovery: Safe SAE Generic Turkish Backfill
Because OEM-specific rows in `dtcs` do **not** inherit `description_tr` from `brand='generic'` (`data/obdex/*_enriched.yaml`, **9,536** distinct SAE codes):
- **44,648 existing rows** missing `description_tr` **already match** a `brand='generic'` code with a verified `description_tr`!
- Backfilling **strictly from `brand='generic'`** (do **NOT** blindly copy `suzuki` `P1xxx` manufacturer-specific codes onto other OEMs!) jumps Turkish coverage immediately from **17,756 (6.26%) -> 62,404 (21.99%)**:
  - `bmw`: **+18,516**
  - `honda`: **+5,218**
  - `mazda`: **+4,084**
  - `stellantis`: **+3,720**
  - `generic`: **+3,105**
  - `hyundai`: **+2,486**
  - `volkswagen`: **+1,509**
  - `chevrolet`: **+979**
  - `mitsubishi`: **+847**
  - `nissan`: **+781**
  - `gm`: **+615**
  - `ford`: **+563**
  - `toyota`: **+480**
  - `subaru`: **+427**
  - `fiat`: **+236**

*(Total cross-brand raw match including `suzuki` P1xxx was 73,066, but 28,418 of those are manufacturer-specific collisions that MUST NOT be copied across brands.)*

### Already-Local Assets Confirmed
- `data/mercedes/wp18_deep_hunt/mercedes-mcp/cbf/` — 21 `.cbf` files (already decoded to `data/mercedes/cbf_parsed/*.json`, 62 MB total).
- `data/mercedes/open-vehicle-diag/` — Rust `CBFParser` + `SCHEMA.md`.
- `data/mercedes/caesar-suite/` — C# `Caesar` + `Trafo` (CBF→JSON).
- `data/mercedes/mbseedkey/` — Seed-Key DLL runner (no `db.json` algorithms inside; complemented by `UnlockECU` below).
- `data/bmw/bmw-f/` — `packetpilot/bmw-f` (96 CAFD IDs, 2,840 raw `<code>` entries, already in `bmw.sqlite`).

---

## 2. Verified New Hits (Downloaded `<100 MB` & Metadata Candidates)

| OEM / Target | Data Type | Source URL | License | Verified Schema & Counts | Gap Filled | Local Path (gitignored) |
| --- | --- | --- | --- | --- | --- | --- |
| **Mercedes-Benz** | Seed-Key / ECU Reference DB (`0x27` metadata) | `https://github.com/jglim/UnlockECU` (★470, updated 2026-12-14) | `MIT` | `UnlockECU/db.json` (**1.5 MB**): **3,039 records**, **2,237 distinct `EcuName`**, **17,420 aliases**, **42 `Provider` algos**. Chassis hits in `EcuName`: `204` (92), `213` (33), `212` (32), `222` (32), `177` (31), `205` (21), `167` (21), `223` (19), `906` (9), `447` (7), `206` (6), `166` (6), `907` (4). `Origin` carries exact SMR-D/CFF version strings. | Closes `seedkey_refs: mercedes=0` (**0 -> 3,039** reference rows + ECU catalog expansion). | `data/mercedes/wp19_deep_hunt/unlockecu/` (**cloned**) |
| **BMW / MINI** | FDL / CAFD Coding Cheat Sheets (CSV + XML) | `https://github.com/kdrcoding/bmw-esys-cheat-sheet` (★17, updated 2026-12-23) | `GPL-3.0` (aggregates CC BY-SA 4.0 + unlicensed community sheets; see `SOURCES.txt`) | `BMW coding list.csv` (**417 KB**): **2,372 deduplicated rows across 156 ECUs** (`ECU,function,value,description,series,source`). `Kadir Ravshanov BMW cheat sheet.xml` (**689 KB**): **91 `<cafd>` blocks, 1,967 deduplicated `<code>` entries**. Merges `SaxMachine/fdl-scout` (542), `bmwesys-coding-parameters` (467), `Dauxdu/bmw-coding` (294), `batticode-f10-frm` (265), `drive-g05-esys-cheat-v2` (101), `bmw-syndikat-codierdb` (94), `sangriaonur/BMW` (423), `TMD29/BMW-Cheat-Codes_F3X` (231), G/F/E/I/MINI F60 sheets. | **+1,314 net-new distinct FDL `function` labels** not in `bmw.sqlite`'s `fdl_code` (which has 870 distinct `fsw_label`s). | `data/bmw/wp19_bmw_esys_cheat_sheet/` (**cloned**) |
| **Generic OBD-II (`tr`)** | Turkish DTC Glossary (`TSV`) | `https://github.com/nebigoktug/obd-dashboard` (`app/src/main/assets/dtc_tr.tsv` + `dtc_en.tsv`, updated 2026-11-28) | `GPL-3.0` | **269 `CODE\tDESC` pairs** (`dtc_tr.tsv` SHA-256: `e81cbe35d62395edaa539b73bd31347bf69c70893c0c68bd785748699af44bb0`; `dtc_en.tsv` SHA-256: `8ee027341b972bf9a89bcafd79cb24c024c7b670a326d0a9f01e4a1a36507298`). | 0 net-new codes (all 269 already in `obdex`), **high quality natural Turkish workshop phrasing** for cross-checking/upgrading generic `description_tr`. | `data/global/wp19_deep_hunt_tr/nebigoktug/` (**downloaded, 28 KB**) |
| **Mercedes-Benz** | DTS Monaco `.vrx` XML parser | `https://github.com/lukas0711/DTS-diagnostic-tool-set-parser` (2 KB, updated 2021-07-19) | `MIT` | Tiny Python parser script for Softing DTS Monaco `.vrx` (XML) workspace files (no bundled DB). | Reference parser only for user-supplied `.vrx` files. | Not cloned (metadata logged) |
| **Mercedes-Benz** | Official ODX parser | `https://github.com/mercedes-benz/odxtools` (★345, 4.7 MB, updated 2026-12-22) | `MIT` | Active official Mercedes-Benz `odxtools` fork for parsing ASAM ODX/PDX diagnostic descriptions. | Reference tool for user-supplied ODX/SMR-D-extracted containers. | Not cloned (metadata logged) |
| **BMW / MINI** | FDL Coding Companion / Aggregators | `https://github.com/SaxMachine/fdl-scout` (★7, 828 KB, `GPL-3.0`), `https://github.com/shamair28/OpenCAFDMap` (★146, 55 MB, `MIT`), `https://github.com/sangriaonur/BMW` (50 KB, unlicensed), `https://github.com/TMD29/BMW-Cheat-Codes_F3X` (10 KB, unlicensed) | Mixed | `kdrcoding/bmw-esys-cheat-sheet` already merges the coding entries from `fdl-scout`, `sangriaonur/BMW`, and `TMD29`. `OpenCAFDMap` (OpenLauncher) is an E-Sys launcher tool with user-supplied `psdzdata` support. | Already covered via `kdrcoding` CSV/XML; `OpenCAFDMap` noted as reference tool. | Not cloned (avoid duplication) |

> **Downloaded total in WP19 Hunter 4:** **~2.7 MB** (`unlockecu` 1.5 MB `db.json` + ~0.5 MB git/code, `wp19_bmw_esys_cheat_sheet` 1.2 MB, `nebigoktug` 28 KB) — well under the 100 MB budget.

---

## 3. Multi-Language / Multi-Channel Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source / Query | Channel | Status / Reason | Date |
| --- | --- | --- | --- | --- |
| Mercedes `.cbf` (additional beyond 21) | GitHub API `"mercedes cbf"` & `"vediamo cbf"` | GitHub API | `total_count=1` — **only** `Matrix-aas/mercedes-mcp` (already local under `data/mercedes/wp18_deep_hunt/mercedes-mcp/`!). | 2026-12-26 |
| Mercedes `.smr-d` dumps | GitHub API `"smr-d mercedes"` | GitHub API | `total_count=0`. | 2026-12-26 |
| Mercedes `.cbf` / `.smr-d` / `.cff` | `site:gitee.com OR site:gitlab.com OR site:codeberg.org OR site:archive.org` | Code Forges / Archive.org | **0 real dumps**. GitLab/Gitee hits are only wordlist strings; Archive.org `mercedes smr-d` -> `numFound=0`, `mercedes cbf` -> 14 unrelated books/videos (`bwb_P8-CBF-618`, etc.), `vediamo` -> 342 unrelated Italian videos/books. | 2026-12-26 |
| Mercedes `.cbf` / `.smr-d` (DE/RU/ZH) | `"Variantencodierung"`, `"ведиамо"`, `"奔驰 cbf/smr-d/设码"` on GitHub/Gitee | Multi-language search | Only open-source parsers (`jglim/CaesarSuite`, `rnd-ash/openStar`, `mercedes-benz/odxtools`) — no additional raw proprietary `.cbf`/`.smr-d`/`.cff` databases. | 2026-12-26 |
| Mercedes specific ECU filenames | `"CPC_NG.smr-d"`, `"IC213.smr-d"`, `"MED177.cbf"`, `"SAMF_204.cbf"`, `"CRD3.cbf"`, `"MRD1.smr-d"` on GitHub | GitHub / Web | Proprietary Daimler files — not hosted publicly on GitHub; only discussed on login-gated forums (MHHAuto, AutoGMT, Cartechnology) or paid packs (DiagVault). Not bypassed. | 2026-12-26 |
| Mercedes `jglim/ODB` | `https://api.github.com/repos/jglim/ODB` | GitHub API | **HTTP 404** (DMCA/removed, confirmed again). | 2026-12-26 |
| Turkish OEM DTC JSON/CSV/SQL | `"dtc_tr"`, `"obd_tr"`, `"hata_kodlari"`, `"ariza_kodlari"`, `"P0001" "P0002" türkçe` on GitHub/Gist | GitHub / Gist / Web | **0 public large OEM Turkish DTC datasets** (VAG/Fiat/Renault/Ford/Opel/Toyota/Hyundai). Public Turkish sites (`turcandizel.com`, `konseyozelservis.com`, `arizakodu.org`, `teknolojigundemi.tr`, `tozlubagaj.com.tr`) only publish scattered HTML blog articles of 5–20 common codes each; Scribd PDFs are login/paywall-gated (not bypassed). | 2026-12-26 |
| `erdemerciyas/ESP32-S3-OBD2` & `K-line-Ecu` | `main/obd/obd_dtc.c` (841 lines), `main/ui_dtc.c` (343 lines) | GitHub Raw | Inspected raw bytes: `obd_dtc.c` is an ELM327 state machine (no DTC table). `ui_dtc.c` only comments referencing a 2005 Chevrolet Kalos table, no parseable `"Pxxxx","desc"` array. Removed from `data/global/wp19_deep_hunt_tr/`. | 2026-12-26 |
| `archive.org` Turkish DTC | `obd dtc turkce` | Archive.org API | `numFound=0`. | 2026-12-26 |
| GitHub unauthenticated Search API | Rate limit hit after 3 search queries | GitHub API | **HTTP 403** (expected unauth limit; switched to repo/tree API + `search_web`). | 2026-12-26 |
| `SenseiIssei/Caruspex` local Turkish DTCs | `data/global/sensei-caruspex/data/dtc/` | Local Audit | Contains only `uncertain.md` (6 KB). No Turkish DTC dictionary file (`README.tr.md` and `docs/site/content/tr` are UI/docs localization only). | 2026-12-26 |

---

## 4. Concrete WP19-B Ingestor Instructions

All tasks below respect `AGENTS.md` (keep `data/` gitignored, `vehicle_verified: false`, preserve `source`/`license`/`confidence`, never relax `--mode real` or `0x27` safety gates):

### Task 1 — P0: Safe Generic Turkish DTC Backfill (**+44,648 rows in 1 SQL pass!**)
In `tools/build_unified_sqlite.py` (post-ingest pass on `dtcs`):
1. Build a lookup dict strictly from rows where `brand = 'generic'` AND `description_tr IS NOT NULL AND TRIM(description_tr) != ''` (9,536 SAE J2012 codes from `data/obdex/*_enriched.yaml`).
2. **Do NOT include `brand = 'suzuki'`** in this generic fallback dict (prevents leaking Suzuki `P1xxx` manufacturer-specific definitions onto Ford/VW/BMW/Mercedes!).
3. For every row where `description_tr IS NULL OR TRIM(description_tr) = ''` and `UPPER(TRIM(code))` is in the generic dict:
   - Set `description_tr = generic_dict[code_upper]`
   - Preserve original `source`, `brand`, `confidence`, and `vehicle_verified = 0` (optionally note `"tr_fallback:obdex"` in `extra`/metadata if schema allows).
4. **Expected impact:** Turkish `description_tr` coverage jumps from **17,756 (6.26%) -> 62,404 (21.99%)** across 15+ brands!

### Task 2 — P1: Ingest `nebigoktug/dtc_tr.tsv` (Optional Natural-TR Glossary)
- Input: `data/global/wp19_deep_hunt_tr/nebigoktug/dtc_tr.tsv` (`GPL-3.0`, 269 rows, tab-separated `CODE\tDESC`).
- Use it either to:
  - Fill any missing generic code if absent, OR
  - Insert into `translations` table with `locale='tr'`, `context='dtc_glossary_nebigoktug'`, `license='GPL-3.0'`, `vehicle_verified=0`.

### Task 3 — P0: Ingest Mercedes `UnlockECU/db.json` into `seedkey_refs` & `ecus`
- Input: `data/mercedes/wp19_deep_hunt/unlockecu/UnlockECU/db.json` (`MIT`, 3,039 records, 2,237 distinct `EcuName`s, 17,420 aliases, 42 providers).
- Map each entry into `seedkey_refs`:
  - `brand`: `"mercedes"`
  - `ecu`: `entry["EcuName"]`
  - `access_level`: `entry["AccessLevel"]`
  - `seed_len` / `key_len`: `entry["SeedLength"]` / `entry["KeyLength"]`
  - `algo` / `provider`: `entry["Provider"]`
  - `origin` / `notes`: `entry["Origin"]` + `Aliases` count (do **not** auto-execute keys in `--mode real`; reference metadata only!)
  - `source`: `"data/mercedes/wp19_deep_hunt/unlockecu/UnlockECU/db.json"`
  - `license`: `"MIT"`
  - `confidence`: `"community_re"`
  - `vehicle_verified`: `0`
- **Expected impact:** `seedkey_refs` for `mercedes` jumps from **0 -> 3,039**, and gives OpenLaunch TR an authoritative map of **2,237 real Mercedes ECU variant names** spanning W204–W223 / W906 / W907 / W447!

### Task 4 — P1: Ingest `kdrcoding/bmw-esys-cheat-sheet` into `proxi_coding`
- Input: `data/bmw/wp19_bmw_esys_cheat_sheet/BMW coding list.csv` (`GPL-3.0`, 2,372 rows, columns `ECU,function,value,description,series,source`).
- Deduplicate against existing `bmw.sqlite` `fdl_code` by `(UPPER(ecu), UPPER(function))`.
- Insert the **~1,314 net-new distinct FDL coding functions** into `proxi_coding` with `brand='bmw'`, `source='data/bmw/wp19_bmw_esys_cheat_sheet/BMW coding list.csv'`, `license='GPL-3.0'`, `confidence='community_unverified'`, `vehicle_verified=0`.
- *(Note: `Kadir Ravshanov BMW cheat sheet.xml` has 0 new CAFD IDs vs `data/bmw/bmw-f`, so only `BMW coding list.csv` is needed for net-new coverage.)*

### Task 5 — Post-Import Verification (WP17/WP18 Guardrails)
1. Register new directories under `tools/data_inventory.py` and run:
   ```bash
   python3 tools/data_inventory.py --strict
   ```
   Verify `skipped=0`, `unaccounted=0`.
2. Rebuild and verify `openlaunch_unified.sqlite`:
   ```bash
   python3 tools/build_unified_sqlite.py && python3 tools/test_unified_sqlite.py
   ```
3. Confirm `--mode real` and MCP read-only safety gates remain untouched (`UnlockECU` is strictly reference metadata, never auto-fallback for `0x27`).

### Remaining Structural Gaps (Honest Assessment)
- **Additional Mercedes `.cbf` / `.smr-d` binary databases (beyond the 21 already decoded):** Do **not** exist as open/public dumps on GitHub, GitLab, Codeberg, Gitee, or Archive.org. Expanding past 21 ECUs requires user-supplied local `.cbf`/`.smr-d` files parsed via our existing local `open-vehicle-diag/CBFParser` or `caesar-suite/Trafo` (or `mercedes-benz/odxtools` for ODX).
- **OEM-specific Turkish (`tr`) DTCs (`P1xxx`, `C1xxx`, `B1xxx`, `U1xxx`, BMW 6-hex, Renault, PSA, VAG 5-digit):** No public Turkish JSON/CSV/SQL database exists on the open web. After the safe generic backfill lifts TR coverage from **6.26% -> 21.99%**, closing the remaining **~78% OEM-specific DTC gap** requires an explicit offline/local translation pipeline (preserving `tr_source="mt_offline"` and `vehicle_verified=false`).
