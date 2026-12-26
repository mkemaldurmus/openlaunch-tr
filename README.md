# OpenLaunch-TR

**An open, std-first Rust diagnostic platform for multi-brand vehicles — simulator-first, safety-gated, built toward the feature set of professional scan tools such as the Launch X-431 PAD9 LINK.** Core uses a controlled, locked set of high-impact crates (`rusqlite`, `serialport`, `aes`/`cmac`/`sha2`, dev `proptest`).

> Personal, non-commercial project. The simulator, protocols and data importers are broad and tested; real-vehicle hardware validation is still pending. This README is the guided tour: what exists today, which vehicles are covered, how it is designed and where it is going.

**English** · [Türkçe özet / Turkish version](README.tr.md) · [Full feature reference](docs/README_DETAILED.md) · [Living plan](PLAN.md) · [Vehicle coverage](VEHICLE_COVERAGE.md)

---

## 1. Current state at a glance

> Visual overview, not an official score. Official tracked status: [PLAN.md](PLAN.md) · per-vehicle percentages: [VEHICLE_COVERAGE.md](VEHICLE_COVERAGE.md).

```text
Core diagnostics on simulator     ████████████████████░  ✅ broad — 10 brand packs, UDS/KWP/OBD
Protocols & transports            ██████████████████░░░  ✅ code + sim/fake-ELM/fake-DLL tests
                                                          🔴 real vehicle/adapter runs pending
Workshop functions & actuation    █████████████████░░░░  ✅ 21 guided + 10 actuators + battery test
Data importers & analysis         ██████████████████░░░  ✅ ddt4all/OBDb/OBDex/ODX/.lbl/.x431/DBC
CLI · REPL · Web GUI · MCP        ████████████████░░░░░  ✅ web GUI + live chart + read-only MCP
OEM vehicle/model depth           ██████████████░░░░░░░░  🟡 Renault/Dacia Tier A 23/23 sim-verified;
                                                          VW 36, Stellantis 50, GM 30, Hyundai/Kia 37, Toyota/Lexus 28, Mercedes/Smart 22, BMW/MINI 28, Honda/Acura 26, Mitsubishi 18, Nissan/Infiniti 47, Lada 19,
                                                          global 49, rising 46, EV 11, Ford/Mazda 22; next: ECU/ODX deep data
Real hardware validation          ░░░░░░░░░░░░░░░░░░░░░  🔴 no real vehicle/ELM/J2534/KKL run yet
Native tablet/desktop UI          ░░░░░░░░░░░░░░░░░░░░░  ⬜ deferred — web GUI is the front end
```

**What is proven right now:** everything that can run against the in-memory simulator, synthetic fixtures, fake ELM/J2534 transports and offline tests.
**What is not proven yet:** real cars, real ELM327/STN adapters, real J2534 DLLs, real KKL serial K-line, and native UI.

---

## 2. Quick start (no hardware required)

Requirements: Rust toolchain, Linux or Windows. Core uses a controlled, locked set of crates (`rusqlite`, `serialport`, `aes`/`cmac`/`sha2`, dev-only `proptest`); `Cargo.lock` is committed and `--offline --locked` works once dependencies are cached.

```sh
cargo build --workspace --release --offline --locked

export PATH="$HOME/.cargo/bin:$PATH"
./target/release/openlaunch-cli brands
./target/release/openlaunch-cli health renault
./target/release/openlaunch-cli read-dtc renault 0
./target/release/openlaunch-cli obd-live renault 0C,05,42 3
./target/release/openlaunch-cli dtc-code P0301
./target/release/openlaunch-cli automotive9 data/automotive9 P1172 Fiat
./target/release/openlaunch-cli oem-stats data/ddt4all
./target/release/openlaunch-cli oem-search data/ddt4all dpf --kind request --limit 5
./target/release/openlaunch-cli oem-vehicle data/ddt4all X52 10
./target/release/openlaunch-cli brands --oem-dir data/ddt4all
./target/release/openlaunch-cli oem-renault data/ddt4all all data/renault   # Tier A sim verification + external data
./target/release/openlaunch-cli oem-vag data/vag                           # VW Group catalog + .lbl/DBC scan
./target/release/openlaunch-cli oem-ford data/ford                         # Ford/Mazda catalog + DBC/OBDb/Caruspex/DTC scan
./target/release/openlaunch-cli oem-stellantis data/stellantis             # Fiat/Stellantis 50-model catalog + scan
./target/release/openlaunch-cli oem-gm data/gm                             # GM/Opel 30-model catalog + scan
./target/release/openlaunch-cli oem-hyundai data/hyundai                   # Hyundai/Kia/Genesis 37-model catalog + scan
./target/release/openlaunch-cli oem-toyota data/toyota                     # Toyota/Lexus/Daihatsu 28-model catalog + scan
./target/release/openlaunch-cli oem-mercedes data/ddt4all all data/mercedes # Mercedes/Smart/Maybach 22-model catalog + sim verification
./target/release/openlaunch-cli oem-bmw data/bmw                     # BMW/MINI/Rolls-Royce 28-model catalog + scan
./target/release/openlaunch-cli oem-honda data/honda                 # Honda/Acura 26-model catalog + scan
./target/release/openlaunch-cli oem-mitsubishi data/mitsubishi       # Mitsubishi 18-model catalog + scan
./target/release/openlaunch-cli oem-nissan data/ddt4all all data/nissan # Nissan/Infiniti/Datsun 47-model catalog + 22-project sim verification
./target/release/openlaunch-cli oem-lada data/ddt4all all data/lada       # Lada/VAZ 19-model catalog + 5-project sim verification
./target/release/openlaunch-cli oem-global data/global                     # Global established brands (Subaru/Suzuki/Volvo/Polestar/JLR/Tesla) 49-model catalog
./target/release/openlaunch-cli oem-rising data/rising                     # Rising brands (BYD/MG/Chery/Geely/GWM/Hongqi/Rivian) 46-model catalog
./target/release/openlaunch-cli oem-ev data/ev                             # EV special (Tata Nexon EV / Renault Zoe / Nissan Leaf) 11-model catalog + battery signals
./target/release/openlaunch-cli delphi data/global/erdesigns-delphi-obd/catalogs summary    # WP9 Delphi catalogs/VIN-WMI (verified:false preserved)
./target/release/openlaunch-cli dtc-bulk data/global lookup P0100                          # WP9 bulk DTC index (94,577 raw -> 28,492 deduped)
./target/release/openlaunch-cli wican data/global/meatpi-wican-fw/vehicle_profiles.json summary
./target/release/openlaunch-cli pypsadiag data/stellantis/pypsadiag summary                # PyPSADiag DTC/ECU JSON + TR translations
./target/release/openlaunch-cli bmw-extra data bimmercode 102613                           # BimmerCode + MS4x + Mercedes W203/W204
./target/release/openlaunch-cli renault-wp9 data/renault spring                            # Spring/K9K/R5 PIDs + DF/P-code map
./target/release/openlaunch-cli community-sheets data gmlan CHIME                          # GMLAN/Ford/Nissan + PID sheets
./target/release/openlaunch-cli auto --no-session-log                                      # WP13 brand-less Auto-VIN: 11/29-bit 500k -> 250k/K-Line + WMI/VDS/ECU list
./target/release/openlaunch-cli --mode real --session-dir sessions read-vin renault 0       # WP13 real-mode black box -> sessions/<date>_<vin>.jsonl + .candump
./target/release/openlaunch-cli clear-dtc renault 0 --allow-clear-dtc --backup-dir backups  # RealClearDtc: mandatory pre-clear JSON backup, only DTC clear
./target/release/openlaunch-cli write-did renault 0 F199 00112233445566778899AABBCCDDEEFF --allow-write --backup-dir backups  # RealWrite: backup guard + >=11.8V & 0 RPM KOEO preflight
./target/release/openlaunch-cli unified data/openlaunch_unified.sqlite search P0100 5      # WP12 rusqlite FTS5 unified search (vehicle_verified:false)
./target/release/openlaunch-cli search P0100 --brand bmw --kind dtc --limit 5               # WP18-B single-source unified search (all local corpora)
./target/release/openlaunch-cli data-status                                                 # dataset_ledger 240/240 + 2 ms stale-data freshness check
./target/release/openlaunch-cli data-sync --strict                                          # rebuild SQLite + dataset_ledger (tools/sync_data.py)
./target/release/openlaunch-cli ports                                                        # WP12 serial/USB diagnostic ports (VID/PID)
./target/release/openlaunch-cli doctor fiat                                                  # WP12 adapter + SGW/SFD + Turkish cable guide
./target/release/openlaunch-cli write-did renault 0 F199 00112233445566778899AABBCCDDEEFF --backup-dir backups   # mandatory read-before-write backup
./target/release/openlaunch-cli rollback backups/<backup>.json                               # restore old DID (needs sim or --allow-write)
./target/release/openlaunch-cli fiat-tr data/stellantis/fiat_tr summary                     # WP10 Fiat TR UDS/PROXI/Ducato/Marelli
./target/release/openlaunch-cli seedkey-db data/staged/seedkey_and_routines summary         # UnlockECU/PSA/Beemuu (vehicle_verified:false)
./target/release/openlaunch-cli manuals-kb data/staged/manuals_pipeline summary             # EDC16/PQ25/diag reports/SSP
./target/release/openlaunch-cli mqb-extra data/staged/seedkey_and_routines summary          # MDF_VW + J533 DTC + KW1281 refs
./target/release/openlaunch-cli --version                                                  # WP15 version banner
./target/release/openlaunch-cli status                                                     # read-only env/data/db/ports self-check
./target/release/openlaunch-cli sessions list                                              # private per-user session logs (0700/0600)
./target/release/openlaunch-cli identify renault --ecu-dir data/ddt4all                    # recursive ddt4all/PSA ECU index (WP17)
./target/release/openlaunch-cli health fiat --auto9 data/automotive9                       # local DTC merge + resolver-enriched health JSON/HTML
python3 tools/import_psa_re.py                                                            # PSA-RE YAML -> gitignored data/ JSON (Apache-2.0)
python3 tools/import_psa_re_buses.py                                                      # PSA-RE buses/topology YAML -> gitignored data/ JSON (Apache-2.0)
python3 tools/data_inventory.py --selftest                                                 # read-only data/ inventory selftest
python3 tools/data_inventory.py --strict                                                   # full label-ledger scan (0 skipped / 0 unaccounted; ~1 min)
python3 tools/bench_check.py selftest                                                      # WP16 bench harness selftest (hardware still BLOCKED)
./target/release/openlaunch-slice                                                          # WP16 Clio IV X98 EMS3140 simulation slice (vehicle_verified:false)
python3 tools/manuals_fetch.py                                                             # public official TR owner's manuals -> gitignored data/ (reference only)
python3 tools/ocr_schematics.py                                                            # OCR local image-only diagnostic schematics into data/
./target/release/openlaunch-cli manuals-kb data/staged/manuals_pipeline turkey-public Togg  # public TR manual index/filter
./target/release/openlaunch-cli caruspex data summary                                       # Caruspex ECU CSV catalog (65 files)
./target/release/openlaunch-cli caruspex-tools data summary                                # Caruspex scopes/unconfirmed/variants CSV tables
./target/release/openlaunch-cli psa-re data/stellantis/psa-re-parsed summary               # PSA-RE ECU metadata (486 ECUs)
./target/release/openlaunch-cli psa-re-diag data/stellantis/psa-re-parsed summary          # PSA-RE DID/LID/routine/ioctl catalog (20,513 records)
./target/release/openlaunch-cli psa-re-buses data/stellantis/psa-re-parsed summary         # PSA-RE buses/topology catalog (2,943 frames / 675 nodes)
python3 tools/fetch_subaru_dit.py                                                          # selective GPL-3.0 Subaru DIT logger/CAN import -> data/global/subaru-dit-defs
./target/release/openlaunch-cli subaru-dit data summary                                    # Subaru DIT logger/DBC summary (5 profiles, 1,216 DTCs, 3 DBC)
./target/release/openlaunch-cli odx-vehicle data/vag/odx/VI_VW36X_001001.odx               # ODX VEHICLE-INFO-SPEC parser (components/pins/logical links)
python3 tools/sync_data.py --strict && python3 tools/test_unified_sqlite.py                # WP18-B unified SQLite/FTS5 (1.17 GiB, 965,827 rows, 240/240 ledger, 307 checks)
data/test_tools/.venv/bin/python tools/run_cross_tests.py                                 # WP11 independent cross pipeline (80 PASS / 0 FAIL / 7 SKIP incl. J2534 mock C)
python3 tools/replay_ecu.py --selftest                                                    # WP11 replay parser selftest
./target/release/openlaunch-cli web 127.0.0.1:8080   # open http://127.0.0.1:8080/
```

