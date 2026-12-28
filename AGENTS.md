# AGENTS.md — OpenLaunch TR Repo Hard Rules

This file captures permanent hard rules learned from past review rounds so future agents (Antigravity, OpenCode, subagents) never repeat the same shortcuts or make the user ask twice.

## 1. Exhaustive-First Rule (Never Wrap Up Early)
- Before claiming any research, brand coverage, gap list, or test-plan is "complete" or proposing a `/goal`, systematically audit **every** relevant dimension in a **single deep pass** (even if it takes longer):
  - **Every protocol & module** actually in `crates/openlaunch-core/src/` (SocketCAN 11-bit/29-bit/CAN-FD, ISO-TP, UDS, OBD-II, ELM327/STN, Serial/PTY/COM, Bluetooth/WiFi, J2534 Windows DLL, DoIP/ISO-13400, K-Line/ISO-9141/KWP2000/KWP1281, VW TP 2.0, Ford MS-CAN, Fiat B-CAN/C-CAN, BMW ENET/EDIABAS, Seed-Key/SA2, parsers, safety gates, web GUI, MCP).
  - **Every target OS** (`Linux` AND `Windows` — e.g. SocketCAN `vcan0` is Linux-only; Windows needs TCP loopback, mock J2534 DLL, and virtual COM/`com0com` tests).
  - **Every source type** (official specs/conformance suites, GitHub repos, forums in multiple languages, PDFs/manuals, real recorded trace datasets, test vectors, independent emulators).
