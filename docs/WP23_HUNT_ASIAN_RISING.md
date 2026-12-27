# WP23 Deep Hunt — Asian (Toyota/Lexus, Hyundai/Kia/Genesis, Honda, Suzuki, Mazda) & Rising TR Brands (Chery/Omoda/Jaecoo, MG/SAIC, BYD, Geely, Togg)

> **Date:** 2026-12-26  
> **Scope:** WP23 Hunter 4 — Multi-language (`JA`, `KO`, `ZH`, `RU`, `TR`, `EN`) & multi-channel (`GitHub`, `GitLab`, `Gitee`, `Archive.org`, `GitHub Gists`, public forums/wikis) deep hunt per `.agents/skills/automotive-deep-hunt/SKILL.md` and `AGENTS.md` §3/§5 (personal, non-commercial; unlimited broadband for verified real payloads).  
> **Prior Hunts Checked (Zero Duplication):** `docs/WP18_HUNT_ASIAN_FORD.md`, `docs/WP19_HUNT_REN_FORD_TOY.md`, `docs/WP22_HUNT_TOY_FORD_REN.md`.  
> **Total Retained Footprint:** **34.9 MB** strictly under gitignored `data/{toyota,hyundai,rising,honda}/wp23_deep_hunt/` (`toyota`: 19 MB, `hyundai`: 7.7 MB, `rising`: 5.7 MB, `honda`: 2.5 MB). All bloated/hollow/duplicate/proprietary-license repos were audited and pruned before finalizing.  
> **Safety & Provenance:** Every downloaded/referenced record retains `vehicle_verified: false`, `source`, `license`, and `confidence`. No paywalls, logins, Cloudflare/Akamai blocks, CAPTCHAs, or proprietary license restrictions were bypassed. Strictly no `.rs`, `tools/`, `PLAN.md`, `AGENTS.md`, `openlaunch_unified.sqlite`, or git state was modified.

---

## 1. Phase 1 — Read-Only SQLite Gap Baseline & Local Unlinked Goldmines

### 1A. Current `data/openlaunch_unified.sqlite` Counts (Read-Only Audit)

| Brand | `dtcs` | `dids_pids` | `proxi_coding` | `ecus` | `routines` | `can_messages` | `manuals` | Primary WP23 Gap |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| **chery / omoda** | **0** | **0** | **0** | 2 / 1 | **0** | **0** | **0** | Total gap (OBDb local files are empty stubs!) |
| **togg** | **0** | **0** | **0** | **0** | **0** | **0** | **0** | Total gap (proprietary/closed OEM) |
| **mg / saic** | **0** | 1,920 | **0** | 16 | **0** | 105 | **0** | DTCs, MG4 extended PIDs, OBC DBCs |
| **byd** | 27 | 1,573 | 3 | 50 | 17 | 61 | 1 | Additional DBCs + `0x22` private PIDs |
| **geely** | 18 | 629 | 3 | 45 | 14 | 49 | 1 | DTCs, CAN DBCs |
| **hyundai** | 8,453 | 28,721 | **0** | 2,520 | **0** | 2,402 | 13 | **`proxi_coding=0`**, **`routines=0`**, E-GMP CAN-FD DBC |
| **kia** | 838 | 18,880 | **0** | 719 | **0** | 368 | 3 | **`proxi_coding=0`**, **`routines=0`**, E-GMP CAN-FD DBC |
| **genesis** | **0** | 3,714 | **0** | 7 | **0** | 44 | **0** | DTCs, coding, routines |
| **toyota / lexus** | 1,283 / 154 | 20,790 / 4,258 | 31 / 0 | 195 / 23 | 230 / 0 | 1,482 / 152 | 7 / 0 | Hybrid INF sub-codes, TSS2 radar CAN, ECU scan tables |
| **honda** | 36,741 | 34,115 | 28 | 16,452 | 203 | 668 | 44,784 | Modern FL5 UDS DIDs + Accord F-CAN DBCs |
| **suzuki** | 8,310 | 7,942 | 2 | 5,741 | 8 | **7** | 1 | CAN DBCs, SDS ECU definitions |
| **mazda** | 7,482 | 5,152 | 2 | 111 | 16 | 516 | 24 | 6th-gen HS/MS-CAN DBCs + Mazda 3 UDS PIDs |

