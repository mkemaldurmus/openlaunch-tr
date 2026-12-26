# WP21 Hardware & Cross-Validation Playbook

> **Status:** Software-only (`vehicle_verified: false` across all three modules).
> Nothing in this playbook claims real-ECU or real-vehicle verification until recorded hardware captures pass on a bench or vehicle under `--mode real` (`SafetyMode::RealReadOnly`).

This playbook covers the three WP21 transport/protocol tracks audited against the current codebase (read-only inspection):

| Track | Source files inspected | Current hardware flag | Known code/test gap |
|---|---|---|---|
| **K-Line / KWP2000 / KWP1281** | [kwp.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/kwp.rs), [kline_hal.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/kline_hal.rs), [kwp1281.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/kwp1281.rs) | `VEHICLE_VERIFIED = false` | `SerialKwpLink` uses `FastInitConfig::default()` (`strict_timing: true`, `25 ms ± 1 ms`), which can abort on OS `SystemClock` jitter before sending `0x81`. CLI hardcodes `TESTER_ADDRESS = 0xF1`, `DEFAULT_ECU_ADDRESS = 0x33` (KWP2000) and `ADDR_ENGINE = 0x01` (KWP1281). |
| **VW TP 2.0** | [tp20.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/tp20.rs), [tp20_vectors.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/tests/tp20_vectors.rs) | `VEHICLE_VERIFIED = false` | Read-only codec and deterministic clock-free `TesterSession` state machine only; **no CLI `--tp20` transport or live SocketCAN loop is wired yet**. |
| **Lawicel / SLCAN (29-bit)** | [slcan.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/slcan.rs), [slcan_suite.py](file:///home/kemal/Desktop/openlaunch-tr/tools/cross_suites/slcan_suite.py) | `VEHICLE_VERIFIED = false` | Cross-suite check `SLCAN :: slcan-29bit-framing` is `SKIP` because `ELM327-emulator 4.0.0` accepts 29-bit `T` frames (`z` ack) but replies with 11-bit `t` frames. CLI hardcodes CAN bitrate `S6` (`500 kbit/s`) via `SlcanTransport::open(path, parsed.baud)`. |

---

## 1. What Can Be Proven in Software Right Now (No Hardware)

All three designs below run strictly on loopback/PTY/virtual CAN without modifying vehicle safety gates.

### 1.1 Minimal 29-bit SLCAN PTY Loopback Responder

**Goal:** Close the skipped cross-check `SLCAN :: slcan-29bit-framing` in [slcan_suite.py](file:///home/kemal/Desktop/openlaunch-tr/tools/cross_suites/slcan_suite.py) by exercising `openlaunch-cli --slcan <cli_pty>` end-to-end against a true 29-bit Lawicel responder.

**Wire behavior (exact match to [slcan.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/slcan.rs)):**
- Create a linked PTY pair on Linux via `socat pty,raw,echo=0,link=<ecu_pty> pty,raw,echo=0,link=<cli_pty>`.
- Host serial baud: `115200` (matches `DEFAULT_SERIAL_BAUD` and CLI `--baud` default).
- Line termination: `\r` (accept `\r\n` defensively).
- **Control commands to handle:**
  - `V\r` -> reply `V1013\r` (satisfies readiness probe if reused from `slcan_suite.py`).
  - `C\r`, `S0\r`..`S8\r`, `O\r` -> record state (`closed`/`bitrate`/`open`) and reply `\r` (or `z\r`? note `SlcanTransport` ignores non-`t`/`T` status lines via `DecodedLine::Ignored`).
  - `T<8 hex id><1 hex dlc><data hex>\r` -> reply `z\r` ack, decode 29-bit ID (`0x00000000..=0x1FFFFFFF`), **never** downgrade reply to `t`.
- **Minimal diagnostic responder rules (29-bit ISO-TP):**
  - Functional OBD-II: request `T18DB33F180201000000000000\r` -> reply `T18DAF1108064100BE3FA81300\r` (single frame, positive `41 00`).
  - Functional OBD-II status: `01 01` on `0x18DB33F1` -> reply `T18DAF11080641010007E50000\r` (MIL off, 0 DTCs).
  - Physical UDS single frame: `0x18DA10F1` with `02 22 F1 90` or `02 22 02 00` -> reply on `0x18DAF110` with `T18DAF110...` (`62 F1 90 ...` or `62 02 00 01`).
  - Physical UDS multi-frame (ISO-TP FF + FC + CF): reply First Frame `10 <len> <6 bytes>` on `0x18DAF110`, wait for CLI Flow Control `30 00 00` on `0x18DA10F1` (`T18DA10F1...`), then send Consecutive Frames `21..`, `22..`.
  - Negative/fault-injection cases: malformed line (`T200000001AA\r`, `T18DAF1109...\r`, non-ASCII noise), lowercase hex (`T18daf110...`), fragmented reads (1 byte per `write()`), and silent PTY timeout check.

**Pass criteria (software only):**
- CLI emits `C\rS6\rO\r` on open and `C\r` on close/drop.
- Every outbound frame uses uppercase `T` with 8 hex ID digits (no accidental 11-bit `t` downgrade).
- Multi-frame response reassembles cleanly after CLI transmits `30 00 00` on the 29-bit physical request ID.
- Malformed/noise lines are ignored without panic, and silent PTY exits non-zero within the bounded timeout.

---

### 1.2 Virtual TP 2.0 SocketCAN / PTY Test ECU

**Goal:** Exercise the full `TesterSession` state machine ([tp20.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/tp20.rs)) over an OS socket/pipe instead of pure in-memory vectors, ready for future live transport wiring.

**Setup (Linux):**
```bash
sudo modprobe vcan
sudo ip link add dev vcan0 type vcan
sudo ip link set up vcan0
```
*(Windows alternative: loopback TCP bridge carrying `(can_id, data)` frames, since SocketCAN is Linux-only.)*

**Responder state machine (matches [tp20_vectors.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/tests/tp20_vectors.rs) MIT reference vectors):**
1. Listen on `0x200` for 7-byte `SetupRequest`: `[0x01, 0xC0, 0x00, 0x10, 0x00, 0x03, 0x01]`.
2. Reply on `0x201` (`0x200 + dest`) with 7-byte `SetupResponse`: `[0x00, 0xD0, 0x00, 0x03, 0x40, 0x07, 0x01]` (negotiating ECU TX / tester RX = `0x300`, ECU RX / tester TX = `0x740`, `app_type = 0x01`).
   - Fault-injection mode: reply with `0xD6..=0xD8` (must surface `Tp20Error::NegativeResponse`) or wrong CAN ID `0x202` (`UnexpectedCanId`).
3. Listen on `0x740` for 6-byte `ParametersRequest`: `[0xA0, bs, t1, t2, t3, t4]`.
4. Reply on `0x300` with 6-byte `ParametersResponse`: `[0xA1, 0x0F, 0x8A, 0xFF, 0x4A, 0xFF]` (verify `T1 > 4 * T3`).
5. Data exchange on `0x740` -> `0x300`:
   - `10 00 02 10 89` -> reply ACK `B1`, then `10 00 02 50 89` (expect tester ACK `B1`).
   - `11 00 02 21 01` -> reply ACK `B2`, then 26-byte payload segmented across `0x21`/`0x22`/`0x23`/`0x14` (expect tester ACK `B5`).
   - Fault-injection scenarios:
     - Receiver-Not-Ready `0x91` burst (`MNTB = 5`, 6th closes with `RnrLimitExceeded`).
     - Dropped ACK triggering `MNT = 2` retries (3rd timeout closes with `RetryLimitExceeded`).
     - Active/passive channel test `0xA3` keep-alive every `T_CT_AKTIV_MS` (`1000 ms`).
     - Unsolicited `0xA8` disconnect (`Tp20Error::Disconnected`).
     - Sequence mismatch (send `0x22` when `0x21` expected) and truncated last frame.

**Deterministic replay check (already runnable today):**
```bash
cargo test --offline --locked -p openlaunch-core --test tp20_vectors
```

---

### 1.3 K-Line 10400-Baud Echo/Timing PTY Harness

**Goal:** Stress-test both `SerialKwpLink` ([kwp.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/kwp.rs)) and `SerialKklLine` ([kline_hal.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/kline_hal.rs) / [kwp1281.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/kwp1281.rs)) over a real POSIX PTY pair at `10400` baud.

**Harness modes to test:**
- **Echo-ON (half-duplex KKL behavior):** mirror every written byte back to the client immediately before sending the ECU response.
  - KWP2000: `SerialKwpLink::recv_bytes` must strip the exact request frame once and parse the ECU reply.
  - KWP1281: `SerialKklLine::read_byte` must run the `KWP1281_ECHO_PROBE_TIMEOUT` (`200 ms`) probe to disambiguate echoed bytes from genuine ECU bytes that share the same value.
- **Echo-OFF (smart/filtered adapter behavior):** do not echo; ensure neither link stalls waiting for an echo or discards the first real response byte.
- **KWP2000 fast-init timing (`SerialKwpLink`):**
  - `TIOCSBRK` / `TIOCCBRK` (`set_break(true/false)`) for `25 ms` low + `25 ms` high before `81 33 F1 81 26` (`StartCommunication`).
  - **Known risk to exercise:** test both `SimClock` (exact `25 ms`) and `SystemClock` (OS sleep jitter). Because `SerialKwpLink::send_bytes` calls `FastInitConfig::default()` (`strict_timing: true`, `±1 ms`), measure failure rate under CPU load on both Linux and Windows before bench testing.
- **KWP1281 5-baud slow init (`SerialKklLine`):**
  - Drive 9 bits (`start=0`, 7 LSB-first address bits for `0x01`, `stop=1`) at `200 ms/bit` (`1800 ms` total).
  - Responder replies `0x55` (sync), `0x01` (keyword LSB), `0x8A` (keyword MSB -> version `1281`).
  - Expect tester complement reply `0x75` (`!0x8A`), then run byte-complement-acknowledged blocks (`[len][counter][title][body...][0x03]`).
  - Test repeated `0x55` sync bursts (client tolerates up to 3 repeats before failing).
- **Fault injection:** bad checksum (KWP2000), wrong `0x03` end byte or block counter mismatch (KWP1281), NRC `0x7F <sid> <nrc>`, silent line (`KLINE_SERIAL_TIMEOUT_MS = 800 ms`).

---

### 1.4 Honest Limits: What Software STILL Cannot Prove

| Layer / Phenomenon | Software confidence | Why only real hardware/bench proves it |
|---|---|---|
| Wire framing, checksums, ISO-TP/TP2.0/KWP1281 state machines | **~95–99%** | Pure byte-level logic is directly testable via vectors, PTYs, and fuzzing. |
| Known Seed-Key / crypto test vectors | **~99–100%** | Deterministic math verified against known vector pairs. |
| Electrical bus levels & pull-up resistors (K-Line 12 V, 510 Ω pull-up, CAN 120 Ω termination) | **0%** | PTYs/vcan have no analog voltage, slew rate, ground offset, or bus contention. |
| Real ECU timing (P2/P3/P4 inter-byte gaps, `25 ms ± 1 ms` fast-init edge, 5-baud 200 ms/bit edge) | **~40–60%** | OS `thread::sleep` and USB latency (FTDI 16 ms default latency timer!) shift real edges dramatically. |
| Adapter firmware quirks (FT232RL vs CH340 break polarity, CANable slcan dropped frames under load, clone ELM327 AT bugs) | **0%** | Only real USB-serial chipsets and firmware reproduce driver/buffer quirks. |
| Vehicle security gateways (FCA/Stellantis SGW, VAG SFD, Renault Gateway) | **0%** | Emulators do not enforce OEM firewall/certificate unlocks; third-party/forum data remains `vehicle_verified: false` until confirmed on real hardware. |

---

## 2. Real Hardware & Bench Bring-Up (Linux AND Windows)

### 2.1 Recommended Adapters (Budget vs. Pro)

| Tier | Adapter | Protocols covered | Linux device path | Windows device path | Key driver / hardware notes |
|---|---|---|---|---|---|
| **Budget K-Line** | FTDI **FT232RL** USB KKL (blue/transparent VAG-COM 409.1) | KWP1281, KWP2000 (ISO 14230), ISO 9141-2 | `/dev/ttyUSB0` | `COM3` (check Device Manager) | **Prefer genuine FT232RL over CH340** for reliable `set_break` timing and `10400` baud. On Linux, lower latency timer: `echo 1 \| sudo tee /sys/bus/usb-serial/devices/ttyUSB0/latency_timer`. |
| **Budget CAN / SLCAN** | **CANable 2.0** (flashed with `slcan` Lawicel firmware) | 11-bit & 29-bit classical CAN (500 kbit/s default) | `/dev/ttyACM0` (or `slcand` -> `can0`) | `COM4` | Standard `C\rS6\rO\r` Lawicel. Verify 120 Ω termination jumper is **OFF** when plugged into a live car OBD-II port (car already has two 120 Ω resistors). |
| **Mid / Pro OBD** | **OBDLink EX / MX+** (STN11xx/STN22xx) | HS-CAN, Ford MS-CAN, ISO-9141/KWP2000 via AT/ST commands | `/dev/ttyUSB0` or RFCOMM | `COM5` | Use `--elm <port>` (not `--kline` or `--slcan`). Strong alternative cross-check against raw SLCAN/KKL. |
| **Pro J2534** | **Tactrix OpenPort 2.0** | CAN 11/29-bit, K-Line (via J2534 Pass-Thru DLL) | *(Windows DLL path only in CLI)* | `op20pt32.dll` (`--j2534`) | Industry-standard reference Pass-Thru adapter on Windows. Never commit vendor DLLs to git. |

### 2.2 Pre-Flight Safety Checklist (KOEO — Mandatory Before Every Real Car Run)

- [ ] **Ignition ON, Engine OFF (KOEO):** verify engine RPM `== 0` (`PID 0x0C`).
- [ ] **Battery voltage `>= 11.8 V`** (`PID 0x42` or multimeter across battery terminals; attach a regulated bench PSU or battery maintainer for sessions > 5 min).
- [ ] **Strict read-only tier:** always pass `--mode real`. Do **not** pass `--allow-clear-dtc` or `--allow-write` during WP21 validation.
  - Under `--mode real` (`SafetyMode::RealReadOnly`), `0x10 0x02` (programming/bootloader) is blocked everywhere, KWP/KWP1281 writes (`0x14`, `0x27`, `0x2E`, `0x31`, `0x05`) are blocked, and session black-box logging writes raw TX/RX frames automatically to `<session-dir>/<YYYY-MM-DD>_<VIN>.jsonl` and `.candump` (default `$OPENLAUNCH_SESSION_DIR`, per-user data dir, or legacy `./sessions`).
- [ ] **Termination & pinout check:** never connect bare CAN pins with 120 Ω termination enabled to a live vehicle bus; confirm OBD-II Pin 7 (K-Line) / Pin 6+14 (HS-CAN) / Pin 16 (+12 V) / Pin 4+5 (GND).
- [ ] **Keep `--no-session-log` OFF** so every real capture is preserved for replay and audit.
- [ ] **Record provenance honestly:** imported/bench/car captures stay `vehicle_verified: false` until verified end-to-end and reviewed.

---

### 2.3 Safe Read-Only CLI Commands (`--mode real`)

Build once if needed (offline/locked):
```bash
cargo build --release --offline --locked -p openlaunch-cli
```

#### A. K-Line / KWP2000 & KWP1281 (FT232RL KKL)

Note: `--kline` works only with `kwp-*` / `kwp1281-*` commands, runs at `10400` baud with `800 ms` serial timeout (`KLINE_SERIAL_TIMEOUT_MS`), and cannot be combined with `--iso9141`.

**Linux (`/dev/ttyUSB0`):**
```bash
# KWP2000 (ISO 14230 fast init, default tester 0xF1 -> ECU 0x33)
./target/release/openlaunch-cli kwp-start fiat --mode real --kline /dev/ttyUSB0
./target/release/openlaunch-cli kwp-dtc   fiat --mode real --kline /dev/ttyUSB0

# KWP1281 (legacy VAG KKL 5-baud init, default ADDR_ENGINE 0x01)
./target/release/openlaunch-cli kwp1281-ident vag --mode real --kline /dev/ttyUSB0
./target/release/openlaunch-cli kwp1281-dtc   vag --mode real --kline /dev/ttyUSB0
```

**Windows (`COM3`):**
```powershell
.\target\release\openlaunch-cli.exe kwp-start fiat --mode real --kline COM3
.\target\release\openlaunch-cli.exe kwp-dtc   fiat --mode real --kline COM3

.\target\release\openlaunch-cli.exe kwp1281-ident vag --mode real --kline COM3
.\target\release\openlaunch-cli.exe kwp1281-dtc   vag --mode real --kline COM3
```

*(Optional ELM327/OBDLink K-Line cross-check without `--kline`: `openlaunch-cli kwp-start fiat --mode real --elm /dev/ttyUSB0` or add `--iso9141` for ISO 9141-2 `ATSP3`.)*

---

#### B. VW TP 2.0 (PQ25 / PQ35 Bench or Car Capture & Replay)

Because [tp20.rs](file:///home/kemal/Desktop/openlaunch-tr/crates/openlaunch-core/src/tp20.rs) is **not yet wired to a CLI `--tp20` transport**, do **not** send TP 2.0 frames through `openlaunch-cli --can` expecting automatic channel setup. Use passive capture first, then offline codec replay:

1. **Linux SocketCAN bring-up (CANable via `slcand`, or native SocketCAN):**
   ```bash
   sudo slcand -o -c -s6 /dev/ttyACM0 can0
   sudo ip link set up can0
   ```
2. **Passive read-only capture (no active TX from OpenLaunch):**
   ```bash
   mkdir -p sessions/tp20_raw
   candump -L can0,200:7FF,201:7FF,300:7FF,740:7FF > sessions/tp20_raw/$(date +%F)_pq35_passive.candump
   ```
   *(Capture while a known-good read-only diagnostic tool queries Engine `0x01`, ABS `0x03`, or Cluster `0x17`, so you record real `0x200`/`0x201` negotiated CAN IDs, `0xA0`/`0xA1` `T1..T4` timings, and `0xA3` keep-alive cadence.)*
3. **Inspect / verify session log tooling:**
   ```bash
   ./target/release/openlaunch-cli sessions list
   ./target/release/openlaunch-cli sessions show <stem>
   ./target/release/openlaunch-cli sessions replay <stem> 20
   ```
   *(Note: `sessions replay` requires a sibling `.jsonl` file; `.candump`-only captures can be inspected with `candump`/Python scripts or replayed directly into `tp20::TesterSession` unit tests.)*
4. **Windows:** capture using adapter vendor logger or Python `python-can` (`slcan` on `COM4` at `500 kbit/s`) in listen-only mode, save to `candump -L` format under gitignored `sessions/`, and replay offline against `cargo test --offline --locked -p openlaunch-core --test tp20_vectors`.

---

#### C. 29-bit Lawicel / SLCAN (Fiat / Stellantis 29-bit CAN)

CLI opens `--slcan <port>` at `115200` host serial baud (`--baud` overrides it) and hardcodes `500 kbit/s` CAN (`S6`).

**Linux (`/dev/ttyACM0`):**
```bash
./target/release/openlaunch-cli obd-status fiat --mode real --slcan /dev/ttyACM0
./target/release/openlaunch-cli read-vin   fiat 0 --mode real --slcan /dev/ttyACM0
./target/release/openlaunch-cli read-dtc   fiat 0 --mode real --slcan /dev/ttyACM0
```

**Windows (`COM4`):**
```powershell
.\target\release\openlaunch-cli.exe obd-status fiat --mode real --slcan COM4
.\target\release\openlaunch-cli.exe read-vin   fiat 0 --mode real --slcan COM4
.\target\release\openlaunch-cli.exe read-dtc   fiat 0 --mode real --slcan COM4
```

*(If your CANable uses a different host serial speed, pass `--baud 1000000` or `--baud 230400` explicitly. Save the generated `sessions/<date>_<vin>.jsonl` and `.candump` files for cross-suite replay.)*

---

### 2.4 Pass / Fail Criteria

| Protocol | PASS | FAIL (stop & triage) |
|---|---|---|
| **KWP2000 (`--kline`)** | `kwp-start` returns JSON with `transport: "kwp-kline"`, `mode: "real"`, valid `kb1`/`kb2`; `kwp-dtc` returns valid count + SAE DTC list (0 or more) with no checksum error. | Aborts before `0x81` with fast-init timing error, returns timeout (`800 ms`), checksum mismatch, or unexpected echo frame. |
| **KWP1281 (`--kline`)** | `kwp1281-ident` returns `protocol_version: 1281`, non-empty ASCII `ident`, `unconfirmed: true`; `kwp1281-dtc` returns 5-digit VAG codes without complement mismatch. | Sync byte != `0x55`, repeated sync loop > 3, complement mismatch, block counter drift, or timeout. |
| **VW TP 2.0 (capture/replay)** | Passive `.candump` contains paired `0x200` (`0xC0`) -> `0x201` (`0xD0`), `0xA0`/`0xA1` with `T1 > 4 * T3`, clean data/ACK sequence (`0xB?`), and clean `0xA8` disconnect. | `0xD6..=0xD8` negative setup response, repeated `0x9?` RNR bursts, missing `0xA1`, or unexpected non-`0x300`/`0x740` IDs not yet mapped. |
| **29-bit SLCAN (`--slcan`)** | `obd-status` returns `mil`, `dtc_count`, `monitors`; `read-vin` decodes a valid 17-char VIN (`DID 0xF190`) and renames `sessions/<date>_<vin>.*`; `read-dtc` succeeds with `.jsonl`/`.candump` showing `T` 29-bit frames (`extended: true`). | Silent timeout, no `T` frames in `.candump`, `t` 11-bit frames on a 29-bit-only ECU, truncated ISO-TP multi-frame (missing FC `30 00 00`), or SGW NRC (`0x33`/`0x22`/`0x7F`). |

---

### 2.5 Failure Triage Table

| Symptom | Likely Root Cause | Actionable Fix |
|---|---|---|
| **KWP2000 fails *before* sending `0x81` with "fast-init timing out of spec"** | `SerialKwpLink` uses `FastInitConfig::default()` (`strict_timing: true`, `25 ms ± 1 ms`), tripped by OS `SystemClock` scheduling jitter | Reproduce with PTY jitter test; record measured `low`/`high` ms; track WP21 fix to expose non-strict timing option for `SerialKwpLink` (matching `SerialKklLine`). |
| **Echo / complement mismatch on K-Line** | Half-duplex adapter echoes TX bytes with > `200 ms` USB latency (FTDI default 16 ms timer or CH340 buffer lag) | Switch to genuine FT232RL; set Linux `latency_timer` to `1` ms (or Windows Device Manager -> Port Settings -> Advanced -> Latency Timer `1 ms`); verify adapter RX/TX LEDs. |
| **Timeout on K-Line (`800 ms`)** | Wrong ECU address (CLI hardcodes `0x33` KWP2000 / `0x01` KWP1281), missing KOEO, wrong protocol (EDC16 uses wake-up `0x01` -> header `0x10`!), or weak/no 12 V pull-up | Confirm ignition ON & battery >= `11.8 V`; check ECU pinout (Pin 7 vs Pin 3/12/13 on older Fiat/VAG); verify protocol with OBDLink/ELM `--elm` cross-check. |
| **Baud mismatch / garbage bytes on SLCAN** | Wrong host serial baud or wrong CAN bitrate (CLI hardcodes `S6` = `500 kbit/s`; older Fiat B-CAN / PSA body CAN may be `50` or `125 kbit/s`) | Match host serial speed with `--baud <n>`; confirm bus is `500 kbit/s` HS-CAN (not `125 kbit/s` / `250 kbit/s` low-speed/body bus). |
| **NRC `0x7F <sid> 0x33` / `0x22` / `0x31` on modern Fiat/Stellantis or VAG** | **Security Gateway (SGW)** / **SFD** blocking diagnostic requests (even read-only on some ECUs), or unsupported DID/service | Normal on ~2018+ FCA/Stellantis and ~2020+ VAG. Record NRC honestly; do **not** bypass gateways. Use read-only OBD-II functional PIDs or an authorized bypass/bench ECU directly. |
| **SLCAN receives nothing / bus errors** | Missing/double 120 Ω termination, CAN_H/CAN_L swapped, or adapter left open without `C\r` reset | Confirm termination jumper OFF on live vehicle; check Pin 6 = CAN_H, Pin 14 = CAN_L; power-cycle CANable and re-test `V\r` / `C\rS6\rO\r`. |
| **Blocked error from CLI** | Requested write/clear/programming service under `--mode real` | Expected safety gate behavior (`0x10 0x02` blocked everywhere; writes/clears blocked in `RealReadOnly`). Never weaken safety gates to "make a test pass". |

---

## 3. Hard Guardrails & Provenance

- Keep `--mode real` (`SafetyMode::RealReadOnly`) strictly read-only for all WP21 hardware bring-up; `0x10 0x02` remains blocked in every real tier.
- Keep all raw captures under gitignored `sessions/` (never commit real VINs or vehicle captures to git).
- Never claim hardware verification without attaching a real capture hash, adapter model, OS, and ECU part number; until then, all records remain `vehicle_verified: false`.
