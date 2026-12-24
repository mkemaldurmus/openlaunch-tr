# AGENTS.md — OpenLaunch TR Repo Hard Rules

This file captures permanent hard rules learned from past review rounds so future agents (Antigravity, OpenCode, subagents) never repeat the same shortcuts or make the user ask twice.

## 1. Exhaustive-First Rule (Never Wrap Up Early)
- Before claiming any research, brand coverage, gap list, or test-plan is "complete" or proposing a `/goal`, systematically audit **every** relevant dimension in a **single deep pass** (even if it takes longer):
  - **Every protocol & module** actually in `crates/openlaunch-core/src/` (SocketCAN 11-bit/29-bit/CAN-FD, ISO-TP, UDS, OBD-II, ELM327/STN, Serial/PTY/COM, Bluetooth/WiFi, J2534 Windows DLL, DoIP/ISO-13400, K-Line/ISO-9141/KWP2000/KWP1281, VW TP 2.0, Ford MS-CAN, Fiat B-CAN/C-CAN, BMW ENET/EDIABAS, Seed-Key/SA2, parsers, safety gates, web GUI, MCP).
  - **Every target OS** (`Linux` AND `Windows` — e.g. SocketCAN `vcan0` is Linux-only; Windows needs TCP loopback, mock J2534 DLL, and virtual COM/`com0com` tests).
  - **Every source type** (official specs/conformance suites, GitHub repos, forums in multiple languages, PDFs/manuals, real recorded trace datasets, test vectors, independent emulators).
- Never assume "no emulator/tool exists" without actually searching across all protocol layers and languages (Python, Rust, C/C++, C#, TypeScript).
- Always write down every verified finding **and** every negative/closed result (HTTP 403/404, login-gated, SPA shell, truly proprietary) so the next session never re-searches the same dead end.

## 2. Verification & Honesty Rule
- **Never fabricate verification:** imported/forum/open-repo records keep `vehicle_verified: false` (and `confidence` + `source` + `license`) until confirmed on real hardware (`SafetyMode::RealReadOnly` / bench ECU).
- **Real-vehicle tiers:** `RealReadOnly` (`--mode real`) is the default real tier and permits only read-class services plus harmless UDS `0x10 0x01`/`0x10 0x03` reading sessions; `0x10 0x02` programming/bootloader is blocked in every real tier. `RealClearDtc` (`--allow-clear-dtc`) permits only DTC clear services and always writes a SHA-256 JSON pre-clear backup (`vehicle_verified: false`). `RealWrite` (`--allow-write`) allows only backup-guarded `0x2E` + explicit `0x27`; unbacked control writes (`0x11/0x28/0x2F/0x31/0x85`), raw/macro/imported `0x2E` bypasses and silent simulator-key fallback are blocked, with live-VIN backup, rollback VIN verification and OBD-II PID `0x42` voltage >= 11.8 V / PID `0x0C` RPM == 0 (KOEO) preflight. Web `/api/run` requires a per-launch token + JSON/Origin/loopback validation and cannot escalate the launch mode; `html_file` is confined to `reports/`. Real-mode connections log raw TX/RX frames to `sessions/<date>_<vin>.jsonl` + `.candump` (gitignored).
- **Never self-test only:** passing tests against our own `MockTransport` does NOT prove protocol conformance. Cross-test against independent emulators, conformance vectors, fault-injection/malicious ECUs, and real recorded trace replays.
- Always state honestly what software tests prove (~95–99% for our code & framing; ~99–100% for known seed-key vectors) vs. what only real ECU firmware/bench testing proves (~40–70% for third-party forum write/PROXI bytes).
- Never bypass authentication, paywalls, or anti-bot/CAPTCHA checks.

## 3. Repository Guardrails
- **Controlled high-impact crate policy (WP12):** `crates/openlaunch-core` is std-first and allows only approved, documented crates that solve a real hardware/safety gap: `rusqlite` (`bundled`, FTS5 built-in) for the 146 MB unified SQLite index, `serialport` (`default-features = false` — no `libudev` system dependency) for timeout/DTR/RTS/break/10400-baud serial + K-Line, `aes`/`cmac`/`sha2` for RFC/NIST-vector-tested `0x27` crypto helpers, and `proptest` as a dev-only dependency for `0 panic` fuzzing. No other crates without an explicit plan entry + vector tests + Linux/Windows CI proof; `Cargo.lock` is committed and all builds/tests must pass with `--offline --locked` (`data/` and generated SQLite stay gitignored; Python stdlib tooling remains under `tools/`).
- **Mobile data rule:** do **NOT** `git push` or run large unapproved network downloads without explicit permission.
- **`data/` is gitignored** and physically lives at `/home/kemal/Desktop/openlaunch-tr/data/` (symlink into parallel git worktrees).
- When acting in analyst/planner mode, **do not edit `.rs` source files**; edit markdown docs only.
