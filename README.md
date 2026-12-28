# OpenLaunch-TR

**An open, Rust multi-brand vehicle diagnostic engine + 2273.8 MiB offline SQLite knowledge base — simulator-first, fail-closed safety-gated, built toward professional scan-tool workflows (Launch X-431 / Autel / VCDS / MultiECUScan).**

> **Honest Status (2026-12-28, post-WP29):** OpenLaunch-TR is a **simulator-, loopback-, and protocol-proven engine**, **NOT yet a verified replacement for commercial scan tools on a real car**. **`0 / 1,837,721` database rows are verified on a physical vehicle (`vehicle_verified = 0` everywhere); `data/verified_overlay.sqlite` does not exist.** All four `WP28` branches (`wp28-1-kwp-uds-preflight`, `wp28-2-seedkey-sfd-fca`, `wp28-3-db-actuation-bridge`, `wp28-4-byo-odx-fix`) are merged into `main`; `WP29` local data/formula/topology closure is executed with deterministic gates (`verify_16gb_deterministic.py`, `url_ledger.py sync --strict`, `sync_data.py --strict`). `vLinker FS USB` CAN-FD false-positive is fixed (`false`; only `vLinker FD` / explicit CAN-FD adapters return `true`).

**English** · [Türkçe (README.tr.md)](README.tr.md) · [Long-term Roadmap & User Gaps](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md) · [WP29 Ingest Plan](docs/WP29_FULL_INGEST_AND_README_PLAN.md) · [WP28 Plan](docs/WP28_EXECUTION_PLAN.md) · [Living Plan](PLAN.md) · [Full Reference](docs/README_DETAILED.md)

---

## 1. Current State at a Glance (Exact Verified Numbers — No Fake "100%")

| Area | Status | Exact Evidence (`main` post-WP29) |
|---|---|---|
| **Core Protocols & Transports** | ✅ Sim/loopback proven | UDS ISO 14229, OBD-II J1979 (`01/02/03/04/06/07/09/0A`), ISO-TP Classic + CAN-FD, KWP2000 (`0x81/0xC1` + 2-byte ISO 14230-3 `0x14` clear), KWP1281, VW TP 2.0 read-only, DoIP, BMW ENET HSFZ, Lawicel SLCAN, J2534 v04.04 mock |
| **Safety Gates** | ✅ Fail-closed | `--mode real` (`RealReadOnly`: reads + `0x10 01/03`; `0x10 02` permanently blocked) · `--allow-clear-dtc` (SHA-256 pre-clear backup) · `--allow-write` (live-VIN backup + `PreflightProfile` `KoeoStandard >=11.8V` / `KoeoHighVoltage >=12.5V` / `KoerStationary RPM>400, coolant>=70°C` + RAII `IoControlGuard` auto `0x2F 0x00`) · token/Origin/loopback Web API · read-only `POST /mcp` |
| **WP28 (Merged)** | ✅ 4/4 merged | KWP 2-byte `0x14` + `clear-dtcs-group`; UDS `NRC 0x78` + keepalive; `PreflightProfile`; `IoControlGuard`; FCA `MM10JA` `0x27` vector `0x90987E36→0x4CA446E7`; Ford seed-key + legitimate VAG SFD `0x29 0x08`/offline user token; SQLite `routines`/`proxi` bridges (`routines-db`, `clear-dtc --group`, `synthetic_placeholder` filtered); BYO multi-byte `CODED-CONST` fix + `.odx-d` + `mcd-extract` |
| **WP29 (Executed)** | ✅ Deterministic gates pass | OBDb formula **100.0%** (`260,639/260,639`); PSA-RE formula **99.0%**; Mercedes CBF formula **62.9%**; Honda hondascan equations **29,440**; Subaru DIT PIDs **564**; `ecu_topology` **4,633** real TX/RX pairs; `ddt4all` dedup **79,384** reads / **49,225** routines / **20,159** DTCs / **5,674** enriched ECUs; **0** `"not wired"/"deferred"` QUARANTINED; `web_url_ledger` **3,534** URLs / **941** repos / **286** git clones |
| **Offline Tests & CI Gates** | ✅ Green | `cargo test --workspace --offline --locked` (core + CLI + integration), `clippy -D warnings`, `cargo build --release --offline --locked`, `test_unified_sqlite.py`, `verify_16gb_deterministic.py`, `sync_data.py --strict`, `url_ledger.py sync --strict`, `run_cross_tests.py` |
| **Real Vehicle Hardware Validation** | 🔴 **0%** | **`0 / 1,837,721` rows** have `vehicle_verified = 1`; no physical vehicle session has been promoted. |

