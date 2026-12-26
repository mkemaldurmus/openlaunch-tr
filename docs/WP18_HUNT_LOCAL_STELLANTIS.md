# WP18 — Local Data Goldmine Audit & Stellantis/Fiat TR Deep Hunt

> **Scope:** Exhaustive audit of already-local unlinked datasets under `data/` + fresh multi-language (IT/PL/DE/RU/TR/GitHub/Archive.org) hunt for NEW Fiat Egea/Tipo 356, Doblo 263, Fiorino 225, Linea 323 PROXI tables, Magneti Marelli `MJD6F3`/`MJD8F`/`MJD9DF` DID/DTC/routine dumps, and `EDC16C39`/`EDC17C49` diagnostic definitions.  
> **Verification & Safety:** All imported/community records remain `vehicle_verified: false` until confirmed on real hardware. All newly downloaded upstream repos reside strictly under gitignored `data/stellantis/fiat_tr/wp18_deep_hunt/`. Zero `.rs` files, `PLAN.md`, `AGENTS.md`, or git state were modified.

---

## 1. Local Unlinked Dataset Goldmine Audit (`data/`)

Baseline in `data/openlaunch_unified.sqlite` (214.67 MB, `sources=630`):
`dtcs=87,462` (40,596 distinct codes), `dids_pids=83,989`, `proxi_coding=3,627`, `ecus=4,890`, `seedkey_refs=2,828`, `routines=5,486`, `can_messages=3,102`, `manuals=127`, `translations=10,109`, `wmi=913`.

### 1.1 `data/stellantis/fiat_tr/suzuki-passthru-pro/` (Unlinked in Unified SQLite: `0` rows)
* **License:** `PROPRIETARY SOFTWARE LICENSE` (`LICENSE.md`, Ayem Kaan Yildirim, 2026) — **personal, local-only indexing only; NEVER commit or redistribute extracted headers**.
* **Read-Only vs. Active/Write Separation (CONFIRMED 100% CLEAN):**
  * **5 Read-Only Headers (Safe to index):**
    1. `suzuki_dtc.generated.h` (10,438,040 B, 539,021 lines):
       * `struct DbDtcDefinition { int id; const char* code; const char* tr; const char* en; };` → **18,246** rows (**8,236** distinct codes: 8,082 OBD/UDS `P/B/C/Uxxxx` + 154 OEM/KWP numeric).
       * `struct DbDtcLink { int variantId, dtcId; };` → **520,768** rows.
       * **Unified SQLite Delta:** `3,407` overlap, **4,829 brand-new codes** (`4,708` OBD/UDS-style), and **7,113 codes gaining NEW Turkish (`tr`) descriptions** (`8,220` Suzuki codes have TR text)!
    2. `suzuki_live.generated.h` (7,187,288 B, 205,166 lines):
       * `struct DbLiveSpec { int id, lid, offset, width; unsigned long mask; const char* label; const char* unit; int conversionCount; DbConversion ... };` → **6,332** specs (with TR labels, units, linear scaling).
       * `struct DbLiveLink { int variantId, paramId; };` → **188,596** links; `kDbSupportRules[]` → **10,227** rules.
    3. `suzuki_models.generated.h` (1,323,458 B):
       * `struct DbModelRecord { int id, baseId; const char* cid; const char* partNumber; const char* detail; };` → **1,633** records (JSON attributes in `detail`).
    4. `suzuki_identity.generated.h` (433,680 B):
       * `struct DbIdentityRecord { int baseId; int variantId; const char* cid; const char* name; const char* model; const char* attributes; const char* partNumber; ... };` → **4,053** ECU identities.
    5. `suzuki_computed.generated.h` (20,203 B):
       * `kDbComputedSpecs` (**71**), `kDbComputedFields` (**201**), `kDbComputedLinks` (**573**) — RPN formulas over `$DIDxxxx` for periodic/freeze-frame data.
  * **2 Write/Control Headers (EXCLUDE from read-only ingestion):**
    * `suzuki_active_tests.generated.h` (70,230 B): `kDbActiveTests` = **631** records (`0x30` I/O control hex payloads).
    * `suzuki_utilities.generated.h` (74,526 B): `kDbUtilities` = **570** records (`0x31`/`0x30`/`0x3B`/`0x04` calibration/reset scripts).
