# OpenLaunch TR — Deep Research & Open Diagnostic Data Inventory

> **Worktree:** `/home/kemal/Desktop/wt-research` (`research/data-deep-hunt`)  
> **Shared Local Dataset Root:** `/home/kemal/Desktop/openlaunch-tr/data/` (gitignored; symlinked to `wt-research/data`)  
> **Status:** Final exhaustive open-web & repository collection pass completed (**86,705 non-`.git` files**, **~10 GB** total on disk across `data/`).  
> **Scope Note:** This document catalogs verified local datasets, remaining closed-source / paywalled / NDA gaps, and persistent public bookmarks for future updates. Main repo files (`PLAN.md`, `VEHICLE_COVERAGE.md`, Rust crates) were left untouched per coordinator pause directive.

---

## 1. Summary of Newly Collected & Verified Datasets (By Brand / Group)

### 1.1 Global / Multi-Brand Consolidated Datasets & Schemas (`data/global/`, `data/automotive9/`, `data/ev/`, `data/staged/`)
| Local Path | Upstream Source | Size | Verified Contents & Format | Notes / Quality |
| :--- | :--- | :--- | :--- | :--- |
| `data/global/erdesigns-delphi-obd` | `erdesigns-eu/Delphi-OBD` | 298 MB | **300 catalog JSONs** (`catalogs/INDEX.md`: 81 OEM catalogs, 75,442 brand-specific entries incl. 48 cars-and-trucks catalogs / 72,464 entries; 47 DTC catalogs / 12,864 DTCs; `vin/vds-rules.json` 29 MB; `ev-battery/*.json`; `dtc-iso-15031.json` 9,076 DTCs) | Open sources (OBDb CC BY-SA 4.0, python-OBD GPL-2.0, Wal33D MIT, vininfo BSD-3-Clause); `"verified": false` flag tracked honestly per entry. |
| `data/global/css-vehicle-can-dbc-files` | `CSS-Electronics/vehicle-can-dbc-files` | 144 MB | Curated OBDb/OVMS/PSA signalsets & DBC build adapters (`curated/ovms/*.yaml`, `vcdb/adapters/psa.py`, `dist/index.json`) | Cross-checked signal definitions & CANedge request configs. |
| `data/global/provrb-obdium` | `provrb/obdium` | 135 MB | Rust OBD diagnostic tool; `backend/data/code-descriptions.sqlite` (`codes` table = **4,655** rows), `requests.json` (113 KB), `vpic.sqlite.xz` (67 MB NHTSA vPIC) | Directly aligned with Rust parsing patterns. |
| `data/global/lucasveneno-dtc` | `lucasveneno/dtc` | 127 MB | `merged_total_v2.json` (**47,315** DTC records), `generic.json` (**9,228**), `manufacturer.json` (**4,886**), `dtc_database_extra.json`, `ext_scavenged_final.json`, raw PDFs | Superset aggregator of Wal33D, mytrile, and scavenged public DTC batches. |
| `data/global/sensei-caruspex` | `SenseiIssei/Caruspex` | 102 MB | Rust vehicle & DTC generator (`tools/dtc/extended.csv` 7,987 lines; `tools/dtc/brand_codes.csv` 6,511 lines; `dtc.json`, `catalog.json`) | Includes brand-partitioned Rust tables & extended DTC sets. |
| `data/global/wal33d-dtc-database` | `Wal33D/dtc-database` | 9.1 MB | `data/dtc_codes.db` (SQLite, 3.2 MB) + raw `data/source-data/{p_codes,u_codes,c_codes,other_codes,volkswagen_codes,ford_codes,...}.txt` | MIT license. |
| `data/automotive9` | `Automotive-9/dtc-codes` | 2.3 MB | Brand JSON files (`Volkswagen.json` 840K, `GM.json` 396K, `BMW.json` 304K, `Mitsubishi.json` 256K, `Ford.json` 212K, `Nissan.json` 212K, `Chrysler.json` 56K, `Honda.json` 32K, `Fiat.json` 16K, `AlfaRomeo.json` 4K) | Brand-specific P1xxx/U1xxx DTC definitions. |
| `data/global/meatpi-wican-fw` | `meatpiHQ/wican-fw` | 10 MB | `vehicle_profiles.json` (**90 vehicle profiles** covering BYD Atto 2/3/Dolphin/Seal/Seal U, MG5/Marvel/ZS, Dacia Spring, Fiat 600e, VW MEB/MQB/PQ, Hyundai/Kia ICE/EV, Toyota Corolla/RAV4/bZ4X, Renault 5/Scenic/Zoe, Peugeot e-208, Opel Mokka-e/Corsa/Astra) | JSON AT-init + PID + bit-expression formulas ready for ELM327 adapters. |
| `data/global/mytrile-obd-dtc`, `todrobbins-dtcdb`, `tumftm-uds-decoder`, `pyobd`, `rusefi-oem-docs`, `talking-with-cars`, `karlyamashita-can`, `knio-carhack`, `volvo-ddd`, `volvo-can`, `volvo-v50-can` | GitHub multi-brand repos | ~130 MB | Multi-brand DTCs (`mytrile`, `todrobbins`), Volvo CAN/PIDs (`volvo-ddd`, `VolvoCan`, `Volvo-V50-CAN-Info`), OEM CAN docs (`rusefi/OEM-Docs`), `TUMFTM/uds-decoder`, `talking-with-cars` (`vw-polo-r6.txt`, `toyota-yaris.md`, `fiat-500.txt`, `suzuki-swift-IV.txt`) | Covers secondary TR brands (Volvo, Suzuki, etc.). |
| `data/ev/dalathegreat-ev-canlogs`, `ovms-vehicles`, `evdash`, `battery-emulator`, `byd-pid-list`, `byd-dolphin-hacking`, `mg-ev-obd-pid`, `mgzsev-uk-torque-pids`, `saic-python-client-ng` | EV CAN logs, OVMS, evDash, BYD & MG communities | ~720 MB | Real `.asc`/`.csv`/`.trc` CAN captures (Kia EV6/Soul, Nissan Leaf, BYD Atto 3, Stellantis CMP/MCA), OVMS 52 vehicle C++ modules, evDash EV UDS decoders, BYD UDS PID lists (`BYD-PID-list`, `byd-dolphin-hacking`), MG ZS EV / MG4 `0x22` PIDs | Covers EVs sold in Turkey (BYD Atto 3/Dolphin/Seal, MG4/ZS EV, Opel Corsa-e/Mokka-e, Peugeot e-208, Renault Zoe/Megane E-Tech). |
| `data/staged/google_sheets` | Public CAN spreadsheets (`.xlsx` multi-tab unpacked) | 2.4 MB | `gm_gmlan_bible__*` (**31 tabs**), `nissan_can__*` (**11 tabs**), `mercedes_w203_can__*` (**7 tabs**), `ford_fiesta_mk7_can.csv` (2.0 MB), `volvo_p3_pids__*.csv` | Full multi-sheet extraction completed cleanly. |
| `data/*` (OBDb sweep) | `github.com/OBDb/*` | ~70 MB | **851 local OBDb vehicle repo directories** across VW, Audi, Seat, Skoda, Cupra, Porsche, BMW, Mercedes, Renault, Dacia, Stellantis, Ford, Mazda, Opel/GM, Hyundai, Kia, Toyota, Nissan, Honda, Mitsubishi, MG, Volvo, Suzuki | Case-variant duplicates cleaned (134 removed earlier). |

