# WP22 Deep Hunt — Mercedes-Benz CBF / SMR-D / ODX / Chassis UDS & CAN Ecosystems

> **Date:** 2026-12-26  
> **Scope:** WP22 Hunter 1 (Personal, non-commercial research per `AGENTS.md` §5 and `.agents/skills/automotive-deep-hunt/SKILL.md`). All downloaded upstream datasets live strictly under gitignored `data/mercedes/wp22_deep_hunt/` (**3.0 MB total**, well under the 100 MB budget). All records keep `vehicle_verified: false` until verified on real hardware (`SafetyMode::RealReadOnly` / bench ECU). No paywalls, logins, Cloudflare/Akamai, DRM, or CAPTCHAs bypassed. `.rs`, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, and git state were **not** modified.

---

## 1. Phase 1 — Local Baseline & Deduplication Audit

### Current `data/openlaunch_unified.sqlite` Mercedes / Smart Counts (Read-Only)
| Table | Current Rows (`mercedes` / `smart`) | Primary Local Sources Already Present |
| --- | ---: | --- |
| `ecus` | **2,338** | 21 `.cbf` files (`data/mercedes/cbf_parsed/` from `Matrix-aas/mercedes-mcp`) + `UnlockECU/db.json` (2,237 distinct `EcuName`s) |
| `dtcs` | **8,497** | 21 `.cbf` files (`MED177`, `SIM271DE20`, `ABR2XT`, `ars310`, `SAMR_231`, `VGSNAG2`, `SAMF_172`, etc.) + `kierandrewett` |
| `dids_pids` | **34,587** | 21 `.cbf` files + `w246` + `mblink` + `sprinter` + `obdb` |
| `proxi_coding` | **23,833** | 21 `.cbf` files + `enrichment.json` (4,546 EN/DE/RU entries) + `mercedes-w212-coding` |
| `routines` | **25** | 21 `.cbf` files |
| `seedkey_refs` | **3,039** | `jglim/UnlockECU` (`MIT`, 42 providers, 17,420 aliases) |
| `can_messages` | **3,130** | `mbux-port` (W204/W203/W215), `w203-canbus` (W203/W209/W211/W219/W906), `vs30-dbc` (W907 CAN-B PSM), `opendbc` (`mercedes_benz_e350_2010.dbc`) |

### Already-Local Parsers & Ecosystem Tools (Not Re-Downloaded)
- `data/mercedes/open-vehicle-diag/` — Rust `CBFParser` + `SCHEMA.md` (OVD JSON v1.0).
- `data/mercedes/caesar-suite/` — C# `Caesar` CBF parser + `Trafo` (CBF→JSON) + `Diogenes`.
- `data/mercedes/wp18_deep_hunt/mercedes-mcp/packages/cbf-core/` — MIT TypeScript CBF binary parser + 21 `.cbf` files.
- `data/vag/wp22_deep_hunt/odxtools/` (`mercedes-benz/odxtools`, MIT), `data/vag/wp22_deep_hunt/odx-converter/` (`eclipse-opensovd/odx-converter`, Apache-2.0), and `data/vag/wp22_deep_hunt/autors-odx/` — already cloned locally in WP22 by sibling VAG hunter; directly reusable for user-supplied Mercedes ODX/PDX containers without duplicating disk space.

### Key Gaps Targeted in WP22
1. **Modern chassis UDS `0x22` DIDs & ECU address maps** for **W212 Diesel (OM651/CRD3/SCR/DPF)**, **Sprinter W906 (EU OM651/CRD3 + 18-ECU Xentry Quick-Test map)**, **Sprinter W907/VS30 (2024 OBD-II Powertrain CAN-C)**, **Vito / V-Class W447 (LIN/CAN)**, and **Smart #1 / Smart EQ**.
2. **Additional open `.cbf` / `.smr-d` / `.odx` / `.cff` parsers & `0x27` Seed-Key algorithm implementations** for user-supplied local Daimler containers.

---

## 2. Verified New Hits (Downloaded `<100 MB` & Cross-Referenced Tools)

### A. Downloaded into `data/mercedes/wp22_deep_hunt/` (**3.0 MB total**)