### Exact SQLite Snapshot (`data/openlaunch_unified.sqlite` — `2273.8 MiB`, all `vehicle_verified = 0`)

| Table / Ledger | Rows | Honest Notes |
|---|---:|---|
| **`dtcs`** | **443,065** | Built-in EN/TR glossary + OEM/community DTC dictionaries (ddt4all, Arduino PSA, BMW DS2, MQB J533, openRS, etc.). |
| **`dids_pids`** | **791,507** | **708,654** rows carry a non-empty formula; per-signal OBDb rows (not squashed), PSA-RE scale/unit, CBF presentations, Subaru DIT, ddt4all reads. |
| **`routines`** | **169,985** | `49,225` ddt4all dedup routines, `2,888` PSA-RE ioctl actuator routines, `3,709` Mercedes CBF active services, `22,761` BMW UDS services, GDS4ALL/GDS routines, staged WP28 write routines; `89` synthetic placeholder rows tagged `tier='synthetic_placeholder'`. |
| **`proxi_coding`** | **103,927** | Mercedes/VAG/BMW/Ford/PSA/FCA coding; `614` Messer zones; `23` WP28 PROXI rows (33→56 byte indices). |
| **`ecus`** | **83,314** | Includes `5,674` full ddt4all ECUs with `autoidents` + full TX/RX, `9,043` BMW `ecu_hwnr` part numbers. |
| **`ecu_topology`** | **4,633** | Real TX/RX pairs across OBDb, CSS UDS, Caruspex, WiCAN, PSA-RE, PyPSADiag, Messer, ddt4all CAN/K-Line, BMW routing, Ford FORScan, gds4all commset (`85`), Lada, Renault. |
| **`can_messages`** | **130,166** | DBC + CAN frames + Google Sheets full rows (GM GMLAN/Nissan/Ford Fiesta dedup) + `225` GMLAN debug IDs. |
| **`manuals`** | **60,855** | SSP/manuals + Turkey public owner manuals + OCR schematics + adapter pinout/platform bridge guides. |
| **`seedkey_refs`** | **6,678** | UnlockECU + Mercedes CBF (`88`) + PSA-RE security access + Ford UDS Studio + VAG `.lbl` S lines + ddt4all `0x27`. |
| **`translations`** | **42,678** | Turkish Qt/Erdesigns translations. |
| **`wmi`** | **913** | World Manufacturer Identifiers. |
| **`sources`** | **12,016** | File-level provenance (`source`, `license`, `confidence`, `vehicle_verified=0`). |
| **Core 11 data tables** | **1,837,721** | Sum of `dtcs + dids_pids + routines + proxi_coding + ecus + ecu_topology + can_messages + manuals + seedkey_refs + translations + wmi`. |
| **`dataset_ledger`** | **284** | ATTACHED_SQLITE: 1 · EXTERNAL_TOOL: 34 · IN_SQLITE: 225 · NO_USABLE_DATA: 24 · **UNLINKED_DATA: 0**. |
| **`file_ledger`** | **34,019** | INGESTED: 15,014 · DUPLICATE_OF: 14,979 · NON_DATA_CODE: 3,396 · RAW_TRACE: 446 · QUARANTINED: 184; banned `not wired/deferred` QUARANTINED = **0**; `unaccounted_data_files=0`, `ingested_zero_rows=0`. Remaining QUARANTINED are genuinely empty/hollow/malformed only (164 × OBDb signalset placeholder with 0 commands/signals (hollow model metadata only); 6 × empty zero-byte CSV file (no parseable data); 5 × empty/header-only CanZE CSV (0 DTC/field rows); 3 × placeholder JSON stub `{}` (no diagnostic content; data lives in sibling TXT/wiki files); 2 × registered source canze_spring_fields_csv produced 0 SQLite rows (empty/unsupported format)). |
| **`web_url_ledger`** | **3,534** | 941 repo slugs · 286 `.git` clones · statuses CHECKED_NO_DATA: 2,974, DOWNLOADED_INGESTED: 387, DOWNLOADED_TOOL_OR_REF: 173; `docs/WEB_URL_LEDGER_SUMMARY.md` regenerated by `url_ledger.py sync --strict`. |