* **Fiat 1.3 MultiJet (`D13A`/`Z13DT`/`MJD`) & Fiat 1.9/2.0 JTDm (`D19AA`/`D20AA`) Overlap:**
  * `25` `D13A` lines in `suzuki_models.generated.h` (`30` model IDs across `baseIds = [41, 104, 106]`).
  * `33` strict Fiat-engine identities in `suzuki_identity.generated.h` — explicitly including `SUZUKI KWP ECM MAGNETI MARELLI D13A` (`baseId=106`, `33920-65M0`, `33920-84RA*`, `33920-72RL*`), `SIEMENS IMMO Z13DT` (`baseId=110`), and `BOSCH D19AA/D20AA` SX4 1.9/2.0 Diesel (`baseId=98`).
  * Across diesel/D13A-linked `baseIds` (`923` `variantIds`), links cover **2,789 unique DTC definitions** and **1,285 unique Live specs** (including `22` DPF live parameters).

### 1.2 `data/global/css-vehicle-can-dbc-files/` (Unlinked in Unified SQLite: `0` rows)
* **Total Files (excl. `.git`):** **2,458** (`.json`: 1,461, `.dbc`: 919, `.py`: 29, `.txt`: 16, `.yaml`: 15, `.md`: 13).
* **Structure & License Trees:**
  * `dist/vehicles/`: **806** vehicle JSON manifests across **66 makes** (`has_uds=652`, `has_obd2=662`, `has_can=264`).
    * Top makes: VW (60), Toyota (57), Ford (52), Hyundai (42), BMW (39), Chevrolet (39), Kia (39), Mercedes-Benz (34), Audi (33), Honda (30), Nissan (28), Lexus (23), Mazda (21), Peugeot (16), MG (15), Renault (15), Volvo (14), Jeep (13), Subaru (13), Skoda (11), Fiat (10).
    * **117** Stellantis/Suzuki/BYD/MG/Renault/Dacia vehicle JSONs (incl. `fiat-500`, `fiat-500e`, `fiat-500x`, `fiat-bravo`, `fiat-e-doblo`, `fiat-fastback`, `fiat-panda`, `fiat-qubo`, `alfa-romeo-giulia`, `alfa-romeo-mito`, `dacia-{dokker,duster,sandero,spring}`, `byd-atto-3`, `byd-sealion-6`, `citroen-e-c4-x`, `jeep-avenger`).
  * `dist/cc-by-sa-4.0/` (**CC-BY-SA-4.0**): **845** `.dbc` files + **646** UDS JSON files (`dist/cc-by-sa-4.0/uds/*/uds-requests.json`) containing **133,542 UDS requests** and **205,163 decoded signals**!
  * `dist/mit/` (**MIT**): **72** `.dbc` files (`contrib`, `model3dbc`, `opendbc`, `opendbc-boggyver`) + **6** UDS JSON files (**47** UDS requests, **507** signals).
  * `curated/ovms/` (9 YAML), `contrib/` (2 DBC, 2 YAML), `catalog/` (`obd2-names.yaml`, `obd2-pids.yaml`, `vehicles.yaml`).
* **Value:** Single biggest unlinked `dids_pids` + `can_messages` multiplier in `data/` (+133,589 UDS requests / +205,670 signals + 919 DBCs, cleanly separated by `MIT` vs `CC-BY-SA-4.0` license).

### 1.3 `data/global/provrb-obdium/` (Unlinked in Unified SQLite: `0` rows)
* `backend/data/code-descriptions.sqlite` (356 KB):
  * Schema: `CREATE TABLE "codes" (id VARCHAR(5) NOT NULL PRIMARY KEY, desc VARCHAR(128) NOT NULL)`.
  * Exact Count: **4,655** rows (`P: 2,423`, `B: 1,147`, `C: 487`, `U: 598`).
  * **Unified SQLite Overlap:** **4,655 / 4,655 (100.0%) already present** in `dtcs` → **`0` unique codes**! Low priority for DTC ingestion (skip or secondary cross-check only).