| OEM / Chassis | Data Type | Source URL & Commit | License | Verified Schema & Counts | Gap Filled | Local Path (gitignored) |
| --- | --- | --- | --- | --- | --- | --- |
| **Mercedes Sprinter W906 / OM651 (Delphi CRD3)** | UDS `0x22` DIDs + 18-ECU Address/Service Map + ISO-TP/UDS/KWP DTC Decoder | `https://github.com/WrenchTime/WiCAN_W906` (mirror of `mcgyver78/WiCAN_W906`) | `GPL-3.0` | `sprinter_w906_om651.json` (SHA-256 `4c95dd865c67c355`): **35 Xentry-regressed OM651/CRD3 UDS `0x22` DIDs** with exact formulas (RPM, Rail Pressure, Boost HP/LP, EGR, DPF Soot/Ash/Regen/Diff Pressure, 5 EGT sensors, Lambda) + **12 additional DIDs** in `W906.en.md` (`14e692f266310617`) = **47 OM651/CRD3 DIDs**; **18-ECU Xentry Quick-Test TX→RX table** (`N73 EZS 4E0→5FF`, `N3/28 CDID3 7E0→7E8`, `Y3/8n4 NAG2 7E1→7E9`, `N30/4 ESP 784→785`, `N10 SAM 662→4E2`, `N2/14 SRS 6BC→4FC`, etc., with UDS masks `2D`/`0C`/`0D` & KWP `10 92 → 18 02 FF 00`) + EZS wake-up (`7E0: 02 3E 00 55...`) + `dtc_decode.c/.h` (`76bd10f13846f458`). | Closes EU **OM651 / Delphi CRD3** live-data & 18-ECU Sprinter W906 addressing gap (also applies to W204/W212/W447 OM651). | `data/mercedes/wp22_deep_hunt/wican-w906/` |
| **Mercedes W212 Diesel (OM651/CRD3/SCR/DPF)** | Read-Only UDS `0x22` DIDs (`7E8` / `7EC`) | `https://github.com/edonjsh/w212-logger` (`a6efe10`) | `unlicensed-public-github` | `index.html` (16 KB): **365 unique W212 UDS `0x22` DIDs** (`2` FAST: `22609C` soot, `2261D8` DPF diff pressure; `14` SLOW DPF/SCR/AdBlue/km DIDs incl. `226014` AdBlue kg on `7EC`, `226059` regen; **`349` LIVE hardware-scanned changing DIDs** across `0x2000`–`0xF80B`), strictly read-only (`01`/`03`/`07`/`22`). | Huge **W212 Diesel DPF/SCR/AdBlue UDS `0x22` DID** expansion (none of the 21 local `.cbf` files cover `CRD3`/`OM651`). | `data/mercedes/wp22_deep_hunt/w212-logger/` |
| **Mercedes Sprinter W907 / VS30 (MY2024)** | CAN-C Powertrain DBC + Byte-Level Docs | `https://github.com/MatsSaelens/Mercedes-Sprinter-2024-CAN-Bus-Codes` (`71a8149`) | `CC0-1.0` (Public Domain) | `sprinter_w907_2024.dbc` (SHA-256 `aeb281f93f676f23`): **6 `BO_` CAN messages, 12 `SG_` signals** (`ACCELERATOR_PEDAL 0x03D`, `ENGINE_ACTIVITY 0x077`, `LOCK_STATUS 0x307`, `LIGHTS 0x33D`, `FUEL_LEVEL 0x3C0`, `DOOR_EVENT 0x15A`) + `CAN_SIGNALS.md` (listen-only OBD-II 500 kbps). | Complements existing `vs30-dbc` (which is CAN-B PSM bus) with **OBD-II Powertrain CAN-C** for 2024 W907/VS30. | `data/mercedes/wp22_deep_hunt/sprinter-w907-2024/` |
| **Mercedes V-Class / Vito W447** | LIN-BUS HVAC/Battery PIDs + PSM ABH-CAN Docs | `https://github.com/oh2ftu/Mercedes-W447` (`085887b`) | `GPL-3.0` | **8 documented LIN-BUS PIDs** (`PIDs/0x0D.md`, `0x49`, `0x4C`, `0x5E`, `0x78`, `0x8B`, `0xCF`, `0xDD`) + `LIN-BUS, HVAC`, `LIN-BUS, battery sensor`, `PSM, ABH-CAN`. | Closes **0 → 8** W447 V-Class/Vito bus/PID coverage gap. | `data/mercedes/wp22_deep_hunt/w447-can-lin/` |
| **Mercedes Sprinter W906 (2015 NCV3 906.633)** | OBD/UDS/KWP ECU Map + 7G-Tronic Fluid Temp PID | `https://github.com/Fosinator/nomad-dash` (`baff971`) | `Apache-2.0` | `docs/sprinter-w906.md` + `ObdService.kt` (24 KB) + `VanScan.kt`: documents `7E0/7E8` (`22F190`/`22F18C`/`220101`), `7E1/7E9` 7G-Tronic KWP `2130` (`byte 12 - 50 = °C`), `784/785` (`222001`), `788/789`, `792/793`, `796/797` (`214A`), fuel sender 75% quirk & `ATSP6` flow-control notes. | Cross-checks Sprinter W906 7G-Tronic KWP `2130` fluid temp & `ATSP6` quirks. | `data/mercedes/wp22_deep_hunt/nomad-dash-w906/` |
| **Smart `#1` & Smart `EQ`** | AutoPID UDS/OBD JSON Profiles | `https://github.com/meatpiHQ/wican-fw` (`vehicle_profiles/smart/`) | `GPL-3.0` | `smart_1.json` (`a737394d7f69dbaf`, 1 PID) + `smart_eq.json` (`cfde2abb46b653a5`, **4 UDS BMS PIDs** on `79B` with flow control `ATFCSH79B;ATFCSD300000;ATFCSM1`). | Adds Smart EQ BMS UDS polling parameters. | `data/mercedes/wp22_deep_hunt/wican-smart-profiles/` |
| **Mercedes-Benz (All `.cff` ECUs)** | C++ `.cff` Flash Container Parser | `https://github.com/Xplatforms/CFFFlashFileTools` (`dd3cf08`, ★41) | `GPL-3.0` | C++ parser & extractor for Daimler `.cff` (Container Flash File) binary headers/segments (reference-only; never flash in `--mode real`). | Adds open-source `.cff` container inspection capability alongside existing `.cbf` parsers. | `data/mercedes/wp22_deep_hunt/cff-flash-file-tools/` |
| **Mercedes-Benz (`CR61`, `MED40`, Powertrain)** | `0x27` Seed-Key Reference Algorithms (C++) | `https://github.com/Xplatforms/SeedKeyAlgosSandbox` (`1f4af91`, ★22) | `GPL-3.0` | `DaimlerStandardSecurityAlgo.cpp/.h`, `PowertrainSecurityAlgo.cpp/.h`, `CR61_12_33_00`, `CR61_sec_18_25_01`, `MED40.h`, `NegativeResponseCode.h`, `UdsDiagServices.h`. | Complements `UnlockECU/db.json` metadata with readable C++ reference implementations for `CR61`/`MED40` (reference only; never auto-fallback in `--mode real`). | `data/mercedes/wp22_deep_hunt/seedkey-algos-sandbox/` |

