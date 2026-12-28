# OpenLaunch-TR — Technical Reference

> Concise reference for architecture, CLI workflows, safety gates, SQLite pipeline, and source layout. Start with [`../README.md`](../README.md) for the overview or [`../README.tr.md`](../README.tr.md) for Turkish.

[← README](../README.md) · [Hardware & Cables](HARDWARE_AND_CABLES.md) · [Verification](VERIFICATION.md) · [Roadmap](LONG_TERM_ROADMAP_AND_USER_HELP.md)

## 1. Architecture at a glance

```mermaid
flowchart TB
    subgraph UI["Interfaces"]
        CLI["openlaunch-cli<br/>REPL · JSON commands"]
        WEB["Web GUI + read-only MCP<br/>token / Origin / loopback"]
    end
    subgraph CORE["crates/openlaunch-core"]
        SAFE["Safety gates<br/>RealReadOnly · RealClearDtc · RealWrite"]
        PROTO["Protocol stack<br/>UDS · OBD-II · KWP2000/1281 · TP2.0<br/>ISO-TP Classic/CAN-FD · DoIP · HSFZ · SLCAN · J2534"]
        DATA["Unified database<br/>rusqlite / FTS5 · ledgers · decoder"]
    end
    subgraph TRANSPORT["Transports & labs"]
        ELM["ELM327/STN TCP/serial"]
        CAN["SocketCAN / SLCAN PTY"]
        NET["DoIP TCP / BMW ENET HSFZ"]
        SIM["Simulators · mock transports · loopback harnesses"]
    end
    SQL[(data/openlaunch_unified.sqlite<br/>local, gitignored)]
    CLI --> SAFE --> PROTO --> TRANSPORT
    WEB --> SAFE
    PROTO --> DATA --> SQL
    TRANSPORT --> SIM
```

## 2. Source layout

| Path | Role |
|---|---|
| [`crates/openlaunch-core/src/`](../crates/openlaunch-core/src/) | Core library: transports, protocols, safety, decoders, DB schema, simulators |
| [`crates/openlaunch-cli/src/main.rs`](../crates/openlaunch-cli/src/main.rs) | CLI, REPL, Web GUI, MCP server, JSON command dispatch |
| [`tools/`](../tools/) | Python stdlib data pipeline, ingestors, URL ledger, verification gates, BYO bridge |
| [`tools/ingestors/`](../tools/ingestors/) | Per-corpus normalizers feeding `sync_data.py` |
| [`tools/sync_data.py`](../tools/sync_data.py) | Builds/validates SQLite + `dataset_ledger`/`file_ledger` (`--strict`) |
| [`tools/verify_16gb_deterministic.py`](../tools/verify_16gb_deterministic.py) | 12-point deterministic SQLite/disk/git proof gate |
| [`tools/url_ledger.py`](../tools/url_ledger.py) | Canonical URL/repo/clone ledger (`check`, `sync --strict`, `summary`) |
| [`tools/byo_import.py`](../tools/byo_import.py) | Local BYO ODX/PDX/MCD/CBF/LBL/DDB importer |
| [`crates/openlaunch-core/tests/`](../crates/openlaunch-core/tests/) | Fixtures + integration tests, mini unified SQLite fixture |
| [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) | Linux + Windows tests, smoke tests, release packaging |

### Core modules (highlights)

- **Transports:** [`transport.rs`](../crates/openlaunch-core/src/transport.rs), [`isotp.rs`](../crates/openlaunch-core/src/isotp.rs), [`elm327.rs`](../crates/openlaunch-core/src/elm327.rs), [`slcan.rs`](../crates/openlaunch-core/src/slcan.rs), [`socketcan.rs`](../crates/openlaunch-core/src/socketcan.rs) (Linux SocketCAN), [`doip.rs`](../crates/openlaunch-core/src/doip.rs), [`hsfz.rs`](../crates/openlaunch-core/src/hsfz.rs), [`j2534.rs`](../crates/openlaunch-core/src/j2534.rs), [`serial.rs`](../crates/openlaunch-core/src/serial.rs).
- **Protocols:** [`uds.rs`](../crates/openlaunch-core/src/uds.rs), [`obd.rs`](../crates/openlaunch-core/src/obd.rs), [`kwp.rs`](../crates/openlaunch-core/src/kwp.rs), [`tp20.rs`](../crates/openlaunch-core/src/tp20.rs), [`kwp1281.rs`](../crates/openlaunch-core/src/kwp1281.rs), [`dtc.rs`](../crates/openlaunch-core/src/dtc.rs), [`sfd.rs`](../crates/openlaunch-core/src/sfd.rs) (SFD/SFD2 token workflow).
- **Safety/output:** [`write_preflight.rs`](../crates/openlaunch-core/src/write_preflight.rs), [`backup_guard.rs`](../crates/openlaunch-core/src/backup_guard.rs), [`session_log.rs`](../crates/openlaunch-core/src/session_log.rs), [`health.rs`](../crates/openlaunch-core/src/health.rs), [`adapter_doctor.rs`](../crates/openlaunch-core/src/adapter_doctor.rs), [`auto_detect.rs`](../crates/openlaunch-core/src/auto_detect.rs).
- **Data:** [`unified_db.rs`](../crates/openlaunch-core/src/unified_db.rs), [`psa_re_diag.rs`](../crates/openlaunch-core/src/psa_re_diag.rs), [`psa_re.rs`](../crates/openlaunch-core/src/psa_re.rs), [`caruspex.rs`](../crates/openlaunch-core/src/caruspex.rs), [`subaru_dit.rs`](../crates/openlaunch-core/src/subaru_dit.rs), [`obd.rs`](../crates/openlaunch-core/src/obd.rs).