---

### 1.2 Renault / Dacia (`data/ddt4all` 3.5G + `data/renault` 31M)
* **`data/ddt4all`**: `5,674` ECU XML/JSON definitions + `projects.json` (Clio, Megane, Fluence, Symbol, Captur, Kadjar, Austral, Duster, Sandero, Logan, Express, Kangoo, Trafic, Master).
* **`data/renault/canze-plus`** (16 MB): `iboboc/CanZE` — includes **full Dacia Spring (`app/src/main/assets/Spring/`) ECU CSVs** (`AIRBAG`, `DCDC`, `EMM`, `EPS`, `ESP`, `EVC`, `LBC`, `LBC2`, `NAV`, `PEB`, `RADAR`, `RADIO`, `TCU`, `TDB`, `UCH`, `VSP`: `*_Dtcs.csv`, `*_Fields.csv`, `*_Tests.csv`).
* **`data/renault/renault-5-e-tech-obd`** (3.9 MB): `bchaintreuil/renault-5-e-tech-obd` — modern Renault 11-bit & 29-bit UDS DID/PID discovery & analysis scripts.
* **`data/renault/{pyren,pyren-obd2,pyclip,cansee,canze,k9k-pids}`**: GitLab `pyren` + `pyren-OBD2` + `pyclip` (DDT/CLIP parsers & macros: `megane2_scenic2`, `megane3_fluence`, `rlink2`, `qr25`), `k9k-pids` (1.5 dCi K9K extended PIDs), plus `renault_df_dtc_pcode_leverandco.json` (**61** extracted DF → DTC → P-code mappings).