### B. Verified Open-Source `.smr-d` / `.cbf` / ASAM ODX Parsers (Ecosystem Audit — Not Duplicated)

| Tool / Repo | License | Language | Formats Handled | Local Status / Notes |
| --- | --- | --- | --- | --- |
| `mercedes-benz/odxtools` (★345) | `MIT` | Python | ASAM ODX / PDX (ISO 22901) | Already local at `data/vag/wp22_deep_hunt/odxtools/`. Official Mercedes-Benz ODX parser/decoder for user-supplied ODX/PDX containers. |
| `mercedes-benz/odex.viewer` (★11) | `AGPL-3.0` | Web / API | ASAM ODX / PDX | Metadata logged (`pushed=2026-12-24`, 1.8 MB). Official Mercedes-Benz web viewer & REST API for ODX files. |
| `eclipse-opensovd/odx-converter` (★13) | `Apache-2.0` | Rust / CLI | ODX / PDX → MDD | Already local at `data/vag/wp22_deep_hunt/odx-converter/`. Converts ODX/PDX into streamlined MDD diagnostic descriptions. |
| `rnd-ash/OpenVehicleDiag` (`CBFParser`) | `GPL-3.0` | Rust | Daimler `.cbf` → OVD JSON | Already local at `data/mercedes/open-vehicle-diag/`. (Note: `SMRParser` was DMCA-removed upstream.) |
| `jglim/CaesarSuite` (`Caesar`, `Trafo`, `Diogenes`) | `MIT` | C# | Daimler `.cbf` → JSON | Already local at `data/mercedes/caesar-suite/`. |
| `Matrix-aas/mercedes-mcp` (`packages/cbf-core`) | `MIT` | TypeScript | Daimler `.cbf` + CTF strings + VC domains | Already local at `data/mercedes/wp18_deep_hunt/mercedes-mcp/`. |
| `lukas0711/DTS-diagnostic-tool-set-parser` | `MIT` | Python | Softing DTS Monaco `.vrx` XML | Metadata logged (2 KB). Tiny parser for user-supplied `.vrx` workspaces. |
| `ufnalski/lin_bus_mercedes_w213_coolant_pump_h533re` / `mercedes_w177_touchpad_g431kb` / `lin_bus_mercedes_w204_window_panel_g431kb` | `MIT` | C (STM32) | W213 / W177 / W204 LIN bus frames | Metadata logged (component-level LIN demos; low priority vs. CAN/UDS). |

