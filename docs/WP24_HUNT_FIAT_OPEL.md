# WP24 Hunter 2 — Fiat MultiJet / PROXI & Opel / Vauxhall / GM Deep Hunt

> **Date:** 2026-12-27  
> **Scope:** Unhurried, exhaustive multi-language (`IT`, `PL`, `RU`, `TR`, `PT`, `ES`, `DE`, `EN`) and multi-channel (`GitHub`, `GitLab`, `Archive.org`, public Discourse APIs, local `fiat_tr/forums` HTML archive) deep hunt following [SKILL.md](file:///home/kemal/Desktop/openlaunch-tr/.agents/skills/automotive-deep-hunt/SKILL.md), strictly deduplicated against `WP18`, `WP19`, `WP22`, and `WP23`.  
> **Policy & Guardrails:** Strictly personal / non-commercial (`AGENTS.md` §5). Zero paywall/login/Cloudflare/DRM bypasses, zero Git LFS stubs, zero compiled-binary-only dumps, zero hollow repos. All newly downloaded datasets live strictly under gitignored `data/stellantis/wp24_deep_hunt/` (**~956 KB**) and `data/gm/wp24_deep_hunt/` (**~16.5 MB**) — **17.5 MB total**. All records carry `vehicle_verified: false`. Zero `.rs` files, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, or git state were modified.

---

## 1. Phase 1 — Read-Only SQLite Baseline & Gap Audit

Read-only baseline from `data/openlaunch_unified.sqlite` before hunting (excluding duplicates from `WP18`, `WP19`, `WP22`, `WP23`):

| Brand | `dtcs` | `dids_pids` | `proxi_coding` | `ecus` | `can_messages` | `routines` | `manuals` | WP24 Target Gap |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| `fiat` | 747 | 4,484 | 98 | 982 | 86 | 187 | 7 | MultiJet `EDC17C69` / `MJD` DPF PIDs + Fiat Tipo/Egea 356 PROXI bytes beyond CarPlay/AA |
| `alfaromeo` | 52 | 740 | 0 (12 in WP22) | 114 | 17 | 0 | 17 | Giulietta/MiTo PROXI & MultiJet/JTDm UDS `0x22` |
| `jeep` | 504 | 3,019 | 0 | 26 | 62 | 0 | 0 | Renegade PROXI byte maps |
| `opel` | **152** | 783 | 0 | 5 | **43** | 0 | 13 | Opel CAN DBCs (`Zafira B`), Corsa-e (e-CMP) & Ampera UDS `0x22` DIDs, Astra H GMW3110 `0xAA` DPIDs, and GM/Opel `P1xxx` DTCs |
| `vauxhall` | **0** | 3,726 | 0 | 0 | **0** | 0 | 2 | Shares Opel/GM Europe tables |
| `gm` | 7,922 | 2,129 | 6 | 58 | **0** | 39 | 0 | GMW3110 / Global-A / e-CMP UDS `0x22` & CAN |

---

## 2. Verified Hits Table (Downloaded & Raw-Payload Inspected)

Every source below was downloaded (or mined from local raw HTML) into gitignored `data/{stellantis,gm}/wp24_deep_hunt/` and verified byte-for-byte.

| # | OEM / Platform | Data Type | Source URL & Commit | License | Local Path & Size | Verified Schema & Counts | SQLite Delta / Gap Filled | WP24-B Action |
|---|---|---|---|---|---|---|---|---|
| 1 | **Opel Zafira B** (GM Delta / Astra H shared platform) | **CAN DBC** (LS-CAN) | https://github.com/xymetox/OpelZafiraB_CanBus_dbc (`0764153`) | `unlicensed-public-github` | `data/gm/wp24_deep_hunt/xymetox__OpelZafiraB_CanBus_dbc/LSCAN/Zafira_LSCAN.dbc` (160 KB repo) | Standard `.dbc`: **88 `BO_` messages**, **143 `SG_` signals** (`EngineState`, `DistanceTraveled`, `Bus_WakeUp`, body/comfort LS-CAN frames). | **Triples `opel` `can_messages`** (`43` → **+88 NEW** messages, +143 signals). | **P0 — Ingest `LSCAN/Zafira_LSCAN.dbc`** via existing DBC ingestor (`brand="opel"`, alias `"vauxhall"`, `vehicle="Zafira B"`, `vehicle_verified=0`) |
| 2 | **Opel Corsa-e / Corsa F Electric** (Stellantis e-CMP) | **Multi-ECU UDS `0x22` DIDs JSON** | https://github.com/leonsuv/elmdash (`b0ec3c7`) | `unlicensed-public-github` | `data/gm/wp24_deep_hunt/leonsuv__elmdash/docs/corsa_e_pids.json` (3.1 MB repo) | Clean JSON (`schemaVersion`, `ecus`, `pids`): **47** UDS `0x22` PIDs (**46** unique DIDs) across **4 verified ECUs** (`BMS` `6B4/694`, `VCU` `6A2/682`, `MCU` `6A6/686`, `OBC` `590/58F`) with exact `byteOffset`, `byteLength`, `valueType`, scaling, and units. | **+46 / 46 (100% NEW)** vs existing `opel`/`vauxhall`/`gm` in SQLite (**+24 brand-new across all brands**). Covers PSA/Stellantis e-CMP (`Corsa F`, `Mokka-e`, `e-208`). | **P0 — Direct JSON ingestor** for `docs/corsa_e_pids.json` into `dids_pids` (`brand="opel"`, alias `"vauxhall"`, `vehicle="Corsa-e (e-CMP)"`, `vehicle_verified=0`) |
| 3 | **Opel Astra H OPC (`Z20LEH`)** | **GMW3110 `0xAA` DPID Excel Table** | https://github.com/sepp89117/Opel_Astra_H_opc_CAN-GaugeV2 (`HEAD`) | `unlicensed-public-github` | `data/gm/wp24_deep_hunt/sepp89117__Opel_Astra_H_opc_CAN-GaugeV2/CAN-analysis.xlsx` (12 MB repo) | `sheet1` (`Packet details`): **16** GMW3110 Service `0xAA` DPIDs (`$03..$32`, req `7E0` → resp `5E8`) decoding **35+ engine parameters** with exact byte formulas (Battery V, RPM, Speed, ECT, IAT, MAF, Boost kPa, AccPed, Throttle, Injector PW ms, IGN Angle, Knock cyl 1–4, STFT, Lambda 1/2, ECU ODO). | **First structured GMW3110 `0xAA` DPID byte-formula table** for Opel Astra H (`Z20LEH`). Corrects WP22 dead-end typo (`-` vs `_`). | **P0 — Python stdlib `zipfile`+`xml.etree` parser** for `sheet1` into `dids_pids` (`brand="opel"`, `kind="dpid"`, `vehicle_verified=0`); skip raw 37k-row `buffer311219` log sheet |
| 4 | **GM / Opel / Vauxhall** | **Enhanced `P1xxx` DTC Table** (C++) | https://github.com/Gershy13/dtc-lookup (`a1f02ec`) | **MIT** | `data/gm/wp24_deep_hunt/Gershy13__dtc-lookup/src/manufacturers/gm_opel.cpp` (192 KB repo) | Static C++ `DTCEntry ENTRIES[]`: **122** manufacturer-specific GM/Opel `P1xxx` codes (`0x1031`..`0x18xx`) with clean English descriptions. | **+98 NEW DTCs for `brand="opel"`** (`152` → `250`; already present under `gm`, fills explicit `opel`/`vauxhall` brand lookup gap). | **P1 — Static regex ingestor** for `gm_opel.cpp` into `dtcs` (`brand="opel"`, `license="MIT"`, `vehicle_verified=0`) |
| 5 | **Opel Ampera (2012) / GM Voltec** | **BECM UDS `0x22` PIDs** (Python) | https://github.com/spidgorny/ampera-soc (`f74a16a`) | `unlicensed-public-github` | `data/gm/wp24_deep_hunt/spidgorny__ampera-soc/rpi/ampera_soc/ampera.py` (612 KB repo) | **6** verified BECM (`7E4` → `7EC`) UDS `0x22` PIDs with exact formulas: `228334` (SoC displayed), `2243AF` (SoC raw HD), `22005B` (SoC fallback), `224368` (AC charger V), `224369` (AC charger A), `2241A6` (EV range km). | **+6 / 6 (100% NEW)** vs existing `opel`/`vauxhall`/`gm` in SQLite. | **P1 — Extract 6 BECM PIDs** into `dids_pids` (`brand="opel"`, `vehicle="Ampera"`, `vehicle_verified=0`) |
| 6 | **Fiat Tipo / Egea 1.6 MultiJet (2019, Bosch `EDC17C69`)** | **29-bit UDS `0x22` DPF PIDs** (Arduino) | https://github.com/drkontos/Dashboard-fap-esp32-FIAT-DIESEL (`a42a93b`) | **MIT** | `data/stellantis/wp24_deep_hunt/drkontos__Dashboard-fap-esp32-FIAT-DIESEL/firmware/DashboardFAP/DashboardFAP.ino` (948 KB repo) | **7** live-tested **Fiat Tipo 1.6 MultiJet `EDC17C69`** UDS `0x22` PIDs (`18DA10F1` → `18DAF110`, 29-bit 500k) with exact formulas & units: `22380B` (Regen %), `2218DE` (DPF temp °C), `2218E4` (Soot %), `2218E2` (Diff press mbar), `221003` (Coolant °C), `223807` (Km since regen), `2218A4` (Regen count). | Confirms & links the 7 FCA DPF DIDs explicitly to **Fiat Tipo/Egea 1.6 MultiJet Bosch `EDC17C69`** with clean MIT provenance (previously only tagged Giulia/Stelvio). | **P1 — Ingest 7 `EDC17C69` PIDs** into `dids_pids` (`brand="fiat"`, `vehicle="Tipo/Egea 1.6 MultiJet (EDC17C69)"`, `license="MIT"`, `vehicle_verified=0`) |
| 7 | **Fiat Tipo / Egea (356)** | **Community PROXI Byte Map** (mined from local `fiatklubpolska.pl` HTML) | Local raw HTML: `data/stellantis/fiat_tr/forums/fkp_tipo_{drl_44280,radio_navi_46369}.html` & `fkp_osiowanie_proxy_p7.html` | `public-forum-reference` | `data/stellantis/wp24_deep_hunt/proxi_tipo356_wp24.json` (2.3 KB) | **4** verified community Fiat Tipo/Egea 356 PROXI entries: **Byte 60** (`0x05→0x0D` DRL DropOut), **Byte 68** (`0xC1` Follow Me Home menu), **Byte 109** (`0xA5→0xB5` DRL On/Off menu in Uconnect/cluster — clarifies prior vague label), **Byte 139** (`0x00→0x80` Uconnect LIVE / TomTom Traffic). | **+3 brand-new PROXI byte indices** (`60`, `68`, `139`) + exact bit/value clarification for Byte `109` on Fiat Tipo/Egea 356 (not in `proxi_community_map_wp22.json`). | **P0 — Ingest `proxi_tipo356_wp24.json`** into `proxi_coding` (`brand="fiat"`, `vehicle_verified=0`) |
| 8 | **Opel Astra J (`A17DTJ`) / Insignia** | **DPF UDS `0x22` Firmware Reference** | https://github.com/miery/ESP32-LGVL-OBD2-DPF-Monitor (`31fe05d`) | **MIT** | `data/gm/wp24_deep_hunt/miery__ESP32-LGVL-OBD2-DPF-Monitor/` (536 KB) | `main/obd_logic.c`: 5 Opel diesel DPF PIDs (`223275`, `223274`, `223035`, `223277`, `220005`, header `7E0`). Already extracted in `data/stellantis/fiat_tr/parsed/opel_diesel_dpf_pids.json`. | Preserves full MIT upstream C source for scaling cross-check (`val_regen > 0`, etc.); `0` new DID delta vs existing `opel_diesel_dpf_pids.json`. | **P2 — Mark `reference`** in `data_inventory.py` |

---

## 3. 5-Filter Evaluation Summary

1. **Real data / working schema:** Every P0/P1 entry verified byte-for-byte from raw files (`Zafira_LSCAN.dbc`: 88 BO / 143 SG; `corsa_e_pids.json`: 47 PIDs / 4 ECUs; `CAN-analysis.xlsx`: 16 GMW3110 `0xAA` DPIDs / 35+ params; `gm_opel.cpp`: 122 `P1xxx` DTCs; `ampera.py`: 6 BECM PIDs; `DashboardFAP.ino`: 7 Tipo `EDC17C69` DPF PIDs; `proxi_tipo356_wp24.json`: 4 Tipo 356 PROXI bytes).
2. **License & provenance:** MIT (`Gershy13/dtc-lookup`, `drkontos/Dashboard-fap-esp32-FIAT-DIESEL`, `miery/ESP32-LGVL-OBD2-DPF-Monitor`), `unlicensed-public-github` (`xymetox`, `leonsuv`, `sepp89117`, `spidgorny`), `public-forum-reference` (`proxi_tipo356_wp24.json`). All acceptable as gitignored local runtime data under `AGENTS.md` §5.
3. **Deduplication / gap-fill value:**
   - **Opel / Vauxhall:** **+88 CAN messages** (+143 signals), **+52 NEW UDS `0x22` DIDs** (46 Corsa-e e-CMP + 6 Ampera BECM, 100% new vs `opel`/`vauxhall`/`gm`), **+16 GMW3110 `0xAA` DPIDs** (35+ engine params), and **+98 NEW `brand="opel"` `P1xxx` DTCs**.
   - **Fiat Tipo / Egea 356:** **7 verified `EDC17C69` DPF PIDs** + **4 verified community PROXI entries** (3 brand-new byte indices `60`, `68`, `139` + clarified Byte `109`).
4. **Read-only safety compatibility:** 100% passive CAN DBCs, read-only UDS `0x22` / GMW3110 `0xAA` PIDs, read-only DTCs, and reference-only PROXI documentation (`vehicle_verified: false`). Zero weakening of `--mode real` or MCP read-only locks.
5. **Integration cost:** Minimal — `Zafira_LSCAN.dbc` reuses existing DBC ingestor; `corsa_e_pids.json` and `proxi_tipo356_wp24.json` are clean JSON; `CAN-analysis.xlsx`, `gm_opel.cpp`, `ampera.py`, and `DashboardFAP.ino` each need ~15–25 lines of Python stdlib parsing.

---

## 4. Dead-End Ledger (2026-12-27)

| Target / OEM | URL / Source / Query | Channel | Status / Reason | Date |
|---|---|---|---|---|
| `remnov/opel-insignia-plugin` | https://github.com/remnov/opel-insignia-plugin | GitHub | **Hollow stub** — `app/src/main/res/data` contains only 1 dummy line (`test,test short,2000,A*8,0,100,PSI,0FE,`). Cloned, verified hollow, and **REMOVED**. | 2026-12-27 |
| `ecu-nologic/dpf-monitor` | https://github.com/ecu-nologic/dpf-monitor | GitHub | **Compiled `.hex` binaries only** inside `arduino-nano/20201006_ENDM_v1_0.zip` (zero `.ino`/`.c`/PID source code). Cloned, inspected, and **REMOVED**. | 2026-12-27 |
| `blizniukp/WIFI_kit_32_dpf` | https://github.com/blizniukp/WIFI_kit_32_dpf | GitHub | **Misattributed in web search** — actually targets **VAG TDI** (Audi A4 B8 CAGA / VW Golf 7 CLHA / VW T6), NOT Opel. Cloned, verified, and **REMOVED** from `data/gm/`. | 2026-12-27 |
| `kierandrewett/obd` | https://github.com/kierandrewett/obd | GitHub | **0 unique DTCs vs `openlaunch_unified.sqlite`** (`opel.json`: 75 codes, 0 new vs `opel`; `chevrolet.json`: 5,387 codes, 0 new vs SQLite; `fiat.json`: 100, 0 new; `alfa romeo.json`: 23, 0 new). Cloned, delta-checked, and **REMOVED**. | 2026-12-27 |
| `fire1/ArduinoMid` | https://github.com/fire1/ArduinoMid | GitHub | 27 MB Astra G MID analog/I2C display replacement (0 CAN/UDS/OBD PID tables). Cloned, inspected, and **REMOVED**. | 2026-12-27 |
| `germanrazrabii-debug/opel-corsa-d-dashboard` | https://github.com/germanrazrabii-debug/opel-corsa-d-dashboard | GitHub (RU) | 36 MB Windows audio/UI suite with only 3 hex CAN IDs (`0x191`, `0x3E9`, `0x460`) in `docs/protocol.md` and standard Mode `0x01..0x09` OBD-II only. Cloned, inspected, and **REMOVED** to avoid bloat. | 2026-12-27 |
| `insignia-club.pl` | `https://www.insignia-club.pl/` | PL Forum | **HTTP 403 Forbidden** (not bypassed per policy). | 2026-12-27 |
| `alfistas.es` | `https://www.alfistas.es/foro-alfistas/` | ES Forum | **HTTP 202 bot challenge** (not bypassed per policy). | 2026-12-27 |
| `torque-bhp.com` | `https://torque-bhp.com/forums/` | EN Forum | **HTTP 500 Internal Server Error**. | 2026-12-27 |
| `fiat-club.org.ua` search | `https://fiat-club.org.ua/forum/search.php?keywords=2218E4` | RU/UA Forum | Guest search restricted (0 `viewtopic` links returned; login not bypassed). | 2026-12-27 |
| Magneti Marelli `MJD6F3` / `MJD8F` / `MJD9DF` & Bosch `EDC17C49` public GitHub/GitLab/Archive.org PID/DID dumps | GitHub API (`mjd6f3 OR mjd8f OR mjd9df` = **0**; `edc16c39 OR edc17c49 OR edc17c69` = **2**, both already in WP18), GitLab API (`multijet`/`edc16` = 0 automotive), Archive.org (`5` hits, only owner handbooks & old eLearn CD) | Multi-channel | **Confirmed 0 new open `MJD8F`/`MJD9DF`/`EDC17C49` diagnostic PID/DID repos** beyond WP18 `bosch-edc16c39-cf5-kwp2000`, WP23 `alierguney1/fiorino-obd` (`MJD6F3`), and WP24 `drkontos/Dashboard-fap-esp32-FIAT-DIESEL` (`EDC17C69`). Further MJD8/9/EDC17C49 coverage requires real-vehicle passive CANable capture against MultiECUScan/AlfaOBD. | 2026-12-27 |
| Full open PROXI byte tables for **Doblo 263, Linea 323, Punto Evo, 500X, Renegade, Giulietta, MiTo** | Multi-language sweep (`IT`, `PL`, `RU`, `TR`, `DE`, `ES`, `EN`) + `giuliatech.com` full Discourse search (`11` PROXI topics — all byte tables already extracted in WP22) + GitHub/GitLab | Multi-channel | No open full-matrix PROXI JSON/CSV exists for these models (proprietary to MultiECUScan/AlfaOBD/`fcaproxitool.com` or login-walled `mhhauto.com`). Additional verified Fiat Tipo 356 bytes (`60`, `68`, `109`, `139`) were extracted from local `fiatklubpolska.pl` HTML into `proxi_tipo356_wp24.json`. | 2026-12-27 |
| Opel Astra K / L, Insignia B, Crossland, Grandland dedicated `.dbc` repos | GitHub API (`opel dbc` = 1: `OpelZafiraB_CanBus_dbc`; `vauxhall` = 96, mostly PSA connected-car API clients) & GitLab API (`opel`/`insignia` = 0 new CAN DBCs) | GitHub / GitLab | No standalone public `.dbc` repos exist for Astra K/L, Insignia B, Crossland, or Grandland; modern PSA-era Opel models (`Corsa F`, `Mokka B`, `Crossland`, `Grandland`, `Astra L`) share `PSA-RE` / `OBDb` / `leonsuv/elmdash` e-CMP & EMP2 definitions. | 2026-12-27 |

---

## 5. Concrete WP24-B Ingestor Specs & Verification Checklist

> For the WP24-B coding agent. Keep all raw/derived datasets strictly under gitignored `data/stellantis/wp24_deep_hunt/` and `data/gm/wp24_deep_hunt/`. Preserve `source`, `license`, `confidence`, and `vehicle_verified: false` on every row.

1. **DBC Ingestion (reuse existing DBC ingestor):**
   - `data/gm/wp24_deep_hunt/xymetox__OpelZafiraB_CanBus_dbc/LSCAN/Zafira_LSCAN.dbc` → `can_messages` (`brand="opel"`, alias `"vauxhall"`, `vehicle="Zafira B"`, `license="unlicensed-public-github"`, `vehicle_verified=0`).
2. **Direct JSON Ingestors (`tools/ingestors/`):**
   - `elmdash_corsa_e.py`: Parse `data/gm/wp24_deep_hunt/leonsuv__elmdash/docs/corsa_e_pids.json` (`pids[]` + `ecus{}` TX/RX headers `6B4/694`, `6A2/682`, `6A6/686`, `590/58F`) → **47** rows in `dids_pids` (`brand="opel"`, alias `"vauxhall"`, `vehicle="Corsa-e (e-CMP)"`, `vehicle_verified=0`).
   - `proxi_tipo356_wp24.py`: Parse `data/stellantis/wp24_deep_hunt/proxi_tipo356_wp24.json` (same `openlaunch_proxi_community_v1` schema as WP22!) → **4** rows in `proxi_coding` (`brand="fiat"`, `vehicle_verified=0`).
3. **Static Parsers (`tools/ingestors/`):**
   - `astra_h_dpid_xlsx.py`: Stdlib `zipfile` + `xml.etree.ElementTree` parser over `data/gm/wp24_deep_hunt/sepp89117__Opel_Astra_H_opc_CAN-GaugeV2/CAN-analysis.xlsx` (`xl/worksheets/sheet1.xml` only; skip `sheet5.xml` 37k raw log) → **16** GMW3110 `0xAA` DPIDs (`$03..$32`, `7E0→5E8`) in `dids_pids` (`brand="opel"`, `vehicle="Astra H OPC Z20LEH"`, `vehicle_verified=0`).
   - `gershy_gm_opel_dtcs.py`: Regex `\{0x([0-9A-Fa-f]{4}),\s*"([^"]+)"\}` over `data/gm/wp24_deep_hunt/Gershy13__dtc-lookup/src/manufacturers/gm_opel.cpp` → **122** `P1xxx` DTCs in `dtcs` (`brand="opel"`, `license="MIT"`, `vehicle_verified=0`).
   - `wp24_dpf_ampera_pids.py`: Extract **7** Fiat Tipo 1.6 MultiJet `EDC17C69` DPF PIDs (`18DA10F1→18DAF110`) from `drkontos__Dashboard-fap-esp32-FIAT-DIESEL/firmware/DashboardFAP/DashboardFAP.ino` (`brand="fiat"`, `license="MIT"`) + **6** Opel Ampera BECM (`7E4→7EC`) UDS `0x22` PIDs from `spidgorny__ampera-soc/rpi/ampera_soc/ampera.py` (`brand="opel"`), all `vehicle_verified=0`.
4. **Inventory & Strict Gate Verification:**
   - Mark `miery__ESP32-LGVL-OBD2-DPF-Monitor` as `reference` (already extracted in `opel_diesel_dpf_pids.json`) and the 7 ingested targets as `parsed` in `tools/data_inventory.py`, then run:
     ```bash
     python3 -B tools/sync_data.py --strict
     python3 -B tools/data_inventory.py --strict
     python3 -B tools/test_unified_sqlite.py
     ```
   - **Honesty reminder:** Software parsing proves schema/framing only (~95–99%). Every imported Opel/GM CAN ID, UDS `0x22` / `0xAA` PID, `P1xxx` DTC, Fiat Tipo `EDC17C69` DPF PID, and Tipo 356 PROXI byte remains `vehicle_verified: false` until confirmed on real bench/vehicle hardware.
