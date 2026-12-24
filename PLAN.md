# OpenLaunch-TR — Living Plan & Status

**Last updated:** 2026-12-24 · **Tests:** 260 core + 28 CLI (all green, Linux + Windows CI)
**Repo:** <https://github.com/mkemaldurmus/openlaunch-tr> (GPL-3.0)
**Reference target:** Launch X-431 PAD9 LINK feature set/capacity, as close as practical.

This file is the living plan. It supersedes the status parts of
`OpenLaunch_TR_Implementation_Guide.md` (the original blueprint, kept for the
hardware kit and brand-by-brand reference tables). Update this file at every
milestone and keep the numbers honest.

---

## 1. Goal & hard constraints

- Personal, multi-brand automotive diagnostic platform, simulator-first, Linux
  first (Windows build kept working).
- **std-only Rust**: zero external crates. All tests run offline with
  `cargo test --workspace --offline --locked`; release builds with
  `cargo build --workspace --release --offline --locked`.
- **No download > 50 MB without asking.** Current Linux path needs 0 MB of new
  downloads. Large data (`ddt4all` `ecu.zip`, OBDex YAMLs) stays local under
  `data/` (gitignored) and is never redistributed.
- **Safety:** `--mode sim` allows write tests (DTC clear, write DID, routines).
  `--mode real` is read-only, enforced in core: UDS `0x19/0x21/0x22/0x3E` and
  OBD modes `01/02/03/06/07/09/0A` allowed (`0x21` = ReadDataByLocalIdentifier,
  read-only by definition, used by legacy KWP ECUs and OBDb Leaf records);
  everything else blocked (including OBD Mode 04 clear and all UDS
  write/control services). Unsafe-write stays an open user decision, not
  implemented.
- **Working loop:** verify previous step (tests + CI + smoke) → TDD red →
  implement → green → simulator smoke → README/CI → commit+push → verify CI on
  both Linux and Windows.
- `rustfmt`/`clippy` components are NOT installed and must not be downloaded.

---

## 2. Current architecture (what exists today)

### Crates & binaries

| Crate / bin | Contents |
| :--- | :--- |
| `crates/openlaunch-core` | All protocol, importer and diagnostic logic (std only) |
| `crates/openlaunch-cli` → `openlaunch-cli` | One-shot CLI, REPL, web GUI server + read-only MCP endpoint (`POST /mcp`) |
| `openlaunch-sim` | ELM327/STN ASCII emulator over TCP |
| `openlaunch-can-sim` | Raw SocketCAN (ISO-TP) ECU simulator for `vcan0` |
| `openlaunch-doip-sim` | DoIP (ISO 13400) TCP ECU simulator |

### Core modules (all std-only)

| Module | Role |
| :--- | :--- |
| `brands.rs` | 10 brand packs, 8–9 ECUs each (Renault/Dacia, Fiat/Stellantis, Ford, VAG, Hyundai, Kia, Toyota, Opel, BMW, Mercedes); indices 0–2 stable |
| `transport.rs` | `Transport` trait, `Frame`, `SafetyMode` (real-mode read list incl. `0x21`), `Error` |
| `isotp.rs` | ISO 15765-2 classic + CAN FD (escape SF, 62/63-byte FF/CF, >4095 escape); `Reassembler` |
| `uds.rs` | `UdsClient` (used by every command/scanner), sessions, SecurityAccess + custom key deriver, DID read/write, DTC records, routines; `DtcRecord` with snapshot/extended + OBDex fields |
| `sim.rs` | `MockTransport`: 10 brands × 8–9 ECUs, session/security gating (seed `12 34 56 78`, key `B7 6E F3 22`), writable DID `F199`, 21 routines, 12 signal DIDs with tick drift, OBD handler (39 Mode 01 PIDs, Mode 06 table), synthetic `0x21 61` record (79.95 %) |
| `obd.rs` | SAE J1979 client: Modes 01/02/03/04/07/09/0A, PID table/decoders, supported-PID bitmap walk, readiness, freeze frame, VIN/CalID/CVN; Mode $06 fixed-point codec; `PendingMonitor` (Mode 07 baseline + new-code diff) |
| `dtc.rs` | SAE J2012 + UDS 3-byte DTC codecs; EN table (1217 codes) + TR table (1217 codes, set-equality + sorted tested); `describe_tr_enriched` (builtin TR → OBDex EN title → generic TR); FTB names EN/TR |
| `actuation.rs` | 10 actuators via UDS `0x2F` IO control |
| `battery.rs` | Guided 4-step battery/alternator test over OBD PID `0x42` (rest / crank min / idle charge / loaded charge; generic 12 V thresholds; verdict + notes) |
| `provenance.rs` | Unconfirmed-data markers: `Simulator` / `Vehicle` / `Imported` with `unconfirmed()` + note; wired into health JSON/HTML and imported-data CLI outputs |
| `functions.rs` | 21 built-in guided service functions (oil reset, DPF regen, EPB, battery registration, …) |
| `signals.rs` | 12-DID live signal catalog + `BitSignalDef` bit-aligned decoding; batch readers |
| `vin.rs` | ISO 3779 VIN decode, 40+ WMI table (incl. `NM0` Ford Otosan, `SB1` Toyota Sakarya), model-year, `identify_vehicle` |
| `health.rs` | Full health report (`build_health_report_full`), HTML render, dual-bus MS-CAN sweep, imported-source sections (ddt4all / OBDb any-mode incl. 0x21 with own-`hdr` fallback / ODX), OBDex enrichment |
| `macro_runner.rs` | JSON TX/RX macros: `expect*` checks, `delay_ms`, `allow_failure`, `save` + `${name[index]}` / `${name[start..end]}` substitution, safety-gated per step |
| `json.rs`, `xml.rs` | std-only JSON and XML parsers (+ JSON stringifier) |
| `elm327.rs` | ELM327/STN ASCII transport over TCP and serial (AT/ST commands, `STP53`/`STP33` bus switch, CAN FD aware framing on the wire) |
| `serial.rs` | Serial HAL: Unix `stty` path, Windows Win32 COM FFI path |
| `socketcan.rs` | Linux SocketCAN raw + CAN FD socket (direct libc FFI); `serve_socketcan_ecu` |
| `doip.rs` | ISO 13400 DoIP (routing activation, alive check, entity status, diagnostic ACK/NACK) over ISO-TP bridge |
| `j2534.rs` | Classic J2534-1 v04.04: `PASSTHRU_MSG`, `RawJ2534` trait, `J2534Client`/`J2534Transport`; CAN baud validation; `install_flow_control_filter`; optional `PassThruStartMsgFilter`; cfg(windows) `WinJ2534` DLL loader |
| `kwp.rs` | KWP2000 (ISO 14230) + ISO 9141-2 client, `KwpSimLink`, ELM K-line `ElmKwpLink` (ATSP6/5/3) |
| `kwp1281.rs` | KWP1281 (legacy VAG KKL) subset: block codec `[len][counter][title][body][03]`, complement handshake, 5-baud init/keyword, `Kwp1281Client` (ident/faults/clear/group-read/end, safety-gated), `Kwp1281Sim`, VAG sensor-type 1..56 decode table (MIT kw1281test port); simulator-tested only |
| `seedkey.rs` + `psa_keys.inc` | 16 seed-key algos (13 UnlockECU MIT ports, PSA transform GPL-3.0, `vw-sa2`, internal `sim`); 139-entry PSA per-ECU app-key table |
| `sa2.rs` | VW/Audi SA2 seed-key bytecode VM (bri3d/sa2_seed_key MIT port): RSL/RSR/ADD/SUB/EOR/FOR/NEXT/BCC/BRA/FINISH, carry semantics, runaway guard; upstream vectors 0x1a1b1c1d→0x6a37f02e, 0xa04eb1ed→0x3c7876d8 |
| `equation.rs` | Torque-style OBD equation evaluator (A–D, decimal/hex, unary/binary precedence, f64 arithmetic + i64 bitwise/shift, depth/length guards, div-by-zero errors) |
| `dbc.rs` | Minimal read-only DBC parser/decoder (BO_/SG_, extended id bit, mux tokens skipped, scale/offset/unit, Intel/Motorola bit extraction, sign extension); no TX path |
| `dtc_resolver.rs` | 3-tier DTC resolver: brand table (`--dtc-table` JSON) → corporate-family chain (gm/stellantis/vag/hyundai-kia/renault-dacia) → generic (OBDex title with optional `tr` → builtin EN/TR → generic); output carries `dtc_tier` + `dtc_source` |
| `correlate.rs` | Deterministic hidden-signal correlation: Pearson r between readings series across two logs (JSON/JSONL), `parse_log`, `rank_correlations`, `correlate_logs`; CLI `correlate <ref> <candidate> [min_abs_r]` |
| `ddt4all.rs` | ddt4all `projects.json` importer |
| `ddt4all_ecu.rs` | ddt4all XML/JSON ECU importer, `ImportedTransport` simulator, `EcuIndex` auto-ident (5,674 files in ~39 s), guided `run_service_request` |
| `obdb.rs` | OBDb signalset importer (Mode $22 + any-mode `request_payload`/`read_live_command`, bit signals, `battery_signals`, `live_command_matching`) |
| `obdex.rs` | OBDex enriched YAML importer + lookup (9,533 entries) |
| `odx.rs` | ODX-D importer: base/ECU variants (parent refs, NOT-INHERITED lists, `flatten_variant`), DATA-OBJECT-PROP (LINEAR + TEXTTABLE compu, units), requests/responses/services, payload builder, `decode_service_response` (TEXTTABLE labels, truncated-response prefix rule), `run_service` guided execution, routine extraction, DTC-DOP descriptions (`dtc_dops`, DTC-REF, linked DOP inheritance with NOT-INHERITED-DTC-SNREFS, cycles error), `parse_dir` (unpacked `.pdx`) + `parse_pdx` (system `unzip`) |
| `lbl.rs` | VCDS `.lbl` parser (blocks/fields/extra columns, adaptation `A`-blocks, `REDIRECT` lines), `normalize_part_number`, `pattern_matches` (`?`/`*`, suffix vs full PN), `resolve_in_dir` (specific → generic → `XX-addr` fallback, chains ≤10 hops, cycle/missing-target errors) |
| `x431.rs` | LAUNCH `.x431`/`.dzx` log reader (MIT `ucukertz/x431-to-csv` port): bounds-checked header/table/point-value/record decode, `X431Log` (`columns`/`rows`/`point_values`), `to_csv()` with RFC-4180 quoting, `read_x431_file`; CLI `x431 <file> [max_rows]` |