---

## 3. Multi-Language & Multi-Channel Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source / Query | Channel | Status / Reason | Date |
| --- | --- | --- | --- | --- |
| **Fake/Hallucinated SMR-D/CBF parser** | `https://github.com/xoomfarr1/dtm` (`src/dts_monaco/data/smr_d.py`) | GitHub | **REJECTED (Phase 4 byte-check):** Fabricates nonexistent `CBFF` 20-byte container magic & `<ecuid>` XML; does **not** match real Daimler `.cbf` (`CBF-TRANSLATOR-VERSION`) or Softing `.smr-d` binary containers. | 2026-12-26 |
| **AI-generated synthetic W222 scanner** | `https://github.com/Kzekih/mercedes-w222-obd-scanner` (2.5 MB) | GitHub | **REJECTED (Phase 4 inspection):** Self-described *"Developed by Manus AI & Claude AI — 10/10 Production Ready"* demo app; no verified hardware W222 ECU/DTC/DID tables. | 2026-12-26 |
| **Duplicate W212 E350 DBC** | `https://github.com/MBS212/Drivers-Pico` (`Resources/mercedes_benz_e350_2010.dbc`, 5,972 B) | GitHub | **DEDUPLICATED:** Byte-identical (16 `BO_`, 97 `SG_`) to already-local `data/mercedes/opendbc/mercedes_benz_e350_2010.dbc`. Pruned from `wp22_deep_hunt/`. | 2026-12-26 |
| **Hollow W211 CAN research repo** | `https://github.com/xpiDiamond/w211-s211-can-research` | GitHub | **REJECTED (empty payload):** Contains only a multilingual project charter `README.md` (123 lines, **0 CAN IDs**). Pruned from `wp22_deep_hunt/`. | 2026-12-26 |
| **Generic OBD-II W204 logger** | `https://github.com/lepotane/T-CAN485-CANLogger` | GitHub | **REJECTED (generic only):** `src/obd2.cpp` polls only standard SAE Mode `0x01` PIDs; no SIM271KE UDS `0x22` DIDs or decoded W204 CAN frames. Pruned from `wp22_deep_hunt/`. | 2026-12-26 |
| **Public `.smr-d` binary parsers (`open-smr-d`, `jglim/ODB`)** | GitHub / GitLab / Codeberg / Gitee (`"smr-d"`, `"smrd"`, `"open-smr-d"`) | Multi-Forge | **0 working open-source `.smr-d` binary unpackers exist publicly.** `jglim/ODB` remains HTTP 404 (DMCA); `OpenVehicleDiag`'s `SMRParser` was DMCA-removed; Softing `.smr-d` containers are proprietary/encrypted. Open parsing requires user-supplied unencrypted ODX/PDX (`odxtools`, `odex.viewer`, `odx-converter`). | 2026-12-26 |
| **Additional public `.cbf` / `.smr-d` ECU packs (W205/W213/W222/W176/W177/W447)** | GitHub (`vediamo`, `"dts monaco"`, `daimler cbf`, `caesar cbf`, `mercedes w205/w213/w222/w176/w177/w447`), GitLab API (0 hits across 6 queries), Gitee (`奔驰` + `CAN/DBC/UDS/ODX/CBF/DTC/设码/刷隐藏`), Archive.org API (`numFound=0` for `"dts monaco"` and `"variant coding"`). | Multi-Language (`EN`/`DE`/`RU`/`ZH`/`PL`) & Multi-Channel | **0 additional public `.cbf` or `.smr-d` binary dumps** beyond the 21 `.cbf` files already local in `data/mercedes/wp18_deep_hunt/mercedes-mcp/cbf/`. Proprietary Daimler files are shared only behind login-gated forums (MHHAuto, CarTechnology) or paid Xentry/DTS Monaco installs — never bypassed. | 2026-12-26 |
| **Codeberg API** | `https://codeberg.org/api/v1/repos/search` | Codeberg | **HTTP 429 Too Many Requests** on unauthenticated search endpoint. | 2026-12-26 |
| **Public Forums (MBWorld, Drive2.ru, Motor-Talk.de, Polish boards)** | `site:mbworld.org`, `site:drive2.ru`, DE/RU/PL coding queries | Forums | Contain narrative single-feature DIY threads (ECO start/stop, AMG menu, Vmax, ambient light) without downloadable unified JSON/CSV/DBC coding or DTC databases; `drive2.ru` engineering threads are sparsely indexed. | 2026-12-26 |