---

## 2. Quick Start (Simulator & Offline — No Hardware Needed)

```sh
cargo build --workspace --release --offline --locked
./target/release/openlaunch-cli brands
./target/release/openlaunch-cli auto-connect
./target/release/openlaunch-cli scan vag --from-db
./target/release/openlaunch-cli health renault --from-db
./target/release/openlaunch-cli live-db fiat dpf
./target/release/openlaunch-cli routines-db fiat --category oil
./target/release/openlaunch-cli clear-dtc --group all --dry-run
./target/release/openlaunch-cli data-status
./target/release/openlaunch-cli doctor fiat
./target/release/openlaunch-cli doctor opel
python3 tools/url_ledger.py check https://github.com/prototux/PSA-RE
python3 tools/verify_16gb_deterministic.py
```

---

## 3. Purchased Hardware Capability & Limit Matrix

| Hardware | Physically Opens (`✅`) | Hard Limits (`❌`) |
|---|---|---|
| **Vgate vLinker FS USB** *(STN2120 class)* | HS-CAN `6/14` (11/29-bit ISO-TP), Ford MS-CAN `3/11` via `STP53`, K-Line Pin `7`, J1850 PWM/VPW, FEPS `18V` Pin `13` | **NO CAN-FD** (Classic CAN 2.0B; `elm327.rs::stn_adapter_supports_can_fd` now returns `false` — only `vLinker FD` / explicit CAN-FD adapters return `true`) · NO GM SW-CAN Pin `1` · NO DoIP/ENET · NO SGW bypass · NO raw VAG KWP1281 |
| **MultiECUScan 6-Piece Colored Set (`A1–A6`)** | `A1` Green K-Line ABS/EPS/Xenon · `A2` Red legacy K-Line Airbag · `A3` Yellow FCA B-CAN 50k body/cluster/PROXI · `A4` Purple Alfa 159/Brera/Delta TPMS & Thesis EPB · `A5` Blue secondary MS/BH-CAN (Giulia/Stelvio/500X/Renegade/Tipo-Egea/Ducato MCA) · `A6` Grey secondary HS-CAN C2-CAN (Giulia/Stelvio/500X/Renegade/Ducato 290MCA ABS/Tonale) | Does **NOT** bypass 2018+ FCA `12+8` SGW · NOT for PSA/Opel (incl. `Doblo K9`/`Combo E`) · no CAN-FD/SW-CAN/DoIP |
| **Delphi DS150E** *(reference comparator)* | Independent Windows benchmark tool | NO OpenLaunch driver (proprietary STM32 framing); local `erdesigns` catalog has synthetic placeholder IDs quarantined as `tier='synthetic_placeholder'` |
| **Cables still needed** | FCA `12+8` SGW; Renault/Dacia `16+32` SGW; FTDI `FT232RL` KKL 409.1 (`<2004` VAG KWP1281); BMW ENET (`--enet`); GM SW-CAN adapter; CAN-FD adapter (`vLinker FD`/CANable 2.0 FD) | — |

`doctor fiat` / `doctor opel` / `doctor ford` / `doctor toyota` / `doctor renault` wire the WP29 pinout and platform-twin guides: **Doblo K9 = PSA EMP2**; **Movano C = Fiat Ducato X290 + FCA `12+8` SGW**; **Corsa F / Astra L / Mokka B / Combo E = PSA**; **Transit Connect 2022+ = VW MQB + SFD**; **Townstar = Renault `16+32` SGW**; **Proace = PSA**.

### Hard Proprietary / Cryptographic Limits (No Bypass)
- FCA `12+8` SGW (2018+), Renault/Dacia `16+32` SGW (2019/2020+), VAG SFD1/SFD2 (VW HSM PKI — user-supplied legitimate token only), BMW NCD 2.0 (2022+), Mercedes EZS167/ZenZefi, HKMC ICU/CGW SGW, closed OEM databases (Fiat MJD/EDC17, Ford `0x31`, Toyota `.ddb`, BMW `.prg`, Togg zero OEM data).
- All software guarantees are `vehicle_verified: false`; real ECU/bench validation is still required.