* `backend/data/model-pids.sqlite` (24.6 KB):
  * Schema: `vehicle_pids (model TEXT, pid TEXT UNIQUE, equation TEXT, unit TEXT, description TEXT)`.
  * Exact Count: **127** rows (all `model = 'GME'` — GM Europe / Opel `22xxxx` extended PIDs, e.g. `221101`, `221102`). **High value** for Opel/Vauxhall/Stellantis GME coverage!
* `backend/data/requests.json` (113 KB): **1,127** recorded OBD-II ELM327 request/response replay fixtures (great for simulator/regression tests, not production DB).
* `backend/data/vpic.sqlite.xz` (67.1 MB): NHTSA vPIC VIN decoder database (compressed; optional WMI enrichment).

### 1.4 `data/ev/` Datasets (7 Repositories)

| Local Path | Files / Size | Unified Status | Exact Diagnostic Payload | WP18 Action |
| :--- | ---: | :--- | :--- | :--- |
| `data/ev/ovms-vehicles/` | 676 / 76.1 MB | **Unlinked (`0`)** | **48** `vehicle_*` components under `OVMS.V3/components/`; **30** have active `VEHICLE_POLL_TYPE_*` UDS/OBD poll tables (**621** `poll_pid_t` struct entries, **3,190** poll refs). Top: `minise` (1,026), `bmwi3` (1,024), `renaultzoe_ph2` (334), `mgev` (329), `toyota_etnga` (68), `smarteq` (51), `hyundai_ioniq5` (41), `kianiroev` (33), `fiatedoblo` (18), `byd_atto3` (6). | **High Priority:** Parse C++ `poll_pid_t` tables into `dids_pids` (read-only). |
| `data/ev/evdash/` | 92 / 23.6 MB | **Unlinked (`0`)** | **10** `Car*.cpp` implementations (`CarBmwI3`, `CarHyundaiEgmp`, `CarHyundaiIoniq`, `CarHyundaiIoniqPHEV`, `CarKiaEV9`, `CarKiaEniro`, `CarPeugeotE208`, `CarRenaultZoe`, `CarVWID3`, `CarVWUpMii`) with **1,259** hex command strings and **498** `ATSH` headers (incl. Stellantis `CarPeugeotE208.cpp`: 85 cmds, 28 `ATSH`). | **High Priority:** Extract `ATSH` + `22xxxx`/`21xx` poll sequences into `dids_pids`. |
| `data/ev/mg-ev-obd-pid/` | 8 / 80 KB | **Partially linked (3/4 CSVs: 108 rows)** | 4 Torque CSVs (`MG ZS EV.csv` 131, `ZS_EV 104PIDS_Fixed.csv` 104 — **unlinked**, `MG5 EV.csv` 14, `Imperial` 9). Combined with `mgzsev-uk-torque-pids`: **68** unique `(Header, ModeAndPID)` pairs. | **Quick Win:** Index missing `extra/ZS_EV 104PIDS_Fixed.csv`. |
| `data/ev/mgzsev-uk-torque-pids/` | 4 / 26 KB | **Linked (2/2 CSVs: 55 rows)** | `Ver 3a.csv` (48 rows) + `Ver2a.csv` (36 rows). Already indexed in `sources`. | **Done** (no further work). |
| `data/ev/saic-python-client-ng/` | 65 / 280 KB | **Unlinked (`0`)** | MG iSMART **cloud HTTP/MQTT API** client (30 `.py` files). **0** OBD/CAN/UDS PIDs. | **Skip** (mark `reference` — out of scope for OBD/CAN). |
| `data/ev/byd-pid-list/` | 1 / 3.3 KB | **Unlinked (`0`)** | `README.md` Markdown table with **16** BYD Atto 3 / Dolphin UDS `22xxxx` BMS PIDs (`221FFC1` SoC, `220032` temp, `220008` voltage, `220009` current, `22016C..220173` cell modules) + `ATSH7E7`/`ATSH7E4` init strings. | **Quick Win:** Parse 16 BYD PIDs into `dids_pids`. |
| `data/ev/byd-dolphin-hacking/` | 192 / 11.9 MB | **Unlinked (`0`)** | Android head-unit APK/Java/protobuf reverse engineering (`DiCarServer`, `BydCarPropertyTest`, AVAS, OTA). Only 2 MCU probe text files; **0** OBD/UDS PID tables. | **Skip** (mark `reference` — Android IVI, not OBD/CAN). |