### CLI surface (see `USAGE` in `crates/openlaunch-cli/src/main.rs`)

- Diagnostics: `brands`, `scan`, `sweep`, `identify`, `decode-vin`, `health`
  (JSON / `--html`), `session`, `read-vin`, `read-did`, `write-did`, `routine`,
  `read-dtc`, `clear-dtc`, `dtc-info`, `dtc-code <code>` (builtin EN/TR lookup), `dtc-detail`, `did-scan`, `raw`,
  `ecu-reset`, `control-dtc`, `io-control`, `actuators`, `actuate`, `functions`,
  `function`, `signals`, `live`.
- OBD-II: `obd-pids`, `obd-status`, `obd-read`, `obd-live`, `obd-log`
  (`--watch-pending` polls Mode 07 per sample), `obd-dtc`, `obd-mode06`,
  `obd-clear-dtc`, `obd-freeze`, `obd-info`, `obd-raw`, `battery-test`
  (4-stage guided battery/alternator test), `obd-eval` (Torque equation).
- DBC: `dbc <file.dbc> [message|0xID] [payload_hex]` (read-only summary/decode).
- Analysis: `obd-eval <expr> [bytes_hex]` (Torque equation), `correlate <ref> <candidate> [min_abs_r]` (Pearson correlation across logs).
- Launcher: `./openlaunch.sh` (web GUI by default, pauses before closing).
- KWP: `kwp-start`, `kwp-dtc`, `kwp-live`, `kwp-clear`.
- Imported data: `service-catalog`, `run-file`, `function-file`, `live-file`,
  `obdb`, `live-obdb`, `obdex`, `ddt4all-list`, `ddt4all-ecus`, `ddt4all-ecu`,
  `ecu-index`, `odx`, `live-odx`, `run-odx`, `lbl <dir> <part_number> [address]`,
  `x431 <file> [max_rows]`.
- Macros: `macro` (`macros/{oil_reset,coding_write,obd_read,routine_echo}.json`).
- DoIP: `doip-info`.
- Security: `seedkeys`, `seedkey`.
- Front-ends: `repl`, `web [host:port]` (POST `/api/run` with `args`, `mode?`,
  `ecu_file?`, `html_file?`, `obdex_file?`; ODX/OBDb/ddt4all buttons, macro
  selector, actuate, HTML report; read-only MCP JSON-RPC 2.0 at `POST /mcp`
  with `initialize`/`ping`/`tools/list`/`tools/call` for the `openlaunch`
  and `dtc_lookup` tools, command whitelist + forced `RealReadOnly` +
  blocked `--mode`/`--html`/`--unsafe-write` flags + `OPENLAUNCH_MCP_LOG`
  JSONL activity log).
- Transports: `--elm host:port|/dev/ttyUSB0[@baud]`, `--baud`, `--bus hs|ms|auto`,
  `--can iface`, `--doip host:port`, `--j2534 dll` (Windows only), `--fd`.
