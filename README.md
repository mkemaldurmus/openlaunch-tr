# OpenLaunch-TR

**An open, std-first Rust multi-brand vehicle diagnostic engine + 1.65 GiB offline SQLite knowledge base — simulator-first, fail-closed safety-gated, built toward professional scan-tool workflows (Launch X-431 / Autel / VCDS / MultiECUScan).**

> **Honest Status (`main` @ `a44fe14`, post-WP27):** OpenLaunch-TR is a **simulator-, loopback-, and protocol-proven engine**, **NOT yet a verified replacement for commercial scan tools on a real car**. **`0 / 1,310,839` database rows are verified on a physical vehicle (`vehicle_verified = 0` everywhere).** Four completed `WP28` code branches are pushed on GitHub awaiting merge into `main`; `WP29` data/formula/topology fixes are fully audited and planned next.

**English** · [Türkçe (README.tr.md)](README.tr.md) · [Long-term Roadmap & User Gaps](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md) · [WP29 Full Ingest Plan](docs/WP29_FULL_INGEST_AND_README_PLAN.md) · [WP28 Plan](docs/WP28_EXECUTION_PLAN.md) · [Living Plan](PLAN.md) · [Full Reference](docs/README_DETAILED.md)

---

## 1. Current State at a Glance (Exact Verified Numbers — No Fake "100%")

| Area | Status | Exact Evidence (`main` post-WP27) |
|---|---|---|
| **Core Protocols & Transports** | ✅ Sim/loopback proven | UDS (ISO 14229), OBD-II J1979 (`01/02/03/04/06/07/09/0A`), ISO-TP (Classic + CAN-FD), KWP2000 (`0x81/0xC1`), KWP1281 (sim/PTY), VW TP 2.0 read-only (`--tp20`), DoIP (UDP discovery + TCP + OEM LAs), BMW ENET HSFZ (`--enet`, TCP `6801` / UDP `6811`), Lawicel SLCAN (`11/29-bit`), J2534 v04.04 (mock C DLL) |
| **Safety Gates** | ✅ Fail-closed | `--mode real` (`RealReadOnly`: `0x10 01/03` + reads; `0x10 02` programming permanently blocked) · `--allow-clear-dtc` (mandatory SHA-256 pre-clear backup) · `--allow-write` (live-VIN backup + KOEO `>=11.8V / 0 RPM`) · auto `sessions/<date>_<vin>.jsonl/.candump` · token/Origin/loopback Web API · read-only `POST /mcp` |
| **Workshop & DB CLI/Web (WP25–WP27)** | ✅ On `main` | `scan --from-db`, `health --from-db`, `live-db`, `dtc-detail --from-db`, `fault-vs-live`, `flight-record`, `report-diff`, `auto-connect`, `verify-session --promote`, inline SGW/SFD warning, Topology Tree Web UI + 4–8ch chart/CSV, `byo-import` |
| **WP28 (Active Write, KWP Fix, Seed-Key, ODX)** | 🟡 **4/4 branches pushed, NOT merged yet** | `wp28-1-kwp-uds-preflight` (`78d3d64`) · `wp28-2-seedkey-sfd-fca` (`a674120`) · `wp28-3-db-actuation-bridge` (`2c64803`) · `wp28-4-byo-odx-fix` (`9a6275b`) |
| **WP29 (Local Field/Formula/Topology Closure)** | 🟡 **Audited (6/6 docs), NOT executed yet** | Fixes dropped `OBDb` (`160K+`), `psa-re` (`19K`), `cbf_parsed` (`17K`), `hondascan` (`3.6K`), `subaru-dit` (`564`) formulas; expands `ecu_topology` `401 → 3,000+`; dedup `ddt4all` `0x14/0x2E/0x2F/0x31/autoidents`; ingests ~600 `"not wired"` files; adds `web_url_ledger` (`1,323` URLs / `599` repos) |
| **Offline Tests & CI Gates** | ✅ Green | `cargo test --workspace --offline --locked`: **`1,102 passed, 0 failed, 1 ignored`** (`core` 933 + `cli` 125 + integration 44) · `clippy -D warnings` clean · `test_unified_sqlite.py`: **`810/810 PASS`** · `run_cross_tests.py`: **`139/139 PASS, 0 SKIP`** |
| **Real Vehicle Hardware Validation** | 🔴 **0%** | **`0 / 1,310,839` rows** have `vehicle_verified = 1`. `data/verified_overlay.sqlite` does not exist yet. |

### Exact SQLite Snapshot (`data/openlaunch_unified.sqlite` — `1,646.8 MiB`)