### 1B. Phase 1 Local Unlinked Assets Discovered on Disk

1. **Hyundai / Kia Local Goldmine (`data/hyundai/gds4all/decrypted_xef/`):**
   - While `hyundai` and `kia` currently show **`routines = 0`** in `openlaunch_unified.sqlite`, scanning all 2,975 `<systemtree>` XMLs in `data/hyundai/gds4all/decrypted_xef/` confirmed:
     - **`24,779` non-empty `<actuationtestnode>`** entries (out of 24,852 total) containing real `<starttest><requestnode request="..."/>` command payloads!
     - **`7,923` `<addfunction>`** entries (**626 unique `(fuctionindex, fuctiondesc)`** special-function/calibration/reset procedures with `<step>` sequences)!
     - **`17,349` `<function>`** declarations (**394 unique**).
   - **Action for WP23-B:** Extending the existing `gds4all` ingestor to index `<actuationtestnode>` + `<addfunction>` immediately closes the `hyundai`/`kia` `routines = 0` gap (zero new download needed).
2. **Chery / Omoda / Jaecoo OBDb Stub Audit (`data/rising/obdb/`):**
   - Verified why `chery` had `0` `dids_pids` despite folders existing on disk: `Chery`, `Chery-Tiggo-7`, `Chery-Tiggo-7-Pro`, `Chery-Tiggo-8`, `Omoda-Omoda-5-EV`, and `Jaecoo-J7` under `data/rising/obdb/*/signalsets/v3/default.json` are all **381-byte** (or 21-byte for `Omoda`) empty OBDb placeholder templates with zero vehicle-specific signals.

---

## 2. Phase 2–4 — Verified New Hits Downloaded (`wp23_deep_hunt/`, 34.9 MB Total)

