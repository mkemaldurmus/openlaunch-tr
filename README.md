# OpenLaunch-TR

[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-offline%20%2F%20locked-orange)
![Platforms](https://img.shields.io/badge/platform-Linux%20%7C%20Windows-lightgrey)
![Vehicle verified](https://img.shields.io/badge/vehicle__verified-0%25-red)
![CI](https://github.com/mkemaldurmus/openlaunch-tr/actions/workflows/ci.yml/badge.svg)

**An open, Rust multi-brand vehicle diagnostic engine + offline SQLite knowledge base — simulator-first, fail-closed safety-gated, built toward professional scan-tool workflows (Launch X-431 / Autel / VCDS / MultiECUScan).**

> **Honest status (2026-12-28):** OpenLaunch-TR is **simulator-, loopback-, and protocol-proven**, **not yet a verified replacement for commercial scan tools on a real car**. **`0 / 1,837,721` database rows are verified on a physical vehicle (`vehicle_verified = 0` everywhere); `data/verified_overlay.sqlite` does not exist.** WP28 branches, WP29 local data/formula/topology closure, and WP30 SFD2/J2534-2 work are integrated on `main`; safety gates remain fail-closed.

**English** · [Türkçe](README.tr.md) · [Hardware & Cables](docs/HARDWARE_AND_CABLES.md) · [Verification & CI](docs/VERIFICATION.md) · [Detailed Reference](docs/README_DETAILED.md) · [Roadmap & User Help](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md) · [Living Plan](PLAN.md) · [Data Inventory](docs/DATA_INVENTORY_REPORT.md) · [URL Ledger](docs/WEB_URL_LEDGER_SUMMARY.md)

## Contents

1. [What is OpenLaunch-TR?](#1-what-is-openlaunch-tr)
2. [Architecture at a glance](#2-architecture-at-a-glance)
3. [Quick start](#3-quick-start)
4. [Safety model](#4-safety-model)
5. [Offline data & deterministic proof](#5-offline-data--deterministic-proof)
6. [Brand coverage matrix](#6-brand-coverage-matrix)
7. [Hardware & cables](#7-hardware--cables)
8. [Tests, CI & verification](#8-tests-ci--verification)
9. [Documentation & source map](#9-documentation--source-map)
10. [License & honest limits](#10-license--honest-limits)

---

## 1. What is OpenLaunch-TR?

OpenLaunch-TR is a local-first vehicle diagnostics toolkit written in Rust with a Python stdlib data pipeline:

- **Protocol engine** in [`crates/openlaunch-core`](crates/openlaunch-core/src/): UDS (ISO 14229), OBD-II (SAE J1979), KWP2000/KWP1281, VW TP 2.0, ISO-TP Classic + CAN-FD, DoIP, BMW ENET HSFZ, Lawicel SLCAN, ELM327/STN, Linux SocketCAN, J2534 v04.04.
- **CLI + Web GUI + read-only MCP** in [`crates/openlaunch-cli/src/main.rs`](crates/openlaunch-cli/src/main.rs): simulation, read-only diagnostics, gated clear/write/routines, session logging, DB-driven scans, BYO import.
- **Offline knowledge base**: `data/openlaunch_unified.sqlite` (2273.8 MiB, gitignored) built from local corpora and your own BYO files; every row keeps provenance and `vehicle_verified: false`.
- **Deterministic proof gates**: formula/topology/ledger checks in [`tools/verify_16gb_deterministic.py`](tools/verify_16gb_deterministic.py), [`tools/sync_data.py`](tools/sync_data.py), and [`tools/url_ledger.py`](tools/url_ledger.py).

**What it is not:** not a magic SGW/SFD2 bypass, not a pirated OEM database, and not a real-car-verified replacement for commercial tools. Physical gateways and cryptographic locks are documented honestly in [Hardware & Cables](docs/HARDWARE_AND_CABLES.md).

## 2. Architecture at a glance

```mermaid
flowchart LR
    subgraph Entry["Entry points"]
        CLI["openlaunch-cli<br/>JSON commands + REPL"]
        WEB["Web GUI<br/>read-only POST /mcp"]
    end
    subgraph Core["openlaunch-core"]
        SAFE["Safety gates<br/>RealReadOnly · ClearDTC · RealWrite"]
        PROTO["Protocols<br/>UDS · OBD-II · KWP · TP2.0<br/>ISO-TP · DoIP · HSFZ · SLCAN · J2534"]
        DB["Unified DB layer<br/>rusqlite / FTS5 · decoders"]
    end
    subgraph IO["Transports & simulation"]
        ADAPT["ELM327/STN · SocketCAN · SLCAN PTY<br/>DoIP/ENET TCP · J2534"]
        SIM["Simulators · mock transports<br/>ELM/SLCAN/DoIP cross-loopbacks"]
    end
    SQL[("data/openlaunch_unified.sqlite<br/>local · gitignored")]
    CLI --> SAFE
    WEB --> SAFE
    SAFE --> PROTO
    PROTO --> ADAPT
    PROTO --> SIM
    PROTO --> DB
    DB --> SQL
```

Data flow (local-only; upstream corpora are never committed):

```mermaid
flowchart LR
    D["data/ local corpora<br/>+ BYO files"] --> I["tools/ingestors/*.py<br/>tools/import_psa_re.py<br/>tools/byo_import.py"]
    I --> S["tools/sync_data.py --strict"]
    S --> SQL[("openlaunch_unified.sqlite")]
    SQL --> V["verify_16gb_deterministic.py<br/>test_unified_sqlite.py"]
    D --> U["url_ledger.py sync --strict<br/>web_url_ledger"]
```

## 3. Quick start

```sh
# Build offline (Linux or Windows)
cargo build --workspace --release --offline --locked

# Simulator-first exploration (no hardware needed)
./target/release/openlaunch-cli brands
./target/release/openlaunch-cli auto-connect
./target/release/openlaunch-cli scan vag --from-db
./target/release/openlaunch-cli health renault --from-db
./target/release/openlaunch-cli live-db fiat dpf
./target/release/openlaunch-cli routines-db fiat --category oil
./target/release/openlaunch-cli clear-dtc --group all --dry-run
./target/release/openlaunch-cli data-status

# Local data gates (when data/ is present)
python3 tools/url_ledger.py check https://github.com/prototux/PSA-RE
python3 -B tools/verify_16gb_deterministic.py
```

`--from-db` reads `data/openlaunch_unified.sqlite` read-only. Use `--elm`, `--can`, `--slcan`, `--doip`, `--enet`, or `--kline` for real transports; `--mode real` is read-only unless you explicitly add `--allow-clear-dtc` / `--allow-write` under their guards.

## 4. Safety model

| Layer | Gate / behavior |
|---|---|
| **Simulation** (`--mode sim`, default) | Full simulated writes, clears, routines; outputs mark simulator/unconfirmed |
| **Real read-only** (`--mode real`) | Read-class UDS + OBD-II reads, harmless `0x10 01/03` sessions; **`0x10 02` permanently blocked** |
| **Clear DTC** (`--allow-clear-dtc`) | Adds DTC clear only, with mandatory SHA-256 pre-clear JSON backup |
| **Write/control** (`--allow-write`) | Backup guard + live-VIN rollback + `PreflightProfile` (`KoeoStandard` / `KoeoHighVoltage` / `KoerStationary`) + RAII `IoControlGuard` cleanup |
| **Web / MCP** | Per-launch Web token + `Host`/`Origin`/loopback validation; MCP is read-only allowlist; HTML reports confined to `reports/` |
| **Session logging** | Real-mode TX/RX frames logged to `sessions/<date>_<vin>.jsonl` + `.candump`; `--no-session-log` exists for explicit local runs |

**Never weakened:** `0x10 0x02` programming session, MCP read-only boundary, and real-mode raw bypass blocks. See [`uds.rs`](crates/openlaunch-core/src/uds.rs), [`write_preflight.rs`](crates/openlaunch-core/src/write_preflight.rs), [`backup_guard.rs`](crates/openlaunch-core/src/backup_guard.rs).

## 5. Offline data & deterministic proof

`data/openlaunch_unified.sqlite` — **2273.8 MiB**, **1,837,721** core rows, all `vehicle_verified = 0`:

| Table / ledger | Rows | Highlights |
|---|---:|---|
| `dtcs` | **443,065** | Built-in EN/TR glossary + OEM/community DTC dictionaries |
| `dids_pids` | **791,507** | **708,654** rows with formulas; per-signal OBDb, PSA-RE, CBF, Honda, Subaru, ddt4all |
| `routines` | **169,985** | 49,225 ddt4all, 2,888 PSA-RE ioctls, 3,709 CBF, 22,761 BMW UDS services |
| `proxi_coding` | **103,927** | Mercedes/VAG/BMW/Ford/PSA/FCA + 614 Messer zones + WP28 PROXI |
| `ecus` | **83,314** | 5,674 ddt4all ECUs + 9,043 BMW `ecu_hwnr` entries + more |
| `ecu_topology` | **4,633** | Real TX/RX pairs: OBDb, CSS UDS, Caruspex, WiCAN, PSA-RE, PyPSADiag, Messer, ddt4all, BMW routing, FORScan, gds4all, Lada, Renault |
| `can_messages` | **130,166** | DBC + CAN frames + Google Sheets rows + GMLAN debug IDs |
| `manuals` | **60,855** | SSP/manuals + public Turkey manuals + OCR schematics + adapter guides |
| `seedkey_refs` | **6,678** | UnlockECU + CBF + PSA-RE + Ford + VAG `.lbl` + ddt4all `0x27` |
| `translations` / `wmi` | **42,678 / 913** | Turkish Qt/Erdesigns translations + World Manufacturer Identifiers |
| `sources` / ledgers | **12,016** sources | `dataset_ledger` 284/284 · `file_ledger` 34,019 files (INGESTED 15,014, DUPLICATE_OF 14,979, NON_DATA_CODE 3,396, RAW_TRACE 446, QUARANTINED 184 empty/hollow/malformed only) |
| `web_url_ledger` | **2,842** | 670 repo slugs · 286 `.git` clones · strict OK (see [summary](docs/WEB_URL_LEDGER_SUMMARY.md)) |

Deterministic verifier (`tools/verify_16gb_deterministic.py`): **12/12 PASS** — OBDb formula **100.0%** (`260,639/260,639`), PSA-RE **99.0%**, CBF **62.9%**, Honda equations **29,440**, Subaru DIT PIDs **564**, topologies **4,633**, banned `"not wired"`/`"deferred"` reasons **0**, `vehicle_verified != 0` **0**, `unaccounted_data_files` **0**, `ingested_zero_rows` **0**, URL ledger synced, `git ls-files data/` **0**.

More details: [Data Inventory](docs/DATA_INVENTORY_REPORT.md) · [URL Ledger Summary](docs/WEB_URL_LEDGER_SUMMARY.md) · [Verification](docs/VERIFICATION.md) · [PLAN §12.29](PLAN.md).

## 6. Brand coverage matrix — how to read it

This table answers one practical question: **“what can I do for this brand and model year?”** It avoids raw protocol codes and uses three plain status labels.

| Label | What it means |
|---|---|
| ✅ **Ready** | Basic reading/diagnostics is ready in software (simulator/loopback proven; **still `vehicle_verified=0` on a real car**) |
| 🟡 **Partial** | Some reading/data works, or it works only with extra hardware, a legitimate token, or more real-car verification |
| 🔴 **Closed** | Not openable by software alone: needs a physical gateway adapter, CAN-FD interface, official OEM subscription, or manufacturer token |
| — | No coverage for that era |

**How to read a row:** each row is a brand group, each column is a model-year band. Read the word first (**Ready / Partial / Closed**); the emoji is only a quick visual cue. Example: the Ford row says 2004–2017 is **Ready** for reading/configuration data, 2018–2023 is **Partial** (reading works, writing needs manufacturer authorization), and 2024–2026 is **Closed** without CAN-FD hardware and OEM access.

| Brand group | Before 2004 | 2004–2017 | 2018–2023 | 2024–2026 |
|---|---|---|---|---|
| **Renault / Dacia** | 🟡 **Partial** — old K-Line reading; DTC clearing fixed | ✅ **Ready** — CAN/UDS reading + DTC clear; broad data catalog | 🟡 **Partial** — reading ready; clearing/writing needs Renault gateway adapter | 🔴 **Closed** — gateway + CAN-FD adapter + OEM access |
| **Fiat / Alfa / Jeep / Tofaş** | 🟡 **Partial** — K-Line with A1/A2 cables; very old Tofaş not covered | ✅ **Ready** — 29-bit UDS reading/clearing with A3/A5/A6; some engine ECUs remain locked | 🟡 **Partial** — reading ready; clearing/coding needs Fiat gateway adapter | 🟡 **Partial** — Doblo K9 is PSA platform; others need gateway + CAN-FD |
| **VAG (VW/Audi/Škoda/SEAT)** | 🟡 **Partial** — old K-Line; KWP1281 needs FT232RL cable | ✅ **Ready** — CAN/UDS reading + wide data; writing limited on some models | 🟡 **Partial** — reading open; writing/routines need legitimate VW SFD1 token | 🟡 **Partial** — reading open; writing needs VW SFD2 authorization + CAN-FD |
| **Ford** | 🟡 **Partial** — old J1850/ISO reading; DTC clear over OBD | ✅ **Ready** — HS/MS-CAN reading + expanded As-Built coding data | 🟡 **Partial** — classic CAN reading; writing needs manufacturer security approval | 🔴 **Closed** — CAN-FD adapter + manufacturer access |
| **PSA & Opel** | 🟡 **Partial** — K-Line reading + DTC clearing fixed | 🟡 **Partial** — PSA has rich data + actuator routines; Opel is HS-CAN only (no SW-CAN) | 🟡 **Partial** — PSA EMP2 platform ready; some models (e.g. Movano C) need Fiat gateway | 🔴 **Closed** — new STLA platform + cloud authentication |
| **Hyundai / Kia** | 🟡 **Partial** — K-Line reading | ✅ **Ready** — CAN/UDS reading + wide live data/routine catalog | 🟡 **Partial** — classic CAN reading + EV battery data; 2021+ models need gateway | 🔴 **Closed** — CAN-FD + DoIP + gateway |
| **Toyota / Lexus** | 🟡 **Partial** — ISO reading; M-OBD not covered | 🟡 **Partial** — CAN/UDS + hybrid data; Proace is PSA platform; official `.ddb` closed | 🟡 **Partial** — TNGA hybrid/EV reading; writing needs official GTS+ access | 🔴 **Closed** — CAN-FD/security + authorized access |
| **Mercedes / Smart** | 🟡 **Partial** — OBD pin 7 only; 38-pin connection needed | 🟡 **Partial** — 21 CBF ECUs with formulas/routines; real-car verification pending | 🟡 **Partial** — reading + DoIP; writing needs EZS167/ZenZefi certificate | 🔴 **Closed** — DoIP security + ZenZefi |
| **BMW / MINI** | 🟡 **Partial** — OBD reading; DS2 needs multi-pin connection | ✅ **Ready** — D-CAN reading + broad service/routine catalog | ✅ **Ready** — ENET/DoIP reading + DTC clear; Secure Coding 2.0 blocks writing | 🟡 **Partial** — DoIP/ENET reading; writing needs official NCD 2.0 access |
| **Honda** | 🟡 **Partial** — ISO reading; 3-pin connection needed | 🟡 **Partial** — 29-bit UDS reading + 29,440 conversion formulas; official HDS DB closed | 🟡 **Partial** — 29-bit e:HEV reading; official i-HDS access needed for deeper work | 🔴 **Closed** — CAN-FD + gateway |
| **Nissan** | 🟡 **Partial** — EOBD reading; 14-pin DDL1 connection needed | ✅ **Ready** — CAN/UDS reading + broad data catalog | 🟡 **Partial** — reading ready; Townstar needs Renault gateway adapter | 🔴 **Closed** — gateway + CAN-FD |
| **Chery / MG / BYD / Togg** | — | — | 🟡 **Partial** — Chery/MG/BYD local data; DTC dictionaries limited | 🔴 **Closed** — Togg and others have no public OEM data; official paid access + CAN-FD/gateway |

### Why is a cell Partial or Closed? (simple reasons)

There are three common reasons:

1. **Physical gateway:** some cars block diagnostic traffic unless a gateway adapter is connected.
2. **Manufacturer token/signature:** writing/coding needs an authorized token or certificate (VAG SFD1/SFD2, Ford HMAC, BMW NCD 2.0, Mercedes ZenZefi).
3. **Closed OEM data or missing hardware:** official OEM databases are not public, newer cars need CAN-FD/DoIP adapters, and no real vehicle has been verified yet (`vehicle_verified=0`).

| Brand group | Why is it Partial / Closed? (one-line reason) |
|---|---|
| **Renault / Dacia** | 2019+ models have a security gateway; 2024+ also need CAN-FD. |
| **Fiat / Alfa / Jeep / Tofaş** | 2018+ models use the Fiat gateway; some engine ECUs (MJD/EDC17) are manufacturer-closed. |
| **VAG** | Writing needs a legitimate VW SFD1/SFD2 token; very old VAG needs a special KWP1281 cable. |
| **Ford** | Writing needs manufacturer security approval; 2024+ models need CAN-FD + gateway. |
| **PSA & Opel** | Opel has no SW-CAN pin; new STLA models need cloud authentication; some models use Fiat gateway. |
| **Hyundai / Kia** | 2021+ models have a gateway; 2024+ also need CAN-FD/DoIP. |
| **Toyota / Lexus** | Official `.ddb`/GTS+ data is closed; 2024+ models need CAN-FD/security access. |
| **Mercedes / Smart** | 2018+ models need EZS167/ZenZefi certificates; very old models need 38-pin connection. |
| **BMW / MINI** | Writing/coding on 2022+ needs NCD 2.0 approval; old models need DS2 multi-pin connection. |
| **Honda** | Official HDS database is closed; 2023+ models need CAN-FD + gateway. |
| **Nissan** | 2020+ models have a gateway; 2024+ also need CAN-FD; very old models need 14-pin DDL1. |
| **Chery / MG / BYD / Togg** | Little/no public OEM data; Togg only offers paid official access; 2024+ need CAN-FD/gateway. |

> Technical numbers and hex/protocol details (DTC/DID/routine counts, addresses, SFD/SGW codes) were moved out of this table so it stays readable: see [Brand-group technical matrix](docs/README_DETAILED.md#9-brand-group-technical-matrix) and [Data Inventory](docs/DATA_INVENTORY_REPORT.md). Overall DB totals are in section 5.

## 7. Hardware & cables

| Hardware | Physically opens (✅) | Hard limits (❌) |
|---|---|---|
| **Vgate vLinker FS USB** | HS-CAN 11/29-bit ISO-TP, Ford MS-CAN via `STP53`, K-Line pin 7, J1850, FEPS 18 V | **No CAN-FD** (classic CAN 2.0B; `vLinker FD` only), no GM SW-CAN, no DoIP/ENET, no SGW bypass, no raw KWP1281 |
| **MultiECUScan 6-piece colored set (A1–A6)** | K-Line ABS/EPS/Airbag, FCA B-CAN/MS-CAN/C2-CAN, Alfa TPMS/EPB | No SGW bypass, not for PSA/EMP2 twins, no CAN-FD/SW-CAN/DoIP |
| **Delphi DS150E** | Reference comparator only | No OpenLaunch driver; synthetic IDs quarantined |
| **Additional cables** | FCA `12+8`, Renault `16+32`, FT232RL KKL, BMW ENET, GM SW-CAN, CAN-FD VCI | Never bypasses secure gateways |

Platform twins reported by `doctor`: **Doblo K9 = PSA EMP2** · **Movano C = Fiat Ducato X290 + `12+8` SGW** · **Corsa F / Astra L / Mokka B / Combo E = PSA** · **Transit Connect 2022+ = VW MQB + SFD** · **Townstar = Renault `16+32` SGW** · **Proace = PSA EMP2**.

Full details, official OEM portals, and legitimate token/subscription paths: [`docs/HARDWARE_AND_CABLES.md`](docs/HARDWARE_AND_CABLES.md).

## 8. Tests, CI & verification

| Gate | Command | Current result |
|---|---|---|
| Rust tests | `cargo test --workspace --offline --locked` | **1,166 passed, 0 failed, 1 ignored** |
| Lint / release | `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` · `cargo build --workspace --release --offline --locked` | Clean |
| Unified SQLite tests | `python3 -B tools/test_unified_sqlite.py` | **819/819 PASS** |
| Deterministic proof | `python3 -B tools/verify_16gb_deterministic.py` | **12/12 PASS** |
| Cross-suite loopbacks | `data/test_tools/.venv/bin/python tools/run_cross_tests.py` | **139/139 PASS** |
| BYO import tests | `python3 -B tools/test_byo_import_wp28.py` | **10/10 OK** |
| Data/ledger reconciliation | `python3 -B tools/sync_data.py --strict` | OK (284/284 datasets, 34,019 files) |
| URL ledger | `python3 tools/url_ledger.py sync --strict` | Strict OK |
| CI | [`.github/workflows/ci.yml`](.github/workflows/ci.yml) | Linux + Windows workflow (tests, smoke, loopbacks, release) |

The BYO `--selftest` runs in clean CI checkouts without `data/`; the optional local `ddb2cat.py` helper is detected when present and reported as absent otherwise while the synthetic `.ddb` catalog path still runs. See [`docs/VERIFICATION.md`](docs/VERIFICATION.md) for gate details and bench rules.

## 9. Documentation & source map

| Document | What it covers |
|---|---|
| [`docs/README_DETAILED.md`](docs/README_DETAILED.md) | Architecture, source layout, CLI map, safety modes, SQLite schema, BYO formats |
| [`docs/HARDWARE_AND_CABLES.md`](docs/HARDWARE_AND_CABLES.md) | Adapter/cable matrix, SGW/SFD limits, official OEM portals |
| [`docs/VERIFICATION.md`](docs/VERIFICATION.md) | Deterministic gates, CI jobs, cross-tests, bench verification policy |
| [`docs/LONG_TERM_ROADMAP_AND_USER_HELP.md`](docs/LONG_TERM_ROADMAP_AND_USER_HELP.md) | Roadmap and legitimate ways to close hardware/data gaps |
| [`docs/DATA_INVENTORY_REPORT.md`](docs/DATA_INVENTORY_REPORT.md) | Per-dataset local data ledger and warnings |
| [`docs/WEB_URL_LEDGER_SUMMARY.md`](docs/WEB_URL_LEDGER_SUMMARY.md) | URL/repo/clone ledger snapshot (`url_ledger.py`) |
| [`PLAN.md`](PLAN.md) | Living engineering plan and dated change log |
| [`AGENTS.md`](AGENTS.md) | Permanent safety/honesty rules for contributors/agents |

Quick source links: [`openlaunch-core`](crates/openlaunch-core/src/) · [`openlaunch-cli`](crates/openlaunch-cli/src/main.rs) · [`tools/ingestors`](tools/ingestors/) · [`tools/byo_import.py`](tools/byo_import.py) · [`tools/sync_data.py`](tools/sync_data.py) · [`tools/verify_16gb_deterministic.py`](tools/verify_16gb_deterministic.py) · [`tools/url_ledger.py`](tools/url_ledger.py) · [`tools/test_unified_sqlite.py`](tools/test_unified_sqlite.py).

## 10. License & honest limits

- **License:** GPL-3.0 ([`LICENSE`](LICENSE)); personal, non-commercial project.
- **Data:** upstream third-party corpora live only under gitignored `data/`; `git ls-files data/` is **0**; `Cargo.toml`/`Cargo.lock` stay locked/intact.
- **Honest limits:** all software claims are `vehicle_verified: false`; real ECU/bench validation and OEM authorizations are still required. Physical SGW/SFD2/NCD/ZenZefi gates are not bypassed.