| Table / Ledger | Rows | `vehicle_verified = 1` | Honest Notes |
|---|---:|---:|---|
| **`dtcs`** | **333,112** | **0** | `description_tr`: `109,067` (**32.7%**); `title_tr`: `34,365` (**10.3%**). Built-in `dtc.rs`: `9,536` EN/TR pairs. |
| **`dids_pids`** | **572,082** | **0** | **Known WP29 gap:** `OBDb` / `psa-re` / `cbf_parsed` / `hondascan` formulas dropped to `NULL`; `2,888` PSA-RE IOCTLs sit here instead of `routines`. |
| **`routines`** | **85,718** | **0** | `46,995` BMW SGBD job names, `32,702` Hyundai/Kia GDS4ALL metadata, `1,472` PSA-RE real routines, `3,978` unverified (**contains `erdesigns` `0x0301..0x0305` synthetic placeholders — quarantined in WP28/WP29**). `ddt4all` (`1.22M`) & `cbf_parsed` (`3,682`) commands on disk await WP29 indexing. |
| **`proxi_coding`** | **89,633** | **0** | Mercedes `23,873`, VAG `25,875`, BMW `20,383`, Ford `6,406`, PSA/Opel/Fiat `7,236` (`33` PROXI bytes; `+23` WP28 staged -> `56`). |
| **`ecus`** | **63,851** | **0** | ECU metadata & part references. |
| **`ecu_topology`** | **401** | **0** | Real TX/RX pairs across 17 brands (**WP29 expands to `3,000+`** from already-on-disk datasets). |
| **`can_messages`** | **55,885** | **0** | Read-only DBC / CAN frame definitions. |
| **`manuals`** | **60,697** | **0** | SSP manifests, repair docs, public TR owner's manuals. |
| **`seedkey_refs`** | **5,869** | **0** | Mercedes `3,040`, Generic `2,677`, PSA `139`, Ford `7`, Toyota `5`, Chrysler `1`. |
| **`translations`** | **42,678** | **0** | `41,248` Turkish (`tr`) entries. |
| **`wmi`** | **913** | **0** | World Manufacturer Identifiers. |
| **`sources`** | **11,407** | **0** | File-level provenance records. |
| **`bmw.sqlite` (read-only ATTACH)** | **112,306** *(indexed)* | **0** | `653 MiB` sidecar (`6.15M` internal non-FTS rows). |
| **`dataset_ledger`** | **284 / 284** | — | `IN_SQLITE: 219` · `ATTACHED_SQLITE: 1` · `EXTERNAL_TOOL: 39` · `NO_USABLE_DATA: 25` · **`UNLINKED_DATA: 0`**. |
| **`file_ledger`** | **34,019** | — | `INGESTED: 13,683` · `DUPLICATE_OF: 14,986` · `NON_DATA_CODE: 3,390` · `RAW_TRACE: 413` · `QUARANTINED: 1,547` *(~600 `"not wired"` files to be closed in WP29)*. |

---

## 2. Quick Start (Simulator & Offline — No Hardware Needed)

```sh
cargo build --workspace --release --offline --locked
./target/release/openlaunch-cli brands
./target/release/openlaunch-cli auto-connect                  # prioritize vLinker FS USB / OBDLink EX
./target/release/openlaunch-cli scan vag --from-db            # read-only DB topology scan (sim)
./target/release/openlaunch-cli health renault --from-db      # JSON + printable HTML report
./target/release/openlaunch-cli live-db fiat dpf              # search & poll real OEM DIDs from SQLite
./target/release/openlaunch-cli search P0100 --brand bmw --kind dtc --limit 5
./target/release/openlaunch-cli data-status                   # ledger & freshness check
./target/release/openlaunch-cli doctor fiat                   # SGW/SFD + colored adapter cable guide
./target/release/openlaunch-cli web 127.0.0.1:8080            # Web GUI (http://127.0.0.1:8080/)
```

---

## 3. What Remains Missing (Honest Engineering & Hardware List)

### Software Gaps (Already Planned in `wp28-*` / `WP29`)
1. **Merge `wp28-1..4` into `main`:**
   - Fix `KwpClient::clear_dtcs()` (currently sends 4B `[0x14, 0xFF, 0xFF, 0xFF]` instead of ISO 14230-3 2B `[0x14, 0xFF, 0x00]`).
   - Connect `functions.rs` / `actuation.rs` (currently simulator-only `crate::sim::*`) to real SQLite `routines` (`routines-db`, `clear-dtc --group`, `PreflightProfile` `KOEO`/`>=12.5V`/`KOER`, RAII `IoControlGuard`).
   - Merge FCA `MM10JA` + Ford `sid206`/`F111` `0x27` seed-key + legitimate VAG SFD `0x29 0x08` / user-token flow.
   - Merge `tools/byo_import.py` 16-bit `CODED-CONST` truncation fix + `.odx-d` + `mcd-extract` ASAM MCD-JSON bridge.