| OEM | Data Type | Source URL | Commit | License | Retained Size | Verified Raw Payload & Exact Counts | Gap Filled | Local Path (gitignored) |
|---|---|---|---:|---|---:|---|---|---|
| **Chery / Jaecoo** | CAN DBC + ADAS/Body Pinouts | `https://github.com/Dyotson/Jaecoo-J7-2026-1.6T-Openpilot` | `30716a2` | `unlicensed-public-github` | 416 KB | `dbc/jaecoo_j7_2026.dbc`: **13 CAN messages, 74 signals** + 11 `.md` wiring/DA-CAN/Internal-CAN docs & B-041 pinouts + 10 `.py` tools. | **First real Chery/Jaecoo CAN DBC** (`chery` `can_messages` was `0`). | `data/rising/wp23_deep_hunt/Jaecoo-J7-2026-1.6T-Openpilot/` |
| **MG / SAIC** | MG4 / MG ZS / MG5 Extended UDS PIDs (Torque CSVs) | `https://github.com/bugcoder76/MG4-EV-OBD-PID` (`MG4-Mods` branch!) | `227b977` | `Apache-2.0` | 276 KB | Checked out non-default `MG4-Mods` branch: **`MG4 EV.csv` (261 PIDs)** + `ZS_EV 104PIDS_Fixed.csv` (104 PIDs) + `MG5 EV.csv` (13 PIDs) + `MG ZS EV (Imperial).csv` (9 PIDs) = **387 PIDs** across 4 CSVs. | **261 MG4 EV extended UDS `0x22` BMS/VCU/MCU PIDs** (hidden on `MG4-Mods` branch, missing from `main`). | `data/rising/wp23_deep_hunt/MG4-EV-OBD-PID/` |
| **MG / SAIC** | MG EV OBC / V2L CAN DBC + UDS Capture | `https://github.com/damienmaguire/MG-EV-Charger` (pruned 445 MB raw logs) | `53ad9fa` | `GPL-3.0` | 80 KB | Extracted structured files: `MGV2LCharger.dbc` (**21 msgs, 7 sigs**), `Charger_dbc.dbc` (**1 msg, 4 sigs**), `Charger_uds.csv` (30 KB UDS frames). | MG EV onboard charger (OBC) & V2L CAN DBC + UDS reference. | `data/rising/wp23_deep_hunt/mg-ev-charger-dbc/` |
| **BYD** | BYD Battery CAN DBC | `https://github.com/dalathegreat/byd-h-sma-can` | `b7d4f63` | `GPL-3.0` | 4.9 MB | `byd-h-sma.dbc`: **15 CAN messages, 21 signals** + 4 reference CAN trace CSVs/ASCs. | BYD HV battery CAN framing & signals. | `data/rising/wp23_deep_hunt/byd-h-sma-can/` |
| **BYD** | BYD Tang PHEV CAN DBC | `https://github.com/BYDcar/opendbc-byd` (pruned 124 duplicate opendbc files) | `caba375` | `MIT` | 8 KB | Extracted BYD-unique `byd_tang_phev_2015.dbc`: **2 CAN messages, 11 signals**. | BYD Tang PHEV powertrain/steering CAN DBC. | `data/rising/wp23_deep_hunt/byd-tang-dbc/` |
| **BYD** | BYD `0x22` Private PIDs (Java) | `https://github.com/zzy5156/ObdGauge` (pruned 20 MB `.ttf` fonts) | `7a3fddf` | `MIT` | 64 KB | Extracted `ObdClient.java` (34.8 KB) + `GaugeItem.java` (2.4 KB): BYD private UDS `0x22` PIDs (`220008`, `220009`, `221FFC` — SOC, pack voltage/current) + ELM327 init/scaling. | Chinese-community BYD DiLink/BMS `0x22` PID reference. | `data/rising/wp23_deep_hunt/byd-obdgauge-pids/` |
| **Hyundai / Kia** | E-GMP CAN-FD DBC (`Ioniq 5`) | `https://github.com/dragz/egmpdbc` | `b234d7e` | `unlicensed-public-github` | 144 KB | `ioniq5-2022.dbc`: **29 CAN messages, 93 signals** (E-GMP platform: Ioniq 5/6, EV6, GV60). | Clean E-GMP CAN-FD DBC supplement. | `data/hyundai/wp23_deep_hunt/egmpdbc/` |
| **Multi (RU: Hyundai/Kia, Toyota, Suzuki, Honda, GAZ/VAZ)** | RU/EN Multi-Brand UDS/KWP Scanner + ECU IDs + DTCs + Repair Hints | `https://github.com/AristarhUcolov/universal-diagnostic-tool` | `7dbcddf` | `AGPL-3.0` | 7.6 MB | `internal/vehicle/scan.go` (**72 unique `0x7xx` ECU addresses** across Hyundai/Kia, Toyota, VAG, etc.), `internal/repair/hints.json` (**3,310 lines, 208 KB** RU/EN DTC repair hints), 9 `.dtc` files (**3,068 lines** incl. `honda-moto.dtc`, `kawasaki.dtc`, `ru-kwp.dtc`, `gaz-mikas.dtc`, `sae*.dtc`), 7 ECU JSON defs (incl. **`suzuki-sds.json`**). | Russian/English ECU scan addressing, `suzuki-sds.json` ECU defs, and 3,310-line DTC repair hint table. | `data/hyundai/wp23_deep_hunt/universal-diagnostic-tool/` |
| **Toyota / Lexus** | Prius Gen 1–3 Hybrid DTCs + **INF Sub-Codes** + Confirmed On-Car Protocol | `https://github.com/alrighdee/BETSY` | `4e804da` | `MIT` | 16 MB | `docs/PROTOCOL.md` (**43.3 KB** confirmed on-car Toyota Gen 1/2/3 `7E2`/`7E3` HV battery & **INF detail sub-code** freeze-page protocol), `DtcMeaning.kt` (**53** human-written Toyota hybrid fault explanations + programmatic `P3011..P3030` block map), `generic_dtc.tsv` (**9,419 lines**), `nhw20_temperature_vectors.json` (83.3 KB), `tools/probe_ecus.py`. | **Toyota INF diagnostic sub-code protocol** (Techstream-level HV battery/inverter sub-code decoding) + Prius ECU probing. | `data/toyota/wp23_deep_hunt/BETSY/` |
| **Toyota** | TSS2 mmWave Radar CAN Protocol | `https://github.com/antiburen/toyota-tss2-mmwave-radar` (pruned 108 MB `.log.gz`/PCB) | `cf6b380` | `MIT` | 52 KB | Extracted `decodificador_radar.h` + `comun.py`, `camara.py`, `despertar.py`: **20+ Toyota TSS2 radar/camera CAN IDs** (`0x123`, `0x128`, `0x160`, `0x180`, `0x19F`, `0x210`, `0x22F`, `0x343`, `0x440`, `0x750`/`0x758`). | Toyota Safety Sense 2 (Corolla/RAV4/C-HR/Yaris) ADAS radar CAN reference. | `data/toyota/wp23_deep_hunt/toyota-tss2-radar-can/` |
| **Mazda** | 6th-Gen Mazda HS-CAN & MS-CAN DBCs | `https://github.com/berumiya/CAN_DBC_6thGenMazda` | `3f54198` | `CC-BY-4.0` | 2.9 MB | `MX5ND_6thGenMazda_HSCAN.dbc` (**148 msgs, 145 sigs**) + `MX5ND_6thGenMazda_MSCAN.dbc` (**35 msgs, 10 sigs**) = **183 CAN messages, 155 signals**. | Independent 6th-gen Mazda (MX-5 ND / Mazda 3 / CX-5) HS-CAN & MS-CAN DBCs. | `data/toyota/wp23_deep_hunt/CAN_DBC_6thGenMazda/` |
| **Mazda** | Mazda 3 UDS `0x22` PIDs (Torque CSV) | `https://gist.github.com/agronick/4d01cfe7f94dd41eeeb46f5e5dd204b8` | raw Gist | `unlicensed-public-gist` | 8 KB | `mazda3_uds_pids_gist.csv`: **51 Mazda 3 UDS `0x22` PIDs** (`7E0`, TCM, `0x221310`, `0x22F470`, etc.) with scaling formulas. | Additional Mazda 3 ECM/TCM UDS PIDs. | `data/toyota/wp23_deep_hunt/mazda3_uds_pids_gist.csv` |
| **Honda** | Civic FL5 (11th Gen) UDS/CAN Signal Reference (EN + ZH) | `https://github.com/Caldis/fl5-can-signals` | `7fa2f34` | `CC-BY-SA-4.0` | 964 KB | `data/signals.csv` (**111 decoded UDS DID/CAN signals**), `data/signals.json` (174 KB), `data/signals.zh-CN.json` (163 KB bilingual ZH), `signalsets/v3/default.json` (46 KB OBDb v3 format). | Modern 11th-gen Honda Civic (`FL5`) UDS DIDs with confidence levels & ZH/EN labels. | `data/honda/wp23_deep_hunt/fl5-can-signals/` |
| **Honda** | Accord (2003 & 2007) F-CAN Research DBC + CSV/JSON | `https://github.com/Small-ed1/accord-can-research` | `4d93966` | `unlicensed-public-github` (explicit no-license notice in `LICENSING.md`; local research only) | 1.6 MB | `dbc/accord_2003_research.dbc` (**6 msgs, 66 sigs**) + `dbc/accord_2007_research.dbc` (**10 msgs, 130 sigs**) = **16 CAN messages, 196 signals**, plus `accord_{2003,2007}_signals.csv` & JSON maps. | Verified Honda F-CAN DBCs + signal provenance tables. | `data/honda/wp23_deep_hunt/accord-can-research/` |

