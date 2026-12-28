# WP31 Execution Plan — Always-On Debug Capture, Telemetry Server Sync & Passive `Delphi DS150E` Y-Cable Learner (`sniff-learn`)

> **Date:** 2026-12-28
> **Goal:** Every real vehicle connection automatically records full raw TX/RX frames + decoded metadata locally (`sessions/`), indexes newly observed DIDs/DTCs/CAN IDs into `data/verified_overlay.sqlite`, optionally queues anonymized/encrypted uploads to the user's own HTTPS server, **AND** safely listens in **strict hardware `listen-only` mode** behind an OBD2 Y-splitter cable while `Delphi DS150E` (or any OEM tool) performs diagnostics/resets/DPF/injectors!

## Non-Negotiable Safety Rules
1. `sniff-learn` runs **STRICTLY `listen-only`** (zero TX frames on the bus — cannot disturb `Delphi DS150E` or the vehicle!). On SocketCAN/SLCAN use listen-only flag (`L` in Lawicel SLCAN, silent mode on CANable); on ELM327 use `ATMA` / `STMA` monitor mode without ever transmitting `0x2E`/`0x31`/`0x14`.
2. **Never auto-mark `vehicle_verified: true`** from passive sniffs alone without explicit user review + session hash + VIN provenance (`source: "sniff_learn:<tool>"`, `confidence: "passive_wire_capture"`).
3. **Privacy / PII Guard:** Before server upload (`telemetry-sync`), strip or SHA-256-hash the raw VIN (keep only WMI+VDS+model-year prefix by default unless `--include-raw-vin` is explicitly passed).
4. **Zero new Rust crate bloat** (`Cargo.toml`/`Cargo.lock` unchanged; use existing `rusqlite`, `sha2`, and Python stdlib `urllib.request`/`http.server` for optional server receiver).

---

## 3 Parallel Modules to Build

### 1. Always-On Debug & Structured Session Capture (`crates/openlaunch-core/src/session_log.rs` + CLI)
- Add `--debug-capture` (enabled by default in `--mode real` unless `--no-session-log`):
  - Writes `sessions/<date>_<vin_or_unknown>/`:
    - `frames.jsonl` — every TX/RX frame with monotonic `ts_us`, bus/bitrate, `can_id`, `is_ext`, `data_hex`, parsed UDS/KWP service name, NRC text
    - `raw.candump` — standard `can-utils` format for instant `canplayer` / `replay_ecu.py` replay
    - `manifest.json` — adapter model/firmware, OS, OpenLaunch version, protocol, SHA-256 of `frames.jsonl`, `pending_upload: true`
- Add CLI command `openlaunch-cli capture-summary <session_dir>`: prints discovered ECUs (`tx/rx`), positive `0x62` DIDs, `0x59` DTCs, `0x71` routines, `0x6F` IO controls, and `0x7F` NRCs.

### 2. Safe Passive `Delphi DS150E` Y-Cable Learner (`openlaunch-cli sniff-learn`)
- **Physical setup:** `Vehicle OBD2` → **`OBD2 Y-Splitter (~10 €)`** → Branch A: `Delphi DS150E` (Windows) · Branch B: `CANable 2.0 FD` / `vLinker FS` (`listen-only` monitor!).
- **Software pipeline (`openlaunch-cli sniff-learn --can <iface>|--slcan <port>|--elm <port> --tool delphi_ds150e --label "fiat_egea_dpf_regen"`):**
  - Strictly enforces **zero TX** (refuses to send any UDS/OBD frame).
  - Reassembles ISO-TP multi-frame (`SF`/`FF`/`CF`) on the wire passively for BOTH tester requests and ECU responses!
  - Automatically recognizes and extracts:
    - Real ECU TX/RX pairs (`ecu_topology` candidates)
    - `0x22 -> 0x62` live DIDs + sample raw bytes
    - `0x19 -> 0x59` DTCs & freeze-frames
    - `0x14 -> 0x54` DTC clear group masks
    - `0x2E -> 0x6E` coding/PROXI writes (with exact byte diff vs prior `0x22`!)
    - `0x2F -> 0x6F` actuator/IOControl tests
    - `0x31 -> 0x71` service routines (DPF regen, oil reset, EPB, injector IMA, proxy alignment!)
    - `0x27 -> 0x67` seed/key pairs (logged for authorized offline analysis only)
    - `0x7F <sid> <nrc>` negative responses
  - Saves extracted candidates into `data/learned_overlay.sqlite` (gitignored, separate from `openlaunch_unified.sqlite` so upstream sync never wipes user discoveries!) AND prints a clean Turkish summary table.

### 3. Local → Remote Server Debug Upload Queue (`tools/telemetry_server.py` + `openlaunch-cli telemetry-sync`)
- **Self-hosted lightweight server (`tools/telemetry_server.py`):**
  - Pure Python stdlib HTTP/JSON receiver (run behind nginx/Caddy HTTPS on your own VPS/home server).
  - Bearer token authentication (`OPENLAUNCH_TELEMETRY_TOKEN`), size cap (`20 MB`/bundle), SHA-256 integrity verification, stores bundles in `<storage>/<brand>/<date>_<hash>/` + appends to server SQLite catalog.
- **Client CLI (`openlaunch-cli telemetry-sync --endpoint https://your-server/api/v1/sessions --token-env OPENLAUNCH_TELEMETRY_TOKEN [--dry-run] [--include-raw-vin]`):**
  - Scans `sessions/*/manifest.json` where `pending_upload == true`.
  - Strips raw VIN to `WMI+VDS+Year` hash by default (privacy safe).
  - Uploads atomically, verifies server SHA-256 ack, and flips `pending_upload: false` (offline-resilient queue: never drops a session if there's no internet at the garage!).
