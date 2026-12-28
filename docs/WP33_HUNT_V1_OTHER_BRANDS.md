# WP33 Hunt Report — `v1.0` (`<= 2024`) Remaining Brands (Mazda, Suzuki, Subaru, Mitsubishi, Volvo, JLR)

- **Date:** 2026-12-28
- **Scope:** Pre-token / pre-SGW (`2004–2023`, `<= 2024`) diagnostic coverage for **Mazda, Suzuki, Subaru, Mitsubishi, Volvo, Land Rover / Jaguar (JLR)**.
- **Exclusions respected:** Renault, Fiat, PSA/Opel, BMW/MB, Toyota/HKMC, Chery/MG/BYD/Togg untouched. No `.rs`/`.py`/`PLAN.md`/SQLite modified. No paywall/login/Cloudflare/crack bypassed.
- **Staging path (gitignored):** `data/staged/wp33_v1_other_brands/` with `manifest.json` (17 items, all `vehicle_verified: false`).

---

## 1. Baseline `openlaunch_unified.sqlite` (`mode=ro`) Coverage

| Brand (SQLite key) | `dtcs` | `routines` | `dids_pids` | `ecu_topology` | `seedkey_refs` | Key Baseline Gap |
|---|---:|---:|---:|---:|---:|---|
| **mazda** | 7,482 | 16 (all `erdesigns`) | 5,878 | 48 | 0 | Zero real Skyactiv-D DPF/oil/injector/BMS/EPB/ABS/HS-MS-CAN routines & `0x27` |
| **suzuki** | 8,320 | 8 (all `erdesigns`) | 9,849 | **3** | 0 | **Critical `ecu_topology` gap (3 rows)**; zero real SDT/DPF/TPMS routines |
| **subaru** | 975 | 16 (all `erdesigns`) | 4,099 | 45 | 0* | Low DTCs outside `subaru-dit-defs`; zero real SSM2/SSM3 active tests/ABS/CVT/DPF |
| **mitsubishi** (+ `mitsu`) | 6,411 | 429 (`psa-re`) + 14 (`erdesigns`) | 4,641 + 625 | 172 | 0 | Zero real MUT-III DI-D (`4N14`/`4N15`/`4D56`) DPF/oil/injector & `0x27` |
| **volvo** | **540** | 13 (all `erdesigns`) | 5,424 | 71 | 0 | **Critical DTC gap (540)**; zero real VIDA/DICE/P1/P3/SPA routines & `0x27` |
| **landrover** | **150** | — | 1,749 | **19** | 0 | **Critical LR DTC (150) & topology (19) gap** |
| **jaguar** | 1,110 | — | 1,190 | **16** | 0 | Low topology (16); zero real SDD routines & `0x27` |
| **jlr** | 275 | 299 (all `erdesigns`) | 2,631 | — | 0 | All 299 routines are `erdesigns` catalog templates; zero real `0x27`/EXML/CCF |

\* *Note:* `seedkey_refs` contains `SUBARUSECURITYACCESS2018CY1` & `SUBARU_2EE2/2EE6/2EF6/2EFB` tagged under `brand='generic'` (from `UnlockECU`), not `brand='subaru'`.

---

## 2. Mandatory URL Ledger Check (`tools/url_ledger.py check`)