2. **Execute `WP29` (`docs/WP29_FULL_INGEST_AND_README_PLAN.md`):**
   - Restore dropped formulas/units/enums (`OBDb` 160K+, `psa-re` 19K, `cbf_parsed` 17K, `hondascan` 3.6K, `subaru-dit` 564).
   - Expand `ecu_topology` (`401 → 3,000+` real TX/RX pairs).
   - Deduplicated `ddt4all` ingestion (`0x14`/`0x2E`/`0x2F`/`0x31`/`autoidents`).
   - Ban `"not wired"` / `"deferred"` `QUARANTINED` entries in `sync_data.py --strict` (~600 real files).
   - Build `web_url_ledger` (`1,323` unique scanned URLs / `599` repos) so no agent ever re-scans the same URL.
   - Fix `elm327.rs::stn_adapter_supports_can_fd` false positive (`Vgate vLinker FS USB` is Classic CAN 2.0B, **NOT** CAN-FD!).
   - Quarantine all synthetic placeholders (`erdesigns` `0x0301..0x0305`, `openRS_` `CAN_0XTBD_*`, `beemuu` placeholder, `zoeweb` `DUMMY`, `mazda3` `DUMMY`).

### Hardware Capability Matrix (Your Kit vs. Extra Cables)

| Hardware | Physically Opens (`✅`) | Cannot Open (`❌`) |
|---|---|---|
| **Vgate vLinker FS USB** *(purchased)* | HS-CAN `6/14` (11/29-bit full ISO-TP buffer) · Ford MS-CAN `3/11` (auto `STP53`) · K-Line Pin `7` (`ATSP3/4/5`) · J1850 PWM/VPW · FEPS `18V` Pin `13` | **NO CAN-FD** (2023+ Ford V710/V769/P703, HKMC ccNC, Honda 2023+, Duster III) · **NO GM SW-CAN Pin `1`** (33.3k body/IPC on 2004–2019 Opel) · **NO DoIP / BMW ENET** · **NO VAG KWP1281** · **NO SGW bypass** |
| **MultiECUScan 6-Piece Colored Set (`A1–A6`)** *(purchased)* | `A1` Green (K-Line ABS/EPS) · `A2` Red (K-Line Airbag) · **`A3` Yellow (FCA B-CAN 50k BCM/IPC/PROXI)** · `A4` Purple (hood) · **`A5` Blue (Egea/Tipo/Ducato MCA/Giulia CAN-C2/ADAS)** · **`A6` Grey (Ducato MCA/500X/Renegade chassis/EPS/ABS)** | **Does NOT bypass 2018+ FCA `12+8` SGW** · **NOT for PSA/Opel** (incl. Doblo K9 / Combo E) |
| **Delphi DS150E** *(existing)* | Independent Windows benchmark/comparison tool | **NO OpenLaunch TR driver** (proprietary STM32 Autocom protocol) |
| **Future Optional Cables** | `FCA 12+8` SGW bypass · `Renault 16+32` SGW bypass · `FTDI FT232RL KKL 409.1` (`<2004` VAG KWP1281) · `BMW ENET` (`--enet`) · `GM SW-CAN` (`vLinker MC+`/`MS` or `OP-COM`) · `CAN-FD` VCI | — |

### Hard Proprietary / Cryptographic Limits (No Bypass — Legitimate Access Only)
See full details & technical names in **[docs/LONG_TERM_ROADMAP_AND_USER_HELP.md](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md)**:
- **VAG SFD1 (2020–2023) & SFD2 (2024+ UNECE R155/R156):** `0x19` read & `0x14` clear open (hood open); `0x2E`/`0x31` require VW-signed PKI token (`0x29`). Zero public bypasses.
- **FCA `12+8` SGW (2018+) & Renault/Nissan `16+32` SGW (2019/2020+):** Physical bypass cable or OEM auth required for clears/writes.
- **BMW NCD 2.0 (2021+), Mercedes EZS167/ZenZefi (2018+), HKMC ICU/CGW SGW (2021+):** Server-signed writes.
- **Closed OEM Databases (BYO ready):** VAG ODIS `.odx-d`/`.pdx`, Toyota Techstream `*.ddb`, BMW ISTA `.prg` BEST2, Mercedes `.cbf`/`.smr-d`, Fiat `MJD 6F3/8F3/9DF` & `EDC17C69` `0x31` hex, Ford `0x31` RIDs, Opel `$AE`/`$3B`, **Togg T10X/T10F** (`0` OEM DTC/DID/topology — paid `technical-portal` RMI only).