---

## 4. Recommended WP22-B Ingestor Actions

1. **P0 — Ingest `wican-w906/sprinter_w906_om651.json` + `W906.en.md` (OM651/CRD3 + 18-ECU Map):**
   - Import the **35 JSON UDS `0x22` DIDs** (plus 12 documented DIDs) into `dids_pids` (`brand='mercedes'`, `ecu='CRD3_OM651'`, `license='GPL-3.0'`, `confidence='community_xentry_regressed'`, `vehicle_verified=0`).
   - Import the **18 Sprinter W906 ECUs** (with exact `tx_id`, `rx_id`, `protocol` UDS/KWP, DTC mask, and EZS wake-up note) into `ecus`.
2. **P0 — Ingest `w212-logger/index.html` (365 W212 Diesel UDS `0x22` DIDs):**
   - Extract the `FAST` (2), `SLOW` (14), and `LIVE` (349) UDS `0x22` DIDs + decoded scaling formulas (`609C` soot, `61D8` DPF diff pressure, `6059` regen, `6014` AdBlue kg on `7EC`) into `dids_pids` (`brand='mercedes'`, `ecu='W212_DIESEL'`, `license='unlicensed-public-github'`, `vehicle_verified=0`).
3. **P1 — Ingest `sprinter-w907-2024/sprinter_w907_2024.dbc` & `wican-smart-profiles/*.json`:**
   - Parse `sprinter_w907_2024.dbc` (**6 `BO_` messages, 12 `SG_` signals**, `CC0-1.0`) into `can_messages` (`brand='mercedes'`, `chassis='W907'`).
   - Parse `smart_eq.json` (4 BMS UDS PIDs on `79B`) & `smart_1.json` (1 PID) into `dids_pids` (`brand='smart'`, `license='GPL-3.0'`).
4. **P2 — Register Reference Assets (`w447-can-lin`, `nomad-dash-w906`, `cff-flash-file-tools`, `seedkey-algos-sandbox`):**
   - Register all `data/mercedes/wp22_deep_hunt/*` paths in `tools/data_inventory.py` and verify `python3 tools/data_inventory.py --strict` reports `skipped=0, unaccounted=0`.
   - Rebuild/test `openlaunch_unified.sqlite` via `tools/build_unified_sqlite.py` and `tools/test_unified_sqlite.py`.
   - Keep `seedkey-algos-sandbox` and `cff-flash-file-tools` strictly as **reference-only** — never relax `--mode real` or MCP read-only vehicle safety gates.
