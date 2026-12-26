> **Detailed reference (moved from `README.md`).** For the short overview, quick start and documentation map, start with [`../README.md`](../README.md). Turkish summary: [`../README.tr.md`](../README.tr.md).

# OpenLaunch-TR

Personal project: an open diagnostic alternative approaching a professional
multi-brand scan tool (reference: Launch X-431 PAD9 LINK) for Linux/Windows,
with Turkey-market brand priority.

## Decisions locked

- Platform: Linux first, Windows build kept working (Tauri UI later; CLI first).
- Brands: brand-pack profiles, Turkey priority order:
  Renault/Dacia, Fiat/Stellantis, Ford, VAG, Hyundai, Kia, Toyota, Opel,
  BMW, Mercedes-Benz.
- Safety: simulator mode allows full write tests
  (DTC clear, write-by-identifier, routines). Real-vehicle operation is
  tiered and enforced in core: default `--mode real` (`RealReadOnly`)
  allows read-class UDS services (0x10 01/03 reading sessions, 0x19, 0x21,
  0x22, 0x3E — 0x21 is ReadDataByLocalIdentifier, read-only by definition)
  and read-class OBD-II modes (01, 02, 03, 06, 07, 09, 0A); 0x10 02
  programming and all other session subfunctions are blocked in every real
  tier. `--allow-clear-dtc` (`RealClearDtc`) adds only DTC clears (UDS/KWP
  0x14, OBD 04, KWP1281 05) with a mandatory SHA-256 JSON pre-clear backup.
  `--allow-write` (`RealWrite`) adds explicit write/control services with the
  read-before-write backup guard plus OBD PID 0x42 >= 11.8 V and PID 0x0C
  == 0 RPM (KOEO) preflight. Raw/obd-raw/macro 0x2E/0x14/04 bypasses are
  blocked.
- Session black box: every real-mode connection writes raw TX/RX frames to
  `sessions/<YYYY-MM-DD>_<VIN>.jsonl` and `.candump` (VIN sniff/rename from
  F190/Mode 09 PID 02, flushed per frame, `tools/replay_ecu.py --candump`
  compatible); `--session-dir` / `OPENLAUNCH_SESSION_DIR` override the
  directory, `--no-session-log` disables it, and `sessions/` is gitignored.
- Controlled dependencies: core is std-first with a locked, approved set of
  crates (`rusqlite` bundled/FTS5, `serialport` without libudev,
  `aes`/`cmac`/`sha2`, dev-only `proptest`); all tests run offline with
  `cargo test --workspace --offline --locked`.

## Base code

Std-first Rust with the controlled crates above so it builds/tests offline
with `--locked`:

- `crates/openlaunch-core` — transport trait, ISO-TP framing (SF/FF/CF +
  FlowControl with block size), UDS client (session control, tester present,
  SecurityAccess, read/write DID, DTC read/clear with status + failure type,
  RoutineControl, VIN autoscan, ID sweep, DID-range scan; robustness: NRC
  0x78 ResponsePending replies are awaited up to 64 times for the final
  response, and a request failing with 0x7F/0x33 re-enters the remembered
  session, re-derives the SecurityAccess key and retries once — so an ECU
  reset mid-flow recovers transparently), generic SAE J1979
  OBD-II client (Modes 01/02/03/04/07/09/0A, live PID decoders, supported-PID
  bitmap walk, readiness monitors, freeze frame, VIN/CVN/CalID/ECU name),
  JSON TX/RX macro runner (recorded service routines with exact/prefix/contains
  response checks and core read-only gating per step), guided service-function
  catalog (21 workshop functions: oil reset, DPF regen/replacement reset, EPB
  service/calibration, battery registration, throttle relearn, SAS calibration,
  ABS bleed, TPMS reset, injector coding, gearbox adaptation, A/C calibration,
  CKP learn, NOx/AdBlue reset, fuel-filter reset, air-suspension calibration,
  window normalization, proxy alignment, BSI reset), actuation tests
  (10 bi-directional IO controls: fuel pump, cooling fan, A/C clutch, horn,
  headlamp, turn signal, wiper, brake lamps, door lock, window), advanced UDS
  services (ECUReset 0x11, InputOutputControlByIdentifier 0x2F,
  CommunicationControl 0x28, ControlDTCSetting 0x85, ReadDTCInformation 0x19
  subfunctions 01/02/04/06/0A with DTC snapshots and extended data records),
  standard ECU identification DIDs, read-only vehicle health
  report (all UDS modules + DTCs + OBD readiness/freeze frame/live PIDs),
  JSON Lines live-data logger, raw UDS/OBD request commands with the same
  tiered safety gate (raw 0x2E/0x14 and OBD Mode 04 bypasses blocked in all
  real modes), write preflight, clear/read-before-write backups and session
  black-box logging, std-only JSON stringifier, offline DTC description
  lookup in English and Turkish (codes + failure types),
  lookup, VIN decoding with WMI brand matching and sweep-based vehicle
  identification, live-data signal catalog with scale/offset decoding and batched
  multi-DID `0x22` reads, Linux SocketCAN raw transport (direct libc
  FFI, no crates) + virtual-ECU server, ISO 13400 DoIP client transport over
  TCP (vehicle announcement, routing activation, entity status, alive check,
  diagnostic messages with ACK/NACK) + DoIP vehicle-gateway simulator,
  ELM327/STN ASCII transport over TCP or
  serial (11-bit and 29-bit CAN, STN HS-CAN/MS-CAN switching, `ATSP6/7/8`
  protocol switching + K-Line probe; cross-platform `serialport` HAL with
  timeouts/DTR/RTS/break/10400 baud and USB port discovery) + TCP server,
  ddt4all `projects.json` importer
  (std-only JSON parser), brand profiles with 8–9 ECU topology packs
  (engine/powertrain, gearbox, ABS, SRS airbag, instrument cluster, EPS
  steering, HVAC, parking assist, body), in-memory simulator (session +
  security gating, writable coding DID, simulated routines, multi-frame
  request reassembly, live OBD-II data with changing samples).
- `crates/openlaunch-cli` — `openlaunch-cli` (diagnostic CLI),
  `openlaunch-sim` (ELM327 ASCII over TCP simulator server),
  `openlaunch-can-sim` (raw SocketCAN virtual-ECU server on Linux) and
  `openlaunch-doip-sim` (DoIP/TCP virtual-ECU gateway server).

```sh
cargo test --workspace --offline --locked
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
cargo run -p openlaunch-cli --bin openlaunch-cli -- clear-dtc renault 0 --mode real # blocked in RealReadOnly
cargo run -p openlaunch-cli --bin openlaunch-cli -- clear-dtc renault 0 --allow-clear-dtc --backup-dir backups # RealClearDtc + pre-clear JSON backup
cargo run -p openlaunch-cli --bin openlaunch-cli -- write-did renault 0 F199 DEADBEEF --mode real # blocked in RealReadOnly
cargo run -p openlaunch-cli --bin openlaunch-cli -- write-did renault 0 F199 DEADBEEF --allow-write --backup-dir backups # RealWrite + backup guard + voltage/RPM KOEO preflight
```

### Vehicle health report and live-data logging

`health <brand> [out.json]` is a read-only full-vehicle scan: every brand-pack
module is probed for UDS DTC records (each enriched with its snapshot/freeze
record and extended data when the module supports `0x19 0x04/0x06`) and VIN,
and the OBD-II layer adds Mode 09
vehicle info, Mode 01 monitor status/readiness, Mode 03/07/0A DTCs, Mode 02
freeze frame, Mode $06 monitor test results and a set of live Mode 01 PIDs. The report is compact JSON with a
top-level rating (`faults`, `attention`, `healthy`) and summary counts; saving
to a file writes the same JSON.

