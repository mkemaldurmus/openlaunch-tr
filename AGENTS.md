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
- **Never self-test only:** passing tests against our own `MockTransport` does NOT prove protocol conformance. Cross-test against independent emulators, conformance vectors, fault-injection/malicious ECUs, and real recorded trace replays.
- Always state honestly what software tests prove (~95–99% for our code & framing; ~99–100% for known seed-key vectors) vs. what only real ECU firmware/bench testing proves (~40–70% for third-party forum write/PROXI bytes).
- Never bypass authentication, paywalls, or anti-bot/CAPTCHA checks.

## 3. Repository Guardrails
- `crates/openlaunch-core` stays **`std-only`** (no external crates in `Cargo.toml`; offline `--locked` builds must pass). Auxiliary indexing/tooling (e.g. unified SQLite FTS5) lives in Python 3 stdlib scripts under `tools/`.
- **Mobile data rule:** do **NOT** `git push` or run large unapproved network downloads without explicit permission.
- **`data/` is gitignored** and physically lives at `/home/kemal/Desktop/openlaunch-tr/data/` (symlink into parallel git worktrees).
- When acting in analyst/planner mode, **do not edit `.rs` source files**; edit markdown docs only.
