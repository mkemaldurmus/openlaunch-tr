# WP28 Execution Plan — Active Write/Service/Routine Engine, KWP/ODX Bug Fixes & PROXI/SFD Expansion

> **Status:** Ready to dispatch to OpenCode immediately after `WP27` merges & verifies.
> **Source Hunt Reports:**
> - [WP28_HUNT_VAG_SFD.md](WP28_HUNT_VAG_SFD.md)
> - [WP28_HUNT_PROXI_235.md](WP28_HUNT_PROXI_235.md)
> - [WP28_HUNT_VAG_ODX_OPEN.md](WP28_HUNT_VAG_ODX_OPEN.md)
> - [WP28_HUNT_WRITE_SERVICE_ROUTINES.md](WP28_HUNT_WRITE_SERVICE_ROUTINES.md)

## Hard Safety & Honesty Rules (Non-Negotiable)
1. `--mode real` (`SafetyMode::RealReadOnly`) remains strictly read-only by default. `0x10 0x02` (ProgrammingSession) stays blocked in every real tier.
2. Active clears (`0x14`) require `--allow-clear-dtc` (+ SHA-256 pre-clear backup). Active writes/coding/routines/actuators (`0x2E`/`0x2F`/`0x31`/`0x27`) require `--allow-write` (+ `PreflightProfile` + backup + `IoControlGuard`).
3. Every imported record keeps `vehicle_verified: false` (`0` rows with `vehicle_verified != 0` in `openlaunch_unified.sqlite`).
4. NO DRM/key cracking, NO pirated ODIS/VCDS/TIS dumps, NO hardcoded unverified VAG SFD hex IDs (`0x0174`/`0xC004`–`0xC009`).
5. `git ls-files data/` must remain `0`; `Cargo.toml`/`Cargo.lock` unchanged (`--offline --locked`).

---

## 5 Parallel Worktree Tracks

### Track 1 (`wt-wp28-1-kwp-uds-preflight`) — Rust Core Protocol Bugs & Active Safety Guards
- **Fix `KwpClient::clear_dtcs()` (`crates/openlaunch-core/src/kwp.rs`):**
  - Replace 4-byte `[0x14, 0xFF, 0xFF, 0xFF]` with ISO 14230-3 **2-byte** `groupOfDTC` (`[0x14, 0xFF, 0x00]` default) and add `clear_dtcs_group(&mut self, group: u16)` supporting `0xFF00` (all), `0x0000` (powertrain/alt), `0x4000` (chassis/Hyundai).
- **Extend `UdsClient` (`crates/openlaunch-core/src/uds.rs`):**
  - Add `clear_dtcs_group(&mut self, group: [u8; 3])` alongside default `[0xFF, 0xFF, 0xFF]`.
  - Ensure `NRC 0x78` (`ResponsePending`) loop is handled cleanly for `0x14`, `0x2E`, `0x2F`, `0x31` with bounded timeout and `TesterPresent` (`0x3E 0x80`) support during long-running `0x31` routines.
- **Upgrade `write_preflight.rs`:**
  - Introduce `PreflightProfile`:
    - `KoeoStandard`: `RPM == 0`, `voltage >= 11.8 V` (default for `0x2E` coding/adaptations)
    - `KoeoHighVoltage`: `RPM == 0`, `voltage >= 12.5 V` (EPB retract/calibrate, PROXI write, long coding)
    - `KoerStationary`: `RPM > 400`, `vehicle_speed == 0 km/h`, `coolant_temp >= 70°C` (DPF forced regeneration, injector cutout)
- **Add RAII `IoControlGuard`:**
  - Wraps `0x2F` (`InputOutputControlByIdentifier`) short-term adjustment (`0x03`) so `Drop` automatically sends `0x2F <did_hi> <did_lo> 0x00` (`ReturnControlToECU`) on exit or error.
- **Tests:** Unit + mock transport tests for 2-byte KWP `0x14`, UDS `clear_dtcs_group`, `NRC 0x78`, all 3 `PreflightProfile` pass/fail boundaries, and `IoControlGuard::drop()` auto-return.

### Track 2 (`wt-wp28-2-seedkey-sfd-fca`) — Open Seed-Key Vectors & Legitimate VAG SFD Helper
- **FCA Magneti Marelli `MM10JA` Level 1 `0x27` Seed-Key (`crates/openlaunch-core/src/seed_key.rs`):**
  - Implement verified open-source `S1_FGA_ORIGINAL_ECU_Sup0002` (`INTERNAL_KEY = 0x17591215`, `vehicle_verified: false`, provenance `gaucho1978/BACCAble`).
  - Unit test proving exact vector `0x90987E36 -> 0x4CA446E7`.
- **Ford `sid206` / `F111` open seed-key helpers** (from MIT `data/staged/wp28_write_routines/sid206-toolkit` & `ford-f150-ipc-securityaccess`, `vehicle_verified: false`, with vector tests).
- **Legitimate VAG SFD / Gateway Firewall Helper:**
  - Read-only ISO 14229-1:2020 `0x29 0x08` (`Authentication` capability/configuration probe) allowed in `RealReadOnly`.
  - ODX-resolved SFD/Firewall status metadata (`IDE13754` hood-open diagnostic filter, `MAS18157`–`MAS18164` SFD status/countdown) — never hardcoding unverified raw hex IDs.
  - `--allow-write`-guarded user-supplied offline SFD token submission helper (user pastes their own legitimately obtained VW/erWin token; zero key forging).