| URL | Ledger Status | Action Taken |
|---|---|---|
| `https://github.com/AyemKaan/suzuki-passthru-pro` | `SKIP` (`DOWNLOADED_INGESTED`, rows=33,981) | Skipped (already local) |
| `https://github.com/aster94/Keyword-Protocol-2000` | `SKIP` (`DOWNLOADED_TOOL_OR_REF`, rows=0) | Skipped |
| `https://github.com/jglim/UnlockECU` | `SKIP` (`DOWNLOADED_INGESTED`, rows=5,276) | Skipped |
| `https://github.com/majbthrd/MazdaCANbus` | `SKIP` (`DOWNLOADED_INGESTED`, rows=13) | Skipped |
| `https://github.com/berumiya/CAN_DBC_6thGenMazda` | `SKIP` (`DOWNLOADED_INGESTED`, rows=366) | Skipped |
| `https://github.com/BBMBB/mazda-dpf-logger` | `NEW_URL` | Cloned (`mazda/mazda-dpf-logger`) |
| `https://gist.github.com/agronick/4d01cfe7f94dd41eeeb46f5e5dd204b8` | `NEW_URL` | Downloaded (`mazda/agronick_mazda_pids.csv`, 52 lines / 51 PIDs) |
| `https://github.com/lostconsequently/Suzuki-SDL-Viewer` | `NEW_URL` | Cloned (`suzuki/Suzuki-SDL-Viewer`, commit `fcba84e`) |
| `https://github.com/thatdevsherry/suzui-rs` | `NEW_URL` | Cloned (`suzuki/suzui-rs`, commit `9cd2281`) |
| `https://github.com/Comer352L/FreeSSM` | `NEW_URL` | Cloned (`subaru/FreeSSM`, commit `1a0fa09`) |
| `https://github.com/src0x/LibSSM2` | `NEW_URL` | Cloned (`subaru/LibSSM2`, commit `4cef557`) |
| `https://github.com/NaleenB/obd-profile-logger` | `NEW_URL` | Cloned (`mitsubishi/obd-profile-logger`, commit `b828f92`) |
| `https://github.com/mohammad-aliB/MUT-III-SE-Reverse-Engineering` | `NEW_URL` | Cloned (`mitsubishi/MUT-III-SE-Reverse-Engineering`, commit `e91dd31`) |
| `https://github.com/harshadura/Lancer-Scan` | `NEW_URL` | Cloned (`mitsubishi/Lancer-Scan`, commit `1901bae`) |
| `https://github.com/colecrouter/ecu-explorer` | `NEW_URL` | Cloned (`mitsubishi/ecu-explorer`, commit `cccc715`) |
| `https://github.com/AyemKaan/volvo-passthru-cem` | `NEW_URL` | Cloned (`volvo/volvo-passthru-cem`, commit `8da241c`) — **binary-only ref** |
| `https://github.com/MarvinParanoid/VolvoDiagToolkit` | `NEW_URL` | Cloned (`volvo/VolvoDiagToolkit`, commit `3422708`) |
| `https://github.com/spnda/volvo_vida_db` | `NEW_URL` | Cloned (`volvo/volvo_vida_db`, commit `e2f8ee1`) |
| `https://github.com/5555l/sdd_engineer_code` | `NEW_URL` | Cloned (`jlr/sdd_engineer_code`, commit `dc97f2c`) |
| `https://github.com/5555l/ccf_parser` | `NEW_URL` | Cloned (`jlr/ccf_parser`, commit `479ac82`) |
| `https://github.com/5555l/sdd_exml` | `NEW_URL` | Cloned (`jlr/sdd_exml`, commit `ffb914c`) |
| `https://github.com/smartgauges/exml` | `NEW_URL` | Cloned (`jlr/smartgauges_exml`, commit `8f7ef53`) |
| `https://github.com/TomFLV/5eat-tcu-reverse-engineering` | `NEW_URL` | Not cloned (16.5 MB tuning defs; noted for optional follow-up) |
| `https://github.com/smartgauges/qvbf` | `NEW_URL` | Not cloned (28.4 MB VBF flash editor; noted for optional follow-up) |
| `https://github.com/rpkish/Subduino-SSM` | `NEW_URL` | Not cloned (superseded by FreeSSM + LibSSM2) |
| `https://github.com/matprophet/subduino` | `NEW_URL` | Not cloned (superseded by FreeSSM + LibSSM2) |
| `https://github.com/bonybrown/imiev-hacking-tools` | `NEW_URL` | Not cloned (EV-specific i-MiEV) |
| `https://github.com/evoscan/evoscan-manuals` | `NEW_URL` | Not cloned (PDF manuals archive) |

---

## 3. Newly Staged Verified Assets (`data/staged/wp33_v1_other_brands/`)

All items carry `vehicle_verified: false` in `manifest.json` until verified on real hardware.