- Other flags: `--mode sim|real`, `--seedkey algo[:hex]`, `--html path`,
  `--obdex path|dir`, `--dtc-table file.json` (3-tier resolver brand/family
  tables), `--ecu-dir dir`, `--ecu-file path` (ddt4all/OBDb/ODX
  auto-detect), `--interval-ms`.

---

## 3. Done (checklist)

### Transport & protocols
- [x] ISO-TP classic (SF/FF/CF/FC) + multi-frame, CAN FD ISO-TP (escape SF,
      62/63-byte frames, >4095 escape), reassembly.
- [x] ELM327/STN over TCP + serial Unix/Windows, fast init, AT/ST commands,
      HS/MS bus switch, `--bus auto` dual-bus health scan.
- [x] Linux SocketCAN raw + CAN FD frame support; `vcan0` CI smoke done in the
      test suite (vcan setup is manual).
- [x] DoIP ISO 13400 (routing activation, alive check, entity status, diag
      messages) + simulator binary + `--doip`.
- [x] J2534 classic v04.04 client + transport, cfg(windows) DLL loader, fake
      DLL full-UDS test, CAN baud validation, FLOW_CONTROL_FILTER install,
      optional `PassThruStartMsgFilter` resolution.
- [x] KWP2000 (ISO 14230) client + simulator, ELM K-line link (fake-ELM
      tested), ISO 9141-2 mode on both simulator and ELM link.
- [x] UDS: sessions, SecurityAccess (+ `--seedkey` deriver, 16 algorithms),
      DID read/write, RoutineControl (start/stop/results), ECU reset, IO
      control, CommunicationControl, ControlDTCSetting, DTC read with
      subfunctions 01/02/04/06/0A + snapshots/extended, standard ID DIDs
      F186–F197.
- [x] OBD-II SAE J1979: Modes 01/02/03/06/07/09/0A, 39 Mode 01 PIDs with live
      samples, freeze frame, readiness, Mode $06 tests (3 TIDs / 6 results),
      VIN/CVN/CalID/ECU name.

### Vehicle workflows
- [x] Brand packs 10 brands × 8–9 ECUs; VIN autoscan; ECU sweep; DID-range
      scan; auto-VIN WMI/model-year decode + `identify`.
- [x] Health report JSON + printable HTML; DTC snapshot/extended; TR/EN DTC
      descriptions (1217 builtin, OBDex fallback); OBD section with Mode $06.
- [x] 21 guided service functions + 10 actuation tests.
- [x] Guided 4-step battery/alternator test (`battery-test`, PID `0x42`);
      simulator's PID `0x42` cycles a 12-sample profile (12.6 / 9.8 / 14.2
      / 13.6 V) so the default 3-samples-per-stage run reports `pass`; works
      in `--mode real` (read-only).
- [x] Turkish DTC table expanded to 1217 builtin codes (twelfth batch of
      96 from OBDex EN+DE: reductant pump supply stuck on/off, exhaust
      aftertreatment power relay control (open/low/high/stuck), reductant
      heater module performance, stop-start status signal, cold-start fuel
      pressure bank 2, boost control A over-temperature, active grille
      shutter C performance/stuck off, brake pressure / brake pedal
      position correlation, control-module VSS outputs A/B and internal
      monitoring/A-D/main-processor/accelerator/throttle/coolant/torque/RPM/
      air-mass/brake/EEPROM/vehicle-options/O2-processor performance,
      injector control module/driver bank 1/2, starter relay A low/high,
      alternative fuel module KAM/RAM-RO-error, generator field/lamp/
      voltage-sense/system performance, VIN/odometer/immobilizer not
      programmed, power steering & throttle actuator control, A/C clutch
      relay, immobilizer/cruise/engine-hot/fuel-level lamps/outputs,
      fuel pump module A, PTO module, glow plug module 1, unauthorized
      software/calibration detected, sensor reference voltage B, engine
      RPM output, actuator supply A, reductant system lamp and intake
      manifold tuning valve bank 1/2).
- [x] Turkish DTC table expanded to 1121 builtin codes (eleventh batch of
      96 from OBDex EN+DE: cruise control multifunction input B / servo
      control, thermostat heater control, active grille air shutter A/B
      (position sensor, performance/stuck off/on, min/max stop, control
      circuit, supply voltage, module over-temperature), restraint
      deployment signal/deployed, stop-start mode switch, engine coolant
      pressure sensor, economy mode switch, vehicle hardware
      incompatibility, cold-start camshaft timing performance A/B bank 1/2,
      driver mode select switches A/B, PCV regulator valve control, brake
      pedal position sensor B and A/B correlation, A/C pressure sensor
      A/B intermittent, park brake sensor/switch, engine oil bypass valve
      control, cold-start SCR NOx catalyst inlet temperature, cold-start
      injection timing, reductant heater module supply voltage and
      reductant pump supply voltage).
- [x] Turkish DTC table expanded to 1025 builtin codes (tenth batch of 96
      from OBDex EN+DE: cold-start camshaft timing A/B bank 1/2, PCV
      regulator valve/heater A, glow plug control module 1 system voltage,
      A/C refrigerant pressure sensor A/charge loss/evaporator temperature
      sensor, crankcase pressure too high, cold-start fuel pressure bank 1,
      intake air heater A circuit/low/high/open, exhaust gas temperature
      sensor bank 1/2 sensor 1, idle control fuel quantity low/high, power
      steering pressure sensor/switch, brake booster pressure sensor,
      engine oil pressure sensor/switch B and out-of-range, oxygen sensor
      control module voltage, cruise control multifunction input A/B,
      on/off/resume/set/coast/accelerate/increase-decrease distance/cancel
      signals, reductant (AdBlue) control module voltage, cold-start boost
      control A/B, brake switch A low/high, brake pedal position sensor A,
      battery A state-of-charge and battery monitor module performance /
      current / temperature / voltage / high-low temperature).
- [x] Turkish DTC table expanded to 929 builtin codes (ninth batch of 96
      from OBDex EN+DE: fuel fill door unlock/lock/open-request circuits
      and position sensors, EGR temperature C/D, exhaust brake input,
      closed-loop EGR entry time/flow limits, crankcase ventilation
      system/hose connection sensor, cold-start EGR A flow, EVAP purge
      control valve A, EVAP small/large/very-small leaks on fuel-tank and
      fresh-air sides, purge line performance, catalyst heater supply
      voltage/circuit/performance, EGR A high temperature, EGR actuator
      processor, vehicle speed sensor A intermittent/high, brake switch
      A/B correlation, idle air control/cold-start idle & timing, brake
      assist vacuum, throttle closed switch, starter request, immobilizer
      key, battery temperature sensor, crankcase pressure sensor A, PCV
      filter restriction, engine oil pressure low, cruise servo control
      and fan speed sensor circuits).