---

### 1.3 Volkswagen Group — VW / Audi / Seat / Skoda / Cupra (`data/vag` 915M + `data/automotive9/Volkswagen.json`)
* **`data/vag/obdb`** (18 MB), **`data/vag/vw-flash`** (3.3 MB: `box_codes.csv`, `dtcs.csv`, `parameters_22.csv`), **`data/vag/vagdroid`** (3.4 MB), **`data/vag/ross-tech`** (1.5 MB: 1,096 VAG fault codes + 785 coding/procedure pages), **`data/vag/community_coding`** (CarScanner MQB/MLB-Evo/PQ26 guides + 50 MR-Fix VAG coding posts).
* **New additions:**
  * `data/vag/meb-ev-can` (`spot2000/Volkswagen-MEB-EV-CAN-parameters` — MEB UDS `0x22` PID CSV)
  * `data/vag/mqb-simos-logs` (`bri3d/MQBSimosLogVariables` — Simos MQB exported PIDs CSV)
  * `data/vag/parse-can-logs` (`VW CAN IDs Summary.md`, 6.3 MB)
  * `data/vag/vw-eup-obd-can-logs` (51 MB) + `vw_eup_carscanner.csv` + `goingelectric_eup_wiki.txt`
  * `data/vag/vw-gte-contactorbox` (14 MB), `mqb-steering-controller` (135 MB), `q8-flexray-dumps` (683 MB raw FlexRay captures)
  * `data/global/erdesigns-delphi-obd/catalogs/vw.json` (117 ECUs, 4,856 DIDs) + `dtc-vw.json` (669 DTCs)

---

### 1.4 Stellantis & Fiat — Fiat / Peugeot / Citroën / Opel (PSA) / Alfa Romeo / Jeep (`data/stellantis` 325M + `data/gm` 24M)
* **`data/stellantis/pypsadiag`** (56 MB): **`29` DTC JSON files** (`INJ.json`, `BMF.json`, `BSI2010_EV_legacy.json`, `VCU.json`, `ABRASR.json`, `BCM.json`, `BOITEVIT.json`, etc.), **`55` ECU UDS/KWP coding zone JSON files** (`BSI2010.json`, `CIROCCO.json`, `ESP90.json`, `ESPMK100_UDS.json`, `CMM_VD56.json`, `MED17_4_4.json`, `NAC.json`, `RCC.json`, `IVI.json`, `FMUX.json`, `SAC_AUTOLIV.json`), `simu/car.json`, plus **Turkish UI translations** (`PyPSADiag_translated_tr.qt.ts` 3.4 MB)!
* **`data/stellantis/psa-re`** (216 MB): `prototux/PSA-RE` (`AEE2004`, `AEE2010` CAN matrices, ECU fault tables, UDS seed-key/auth & immobilizer RE code).
* **`data/stellantis/arduino-psa-diag`** (3.5 MB, 382 `.md` PSA CAN docs), **`stellantis-config-messer`** (1.7 MB `zones.json`/`dtc.json`), **`esco-ev-obd-scanner`** (4.3 MB e-CMP Peugeot e-208/Opel Corsa-e/Mokka-e DIDs).
* **Fiat / Alfa:** `multiecuscan/supported_vehicles.json` (520 vehicles), `fiatmon` (20 MB Fiat 500L), `x290-body-can` (1.4 MB Ducato/Jumper/Boxer X290), `alfa-giulia-stelvio-pids` (6.1 MB), `alfix` (80 KB).
* **Opel / GM:** **`data/staged/google_sheets/gm_gmlan_bible__*`** (31 unpacked GMLAN tabs covering 11-bit/29-bit headers, arbitration IDs, climate, TPMS, steering controls), `astra-h-public` (17 MB), `car-can-message-db` (240 KB), `gocan` (276 KB), plus `erdesigns-delphi-obd/catalogs/{stellantis,gm}.json`.