Launcher (keeps the terminal window open):

```sh
./openlaunch.sh          # web GUI
./openlaunch.sh brands   # any CLI command
```

Run the test suite offline:

```sh
cargo test --workspace --offline --locked
```

---

## 3. Which cars do we cover today?

There are **three layers** — don't confuse the built-in simulator packs (testing the whole stack) with imported OEM vehicle data (real-world content depth).

### 3.1 Built-in simulator brand packs — 10 brands × 8–9 ECUs (works today)

| Brand pack | ECU count | Example model families* | What is simulated |
| :--- | :---: | :--- | :--- |
| **Renault / Dacia** | 9 | Clio, Megane, Captur, Kadjar, Duster, Logan/Sandero | engine, ABS, body/UCH, gearbox, SRS, cluster, EPS, HVAC, parking |
| **Fiat / Stellantis** | 9 | Egea/Tipo, Panda, 500, Doblo, Alfa Giulietta | engine, ABS, BCM, gearbox, SRS, cluster, EPS, HVAC, parking |
| **Ford** | 9 | Focus, Fiesta, Kuga, Puma, Transit | PCM, ABS, BCM, transmission, SRS, cluster, EPS, HVAC, parking |
| **VAG (VW/Audi/Seat/Skoda)** | 8 | Golf, Passat, Polo, Octavia, A3, Leon | engine, gearbox, ABS, SRS, cluster, EPS, HVAC, parking |
| **Hyundai** | 9 | i20, i30, Tucson, Santa Fe, Kona | engine, ABS, body, gearbox, SRS, cluster, EPS, HVAC, parking |
| **Kia** | 9 | Ceed, Sportage, Sorento, Stonic | engine, ABS, body, gearbox, SRS, cluster, EPS, HVAC, parking |
| **Toyota** | 9 | Corolla, Yaris, C-HR, RAV4 | engine, ABS, body, gearbox, SRS, cluster, EPS, HVAC, parking |
| **Opel** | 9 | Astra, Corsa, Insignia, Mokka | engine, ABS, body, gearbox, SRS, cluster, EPS, HVAC, parking |
| **BMW / MINI** | 9 | 3/5 Series, X1/X3, MINI | DME, DSC, CAS, EGS, SRS, KOMBI, EPS, HVAC, PDC |
| **Mercedes-Benz** | 9 | A/C/E/S class, GLC/GLE, Sprinter/Vito | ME, ESP, SAM, gearbox, SRS, cluster, EPS, HVAC, parking |

\* Model names show the market segment each pack represents; the packs are generic 8–9 ECU topologies with session/security gating, writable DID `F199`, simulated routines and live signals. They are not yet model-specific OEM databases.

### 3.2 Imported OEM vehicle projects — 179 real vehicles in local ddt4all data

The local `data/ddt4all/` database (5.674 ECU definition JSONs, ~4.14 million requests, 58.733 identification records) already contains:

| Group | Models | ECU file match* | Average completion** |
| :--- | ---: | ---: | ---: |
| **Renault Group** (Renault, Alpine, RSM, Mobilize) | 132 | 121/132 | 92.1% |
| **Dacia** | 17 | 14/17 | 88.8% |
| **Nissan** | 20 | 20/20 | 85.0% |
| **Mercedes-Benz / Daimler / Smart** | 6 | 6/6 | 95.0% |
| **Lada** | 4 | 4/4 | 85.0% |
| **Total real vehicles** | **179** | **165/179 (92.2%)** | **90.9%** |

\* `db.json` project manifest (5,673 entries mapping ECU files → project codes) + filename token fallback (`X79PH2` → `X79`, PH fallback for `X82PH3`→`x82`). \** Completion rubric: inventory+topology 20 · ECU file 25 · brand pack 10 · OEM catalog/search 15 (WP3 done) · OEM DTC resolver 15 (WP2 done) · guided/sim test 10 (linked ECU files, WP3) · real-vehicle validation 5 (0% for every model → 95% ceiling without hardware).

**WP3 OEM engine (done):** `oem-stats data/ddt4all` indexes 185 project keys (179 real vehicles + 5 training + `All`), **5,673 ECU files** (3.69 GB, 0 skipped) plus the `db.json` manifest (5,673 entries), 4,137,982 requests, 9,953,323 data definitions, 93,892 routines, 58,733 auto-idents; links **165/179 vehicles** to ECU files (Renault Group 121, Dacia 14, Nissan 20, Daimler 6, Lada 4; remaining 14 are new/EV projects) and extracts guided OEM routines for linked ECUs. Cache: 7.5 MB `.oem-index.cache.json` (first build ~33 s, cached commands ~1.1 s, `--no-oem-cache` / MCP never write). `brands --oem-dir`, `identify --oem-dir` (part-number/auto-ident matching), `health --oem-dir` (JSON + HTML OEM section) and `oem-search`/`oem-vehicle` are wired through the CLI, web API and read-only MCP.

Plus 5 training/test projects (`Contrôle`, `DDT-Training`). Full per-vehicle list with project codes, CAN/DoIP ID counts, years, Tier and next actions: **[VEHICLE_COVERAGE.md](VEHICLE_COVERAGE.md)**.