- Never assume "no emulator/tool exists" without actually searching across all protocol layers and languages (Python, Rust, C/C++, C#, TypeScript).
- **Never Say "Yok" Early:** Never claim a dataset, format, or diagnostic table (such as VAG `.clb`/`.odx`, Fiat PROXI, BMW SGBD/`.prg`, Mercedes `.cbf`/`.smr-d`, Toyota `.ddb`, GM `.xef`, or OEM CAN/DID/DTC corpora) "doesn't exist" without first executing a full local `data/` unlinked-asset audit AND a multi-language, multi-channel hunt (GitHub, GitLab, Codeberg, Gists, Archive.org, OEM PDFs/SSPs, forums in EN/DE/RU/PL/IT/FR/TR/JA/KO/ZH, and flash/RE extraction repos) following `.agents/skills/automotive-deep-hunt/SKILL.md`.
- Always write down every verified finding **and** every negative/closed result (HTTP 403/404, login-gated, SPA shell, truly proprietary) so the next session never re-searches the same dead end.

## 2. Verification & Honesty Rule
- **Never fabricate verification:** imported/forum/open-repo records keep `vehicle_verified: false` (and `confidence` + `source` + `license`) until confirmed on real hardware (`SafetyMode::RealReadOnly` / bench ECU).
- **Real-vehicle tiers:** `RealReadOnly` (`--mode real`) is the default real tier and permits only read-class services plus harmless UDS `0x10 0x01`/`0x10 0x03` reading sessions; `0x10 0x02` programming/bootloader is blocked in every real tier. `RealClearDtc` (`--allow-clear-dtc`) permits only DTC clear services and always writes a SHA-256 JSON pre-clear backup (`vehicle_verified: false`). `RealWrite` (`--allow-write`) allows only backup-guarded `0x2E` + explicit `0x27`; unbacked control writes (`0x11/0x28/0x2F/0x31/0x85`), raw/macro/imported `0x2E` bypasses and silent simulator-key fallback are blocked, with live-VIN backup, rollback VIN verification and OBD-II PID `0x42` voltage >= 11.8 V / PID `0x0C` RPM == 0 (KOEO) preflight. Web `/api/run` requires a per-launch token + JSON/Origin/loopback validation and cannot escalate the launch mode; `html_file` is confined to `reports/`. Real-mode connections log raw TX/RX frames to `sessions/<date>_<vin>.jsonl` + `.candump` (gitignored).
- **Never self-test only:** passing tests against our own `MockTransport` does NOT prove protocol conformance. Cross-test against independent emulators, conformance vectors, fault-injection/malicious ECUs, and real recorded trace replays.
- Always state honestly what software tests prove (~95–99% for our code & framing; ~99–100% for known seed-key vectors) vs. what only real ECU firmware/bench testing proves (~40–70% for third-party forum write/PROXI bytes).
- Never bypass authentication, paywalls, or anti-bot/CAPTCHA checks.

## 3. Repository Guardrails
- **Controlled high-impact crate policy (WP12):** `crates/openlaunch-core` is std-first and allows only approved, documented crates that solve a real hardware/safety gap: `rusqlite` (`bundled`, FTS5 built-in) for the 146 MB unified SQLite index, `serialport` (`default-features = false` — no `libudev` system dependency) for timeout/DTR/RTS/break/10400-baud serial + K-Line, `aes`/`cmac`/`sha2` for RFC/NIST-vector-tested `0x27` crypto helpers, and `proptest` as a dev-only dependency for `0 panic` fuzzing. No other crates without an explicit plan entry + vector tests + Linux/Windows CI proof; `Cargo.lock` is committed and all builds/tests must pass with `--offline --locked` (`data/` and generated SQLite stay gitignored; Python stdlib tooling remains under `tools/`).
- **Broadband / safe push policy:** Unlimited network/downloads are available for verified diagnostic datasets under gitignored `data/`. `git push origin main` is allowed once all tests (`cargo test`, `clippy`, `sync_data.py --strict`, `test_unified_sqlite.py`) pass cleanly and `git status` confirms zero upstream `data/` blobs are staged or tracked.
- **`data/` is gitignored** and physically lives at `/home/kemal/Desktop/openlaunch-tr/data/` (symlink into parallel git worktrees).
- **Data inventory / label ledger rule (WP17):** `tools/data_inventory.py --strict` must report `skipped=0`, `unaccounted=0`, and every scanned file must have exactly one status label (`linked/parsed/read/reference/binary/quarantined/deferred`) in `docs/DATA_INVENTORY_REPORT.md`. Never silently skip unreadable/malformed files; quarantine them with path+reason and never modify upstream `data/` bytes. Local DTC loaders default to `data/automotive9` + runtime sibling `data/*/dtc` dictionaries (JSON/TSV/TXT, official entries win, all `vehicle_verified:false`); `tools/import_psa_re.py` writes derived JSON only under gitignored `data/stellantis/psa-re-parsed/` (Apache-2.0 source).
- **Cold OEM load warning:** `health --oem-dir data/ddt4all` takes >120 s in this environment; never auto-load `data/ddt4all` in default `health`, `status`, MCP, CI or tests — only explicit user flags (`--oem-dir`/`oem-*`/`--file`/`--ecu-dir`). Never auto-discover large binaries or run discovered scripts.
- **Public docs/OCR rule:** `tools/manuals_fetch.py` only fetches explicit public official no-login/no-paywall PDF URLs; downloaded copyrighted manuals/text/OCR extracts stay under gitignored `data/staged/manuals_pipeline/` with source URL/SHA-256, `confidence:"oem_manual"` and `vehicle_verified:false`, never committed/split/redistributed. Failed/403/Akamai/paywall/Cloudflare sources are recorded honestly, never bypassed. `tools/ocr_schematics.py` runs only on explicit local PDFs and keeps OCR output local.
- **Selective external corpus rule:** `tools/fetch_subaru_dit.py` downloads only explicit public `logger/`, `extras/can/`, `docs/` and license files from the GPL-3.0 `Jengacat/subaru-dit-defs` repository after verifying `LICENSE`; tuning `definitions/` and PNGs are skipped. Outputs stay under gitignored `data/global/subaru-dit-defs/` with a manifest (source URLs, SHA-256, commit); all parsed records keep `license:"GPL-3.0"` and `vehicle_verified:false`, never committed.
- When acting in analyst/planner mode, **do not edit `.rs` source files**; edit markdown docs only.

## 4. Geniş Hedef İş Akışı (kullanıcı doğrudan uygulama hedefi vermediyse varsayılan)
- Kullanıcı çok parçalı/geniş bir hedef verdiyse (araştırma + kaynak analizi + plan) ve doğrudan "şunu uygula" demediyse: (1) önce kendi ön değerlendirmeni yap; (2) farklı bakış açılarıyla **2 bağımsız planlama/analiz alt ajanı** çalıştır; (3) sonuçları **tek önceliklendirilmiş plana sentezle** ve hafızaya yaz (`PLAN.md` + codebase-memory ADR); mevcut bulgu/link/tabloları asla silme veya ezme; (4) sentezlenen planı izole worktree'lerde uygulama alt ajanlarına ver; (5) merge/entegrasyon, tam test/clippy/release/cross doğrulaması ve doküman/hafıza güncellemesi yap; (6) donanım/gerçek araç doğrulanamayan işleri dürüstçe blocked raporla (`vehicle_verified:false`).
- Kullanıcı doğrudan uygulama hedefi verdiyse (belirli komut/düzeltme/özellik) ağır plan turu olmadan doğrudan uygula; paralel işler için yine worktree/alt ajan kullanılabilir.
- Her önemli karar/plan hafızaya yazılır: `PLAN.md` (yaşayan plan; önceki kayıtlar korunur) + `codebase-memory-mcp` ADR kaydı. Dış kaynaklar 5 filtreyle (`gerçek veri/parser`, `lisans`, `tekrar/boşluk`, `salt-okunur uygunluk`, `entegrasyon maliyeti`) değerlendirilmeden kabul edilmez; gerçek araç/MCP salt-okunur kilitleri asla gevşetilmez.
- Not: `std-only` zorunluluğu kullanıcı kararıyla kaldırılmıştır; gerçek değer katan harici crate'ler (`serde_json`, `quick-xml`, `zip`, `rusqlite`, `serde_yaml` vb.) lisans/`Cargo.lock`/offline-locked ve test gerekçesiyle kullanılabilir; yine de önce std/Python stdlib ile basit çözüm tercih edilir.

## 5. Personal / Non-Commercial Project Policy
- **Strictly personal & non-commercial (`kişisel, ticari değil`):** This project is for personal, non-commercial use. Do **NOT** over-engineer license blocks or reject publicly accessible non-commercial datasets or tools (`CC BY-NC`, `PolyForm Noncommercial`, unlicensed public GitHub repos, or local `data/` corpora) from being used as **gitignored local runtime data or external CLI bridges**.
- **Gitignored storage & provenance:** Keep all upstream third-party data, manuals, and binaries strictly under gitignored `data/` (never commit upstream third-party blobs to git), and always preserve `source`, `license`, `confidence`, and `vehicle_verified: false` metadata on every imported record.
- **Hard legal & safety boundaries stay intact:** Never bypass paywalls, logins, Cloudflare/Akamai blocks, or CAPTCHAs, and **NEVER** weaken `--mode real` or MCP read-only vehicle safety gates.

## 6. File-Level Proof Ledger Rule (`Tahmin Yok` — No Folder-Level Guessing)
- **Never trust folder-level labels alone:** A folder tagged `EXTERNAL_TOOL` or `NO_USABLE_DATA` MUST NEVER silently hide real diagnostic files (`.dbc`, `.csv`, `.tsv`, `.json`, `.xml`, `.xlsx`, `.lbl`, `.xpl`, `.cbf`, `.odx`, `.pdx`, `.sqlite`, `.sql`) inside it.
- **`file_ledger` in `openlaunch_unified.sqlite`:** Every structured data file under `data/` must have an explicit file-level record (`rel_path`, `dataset`, `ext`, `size_bytes`, `status`, `sqlite_rows`, `ingestor`, `reason`) with one of: `INGESTED` (`sqlite_rows > 0`), `DUPLICATE_OF:<target>`, `NON_DATA_CODE`, `RAW_TRACE`, or `QUARANTINED`.
- **`tools/sync_data.py --strict` gate:** Must fail (`exit != 0`) if ANY structured data file on disk is unaccounted for (`unaccounted_data_files > 0`) or marked `INGESTED` with `0` rows. `openlaunch-cli data-status` must surface `file_ledger` totals alongside `dataset_ledger`.

## 7. Mandatory URL Ledger Check (WP29)

Before ANY web search/fetch/download (including GitHub/GitLab/Codeberg pages,
raw files, manifests or datasets), run:

```bash
python3 tools/url_ledger.py check <url...>
```

* `SKIP (already scanned: <status>, rows=<n>)` → do **not** re-scan or re-fetch
  the URL/repo; reuse the recorded local clone or mark the dead end in notes.
* `NEW_URL` → allowed to fetch once, then record it via
  `python3 tools/url_ledger.py sync --strict` (which also regenerates
  `docs/WEB_URL_LEDGER_SUMMARY.md`).
* Never fetch paywalled/403/Akamai/Cloudflare/login-gated URLs; record them as
  `REJECTED_POLICY`/`DEAD_END_HTTP_OR_PAYWALL` instead.
* Every downloaded repo with `0` SQLite rows must be explicitly verified in
  `tools/url_ledger_tool_refs.json` as `DOWNLOADED_TOOL_OR_REF`; otherwise
  `url_ledger.py sync --strict` fails.

## 8. Solution-First & Dated Primary-Evidence Hard Rule (Never Say "Kapalı / Çözülemiyor / Bitti" Early)
- **Never conflate "no offline/pirated crack exists" with "the problem cannot be solved":** Before ever telling the user a vehicle generation, security gateway, or capability (such as 2024+ VAG `SFD2`, `SGW`, `DoIP`, `CAN-FD`, `Pin-Mux`, or custom VCI hardware) is "closed/impossible", verify **current dated primary vendor/OEM announcements** (e.g., official cloud partnerships like OBDeleven SFD/SFD2, `VCTool` `SFD2 Writer` challenge+payload export, EU Reg. 2018/858 RMI hourly/daily OEM PassThru portals, `SAE J2534-2` `J1962_PINS` single-box pin multiplexing, and JLCPCB DDP custom PCBA) and present a **concrete, legal, actionable engineering architecture with real prices** instead of a dead-end refusal.
- **Deterministic proof before claiming "complete":** Never claim local `data/` ingestion or tests are "complete" until `python3 -B tools/sync_data.py --strict`, `python3 -B tools/url_ledger.py sync --strict`, `python3 -B tools/verify_16gb_deterministic.py` (`banned_quarantine_reasons == 0` — `"not wired"` / `"deferred"` excuses are permanently banned!), `python3 -B tools/test_unified_sqlite.py`, `cargo test --workspace --offline --locked`, and `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` ALL exit `0` with exact verified counts.