---

### 1.5 BMW / MINI (`data/bmw` 3.0G)
* **`data/bmw/bmw-advanced-tools`** (2.5 GB): `3,638` `.prg`, `3,241` `.ipo`, `914` `.grp`, `127` `.dll`, plus `Translations.csv` and INPA/NCSExpert datasets.
* **`data/bmw/gtsulaia-bimmercode`** (24 MB): `data/data.json` (**9,876** BMW E/F/G hex fault codes w/ EN/RU/KA) + `data/codes.json` (**74** generic).
* **`data/bmw/bmw-unified-db`** (1.7 MB) + companion repos (`ediabasx-docs-sgbd` 330 MB, `ediabaslib` 159 MB, `bmw-f` 1.3 MB, `diesel-x5m` 428K, `bmw-coding` 288K, `bmw-pid-data` 540K B48 PIDs, `node-bmw-ref` 1.8 MB, `bmw-e65-canbus` 6.9 MB).
* **`data/bmw/ms42_can_wiki.txt`** (311 lines) & **`ms43_can_wiki.txt`** (389 lines) CAN bus docs (`0x316`, `0x329`, `0x338`, `0x545`).

---

### 1.6 Mercedes-Benz (`data/mercedes` 156M)
* **`data/mercedes/caesar-suite`** (9.9 MB — `Diogenes` + `Trafo` `.cbf` to JSON converter), **`mbseedkey`** (204 KB), **`open-vehicle-diag`** (2.8 MB), **`mercedes-hacking-docs`** (14 MB), **`mbux-port`** (84 MB incl. W204 BODY/CHASSIS/POWERTRAIN bus logs), **`w203-canbus`** (24 MB) + `mercedes_w203_can__*` (7 CSV tabs), **`7226ctrl`** (22 MB), **`mb-can-bus`** (132 KB), **`obdb`** (1.9 MB).

---

### 1.7 Ford / Mazda (`data/ford` 26M)
* **`data/ford/cyanlabs`** (`asbuilt_db.json` 55 modules, `asbuilt_blocks.json` 8,214 clean `7xx-xx-xx` blocks), **`asbuilt-explorer`** (8.1 MB SQLite + CRC), **`asbuilt-browser`** (572 KB), **`apim-asbuilt-decode`** (640 KB).
* **`data/staged/google_sheets/ford_fiesta_mk7_can.csv`** (2.0 MB), **`van-hack-transit`** (504 KB Transit 2020), **`fiesta-mk5-ms-can`** (504 KB), **`abraham-dbc`**, **`libretuner-mazda`** (6.2 MB), **`mazda-canbus`**, **`mazda3-canbus`**, **`obdb`** (4.7 MB), **`automotive9/Ford.json`** (212 KB).

---