---

## 3. Multi-Language & Multi-Channel Dead-End Ledger (2026-12-26)

| Target / OEM | URL / Source | Channel | Status / Reason | Date |
|---|---|---|---|---|
| **Suzuki** | `https://github.com/AyemKaan/suzuki-passthru-pro` | GitHub (cloned, audited & **DELETED**) | **REJECTED (Proprietary License):** `LICENSE.md` §2 explicitly prohibits *"Copying, cloning, mirroring... Extracting protocol payloads, database mappings, or communication definitions for use in any competing, commercial, or third-party diagnostic software."* Respected immediately and deleted from disk. | 2026-12-26 |
| **Toyota / Lexus** | `https://github.com/CS92604/CUWEditor` | GitHub (cloned, audited & pruned) | **Hollow hit:** Static 8-page HTML marketing website (`sitemap.xml`, `.jpg`); zero code or DTC/calibration data. | 2026-12-26 |
| **Toyota** | `https://github.com/ilduganov/priidash` | GitHub (cloned, audited & pruned) | **No structured data:** C++ FLTK GUI source only; zero `.dbc`/`.csv`/`.json` or extractable PID/CAN tables. | 2026-12-26 |
| **Toyota** | `https://github.com/amir684/ESP32_OBD` | GitHub (cloned, audited & pruned) | **Minimal / image bloat:** 11 MB repo containing only 2 hardcoded PIDs (`2100FF`, `221F9A`) in an Arduino sketch. | 2026-12-26 |
| **Hyundai / Suzuki** | `https://github.com/navyansh1/CAR-OBD-Dashboard-AI` | GitHub (cloned, audited & pruned) | **Duplicate of local disk:** `hyundai_pids.json` (93 PIDs) is copied from `gdincu/HyundaiElantraCN7_OBD2_PIDs` (already at `data/hyundai/elantra-cn7-pids/`) and `suzuki_pids.json` (41 PIDs) is copied from `OBDb/Suzuki-Swift` (already at `data/global/obdb/Suzuki-Swift/`). | 2026-12-26 |
| **Hyundai / Kia** | `https://github.com/kjwamlex/Hyundai_Kia_ccNC_Emulator` | GitHub (cloned, audited & pruned) | **No diagnostic data:** QEMU ARM64 infotainment emulation build scripts only; zero CAN/UDS/coding tables. | 2026-12-26 |
| **Hyundai / Kia / Genesis** | Public Variant Coding / EOL (`CLU`, `ACU` `B1762`, `BCM`, `ABS`) byte maps (`KO`/`RU`/`EN`: `배리언트 코딩`, `кодирование`, Drive2.ru, GitHub) | GitHub / Forums / Web | **Dealer-server / VIN-gated proprietary:** Official ACU/CLU EOL variant codes are generated from VIN via closed Hyundai/Kia GDS-Smart / KDS dealer servers; public community coverage consists of commercial tools (`dap4cs`, `binunlock`) or per-car EEPROM/hex forum threads rather than open bulk CSV/JSON coding tables. (Local `gds4all` `<addfunction>` + `<actuationtestnode>` provides the best structured open routine corpus for 1989–2011 models.) | 2026-12-26 |
| **Chery (Exeed)** | `https://github.com/ddobrinskiy/exeed-rx-openpilot` | GitHub (cloned, audited & pruned) | **Hollow hit:** 10 planning/checklist `.md` files with `0` DBC/JSON/CSV data files and `0` CAN IDs (only 1 hex token in a Grok chat transcript). | 2026-12-26 |
| **Chery / Omoda / Jaecoo** | `OBDb/Chery-Omoda-5`, `OBDb/Omoda-5`, `OBDb/Omoda-E5`, `OBDb/Jaecoo-7`, `OBDb/Chery-Tiggo-4` | GitHub (`git ls-remote`) | **404 / Repository not found.** Local `data/rising/obdb/{Chery*,Omoda*,Jaecoo*}` repos exist but contain only 381-byte empty placeholder templates. | 2026-12-26 |
| **BYD** | `https://github.com/dfch/BydCanProtocol` | GitHub (cloned, audited & pruned) | **Off-topic (stationary ESS):** C++ protocol for stationary *BYD Battery-Box Premium LVS / JK-BMS* home storage inverters, not BYD automotive EVs. | 2026-12-26 |
| **BYD** | `OBDb/BYD-{Seal,Dolphin,Han,Tang,Song-Plus}` | GitHub (`git ls-remote`) | **404 / Repository not found** (existing OBDb BYD repos are already on disk at `data/rising/obdb/BYD-{Atto-3,Dolphin-Mini,Sealion-6}`). | 2026-12-26 |
| **Chery / MG / BYD / Geely** | `site:gitee.com` (`ZH`: `奇瑞`/`比亚迪`/`吉利`/`名爵`/`上汽` + `dbc`/`uds`/`故障码`) | Gitee | **No OEM diagnostic datasets:** Only generic DBC parsers (`dbcppp`, `dbc_Parse`), generic UDS/FBL bootloaders (`S32K144_FBL`, `can_uds_bootloader`), and CarPlay/steering-key head-unit apps (`DiPlay`, `QPlay`). | 2026-12-26 |
| **Togg T10X** | `OBDb/Togg-T10X`, GitHub (`togg`/`t10x` + `can`/`dbc`/`uds`/`pid`/`dtc`), `togg.com.tr` (`TR`/`EN`) | GitHub / Web / Official Portal | **Proprietary / Zero open diagnostic data:** Only unrelated Flutter companion/charging-map apps (`NuhcanATAR/togg`) exist on GitHub. Togg publishes only a web-based Digital Owner's Manual (`togg.com.tr`); CAN DBCs, UDS DIDs, pinouts, and DTC lists are closed to Togg Care authorized service. | 2026-12-26 |
| **All Target OEMs** | `site:gitlab.com` & `site:archive.org` | GitLab / Archive.org | **No new structured datasets:** Archive.org hosts only legacy scanned PDF factory service manuals (1980s–2000s Toyota/Hyundai/Suzuki) and owner handbooks; no modern Chery/BYD/MG/Togg diagnostic tables or DBCs. | 2026-12-26 |

