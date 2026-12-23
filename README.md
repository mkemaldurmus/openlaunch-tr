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
  autoscan, ID sweep, DID-range scan), ELM327/STN ASCII transport over TCP or
  serial (11-bit and 29-bit CAN, STN HS-CAN/MS-CAN switching, std-only Unix
  serial via `stty`) + TCP server, ddt4all `projects.json` importer
  (std-only JSON parser), brand profiles, in-memory simulator (session +
  security gating, writable coding DID, simulated routines, multi-frame
  request reassembly).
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
cargo run -p openlaunch-cli --bin openlaunch-cli -- did-scan renault 0 F180 F1FF  # 0x22 DID discovery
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
- ELM327 transport runs in raw CAN mode (`ATCAF0`, `ATH1`): 11-bit headers use
  `ATSH<3-hex-id>`, 29-bit headers use `ATSP7` + `ATCP <hh>` + `ATSH hh hh hh`;
  response lines are `<id> <hex bytes>` (3 hex digits for 11-bit, 8 for
  29-bit). ISO-TP payloads still include the PCI byte.
- Simulator SecurityAccess level 1 seed/key lives in `openlaunch-core::sim`
  (`SIM_SEED`, `sim_key_for_seed`). Sim routines: `FF00` Oil service reset,
  `FF01` DPF regeneration, `FF02` EPB retract.

### Real adapters: serial + STN bus switching

`--elm` also accepts a serial device path on Unix (for a Vgate vLinker FS /
OBDLink EX or ELM327 clone). The port is configured raw 8N1 via the system
`stty`; the default baud rate is 115200 and can be overridden with `@baud` or
`--baud`. STN adapters switch buses with `STP33` (HS-CAN) / `STP53` (Ford
MS-CAN, select with `--bus ms`); plain ELM327 clones fall back to `ATSP6` for
HS-CAN only.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- scan renault --elm /dev/ttyUSB0
cargo run -p openlaunch-cli --bin openlaunch-cli -- scan renault --elm /dev/ttyUSB0@38400
cargo run -p openlaunch-cli --bin openlaunch-cli -- read-vin ford 2 --elm /dev/ttyUSB0 --bus ms
```

Notes:

- Serial support is Unix-only for now (no external crates). On Windows use
  `--elm host:port` behind a serial-to-TCP bridge or the in-process
  simulator until the native Win32 serial HAL lands.
- 29-bit UDS request ids (e.g. `0x18DA10F1`) are sent as extended frames
  automatically when passed to the core client.
- MS-CAN requires STN-based hardware (and the pin 3/11 connection on the
  vehicle); it is rejected cleanly on plain ELM327 clones.

### ddt4all `projects.json` importer

`projects.json` is ddt4all's vehicle-to-ECU addressing catalog (ECU names,
11-bit + 29-bit CAN request/response IDs, DoIP addresses); it does not hold
DID/parameter definitions. The upstream file is **GPL-3.0 data**, so it is
not bundled here — keep it locally at `data/ddt4all/projects.json`
(`data/` is gitignored), or point the CLI at any path.

```sh
# Fetch for local use (5.2 MB) — not committed:
mkdir -p data/ddt4all
curl -fsSL -o data/ddt4all/projects.json \
  https://raw.githubusercontent.com/cedricp/ddt4all/master/src/ddt4all/resources/projects.json

# List projects (optional filter, e.g. renault, dacia)
cargo run -p openlaunch-cli --bin openlaunch-cli -- ddt4all-list data/ddt4all/projects.json renault

# Dump imported ECUs for a project code or unique name substring
cargo run -p openlaunch-cli --bin openlaunch-cli -- ddt4all-ecus data/ddt4all/projects.json X52
```

## CI

`.github/workflows/ci.yml` runs tests and release builds on Ubuntu + Windows,
uploads the CLI + simulator binaries as artifacts, and creates a GitHub
Release on `v*` tags. The repo is public, so GitHub-hosted Actions run free;
CI is green on Linux and Windows.

## Next spikes

- Windows native serial HAL (Win32 COM port configuration) and Linux
  SocketCAN/vcan transport without external crates.
- ddt4all ECU DID/parameter database importer (`ecu.zip`/XML, separate from
  `projects.json`; the upstream archive is large, so ask before downloading).
- Recorded TX/RX macro runner (JSON service routines from serial sniffing).
- Tauri v2 + React/TS UI, Android build (big downloads; defer until WiFi).