**WP4 brand depth (started 2026-12-24):**
- **Renault / Dacia / Alpine / RSM / Mobilize (priority #1):** `oem-renault data/ddt4all all data/renault` reports **23/23 Tier A model families verified in the imported-ECU simulator** (one live `0x22` read + one `0x31` routine each, `ImportedTransport`); 149 projects mapped to 78 model entries (23 Tier A + 55 Tier B, 135/149 linked to ECU files). Local external data (`data/renault/`, ~1.0 MB): OBDb 6 repos (ZOE 215 commands/367 signals/190 converted; Clio 746/1,238/655; Megane E-Tech 22/34/12; Kadjar 1/1/1), CanZE 4 vehicles (82 ECUs, 1,065 fields, 3,456 DTCs; `oem-renault dtc <code>`), Caruspex 4 CSV (MIT/CC BY-SA notes). Remaining: 14 new/EV projects (`BLOCKED-USER-SEARCH`) and Renault/Dacia ICE OEM DTC dictionaries — see **[docs/gaps_renault.md](docs/gaps_renault.md)**.
- **Volkswagen Group (priority #2):** `oem-vag data/vag` scans **36 model families** (28 Tier A + 8 Tier B, 6 brands), **521 VCDS `.lbl` files** (521 parsed, 7,990 blocks), **7 DBC files** (618 messages / 7,274 signals), 6 Caruspex files and 3 VW DTC sources; Automotive-9 `Volkswagen` **9,137 DTC** lookup wired (`oem-vag data/vag dtc P0301 data/automotive9`). Shared parsers improved: `dbc.rs` now skips `BO_TX_BU_`/`SG_MUL_VAL_`, `lbl.rs` reads CP1252 labels lossily. ECU JSON/ODX/PDX definitions are still missing (`BLOCKED-USER-SEARCH`) — see **[docs/gaps_vag.md](docs/gaps_vag.md)**.
- **Fiat / Stellantis (priority #3):** `oem-stellantis data/stellantis` scans **50 model families** (30 Tier A + 20 Tier B; 13 brands: Fiat, Alfa Romeo, Lancia, Jeep, Chrysler, Dodge, RAM, Maserati, Peugeot, Citroën, DS, Opel, Vauxhall), **9 DBC files** (273 messages / 1,200 signals), **111 OBDb repos** (16,774 commands / 28,581 signals), 12 Caruspex files and 37 DTC JSON sources (incl. PyPSADiag PSA DTC/ECU exports, Pacifica, Esco e-CMP); Automotive-9 `Fiat` 246 / `AlfaRomeo` 29 / `Chrysler` 665 / `GM` (Opel) 5,323 DTC lookup wired (`oem-stellantis data/stellantis dtc P1172 data/automotive9` → 4 manufacturers); local data 555 files / 14.4 MiB; PSA seed-key table already in core; **PyPSADiag PSA ECU JSON parser wired**: `oem-stellantis data/stellantis psa-ecu` → 53 parsed (54 JSON incl. supporting DTCFailureType), 1,073 zones, 3,687 fields, 81 valid keys, protocols uds 43 / kwp_hab 9 / kwp_is 1. No ddt4all ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_stellantis.md](docs/gaps_stellantis.md)**.
- **EV special (priority #14: Tata Nexon EV, Renault Zoe, Nissan Leaf):** `oem-ev data/ev` scans **11 model families** (5 Tier A + 6 Tier B; Tata 4, Renault 3, Nissan 4: Nexon EV, Nexon EV Max, Tiago EV, Punch EV; Zoe Ph1/Ph2/E-Tech; Leaf ZE0/ZE1/40 kWh/62 kWh), **6 DBC files** (181 messages / 1,147 signals), **3 OBDb signalsets** (345 commands / 676 signals, **428 battery/SOH signals**), 14 Caruspex files, **2 PID CSV files** (29 rows) and 8 DTC JSON sources in **local data 90 files / 2.83 MiB**; local `data/obdb/nissan-leaf.json` matches OBDb Nissan-Leaf (130 commands / 309 signals; 149 battery-keyword signals). Automotive-9 `Nissan` **3,409 DTC** lookup wired (`oem-ev data/ev dtc P0300 data/automotive9` → Nissan "Random/Multiple Cylinder Misfire Detected"; Tata/Renault absent). No ECU JSON/ODX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_ev.md](docs/gaps_ev.md)**.
- **Rising brands (priority #15b: BYD, MG, Chery, Geely, GWM, Hongqi, Rivian):** `oem-rising data/rising` scans **46 model families** (26 Tier A + 20 Tier B; BYD 8, MG 7, Chery 8, Geely 7, GWM 7, Hongqi 5, Rivian 4), **7 DBC files** (163 messages / 1,064 signals; 7/7 parse), **34 OBDb repos** (1,674 commands / 2,596 signals), 18 Caruspex files and 2 DTC JSON sources (Battery-Emulator BYD 934 + MG 150 records) in **local data 198 files / 2.77 MiB**; Automotive-9 has no dictionary for these brands yet (`oem-rising ... dtc` returns 0 until added; `rising_dtc_lookup` wired). No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_rising.md](docs/gaps_rising.md)**.
- **Global established brands (priority #15a: Subaru, Suzuki, Volvo/Polestar, Land Rover/Jaguar, Tesla):** `oem-global data/global` scans **49 model families** (37 Tier A + 12 Tier B; Subaru 10, Suzuki 10, Volvo 8, Polestar 3, Land Rover 8, Jaguar 5, Tesla 5), **25 DBC files** (1,672 messages / 37,603 signals; 25/25 parse), **72 OBDb repos** (7,192 commands / 10,540 signals), 29 Caruspex files and 10 DTC JSON sources in **local data 372 files / 9.53 MiB**; Automotive-9 has no dictionary for these brands yet (`oem-global ... dtc` returns 0 until added; `global_dtc_lookup` wired). No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_global.md](docs/gaps_global.md)**.
- **Lada / VAZ (priority #13):** `oem-lada data/ddt4all all data/lada` reports **19 model families** (10 Tier A + 9 Tier B), **5/5 ddt4all projects linked** (299 assignments / 208 distinct ECU files) and **4/5 linked models verified in the imported-ECU simulator** (Vesta XGF, BM Lada XGA, XJN, XJO; Largus RF90 has only 2 CAN network files); external data (`data/lada/`, 0.23 MiB / 8 files): 2 DTC JSON sources (parhipov Lada + CarLab VAZ-derived 500 unique codes), 6 other files. Automotive-9 has no Lada/VAZ dictionary yet (`oem-lada ... dtc` returns 0 until added; `lada_dtc_lookup` wired). No ECU JSON/ODX beyond ddt4all → `BLOCKED-USER-SEARCH` — see **[docs/gaps_lada.md](docs/gaps_lada.md)**.
- **Nissan / Infiniti / Datsun (priority #10):** `oem-nissan data/ddt4all all data/nissan` reports **47 model families** (15 Tier A + 32 Tier B; Nissan 37, Infiniti 7, Datsun 3), **22 ddt4all projects** mapped (20 linked models, 1,208 distinct linked ECU files / 1,986 assignments) and **18/20 linked models verified in the imported-ECU simulator** (Tier A 6/7 linked verified; Primera and PZ1C lack a usable `0x31` routine); external data (`data/nissan/`, 3.22 MiB / 200 files): 4 DBC (45 messages / 210 signals), 45 OBDb repos (4,896 commands / 7,571 signals), 5 Caruspex files, 7 DTC JSON sources plus Shindan community notes; Automotive-9 `Nissan` **3,409 DTC** lookup wired (`oem-nissan data/ddt4all dtc B1200 data/automotive9` → Nissan "Climate Control Pushbutton Circuit Failure"). No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_nissan.md](docs/gaps_nissan.md)**.
- **Mitsubishi (priority #12):** `oem-mitsubishi data/mitsubishi` scans **18 model families** (11 Tier A + 7 Tier B), **5 DBC files** (120 messages / 454 signals; 5/5 parse), **15 OBDb repos** (898 commands / 2,420 signals), 5 Caruspex files and 2 DTC JSON sources in **local data 175 files / 1.78 MiB**; Automotive-9 `Mitsubishi` **3,998 DTC** lookup wired (`oem-mitsubishi data/mitsubishi dtc B1000 data/automotive9` → Mitsubishi "Inside temp.sensor performance"). i-MiEV DBC/PID community data included as reference. No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_mitsubishi.md](docs/gaps_mitsubishi.md)**.
- **Honda / Acura (priority #11):** `oem-honda data/honda` scans **26 model families** (12 Tier A + 14 Tier B; Honda 20 [8 A + 12 B], Acura 6 [4 A + 2 B]), **32 DBC files** (119 messages / 684 signals; 32/32 parse, 24 non-empty), **40 OBDb repos** (2,679 commands / 5,822 signals), 8 Caruspex files and 4 DTC JSON sources in **local data 217 files / 3.16 MiB**; Automotive-9 `Honda` **365 normalized DTC** lookup wired (`oem-honda data/honda dtc P1253 data/automotive9` → Honda "VTEC System Circuit Fault"; no separate Acura dictionary). No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_honda.md](docs/gaps_honda.md)**.
- **BMW / MINI / Rolls-Royce (priority #9):** `oem-bmw data/bmw` scans **28 model families** (15 Tier A + 13 Tier B; BMW 19, MINI 5, Rolls-Royce 4), **1 DBC file** (326 messages / 165 signals), **58 OBDb repos** (18,144 commands / 24,626 signals), 8 Caruspex files and 8 DTC JSON sources in **local data 274 files / 10.89 MiB**; Automotive-9 `BMW` **4,781 DTC** lookup wired (`oem-bmw data/bmw dtc P0301 data/automotive9` → BMW "Cylinder 1 Misfire Detected"); ediabaslib/openStar-style reference files plus DTC JSONs not wired into dictionaries. No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_bmw.md](docs/gaps_bmw.md)**.
- **Mercedes-Benz / Smart / Maybach (priority #8):** `oem-mercedes data/ddt4all all data/mercedes` reports **22 model families** (11 Tier A + 11 Tier B; mercedes-benz 19, smart 1, maybach 2), **6/6 ddt4all projects linked** (737 assignments / 724 distinct ECU files) and **5/5 linked models verified in the imported-ECU simulator** (A-Class W176, C-Class W205, Citan/Citan II VS10+VS11, Smart 453 EDISON, X60B/Andrew); 7 Tier A families without ddt4all fixtures are listed as gaps. External data (`data/mercedes/`, 1.64 MiB / 221 files): 1 DBC (16 messages / 97 signals), 48 OBDb repos (699 commands / 1,461 signals), 3 Caruspex files, 4 DTC JSON sources plus openStar/MBLink/W246/Sprinter notes. Automotive-9 has no Mercedes/Smart/Maybach dictionary yet (`oem-mercedes ... dtc` returns 0 until added; `mercedes_dtc_lookup` wired). No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_mercedes.md](docs/gaps_mercedes.md)**.
- **Toyota / Lexus / Daihatsu (priority #7):** `oem-toyota data/toyota` scans **28 model families** (14 Tier A + 14 Tier B; Toyota 16, Lexus 9, Daihatsu 3), **13 DBC files** (368 messages / 2,447 signals), **92 OBDb repos** (17,289 commands / 43,356 signals), 10 Caruspex files, 5 DTC JSON sources (plus non-JSON Prius/RAV4 PID CSVs and DTC TSV/TXT) in **local data 454 files / 13.95 MiB**; Automotive-9 has no Toyota/Lexus/Daihatsu dictionary yet (`oem-toyota ... dtc` returns 0 until added; `toyota_dtc_lookup` wired). No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_toyota.md](docs/gaps_toyota.md)**.
- **Hyundai / Kia / Genesis (priority #6):** `oem-hyundai data/hyundai` scans **37 model families** (22 Tier A + 15 Tier B; Hyundai 16, Kia 13, Genesis 8), **15 DBC files** (856 messages / 6,427 signals), **72 OBDb repos** (5,392 commands / 33,420 signals), 15 Caruspex files, 6 DTC JSON sources and 60+ community PID CSVs (JejuSoul HKMC-EV, Elantra CN7, IONIQ 5 Torque, Kia e-Niro/EV) in **local data 415 files / 10.37 MiB**; Automotive-9 has no Hyundai/Kia/Genesis dictionary yet (`oem-hyundai ... dtc` returns 0 until added; `hyundai_dtc_lookup` wired). No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_hyundai.md](docs/gaps_hyundai.md)**.
- **GM / Opel (priority #5):** `oem-gm data/gm` scans **30 model families** (11 Tier A + 19 Tier B; Opel, Vauxhall, Chevrolet, Cadillac, GMC, Buick), **12 DBC files** (855 messages / 6,894 signals), **65 OBDb repos** (11,209 commands / 12,919 signals), 8 Caruspex files and 6 DTC JSON sources (6,488 raw records); Automotive-9 `GM` **5,323 DTC** lookup wired (`oem-gm data/gm dtc P1172 data/automotive9`); local data 289 files / 6.09 MiB. No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_gm.md](docs/gaps_gm.md)**.
- **Ford / Mazda (priority #4):** `oem-ford data/ford` scans **22 model families** (12 Tier A + 10 Tier B: Ford Fiesta/Focus/Mondeo/Kuga/Puma/Transit/Ranger; Mazda 3/6/CX-5/CX-30 + EV Tier B), **11 DBC files** (993 messages / 7,954 signals), **22 OBDb repos** (5,016 commands / 5,477 signals), 9 Caruspex files and 7 DTC JSON sources; Automotive-9 `Ford` **3,315 DTC** lookup wired (`oem-ford data/ford dtc P0301 data/automotive9`; Mazda dictionary absent). No ECU JSON/ODX/PDX → `BLOCKED-USER-SEARCH` — see **[docs/gaps_ford.md](docs/gaps_ford.md)**.

### 3.3 Brand groups on the roadmap (OEM depth — active goal)

`PLAN.md` §10 defines the brand-by-brand expansion. `0 model` = no projects in local ddt4all yet; sources are listed in `VEHICLE_COVERAGE.md`.

| Priority | Brand group | Today | Target | First source candidates |
| :---: | :--- | ---: | :--- | :--- |
| **1** | Renault / Dacia / Alpine / RSM / Mobilize | 149 ddt4all | ✅ Tier A 23/23 sim-verified; 14 Tier B `BLOCKED-USER-SEARCH` | ddt4all, CanZE, OBDb (6 repos), Caruspex, public Renault CLIP archives |
| **2** | **Volkswagen Group** (VW, Audi, Seat, Cupra, Skoda, Porsche, Bentley, Lamborghini) | **36 model catalog** (28 Tier A) + 521 `.lbl` + 7 DBC + 9,137 DTC | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | VAGDroid/`vag-blocks` `.lbl`, OPEN-Vag (no data), PyVCDS, Caruspex, opendbc `volkswagen`, ODX/PDX, Automotive-9 `Volkswagen` |
| 3 | Fiat / Alfa Romeo / Lancia / Jeep / Chrysler / Peugeot / Citroën / DS / Opel / Maserati | **50 model catalog** (30 Tier A) + 9 DBC + 111 OBDb + 37 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | Automotive-9 Fiat/Alfa/Chrysler/GM (Opel), opendbc `chrysler`/`psa`, Caruspex, OBDb 111 repos, PSA seedkey |
| 4 | Ford / Mazda | **22 model catalog** (12 Tier A) + 11 DBC + 22 OBDb + 7 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | opendbc `ford`/`mazda`, Caruspex, OBDb 22 repos, obd2-core, Automotive-9 Ford |
| 5 | GM (Opel, Chevrolet, Cadillac, GMC, Buick) | **30 model catalog** (11 Tier A) + 12 DBC + 65 OBDb + 6 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | Automotive-9 GM, opendbc `gm`/`cadillac`, Caruspex, OBDb 65 repos, obd2-core |
| 6 | Hyundai / Kia / Genesis | **37 model catalog** (22 Tier A) + 15 DBC + 72 OBDb + 6 DTC JSON + PID CSVs | ECU JSON/ODX/PDX deep search + DTC dictionary (`BLOCKED-USER-SEARCH`) | opendbc `hyundai`, Caruspex, OBDb 72 repos, JejuSoul/OBD-PIDs-for-HKMC-EVs, DTC JSONs |
| 7 | Toyota / Lexus / Daihatsu | **28 model catalog** (14 Tier A) + 13 DBC + 92 OBDb + 5 DTC JSON + Prius PID CSVs | ECU JSON/ODX/PDX deep search + DTC dictionary (`BLOCKED-USER-SEARCH`) | opendbc `toyota`, Caruspex, OBDb 92 repos, Prius/RAV4 PID CSVs, DTC JSONs |
| 8 | Mercedes-Benz / Smart / Maybach | **22 model catalog** (11 Tier A) + 6 ddt4all projects (5/5 linked models sim-verified) + 1 DBC + 48 OBDb + 4 DTC JSON | ECU JSON/ODX/PDX deep search + DTC dictionary (`BLOCKED-USER-SEARCH`) | ddt4all 6 projects, openStar, MBLink, Caruspex, OBDb 48 repos, W246/Sprinter notes |
| 9 | BMW / MINI / Rolls-Royce | **28 model catalog** (15 Tier A) + 1 DBC + 58 OBDb + 8 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | Automotive-9 BMW (4,781 DTC), opendbc `bmw_e9x_e8x`, Caruspex, OBDb 58 repos, ediabaslib/DTC JSONs |
| 10 | Nissan / Infiniti / Datsun | **47 model catalog** (15 Tier A) + 22 ddt4all projects (18/20 linked models sim-verified) + 4 DBC + 45 OBDb + 7 DTC JSON | ECU JSON/ODX/PDX deep search + missing model fixtures (`BLOCKED-USER-SEARCH`) | ddt4all 22 projects, Automotive-9 Nissan (3,409 DTC), opendbc `nissan`, Caruspex, OBDb 45 repos, Shindan notes |
| 11 | Honda / Acura | **26 model catalog** (12 Tier A) + 32 DBC + 40 OBDb + 4 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | Automotive-9 Honda (365 normalized DTC), opendbc `honda`, Caruspex, OBDb 40 repos, DTC JSONs |
| 12 | Mitsubishi | **18 model catalog** (11 Tier A) + 5 DBC + 15 OBDb + 2 DTC JSON | ECU JSON/ODX/PDX deep search (`BLOCKED-USER-SEARCH`) | Automotive-9 Mitsubishi (3,998 DTC), opendbc/Caruspex/OBDb 15 repos, i-MiEV DBC/PID data |
| 13 | Lada / VAZ | **19 model catalog** (10 Tier A) + 5 ddt4all projects (4/5 linked models sim-verified) + 2 DTC JSON (CarLab 500-code VAZ) | ECU JSON/ODX/PDX deep search + DTC dictionary (`BLOCKED-USER-SEARCH`) | ddt4all 5 projects, CarLab/parhipov Lada DTC, public Lada data |
| 14 | EV special (Tata Nexon EV, Renault Zoe, Nissan Leaf) | **11 model catalog** (5 Tier A) + 6 DBC + 3 OBDb signalsets (428 battery signals) + 2 PID CSV + 8 DTC JSON | ECU JSON/ODX/PDX deep search + Tata/Renault DTC dictionaries (`BLOCKED-USER-SEARCH`) | NexonEV-ECU-PIDs, OBDb Leaf/Zoe, openleaf, Battery-Emulator, CanZE, Automotive-9 Nissan (3,409 DTC) |
| 15 | Other global (Subaru, Suzuki, Volvo/Polestar, JLR, Tesla, BYD, MG, Chery/Geely/GWM/Rivian) | **#15a 49 model catalog** (37 Tier A; 25 DBC/72 OBDb/10 DTC JSON) + **#15b 46 model catalog** (26 Tier A; 7 DBC/34 OBDb/2 DTC JSON) | ECU JSON/ODX/PDX deep search + DTC dictionaries (`BLOCKED-USER-SEARCH`) | opendbc, Caruspex, OBDb 106 repos, DTC JSONs, Tesla/GWM/MG community data |

### 3.4 DTC dictionaries (fault-code knowledge)

- **OBDex**: 9.533 generic DTC entries (titles, causes, symptoms) available locally.
- **Built-in TR table**: **9.536 codes** translated into Turkish (17 batches; all 9,533 OBDex EN+DE codes + 3 local codes — OBDex TR table complete).
- **Automotive-9**: **31.272 raw entries → 31.268 normalized unique codes** across 10 manufacturers (AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen), loaded locally from `data/automotive9/`; `automotive9.rs`, CLI `automotive9` and resolver fallback (`--auto9`, `dtc_source:"auto9:<Manufacturer>"`) are **done (WP1/WP2)**.

---

## 4. What is done? (implemented & tested)

```text
✅ Protocols     UDS (ISO 14229) · KWP2000 · KWP1281 (sim) · OBD-II SAE J1979 modes 01/02/03/06/07/09/0A
                 ISO-TP (SF/FF/CF/FC) · CAN FD · Linux SocketCAN · DoIP · ELM327/STN · J2534 v04.04 (Windows)
✅ Diagnostics   scan · sweep · identify · VIN decode · DID read/write (sim) · routines · DTC read/clear (sim)
                 session/security auto-restore after reset · NRC 0x78 ResponsePending handling
✅ Workshop      21 guided functions (oil reset, DPF regen, EPB, ABS bleed, throttle relearn, injector coding,
                 proxy alignment, BSI reset, …) · 10 actuator tests · 4-step battery/alternator test
✅ Imports       ddt4all projects.json + ECU XML/JSON (5.674 files verified) · OBDb (Leaf any-mode live)
                 OBDex YAML · ODX/PDX (variants, TEXTTABLE, truncation, DTC-DOP) · VCDS .lbl (REDIRECT)
                 LAUNCH .x431/.dzx logs · DBC parser · Torque equations
✅ OEM catalog   oem-stats/oem-search/oem-vehicle, cached ddt4all index (7.5 MB), 179-vehicle catalog in
                 brands/identify/health (--oem-dir), guided OEM routines + simulator runs, read-only MCP
✅ Brand depth   oem-renault (23 Tier A models sim-verified, CanZE DTC/OBDb/Caruspex summary), oem-vag
                 (36 models, 521 .lbl / 7 DBC / 618 messages / 7,274 signals, 9,137 VW DTC), oem-ford
                 (22 Ford/Mazda models, 11 DBC / 993 messages / 7,954 signals, 22 OBDb repos),
                 oem-stellantis (50 models, 9 DBC / 273 messages / 1,200 signals, 111 OBDb repos),
                 oem-gm (30 GM/Opel models, 12 DBC / 855 messages / 6,894 signals, 65 OBDb repos),
                 oem-hyundai (37 models, 15 DBC / 856 messages / 6,427 signals, 72 OBDb repos),
                 oem-toyota (28 models, 13 DBC / 368 messages / 2,447 signals, 92 OBDb repos),
                 oem-mercedes (22 models, 6 ddt4all projects, 5/5 linked models sim-verified, 48 OBDb repos),
                 oem-bmw (28 models, 1 DBC / 326 messages / 165 signals, 58 OBDb repos, Automotive-9 BMW DTC),
                 oem-honda (26 models, 32 DBC / 119 messages / 684 signals, 40 OBDb repos, Automotive-9 Honda DTC),
                 oem-mitsubishi (18 models, 5 DBC / 120 messages / 454 signals, 15 OBDb repos, Automotive-9 Mitsubishi DTC),
                 oem-nissan (47 models, 22 ddt4all projects, 18/20 linked models sim-verified, 45 OBDb repos, Automotive-9 Nissan DTC),
                 oem-lada (19 models, 5 ddt4all projects, 4/5 linked models sim-verified, CarLab VAZ DTC),
                 oem-global (49 models, 25 DBC / 1,672 messages / 37,603 signals, 72 OBDb repos),
                 oem-rising (46 models, 7 DBC / 163 messages / 1,064 signals, 34 OBDb repos),
                 oem-ev (11 models, 6 DBC / 181 messages / 1,147 signals, 3 OBDb signalsets, 428 battery signals), gaps reports
✅ WP9 lanes     7 isolated modules: Delphi (81 brands/75,442 records, 47 DTC catalogs/12,864 DTC, WMI 914, verified:false preserved),
                 bulk DTC (94,577 raw -> 28,492 deduped/18,354 unique), WiCAN (90 cars/456 PIDs/1,902 params + expression eval),
                 PyPSADiag (29 DTC files/10,052 DTC, 54 ECUs/1,077 zones, 9,889 TR messages), BMW/Mercedes (9,950 BimmerCode,
                 1,996 PID rows, 23 MS4x messages, 645 W203 CSV rows, 1,005 W204 frames), Renault/Dacia (Spring 18 ECUs/984 DTC,
                 K9K 885 rows, R5 25 ECUs/2,761 PIDs, DF/P 61), community sheets (GMLAN 31 tabs/1,403 rows, Fiesta 40,879 frames,
                 Nissan 11 tabs/1,591 rows); CLI subcommands + low-priority dtc_resolver fallbacks
✅ WP10 data      Fiat TR (177 UDS PIDs/51 DPF/16 PROXI bytes/Ducato 111 CAN rows/Marelli 541), UnlockECU 3,039 ECUs/PSA 139 keys/
                 Beemuu 235 signals+213 DTCs, manuals (110 EDC16 DTC/39 PQ25/49 reports/56 codes/61 SSP), MQB MDF 528 defs/773 J533
                 DTC/121 kw1281test files; Python stdlib unified SQLite+FTS5 (965,827 rows, 6,269 sources, all vehicle_verified=0, 307 checks; 240/240 dataset_ledger, 0 unlinked)
✅ Analysis      JSON + printable HTML health report · live-data JSONL logs · Pearson correlation across logs
✅ Security      18 seed-key algorithms (UnlockECU ports incl. IC204, vag-kw1281test EDC15 Lvl41, PSA, VW/Audi SA2 bytecode VM) · tiered real modes:
                 RealReadOnly (0x10 01/03 reading sessions, 0x10 02 blocked) · RealClearDtc (DTC clear + SHA-256 pre-clear JSON backup) ·
                 RealWrite (backup guard + PID 0x42 >=11.8 V + PID 0x0C 0 RPM KOEO preflight; unbacked 0x11/0x28/0x2F/0x31/0x85 blocked); automatic sessions/<date>_<vin>.jsonl/.candump black box
✅ Interfaces    CLI · REPL · Web GUI with live chart · read-only MCP endpoint (POST /mcp) · launcher script
✅ WP11 testbed   3 ISO bugs fixed (DTC count byte, DoIP Table 24, no TCP announcement), fault_sim 45 tests, Zephyr 18/18, IC204 16/16,
                 HyundaiSIMK 6/6, SA2 4/4, EDC15 Lvl41 40/40, EDC15 checksum 12/12, KWP2000 addressing/stale + SensorValue + VDO/Marelli SKC/keyfinder/dump/part-number vectors,
                 cross pipeline 61 PASS/0 FAIL/0 SKIP with optional tools (10 brands + ELM327 TCP/PTY 0+DTC + bidirectional DoIP + trace replay + xaloqi/udslib/gallia/can-replay/can-utils), CI Linux vcan/29-bit/CAN-FD/PTY + Windows TCP
✅ WP12 ready      rusqlite FTS5 unified query CLI/Web/MCP (965,827 rows, P0100 median ~71 µs), serialport + K-Line fast/5-baud HAL,
                 mandatory read-before-write JSON backup/rollback guard, adapter doctor + SGW/SFD + Turkish cable guide, RFC/NIST crypto +
                 31 proptest 0-panic tests; 18 seed-key algorithms; RealReadOnly zero-write gates
✅ WP13 ready      tiered real modes (RealReadOnly 0x10 01/03 + RealClearDtc pre-clear JSON backup + RealWrite voltage>=11.8V/RPM=0 KOEO preflight),
                 automatic session black box sessions/<date>_<vin>.jsonl + .candump (VIN sniff/rename, replay_ecu.py compatible),
                 brand-less `auto` Auto-VIN (11-bit/29-bit 500k -> 250k/K-Line + 913 WMI / 398,670 VDS rules -> brand/model/ECUs),
                 Web Auto button + MCP auto
✅ WP14 ready      real-bus ISO-TP tester Flow Control + response-ID filtering/reassembly + stale-frame drain; fail-closed RealWrite
                 (only backed-up 0x2E + explicit 0x27; live-VIN backup/rollback VIN check; no sim-key fallback); Web /api/run token+
                 Origin/Content-Type/loopback + no client mode escalation + reports/ html limit; ELM ATSP3/4/5/6/7/8/9 K-Line fix;
                 831 passed tests
✅ WP15 ready      serial K-Line KKL/KWP1281/KWP2000 link; imported CAN ID overrides (--request-id/--response-id/--ecu/--ecu-index/--kline);
                 --version + status/selfcheck; sessions list/show/replay with 0700/0600 per-user session dir; unified mini fixture,
                 cross-test suite and CI release archives/launchers
✅ WP16 ready      local DTC dictionary merges + Clio IV X98 EMS3140 end-to-end simulation slice (openlaunch-slice, fixture, provenance);
                 bench_check.py runbook/selftest; real bench execution BLOCKED (no hardware; vehicle_verified:false)
✅ WP17 ready      exhaustive read-only data/ inventory (final: 108,776 entries / ~14.0 GB, 0 skipped, 0 unaccounted, 7-label ledger,
                 0 quarantined, 0 deferred; 11 repairs); 15+ local DTC dirs wired (JSON/TSV/TXT + numeric hex/PSA hyphen codes),
                 PSA-RE 363 YAML -> 7,630 codes + 486 ECUs, health resolver enrichment, recursive ddt4all/PSA ECU index
✅ Goal round      K-Line StartCommunication 81/C1 8F 8F + echo stripping, UDS malformed-DTC rejection, ISO-TP/CAN-FD/UDsoncan vectors;
                 Caruspex 65 ECU CSV + BMW 1,144 6-hex numbers + PyPSADiag metadata + PSA-RE 486 ECUs (9 platform JSON);
                 real-trace replay 7 formats + 3 sanitized fixtures; wire RealWrite gate + ELM327 K-Line cross suites;
                 9 public TR owner's manuals (139 MB / 3,406 pages) + 2 OCR schematics; clean-checkout CI safe
✅ Goal round 2    PSA-RE diag 20,513 records + buses 2,943 frames/27,664 signals + topology 675 nodes/118 cars; Caruspex tools
                 79/109/24 CSV; ODX VEHICLE-INFO-SPEC (VW36X); Subaru DIT GPL-3.0 selective import (59 files, 5 profiles, 1,216 DTCs,
                 3 DBC/77 msgs/460 signals); VW TP2.0 codec + 12 unit/5 vector tests (MNTC/MNT retry, RNR T_WAIT/MNTB, A3 keep-alive); Windows J2534 mock DLL + 166-check Linux host
                 selftest + CI smoke, 04.04 FFI ABI fix; unified SQLite 1.17 GiB/965,827 rows; cross 80 pass/0 fail/7 skip
✅ WP18-B SSOT    tools/ingestors/{vag,bmw_mb,honda_hkmc,suzuki_fiat_ford_toyota,global_ev_auto,legacy_bridge}.py + auto-sniffer +
                 tools/sync_data.py -> openlaunch_unified.sqlite (1.17 GiB, 965,827 rows, 6,269 sources, 7 FTS5 tables);
                 dataset_ledger 240/240 (IN_SQLITE 166, ATTACHED_SQLITE 1, EXTERNAL_TOOL 47, NO_USABLE_DATA 26, UNLINKED_DATA 0);
                 Rust UnifiedDb ledger/freshness/BMW read-only ATTACH/search_unified; CLI search/data-status/data-sync +
                 MCP whitelist + Web /api/unified/search stale warning; live new-folder freshness->auto-sniff->search regression
✅ Quality       TDD, 967 passed (+1 ignored): 848 core + 78 CLI + 31 proptest_fuzz + 5 tp20_vectors + 3 real_trace + 2 local/odx,
                 Linux + Windows CI green histories, offline tests/build
```

**Not done yet (honest list):**

```text
🟡 WP4  Renault/Dacia Tier A + VW + Stellantis + GM/Opel + Hyundai/Kia + Toyota/Lexus + Mercedes/Smart + BMW/MINI + Honda/Acura + Mitsubishi + Nissan/Infiniti + Lada/VAZ + global #15a + rising #15b + EV special + Ford/Mazda done (all 15 WP4 brand groups);
        remaining: 14 Renault Tier B projects + ICE OEM DTC + ECU JSON/ODX/DTC dictionaries (user deep-search prompts in docs/gaps_*.md);
        remaining: 0 deferred inventory candidates (all 51 closed; see docs/DATA_INVENTORY_REPORT.md)
⬜ Real hardware validation: ELM/STN adapter, J2534 DLL, KKL serial link, real cars (bench status BLOCKED/exit 2)
⬜ Next optional: license-less sources (vag-uds-ids, SubaruDefs, gds4all) until license; brlumen/ddb2cat needs BYO Techstream DDB;
        Windows J2534 CI/mock execution unproven in this Linux environment
⬜ Native desktop/tablet/Android UI (web GUI exists; Tauri needs download approval)
⬜ Legacy `--unsafe-write` flag (not implemented; explicit real writes are limited to `--allow-clear-dtc` / `--allow-write` with backup and voltage/KOEO preflight)
```

---

## 5. Architecture (visual)

```text
                         ┌───────────────────────────────────────────────────────┐
                         │                  openlaunch-cli                       │
                         │   CLI  ·  REPL  ·  Web GUI :8080  ·  MCP POST /mcp   │
                         └──────────────────────────┬────────────────────────────┘
                                                    │  run()  → JSON output
        ┌───────────────────────────────────────────▼───────────────────────────────────────────┐
        │                       openlaunch-core (controlled Rust crates)                       │
        ├────────────────────────────────────────────────────────────────────────────────────────┤
        │ Diagnostics   │ UDS client · KWP2000 · KWP1281(sim) · OBD-II J1979 · DTC resolver         │
        │ Workshop      │ 21 guided functions · 10 actuators · battery test · macro runner       │
        │ Imports       │ ddt4all · OBDb · OBDex · ODX/PDX · .lbl · .x431/.dzx · DBC · equations   │
        │ Analysis      │ health JSON/HTML · live logs · correlation · provenance marks          │
        │ Security      │ seed-key derivers (18) · SA2 VM · tiered safety gate (RealReadOnly/ClearDtc/Write) │
        │ Simulator     │ MockTransport: 10 brands × 8–9 ECU, session/security, live signals     │
        └───────────────────────────────────────────┬───────────────────────────────────────────┘
                                                    │  Transport trait
        ┌──────────────────┬──────────────────┬─────┴──────────────┬──────────────────┬────────────────┐
        │ Built-in sim     │ ELM327 / STN     │ SocketCAN / CAN FD │ DoIP (ISO 13400) │ J2534 DLL      │
        │ in-memory        │ serial or TCP    │ Linux vcan / iface │ TCP              │ Windows only   │
        └──────────────────┴──────────────────┴────────────────────┴──────────────────┴────────────────┘
                                                    │
                         data/ (local, optional): ddt4all · OBDb · OBDex · Automotive-9 ·
                                  VCDS labels · ODX/PDX · DBC · recorded logs
```

### Diagnostic flow

```text
CLI / Web / MCP
      │  args (e.g. health renault)
      ▼
  command parser ──▶ open transport  (no flag → in-memory simulator; --elm/--can/--doip/--j2534 → hardware)
      │                                  │
      │                                  ▼
      │                    Transport trait (frames in / frames out)
      │                                  │
      │                    UDS / OBD / KWP client
      │                                  │
      │                    SAFETY GATE  (tiered: RealReadOnly default; --allow-clear-dtc; --allow-write) │
      │                                  │
      │                                  ▼
      │                    ECU or built-in simulator
      │                                  │
      └──────────── JSON result ◀────────┘
                         │
             ┌───────────┴────────────┐
             ▼                        ▼
       terminal / script      Web GUI live chart
                              health HTML report
                              MCP tool result
```

---

## 6. Design & why we chose this path

| Decision | Why |
| :--- | :--- |
| **Controlled Rust dependencies** | `rusqlite` (`bundled`, FTS5) for the 965,827-row unified SQLite index, `serialport` (`default-features = false`, no libudev) for timeouts/DTR/RTS/break/10400-baud/K-Line, `aes`/`cmac`/`sha2` for NIST/RFC-vector-tested `0x27` helpers, dev-only `proptest`. `Cargo.lock` committed; offline `--locked` builds/tests remain reproducible on Linux/Windows; all other logic is std-only. |
| **Simulator-first** | Lets us build and test every diagnostic flow before owning a car or adapter: deterministic ECU responses, session/security gating, live signals, routines, OBD PIDs. Every transport implements the same `Transport` trait, so real hardware plugs in beneath the same code. |
| **Safety gate in the core** | Tiered real modes are enforced before any frame is sent: default `RealReadOnly` allows read-class UDS (`0x10 01/03`, `0x19/0x21/0x22/0x3E`) and OBD `01/02/03/06/07/09/0A`; `0x10 02` programming is blocked in every real tier. `RealClearDtc` (`--allow-clear-dtc`) adds DTC clear only with a SHA-256 pre-clear JSON backup; `RealWrite` (`--allow-write`) allows only backup-guarded `0x2E` (+ explicit `0x27`) with live-VIN backup/rollback check and PID `0x42` >= 11.8 V / PID `0x0C` == 0 RPM KOEO preflight; unbacked `0x11/0x28/0x2F/0x31/0x85` and raw/macro bypasses are blocked. Web `/api/run` requires a per-launch token + JSON/Origin/loopback checks and cannot escalate the launch mode; MCP is whitelist-only and forced into `RealReadOnly`. |
| **Data-driven importers instead of hardcoded OEM data** | OEM coverage is huge and comes from different formats (ddt4all JSON/XML, OBDb JSON, OBDex YAML, ODX XML, VCDS `.lbl`, `.x431` binary, DBC). Parsers live in Rust; data stays in `data/`, so coverage can grow by adding datasets, not rewriting code. |
| **JSON-first CLI + shared `run()`** | Every command outputs JSON; the terminal, web GUI, macros and MCP reuse the exact same command runner and safety rules. |
| **Brand packs + simulator as scaffolding** | Gives a complete testable product surface (10 brands, 8–9 ECUs, DTCs, live data, routines) before hardware validation; real vehicle depth is added through local OEM imports. |
| **Provenance & honesty** | Simulator/imported data is marked (`provenance`, `unconfirmed`), test counts and gaps are reported honestly, and hardware paths stay explicitly "untested on real vehicle" until proven. |

---

## 7. Goals — main goals and sub-goals

### Main goal (north star)

> **Bring OpenLaunch-TR as close as practical to the Launch X-431 PAD9 LINK feature set and capacity** — multi-brand diagnostics, guided workshop functions, live data, data import — while keeping the project personal, offline-first, controlled-dependency and safety-gated.

### Main objectives (H1–H5)

| ID | Main objective | What it means | Status |
| :---: | :--- | :--- | :--- |
| **H1** | **OEM content depth** | Expand brand → model → ECU → request → DTC/guided-function coverage group by group | 🟡 **active main goal** — 179 ddt4all vehicles (90.9%); Renault Tier A 23/23 sim-verified; all 15 WP4 groups have model catalogs: VW 36 + Stellantis 50 + GM 30 + Hyundai/Kia 37 + Toyota/Lexus 28 + Mercedes/Smart 22 + BMW/MINI 28 + Honda/Acura 26 + Mitsubishi 18 + Nissan/Infiniti 47 + Lada 19 + global 49 + rising 46 + EV 11 + Ford/Mazda 22; next: ECU JSON/ODX/DTC deep data |
| **H2** | **Feature breadth & workshop capability** | Protocols, diagnostics, 21 guided functions, 10 actuators, battery test, macros, simulation | ✅ broad on simulator; grows with OEM imports |
| **H3** | **Hardware-validated reliability** | Real ELM/STN, J2534 DLL, KKL serial link, real vehicles | 🔴 blocked — hardware/vehicle required |
| **H4** | **Usable interfaces & native UI** | CLI, REPL, Web GUI, MCP → native desktop/tablet/Android UI | 🟡 CLI/Web/MCP done; native UI deferred (download approval) |
| **H5** | **Safety, provenance, quality** | Tiered real-mode safety gates, TDD offline tests, Linux+Windows CI, source/license ledger | ✅ in place; new work must keep it green |

### Sub-goal A — Brand groups (execution order, brand gate)

One brand is completed at a time; a brand is closed only after all deep searches + integration + gap report. If missing data cannot be found after a second search, a **user deep-search prompt** is emitted (`BLOCKED-USER-SEARCH`).

```text
1  Renault / Dacia / Alpine / RSM / Mobilize   ◀── ACTIVE (149 models; 103 ECU match; 46 gaps)
2  Volkswagen Group (VW/Audi/Seat/Cupra/Skoda/Porsche/...)   target ≥25 model families
3  Fiat / Alfa Romeo / Stellantis (incl. Peugeot, Citroën, Opel, …)
4  Ford / Mazda
5  GM (Opel, Chevrolet, Cadillac, GMC, Buick)
6  Hyundai / Kia / Genesis
7  Toyota / Lexus / Daihatsu
8  Mercedes-Benz / Smart / Maybach
9  BMW / MINI / Rolls-Royce
10 Nissan / Infiniti
11 Honda / Acura
12 Mitsubishi
13 Lada
14 EV special (Nexon EV, Renault Zoe, Nissan Leaf)
15 Other global brands (Subaru, Suzuki, Volvo/Polestar, JLR, Tesla, BYD, MG, Rivian, …)
```

Scoring rubric (per vehicle/brand): inventory+topology 20 · ECU definition 25 · brand pack 10 · OEM catalog/search 15 · OEM DTC source 15 · guided/sim test 10 · real-vehicle validation 5. Without hardware the maximum is **95%**.

### Sub-goal B — Near-term work packages (WP0–WP6)

| WP | Scope | Deliverable |
| :--- | :--- | :--- |
| **WP0** | Finish 13th TR DTC batch — ✅ done | 1217 → **1313** codes; tests/CI green |
| **WP1** | Collect local OEM data — ✅ Automotive-9 done | `data/automotive9/` (10 brands, 31.272 raw / 31.268 unique); VCDS labels/Nexon/opendbc next |
| **WP2** | Automotive-9 importer — ✅ done | `automotive9.rs` + CLI `automotive9` + DTC resolver (`--auto9`, `dtc_source:"auto9:<Manufacturer>"`) |
| **WP3** | ddt4all OEM engine — ✅ done | `oem-stats`/`oem-search`/`oem-vehicle`, cached index (7.5 MB), 179-vehicle catalog in `brands`/`identify`/`health`, guided OEM functions + sim test, `db.json` manifest linking (165/179 vehicles) |
| **WP4** | Brand-by-brand deep search & import — 🟡 all 15 groups done (Renault/VW/Stellantis/GM/Hyundai/Toyota/Mercedes/BMW/Honda/Mitsubishi/Nissan/Lada/global/rising/EV/Ford) | `oem-renault.rs` (23 Tier A sim-verified, 78 model entries, CanZE parser) + `oem-vag.rs` (36 models, `.lbl`/DBC scanner, VW DTC) + `oem_stellantis.rs` (50 models) + `oem_gm.rs` (30 models) + `oem_hyundai.rs` (37 models) + `oem_toyota.rs` (28 models, DBC/OBDb/Caruspex/DTC scanner) + `oem_mercedes.rs` (22 models, ddt4all coverage + simulator verification + external scanner) + `oem_bmw.rs` (28 models, DBC/OBDb/Caruspex/DTC scanner + Automotive-9 BMW DTC) + `oem_honda.rs` (26 models, DBC/OBDb/Caruspex/DTC scanner + Automotive-9 Honda DTC) + `oem_mitsubishi.rs` (18 models, DBC/OBDb/Caruspex/DTC scanner + Automotive-9 Mitsubishi DTC) + `oem_nissan.rs` (47 models, 22 ddt4all projects coverage/sim verification + external scanner + Automotive-9 Nissan DTC) + `oem_lada.rs` (19 models, 5 ddt4all projects coverage/sim verification + external scanner) + `oem_global.rs` (49 models, DBC/OBDb/Caruspex/DTC scanner) + `oem_rising.rs` (46 models, DBC/OBDb/Caruspex/DTC scanner) + `oem_ev.rs` (11 EV models, DBC/OBDb/battery-signal/PID scanner + Automotive-9 Nissan DTC) + `oem_ford.rs` (22 models) + `docs/gaps_*.md`; next: ECU JSON/ODX deep data |
| **WP5** | Verification & docs | TDD, offline tests, release build, fixture CI smoke, README/PLAN/ledger updates, both-OS CI |
| **WP6** | Hardware/UI decisions | Real adapter/vehicle/DLL/KKL, native UI approval; legacy `--unsafe-write` superseded by explicit WP13 tiers (`--allow-clear-dtc`/`--allow-write`) |

### Sub-goal C — Milestones

| Milestone | Outcome |
| :--- | :--- |
| **M0** | ✅ WP0 done: 13th DTC batch (1313 TR codes), tests + CI green |
| **M1** | ✅ Automotive-9 importer + DTC resolver working on 31.268 unique codes (31.272 raw) |
| **M2** | ✅ ddt4all OEM engine: 185 projects / 5,673 ECUs + 5,673-entry `db.json` manifest / 4.14M requests searchable; 179-model catalog; 165/179 vehicles linked; coverage 44.3% → 90.9% |
| **M3** | 🟡 VW Group + VCDS `.lbl` corpus: 36 model families (28 Tier A), 521 `.lbl` (521 parsed/7,990 blocks), 7 DBC (618 messages/7,274 signals), 9,137 VW DTC; ECU JSON/ODX missing (`BLOCKED-USER-SEARCH`) |
| **M4** | 🟡 Other brand groups: ✅ Ford/Mazda (22 models) + ✅ Fiat/Stellantis (50 models) + ✅ GM/Opel (30 models) + ✅ Hyundai/Kia/Genesis (37 models) + ✅ Toyota/Lexus/Daihatsu (28 models, 13 DBC/368 messages, 92 OBDb repos, 5 DTC JSON) + ✅ Mercedes-Benz/Smart/Maybach (22 models, 6 ddt4all projects, 5/5 linked models sim-verified, 48 OBDb repos, 4 DTC JSON) + ✅ BMW/MINI/Rolls-Royce (28 models, 15 Tier A, 1 DBC/326 messages, 58 OBDb repos/18,144 commands, 8 DTC JSON, Automotive-9 BMW 4,781 DTC) + ✅ Honda/Acura (26 models, 12 Tier A, 32 DBC/119 messages/684 signals, 40 OBDb repos/2,679 commands/5,822 signals, 4 DTC JSON, Automotive-9 Honda 365 DTC) + ✅ Mitsubishi (18 models, 11 Tier A, 5 DBC/120 messages/454 signals, 15 OBDb repos/898 commands/2,420 signals, 2 DTC JSON, Automotive-9 Mitsubishi 3,998 DTC) + ✅ Nissan/Infiniti/Datsun (47 models, 22 ddt4all projects, 18/20 linked models sim-verified, 4 DBC/45 messages, 45 OBDb repos/4,896 commands, 7 DTC JSON, Automotive-9 Nissan 3,409 DTC) + ✅ Lada/VAZ (19 models, 10 Tier A, 5/5 ddt4all projects linked, 4/5 linked models sim-verified, 2 DTC JSON/CarLab 500 VAZ codes) + ✅ Global established #15a (49 models, 37 Tier A, 25 DBC/1,672 messages/37,603 signals, 72 OBDb repos/7,192 commands/10,540 signals, 10 DTC JSON) + ✅ Rising #15b (46 models, 26 Tier A, 7 DBC/163 messages/1,064 signals, 34 OBDb repos/1,674 commands/2,596 signals, 2 DTC JSON) + ✅ EV special (11 models, 5 Tier A, 6 DBC/181 messages/1,147 signals, 3 OBDb signalsets/428 battery signals, 2 PID CSV, 8 DTC JSON, Automotive-9 Nissan 3,409 DTC); all WP4 groups complete |
| **M5** | Hardware validation (when provided) + high OEM coverage across all major groups |

### Parallel work & sub-agents

- **Brand gate is serial** for integration, scoring and commits.
- **Research can be parallel:** a brand's ddt4all content search, external source scan and next brand's pre-research can run in parallel lanes.
- **Sub-agents** write only **one new file** each (module or research report), never modify existing files, never run git. The main agent wires CLI/tests/docs, runs tests/release, commits, pushes and verifies both-OS CI.

Detailed plan and vehicle tracker: **[PLAN.md](PLAN.md) §10–§11** · **[VEHICLE_COVERAGE.md](VEHICLE_COVERAGE.md)**.

---

## 8. Reference links — what these things are and why we use them

| Term | What it is | Why it matters here |
| :--- | :--- | :--- |
| [UDS (ISO 14229)](https://en.wikipedia.org/wiki/Unified_Diagnostic_Services) | Unified Diagnostic Services over CAN/DoIP | Main modern ECU diagnostic protocol: sessions, security, DIDs, routines, DTCs |
| [OBD-II / SAE J1979](https://en.wikipedia.org/wiki/On-board_diagnostics) | Standard emissions/diagnostics interface | Generic read-only access across brands (modes 01/02/03/06/07/09/0A, PIDs, readiness) |
| [KWP2000 (ISO 14230)](https://en.wikipedia.org/wiki/Keyword_Protocol_2000) | Keyword Protocol 2000 | Older European vehicles (pre-2012) over K-line |
| [KWP1281](https://github.com/gmenounos/kw1281test) | Legacy VAG block protocol | Pre-2002 VW/Audi/Seat/Skoda ECUs; reference `gmenounos/kw1281test` (MIT) |
| [ISO-TP (ISO 15765-2)](https://en.wikipedia.org/wiki/ISO_15765-2) | Transport layer for diagnostics on CAN | Splits/reassembles long UDS messages (SF/FF/CF/FC) |
| [CAN FD](https://en.wikipedia.org/wiki/CAN_FD) | Flexible-data-rate CAN | Newer vehicles; 64-byte frames, ISO-TP escape framing |
| [SocketCAN](https://docs.kernel.org/networking/can.html) | Linux CAN socket API | Direct Linux CAN access without external crates (raw FFI) |
| [DoIP (ISO 13400)](https://en.wikipedia.org/wiki/DoIP) | Diagnostics over IP (Ethernet) | Modern Ethernet gateways and vehicles (e.g. BMW F/G series) |
| [J2534 (SAE)](https://en.wikipedia.org/wiki/SAE_J2534) | Windows Pass-Thru DLL standard | Industry-standard adapter interface used by commercial tools |
| [ELM327 / STN](https://www.elmelectronics.com/products/ics/obd/elm327/) | Serial/TCP OBD adapter chips | Cheap USB/Bluetooth/Wi-Fi adapters with AT/ST commands |
| [ODX (ASAM MCD-2 D)](https://www.asam.net/standards/detail/mcd-2-d/) · [odxtools](https://github.com/mercedes-benz/odxtools) | Standard OEM diagnostic description format (ISO 22901) | Real OEM data dictionaries: DOPs, compu methods, services, DTC-DOPs |
| [ddt4all](https://github.com/cedricp/ddt4all) | Open Renault/Dacia/Nissan diagnostic app | Provides ECU definitions and vehicle projects (local data) |
| [OBDb](https://github.com/OBDb) | Open vehicle signal/PID definitions | Community signalsets (CC BY-SA 4.0): Nissan Leaf battery/SOH + 6 Renault repos (ZOE/Clio/Megane E-Tech/Kadjar/Symbol/Kwid) loaded in WP4 |
| [OBDex](https://github.com/foerbsnavi/OBDex) | Open DTC encyclopedia (titles/causes/symptoms) | Generic fault-code descriptions and guidance (CC0) |
| [Automotive-9 DTC codes](https://gitlab.com/GhostTypes/dtc-codes) | 31.272 manufacturer-specific DTCs (10 brands) | Brand-specific DTC descriptions for personal use (WP1/WP2) |
| [opendbc](https://github.com/commaai/opendbc) | Community DBC/signal database (MIT) | CAN signal definitions across 15 brands; 7 VW Group DBCs fetched/parsed in WP4 (618 messages / 7,274 signals), Ford/Stellantis next |
| [DBC format](https://www.csselectronics.com/pages/can-dbc-file-database-intro) | CAN database format (messages/signals/scaling) | Decoding raw CAN frames into engineering values |
| [VCDS label files](https://ross-tech.com/vag-com/labelsredirect.html) | Ross-Tech `.lbl` measurement-block labels | VAG measuring blocks/adaptation labels; `.lbl` parser + REDIRECT resolution |
| [`.x431`/`.dzx` logs](https://github.com/ucukertz/x431-to-csv) | LAUNCH diagnostic log formats | Offline conversion of real Launch logs to structured/CSV data (MIT port) |
| [MCP](https://modelcontextprotocol.io/) | Model Context Protocol (JSON-RPC) | Lets AI/read-only clients call diagnostics tools; `POST /mcp` is whitelist-only + forced read-only |
| [SA2 bytecode VM](https://github.com/bri3d/sa2_seed_key) | VW/Audi seed-key bytecode algorithm | SecurityAccess key derivation for VAG ECUs |
| [UnlockECU](https://github.com/jglim/UnlockECU) | Open seed-key algorithm collection | 14 ported algorithms for many brands (MIT); 18 algorithms total incl. PSA/SA2/sim |
| [PSA seedkey algorithm](https://github.com/ludwig-v/psa-seedkey-algorithm) | PSA/Stellantis seed-key transform | SecurityAccess for PSA/Opel vehicles (GPL-3.0) |
| [Nexon EV ECU PIDs](https://github.com/amethyst8118/NexonEV-ECU-PIDs) · [CanZE](https://github.com/fesch/CanZE) | EV community PID/data references | CanZE ZOE/ZOE_Ph2/Twingo_3_Ph2/Twizy CSV corpus loaded in WP4 (82 ECUs, 1,065 fields, 3,456 DTCs; `oem-renault dtc`); NexonEV planned |
| [Caruspex](https://github.com/SenseiIssei/Caruspex) | Open multi-brand diagnostics project | Source for brand/ECU/function data discovery (selective scan) |
| [VIN / WMI](https://en.wikipedia.org/wiki/Vehicle_identification_number) | Vehicle identification number / world manufacturer identifier | Brand/model-year identification and auto-VIN matching |

---

## 9. Documentation map

| Document | What it is for |
| :--- | :--- |
| [docs/README_DETAILED.md](docs/README_DETAILED.md) | Full feature reference (all commands, modules, formats and examples moved from the old long README) |
| [PLAN.md](PLAN.md) | Living plan: current status, gap analysis vs PAD9 LINK, OEM content-depth goal, brand-sequential execution, backlog |
| [VEHICLE_COVERAGE.md](VEHICLE_COVERAGE.md) | 179-vehicle coverage list with years/Tier, per-brand percentages, gaps and next steps |
| [docs/DATA_INVENTORY_REPORT.md](docs/DATA_INVENTORY_REPORT.md) | WP17/Goal read-only `data/` inventory: 102,856 entries, 7-label ledger, 0 skipped/unaccounted/quarantined/deferred |
| [docs/DEEP_RESEARCH_SOURCES.md](docs/DEEP_RESEARCH_SOURCES.md) | Multilingual open-source diagnostic/data source directory with 5-filter verdicts, licenses and priorities |
| [docs/BENCH_VERIFICATION.md](docs/BENCH_VERIFICATION.md) | WP16 physical bench capture/checklist/runbook (hardware execution BLOCKED, `vehicle_verified:false`) |
| [docs/TURKEY_PUBLIC_MANUALS.md](docs/TURKEY_PUBLIC_MANUALS.md) | Public official TR owner's manuals (9 PDFs), extraction stats, blocked sources and OCR schematic extracts (`vehicle_verified:false`) |
| [docs/gaps_renault.md](docs/gaps_renault.md) | Renault/Dacia WP4 gap report: 23 Tier A verification table, Tier B, sources, deep-search prompt |
| [docs/gaps_vag.md](docs/gaps_vag.md) | VW Group WP4 gap report: 36-model catalog, `.lbl`/DBC/Caruspex/DTC ledger, deep-search prompt |
| [docs/gaps_ford.md](docs/gaps_ford.md) | Ford/Mazda WP4 gap report: 22-model catalog, DBC/OBDb/Caruspex/DTC ledger, deep-search prompt |
| [docs/gaps_stellantis.md](docs/gaps_stellantis.md) | Fiat/Stellantis WP4 gap report: 50-model catalog, OBDb/DBC/PyPSADiag/Pacifica ledger, deep-search prompt |
| [docs/gaps_gm.md](docs/gaps_gm.md) | GM/Opel WP4 gap report: 30-model catalog, 65 OBDb repo/DBC/DTC ledger, deep-search prompt |
| [docs/gaps_hyundai.md](docs/gaps_hyundai.md) | Hyundai/Kia/Genesis WP4 gap report: 37-model catalog, 72 OBDb repo/DBC/PID/DTC ledger, deep-search prompt |
| [docs/gaps_toyota.md](docs/gaps_toyota.md) | Toyota/Lexus/Daihatsu WP4 gap report: 28-model catalog, 92 OBDb repo/DBC/PID/DTC ledger, deep-search prompt |
| [docs/gaps_mercedes.md](docs/gaps_mercedes.md) | Mercedes/Smart/Maybach WP4 gap report: 22-model catalog, 6 ddt4all projects/sim verification, 48 OBDb repo ledger, deep-search prompt |
| [docs/gaps_bmw.md](docs/gaps_bmw.md) | BMW/MINI/Rolls-Royce WP4 gap report: 28-model catalog, 58 OBDb repo/ediabaslib/DTC ledger, Automotive-9 BMW evidence, deep-search prompt |
| [docs/gaps_honda.md](docs/gaps_honda.md) | Honda/Acura WP4 gap report: 26-model catalog, 40 OBDb repo/DBC/DTC ledger, Automotive-9 Honda evidence, deep-search prompt |
| [docs/gaps_mitsubishi.md](docs/gaps_mitsubishi.md) | Mitsubishi WP4 gap report: 18-model catalog, 15 OBDb repo/DBC/i-MiEV ledger, Automotive-9 Mitsubishi evidence, deep-search prompt |
| [docs/gaps_nissan.md](docs/gaps_nissan.md) | Nissan/Infiniti/Datsun WP4 gap report: 47-model catalog, 22 ddt4all project coverage/sim verification, 45 OBDb repo ledger, deep-search prompt |
| [docs/gaps_lada.md](docs/gaps_lada.md) | Lada/VAZ WP4 gap report: 19-model catalog, 5 ddt4all projects coverage/sim verification, CarLab/parhipov DTC ledger, deep-search prompt |
| [docs/gaps_global.md](docs/gaps_global.md) | Global established brands (#15a) WP4 gap report: 49-model catalog, 72 OBDb repo/25 DBC/DTC ledger, deep-search prompt |
| [docs/gaps_rising.md](docs/gaps_rising.md) | Rising brands (#15b) WP4 gap report: 46-model catalog, 34 OBDb repo/7 DBC/DTC ledger, deep-search prompt |
| [docs/gaps_ev.md](docs/gaps_ev.md) | EV special (#14) WP4 gap report: 11-model catalog, battery/SOH signal + PID/Nexon/Leaf ledger, deep-search prompt |
| [OpenLaunch_TR_Implementation_Guide.md](OpenLaunch_TR_Implementation_Guide.md) | Original hardware kit and brand-by-brand engineering blueprint |
| [README.tr.md](README.tr.md) | Turkish version of this README |
| [LICENSE](LICENSE) | GPL-3.0 |

## 10. Project layout

```text
crates/openlaunch-core/   controlled-crate library: protocols, clients, importers, simulator, health, security, SQLite/serial/crypto
crates/openlaunch-cli/    openlaunch-cli + openlaunch-sim + openlaunch-can-sim + openlaunch-doip-sim
data/                     local data (ddt4all, OBDb, OBDex, Automotive-9, …; gitignored — never pushed)
docs/                     detailed documentation (docs/README_DETAILED.md)
macros/                   example JSON service routines
openlaunch.sh             launcher that keeps the terminal window open
PLAN.md                   living plan, OEM roadmap + brand gate
VEHICLE_COVERAGE.md       vehicle coverage tracker
```

## 11. License and third-party data

OpenLaunch-TR is released under **GPL-3.0** (see [LICENSE](LICENSE)). External data and references keep their own licenses and attributions; see the source/license ledger in [PLAN.md](PLAN.md) §4 and the module source headers. Datasets under `data/` are not required to build or run the simulator.