### 1.8 Hyundai / Kia (`data/hyundai` 21M), Toyota (`data/toyota` 18M), Nissan (`data/nissan` 125M), Honda (`6.0M`), Mitsubishi (`2.4M`)
* **Hyundai/Kia:** `jejusoul-hkmc-evs` (8.6 MB, 60 CSVs), `elantra-cn7-pids` (340 KB ICE CN7 Torque & CarScanner PIDs), `ioniq5-torque-pids`, `hyundai-can`, `obdb` (9.8 MB), `Tiburon_SIMK4x.dbc` + `opengk_simk43_wiki.txt` (306 lines).
* **Toyota:** `gon7187-techstream` (144 MB incl. `docs/native-operations.json` 37.4 MB & `techstream.py` — note check if `.git`/graph files needed before packaging), `obdb` (14 MB), `yaris-xp90-repair` (2.3 MB), `gr-yaris/exportedPIDs.csv`, `prius-gen1-torque-pids`, `prius-gen2-torque-pids`, `kaikozlov_techstream.md` (372 KB), `toyotamanuals` (76 KB).
* **Nissan:** `howroyd-elevate` (119 MB), `obdb` (3.4 MB), `leaf-can-bus-messages` (1.5 MB), `nisprog` (380 KB), `leaf_obd_manual.txt`, `nissan_can__*` (11 CSV tabs).
* **Honda / Mitsubishi:** `honda-diagnostic-suite` (2.2 MB), `automotive9/{Honda,Mitsubishi}.json`, OBDb (`3.1 MB` Honda, `1.2 MB` Mitsubishi).

---

## 2. True Remaining Gaps (Closed-Source / Security-Gated / Absent Publicly)

Exhaustive web, GitHub, GitLab, Gitee, wiki, and forum searches confirm the following gaps do **not** have viable public/unencrypted open dumps and require either proprietary OEM tools, real-car CAN sniffing, or user-side commercial access:

1. **Chery (Tiggo 7/8 Pro, Omoda 5) & TOGG T10X:**
   - **Zero** public full DBC or proprietary UDS `0x22` / `0x31` DID/routine dumps exist on GitHub or Gitee. Modern Chery platforms use Security Gateway (SGW) locks; `Car Scanner ELM OBD2` has built-in Chery profiles inside its closed binary, and `erdesigns-delphi-obd` covers only BYD/Geely/GWM (not Chery/TOGG).
2. **Fiat Egea / Tipo (356), Fiorino (225), Linea (323), Doblo (263) PROXI & MJD8F/MJD9DF:**
   - Exact PROXI configuration byte-by-byte bitmasks for platform 356, MJD9DF injector/DPF routine parameters, and blue/yellow/grey adapter CAN routing tables remain closed inside **MultiECUScan** and **AlfaOBD** binaries (only partial forum posts and `fcaproxitool` hints exist publicly).
3. **Renault / Dacia Newest Generations (2020–2026 Clio V, Megane IV ph2, Austral, Rafale) & OEM CLIP `DFxxx` Full Bilingual Tables:**
   - `ddt4all` local DB stops at ~5,674 pre-2019/early-2020 ECUs. Newer Renault-Nissan CMF-B/CD platforms enforce **Security Gateway (SGW)** authentication (`16-pin` + `32-pin` bypass or token server). Only partial `DF → P` mappings (61 Quickshift + K9K/CanZE subsets) exist openly without extracting encrypted CLIP archives.
4. **Ford Focus Mk4 / Fiesta Mk8 / Puma / Courier As-Built & `FORScan` / `UCDS` Calibration XMLs:**
   - `CyanLabs` + `AsBuiltExplorer` cover SYNC/APIM and ~8,214 general blocks; complete FORScan model-year strategy `.bin`/`.xml` catalogs remain compiled/obfuscated inside FORScan/UCDS executables.
5. **Opel (Corsa D/E, Astra J/K, Insignia A/B) OP-COM Coding & GMLAN Service Routines:**
   - `gm_gmlan_bible` + `astra-h-public` cover passive CAN/display/climate frames cleanly, while full OP-COM variant coding index tables and security-access seed-key algos remain closed.
6. **PSA / VAG / Mercedes Factory Flashing & Protected Adaptation Maps (`ODX`/`FRF`/`CBF`/`SMR-D`/`SFD`/`MQB adpmap`):**
   - Factory `.cbf`/`.smr-d`/`.odx` binary packs require Xentry/Vediamo/DTS Monaco/ODIS installations; VAG **SFD / SFD2** protected adaptation channels and complete MQB `adpmap-*.csv` real-car VCDS scan dumps are only partially scattered across forum attachments (often login-walled like Ross-Tech verified-user threads or MHHAuto).