- [x] Turkish DTC table expanded to 833 builtin codes (eighth batch of 96
      from OBDex EN+DE: EGR B control/flow and stuck open/closed, fuel
      level sensor A intermittent, EVAP purge flow sensor A circuit,
      catalyst temperature sensor 1/2 correlations bank 1/2, EGR sensor
      A/B range/intermittent, exhaust pressure sensors & control valves
      A/B (circuit/range/low/high/intermittent, stuck open/closed,
      position sensor), fan 3/overspeed, fan rationality check, EGR
      throttle control A, AIR insufficient flow bank 1/2, EVAP high/low
      purge flow, vent valve control low/high, refueling vapor control
      valve, fuel fill door open/closed/lock/unlock controls and position
      sensor).
- [x] Turkish DTC table expanded to 737 builtin codes (seventh batch of 96
      from OBDex EN+DE: remaining cylinder 8 pressure/combustion codes,
      A/B camshaft position/profile actuators (position sensor C, learning
      limits, control circuit open/low/high, stuck off/on), ignition K/L
      control signals, EGR sensor/temperature A/B/C circuits and A/B
      correlation, AIR (secondary air) switching valves A/B and control
      A/B, catalyst 2/heated catalyst efficiency/temperature (bank 1/2),
      catalyst temperature sensors bank 1/2 sensor 1/2, catalyst heater
      control, EGR stuck open/closed, EVAP leak-detection reference orifice,
      vent control/valve circuits, EVAP pressure sensor intermittent,
      loose fuel cap leak and purge valve A low/high).
- [x] Turkish DTC table expanded to 641 builtin codes (sixth batch of 96
      from OBDex EN+DE: glow plug sense high/heater circuits A/B/indicator,
      glow plug control module 1 low/high, crankshaft position sensor B,
      ignition I/J control signals, camshaft position sensor B bank 2, and
      cylinder 1–8 pressure sensor circuits (range/low/high/intermittent),
      pressure too low/high, pressure variation low/high and combustion
      performance — cylinder 8 through its high-circuit code).
- [x] Turkish DTC table expanded to 545 builtin codes (fifth batch of 96
      from OBDex EN+DE: single-cylinder/startup/low-fuel misfire, crank
      position variation/start/direction, rough-road sensor A/B, knock/
      combustion vibration sensors A–D, cylinder ignition C/D/E/F/G/H
      control signals, ignition coils E–L, ignition/distributor speed input,
      camshaft position sensors A (bank 1/2) and B (bank 1), timing
      reference high-resolution signals A/B, ion sense, DC/AC converter
      module, glow plug/heater circuits and cold-start cam profile).
- [x] Turkish DTC table expanded to 449 builtin codes (fourth batch of 96
      from OBDex EN+DE: charge air cooler bypass & cooling fan, injection
      pump fuel metering, fuel pump modules A/B, boost sensors A/B,
      cylinder 1–12 injector circuits & contribution/balance, injection
      quantity/cold start, charge air cooler efficiency/coolant pump,
      coolant thermostat, injector fuel trim limits/restricted/leaking,
      vehicle overspeed/engine oil over temperature, cylinder 9–12 misfire,
      ignition A/B control signals and low-fuel misfire). CLI `dtc-code
      <code>` looks up builtin EN/TR descriptions directly (generic text
      when unknown).
- [x] Turkish DTC table expanded to 353 builtin codes (third batch of 96
      from OBDex EN+DE: O2 sensors bank 1/2 sensors 1–3, fuel trim/delivery/
      composition/temperature/rail pressure, oil/cylinder-head temperature,
      injectors & injection timing, throttle/pedal position B/C, fuel pump
      secondary, turbo boost sensors B and wastegate actuators).
- [x] Turkish DTC table expanded to 257 builtin codes (second batch of 106
      translated from OBDex CC0 EN+DE context: P0 fuel/boost/sensors, P04
      EGR/EVAP/catalyst, P05 speed/oil pressure, P06 electrical, P07
      transmission), tables sorted + set-equality tested.
- [x] Pending-DTC monitor during live OBD streaming: `obd::PendingMonitor`
      (first Mode 07 poll = baseline, later polls report newly appeared
      codes) wired to `obd-live`/`obd-log` via `--watch-pending`
      (`pending:{codes,new}` per sample, `new_pending` summary).
- [x] Hidden-signal correlation tool (`correlate.rs`, 4 tests + CLI, TDD):
      Pearson r (`pearson`, `rank_correlations` with |r| threshold/tolerance,
      `parse_log` for `obd-log` JSONL and `samples` JSON docs, `correlate_logs`),
      constant/mismatched/incomplete series skipped; CLI `correlate <ref>
      <candidate> [min_abs_r]` (default 0.8, top 50). Verified with synthetic
      hidden-block fixture and real CLI logs (`obd-live 0C,05` vs `live
      2001,2002` → `0x0C Engine speed` ↔ `0x2001 Engine speed`, r 1.000000;
      JSONL `obd-log` logs also parsed).
- [x] 3-tier DTC resolver (`dtc_resolver.rs` + `--dtc-table` JSON, TDD):
      tier 1 exact brand table → tier 2 corporate-family chain (Opel→gm/
      chevrolet/oldsmobile/saturn, Fiat→stellantis/psa/peugeot/citroen,
      VAG→vw/volkswagen/audi/seat/skoda, Hyundai↔Kia, Renault↔Dacia) →
      tier 3 generic OBDex title (optional `tr` title parsed by `obdex.rs`,
      EN fallback) → builtin EN/TR → generic; `read-dtc`/`dtc-info`/`kwp-dtc`
      emit `dtc_tier` + `dtc_source`. Verified: brand row → `brand:renault`
      tier 1, family row → `family:dacia` tier 2 with builtin TR fallback,
      no table → `builtin` tier 3, malformed/missing JSON errors.
- [x] UDS robustness (`uds.rs`, TDD): NRC 0x78 (ResponsePending) replies are
      awaited until the final response (bounded by `MAX_RESPONSE_PENDING` =
      64, then a clear error); a request failing with NRC 0x7F
      (serviceNotSupportedInActiveSession) or 0x33 (securityAccessDenied)
      triggers a one-shot restore of the remembered non-default session +
      SecurityAccess level (re-seed/re-key via the installed deriver or the
      simulator key, safety-gated) and a single retry. Explicit return to the
      default session (0x10 0x01) clears the remembered state. Verified with
      a scripted 0x78→0x78→VIN-payload exchange, 0x78→NRC 0x31, endless
      pending bound, and a simulator reset→write DID→readback flow.