---

## 4. Year-by-Year × 12 Brand Groups Honest Capability Matrix

> `✅` = Protocol proven in sim/cross-test (`vehicle_verified: false`) · `🟡` = Data ready locally / unverified on real car or awaits `WP28`/`WP29` · `🔴` = Physical SGW / SFD / missing cable / closed OEM database

| Brand Group | `<2004` (K-Line / Legacy) | `2004–2017` (CAN / UDS) | `2018–2023` (SGW / SFD1) | `2024–2026` (SFD2 / CAN-FD / DoIP) |
|---|---|---|---|---|
| **Renault / Dacia** | 🟡 KWP read · 🔴 2B `0x14` (`wp28-1`) | ✅/🟡 UDS read/clear + `137K` DID + `1.22M` `ddt4all` cmds (`WP29`) | 🟡 Read open · 🔴 **`16+32` SGW** for clear/write | 🔴 SGW + CAN-FD (`vLinker FS` N/A) |
| **Fiat / Alfa / Jeep / Tofaş** | 🟡 KWP + `A1/A2` · 🔴 pre-OBD Tofaş | ✅/🟡 29-bit UDS + `A3/A5/A6` · 🟡 `33→56` PROXI (`WP29`) · 🔴 `MJD`/`EDC17` `0x31` closed | 🟡 Read open · 🔴 **`12+8` SGW** for clear/PROXI | 🟡 **Doblo K9 = PSA EMP2** (no `A3`!) · 🔴 Tonale/600 SGW + CAN-FD |
| **VAG (VW/Audi/Škoda/SEAT)** | 🟡 KWP1281 (`FT232RL KKL` req, NOT `vLinker FS`) | ✅/🟡 TP2.0 read (`--slcan`/`--can`) + UDS `92` topo · 🔴 ODX closed (BYO) | ✅/🟡 **`0x19`/`0x22` open (hood open)** · 🟡 `0x14` · 🔴 **SFD1** for `0x2E`/`0x31` | 🟡 Read open (hood open) · 🔴 **SFD2** + CAN-FD/DoIP |
| **Ford** | 🟡 J1850/ISO9141 + OBD `04` | ✅/🟡 **HS+MS-CAN (`vLinker FS` native!)** + `2,979` As-Built · 🔴 `0x31` closed | 🟡 Classic CAN read/clear · **Connect `2022+` = VW MQB + SFD** · 🔴 HMAC `0x27` | 🔴 **CAN-FD + GWM** (`V710`/`V769`/`P703` — `vLinker FS` N/A) |
| **PSA & Opel** | 🟡 K-Line Pin 7 (`wp28-1` 2B `0x14`) | **GM-Opel:** HS-CAN only (🔴 no SW-CAN Pin 1 on `vLinker FS`) · **PSA:** ✅/🟡 `486` ECUs + `139` keys + `2,888` IOCTLs | ✅/🟡 **Corsa F/Astra L/Mokka B/Combo E = PSA EMP2** · **Movano C = Fiat Ducato X290 (`12+8`)** | 🔴 STLA Medium CAN-FD + cloud auth |
| **Hyundai / Kia** | 🟡 KWP + `SIMK43` | ✅/🟡 `i20`/HKMC CAN + `32.7K` `gds4all` routines | 🟡 Classic CAN read + EV BMS · 🔴 `2021+` ICU SGW / CAN-FD | 🔴 **ccNC CAN-FD + DoIP + SGW** |
| **Toyota / Lexus** | 🟡 ISO9141 (`90.8%` TR DTC) · 🔴 M-OBD | ✅/🟡 `0x750` ext-addr + Hybrid PIDs · **Proace = PSA EMP2** · 🔴 `.ddb` closed | ✅/🟡 TNGA Hybrid/EV · 🔴 GTS+ closed | 🟡 Classic CAN · 🔴 CAN-FD / SecOC / GTS+ |
| **Mercedes / Smart** | 🟡 Pin 7 only · 🔴 38-pin / multi-K | ✅/🟡 `21` `.cbf` (`3,682` cmds -> `WP29`) + `IC204` `0x27` | 🟡 Read + DoIP (`--doip`) · 🔴 EZS167/ZenZefi | 🔴 DoIP v3 TLS + ZenZefi |
| **BMW / MINI** | 🟡 Pin 7 OBD · 🔴 DS2 / Pin 7+8 bridge | ✅/🟡 E-ser D-CAN + **F-ser `--enet`** + `653 MiB` `bmw.sqlite` | ✅/🟡 **ENET/DoIP** read/clear · 🔴 Secure Coding 2.0 (~`2022+`) | 🟡 DoIP/ENET read · 🔴 **NCD 2.0** |
| **Honda** | 🟡 ISO9141 · 🔴 3-pin | ✅/🟡 29-bit `18DAxxF1` + `37K` DTC · 🔴 HDS closed | ✅/🟡 29-bit e:HEV · 🔴 i-HDS closed | 🔴 `2023+` BOSCH CAN-FD + SGW |
| **Nissan** | 🟡 EOBD · 🔴 14-pin DDL1 | ✅/🟡 `20/22` `ddt4all` projects + Leaf | 🟡 Read · **`2020+`/Townstar = `16+32` SGW** | 🔴 SGW + CAN-FD |
| **Chery / MG / BYD / Togg** | — | — | 🟡 Chery (`229` DID) / MG (`21` topo, `2.3K` DID) / BYD (`1.58K` DID) · 🔴 `P1` DTCs & writes closed | 🔴 **Togg T10X/T10F: `0` DTC/DID/ECU** (paid RMI only) · CAN-FD/SGW |