7. **RACeLOGIC VBOX DBCs (`vboxautomotive.co.uk`):**
   - Confirmed via HTML inspection: actual per-model `.dbc` downloads sit behind customer/login portal sub-links rather than direct public `.dbc` URLs on the landing page.

---

## 3. Bookmarks for Future Updates & Community Monitoring

* **Multi-brand Signalsets & Schemas:**
  * `https://github.com/OBDb` (`pelican.clutch.engineering/cars`)
  * `https://github.com/erdesigns-eu/Delphi-OBD`
  * `https://github.com/SenseiIssei/Caruspex`
  * `https://github.com/meatpiHQ/wican-fw` (`vehicle_profiles.json` — active BYD, MG, VW, Dacia, Stellantis PRs)
  * `https://github.com/CSS-Electronics/vehicle-can-dbc-files`
* **DTC Databases:**
  * `https://github.com/lucasveneno/dtc`
  * `https://github.com/foerbsnavi/OBDex`
  * `https://github.com/gtsulaia09/bimmercode` (BMW E/F/G hex DTCs)
* **OEM Deep-Dive Communities:**
  * Renault/Dacia: `https://github.com/bchaintreuil/renault-5-e-tech-obd`, `https://github.com/iboboc/CanZE`, `https://github.com/cedricp/ddt4all/discussions`
  * PSA/Stellantis: `https://github.com/Barracuda09/PyPSADiag`, `https://github.com/prototux/PSA-RE`, `https://github.com/EsaHub/EscoEvObdScanner`
  * BMW: `https://github.com/gediz/bmw-unified-db`, `https://www.ms4x.net/`
  * Mercedes: `https://github.com/jglim/CaesarSuite`, `https://github.com/Xplatforms/mbseedkey`
  * Toyota/Hyundai/EV: `https://github.com/gon7187/techstream`, `https://github.com/dalathegreat/Battery-Emulator`, `https://github.com/loryanstrant/BYD-PID-list`
  * Community CAN Logs & Wikis: `https://github.com/iDoka/awesome-automotive-can-id`, `https://opengk.org/`, `https://www.goingelectric.de/wiki/Liste-der-OBD2-Codes/`

---

## 4. Recommended Ingestion Order When Ready to Update `PLAN.md`

1. **`erdesigns-delphi-obd/catalogs/*.json` + `vin/wmi.json` + `vds-rules.json`** -> unified SKU/ECU/DID + Turkish WMI enrichment (cross-filter `"verified": false` / tag confidence).
2. **`pypsadiag/{data/dtc,json/*.json,i18n/PyPSADiag_translated_tr.qt.ts}`** -> direct Turkish-localized Peugeot/Citroën/DS/Opel PSA fault + coding zone ingestion.
3. **`gtsulaia-bimmercode/data/data.json` (9,876 hex DTCs) + `bmw-unified-db` + `ms42/ms43`** -> fill BMW E/F/G hex DTC gap cleanly.
4. **`meatpi-wican-fw/vehicle_profiles.json` (90 vehicles) + `evdash` + `byd-pid-list` + `mg-ev-obd-pid`** -> immediate BYD / MG / Dacia Spring (`canze-plus/Spring`) / Stellantis e-CMP live UDS PID support.
5. **`lucasveneno-dtc/merged_total_v2.json` (47,315 DTCs) + `automotive9/*.json` + `sensei-caruspex/tools/dtc/*.csv`** -> deduplicated P1/B1/C1/U1 manufacturer DTC expansion beyond OBDex.
6. **`google_sheets/*.csv` (`gm_gmlan_bible` 31 tabs, `ford_fiesta_mk7_can.csv`, `mercedes_w203_can`, `nissan_can`) + `leverandco` DF-codes + `elantra-cn7-pids`**.