- [x] Torque equation evaluator (`equation.rs`, 24 tests) + CLI
      `obd-eval <expr> [bytes_hex]` (A–D from up to 4 bytes; `(A*256+B)/4`
      with 0C30 → 780) and minimal read-only DBC parser/decoder (`dbc.rs`,
      16 tests) + CLI `dbc <file> [message|0xID] [payload_hex]`
      (Intel/Motorola, signed, scale/offset → "780 rpm", "4660 raw";
      no transport/TX path). Built by two parallel subagents, integrated
      and smoke-tested.
- [x] KWP1281 (legacy VAG KKL) subset (`kwp1281.rs`, TDD): block codec
      `[len][counter][title][body][0x03]`, per-byte complement handshake,
      5-baud init/keyword (`01 8A` → 1281), shared counter; `Kwp1281Client`
      connect/ident/faults (3-byte records, 5-digit VAG codes)/clear/group-read
      (0xE7 triplets, VAG sensor types 1–56 decode ported from MIT
      kw1281test)/end with `RealReadOnly` gate blocking clear (0x05);
      `Kwp1281Sim` in-memory line (ident, faults 00515/00513, groups 1–2);
      CLI `kwp1281-ident/dtc/live/clear` + web button. Simulator-tested only
      (no real KKL serial link yet).
- [x] Health imported OBDb covers non-$22 commands: `read_imported_obdb_live`
      prefers Mode-$22 for a matching pack ECU, otherwise reads any service
      mode through `obdb::read_live_command`, and falls back to the file's
      first live command with its own `hdr` (Leaf SOH 0x79B → verified with
      a scripted transport; sim fixture 0x21 61 7E0 → `79.95 percent`).
- [x] Unconfirmed/provenance marks (Caruspex pattern): `provenance.rs`
      (`simulator`/`vehicle`/`imported`), health JSON
      `provenance`+`unconfirmed` fields, HTML "Unconfirmed" banner in sim
      mode and "unconfirmed" badge + reason on the imported section;
      imported-data commands (`live-file`, `run-file`, `function-file`,
      `live-obdb`, `live-odx`, `run-odx`) emit
      `"provenance":"imported","unconfirmed":true`.
- [x] Live signals catalog (12 DIDs), multi-DID batch reads, JSONL logging.
- [x] Macro runner with variable substitution and per-step safety gate.
- [x] REPL and web GUI covering the main flows.
- [x] Web live chart: embedded `<canvas id="chart">` with pure-JS
      `collectSeries`/`renderChart` called on every `/api/run` response
      carrying `samples` (obd-live, live, live-file, live-obdb, live-odx);
      per-series scale, colored lines/points, latest-value legend, sample
      axis; placeholder hint when fewer than two samples. Verified by node
      smoke against real `obd-live`/`live` JSON and web server curl smoke.
- [x] Read-only MCP HTTP/JSON-RPC endpoint (`POST /mcp` on the web server,
      std-only, TDD): JSON-RPC 2.0 `initialize` (protocol echo +
      `serverInfo`), `ping`, notifications → HTTP 202 empty body,
      `tools/list` (`openlaunch` with `args`, `dtc_lookup` with `code`),
      `tools/call` results with `content`/`isError`; unknown methods
      `-32601`, malformed JSON HTTP 400 `-32700`, non-POST 405. Read-only
      by construction: whitelist of read-only commands (writes/control/raw/
      macro/run-* rejected), every call forced into
      `SafetyMode::RealReadOnly`, `--mode`/`--html`/`--unsafe-write` flags
      rejected; optional `OPENLAUNCH_MCP_LOG` appends `{ts,tool,args,ok}`
      JSONL per call (blocked/failed included). Verified by CLI tests and
      web-server curl smoke (`dtc_lookup` P033F, blocked `clear-dtc`).

### Importers / data
- [x] ddt4all `projects.json` importer.
- [x] ddt4all XML + JSON ECU importer (verified against local `ecu.zip`:
      5,674/5,674 JSON files parse), bit-signal conversion, imported
      simulator transport, guided run, service catalog, auto-ident index.
- [x] OBDb importer (verified on real Chevrolet Bolt file: 317 commands,
      318 signals) + `battery_signals` (verified on OBDb/Nissan-Leaf:
      130 commands, 309 signals, 111 converted, `LEAF_HVBAT_SOH` found).
- [x] OBDb live read for any service mode: `obdb::read_live_command` sends
      the command payload (`22 …`, `21 61`, …), checks the positive SID
      echo and decodes after the echoed header; `live-obdb` picks the
      command from a signal filter (falling back to the command's own
      `hdr` when it is not a pack ECU id), Mode `0x21 61` Leaf SOH decodes
      to 79.95 % (real Leaf test-case payload; simulator answers a
      synthetic record); Mode `0x21` added to the real-mode read allowlist.
- [x] OBDex YAML importer (9,533 codes) + DTC enrichment + health/HTML guide
      lines.
- [x] LAUNCH `.x431`/`.dzx` log reader (`x431.rs`, TDD, MIT port of
      `ucukertz/x431-to-csv` with attribution): header offset at `0x0c`,
      8 length-prefixed header records, point-value table to EOF, column
      count (`0x134`/4), two-pass 4-byte column-header index entries at
      `0x138` (`n. name (unit)`), record block pointer at `0x11c`
      (`ptr+8` record count, 4-byte cells with index-9 lookup, unknown → 0),
      rows = `(records_count/4)/column_count`; corrupt/truncated input
      returns `Error::Protocol` instead of panicking; `to_csv()` quotes
      commas/quotes/newlines; CLI `x431 <file> [max_rows]` JSON (+ MCP
      whitelist). Verified with synthetic format fixtures (unit + CI smoke;
      no real Launch log in repo).
- [x] ODX variant inheritance + response truncation (odx.rs, TDD): parse
      `<BASE-VARIANT>`/`<ECU-VARIANT>` metadata (`parents`, NOT-INHERITED
      service/DOP lists), `flatten_variant` (ancestors parent-first, own
      items override by ODX ID, excluded short names drop inherited items,
      most-derived first on short-name collisions, protocol parent refs
      ignored, cycles error); truncated responses keep the decodable prefix
      and stop at the first parameter that does not fit. CLI `odx <file>
      [variant]` lists variants / summarizes a flattened one. Verified on
      the real `somersault` sample (lazy: 6 services after excluding
      `do_backward_flips`/`set_operation_params`; assiduous: 9 services
      incl. `headstand`).
- [x] VCDS `.lbl` label-file parser + REDIRECT chains (`lbl.rs`, TDD):
      blocks/fields/extra columns, `A`-prefixed adaptation blocks, `;`
      comments, BOM, malformed-line errors; `normalize_part_number` and
      wildcard/suffix/full-PN `pattern_matches`; `resolve_in_dir` lookup
      order specific → generic → `<2 chars>-<address>.LBL`, matching
      redirect chains (cycle/missing-target/deep-chain errors). CLI `lbl
      <dir> <part-number> [address]` JSON. Verified against a real GPL-3.0
      VCDS label (`jazdw/vag-blocks` `03G-906-018-DT.lbl`, local-only):
      85 blocks (69 measuring, 16 adaptation) and redirect from generic
      `03G-906-018.LBL` via `BMN` → real DT file.
