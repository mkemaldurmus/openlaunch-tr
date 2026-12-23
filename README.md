# OpenLaunch-TR (base skeleton)

Personal project: an open diagnostic alternative approaching a professional
multi-brand scan tool (reference: Launch X-431 PAD9 LINK) for Linux/Windows,
with Turkey-market brand priority.

## Decisions locked

- Platform: Linux + Windows desktop (Tauri UI later; CLI first).
- Brands: brand-pack profiles, Turkey priority order:
  Renault/Dacia, Fiat/Stellantis, Ford, VAG, Hyundai, Kia, Toyota, Opel,
  BMW, Mercedes-Benz.
- Safety: simulator mode allows full write tests
  (DTC clear, write-by-identifier, routines). Real-vehicle mode is
  read-only, enforced in core: only read services (0x19, 0x22, 0x3E).

## Base code

Dependency-free Rust (std only) so it builds/tests offline with no downloads:

- `crates/openlaunch-core` — transport trait, ISO-TP framing, UDS client
  (session control, tester present, SecurityAccess, read/write DID, DTC
  read/clear, RoutineControl, VIN autoscan, ID sweep), brand profiles,
  in-memory simulator (session + security gating, writable coding DID,
  simulated routines).
- `crates/openlaunch-cli` — `openlaunch-cli` binary against the simulator.

```sh
cargo test --offline
cargo run -p openlaunch-cli -- brands
cargo run -p openlaunch-cli -- scan renault
cargo run -p openlaunch-cli -- sweep renault             # ID-range topology sweep
cargo run -p openlaunch-cli -- session renault 0 03      # extended session
cargo run -p openlaunch-cli -- read-vin fiat 0
cargo run -p openlaunch-cli -- read-did renault 0 F199   # current coding bytes
cargo run -p openlaunch-cli -- write-did renault 0 F199 DEADBEEF  # sim: session+security+write+readback
cargo run -p openlaunch-cli -- routine renault 0 start FF00
cargo run -p openlaunch-cli -- routine renault 0 stop FF00
cargo run -p openlaunch-cli -- read-dtc ford 1
cargo run -p openlaunch-cli -- clear-dtc renault 0            # sim: works
cargo run -p openlaunch-cli -- clear-dtc renault 0 --mode real # blocked
cargo run -p openlaunch-cli -- write-did renault 0 F199 DEADBEEF --mode real # blocked
```

Notes:

- CLI invocations are stateless (fresh simulator per command); multi-step
  flows like extended session -> SecurityAccess -> write DID -> readback run
  inside one command and are covered by unit tests.
- Single-frame ISO-TP limit: write DID data max 4 bytes for now.
- Simulator SecurityAccess level 1 seed/key lives in `openlaunch-core::sim`
  (`SIM_SEED`, `sim_key_for_seed`). Sim routines: `FF00` Oil service reset,
  `FF01` DPF regeneration, `FF02` EPB retract.

## CI

`.github/workflows/ci.yml` runs tests and release builds on Ubuntu + Windows,
uploads the CLI binaries as artifacts, and creates a GitHub Release on `v*`
tags. GitHub-hosted Actions are currently blocked on this private repo
(account billing / spending limit); make the repo public or fix billing to
enable.

## Next spikes

- ELM327/STN ASCII transport + local TCP simulator using `std::net` (zero
  new crates) so the CLI can talk to an emulator over 127.0.0.1:35000.
- Multi-frame request support (FF/CF + FlowControl) for writes > 4 bytes.
- ddt4all `projects.json` schema inspection / Renault DID importer (needs
  ~5 MB data file — ask before downloading).
- Tauri v2 + React/TS UI, SocketCAN/vcan, real adapter HAL (big downloads;
  defer until WiFi/CI).
