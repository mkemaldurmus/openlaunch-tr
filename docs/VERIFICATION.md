# Verification, CI & Bench Proof

> **Rule of honesty:** software tests, cross-emulator loopbacks, and SQLite audit gates prove **our code and our local data ledger** — they do **not** prove a real vehicle/ECU. Every row remains `vehicle_verified: false` until a real bench/vehicle session is promoted.

[← README](../README.md) · [Hardware & Cables](HARDWARE_AND_CABLES.md) · [Detailed Reference](README_DETAILED.md) · [Data Inventory](DATA_INVENTORY_REPORT.md)

## 1. Local gates (run before claiming "complete")

| Gate | Command | What it proves |
|---|---|---|
| Offline Rust tests | `cargo test --workspace --offline --locked` | Core + CLI + integration tests; no network required |
| Lint | `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` | Warning-free workspace |
| Release build | `cargo build --workspace --release --offline --locked` | Optimized CLI and simulators build |
| Cross-suite | `data/test_tools/.venv/bin/python tools/run_cross_tests.py` | Independent ELM327/SLCAN/DoIP/SocketCAN loopback scenarios, read-only DB check |
| Unified DB tests | `python3 -B tools/test_unified_sqlite.py` | SQLite schema, ingestion, provenance, formulas, topology, ledgers |
| Deterministic data gate | `python3 -B tools/verify_16gb_deterministic.py` | Formula coverage, topology floor, zero banned quarantine reasons, zero `vehicle_verified != 0`, URL ledger synced, `git ls-files data/ == 0` |
| Sync/ledger reconciliation | `python3 -B tools/sync_data.py --strict` | Rebuilds unified SQLite and checks `dataset_ledger` / `file_ledger` invariants |
| URL/repo/clone ledger | `python3 tools/url_ledger.py sync --strict` | `web_url_ledger` stays reconciled with local docs/clones |
| BYO import | `python3 -B tools/test_byo_import_wp28.py` | ODX/PDX/MCD/LBL/CBF/DDB import + selftest in clean checkouts |

Latest verified snapshot on `main`: `test_unified_sqlite.py` **819/819 PASS**, deterministic verifier **12/12 PASS**, cross-suite **139/139 PASS**, BYO **10/10 OK**, Rust **1,166 passed / 0 failed / 1 ignored** (the ignored test is the hardware-only `vcan_fiat29` Linux CI smoke).

## 2. What `verify_16gb_deterministic.py` checks

| Check | Threshold / invariant |
|---|---|
| OBDb signal formulas | `> 80%` with non-empty formula; current **100.0%** (`260,639 / 260,639`) |
| PSA-RE formulas | `> 25%`; current **99.0%** |
| Mercedes CBF formulas | `> 40%`; current **62.9%** |
| Honda `hondascan.db` equations | `> 3,000`; current **29,440** |
| Subaru DIT logger PIDs | `>= 500`; current **564** |
| `ecu_topology` TX/RX pairs | `>= 2,500`; current **4,633** |
| Banned quarantine reasons | `0` rows matching `not wired` / `deferred` |
| Vehicle verification | `0` rows with `vehicle_verified != 0` across all tracked tables |
| File accounting | `unaccounted_data_files == 0`, `ingested_zero_rows == 0` |
| URL ledger | synced with `web_url_ledger`, summary present, no unverified zero-row downloaded clone |
| Git hygiene | `git ls-files data/` returns `0` files |

The exact current table counts, formula recovery details, and quarantined-file explanations live in [`DATA_INVENTORY_REPORT.md`](DATA_INVENTORY_REPORT.md) and [`../PLAN.md`](../PLAN.md) §12.29.

## 3. GitHub Actions CI

Workflow: [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs on `main` pushes, pull requests, tags, and manual dispatch:

- **`test-linux`**: clippy, workspace tests, mock J2534 C build/selftest, release build, fixture-SQLite smoke tests, multibrand ELM cross-suite, CLI smoke sweep, ELM327 TCP/PTY, DoIP, SocketCAN vcan, Web UI, WP12/WP13 CLI checks.
- **`build-windows`**: clippy/tests, release build, MSVC J2534 DLL build + `dumpbin` export check, Windows launcher/cmd/PowerShell smoke, ELM/DoIP loopback smoke.
- **`release`**: builds/publishes release artifacts on tags.

The Rust `byo-import --selftest` test runs in a clean checkout **without** the gitignored `data/` corpus. The optional local `data/toyota/ddb2cat/ddb2cat.py` helper is therefore checked when present and gracefully reported as absent otherwise; the self-test's synthetic `.ddb` catalog path still runs everywhere.

## 4. Bench / real-vehicle verification

**Current status: BLOCKED (no bench hardware attached).** `python3 tools/bench_check.py status` exits `2` until a real capture exists; synthetic self-tests are not bench proof.

Recommended first bench profile: Renault Clio IV X98 / EMS3140, `RealReadOnly`, CAN 500 kbit/s, OBD pins 6/14, 120 Ω termination, current-limited 12 V supply. The immutable policy:

1. Capture only under `--mode real` with session logging; never `0x10 0x02`.
2. Keep raw logs under local `sessions/` / bench folder; never commit VIN/vehicle data.
3. Sanitize to a local fixture and keep `vehicle_verified: false` + `bench_only: true`.
4. Only promote a complete real session with valid VIN/positive responses via `verify-session --promote` into the runtime-only `data/verified_overlay.sqlite`.

See [`tools/bench_check.py`](../tools/bench_check.py) and [`crates/openlaunch-core/src/session_log.rs`](../crates/openlaunch-core/src/session_log.rs) for implementation details.