Provenance marks (Caruspex pattern): the report carries
`"provenance":"simulator"|"vehicle"` and `"unconfirmed":true|false` —
simulator data and imported sections are always flagged unconfirmed, the
HTML report shows a yellow "Unconfirmed" banner in sim mode and an
"unconfirmed" badge with reason on the imported section. Imported-data
commands (`live-file`, `run-file`, `function-file`, `live-obdb`,
`live-odx`, `run-odx`) likewise emit `"provenance":"imported",
"unconfirmed":true`.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- health renault
cargo run -p openlaunch-cli --bin openlaunch-cli -- health fiat /tmp/fiat-health.json
cargo run -p openlaunch-cli --bin openlaunch-cli -- health renault --mode real  # read-only, allowed
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-log renault 0C,05,42 5 /tmp/live.jsonl --interval-ms 200
# With --ecu-file, health adds an "imported" section (first live request
# of the ddt4all file — or first convertible OBDb command for the ECU's
# CAN id: Mode-$22 preferred, otherwise any service mode such as Mode-$21
# via obdb::read_live_command; when no command matches a pack ECU id the
# file's first live command is sent to its own `hdr`, e.g. Leaf SOH on
# 0x79B — read against the matched ECU), and `live` defaults
# to that request's signals instead of the built-in catalog:
cargo run -p openlaunch-cli --bin openlaunch-cli -- health renault --ecu-file data/ddt4all/ecu-json/EMS3125.json
cargo run -p openlaunch-cli --bin openlaunch-cli -- live renault 0 --ecu-file data/ddt4all/ecu-json/EMS3125.json
cargo run -p openlaunch-cli --bin openlaunch-cli -- health renault --html /tmp/health.html  # printable HTML report
cargo run -p openlaunch-cli --bin openlaunch-cli -- raw renault 0 22F190       # raw UDS request via ISO-TP
cargo run -p openlaunch-cli --bin openlaunch-cli -- raw renault 0 2EF199DEADBEEF --mode real # blocked
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-raw renault 010C       # raw OBD request via 0x7DF
```

### Auto-VIN identification

`decode-vin <vin>` splits a VIN (ISO 3779) into WMI/VDS/model-year/plant/
serial and matches the brand pack by WMI — including Türkiye plants
(`NM0` Ford Otosan, `SB1` Toyota Sakarya). `identify <brand>` sweeps the
standard physical ranges with TesterPresent, reads the VIN (`0xF190`) from
the first answering ECU and reports the auto-matched profile plus every
responder; `matched` tells whether the pack used to open the transport
agrees with the vehicle. Read-class only, so it works in `--mode real`.

Standard 17-character VINs can also be found without any brand knowledge via
`auto` (the Web GUI's **Auto detect (Auto-VIN)** button): within a 3-second
budget it tries 11-bit 500k (OBD `0x7DF` Mode 09 PID 02 → UDS `0x7E0` DID
F190), 29-bit 500k (OBD `0x18DB33F1` → UDS `0x18DA10F1`, Fiat Egea/Doblo),
11-bit 250k and K-Line (ELM `ATSP3`/`ATSP5` + `0902`). The VIN is enriched
with the unified SQLite WMI table (913 WMIs) and vPIC VDS rules (24,158
schemas / 398,670 patterns) to return brand profile, ECU list,
`unified_brand`, per-attempt trace, `session_log` paths and
`vehicle_verified:false`; the MCP whitelist exposes `auto` too.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- auto --no-session-log
cargo run -p openlaunch-cli --bin openlaunch-cli -- auto --elm 127.0.0.1:35000
```

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- decode-vin VF112345678901234
cargo run -p openlaunch-cli --bin openlaunch-cli -- decode-vin NM0XXX000A0000001   # Ford Otosan (illustrative)
cargo run -p openlaunch-cli --bin openlaunch-cli -- identify renault
cargo run -p openlaunch-cli --bin openlaunch-cli -- identify bmw --mode real
```

With `--ecu-dir <dir>`, `identify` also reads part number (F187) and
software version (F189) from the VIN ECU and auto-selects the matching
file from a ddt4all data directory indexed by AutoIdent fields:

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- ecu-index data/ddt4all/ecu-json idx.json
cargo run -p openlaunch-cli --bin openlaunch-cli -- identify renault --ecu-dir data/ddt4all/ecu-json
```

### Live data: signal catalog and batch DID reads

`signals` lists the internal live-data catalog: named DID signals with byte
offset/length, signedness, endianness and the `value = raw * scale + offset`
conversion — the common schema external databases (OBDb, ddt4all `ecu.zip`)
will be normalized into when imported. `live` reads signals with **one
batched multi-DID `0x22` request** (`22 2001 2002 ...`) instead of asking
DID-by-DID, then decodes each field. Values drift between samples on the
simulator, so repeated sampling looks alive. Works in `--mode real`
(read-class service).

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- signals
cargo run -p openlaunch-cli --bin openlaunch-cli -- live renault 0                 # whole catalog, 1 sample
cargo run -p openlaunch-cli --bin openlaunch-cli -- live renault 0 2001,2002,2008 5 --interval-ms 200
cargo run -p openlaunch-cli --bin openlaunch-cli -- live renault 0 3 --interval-ms 200  # samples only
cargo run -p openlaunch-cli --bin openlaunch-cli -- live renault 0 2001 --mode real
```

### Interactive terminal (`repl`)

`repl` loops over stdin lines and dispatches each through the normal
command runner with the launch-time flags fixed (put `--mode`, `--elm`,
`--can`, `--doip` before `repl`). Lines are whitespace-split (no quoting
in v1); empty lines are skipped, `exit`/`quit` or EOF ends the session,
and a failing command prints its error JSON but the session continues.
Each line opens its own transport, matching one-shot semantics. This is
the std-only stepping stone toward a GUI front-end.

```sh
printf 'brands\nscan renault\nread-vin renault 0\nexit\n' | \
  ./target/release/openlaunch-cli repl