### Track 3 (`wt-wp28-3-db-actuation-bridge`) — Connect `functions.rs`, `actuation.rs` & CLI to Unified SQLite
- Replace hardcoded `crate::sim::*` fallback-only behavior in `functions.rs` and `actuation.rs` with real `openlaunch_unified.sqlite` (`routines`, `proxi_coding`) queries.
- **Strictly filter out `tier = 'synthetic_placeholder'`** (quarantined `erdesigns-delphi-obd` `0x0301..0x0305` rows) from any live execution path.
- Add CLI inspection/execution commands:
  - `routines-db <brand> [--category oil|dpf|epb|injector|bms|sas|tba|bleed|actuator]` (works read-only for listing/inspecting commands, ECU, service ID, preconditions, and `vehicle_verified` badge)
  - `clear-dtc --group <all|powertrain|chassis|hex>` wired to 2-byte KWP / 3-byte UDS
  - Active execution strictly gated behind `--allow-write` + `PreflightProfile` + `IoControlGuard` (and `--dry-run` preview in safe mode).

### Track 4 (`wt-wp28-4-byo-odx-fix`) — Fix `tools/byo_import.py` & Add MCD-JSON Bridge
- **Fix critical `CODED-CONST` truncation bug (`consts[byte_pos] = val & 0xFF`):**
  - Expand multi-byte `CODED-CONST` values according to `BIT-LENGTH` (big-endian) so 16-bit `0x22` DIDs and `0x31` RIDs are never truncated (fixes 82% `0x22` loss and 100% `0x31` loss on `UDS-ExampleEcu-5.2.0.odx-d`).
- **Expand supported formats & UDS services:**
  - Add `.odx-d`, `.odx-c`, `.odx-cs`, `.odx-v` to `SUPPORTED_EXTS`.
  - Extract `0x2E` (adaptations), `0x22`/`0x2E 0x0600` (VAG long coding -> `proxi_coding`), `0x2F` (output/actuator tests), `0x31` (`0x01`/`0x02`/`0x03` subfunctions), `0x14` (`FAULTCLEAR`), `ODX-V` `LOGICAL-LINK`s, and basic `DOP`/`COMPU-METHOD`/`UNIT` scaling.
- **Add `mcd-extract` ASAM MCD-JSON importer:**
  - Parse `bri3d/mcd-diag-rs` JSON schema (`MWB_*`, `ADP_*`, `VRC_*`, `BS_*`, `OT_*`, `SVC_*`, `DTCDOP_*`, `routing.json`).
- **Tests:** Automated Python tests proving 100% extraction on `UDS-ExampleEcu-5.2.0.odx-d` (17/17 `0x22` DIDs, 16/16 `0x31` routines) + `opensovd-cda-odx` fixtures.

### Track 5 (`wt-wp28-5-sqlite-ingest-all`) — Index 1.2M+ On-Disk OEM Routines & WP28 Staged Datasets
- Extend `tools/build_unified_sqlite.py` + `tools/sync_data.py` + `tools/test_unified_sqlite.py`:
  1. **Index already-on-disk OEM write/routine/actuator datasets into `routines`:**
     - `data/ddt4all/ecu-json/` (`0x14`/`0x2E`/`0x2F`/`0x31`/`0x3B`/`0x30` — deduplicated cleanly per ECU/request signature with category tags: `oil_reset`, `dpf`, `epb`, `injector`, `bms`, `sas`, `tba`, `abs_bleed`, `clear_dtc`, `actuator`, `write_did`)
     - `data/mercedes/cbf_parsed/` (3,682 real OEM `0x2E`/`0x2F`/`0x31`/`0x27` services)
     - `data/stellantis/psa-re-parsed/diag/ioctls.json` (2,888 real `0x2F`/`0x30` actuator tests)
     - `data/hyundai/gds4all/decrypted_xef/` (extract raw `<requestnode request="..."/>` hex frames into `routines`)
  2. **Quarantine synthetic placeholders:** Mark `erdesigns-delphi-obd` `0x0301..0x0305` rows with `tier = 'synthetic_placeholder'` (or metadata column) so live execution skips them.
  3. **Ingest all WP28 staged datasets:**
     - `data/stellantis/wp28_proxi_hunt/proxi_wp28_net_new_map.json` (+23 net-new PROXI bytes: `33 -> 56` indices) + `fca_uds_write_routines_wp28.json` + `baccable/UDS_parameters.xlsx` (109 UDS DIDs)
     - `data/vag/wp28_odx_hunt/extratone-obd/` (Audi Q8 / Superb iV / Passat ODX & BCM `09` DE+EN adaptations) + `data/staged/seedkey_and_routines/mqb_contitool/src/contitool/core/dtc_j533.py` (782 lines MQB J533 24-bit UDS DTCs)
     - `data/staged/wp28_write_routines/` (Ford UDS Studio, `sid206-toolkit`, `PyPSADiag`)
  4. **File Ledger Proof:** Reconcile every new staged file under `data/` in `file_ledger` so `python3 -B tools/sync_data.py --strict` passes with `unaccounted_data_files == 0` and `vehicle_verified != 0 == 0`.

---

## Final Verification Gate (After Merging All 5 Tracks)
1. `python3 -B tools/sync_data.py --strict` (`unaccounted_data_files == 0`, `UNLINKED_DATA == 0`)
2. `python3 -B tools/test_unified_sqlite.py` (all PASS, `vehicle_verified != 0 == 0`)
3. `cargo test --workspace --offline --locked` (0 fail)
4. `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` (0 warnings)
5. `cargo build --workspace --release --offline --locked` (green)
6. `data/test_tools/.venv/bin/python tools/run_cross_tests.py` (`0 FAIL, 0 SKIP`)
7. `git ls-files data/ | wc -l` == `0` && `git push origin main`