- [x] ODX DTC-DOP descriptions (`odx.rs`, TDD): parse `<DTC-DOP>` /
      `<DTCS>` (`DTC` with `TROUBLE-CODE` decimal or `0x…` hex,
      `DISPLAY-TROUBLE-CODE`, `TEXT`/`DESC`, `LEVEL`, `IS-TEMPORARY`,
      `DTC-REF`) into `OdxDtcDop`/`OdxDtc`; `OdxDtc::code()` uses display
      code or decodes 2-byte SAE J2012 (`0x0301` → P0301); linked
      `LINKED-DTC-DOPS` inherit DTCs with local/short-name precedence and
      `NOT-INHERITED-DTC-SNREFS` exclusions; missing refs tolerated,
      linked-DOP cycles error; DTC-DOPs merge in `flatten_variant`
      (inherited + `NOT-INHERITED-DOPS` filtering, cross-file refs settle
      when `.pdx`/dir files merge). Lookups `dtc_dop`/`dtc_by_code`;
      `odx` CLI JSON gains `dtc_dops`; fixture-verified (odxtools MIT XML
      shape; real `somersault` sample has no DTC-DOPs).
- [x] ODX-D depth: TEXTTABLE compu-methods (raw ranges → labels, applied as
      `text` in `run-odx`/`live-odx` via `decode_service_response`, verified
      on the `park/reverse/drive` fixture and the simulator 0x2002 raw 129 →
      `operating`); `.pdx` reading: `parse_dir` merges split `*.odx-d` files
      with cross-file references (verified on a two-file fixture and the real
      `somersault` sample dir: 14 objects / 9 services) and `parse_pdx`
      extracts `*.odx-d` entries from an archive via system `unzip` (std-only,
      python-built zip fixture test skips when tools are absent).
- [x] ODX-D importer skeleton (grounded in `mercedes-benz/odxtools` somersault
      fixture): parse, `service_signals`, `build_request_payload`,
      `run_service` (guided session/security, response decode),
      `routine_services`; unified `--ecu-file` integration in
      `functions`/`function`/`health`/`live`/`service-catalog`; web buttons.
- [x] Seed-key: 13 UnlockECU ports (MIT) + PSA GPL-3.0 transform with 139
      per-ECU keys + VW/Audi `vw-sa2` bytecode VM (bri3d/sa2_seed_key MIT
      port, verified against both upstream vectors and via
      `seedkey vw-sa2`); vectors cross-checked against upstream.

### CI
- [x] Linux job: tests + CLI/web/DoIP/ELM/vcan smokes + artifacts.
- [x] Windows job: tests + release build + CLI smoke (includes cfg(windows)
      serial and J2534 FFI compile coverage).
- [x] Every pushed milestone verified green on Linux + Windows
      (`gh run watch <id> --exit-status`), most recently the OBDb Mode `0x21`
      live-read milestone.

---

## 4. Data & licensing ledger (local-only, `data/` is gitignored)

| Data | Path | Size | License | Status |
| :--- | :--- | :--- | :--- | :--- |
| ddt4all `projects.json` | `data/ddt4all/projects.json` | 5.2 MB | GPL-3.0 (third-party data) | local only, importer verified |
| ddt4all `ecu-json/` (from `ecu.zip`, 462 MiB) | `data/ddt4all/ecu-json/` | 5,674 files, ~3.5 GB | GPL-3.0 | local only; batch parse verified; full index built |
| OBDex `*_enriched.yaml` | `data/obdex/` | ~33 MB | CC0-1.0 (data), MIT (code) | local only; 9,533 codes |
| OBDb/Nissan-Leaf | `data/obdb/nissan-leaf.json` | 77 KB | CC BY-SA 4.0 | local only; imported, battery signals verified |
| OBDb Chevrolet Bolt (earlier) | local (if kept) | small | CC BY-SA 4.0 | importer verified earlier |

In-repo (GPL-3.0, attributed): seed-key algorithm ports in `seedkey.rs`
(UnlockECU MIT, PSA transform GPL-3.0), ODX fixture structure mirrored from
odxtools samples (MIT), J2534 constants/struct layout from public J2534-1
v04.04 headers, filter format cross-checked against MIT-licensed
`keenanlaws/Python-J2534-Interface`, and the `.x431`/`.dzx` reader ported
from `ucukertz/x431-to-csv` (MIT, © 2025 ucukertz).

### External sources checked (GitHub API, 2026-12-24)

| Repo | License | Size | Last push | Verdict |
| :--- | :--- | :--- | :--- | :--- |
| `foerbsnavi/OBDex` | CC0-1.0 data / MIT code | 29.5 MB repo | active | used (local YAML) |
| `OBDb/Nissan-Leaf` | CC-BY-SA-4.0 | 632 KB | 2026-12-23 | used (local JSON) |
| `amethyst8118/NexonEV-ECU-PIDs` | **none** (`license: null`) | 929 KB | 2026-09-07 | reference only — do not copy |
| `fesch/CanZE` | NOASSERTION | 10 MB | 2024-03-27 | reference only unless license clarified |
| `keenanlaws/Python-J2534-Interface` | MIT | 177 KB | 2026-02-09 | constants/format reference (verified) |
| `mercedes-benz/odxtools` | MIT | — | active | format reference + somersault fixture |
| `SenseiIssei/Caruspex` | MIT (per report; not re-verified this session) | — | v0.29.0 Dec 2026 (per report) | concept reference only (no code taken) |
| `TUMFTM/*` (UDS RE, EV dataset, uds-decoder) | not verified | — | — | research/ideas only |
| `ludwig-v/arduino-psa-diag` | not verified | — | — | reference only |
| `ucukertz/x431-to-csv` | MIT (LICENSE © 2025 ucukertz) | small (Go) | 2026-09-29 | ported reader logic (`x431.rs`, `.x431`/`.dzx`) with attribution |
| `Automotive-9/dtc-codes` (+ GitLab `GhostTypes/dtc-codes`) | **none** (`license: null`; no LICENSE file at GitHub or GitLab, README has no terms) | ~470 KB | moved 2026-11-20 | **blocked — all rights reserved, do not import** |
| `ludwig-v/psa-seedkey-algorithm` | GPL-3.0 (verified earlier) | — | — | ported (PSA transform + key table) |

---

## 5. Gap analysis vs Launch X-431 PAD9 LINK