./target/release/openlaunch-cli --mode real repl   # interactive, read-only
```

### Web GUI (`web`)

`web [host:port]` (default `127.0.0.1:8080`) serves a dependency-free
browser front-end over std TCP: brand/mode selectors (`sim`, `real`
read-only, `real-clear-dtc`, `real-write`), Auto detect (Auto-VIN) button,
one-click buttons (health report, scan, DTC, OBD status/live, live signals,
guided functions, actuators, KWP, seedkeys), a macro runner (bundled
`macros/*.json`), ECU-file controls (service catalog, run-file,
function-file, live-file, OBDb summary/live over ddt4all+OBDb files),
actuation controls and a free-form command box. Every action POSTs
`{args, mode}` to `/api/run`, dispatched through the same command
runner as the CLI/REPL, with launch-time transport flags
(`--elm/--can/--doip`, default simulator) fixed server-side — the GUI
works identically over in-memory sim, SocketCAN (`--can vcan0`), DoIP
or ELM transports. `GET /api/unified/search?q=...&limit=N` exposes the
read-only unified SQLite FTS5 index.

The page also embeds a dependency-free live chart (`<canvas id="chart">`,
`collectSeries`/`renderChart`): after every `/api/run` response with a
`samples` array (`obd-live`, `live`, `live-file`, `live-obdb`,
`live-odx`) it groups readings by name+unit and draws one colored line
per series (per-series scale, latest value in the legend, 0..n-1 sample
axis). Fewer than two samples shows a hint instead of an empty plot.
This is the std-only stepping stone toward a native tablet/desktop UI.

```sh
./target/release/openlaunch-cli web 127.0.0.1:8080
# then open http://127.0.0.1:8080/ in a browser
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{"args":["health","renault"],"mode":"real"}' http://127.0.0.1:8080/api/run
```

**Read-only MCP endpoint (`POST /mcp`)**: the same web server exposes a
minimal Model Context Protocol JSON-RPC 2.0 endpoint
(`initialize` → protocol version echo + `serverInfo`, `ping`,
notifications → HTTP 202 empty body, `tools/list`, `tools/call`;
unknown methods return JSON-RPC `-32601`, malformed JSON HTTP 400
`-32700`). Three tools are advertised: `openlaunch` with
`{"args":["brands"]}` (or `["health","renault"]`, `["auto"]`,
`["dtc-code","P033F"]`, `["obd-live","renault","0C,42","2"]`, …),
`dtc_lookup` with `{"code":"P0301"}`, and `unified_search` with
`{"query":"P0100","limit":10}` (read-only unified SQLite FTS5).
Tool calls are **read-only by construction**: only
whitelisted read commands run (`brands`, `scan`, `sweep`, `identify`,
`auto`, `health`, `read-*`, `dtc-info`/`dtc-code`/`dtc-detail`, `obd-pids`/
`obd-read`/`obd-live`/`obd-dtc`/`obd-mode06`/`obd-info`, `battery-test`,
`live`/`live-file`/`live-odx`, `actuators`/`functions`/`signals`,
`odx`/`obdex`/`obdb`/`lbl`/`dbc`, KWP/`kwp1281-*` reads, `seedkey*`,
`correlate`, `obd-eval`, `unified`/`ports`/`doctor`, …), while write/control/raw
commands (`write-did`, `clear-dtc`, `obd-clear-dtc`, `kwp*-clear`,
`kwp1281-clear`, `raw`, `routine`, `run-file`, `run-odx`, `function`,
`actuate`, `macro`, `io-control`, `ecu-reset`, `control-dtc`, `rollback`, …)
are rejected with an `isError` tool result. Every call is additionally forced
into `SafetyMode::RealReadOnly` (UDS `0x10 01/03` reading sessions,
`0x19/0x21/0x22/0x3E`; OBD modes `01/02/03/06/07/09/0A` only; `0x10 02` and
all write/control services blocked), and the flags `--mode`, `--real`,
`--allow-clear-dtc`, `--allow-write`, `--html`, `--unsafe-write`,
`--backup-dir`, `--session-dir`, `--no-session-log` are refused so the mode
cannot be widened and no file output/logging can be triggered. Set
`OPENLAUNCH_MCP_LOG=/path/activity.jsonl` to
append one `{ts,tool,args,ok}` line per `tools/call` (blocked and failed
calls included, `ok:false`; best-effort, logging errors never fail the
call).

```sh
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"dtc_lookup","arguments":{"code":"P033F"}}}' \
  http://127.0.0.1:8080/mcp
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' http://127.0.0.1:8080/mcp
```

**Launcher (window stays open):** `./openlaunch.sh` runs the web GUI, or
pass any CLI command (`./openlaunch.sh brands`, `./openlaunch.sh repl`,
`./openlaunch.sh kwp1281-dtc vag`). When run from a terminal (or a
double-clicked desktop launcher) it prints `Press Enter to close...` after
the command finishes so the window does not disappear; set
`OPENLAUNCH_NO_PAUSE=1` to skip the pause (e.g. in scripts/CI). It uses
`target/release/openlaunch-cli` when built, otherwise `target/debug`.

### Actuation tests and advanced UDS services

`actuators <brand>` lists the bi-directional controls available for a brand;
`actuate <brand> <id> <value>` runs the extended session + SecurityAccess +
InputOutputControlByIdentifier (`0x2F`) sequence in the simulator. Toggle
actuators accept `on`/`off`, percent actuators `0..100` (`on` = 100,
`off` = 0); `release`, `reset` and `freeze` send IO-control parameters
0x00/0x01/0x02 back to the ECU. `io-control` exposes the raw `0x2F` call,
`ecu-reset` sends `0x11`, and `control-dtc` sends `0x85`.

DTC information goes beyond the basic list: `dtc-info` reads the DTC count by
status mask (`0x19 0x01`) plus the supported-DTC list (`0x19 0x0A`), and
`dtc-detail` reads the snapshot/freeze-frame record (`0x19 0x04`, decoded into
live readings) and extended data record (`0x19 0x06`: occurrence counter,
aging counter, odometer and battery voltage at failure). All are read-class,
so they work in `--mode real`; every control service above is blocked in
default `RealReadOnly` / `RealClearDtc` and only becomes available in
`RealWrite` (`--allow-write`) after the mandatory voltage/KOEO preflight.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- actuators renault
cargo run -p openlaunch-cli --bin openlaunch-cli -- actuate renault horn on
cargo run -p openlaunch-cli --bin openlaunch-cli -- actuate renault cooling-fan 55
cargo run -p openlaunch-cli --bin openlaunch-cli -- actuate renault cooling-fan release
cargo run -p openlaunch-cli --bin openlaunch-cli -- io-control renault 0 F002 adjust 37
cargo run -p openlaunch-cli --bin openlaunch-cli -- ecu-reset renault 0 hard
cargo run -p openlaunch-cli --bin openlaunch-cli -- control-dtc renault 0 off
cargo run -p openlaunch-cli --bin openlaunch-cli -- dtc-info renault 0
cargo run -p openlaunch-cli --bin openlaunch-cli -- dtc-detail renault 0 P0301
cargo run -p openlaunch-cli --bin openlaunch-cli -- actuate renault horn on --mode real # blocked
```

The simulator also answers the standard ECU identification DIDs in
`0xF180..0xF1FF`: active session (`F186`), part number (`F187`), software
number/version (`F188`/`F189`), supplier (`F18A`), serial number (`F18C`),
VIN (`F190`), hardware/supplier versions (`F193`/`F195`), system name
(`F197`) and the writable coding DID (`F199`), so `did-scan` finds all of
them.

### Generic OBD-II / EOBD (SAE J1979)

The `obd-*` commands use functional CAN id `0x7DF` (answer from `0x7E8`;
simulator answers via its engine ECU). In default `--mode real`
(`RealReadOnly`) only read modes are allowed; `obd-clear-dtc` is rejected by
the core gate before any frame is sent. `--allow-clear-dtc` (`RealClearDtc`)
or `--allow-write` (`RealWrite`) enables Mode 04 clear after a mandatory
SHA-256 JSON pre-clear backup; the command output includes the `backup` path
and `dtcs_backed_up` count.

`--watch-pending` on `obd-live` / `obd-log` polls pending DTCs (Mode 07)
after every sample: the first poll is a baseline, later polls report only
newly appeared codes in `"pending":{"codes":[...],"new":[...]}` and the
run's accumulated `"new_pending":[...]` (a code that disappears and returns
counts again). The core type is `obd::PendingMonitor`.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-pids renault
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-status renault      # MIL, DTC count, readiness
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-read renault 0C    # RPM
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-live renault 0C,05,42 5 --interval-ms 200
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-dtc renault all    # stored + pending + permanent
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-mode06 renault     # Mode $06 monitor test results
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-freeze renault
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-info renault       # VIN, CalID, CVN, ECU name
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-clear-dtc renault  # sim: works
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-clear-dtc renault --mode real # blocked in RealReadOnly
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-clear-dtc renault --allow-clear-dtc --backup-dir backups # pre-clear JSON backup
```

### Guided battery/alternator test (4 steps)

`battery-test <brand> [samples_per_stage]` runs a Caruspex-style 4-step
battery check over OBD-II PID `0x42` (control module voltage): **rest**
(engine off, ignition on), **crank** (lowest voltage during cranking),
**idle-charge** (engine idling, loads off) and **loaded-charge** (idling
with headlights, A/C and rear defogger). Each stage samples the PID
(default 3 samples; `--interval-ms` is the pause between stages for the
operator to perform the prompted action) and gets a `good` / `attention`
/ `fail` verdict with a note; `overall` is `pass` only when every stage is
good. Generic 12 V lead-acid thresholds (`battery.rs`); read-only, so it
also works in `--mode real`. The simulator's PID `0x42` follows a
deterministic 12-sample profile (12.6 V / 9.8 V / 14.2 V / 13.6 V) so a
default run reports `pass` end to end.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- battery-test renault
cargo run -p openlaunch-cli --bin openlaunch-cli -- battery-test renault --interval-ms 0
```

### Guided service functions ("special functions")

`functions <brand>` lists the Launch-style special functions offered for a
brand; `function <brand> <id>` runs the full guided flow (extended session,
SecurityAccess, RoutineControl start, status poll, finalize on the simulator)
and prints the stage trace. `start`, `stop` and `status` run individual
RoutineControl subfunctions instead. In default `RealReadOnly` and
`RealClearDtc`, all guided functions are blocked by the core gate; in
`RealWrite` (`--allow-write`) they require the voltage/KOEO preflight.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- functions renault
cargo run -p openlaunch-cli --bin openlaunch-cli -- function renault oil-reset
cargo run -p openlaunch-cli --bin openlaunch-cli -- function renault steering-angle-calibration
cargo run -p openlaunch-cli --bin openlaunch-cli -- function vag gearbox-adaptation
cargo run -p openlaunch-cli --bin openlaunch-cli -- function fiat proxy-alignment
cargo run -p openlaunch-cli --bin openlaunch-cli -- function renault dpf-regen --mode real # blocked
```

With `--ecu-file <path>` the catalog unifies: `functions` appends the
file's imported RoutineControl requests (`"source":"ddt4all"`) to the
built-in entries (`"source":"builtin"`), and `function <brand> <name>`
falls back to an imported request of that name, executed through the
same guided flow (`run|start|stop|status` mapped to template/start/stop/
results; ECU defaults to index 0 unless overridden). Built-in ids win
on name collisions.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- functions renault --ecu-file data/ddt4all/ecu-json/EMS3125.json
cargo run -p openlaunch-cli --bin openlaunch-cli -- function renault OilReset --ecu-file /tmp/run-fixture.json
```

Brand-specific functions are filtered per brand: `gearbox-adaptation` (VAG),
`proxy-alignment` (Fiat/Opel), `bsi-reset` (Renault), `nox-reset` /
`adblue-reset` (SCR brands), `air-suspension-calibration` (VAG/BMW/Mercedes);
the rest are offered across the ten brand packs. ECU selection uses the brand
pack's module roles (engine/ABS/body/gearbox) and can be overridden with the
optional trailing `ecu_index`.

### Recorded TX/RX macros (JSON service routines)

Macros are recorded request/response sequences (from serial or CAN sniffing)
or hand-written steps. Each step sends one raw payload through ISO-TP and can
check the response with `expect` (exact), `expect_prefix`, `expect_contains`
and `expect_min_len`; `save` captures a passing step's response under a
name that later steps can splice into their `tx` with `${name}`,
`${name[index]}` or `${name[start..end]}` placeholders (whole tokens; the
trace shows the resolved payload actually sent, and unknown names fail
the step before anything is transmitted — see
`macros/routine_echo.json`), `delay_ms` waits (or is a pure delay when
`tx` is absent), and `allow_failure` continues after a failed step for
diagnostic sweeps.

```json
{
  "name": "Oil service reset",
  "steps": [
    {"name": "extended session", "tx": "10 03", "expect": "50 03"},
    {"name": "request seed", "tx": "27 01", "expect_prefix": "67 01"},
    {"name": "send key", "tx": "27 02 B7 6E F3 22", "expect": "67 02"},
    {"name": "start routine", "tx": "31 01 FF 00", "expect_prefix": "71 01 FF 00"}
  ]
}
```

`request_id` (top-level or per step) overrides the brand ECU's request id; a
macro can also set `ecu` as the default brand-pack ECU index. The CLI prints a
JSON trace with `passed`, `failed_step` and every step's TX/RX/error, and exits
with status 2 when a step fails. Every request goes through the UDS client, so
`--mode real` (RealReadOnly) blocks write services before they reach the bus;
in `RealClearDtc`/`RealWrite`, macro steps that would bypass the backup guard
(`0x2E`, `0x14`) are blocked — use `write-did`/`clear-dtc` instead.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- macro renault macros/oil_reset.json
cargo run -p openlaunch-cli --bin openlaunch-cli -- macro renault macros/coding_write.json
cargo run -p openlaunch-cli --bin openlaunch-cli -- macro renault macros/obd_read.json --mode real
cargo run -p openlaunch-cli --bin openlaunch-cli -- macro renault macros/coding_write.json --mode real # blocked, exit 2
```

### Linux SocketCAN / vcan lab

`--can <iface>` opens a raw SocketCAN socket using direct libc FFI (no crates).
`openlaunch-can-sim` serves the same in-memory virtual ECUs as raw ISO-TP CAN
frames on a virtual or real CAN interface. Create a local `vcan0` bus once
(needs root or an unprivileged user+network namespace):

```sh
sudo modprobe vcan
sudo ip link add dev vcan0 type vcan
sudo ip link set up vcan0

# Terminal 1: raw SocketCAN virtual ECU (defaults: renault vcan0)
./target/release/openlaunch-can-sim renault vcan0

# Terminal 2: CLI directly on the CAN bus
./target/release/openlaunch-cli read-vin renault 0 --can vcan0
./target/release/openlaunch-cli write-did renault 0 F199 00112233445566778899AABBCCDDEEFF --can vcan0
./target/release/openlaunch-cli obd-status renault --can vcan0
./target/release/openlaunch-cli obd-info renault --can vcan0
```

Without root, the same smoke test runs inside an unprivileged namespace:

```sh
unshare -Urn bash -c '
  ip link add dev vcan0 type vcan; ip link set dev vcan0 up
  ./target/release/openlaunch-can-sim renault vcan0 & SIM=$!; trap "kill $SIM" EXIT
  sleep 0.3
  ./target/release/openlaunch-cli obd-status renault --can vcan0
'
```

On a real vehicle, `--can can0` works with any SocketCAN interface (e.g.
Peak PCAN-USB with `can0`, or `slcan` for CANable) and `--mode real` is
required for the tiered safety gates (default `RealReadOnly`; `--allow-write`
for explicit writes; `--allow-clear-dtc` for DTC clears). SocketCAN is
Linux-only; on Windows use `--elm host:port` or the in-process simulator.

CAN FD: the SocketCAN transport enables `CAN_RAW_FD_FRAMES` when the
kernel/interface accepts it, and `--fd` switches UDS ISO-TP to 64-byte
FD framing (escape single frames, 62/63-byte segmentation, 32-bit
length escape) end-to-end through client and simulator. FD interfaces
need MTU 72 (`ip link set dev vcan0 mtu 72` for the virtual bus);
classical peers on the same bus keep working.

### DoIP over TCP (ISO 13400, Ethernet diagnostics)

`--doip host:port` speaks ISO 13400-2 diagnostics over IP (std TCP, no
crates): vehicle announcement, routing activation (0x0005/0x0006), entity
status (0x0003/0x0004), alive check (0x0007/0x0008) and diagnostic messages
(0x8001 with ACK 0x8002 / NACK 0x8003). The tester uses logical address
`0x0E00`; brand-pack ECUs are mapped to `0x0100 + index * 0x10`, and the
functional id `0x7DF` targets ECU 0. Outgoing ISO-TP frames are reassembled
into UDS payloads inside diagnostic messages, so **every existing command
works unchanged over DoIP** — including multi-frame transfers (synthetic
Flow Control), health reports, macros and guided functions. The core tiered
safety gate still blocks writes in default `--mode real` (`RealReadOnly`)
before anything is sent; `--allow-clear-dtc`/`--allow-write` opts into the
narrow scoped real tiers.

`openlaunch-doip-sim [brand] [host:port]` serves the in-memory virtual ECUs
as a DoIP entity (replies to routing activation, entity status and alive
check, and bridges diagnostic messages into the same simulator behind the
other transports):

```sh
# Terminal 1: DoIP vehicle gateway simulator (default renault 127.0.0.1:13400)
./target/release/openlaunch-doip-sim renault 127.0.0.1:13400

# Terminal 2: discovery + CLI over Ethernet
./target/release/openlaunch-cli doip-info renault --doip 127.0.0.1:13400
./target/release/openlaunch-cli read-vin renault 0 --doip 127.0.0.1:13400
./target/release/openlaunch-cli write-did renault 0 F199 00112233445566778899AABBCCDDEEFF --doip 127.0.0.1:13400
./target/release/openlaunch-cli obd-status renault --doip 127.0.0.1:13400
./target/release/openlaunch-cli health renault --doip 127.0.0.1:13400
./target/release/openlaunch-cli macro renault macros/oil_reset.json --doip 127.0.0.1:13400
```

On a real vehicle, `--doip <gateway-ip>:13400` targets any ISO 13400
entity (vehicle gateway / Ethernet OBD interface); `--mode real` applies the
same tiered safety gates as the CAN transports (default RealReadOnly). DoIP
works on Linux and Windows (plain TCP), and is mutually exclusive with
`--elm`/`--can`.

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
  29-bit). Protocol switching supports `ATSP6/7/8` and a K-Line probe
  (`ATSP3`/`ATSP5` + `0902`) for `auto`. ISO-TP payloads still include the
  PCI byte.
- Simulator SecurityAccess level 1 seed/key lives in `openlaunch-core::sim`
  (`SIM_SEED`, `sim_key_for_seed`). Sim routines: `FF00` Oil service reset,
  `FF01` DPF regeneration, `FF02` EPB retract.

### Real adapters: serial + STN bus switching

`--elm` also accepts a serial device path (for a Vgate vLinker FS /
OBDLink EX or ELM327 clone; `COMx` on Windows). Serial access uses the
controlled `serialport` crate (no `libudev` dependency) with raw 8N1,
configurable timeouts, DTR/RTS, break control and `10400` baud for K-Line —
so ELM CAN and KWP2000 K-line flows work over real COM/PTY ports on Linux
and Windows; `ports` lists USB diagnostic adapters by VID/PID. The default
baud rate is 115200 and can be overridden with `@baud` or `--baud`. STN
adapters switch buses with `STP33` (HS-CAN) / `STP53` (Ford MS-CAN, select
with `--bus ms`); plain ELM327 clones fall back to `ATSP6` for HS-CAN only.
K-Line timing helpers (25 ms KWP2000 fast-init, 5-baud KWP1281) live in
`kline_hal.rs`; the CLI `kwp1281-*` commands still use the simulator link.
`health --bus auto` (ELM only) scans the HS-CAN pack first,
switches to MS-CAN, sweeps the 0x700–0x77F window for extra modules,
merges them deduplicated into one report and restores HS-CAN — the
dual-bus scan a Launch performs on Ford-era vehicles (cluster/HVAC on
MS-CAN).

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- scan renault --elm /dev/ttyUSB0
cargo run -p openlaunch-cli --bin openlaunch-cli -- scan renault --elm /dev/ttyUSB0@38400
cargo run -p openlaunch-cli --bin openlaunch-cli -- read-vin ford 2 --elm /dev/ttyUSB0 --bus ms
```

Notes:

- Serial support now uses the `serialport` crate on both Linux and Windows
  (timeouts, DTR/RTS, break, 10400 baud, USB VID/PID listing); the older
  Unix-only `stty` path is gone.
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

### ddt4all ECU XML importer (`ecu.zip` data)

The DID/parameter/command definitions live in per-ECU XML files inside
ddt4all's `ecu.zip` (GPL-3.0 data — keep it local like `projects.json`,
e.g. extracted under `data/ddt4all/ecu/`). The std-only importer
(`xml.rs` + `ddt4all_ecu.rs`, built test-first against the upstream
format) parses ECU metadata (protocol CAN/KWP2000/ISO8, CAN IDs, baudrate,
projects, auto-idents, KWP keywords), named data definitions (size,
signedness, `(raw*step+offset)/divideby` scaling, value lists, ASCII) and
requests (sent-bytes templates, sent/received data items). Byte-aligned
read-request fields resolve into the same [`SignalDef`] live-data schema
used by the built-in catalog (`FirstByte` is 1-based over the response
stream; `0x22` responses carry a 3-byte SID+DID header).

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- ddt4all-ecu data/ddt4all/ecu/EMS3125.xml
# Live-read the signals of one imported request (default: first live
# request in the file) — needs an ECU that answers its DIDs:
cargo run -p openlaunch-cli --bin openlaunch-cli -- live-file data/ddt4all/ecu-json/EMS3125.json renault 0 ReadEngineSpeed 5
# Run one imported request (sent template with zero-filled input fields;
# in sim mode preceded by extended session + SecurityAccess) and decode
# the response fields (scaling, value lists, ASCII):
cargo run -p openlaunch-cli --bin openlaunch-cli -- run-file data/ddt4all/ecu-json/EMS3125.json renault 0 StartDiagnosticSession
# List the file's RoutineControl (0x31) service requests with categories:
cargo run -p openlaunch-cli --bin openlaunch-cli -- service-catalog data/ddt4all/ecu-json/EMS3125.json
# Execute a catalog routine through the guided flow (session + security +
# RoutineControl start/stop/results, response items decoded like run-file):
cargo run -p openlaunch-cli --bin openlaunch-cli -- function-file data/ddt4all/ecu-json/EMS3125.json renault 0 StartRoutineByLocalIdentifier start
```

Modern `ecu.zip` distributions (separate download, see upstream
discussions) contain the **JSON** internal format instead of XML; the
importer auto-detects JSON vs XML. Verified against a full `ecu.zip`
extract (5,674 ECU JSON files, kept local-only under `data/`):
**all 5,674 files parse**; e.g. the EMS312x file resolves 2,318 live
signals across 797 read requests out of 3,086 data definitions and
1,428 requests. In sim mode with `--ecu-file` and no real transport,
commands run against a simulator ECU generated from the imported file
itself (DID reads and routines answered from its definitions, synthetic
deterministic values), so health/live/function flows execute imported
definitions end-to-end without hardware.

### SecurityAccess seed-key algorithms

`seedkey.rs` ports 14 seed→key algorithms from
[UnlockECU](https://github.com/jglim/UnlockECU) (MIT, attributed in the
module header) — ESP9212/ESP level-1, VGS, Daimler standard, Honda,
Hyundai SIMK, Marquardt, Bosch/Continental powertrain, the VW matrix
powertrain algorithm and generic XOR/reverse/identity — plus the
PSA/Stellantis transform with its published per-ECU app-key table
([ludwig-v/psa-seedkey-algorithm](https://github.com/ludwig-v/psa-seedkey-algorithm),
GPL-3.0; `psa_app_key("MED17_4")` etc.), the VW/Audi SA2 bytecode VM
(`vw-sa2`; port of [bri3d/sa2_seed_key](https://github.com/bri3d/sa2_seed_key),
MIT — the tape from the FRF/ODX flash container is passed as the hex
parameter, e.g. `seedkey vw-sa2 1a1b1c1d 6802…`) and this crate's `sim`
key. They plug straight into the existing flow:
`UdsClient::security_access(id, level, |seed| unlock(algo, seed, params))`.
Test vectors were cross-checked against the upstream C# logic and the
two upstream SA2 vectors (`0x1a1b1c1d → 0x6a37f02e`,
`0xa04eb1ed → 0x3c7876d8`).

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- seedkeys
cargo run -p openlaunch-cli --bin openlaunch-cli -- seedkey esp9212 BEEF
cargo run -p openlaunch-cli --bin openlaunch-cli -- seedkey vgs DEADBEEF 11223344
cargo run -p openlaunch-cli --bin openlaunch-cli -- seedkey vw-sa2 1a1b1c1d 6802814993a55a55aa4a05878105952668058249845aa5aa558703f7806a4c
cargo run -p openlaunch-cli --bin openlaunch-cli -- seedkey sim 12345678   # B7 6E F3 22, matches the simulator
```

`--seedkey <algo[:param_hex]>` wires an algorithm into every guided
SecurityAccess flow (service functions, actuation, imported routines,
IO control, DID writes): the deriver is installed on the UDS client, so
the same selection works against the simulator (use `sim` or an
equivalent `xor:A55AA55A`) and against a real ECU with its definition
parameters, e.g. `--seedkey vgs:11223344`.

### OBDb Mode-$22 importer

[OBDb](https://github.com/OBDb) vehicle signalsets (CC BY-SA 4.0 data —
attribution required; data itself stays local-only under `data/`, like
the ddt4all database) describe SAE J1979-2 enhanced diagnostics: `0x22`
commands with named signals (`fmt.len` in bits, `bix` bit index,
`mul`/`div`/`add` scaling, `sign`, `unit`, `max` sentinel, `map`
labels). The importer converts byte-aligned signals into the shared
`SignalDef` schema and sub-byte fields into `BitSignalDef`, decoded by
`decode_bit_signal` (MSB-first for big-endian, LSB-first for
little-endian); `live-obdb` batch-reads one command's signals
(first Mode-$22 command matching the ECU's CAN id, or filter by signal
id/name), byte-aligned and bit-field alike.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- obdb data/obdb/bolt.json
cargo run -p openlaunch-cli --bin openlaunch-cli -- live-obdb data/obdb/bolt.json vag 0 RPM 5
```

EV battery profiles use the same importer: the `obdb` summary lists
`battery_signals` (SOH/health/capacity matches by id, name or path) for
any signalset. Verified locally against OBDb/Nissan-Leaf
(CC BY-SA 4.0, kept under local `data/obdb/` like the Bolt file):
130 commands / 309 signals / 111 converted, including
`LEAF_HVBAT_SOH`.

`live-obdb` also reads non-$22 commands: a signal filter selects the
first command containing that signal, and `obdb::read_live_command`
sends the command's own payload (`21 61` for the Leaf SOH → positive
`61 61 …` echo, data decoded after the echoed header with the same
scale/offset engine; bit fields included). With an explicit signal
filter, a command whose `hdr` differs from the chosen pack ECU is sent
to its own `hdr` (the Leaf SOH lives on 0x79B, not on a pack ECU id).
The simulator answers `21 61` with a synthetic battery-health record
(79.95 %) so the path is smoke-tested end to end; Mode 0x21 is
read-only and therefore also allowed in `--mode real`.

### Torque equations and DBC decoding (read-only)

`equation.rs` evaluates Torque-style OBD-II PID equations
(`obd-eval "(A*256+B)/4" 0C30` → 780): variables A–D from up to 4 bytes
(missing bytes default to 0), decimal and `0x` hex literals, unary
`- + ~`, precedence `| < ^ < & < << >> < + - < * / %`, parentheses,
f64 arithmetic with i64 bitwise/shift operators (shift counts clamped
to 0–63), division/modulo-by-zero errors, 500-char input limit and a
32-level nesting guard.

`dbc.rs` is a minimal read-only Vector DBC parser/decoder (`BO_`/`SG_`):
standard and extended message ids (bit 31 stripped, `extended` flag),
mux tokens skipped, scale/offset/min/max/unit/receivers, Intel
little-endian (`@0`, start = LSB) and Motorola big-endian (`@1`,
start = MSB, `pos%8==0 → +15 else -1`) bit extraction, two's-complement
sign extension and `text` formatting. `dbc <file>` summarizes messages;
`dbc <file> <message|0xID> <payload_hex>` decodes one payload and has no
transport/TX path at all.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- obd-eval '(A*256+B)/4' 0C30
cargo run -p openlaunch-cli --bin openlaunch-cli -- dbc path/to/vehicle.dbc
cargo run -p openlaunch-cli --bin openlaunch-cli -- dbc path/to/vehicle.dbc EngineData 300C50
```

### Hidden-signal correlation (deterministic, no ML)

`correlate.rs` compares numeric live-data series between two logs with
Pearson's r: a reference log of standard readings (`obd-live`/`live`
JSON documents or `obd-log` JSON Lines) and a candidate log (e.g. a
private block read through `live`/`live-file`). Series are labelled
`"<pid|did> <name>"`; a series missing a value in any sample is dropped
and constant series are skipped (zero variance). `correlate <ref>
<candidate> [min_abs_r]` (default 0.8, range 0–1) prints the ranked
matches (top 50): `reference`, `candidate`, `r`, `abs_r`, `samples`,
`direction` (`positive`/`negative`). Verified on real CLI logs:
`obd-live renault 0C,05 4` vs `live renault 0 2001,2002 4` →
`0x0C Engine speed` ↔ `0x2001 Engine speed`, r `1.000000`.

```sh
openlaunch-cli obd-live renault 0C,05 4 > ref.json
openlaunch-cli live renault 0 2001,2002 4 > cand.json
openlaunch-cli correlate ref.json cand.json 0.8
```

### J2534 Pass-Thru (Windows)

On Windows, `--j2534 <dll>` loads any SAE J2534 Pass-Thru driver DLL at
runtime (`LoadLibraryA`/`GetProcAddress`, std-only FFI — nothing linked
at build time) and exposes its CAN channel as a regular transport, so
every command works over professional VCIs (Mongoose, Scanmatik,
Tactrix-style devices). The classic J2534-1 v04.04 `PASSTHRU_MSG` layout
is used; protocol logic (`J2534Client`/`J2534Transport`) is tested
cross-platform against a fake DLL backed by the in-memory simulator,
and the loader itself is verified by the Windows CI job.

```powershell
.\openlaunch-cli.exe scan renault --j2534 C:\Windows\System32\mongoosepropluscan.dll
```

### KWP2000 (ISO 14230) for pre-2012 vehicles

Early-2000s ECUs (Fiat Linea/Punto/Doblo, Renault Megane II/Clio III,
older Fords) speak KWP2000 instead of UDS. The `kwp.rs` module implements
the ISO 14230 frame format (`Fmt/Tgt/Src/payload/checksum`, extended
length byte >= 63 bytes) with StartCommunication (`0x10 0x81` → keyword
bytes), ReadDTC (`0x18`), ReadDataByLocalIdentifier (`0x21`, decoded
through the same signal catalog when the local id matches) and ClearDTC
(`0x14`). A KWP-specific safety gate allows read-class services in
default `--mode real` (RealReadOnly) and blocks clears/writes before the bus;
`kwp-clear` in real mode requires `--allow-clear-dtc` (or `--allow-write`)
and writes a mandatory SHA-256 JSON pre-clear backup, returning its `backup`
path and `dtcs_backed_up` count. Behind the
`KwpLink` trait there are two links: the in-memory simulator (default,
`transport:"kwp-sim"`) and `ElmKwpLink`, a real ELM327/STN adapter in
KWP mode (ATSP6 fast-init / ATSP5 5-baud, hex payloads, `>` prompt
framing) selected with `--elm host:port` or `--elm /dev/ttyUSB0`
(`transport:"kwp-elm"`). The ELM path is verified against a fake ELM in
tests; no physical adapter was available during development.

With `--iso9141`, the same `kwp-*` commands speak ISO 9141-2 instead:
the ELM link selects ATSP3 (5-baud init handled by the adapter), the
client skips the StartCommunication exchange (fixed 0x08/0x08 keyword
bytes), and the simulator answers services without a session gate —
covering pre-2006 K-line vehicles (Megane I/Clio II, Palio/Albea,
Astra G, Golf IV era).

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp-start fiat
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp-dtc fiat
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp-live fiat 2001
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp-clear renault            # sim: works
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp-clear renault --mode real # blocked in RealReadOnly
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp-clear renault --allow-clear-dtc --backup-dir backups # pre-clear backup
```

### KWP1281 (legacy VAG KKL, simulator)

`kwp1281.rs` adds the block-oriented KWP1281 protocol used by pre-2002
VAG ECUs (Golf 4, Passat B5, Octavia, Audi A3/A4 era): 5-baud wake-up
with the ECU address (engine `0x01`, gearbox `0x02`, ABS `0x03`,
instruments `0x17`, …), `0x55` sync + keyword bytes (`0x01 0x8A` →
protocol 1281), per-byte complement acknowledge, and blocks
`[length][counter][title][body…][0x03]` with a shared block counter.
The client covers ident (`0x00`), fault-code read (`0x07` → 3-byte
records `[hi, lo, status]`, 5-digit VAG codes like `00515`), fault-code
delete (`0x05`, blocked in default `--mode real`; requires
`--allow-clear-dtc`/`--allow-write` plus a mandatory pre-clear JSON backup),
measurement group read
(`0x29` → `0xE7` triplets `[type, A, B]` decoded with the VAG sensor-type
formulas) and end communication (`0x06`). The in-memory `Kwp1281Sim`
line speaks the full byte-level handshake (ident blocks with
`"OPENLAUNCH KWP1281 SIM ECU"`, faults `00515`/`00513`, groups 1–2:
780 rpm / 90 °C / 14.2 V / 2.5 % and 840 rpm / 108 °C / 14.0 V / 6.0);
`kwp1281-*` commands use it (`transport:"kwp1281-sim"`). Block layout,
counter rules and sensor formulas are grounded in the MIT-licensed
`gmenounos/kw1281test` implementation (attribution in the module);
**unverified on a real KKL adapter/vehicle** — a serial bit-bang KKL
link is future work.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp1281-ident vag
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp1281-dtc vag
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp1281-live vag 1
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp1281-clear vag            # sim: works
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp1281-clear vag --mode real # blocked in RealReadOnly
cargo run -p openlaunch-cli --bin openlaunch-cli -- kwp1281-clear vag --allow-clear-dtc --backup-dir backups # pre-clear backup
```

### WP12/WP13: unified DB, adapter doctor, backups and real-mode safety tiers

- `unified <db> stats|search|dtc|vehicle|proxi|routines|seedkey|wmi` queries
  the read-only rusqlite FTS5 `data/openlaunch_unified.sqlite` (965,827 rows,
  `vehicle_verified:false`); WP18-B adds `search <q> [--brand B] [--kind K]
  [--limit N]`, `data-status` (dataset_ledger 240/240 + freshness), `data-sync
  [--strict]`, `stale_data_warning` in `dtc-code`/`health`/`identify`/Web
  `/api/unified/search`, and MCP read-only whitelist entries `search` +
  `data-status`. `dtc-code` and `health` auto-enrich from the
  default DB when present, and MCP adds `unified_search`.
- `ports` lists USB/serial diagnostic adapters by VID/PID. `doctor [brand]`
  classifies the adapter (`StnObdLink`/`VLinker`/`StandardElm`/
  `RestrictedClone`), probes MS-CAN/29-bit/multi-frame support, detects
  FCA/Renault SGW or VAG SFD gates and prints a Turkish physical cable guide.
  In `RealReadOnly` it only sends `0x22` and the harmless `0x10 0x03`
  extended reading session (never `0x2E`/`0x27`/`0x14`/`0x31`).
- `write-did --backup-dir <dir>` (default `backups/`) enforces the
  read-before-write guard: `0x22` read → atomic SHA-256 JSON backup →
  `0x2E` write → `0x22` readback. If the pre-read or disk write fails, no
  `0x2E` frame is sent. `rollback <backup.json>` verifies checksum/fields
  and restores the old value (simulation or `--allow-write`; blocked in
  `RealReadOnly`/`RealClearDtc`). `RealWrite` output includes `mode`,
  `backup` and the `preflight` report (`PID 0x42` voltage >= 11.8 V and
  `PID 0x0C` RPM == 0 KOEO).
- Real DTC clears (`clear-dtc`, `obd-clear-dtc`, `kwp-clear`,
  `kwp1281-clear`) require `--allow-clear-dtc` or `--allow-write` and write
  a mandatory SHA-256 JSON pre-clear backup (`source:"read-before-clear"`,
  `vehicle_verified:false`, DTC list + status); output includes `backup`
  and `dtcs_backed_up`. Read/disk failure sends no clear frame.
- The web mode selector offers `sim`, `real` (read-only),
  `real-clear-dtc` and `real-write`; the legacy `--unsafe-write` flag is
  not implemented and is blocked by MCP.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- unified data/openlaunch_unified.sqlite search P0100 5
cargo run -p openlaunch-cli --bin openlaunch-cli -- ports
cargo run -p openlaunch-cli --bin openlaunch-cli -- doctor fiat
cargo run -p openlaunch-cli --bin openlaunch-cli -- write-did renault 0 F199 DEADBEEF --allow-write --backup-dir backups
cargo run -p openlaunch-cli --bin openlaunch-cli -- rollback backups/<backup>.json --allow-write
cargo run -p openlaunch-cli --bin openlaunch-cli -- clear-dtc renault 0 --allow-clear-dtc --backup-dir backups
```

### VCDS `.lbl` label files (blocks, fields, REDIRECT chains)

`lbl.rs` parses Ross-Tech VCDS label files (`.lbl`/`.LBL`): `;` comments,
measurement blocks (`BBB,F,Text[,extra…]` with `F=0` block title and
`1..=N` field labels; extra columns such as sensor ids and `Range:` notes
kept as `extra`) and adaptation channels (`A`-prefixed block numbers).
`REDIRECT,<target>,<pattern>[,<pattern>…]` lines are parsed; patterns
without `-` match the part-number suffix (e.g. `BH`), wildcard-free
patterns match the full normalized part number, `?` matches one character
and `*` any run. `resolve_in_dir(dir, part_number, address)` searches
`<PN>.LBL` first, then the generic `<PN without suffix>.LBL`, then
`<first two chars>-<address>.LBL` when an address is supplied, and follows
matching redirects up to 10 hops with cycle detection (missing redirect
targets and cycles are errors; when no pattern matches the file's own
blocks apply). `lbl <labels_dir> <part_number> [address]` resolves a
label file and emits its blocks/fields/redirects as JSON. Verified against
a real GPL-3.0 VCDS label file (`jazdw/vag-blocks` `03G-906-018-DT.lbl`,
local-only download): 85 blocks (69 measuring, 16 adaptation), and a
generic-file redirect to it matched via a real `REDIRECT` pattern; the
in-tree tests use fixtures only.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- lbl path/to/labels "03G 906 018 DT"
cargo run -p openlaunch-cli --bin openlaunch-cli -- lbl path/to/labels "1J0 919 837 B" 17
```

### LAUNCH `.x431`/`.dzx` log reader

`x431.rs` reads LAUNCH diagnostic log files (`.x431`/`.dzx`) — a std-only
port of the MIT-licensed `ucukertz/x431-to-csv` reader (Copyright © 2025
ucukertz, MIT; attribution in the module). It follows the same binary
layout: u32 table offset at `0x0c` (relative to `0x10`), eight
length-prefixed header records, length-prefixed point-value strings to
EOF, column count at `0x134` (byte / 4), two passes of 4-byte column-header
index entries at `0x138` (`n. name (unit)`), and a record block pointed to
by the u16 at `0x11c` (`ptr + 8`: u32 record count; cells follow as 4-byte
entries with u16 point-value index `index - 9`, unknown → `0`; rows =
`(records_count / 4) / column_count`). Unlike the reference tool,
truncated/corrupt files return `Error::Protocol` instead of panicking.

`X431Log { column_count, columns, point_values, rows }` exposes the decoded
log; `to_csv()` renders RFC-4180-style CSV (comma/quote/newline fields
quoted). `x431 <file> [max_rows]` emits JSON (`columns`, `rows`, `total_rows`,
`column_count`, `point_count`; optional `max_rows` trims returned rows) and
is also exposed through the read-only MCP whitelist. Verified with synthetic
fixtures built from the format (unit tests + CI smoke), not a real Launch
log (none in the repo).

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- x431 path/to/log.x431
cargo run -p openlaunch-cli --bin openlaunch-cli -- x431 path/to/log.dzx 20
```

### 3-tier DTC resolver (brand → corporate family → generic)

`dtc_resolver.rs` resolves a DTC description in three tiers and always
reports where the text came from (`dtc_tier`, `dtc_source`):

1. **Tier 1 — brand table** (`brand:<id>`): `--dtc-table <file.json>`
   `{"tables": {"opel": {"P1234": "EN text" | {"description": "...",
   "description_tr": "..."}}}}` (aliases `en` / `tr` accepted).
2. **Tier 2 — corporate family chain** (`family:<scope>`): Opel → `gm`,
   `chevrolet`, `oldsmobile`, `saturn`; Fiat → `stellantis`, `psa`,
   `peugeot`, `citroen`; VAG → `vw`, `volkswagen`, `audi`, `seat`, `skoda`;
   Hyundai → `hyundai-kia`, `kia` (and back); Renault → `dacia` (and back).
3. **Tier 3 — generic**: OBDex title (`obdex`; prefers a `tr` title when
   the local YAML has one, else its EN title), else the builtin EN/TR
   tables (`builtin`), else generic category text (`generic`).

A row without `description_tr` falls back to the builtin TR translation
(1217 codes), then the OBDex title, then generic TR. `read-dtc`,
`dtc-info` and `kwp-dtc` emit `dtc_tier` and `dtc_source` next to
`description` / `description_tr`; `obdex.rs` now parses optional `de`
and `tr` title (and `tr` description) keys.

```sh
openlaunch-cli read-dtc renault 0 --dtc-table path/to/dtc-tables.json
openlaunch-cli dtc-info renault 0            # no table: dtc_tier 3, builtin
openlaunch-cli dtc-code P0313               # builtin EN/TR lookup (no ECU session)
```

### OBDex enriched DTC database

[OBDex](https://github.com/foerbsnavi/OBDex) (CC0-1.0 data) provides
9,533 reviewed generic DTC entries with titles, descriptions, likely
causes, symptoms and repair difficulty in per-family
`*_enriched.yaml` files (~33 MB total; keep local-only under
`data/obdex/`). `--obdex <path-or-dir>` loads them (std-only targeted
YAML parser); `read-dtc` then enriches each detail with an `obdex`
object (title, description, causes, symptoms, difficulty, related
codes), and the `obdex` command looks a single code up directly.
Descriptions are English (upstream EN/DE; a local file may add `tr`
title/description keys, parsed when present). The built-in tables now
cover 1217 codes with Turkish translations (the original ~111 plus 40
from a first batch, 106 from a second and 96 each from third–twelfth
batches translated using OBDex EN+DE context — fuel/boost, EGR, EVAP,
sensors, charging/transmission, O2 sensors, fuel trim/temperature/
rail pressure, injectors, throttle/pedal, turbo boost/wastegate, charge
air cooler bypass/fan, injection pump metering, cylinder contribution/
balance, injection quantity, cold-start, thermostat, misfire, ignition
A/B and C–L control signals, ignition coils E–L, knock sensors A–D,
crank/cam position sensors, timing reference signals, glow plug
circuits/modules, cylinder 1–8 pressure/combustion performance, camshaft
actuators A/B, AIR switching/control valves, catalyst efficiency/heaters/
temperature sensors, EVAP leak/purge/vent circuits, EGR B control/flow,
EVAP purge flow sensor, exhaust pressure sensors & control valves A/B,
fan 3/overspeed, refueling vapor / fuel fill door circuits, EGR
temperature C/D, exhaust brake input, closed-loop EGR limits, crankcase
ventilation hose/sensor, EVAP leak sides, catalyst heater circuits,
idle air control/cold-start idle, brake switch/vacuum, crankcase
pressure, PCV filter, oil pressure, fan speed sensor, cold-start camshaft
timing A/B, PCV valve/heater, A/C refrigerant/evaporator sensors,
intake air heater, exhaust gas temperature sensors, power steering,
brake booster, oil pressure B sensor, cruise control signals/inputs,
reductant module, brake pedal position, battery monitor, active grille
air shutter A/B/C, thermostat heater, restraint deployment, stop-start/
economy/driver-mode switches, coolant pressure, cold-start timing
performance, park brake, oil bypass valve, reductant heater/pump supply,
exhaust aftertreatment relay, stop-start status, control-module internal
processor/torque/sensor performance, generator/charging circuits,
VIN/odometer/immobilizer programming, A/C clutch relay, lamp outputs,
fuel pump module, glow plug module, unauthorized software detection,
sensor reference voltage B, actuator supply A and intake manifold tuning
valve codes); `describe_tr_enriched` falls
back to the OBDex English title when no Turkish translation exists yet,
and that fallback is what `read-dtc`, `dtc-info`, KWP DTC output and the
health report emit in their `description_tr` fields when `--obdex` is
supplied. `dtc-code <code>` looks a code up in the built-in EN/TR tables
directly (`known` plus `description`/`description_tr`; generic category
text when unknown).

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- obdex data/obdex
cargo run -p openlaunch-cli --bin openlaunch-cli -- obdex data/obdex P0301
cargo run -p openlaunch-cli --bin openlaunch-cli -- read-dtc renault 0 --obdex data/obdex
cargo run -p openlaunch-cli --bin openlaunch-cli -- health renault --obdex data/obdex --html /tmp/health.html
```

With `--obdex`, health module DTCs also carry the enriched title and
likely-cause labels in JSON (`obdex_title`/`obdex_causes`) and inline in
the HTML report's Guide lines.

### ODX-D importer

`odx.rs` parses the ODX-D XML subset used by real diagnostic databases
(grounded in the `somersault` PDX examples from
[mercedes-benz/odxtools](https://github.com/mercedes-benz/odxtools),
MIT): base-variant metadata, data-object properties (coded/physical
types, LINEAR and TEXTTABLE compu-methods, units), request/response
parameters and diag services. Byte-aligned response parameters convert
to `SignalDef`, sub-byte ones to `BitSignalDef`; RoutineControl-shaped
services are extracted for the catalog. TEXTTABLE compu-methods map raw
values/ranges to labels (`park`/`reverse`/`drive`, `true`/`false`, …);
`decode_service_response` applies those labels as `text` (empty unit)
for both `run-odx` and `live-odx`, while LINEAR/IDENTICAL values keep
numeric text + unit. `odx <file>` summarizes a database and `live-odx`
reads one service's signals (heuristics for SID/DID/routine-id
extraction from constant parameters are documented in the module; full
ODX variant inheritance is future work).

A `.pdx` archive is a ZIP of ODX XML files: `odx`/`live-odx`/`run-odx`
accept a single `.odx-d`/XML file, an unpacked `.pdx` **directory**
(`parse_dir` merges every `*.odx-d` file, cross-file references
resolve — verified on the real `somersault` sample directory), or a
`.pdx` archive (`parse_pdx` reads its `*.odx-d` entries through the
system `unzip` tool — std-only, no zip crate; requires `unzip` on
PATH).

Variant inheritance and truncation: `<BASE-VARIANT>` / `<ECU-VARIANT>`
elements are parsed into `OdxVariant` metadata (`parents`,
`excluded_services`, `excluded_dops` from `PARENT-REF` /
`NOT-INHERITED-*`). `flatten_variant("name-or-id")` merges ancestors
parent-first, lets a variant's own items override inherited ones by ODX
ID, drops inherited items whose short name appears in its
`NOT-INHERITED-*` lists, lists the most-derived item first on a
short-name collision, ignores non-variant parent refs (e.g.
`PROTOCOL-REF`) and errors on inheritance cycles. `odx <file>` lists
the variants; `odx <file> <variant>` summarizes the flattened variant
(verified on the real `somersault` sample: `somersault_lazy` drops
`do_backward_flips`/`set_operation_params` → 6 services,
`somersault_assiduous` adds `headstand` → 9 services). Response
decoding follows a truncation rule: trailing parameters that do not
fully fit the received record stop the scan (the decodable prefix is
kept).

DTC-DOP descriptions: `<DTC-DOP>` elements are parsed into
`OdxDatabase::dtc_dops` (`OdxDtcDop { id, short_name, dtcs }`). Each
`<DTC>` inside `<DTCS>` yields an `OdxDtc` (`id`, `short_name`,
`trouble_code` decimal or `0x…` hex, optional `display_code`, `text`
from `<TEXT>`/`<DESC>`, optional `level`, `is_temporary` from
`IS-TEMPORARY`); `OdxDtc::code()` uses the explicit
`DISPLAY-TROUBLE-CODE` when present, else decodes the 2-byte SAE J2012
`TROUBLE-CODE` (`0x0301` → `P0301`). `<DTC-REF>` resolves against DTC
definitions in the same DB (including across merged `.odx-d` files) and
`<LINKED-DTC-DOPS>` inherits a referenced DTC-DOP's list: local DTCs
win by short name, `NOT-INHERITED-DTC-SNREFS` drop names, missing refs
are tolerated and cycles error. DTC-DOPs participate in variant
`flatten_variant` (inherited from parents, `NOT-INHERITED-DOPS` filters
them, most-derived first); the `odx` CLI JSON now includes `dtc_dops`
with resolved codes/texts. Shape follows odxtools'
`DtcDop`/`DiagnosticTroubleCode` XML (MIT); currently fixture-verified —
the local `somersault` sample has no DTC-DOP elements. Lookups:
`dtc_dop(name_or_id)`, `dtc_by_code(code)`, `OdxDtcDop::dtc_by_code`.

```sh
cargo run -p openlaunch-cli --bin openlaunch-cli -- odx path/to/database.odx-d
cargo run -p openlaunch-cli --bin openlaunch-cli -- odx path/to/database.odx-d my_ecu_variant
cargo run -p openlaunch-cli --bin openlaunch-cli -- odx path/to/unpacked-pdx-dir
cargo run -p openlaunch-cli --bin openlaunch-cli -- odx path/to/archive.pdx
cargo run -p openlaunch-cli --bin openlaunch-cli -- live-odx path/to/database.odx-d renault 0
# Execute a service end-to-end (guided session/security with the
# --seedkey deriver, payload built from ODX parameters, response decoded):
cargo run -p openlaunch-cli --bin openlaunch-cli -- run-odx path/to/database.odx-d renault 0 oil_reset start
# ODX files also work through the unified --ecu-file path (auto-detected
# alongside ddt4all/OBDb): routine services join the `functions` catalog
# with source "odx", run via the generic `function` fallback, and feed
# the health report imported section and `live`:
cargo run -p openlaunch-cli --bin openlaunch-cli -- functions renault --ecu-file path/to/database.odx-d
cargo run -p openlaunch-cli --bin openlaunch-cli -- function renault oil_reset --ecu-file path/to/database.odx-d
# service-catalog auto-detects ODX-D vs ddt4all, and the web UI now has
# ODX summary / run-service / live buttons next to the ECU-file tools:
cargo run -p openlaunch-cli --bin openlaunch-cli -- service-catalog path/to/database.odx-d
```

## License

GPL-3.0 (see `LICENSE`). External reference data/code (ddt4all projects
database, OBDb signal definitions, seed-key algorithms) is used under its
own upstream license with attribution when imported; see the importer
modules for provenance notes. `x431.rs` ports the `.x431`/`.dzx` reader
from `ucukertz/x431-to-csv` (MIT, Copyright © 2025 ucukertz).

## CI

`.github/workflows/ci.yml` runs tests and release builds on Ubuntu + Windows,
smokes the CLI (`auto` Auto-VIN, `session 03`, `clear-dtc --allow-clear-dtc`,
`write-did --allow-write` blocking, session log creation), the ELM327 TCP
loopback, DoIP TCP loopback and Linux `vcan0` SocketCAN loopback (10 brands,
29-bit Fiat, CAN-FD, PTY), uploads the CLI + simulator binaries as artifacts,
and creates a GitHub Release on `v*` tags. CI smoke steps are defined in the
workflow; Windows CI has not been run locally (`vehicle_verified:false` for
all real-vehicle paths).

## Data inventory and local dictionary wiring (WP15–WP17)

- `tools/data_inventory.py` is a stdlib-only, deterministic, read-only scanner
  over every file entry in `data/` (BOM/UTF-16/UTF-8/cp1252/Latin-1 fallbacks,
  JSON/JSONL/CSV/TSV/XML/YAML/DBC/LBL/SQLite/ZIP-XZ inspection, zero execution
  of discovered code). `--strict` requires `skipped=0`, `unaccounted=0` and a
  complete 7-label partition (`linked/parsed/read/reference/binary/quarantined/
  deferred`); `docs/DATA_INVENTORY_REPORT.md` holds the current ledger and the
  exact deferred/quarantined path groups. Malformed upstream files are
  quarantined with path+reason and never rewritten (`vehicle_verified: false`).
- `Auto9Db::load_with_local_dirs` merges runtime-only local dictionaries:
  brand directories (`hyundai`, `toyota`, `mercedes`, `bmw`, `honda`, `vag`,
  `gm`, `nissan`, `mitsubishi`, `lada`, `stellantis/dtc/pypsadiag`) plus
  per-file mappings for mixed trees (`global`, `ev`, `rising`, `ford` Ford vs
  Mazda, `stellantis/dtc/kierandrewett` marques). JSON flexible schemas,
  driveforgelabs TSV/dsoprea TXT tables, numeric 24-bit hex codes and
  hyphenated PSA codes are accepted; official Automotive-9 entries always win.
- `tools/import_psa_re.py` converts the local Apache-2.0 `data/stellantis/psa-re`
  `diag/**/dtcs.yml` subset (363 files / 7,630 unique codes) into gitignored
  `data/stellantis/psa-re-parsed/dtc/*.json`; the 7 brand JSONs are wired via
  `LOCAL_DTC_FILES`. Upstream YAML/ECU metadata is untouched and remains
  `deferred` until an ECU parser exists.
- `--auto9` / `--dtc-table` supplied to `health` resolve module DTCs into
  `local_description`, `local_description_tr`, `dtc_source` and `dtc_tier` in
  JSON + HTML (existing fields preserved). `identify --ecu-dir data/ddt4all`
  recursively indexes nested `ecu-json/` and PyPSADiag ECU JSON metadata.
- Cold-load guard: `health --oem-dir data/ddt4all` takes >120 s and is never
  auto-loaded by default commands, MCP, status, CI or tests. WP16 bench
  execution remains `BLOCKED` (`tools/bench_check.py status` exit 2).
- Goal round (2026-12-25): K-Line StartCommunication `[0x81]`/`C1 8F 8F` and
  serial echo stripping; UDS malformed DTC rejection + UDsoncan/ISO-TP/CAN-FD
  vectors; `caruspex.rs` (65 ECU CSV), BMW 6-hex catalog (1,144), PyPSADiag
  metadata (102/55/195), `psa_re.rs` + `import_psa_re.py --ecus` (486 ECU
  metadata / 9 platform JSONs), `caruspex`/`psa-re`/`pypsadiag metadata`/
  `dtc-bulk bmw-numbers` CLI; 7-format real trace replay + sanitized fixtures;
  `real-write-gate`/`elm327-kline`/`realtrace-corpus` cross suites (80/80 PASS);
  public TR manuals (9 PDFs, `manuals-kb ... turkey-public`) + OCR schematics
  (`tools/ocr_schematics.py`); inventory snapshot at round 1: 102,779 files,
  0 skipped, 0 unaccounted/quarantined, 51 deferred candidates (all closed
  in round 2 below).
- Goal round 2 (2026-12-25): closed all 51 deferred candidates. PSA-RE
  `dids/lids/routines/ioctls` YAML -> 20,513 records (`psa_re_diag.rs`,
  `psa-re-diag` CLI), PSA-RE buses/topology -> 2,943 frame files / 27,664
  signals / 11 platform JSONs / 675 topology nodes / 118 cars
  (`psa_re_buses.rs`, `psa-re-buses` CLI), Caruspex `scopes/unconfirmed/
  variants` CSV (79/109/24 rows, `caruspex-tools` CLI), ODX
  `VEHICLE-INFO-SPEC` parser (`OdxVehicleInfo`, `odx-vehicle` CLI, VW36X
  file). Selective GPL-3.0 Subaru DIT import (`tools/fetch_subaru_dit.py`,
  `subaru_dit.rs`, `subaru-dit` CLI): 59 files / 3.65 MB, 5 logger
  profiles, 1,216 DTCs, 3 DBCs (77 msgs / 460 signals). VW TP2.0 codec/state
  machine (`tp20.rs`, 12 unit + 5 CSV-vector integration tests including
  MNTC/MNT timeout retries, RNR `T_WAIT_MS`/`MNTB`, and A3 active
  keep-alive). J2534 mock
  DLL (`tools/mock_j2534.c`, 166-check Linux host selftest
  `tools/j2534_mock_selftest.c`) + Windows CI smoke; J2534 Rust FFI fixed
  to classic 04.04 ABI (5-arg Connect, 4-arg WriteMsgs). WP18-B single
  source of truth: modular `tools/ingestors/*.py` + Auto-Sniffer +
  `tools/sync_data.py` -> **1,168.5 MiB / 965,827 rows / 6,269 sources** and
  `dataset_ledger` **240/240** (`IN_SQLITE` 166, `ATTACHED_SQLITE` 1,
  `EXTERNAL_TOOL` 47, `NO_USABLE_DATA` 26, `UNLINKED_DATA` 0),
  `data_tags.json` synced, 307/307 unified checks (incl. live new-folder
  freshness->auto-sniff->search regression), cross pipeline **80 pass /
  0 fail / 7 skip**. Inventory final: **108,776 files / 14,034,770,149
  bytes**, 0 skipped, 0 unaccounted, 1 quarantined, 0 deferred. Cargo test:
  **967 passed (+1 ignored)**: 848 core + 78 CLI + 31 proptest_fuzz + 5
  tp20_vectors + 3 real_trace + 2 local/odx integration. All imported
  records remain `vehicle_verified:false`. Earlier round 3 (push `becc482`):
  deterministic TP2.0 timeout/retry (`MNTC`/`MNT`), RNR `T_WAIT_MS`/`MNTB`,
  and A3 keep-alive added; real GitHub Actions CI run 51723886911 is green
  on Linux and Windows, including MSVC build of `mock_j2534.dll`,
  `dumpbin /exports`, and `read-vin`/`obd-status --j2534` smoke. Real
  vehicle/bench hardware remains unverified.

## Next spikes

- Real hardware validation on bench/vehicle: ELM/STN adapters, J2534 DLL,
  K-Line/KKL serial link, real DIDs/DTCs (`vehicle_verified:false` until then).
- Real brand DID/DTC data on top of the 8–9 ECU topology packs (external
  importers above); `service <id> --auto` alias with post-run DTC clear.
- Use imported ddt4all DID definitions against the simulator/real ECUs
  (live-data screens from imported files, routine/actuator catalogs from
  imported requests); `ecu.zip` data stays local-only under `data/`.
- Production DTC database and UDS service coverage beyond the current set.
- Tauri v2 + React/TS UI, Android build (big downloads; defer until WiFi).