| Brand | Local Path | License | Verified Payload / Value | Gap Filled |
|---|---|---|---|---|
| **Mazda** | `mazda/mazda-dpf-logger` | `MIT` | Rust read-only Skyactiv-D 2.2 DPF logger for **`vLinker FS` USB** (`ATSP6` `7E0`→`7E8`, `src/pids.rs` 170 lines) | Skyactiv-D DPF telemetry & `vLinker FS` reference |
| **Mazda** | `mazda/agronick_mazda_pids.csv` | `unlicensed-public-gist` | **51 Mazda/Ford/Skyactiv-D Mode `0x22` PIDs** (`0x22daae` injector learn count/dist, `0x2203db` exhaust diff pressure, headers `7E0`/`7E1`/`720`/`726`/`761`/`793`) | Extended Skyactiv-D DIDs + multi-ECU headers |
| **Suzuki** | `suzuki/Suzuki-SDL-Viewer` | `MIT` | Python SDL live data & DTC viewer (`sdlview.py`, 52.7 KB) | Legacy Suzuki SDL protocol & DTC parsing |
| **Suzuki** | `suzuki/suzui-rs` | `MIT` | Rust Suzuki SDL decoder (`src/sdl.rs`, 30.8 KB) | Clean Rust SDL protocol reference |
| **Subaru** | `subaru/FreeSSM` | `GPL-3.0` | C++/Qt SSM1/SSM2 suite: **4 XML defs** (`SSM1defs_ABS/AirConditioning/CruiseControl/Engine.xml`) + C++ `ABSdialog`, `ActuatorTestDlg`, `CUcontent_Adjustments`, `CUcontent_sysTests`, `ClearMemoryDlg` + TR changelog | **Real SSM2 active tests, ABS, AirCon, adjustments** |
| **Subaru** | `subaru/LibSSM2` | `GPL-3.0` | C# SSM2 library + `SSM2_Protocol.txt` spec | SSM2 wire framing & checksum spec |
| **Mitsubishi** | `mitsubishi/obd-profile-logger` | `MIT` | **`outlander-2016-4n14.json` (89.8 KB, 75 blocks!)** — real-car-tested Outlander 2.2 Di-D `4N14` MUT-III `0x21` + `0x22` profile (`dpfTemperature`, `sootByAccumulation`, `sootByPressure`, `regenerationCount`, `calibrationIDs`, `modules`) | **Direct high-value DI-D `4N14` DPF/EGT/EGR/injector JSON** |
| **Mitsubishi** | `mitsubishi/MUT-III-SE-Reverse-Engineering` | `CC-BY-SA-4.0` | Python scripts (`decrypt_exdf.py`, `exploring-commondb.py`, `decompile_assemblies.py`) | MUT-III SE container parser/extractor |
| **Mitsubishi** | `mitsubishi/Lancer-Scan` | `MIT` | C FTDI MUT-III scan tool | Legacy MUT-III framing |
| **Mitsubishi / Subaru** | `mitsubishi/ecu-explorer` | `GPL-3.0` | TS monorepo with `protocols/mut3`, `protocols/subaru`, `protocols/mitsubishi-bootloader`, `protocols/uds`, `transports/kline`, `transports/openport2` | Cross-protocol MUT3/Subaru/UDS implementation ref |
| **Volvo** | `volvo/VolvoDiagToolkit` | `MIT` | **14 wire-captured Volvo P1 YAML files (5,670 lines)**: **`dtc-ecm.yaml` (154 ECM DTCs)**, `config-cem.yaml` (~99 entries), `abs.yaml` (~93), `d4164t-extra.yaml` (~95), `cem.yaml` (~69), `icm-extra.yaml` (~53), `dim.yaml` (~41) + **`docs/volvo-protocol.md`** documenting 29-bit raw CAN `A6/B9/AE/B8/A3` (`0x000FFFFE`→`0x00400021`/`0x00400003`) | **HUGE Volvo P1 real wire-captured DTC/PID/CEM/protocol gap** |
| **Volvo** | `volvo/volvo_vida_db` | `unlicensed-public-github` | Python/PS1 extractors for local VIDA 2014D SQL databases (`carcom.py`, `d2.py`, `extract_procedures.ps1`, `extract_services.ps1`) | Path to extract full VIDA DTC/routine tables legally from local VIDA |
| **Volvo** | `volvo/volvo-passthru-cem` | `NOASSERTION` | Binary-only (`volvo_diag_server.exe` + README + screenshots); **do not execute** | Reference documentation only |
| **JLR** | `jlr/sdd_engineer_code` | `GPL-3.0` | `sdd_key.py` + `sddPasswordCalculator.js` | **JLR SDD `0x27` / engineer seed-key algorithm** |
| **JLR / Volvo / Ford** | `jlr/ccf_parser` | `GPL-3.0` | Python CAN CCF message parser (`ccfparser.py`, outputs JSON/CSV) | JLR/Volvo/Ford CCF decoding |
| **JLR** | `jlr/sdd_exml` | `GPL-3.0` | `sdd_exml.py` EXML encoder/decoder | Parser for local SDD `.exml` config containers |
| **JLR** | `jlr/smartgauges_exml` | `unlicensed-public-github` | C++ source + prebuilt x86 binary (**do not execute**) | Reference EXML decoder |