| Capability | Status | Notes |
| :--- | :--- | :--- |
| Multi-brand auto-scan (UDS + OBD + KWP) | ✅ have | 10 brand packs, sweep, identify, dual-bus |
| DTC read/clear, freeze frames, snapshots, Mode $06 | ✅ have | UDS/OBD/KWP; clear sim-only in real mode |
| DTC descriptions EN + TR + guided causes | 🟡 partial | 1217 builtin TR (12 batches from OBDex EN+DE); OBDex fallback gives EN title; 8,316 OBDex codes not fully translated |
| Live data: signals, OBD PIDs, imported signals, graphing | ✅ have | batch reads + JSONL logs; embedded web canvas chart (`collectSeries`/`renderChart`) draws samples arrays (obd-live, live, live-file/obdb/odx) with per-series scale + legend |
| Special/guided functions | 🟡 partial | 21 builtin + imported ddt4all/ODX routines + guided 4-step battery/alternator test; no verified OEM-brand routines beyond pack |
| Actuator tests (bi-directional) | ✅ have | 10 actuators via `0x2F` |
| ECU coding / write DID | ✅ sim | real mode read-only by design |
| Imported brand data (ddt4all / OBDb / ODX) | ✅ have | ddt4all huge local DB, OBDb EV profile, ODX (LINEAR/TEXTTABLE, dir/.pdx) |
| EV battery health (SOH) | 🟡 partial | Leaf profile imported + `battery_signals`; Mode `0x21` SOH live-readable via `live-obdb` and health imported section (incl. own-`hdr` 0x79B fallback; sim answers synthetic 79.95 %). Other EVs not imported (Nexon unlicensed, CanZE stale/unclear) |
| J2534 Pass-Thru | 🟡 code-complete, **unproven** | never run against a real DLL/vehicle; classic 04.04 only (no v05 pointer-buffer ABI) |
| ELM/STN real adapter | 🟡 code-complete, **unproven** | serial + TCP; KWP/ISO9141 paths fake-ELM tested only |
| DoIP | ✅ have | plain TCP ISO 13400; TLS + UDS `0x29` consciously out of std-only scope |
| KWP1281 (legacy VAG KKL) | 🟡 simulator-only | block-protocol client + `Kwp1281Sim` (ident/faults/clear/group-read, VAG sensor decode) tested; no real serial KKL bit-bang link yet |
| Native desktop/Android app (Tauri) | ⏸ deferred by user | needs ~250–400 MB first-build download; web GUI is the current front-end |
| Printed/exportable reports | ✅ have | HTML health report with print CSS |
| Data provenance / unconfirmed marks | ✅ have | simulator/imported flagged in JSON + HTML + imported-data commands |
| Real-vehicle validation | ❌ blocked | no adapter/DLL/vehicle available |

---

## 6. Prioritized backlog (next steps)

### P0 — simulator-side, no hardware, no big downloads
1. **OBDex Turkish expansion** (medium, incremental; 1217 done, 8,316 to go)
   - Grow builtin TR table in batches from OBDex EN+DE context; keep EN/TR
     set-equality + sorted tests. Next batches: P0665+ / P066x–P06Fx
     (control module I/O, transmission/electrical), P07xx transmission,
     P21xx–P2xxx powertrain, B/C/U body/chassis/network codes. Optional `tr`
     field in OBDex importer when local YAML has one.
2. **KWP1281 real KKL serial link** (medium; hardware-dependent)
   - A bit-bang 5-baud init + 10.4k serial KKL backend behind `Kwp1281Line`
     (needs a real FTDI KKL 409.1 adapter to validate; simulator is done).
   - ODX-D depth is complete: TEXTTABLE compu, variant inheritance +
     truncation, `.pdx`/dir reading and DTC-DOP descriptions are done.
### P1 — hardware validation (blocked until adapter/DLL/vehicle exists)
- Run `--elm /dev/ttyUSB0@115200` against a real vLinker FS/OBDLink adapter;
  confirm `ATSP6`/`STP33`/`STP53` HS/MS switching and K-line (`ATSP3/5/6`).
- Run `--j2534 <real DLL>` on Windows: `PassThruOpen/Connect`, flow-control
  filter, baud validation, `ReadMsgs` timeout loop, full UDS read flow.
- Record baseline vehicle session: `health` JSON+HTML, `identify`, `macro`.
- J2534 real-driver checks: per-channel single-thread rule, raw-CAN vs
  ISO15765 simultaneous channels, `ISO15765_FRAME_PAD`/`CAN_ID_BOTH` behavior.
- Only after hardware review: decide whether raw CAN `PASS_FILTER`/`BLOCK_FILTER`
  API should also be exposed (current client only installs flow-control).

### P2 — open questions / decisions needed from user
- **Native UI:** Tauri v2 + React/TS (needs first-build crate download
  ~250–400 MB) → must ask before proceeding. Android build follows that.
- **Unsafe writes in real mode** (`--mode real --unsafe-write`): conflicts with
  locked read-only decision; needs explicit user policy decision.
- **DoIP over TLS / UDS 0x29 (Authentication):** requires external crypto;
  stays out of std-only scope unless user approves a dependency or a separate
  feature-gated module.
- Optional data: OBDb profiles for other EVs (each small; CC BY-SA 4.0) and any
  OBDb brand repo that is newly relevant. Never import unlicensed sets
  (NexonEV has no license).

---