---

## 4. 12-Brand × 4-Era Honest Capability Matrix

> Badges: `✅` protocol/sim/cross-test proven (`vehicle_verified: false`) · `🟡` local data ready/unverified on real car · `🔴` physical SGW/SFD2/closed OEM/missing transport limit.
> Per-brand-group SQLite counts are `(dtcs / dids_pids / routines / proxi_coding / ecu_topology)` from this exact DB.

| Brand Group | `<2004` (K-Line / Legacy) | `2004–2017` (CAN / UDS) | `2018–2023` (SGW / SFD1) | `2024–2026` (SFD2 / CAN-FD / DoIP) |
|---|---|---|---|---|
| **Renault / Dacia** `(23,825 / 180,052 / 36,340 / 1,246 / 316)` | 🟡 KWP read · ✅ 2B `0x14` clear fixed (WP28) + KOEO preflight | ✅/🟡 UDS read/clear + ddt4all reads/routines indexed (`79,384`/`49,225` global) | 🟡 Read open · 🔴 **`16+32` SGW** required for clear/write | 🔴 SGW + CAN-FD (`vLinker FS` N/A) |
| **Fiat / Alfa / Jeep / Tofaş** `(1,591 / 12,725 / 609 / 196 / 153)` | 🟡 KWP + `A1/A2` · 🔴 pre-OBD Tofaş | ✅/🟡 29-bit UDS + `A3/A5/A6` + 56 PROXI indices · 🔴 MJD/EDC17 `0x31` closed | 🟡 Read open · 🔴 **`12+8` SGW** for clear/PROXI | 🟡 **Doblo K9 = PSA EMP2** (no `A3`) · 🔴 Tonale/600 SGW + CAN-FD |
| **VAG (VW/Audi/Škoda/SEAT)** `(15,569 / 98,898 / 294 / 22,081 / 293)` | 🟡 KWP1281 (`FT232RL KKL` required, not `vLinker FS`) | ✅/🟡 TP2.0 read + UDS topology + 485 Simos18 params | ✅/🟡 `0x19`/`0x22` open (hood open) · 🟡 `0x14` · 🔴 **SFD1** for `0x2E`/`0x31` | 🟡 Read open · 🔴 **SFD2** + CAN-FD/DoIP |
| **Ford** `(8,886 / 16,715 / 298 / 9,073 / 354)` | 🟡 J1850/ISO9141 + OBD `04` | ✅/🟡 HS+MS-CAN (`vLinker FS`) + As-Built `[67]xx` expanded + 6xx blocks | 🟡 Classic CAN read/clear · **Transit Connect 2022+ = VW MQB + SFD** · 🔴 HMAC `0x27` | 🔴 CAN-FD + GWM (`vLinker FS` N/A) |
| **PSA & Opel** `(71,152 / 35,313 / 3,791 / 3,770 / 546)` | 🟡 K-Line Pin 7 + WP28 2B `0x14` | **GM-Opel:** HS-CAN only (🔴 no SW-CAN Pin 1) · **PSA:** ✅/🟡 486 ECUs + 2,888 ioctl routines + formula/unit restored | ✅/🟡 **Corsa F/Astra L/Mokka B/Combo E = PSA EMP2** · **Movano C = Fiat Ducato X290 (`12+8`)** | 🔴 STLA Medium CAN-FD + cloud auth |
| **Hyundai / Kia** `(9,291 / 95,002 / 32,702 / 0 / 245)` | 🟡 KWP + SIMK43 | ✅/🟡 HKMC CAN + gds4all `18,494` live nodes / routines | 🟡 Classic CAN read + EV BMS · 🔴 2021+ ICU SGW / CAN-FD | 🔴 ccNC CAN-FD + DoIP + SGW |
| **Toyota / Lexus** `(11,535 / 50,331 / 254 / 31 / 159)` | 🟡 ISO9141 · 🔴 M-OBD | ✅/🟡 extended addressing + hybrid PIDs · **Proace = PSA EMP2** · 🔴 `.ddb` closed | ✅/🟡 TNGA hybrid/EV · 🔴 GTS+ closed | 🟡 Classic CAN · 🔴 CAN-FD / SecOC / GTS+ |
| **Mercedes / Smart** `(13,336 / 40,387 / 7,396 / 23,833 / 139)` | 🟡 Pin 7 only · 🔴 38-pin/multi-K | ✅/🟡 21 CBF (formula **62.9%**, `3,709` routines, `88` keys) + IC204 | 🟡 Read + DoIP · 🔴 EZS167/ZenZefi | 🔴 DoIP v3 TLS + ZenZefi |
| **BMW / MINI** `(100,337 / 47,409 / 70,123 / 20,379 / 1,072)` | 🟡 Pin 7 OBD · 🔴 DS2 / Pin 7+8 | ✅/🟡 E-ser D-CAN + **F-ser `--enet`** + bmw.sqlite (`22,761` UDS routines, `9,043` HWNR) | ✅/🟡 ENET/DoIP read/clear · 🔴 Secure Coding 2.0 (2022+) | 🟡 DoIP/ENET read · 🔴 NCD 2.0 |
| **Honda** `(37,153 / 38,934 / 203 / 28 / 103)` | 🟡 ISO9141 · 🔴 3-pin | ✅/🟡 29-bit `18DAxxF1` + `29,440` conversion equations · 🔴 HDS closed | ✅/🟡 29-bit e:HEV · 🔴 i-HDS closed | 🔴 2023+ BOSCH CAN-FD + SGW |
| **Nissan** `(9,826 / 32,345 / 11,570 / 4,433 / 197)` | 🟡 EOBD · 🔴 14-pin DDL1 | ✅/🟡 ddt4all reads + Leaf | 🟡 Read · **2020+/Townstar = `16+32` SGW** | 🔴 SGW + CAN-FD |
| **Chery / MG / BYD / Togg** `(127 / 8,433 / 95 / 17 / 105)` | — | — | 🟡 Chery/MG/BYD local DIDs/DTCs · 🔴 P1 DTCs/writes closed | 🔴 **Togg T10X/T10F: `0` OEM DTC/DID/ECU** (paid RMI only) · CAN-FD/SGW |