---

## 4. Brand × Function Summary & Remaining Honest Gaps

| Brand | DTCs | DIDs/PIDs | Routines / Active Tests | Topology (TX/RX) | `0x27` Seed-Key | Remaining Honest Gap (Needs Local OEM DB or Real Vehicle) |
|---|---|---|---|---|---|---|
| **Mazda** | Strong (`7,482`) | **Improved** (+51 Skyactiv-D PIDs + `mazda-dpf-logger`) | Still weak (`16` `erdesigns`) | Partial (`48` + `7E0/7E1/720/726/761/793`) | Missing | Real `0x31` hex IDs for Skyactiv-D DPF reset / oil dilution / injector coding / BMS / EPB require FORScan/IDS wire capture or vehicle test |
| **Suzuki** | Strong (`8,320`) | Strong (`9,849`) + SDL | Still weak (`8` `erdesigns`) | **Still critical (`3`)** | Missing | Full Suzuki CAN topology (Swift/Vitara/S-Cross/Jimny JB74 ABS/BCM/TPMS TX/RX) & SDT `0x31` routines not in open GitHub |
| **Subaru** | Medium (`975`) | Strong (`4,099`) | **Improved** (FreeSSM SSM1/SSM2 ABS/AC/CC/Actuator/Adjustments) | Medium (`45`) | `UnlockECU` `2018CY1` (re-tag to `subaru`) | SSM3/UDS `0x31` CVT/DPF/TPMS active tests need real vehicle / SSM3 capture |
| **Mitsubishi** | Strong (`6,411`) | **Improved** (+75 `4N14` MUT-III `0x21` blocks) | Good MMC (`429`) + `4N14` | Good (`172`) | Missing | `4N15`/`4D56` write/DPF-reset `0x31` & `0x27` DLL/seed-key not public; `MUT-III-SE-Reverse-Engineering` extracts local MUT-III DBs |
| **Volvo** | **Improved** (+154 real P1 ECM DTCs) | **Improved** (+14 wire-verified P1 YAMLs, 5,670 lines) | **Improved** (29-bit `A6/B9/AE/B8/A3` protocol documented) | Good (`71`) | Missing | Full P3/SPA DTCs, EPB/DPF `0x31` hex & CEM PIN require local VIDA 2014D SQL extraction via `volvo_vida_db` |
| **JLR** | Still weak (`150` LR) | Good (`1,749`/`1,190`/`2,631`) | Weak (all `299` `erdesigns`) | Weak (`19` LR / `16` Jag) | **Improved** (`sdd_engineer_code`) | Real SDD `.exml`/CCF/DTC/routine tables require local SDD DB decoded with `sdd_exml` + `ccf_parser` |

---

## 5. Dead-End Ledger (2026-12-28)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| Volvo | `https://github.com/Tigo2000/Volvo-CAN-Gauge` | GitHub API | HTTP 404 (repo removed or renamed) | 2026-12-28 |
| JLR | `https://github.com/jlr-scanner/jlr-scanner` | GitHub API | HTTP 404 (repo removed or nonexistent) | 2026-12-28 |
| Mitsubishi | `https://github.com/Donour/libmut` | GitHub API | HTTP 404 (repo removed or renamed) | 2026-12-28 |
| Volvo | `https://github.com/AyemKaan/volvo-passthru-cem` | GitHub Clone | Binary-only (`volvo_diag_server.exe`, no source/headers; do not execute) | 2026-12-28 |
| Suzuki | SZ Viewer (Anton Malykh) | Web search | Proprietary Android app; no public GitHub data dump | 2026-12-28 |