---

## 2. Fresh Multi-Language Stellantis / Fiat TR Deep Hunt (NEW Sources Only)

All searches excluded sources already documented in [FIAT_TR_DEEP_RESEARCH.md](file:///home/kemal/Desktop/openlaunch-tr/docs/FIAT_TR_DEEP_RESEARCH.md).

### 2.1 Newly Downloaded Public Repositories (`data/stellantis/fiat_tr/wp18_deep_hunt/`)

1. **`EtorS/bosch-edc16c39-cf5-kwp2000`** — **MIT License** (22 KB)  
   * **Local Path:** `data/stellantis/fiat_tr/wp18_deep_hunt/bosch-edc16c39-cf5-kwp2000/`
   * **Why It's Gold:** Verified KWP2000 (ISO 14230-4 K-Line, `ATSH8110F1`, `1081`) diagnostic protocol reference for **Bosch EDC16C39 CF5** (Alfa Romeo 159 / Fiat / FCA JTDm — same ECU family as Fiat Doblo/Bravo/Croma/Linea/Ducato):
     * `data/lids.json` (28.9 KB) + `data/lids.csv` (7.4 KB): **50** decoded Mode `0x21` single LIDs with exact byte count, type, endianness, formula, unit, and category.
     * `composite_blocks`: **5** fast-read multi-parameter blocks (`21F0`, etc.).
     * `data/positive-lids-inventory.csv` (7.1 KB): **179** positive-responding LIDs (engine OFF vs. engine ON matrix).
     * `docs/dtc-commands.md`: Live-verified KWP2000 DTC matrix — proves **`1800FF00`** (Read All DTCs) and **`14FF00`** (Clear All DTCs) work, while `1800FFFF` / `14FFFF` / `17FF00` return NRC `0x12`!
2. **`MamboloBolos/EDC16C39-Editor`** — **No license specified** (19 KB, local reference only)  
   * **Local Path:** `data/stellantis/fiat_tr/wp18_deep_hunt/EDC16C39-Editor/`
   * **Contents:** `definitions/edc16c39/0281015984/1037516790/maps.json` (18.7 KB) — unvalidated flash calibration map addresses for Alfa Giulietta 2.0 JTDm EDC16C39-5.5. Reference only (calibration BIN editor, not OBD/UDS diagnostic PIDs).

### 2.2 Verified Dead Ends & Negative Results (Do Not Re-Search)
* **Complete 0..235 PROXI byte tables for Egea/Tipo 356, Doblo 263, Fiorino 225, Linea 323:** Confirmed **0** new open GitHub repos (`fiat proxi` = 0, `fiat egea OR tipo 356 OR doblo 263 OR fiorino 225 OR linea 323` = 0). Commercial/closed web tools (`fcaproxitool.com`, MultiECUScan, AlfaOBD) and login-walled forums (`mhhauto.com`, `cartechnology.co.uk`, `fiat-tipo.eu`) hold the full byte dictionaries; public forum threads (`fiatforum.com`, `fiatforum.bg`, `forum-fiat-tipo.net`, `clubtipo.eu`) only repeat the 16 CarPlay/AA/Uconnect bytes already captured in `data/stellantis/fiat_tr/parsed/fiat_proxi_bytes_verified.json`.
* **Magneti Marelli `MJD6F3` / `MJD8F` / `MJD9DF` public DID/DTC/routine dumps (`.a2l`/`.odx`/`.json`/`.csv`):** **0** public GitHub/Gist/Archive.org diagnostic dumps found (GitHub `multijet` hits are particle physics/HEP repos). Real-world `MJD8F`/`MJD9DF` `0x22` & `0x31` definitions require either local `suzuki-passthru-pro` `D13A` cross-mapping (Euro 4/5 1.3 MultiJet overlap) or passive CANable Y-splitter capture against MultiECUScan/Delphi on a real vehicle.
* **Bosch `EDC17C49` / `EDC17C69` public ODX/A2L/DID dumps:** **0** public GitHub/Archive.org diagnostic dumps found (only commercial tuning/DPF-off sites and login-walled forums).
* **Archive.org:** Query `(fiat OR marelli) AND (tipo OR egea OR doblo OR fiorino OR linea OR MJD6F3 OR MJD8F OR EDC16C39)` returned 349 hits, all unrelated books/Thingiverse STLs/images (no new diagnostic manuals beyond the eLearn ISOs already logged in `FIAT_TR_DEEP_RESEARCH.md`).
* **GitHub Search API:** Unauthenticated rate limit (HTTP 403) reached after 6 queries; remaining targeted queries completed via `search_web`.

---

## 3. Top WP18 Integration Priorities (Exact Steps)

1. **P0 — `css-vehicle-can-dbc-files` Indexer (`tools/` → `openlaunch_unified.sqlite`):**
   * Parse `dist/cc-by-sa-4.0/uds/*/uds-requests.json` (**133,542** UDS requests / **205,163** signals, `license="CC-BY-SA-4.0"`) and `dist/mit/uds/*.json` (**47** requests / **507** signals, `license="MIT"`) into `dids_pids`.
   * Parse `dist/mit/**/*.dbc` (**72** DBCs) and `dist/cc-by-sa-4.0/**/*.dbc` (**845** DBCs) into `can_messages` (preserving per-tree license tags).
2. **P0 — `suzuki-passthru-pro` Read-Only Header Importer (Local-Only, Personal Use):**
   * Parse **ONLY** the 5 read-only headers (`suzuki_dtc.generated.h`, `suzuki_live.generated.h`, `suzuki_models.generated.h`, `suzuki_identity.generated.h`, `suzuki_computed.generated.h`) — explicitly skip `suzuki_active_tests.generated.h` and `suzuki_utilities.generated.h`.
   * Adds **4,829** new DTC codes, **7,113** new Turkish DTC descriptions (`title_tr`), **6,332** live specs, **4,053** ECU identities, and **71** computed specs — plus tag `baseId=106`/`98`/`110` (`D13A`/`D19AA`/`D20AA`/`Z13DT`) with Fiat MultiJet/JTDm cross-platform metadata (`license="proprietary_local_only"`, `vehicle_verified=0`).
3. **P1 — `bosch-edc16c39-cf5-kwp2000` (MIT) Importer:**
   * Ingest `data/lids.json` (**50** single Mode `0x21` LIDs + **5** composite blocks) and `data/positive-lids-inventory.csv` (**179** positive LIDs) into `dids_pids` for `fiat`/`alfa_romeo`/`lancia` (`Bosch EDC16C39 CF5`), and record the `1800FF00` / `14FF00` KWP2000 DTC command rule in `oem_stellantis` protocol notes.
4. **P1 — EV UDS/OBD Poll Extractors (`ovms-vehicles`, `evdash`, `byd-pid-list`, `mg-ev-obd-pid`):**
   * Extract **621** `poll_pid_t` structs from `ovms-vehicles` (30 active EVs incl. `fiatedoblo`, `bmwi3`, `renaultzoe_ph2`, `mgev`, `hyundai_ioniq5`, `byd_atto3`), `ATSH` + `22xxxx` commands from `evdash` (10 EVs incl. `CarPeugeotE208.cpp`), **16** BYD BMS PIDs from `byd-pid-list/README.md`, and the unlinked `mg-ev-obd-pid/extendedpids/extra/ZS_EV 104PIDS_Fixed.csv`.
5. **P2 — `provrb-obdium` Selective Import:**
   * Skip `code-descriptions.sqlite` (100% duplicate of `openlaunch_unified.sqlite`).
   * Import `model-pids.sqlite` (**127** `GME` Opel/GM Europe `22xxxx` PIDs) into `dids_pids`; mark `saic-python-client-ng` and `byd-dolphin-hacking` as `reference` in `data_inventory.py`.
