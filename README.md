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

- `crates/openlaunch-core` — transport trait, ISO-TP framing (SF/FF/CF +
  FlowControl with block size), UDS client (session control, tester present,
  SecurityAccess, read/write DID, DTC read/clear, RoutineControl, VIN
  autoscan, ID sweep), ELM327 ASCII transport + TCP server, brand profiles,
  in-memory simulator (session + security gating, writable coding DID,
  simulated routines, multi-frame request reassembly).
- `crates/openlaunch-cli` — `openlaunch-cli` (diagnostic CLI) and
  `openlaunch-sim` (ELM327 ASCII over TCP simulator server).

```sh
cargo test --offline
cargo run -p openlaunch-cli --bin openlaunch-cli -- brands
cargo run -p openlaunch-cli --bin openlaunch-cli -- scan renault
cargo run -p openlaunch-cli --bin openlaunch-cli -- sweep renault             # ID-range topology sweep
cargo run -p openlaunch-cli --bin openlaunch-cli -- session renault 0 03      # extended session
cargo run -p openlaunch-cli --bin openlaunch-cli -- read-vin fiat 0
cargo run -p openlaunch-cli --bin openlaunch-cli -- read-did renault 0 F199   # current coding bytes
cargo run -p openlaunch-cli --bin openlaunch-cli -- write-did renault 0 F199 DEADBEEF  # sim: session+security+write+readback
cargo run -p openlaunch-cli --bin openlaunch-cli -- routine renault 0 start FF00
cargo run -p openlaunch-cli --bin openlaunch-cli -- routine renault 0 stop FF00
cargo run -p openlaunch-cli --bin openlaunch-cli -- read-dtc ford 1
cargo run -p openlaunch-cli --bin openlaunch-cli -- clear-dtc renault 0            # sim: works
cargo run -p openlaunch-cli --bin openlaunch-cli -- clear-dtc renault 0 --mode real # blocked
cargo run -p openlaunch-cli --bin openlaunch-cli -- write-did renault 0 F199 DEADBEEF --mode real # blocked
```

### ELM327 over TCP (local emulator lab)

`openlaunch-sim` serves the in-memory simulator as ELM327 ASCII on TCP
(default `127.0.0.1:35000`, fresh simulator per connection). The CLI can use
that transport with `--elm host:port`:

```sh
# Terminal 1: ELM327 TCP simulator
cargo run -p openlaunch-cli --bin openlaunch-sim -- renault 127.0.0.1:35000

# Terminal 2: CLI through the ELM327 transport
cargo run -p openlaunch-cli --bin openlaunch-cli -- scan renault --elm 127.0.0.1:35000
cargo run -p openlaunch-cli --bin openlaunch-cli -- write-did renault 0 F199 00112233445566778899AABBCCDDEEFF --elm 127.0.0.1:35000
cargo run -p openlaunch-cli --bin openlaunch-cli -- sweep renault --elm 127.0.0.1:35000
```

Notes:

- CLI invocations are stateless (fresh simulator per command, or fresh
  connection to `openlaunch-sim`); multi-step flows like extended session ->
  SecurityAccess -> write DID -> readback run inside one command and are
  covered by unit tests.
- Multi-frame ISO-TP requests/responses are supported (FF + CFs + Flow
  Control, block size honoured, STmin ignored in sim), so write DID data can
  exceed the 4-byte single-frame limit.
- ELM327 transport runs in raw CAN mode (`ATCAF0`, `ATH1`): request header set
  via `ATSH<id>`, response lines are `<id> <hex bytes>`; 29-bit frames are not
  supported yet.
- Simulator SecurityAccess level 1 seed/key lives in `openlaunch-core::sim`
  (`SIM_SEED`, `sim_key_for_seed`). Sim routines: `FF00` Oil service reset,
  `FF01` DPF regeneration, `FF02` EPB retract.

## CI

`.github/workflows/ci.yml` runs tests and release builds on Ubuntu + Windows,
uploads the CLI + simulator binaries as artifacts, and creates a GitHub
Release on `v*` tags. GitHub-hosted Actions are currently blocked on this
private repo (account billing / spending limit); make the repo public or fix
billing to enable.

## Next spikes

- ddt4all `projects.json` schema inspection / Renault DID importer (needs
  ~5 MB data file — ask before downloading).
- Real adapter HAL: serial (`serialport` crate) + STN/ELM command extensions
  (`STP33`/`STP53` MS-CAN switching), SocketCAN/vcan on Linux.
- Tauri v2 + React/TS UI, Android build (big downloads; defer until WiFi/CI).