---

## 4. WP23-B Ingestor Specifications & Post-Import Checklist

> **Guardrails:** All ingestors live under `tools/ingestors/` (Python stdlib only), write strictly to `data/openlaunch_unified.sqlite` (gitignored), preserve `source`, `license`, `confidence`, and `vehicle_verified: 0`, and **never** weaken `--mode real` or MCP read-only safety gates.

1. **Priority 1 — Extend `gds4all` Ingestor for Hyundai/Kia `routines` (Local Goldmine, 0 MB new download):**
   - Source: `data/hyundai/gds4all/decrypted_xef/*.xml` (2,975 `<systemtree>` files).
   - Extract **24,779 non-empty `<actuationtestnode>`** (`index`, `compid`, `<starttest>/<stoptest>/<endtest>` hex `request`/`response`) and **7,923 `<addfunction>`** (`fuctionindex`, `fuctiondesc`, `<step>` payloads) into `routines` (`brand: "hyundai"` / `"kia"` via `vehiclesdata_{HME,KME}.xml`, `safety_class: "routine_ref_only"`, `vehicle_verified: 0`).
   - Closes `hyundai` & `kia` `routines = 0` immediately.

2. **Priority 2 — Rising TR Brands Ingestor (`tools/ingestors/rising_wp23.py`):**
   - **Chery / Jaecoo:** Parse `data/rising/wp23_deep_hunt/Jaecoo-J7-2026-1.6T-Openpilot/dbc/jaecoo_j7_2026.dbc` (13 msgs, 74 signals) into `can_messages` (`brand: "chery"`, `model: "Jaecoo J7"`, `license: "unlicensed-public-github"`, `vehicle_verified: 0`).
   - **MG / SAIC:** Parse `data/rising/wp23_deep_hunt/MG4-EV-OBD-PID/extendedpids/*.csv` (387 PIDs, incl. 261 MG4 EV PIDs from `MG4-Mods` branch, `license: "Apache-2.0"`) into `dids_pids` (`brand: "mg"`); parse `data/rising/wp23_deep_hunt/mg-ev-charger-dbc/{MGV2LCharger,Charger_dbc}.dbc` (22 msgs, 11 sigs, `license: "GPL-3.0"`) into `can_messages` (`brand: "mg"`).
   - **BYD:** Parse `data/rising/wp23_deep_hunt/byd-h-sma-can/byd-h-sma.dbc` (15 msgs, 21 sigs, `GPL-3.0`) + `data/rising/wp23_deep_hunt/byd-tang-dbc/byd_tang_phev_2015.dbc` (2 msgs, 11 sigs, `MIT`) into `can_messages` (`brand: "byd"`); parse `220008`/`220009`/`221FFC` definitions from `data/rising/wp23_deep_hunt/byd-obdgauge-pids/{ObdClient,GaugeItem}.java` (`MIT`) into `dids_pids` (`brand: "byd"`).