## 3. Safety model

| Mode | Flag | Allowed | Always blocked / guarded |
|---|---|---|---|
| Simulation | default (`--mode sim`) | All simulated tests, writes, clears, routines | Clearly marked simulator/unconfirmed |
| Real read-only | `--mode real` | Read-class UDS (`0x01/02/03/06/07/09/0A/10 01/03/19/21/22/29 08/3E`), read OBD-II modes | `0x10 02`, writes, clear, routines, raw bypasses |
| Real clear DTC | `--allow-clear-dtc` | Adds DTC clear (`0x14`, OBD `04`, KWP clears) | SHA-256 JSON pre-clear backup required; writes still blocked |
| Real write | `--allow-write` | Explicit write/control with backup + `PreflightProfile` / `IoControlGuard` | Live-VIN backup, rollback guard, voltage/RPM preflight, no silent sim fallback |

Additional invariants:

- `--mode real` connections log raw TX/RX frames into `sessions/` (or `--session-dir`); `--no-session-log` disables logging.
- Web `/api/run` requires per-launch token + `Host`/`Origin`/loopback validation; `POST /mcp` is read-only and allowlist-filtered.
- `data/verified_overlay.sqlite` is runtime-only and absent unless real sessions are promoted; all base rows keep `vehicle_verified=0`.

## 4. CLI command map

Run `./target/release/openlaunch-cli` for the full list. Main families:

| Family | Examples |
|---|---|
| Discovery & health | `brands`, `status`, `auto-connect`, `auto`, `identify`, `decode-vin`, `scan`, `health`, `report-diff` |
| DB topology & live data | `topology <brand>`, `scan --from-db`, `health --from-db`, `live-db`, `data-status` |
| Read/clear/write UDS | `read-vin`, `read-did`, `read-dtc`, `clear-dtc --group`, `write-did`, `routine`, `io-control`, `sfd2-prepare`, `sfd2-write` |
| DB-backed routines/actuators | `routines-db`, `actuators-db`, `function`, `actuate`, `--dry-run` previews |
| OBD-II / live logging | `obd-pids`, `obd-live`, `obd-log`, `obd-freeze`, `obd-mode06`, `battery-test`, `flight-record`, `correlate` |
| OBDb / ddt4all / files | `obdb`, `live-obdb`, `ddt4all-ecu`, `live-file`, `run-file`, `service-catalog`, `function-file`, `dbc`, `pid-csv` |
| BYO import | `byo-import <file|dir> [--db <sqlite>]`, `byo-import --selftest`, `mcd-extract` |
| Network/sim | `web`, `repl`, `doip-info`, `doip-discover`, `kwp-*`, `tp20-*`, `sessions` |

Hardware selection flags: `--elm <addr>`, `--can <iface>`, `--slcan <port>`, `--doip <host:port>`, `--enet <host:6801>`, `--kline <port>`. Optional `--fd` enables CAN-FD framing where supported.

## 5. Unified SQLite & provenance

Local database: `data/openlaunch_unified.sqlite` (gitignored; built by `tools/sync_data.py --strict`).