## 7. Verification cheat sheet

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd openlaunch-tr
cargo test --workspace --offline --locked          # 244 core + 23 CLI tests
cargo build --workspace --release --offline --locked
./target/release/openlaunch-cli brands
./target/release/openlaunch-cli seedkey vw-sa2 1a1b1c1d 6802814993a55a55aa4a05878105952668058249845aa5aa558703f7806a4c
./target/release/openlaunch-cli kwp1281-dtc vag
./target/release/openlaunch-cli health renault --obdex data/obdex --html /tmp/health.html
./target/release/openlaunch-cli macro renault macros/routine_echo.json
./target/release/openlaunch-cli obdb data/obdb/nissan-leaf.json
./target/release/openlaunch-cli odx /tmp/opencode/odx-fixture.odx-d
./target/release/openlaunch-cli run-odx /tmp/opencode/odx-fixture.odx-d renault 0 read_rpm
./target/release/openlaunch-cli lbl /tmp/opencode/vag-blocks-labels "03G 906 018 DT"
git push origin main
gh run list --limit 2 && gh run watch <run-id> --exit-status
```

CI must pass on both `test-linux` and `build-windows` before moving to the
next backlog item.

---

## 8. Immediate next move

OBDb Mode `0x21` live support, the 4-step battery/alternator test, the
Caruspex patterns (unconfirmed marks, pending-DTC monitor), the web live
chart, the second TR DTC batch (257 codes), ODX-D depth (TEXTTABLE + `.pdx`
dir/archive), the health imported OBDb any-mode support, the KWP1281
simulator subset, the VW/Audi SA2 seed-key VM, the Torque equation
evaluator, the read-only DBC decoder, the UDS robustness work (NRC 0x78
pending, session/SecurityAccess restore after reset), the 3-tier DTC
resolver, the hidden-signal correlation tool, ODX variant inheritance /
truncation, the twelve TR DTC batches (1217 builtin codes), the VCDS
`.lbl` parser with `REDIRECT` chains, ODX DTC-DOP descriptions, the
read-only MCP endpoint (`POST /mcp`, whitelist + activity log) and the
std-only `.x431`/`.dzx` log reader (`x431.rs` + CLI `x431`) are done. Next
from §9/P0: **another TR DTC batch** (thirteenth; Automotive-9 data stays
blocked — no license anywhere, do not import); each with TDD red → green,
simulator/fixture smoke, README + CI updates, commit+push, and both-OS
CI verification. Everything P1 waits on physical hardware.

---

## 9. Phase plan from the 2026-12 report (reconciled with actual state)

Source claims verified with the GitHub API (2026-12-24): `bri3d/sa2_seed_key`
MIT 3 KB (ported); `jglim/UnlockECU` MIT ~1.9 MB; `ludwig-v/psa-seedkey-algorithm`
GPL-3.0; `maximus64/opendiag-cli` GPL-3.0 373 KB; `commaai/opendbc` MIT ~44 MB;
`oxibus/automotive_diag` Apache-2.0 520 KB; `dspl1236/KWPBridge` → 404 (cannot
verify). OBDb stays CC BY-SA 4.0 with attribution and the upstream request to
contact obdb@clutch.engineering before shipping a product; no further OBDb data
was downloaded this session.

| Report item | Status here | Note |
| :--- | :--- | :--- |
| Faz 1: vehicle/ECU TOML catalog + build.rs static index | ❌ open | brand packs are static Rust; importers dynamic (ddt4all/OBDb/ODX) |
| Faz 1: trust/provenance field on every profile | 🟡 partial | `provenance.rs` + unconfirmed marks in health/imported outputs; no trust field in packs |
| Faz 1: profile evidence rule (calibration ID/VIN/live signature before custom offsets) | ❌ open | `identify` matches WMI/part number but does not gate offsets |
| Faz 1: Offline identify order Mode 09 VIN → UDS F190 → cache | 🟡 partial | `identify` sweeps UDS F190; OBD Mode 09 VIN used in `obd-info`/health; no unified order/cache |
| Faz 1: OBDb CC BY-SA attribution + contact notice | ✅ done | README + PLAN data ledger; OBDb notice preserved in `obdb` output |
| Faz 2: 3-tier corporate-family DTC resolver (brand → family → OBDex) with source label | ✅ done | `dtc_resolver.rs` + `--dtc-table`; family chains; `dtc_tier`/`dtc_source` in `read-dtc`/`dtc-info`/`kwp-dtc` |
| Faz 2: OBDex causes/symptoms/flags in CLI/web | ✅ done | `obdex` JSON object in `read-dtc`/`dtc-info`, health guide lines |
| Faz 2: OBDex `tr` key with EN+DE context | 🟡 partial | `obdex.rs` parses optional `tr` title/description and the resolver prefers it; 1217 builtin TR codes translated so far |
| Faz 2: Automotive-9/dtc-codes or kierandrewett/obd data | ❌ blocked (license) | checked 2026-12-24: `Automotive-9/dtc-codes` GitHub API license `null`, no LICENSE file; README says moved to GitLab `GhostTypes/dtc-codes`, whose tree (JSONs + README + script) has no LICENSE and README has no license terms → all rights reserved, do not import. `kierandrewett/obd` still unverified |
| Faz 3: UDS robustness — NRC 0x78 pending, session restore after reset, hooks | ✅ done | `uds.rs`: 0x78 awaited (max 64), 0x7F/0x33 → restore remembered session + SecurityAccess → one retry; reset→write flow verified on simulator |
| Faz 3: SAE J1979-2 (OBD on UDS) auto-detect | ❌ open | OBDb Mode-$22 importer is partial groundwork |
| Faz 3: KWP1281 + .lbl parser | 🟡 partial | KWP1281 simulator subset + CLI done; VCDS `.lbl` parser with `REDIRECT` chains + `lbl` CLI done (`lbl.rs`, verified on real label file); real KKL serial link open |
| Faz 3: Ford MS-CAN module scan | 🟡 partial | MS-CAN range sweep (`--bus auto`, 0x700–0x77F) + STP53; no named BCM/IPC/APIM/HVAC/DSM/PAM profiles |
| Faz 3: multi-ECU response separation | ❌ open | single-responder reads only (never merges frames, but no multi-ECU collector API) |
| Faz 4: VW/Audi SA2 bytecode VM | ✅ done | `sa2.rs` + `seedkey vw-sa2`, upstream vectors verified |
| Faz 4: UnlockECU new HyundaiSIMKAlgo + db.json alias logic | 🟡 partial | `hyundai-simk` ported; alias resolution not implemented |
| Faz 4: PSA ECU_KEYS sync | 🟡 partial | 139-entry table from earlier sync; re-sync check open |
| Faz 4: Safe service template engine (preconditions, `--allow-write` double confirm, no auto-retry) | ❌ open | conflicts with locked real-mode read-only; needs explicit user policy decision |
| Faz 5: Deterministic hidden-signal byte correlation tool | ✅ done | `correlate.rs` + CLI `correlate` (Pearson r ranking across logs; verified on real CLI logs) |
| Faz 5: Torque equation evaluator | ✅ done | `equation.rs` + CLI `obd-eval` (A–D, hex, bitwise/shift, guards) |
| Faz 5: Minimal DBC reader (read-only, no TX) | ✅ done | `dbc.rs` + CLI `dbc` summary/decode; no transport path |
| Faz 5: `.x431`/`.dzx` log import | ✅ done | checked 2026-12-24: `ucukertz/x431-to-csv` is MIT (LICENSE © 2025 ucukertz); std-only port with attribution in `x431.rs` (bounds-checked header/point-table/record decode, `to_csv()` quoting, `Error::Protocol` on corrupt input), CLI `x431 <file> [max_rows]` JSON (+ MCP whitelist), fixture tests + CI smoke (no real Launch log in repo) |
| Faz 5: MCP HTTP/JSON-RPC endpoint on the web server | ✅ done | `POST /mcp`: initialize/ping/tools/list/tools/call (`openlaunch` args whitelist, `dtc_lookup`); forced RealReadOnly, blocked `--mode`/`--html`/`--unsafe-write`, optional `OPENLAUNCH_MCP_LOG` activity JSONL; CLI tests + curl smoke |
| Faz 5: copyright hygiene (no closed OEM containers e.g. SMR) | ✅ policy | do not parse OEM containers; nothing embedded |