> Full 12×4 detailed breakdown with SQLite counts per brand: **[docs/WP28_README_TRUTH_MATRIX.md](docs/WP28_README_TRUTH_MATRIX.md)**

---

## 5. Documentation Map

- **[README.tr.md](README.tr.md)** — Turkish mirror of this README
- **[docs/LONG_TERM_ROADMAP_AND_USER_HELP.md](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md)** — Phased roadmap, honesty audit, and exact encrypted/token/OEM items you can supply legitimately
- **[docs/WP29_FULL_INGEST_AND_README_PLAN.md](docs/WP29_FULL_INGEST_AND_README_PLAN.md)** — Next execution plan (formula recovery, `ecu_topology` `401→3,000+`, banning `"not wired"`, `web_url_ledger`)
- **[docs/WP28_EXECUTION_PLAN.md](docs/WP28_EXECUTION_PLAN.md)** — Active write/service/routine/preflight/ODX architecture (`wp28-1..4`)
- **[docs/WP28_README_TRUTH_MATRIX.md](docs/WP28_README_TRUTH_MATRIX.md)** — Detailed EN + TR brand×year engineering matrix
- **[docs/WP29_AUDIT_LOCAL_EURO_OEM.md](docs/WP29_AUDIT_LOCAL_EURO_OEM.md)** & **[docs/WP29_AUDIT_LOCAL_ASIAN_GLOBAL.md](docs/WP29_AUDIT_LOCAL_ASIAN_GLOBAL.md)** — Zero-assumption 7-dimension local data audits
- **[docs/WP29_HUNT_EURO_LCV_YEARS.md](docs/WP29_HUNT_EURO_LCV_YEARS.md)** & **[docs/WP29_HUNT_ASIAN_FORD_YEARS.md](docs/WP29_HUNT_ASIAN_FORD_YEARS.md)** — Multi-channel year-by-year European/LCV/Ford/Asian/EV research
- **[docs/WP28_HUNT_VAG_SFD.md](docs/WP28_HUNT_VAG_SFD.md)** · **[docs/WP28_HUNT_PROXI_235.md](docs/WP28_HUNT_PROXI_235.md)** · **[docs/WP28_HUNT_VAG_ODX_OPEN.md](docs/WP28_HUNT_VAG_ODX_OPEN.md)** · **[docs/WP28_HUNT_WRITE_SERVICE_ROUTINES.md](docs/WP28_HUNT_WRITE_SERVICE_ROUTINES.md)**
- **[PLAN.md](PLAN.md)** — Full living engineering ledger · **[VEHICLE_COVERAGE.md](VEHICLE_COVERAGE.md)** — Vehicle tracker · **[docs/README_DETAILED.md](docs/README_DETAILED.md)** — Legacy full CLI reference

## 6. License & Data Policy

OpenLaunch-TR is **personal, non-commercial**, released under **GPL-3.0** ([LICENSE](LICENSE)). Third-party datasets live solely under gitignored `data/` (`git ls-files data/` = `0`), keeping `source`, `license`, `confidence`, and `vehicle_verified: false` provenance.