- **Core 11 data tables:** `dtcs`, `dids_pids`, `proxi_coding`, `ecus`, `seedkey_refs`, `routines`, `can_messages`, `manuals`, `translations`, `wmi`, `ecu_topology` — **1,837,721 rows**, all `vehicle_verified=0`.
- **Supporting tables:** `sources` (file-level provenance), `dataset_ledger` (284 datasets reconciled), `file_ledger` (34,019 files accounted), `web_url_ledger` (canonical URLs/repos/clones).
- **Provenance columns:** `source`, `license`, `confidence`, `vehicle_verified`, `extra` JSON; synthetic placeholders tagged `tier='synthetic_placeholder'`.
- **FTS5 indexes** cover DTCs, DIDs/PIDs, coding, ECUs, seed keys, manuals, CAN messages.

### Data pipeline

```mermaid
flowchart LR
    D["data/ corpora<br/>(local, gitignored)"] --> I["tools/ingestors/*.py<br/>+ import_psa_re.py<br/>+ byo_import.py"]
    I --> S["tools/sync_data.py --strict"]
    S --> DB[("openlaunch_unified.sqlite")]
    DB --> V["verify_16gb_deterministic.py"]
    DB --> U["test_unified_sqlite.py"]
    D --> L["url_ledger.py sync --strict"]
    L --> W[("web_url_ledger")]
```

- Formula recovery: OBDb per-signal formulas **100%** (`260,639/260,639`), PSA-RE **99.0%**, Mercedes CBF **62.9%**, Honda equations **29,440**, Subaru DIT PIDs **564**.
- Topology: **4,633** real TX/RX rows across OBDb, CSS UDS, Caruspex, WiCAN, PSA-RE, PyPSADiag, Messer, ddt4all, BMW routing, Ford FORScan, gds4all, Lada, Renault.
- Banned quarantine excuses (`"not wired"`, `"deferred"`) are rejected by `sync_data.py --strict`; remaining quarantined files are genuinely empty/hollow/malformed.

## 6. BYO import formats

`python3 -B tools/byo_import.py <file|dir> --db <sqlite>` supports:

| Format | Imported tables / kinds |
|---|---|
| `.odx`, `.odx-d`, `.odx-c`, `.odx-cs`, `.odx-v`, `.pdx` | `dids_pids` (`odx_did`, `odx_write_did`, `odx_comparam`), `proxi_coding` (`odx_long_coding`), `routines` (`odx_routine`, `odx_io_control`, `odx_clear_dtc`), `ecus` (`odx_logical_link`, `odx_protocol`, `odx_functional_group`) |
| ASAM MCD-JSON directory | `dids_pids` (`mcd_did`, `mcd_adaptation`, `mcd_service`), `proxi_coding` (`mcd_long_coding`), `routines` (`mcd_basic_setting`, `mcd_io_control`, `mcd_clear_dtc`), `dtcs`, `ecus` |
| `.lbl` | VCDS measurement blocks → `dids_pids`; adaptation blocks → `proxi_coding` |
| `.cbf` | ECU/pattern rows + services/parameters/DTCs (requires local `CBFParser` or pre-parsed OVD JSON) |
| `.ddb` | Techstream catalog lines → `ecus`, `dids_pids`, `dtcs` (optional local `data/toyota/ddb2cat/ddb2cat.py`) |

All BYO rows use `license="user-supplied-local"`, `confidence="imported_unverified"`, `vehicle_verified=0`.

## 7. Build, test & support

```sh
cargo build --workspace --release --offline --locked
cargo test --workspace --offline --locked
cargo clippy --workspace --all-targets --offline --locked -- -D warnings
python3 -B tools/test_byo_import_wp28.py
python3 -B tools/test_unified_sqlite.py
python3 -B tools/verify_16gb_deterministic.py
python3 tools/url_ledger.py sync --strict
data/test_tools/.venv/bin/python tools/run_cross_tests.py
```

See [`VERIFICATION.md`](VERIFICATION.md) for gate details, thresholds, CI job structure, and bench-verification rules. See [`HARDWARE_AND_CABLES.md`](HARDWARE_AND_CABLES.md) for adapters, color-coded cable sets, SGW/SFD limits, and official OEM portals.

## 8. Honest limits

- **Real-vehicle verification: 0 / 1,837,721 rows.** Software tests and loopback emulators are not physical ECU proof.
- Physical/cryptographic locks (FCA `12+8`, Renault `16+32`, VAG SFD1/SFD2, BMW NCD 2.0, Mercedes EZS167/ZenZefi, HKMC SGW) are not bypassed.
- `0x10 0x02` programming session remains permanently blocked in real modes.
- Upstream data stays under gitignored `data/`; `git ls-files data/` is `0`.
- License: GPL-3.0 (`LICENSE`); personal, non-commercial project.