---

## 5. Remaining Honest Gaps & Verification Gates

1. **Real-vehicle validation remains 0%** (`vehicle_verified = 0` everywhere; no promoted `verified_overlay.sqlite`).
2. **Physical/cryptographic gates** listed above cannot be removed by software; `--mode real` (`RealReadOnly`), MCP read-only, and permanent `0x10 0x02` block are intentionally unchanged.
3. **Deterministic local proof gates** (run after any data change):
   ```sh
   python3 -B tools/sync_data.py --strict
   python3 tools/url_ledger.py sync --strict
   python3 -B tools/verify_16gb_deterministic.py
   python3 -B tools/test_unified_sqlite.py
   cargo test --workspace --offline --locked
   cargo clippy --workspace --all-targets --offline --locked -- -D warnings
   cargo build --workspace --release --offline --locked
   data/test_tools/.venv/bin/python tools/run_cross_tests.py
   ```
4. **No fake "100%"**: every imported row keeps `source`, `license`, `confidence`, `vehicle_verified: false`; synthetic placeholders are tagged `tier='synthetic_placeholder'` and excluded from live execution.

## 6. Documentation Map & License

- [README.tr.md](README.tr.md) — Turkish mirror · [docs/LONG_TERM_ROADMAP_AND_USER_HELP.md](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md) · [PLAN.md](PLAN.md) · [docs/WP29_FULL_INGEST_AND_README_PLAN.md](docs/WP29_FULL_INGEST_AND_README_PLAN.md) · [docs/WP28_README_TRUTH_MATRIX.md](docs/WP28_README_TRUTH_MATRIX.md) · [docs/WEB_URL_LEDGER_SUMMARY.md](docs/WEB_URL_LEDGER_SUMMARY.md) · [docs/DATA_INVENTORY_REPORT.md](docs/DATA_INVENTORY_REPORT.md)
- Personal, non-commercial project under **GPL-3.0**. Third-party datasets live only under gitignored `data/` (`git ls-files data/` == `0`); `Cargo.toml`/`Cargo.lock` remain intact.