3. **Priority 3 — Asian DBC / UDS / Hybrid INF Ingestor (`tools/ingestors/asian_wp23.py`):**
   - **Hyundai / Kia:** Parse `data/hyundai/wp23_deep_hunt/egmpdbc/ioniq5-2022.dbc` (29 msgs, 93 sigs) into `can_messages` (`brand: "hyundai"`).
   - **Multi-brand RU (`universal-diagnostic-tool`, `AGPL-3.0`):** Parse `internal/vehicle/scan.go` (72 `0x7xx` ECU IDs) + `internal/ecu/defs/suzuki-sds.json` into `ecus`, and `internal/dtc/data/{honda-moto,kawasaki,ru-kwp,gaz-mikas}.dtc` + `internal/repair/hints.json` (3,310 lines) into `dtcs`/`manuals` (`vehicle_verified: 0`).
   - **Toyota (`BETSY`, `MIT` + `toyota-tss2-radar-can`, `MIT`):** Index `BETSY/app/src/main/java/org/betsy/decode/DtcMeaning.kt` (53 Toyota hybrid DTC/INF explanations + `P3011..P3030`) into `dtcs` (`brand: "toyota"`), `BETSY/docs/PROTOCOL.md` into `manuals`, and `toyota-tss2-radar-can` CAN IDs into `can_messages`.
   - **Mazda (`CC-BY-4.0` + Gist):** Parse `CAN_DBC_6thGenMazda/MX5ND_6thGenMazda_{HSCAN,MSCAN}.dbc` (183 msgs, 155 sigs) into `can_messages` (`brand: "mazda"`) and `mazda3_uds_pids_gist.csv` (51 PIDs) into `dids_pids` (`brand: "mazda"`).
   - **Honda (`CC-BY-SA-4.0` + research DBC):** Parse `fl5-can-signals/data/signals.csv` (111 UDS/CAN signals) & `signalsets/v3/default.json` into `dids_pids` (`brand: "honda"`), and `accord-can-research/dbc/accord_{2003,2007}_research.dbc` (16 msgs, 196 sigs) into `can_messages` (`brand: "honda"`).

4. **Post-Import Verification Gates:**
   - Update `tools/data_inventory.py` / `tools/data_tags.json` for `data/{toyota,hyundai,rising,honda}/wp23_deep_hunt/`.
   - Run `python3 -B tools/data_inventory.py --strict` (`skipped=0`, `unaccounted=0`).
   - Rebuild & test SQLite via `python3 -B tools/build_unified_sqlite.py`, `python3 -B tools/test_unified_sqlite.py`, and `python3 -B tools/sync_data.py --strict` (`unaccounted_data_files == 0`).
   - Confirm via `git status` that zero `data/` blobs are staged or tracked.
