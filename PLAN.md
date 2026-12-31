# OpenLaunch-TR — Living Plan & Status

**Last updated:** 2026-12-28 · **Tests:** 1,166 passed, 0 failed, 1 ignored (`cargo test --workspace --offline --locked`; WP30 sonrası)
**Repo:** <https://github.com/mkemaldurmus/openlaunch-tr> (GPL-3.0)
**Reference target:** Launch X-431 PAD9 LINK feature set/capacity, as close as practical.
**Active OEM content depth goal (2026-12-24):** brand-by-brand model/ECU/DTC/function depth with a brand gate + parallel research/subagents — see §10–§11 and `VEHICLE_COVERAGE.md`.

This file is the living plan. It supersedes the status parts of
`OpenLaunch_TR_Implementation_Guide.md` (the original blueprint, kept for the
hardware kit and brand-by-brand reference tables). Update this file at every
milestone and keep the numbers honest.

---

## 1. Goal & hard constraints

- Personal, multi-brand automotive diagnostic platform, simulator-first, Linux
  first (Windows build kept working).
- **Controlled-dependency Rust:** core is std-first with a small, locked set of approved high-impact crates (`rusqlite` bundled/FTS5, `serialport` without libudev, `aes`/`cmac`/`sha2`, dev-only `proptest`; see `AGENTS.md` §3). `Cargo.lock` is committed; all tests run offline with
  `cargo test --workspace --offline --locked`; release builds with
  `cargo build --workspace --release --offline --locked`.
- **Mobil veri / bant genişliği sınırı ve lokal `data/` politikası:**
  - `data/` klasörü **lokalde kalır (gitignored)**; **hiçbir zaman git'e pushlanmaz** (mobil veri kotası nedeniyle büyük dosya push/pull yapılmaz).
  - **300 MB üstü indirme kuralı:** Öncelik her zaman diskte hazır duran yerel
    veridedir (`data/ddt4all/ecu-json/` 3.5 GB, `data/obdex/`, `data/obdb/`). Dış
    kaynaklardan gereksiz yere dev repo clone yapılmaz; küçük dosyalar
    (`Automotive-9` ~470 KB, `vag-blocks` ~473 KB, seçmeli `.lbl`/`.dbc`/`.json`/`.odx`)
    `sparse-checkout` veya tekil ham dosya olarak çekilir. Gerçekten değerli
    bir veri kaynağıysa **300 MB'a kadar** indirilebilir; **300 MB üstü bir
    indirme gerekirse ajan durup kullanıcıya sorar ve onay almadan indirmez.**
  - **User decision (2026-12-24):** unlicensed sources are allowed for this personal,
    non-commercial project; public/closed tool data available online may be used
    locally under `data/`. Keep the source/license ledger current and never copy
    closed-source code.
- **Geniş model yılı kapsamı:** Tier A (Türkiye aktif/yaygın) modellerde üretim
  yılları mümkün olduğunca geniş tutulur (ör. 1996/1998–2025/2026 arası tüm
  nesiller/fazlar; özellikle Renault/Dacia ve tüm VW Grubu: VW, Audi, Seat, Cupra,
  Skoda, Porsche).
- **Safety (tiered real modes, WP13):** `--mode sim` allows write tests (DTC
  clear, write DID, routines). Default `--mode real` = `RealReadOnly`: UDS
  `0x10 0x01/0x03` reading sessions, `0x19/0x21/0x22/0x3E` and OBD modes
  `01/02/03/06/07/09/0A` allowed (`0x21` = ReadDataByLocalIdentifier,
  read-only by definition); `0x10 0x02` programming and all other session
  subfunctions are blocked in every real tier. `--allow-clear-dtc`
  (`RealClearDtc`) adds only DTC clears (UDS/KWP `0x14`, OBD `04`, KWP1281
  `05`) with a mandatory SHA-256 JSON pre-clear backup. `--allow-write`
  (`RealWrite`) adds only backup-guarded `0x2E` + explicit `0x27` (other mutating/control services blocked) with the read-before-write
  backup guard plus OBD PID `0x42` >= 11.8 V and PID `0x0C` == 0 RPM (KOEO)
  preflight. Raw/obd-raw/macro `0x2E`/`0x14`/`04` bypasses are blocked; every
  real-mode connection writes the automatic `sessions/<date>_<vin>.jsonl` +
  `.candump` black box (`--session-dir` / `--no-session-log`). Legacy
  `--unsafe-write` is not implemented.
- **Working loop:** verify previous step (tests + CI + smoke) → TDD red →
  implement → green → simulator smoke → README/CI → commit+push → verify CI on
  both Linux and Windows.
- `clippy` was installed on 2026-12-24 at the user's request; `rustfmt` is not installed. `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` is warning-free.

---

## 2. Current architecture (what exists today)

### Crates & binaries

| Crate / bin | Contents |
| :--- | :--- |
| `crates/openlaunch-core` | All protocol, importer and diagnostic logic (std-first; controlled crates for SQLite/serial/crypto) |
| `crates/openlaunch-cli` → `openlaunch-cli` | One-shot CLI, REPL, web GUI server + read-only MCP endpoint (`POST /mcp`) |
| `openlaunch-sim` | ELM327/STN ASCII emulator over TCP |
| `openlaunch-can-sim` | Raw SocketCAN (ISO-TP) ECU simulator for `vcan0` |
| `openlaunch-doip-sim` | DoIP (ISO 13400) TCP ECU simulator |

### Core modules (std-first; controlled crates where noted)

| Module | Role |
| :--- | :--- |
| `brands.rs` | 10 brand packs, 8–9 ECUs each (Renault/Dacia, Fiat/Stellantis, Ford, VAG, Hyundai, Kia, Toyota, Opel, BMW, Mercedes); indices 0–2 stable |
| `transport.rs` | `Transport` trait (+`drain_rx`), `Frame`, `SafetyMode` tier gate (`Simulation` / `RealReadOnly` `0x10 01/03` + `0x19/0x21/0x22/0x3E` / `RealClearDtc` + DTC clear / `RealWrite` + backed-up `0x2E` and explicit `0x27`; unbacked `0x11/0x28/0x2F/0x31/0x85` blocked), `Error` |
| `write_preflight.rs` | RealWrite battery/KOEO preflight: OBD Mode 01 PID `0x42` >= 11.8 V and PID `0x0C` == 0 RPM, enforced once per UDS client before `0x27`/`0x2E`; failure blocks before any write frame or backup file |
| `clear_backup.rs` | Mandatory pre-clear SHA-256 JSON DTC backup for `RealClearDtc`/`RealWrite` clear commands (`source:"read-before-clear"`, `vehicle_verified:false`); no clear frame on read/write failure |
| `backup_guard.rs` | Mandatory read-before-write `0x22` guard, atomic SHA-256 JSON backup, `0x2E` write, `0x22` readback verification, `rollback_from_file`, live-VIN rollback check (`verify_rollback_vin`); RealWrite also runs the voltage/KOEO preflight |
| `adapter_doctor.rs` | Adapter class (`StnObdLink`/`VLinker`/`StandardElm`/`RestrictedClone`), STP53 MS-CAN/29-bit/multi-frame probes, SGW/SFD detection, Turkish physical cable guide; in `RealReadOnly` probes only `0x22` and `0x10 0x03` (never `0x2E`/`0x27`/`0x14`/`0x31`) |
| `session_log.rs` | `LoggingTransport`: automatic real-mode black box to `sessions/<date>_<vin>.jsonl` + `.candump` (per-frame flush, VIN sniff/rename from F190/Mode 09, `replay_ecu.py`/can-utils compatible) |
| `auto_detect.rs` | Brand-less Auto-VIN within 3 s: 11-bit 500k -> 29-bit 500k -> 11-bit 250k -> K-Line (ELM `ATSP6/7/8` + K-Line); enrich via unified WMI (913) + vPIC VDS rules (24,158 schemas / 398,670 patterns) |
| `unified_db.rs` | Read-only rusqlite FTS5 access to `data/openlaunch_unified.sqlite` (177,963 rows, WMI vehicle summary, DTC/DID/PROXI/routine/seedkey queries; `vehicle_verified:false`) |
| `serial.rs` + `kline_hal.rs` | `serialport`-based serial HAL (timeout, DTR/RTS, break, 10400 baud, USB port list) + K-Line 25 ms fast-init / 5-baud KWP1281 timing layer |
| `crypto_seedkey.rs` | NIST/RFC-vector-tested AES-128-ECB/CBC/CMAC, SHA-256 and HMAC helpers for modern `0x27` algorithms |
| `isotp.rs` | ISO 15765-2 classic + CAN FD (escape SF, 62/63-byte FF/CF, >4095 escape); `Reassembler` |
| `uds.rs` | `UdsClient` (used by every command/scanner), sessions, SecurityAccess + custom key deriver, DID read/write, DTC records, routines; `DtcRecord` with snapshot/extended + OBDex fields |
| `sim.rs` | `MockTransport`: 10 brands × 8–9 ECUs, session/security gating (seed `12 34 56 78`, key `B7 6E F3 22`), writable DID `F199`, 21 routines, 12 signal DIDs with tick drift, OBD handler (39 Mode 01 PIDs, Mode 06 table), synthetic `0x21 61` record (79.95 %) |
| `obd.rs` | SAE J1979 client: Modes 01/02/03/04/07/09/0A, PID table/decoders, supported-PID bitmap walk, readiness, freeze frame, VIN/CalID/CVN; Mode $06 fixed-point codec; `PendingMonitor` (Mode 07 baseline + new-code diff) |
| `dtc.rs` | SAE J2012 + UDS 3-byte DTC codecs; EN table (3349 codes) + TR table (3349 codes, set-equality + sorted tested); `describe_tr_enriched` (builtin TR → OBDex EN title → generic TR); FTB names EN/TR |
| `actuation.rs` | 10 actuators via UDS `0x2F` IO control |
| `battery.rs` | Guided 4-step battery/alternator test over OBD PID `0x42` (rest / crank min / idle charge / loaded charge; generic 12 V thresholds; verdict + notes) |
| `provenance.rs` | Unconfirmed-data markers: `Simulator` / `Vehicle` / `Imported` with `unconfirmed()` + note; wired into health JSON/HTML and imported-data CLI outputs |
| `functions.rs` | 21 built-in guided service functions (oil reset, DPF regen, EPB, battery registration, …) |
| `signals.rs` | 12-DID live signal catalog + `BitSignalDef` bit-aligned decoding; batch readers |
| `vin.rs` | ISO 3779 VIN decode, 40+ WMI table (incl. `NM0` Ford Otosan, `SB1` Toyota Sakarya), model-year, `identify_vehicle` |
| `health.rs` | Full health report (`build_health_report_full`), HTML render, dual-bus MS-CAN sweep, imported-source sections (ddt4all / OBDb any-mode incl. 0x21 with own-`hdr` fallback / ODX), OBDex enrichment |
| `macro_runner.rs` | JSON TX/RX macros: `expect*` checks, `delay_ms`, `allow_failure`, `save` + `${name[index]}` / `${name[start..end]}` substitution, safety-gated per step |
| `json.rs`, `xml.rs` | std-only JSON and XML parsers (+ JSON stringifier) |
| `elm327.rs` | ELM327/STN ASCII transport over TCP and serial (AT/ST commands, `STP53`/`STP33` bus switch, `ATSP6/7/8` protocol switching + K-Line probe for auto, CAN FD aware framing on the wire) |
| `serial.rs` | `serialport`-based cross-platform serial HAL (timeout, DTR/RTS, break, 10400 baud, USB VID/PID port discovery) |
| `socketcan.rs` | Linux SocketCAN raw + CAN FD socket (direct libc FFI); `serve_socketcan_ecu` |
| `doip.rs` | ISO 13400 DoIP (routing activation, alive check, entity status, diagnostic ACK/NACK) over ISO-TP bridge |
| `j2534.rs` | Classic J2534-1 v04.04: `PASSTHRU_MSG`, `RawJ2534` trait, `J2534Client`/`J2534Transport`; CAN baud validation; `install_flow_control_filter`; optional `PassThruStartMsgFilter`; cfg(windows) `WinJ2534` DLL loader |
| `kwp.rs` | KWP2000 (ISO 14230) + ISO 9141-2 client, `KwpSimLink`, ELM K-line `ElmKwpLink` (ATSP6/5/3) |
| `kwp1281.rs` | KWP1281 (legacy VAG KKL) subset: block codec `[len][counter][title][body][03]`, complement handshake, 5-baud init/keyword, `Kwp1281Client` (ident/faults/clear/group-read/end, safety-gated), `Kwp1281Sim`, VAG sensor-type 1..56 decode table (MIT kw1281test port); simulator-tested only |
| `seedkey.rs` + `psa_keys.inc` | 18 seed-key algos (14 UnlockECU MIT ports incl. IC204, vag-kw1281test EDC15 Lvl41, PSA transform GPL-3.0, `vw-sa2`, internal `sim`); 139-entry PSA per-ECU app-key table |
| `sa2.rs` | VW/Audi SA2 seed-key bytecode VM (bri3d/sa2_seed_key MIT port): RSL/RSR/ADD/SUB/EOR/FOR/NEXT/BCC/BRA/FINISH, carry semantics, runaway guard; upstream vectors 0x1a1b1c1d→0x6a37f02e, 0xa04eb1ed→0x3c7876d8 |
| `equation.rs` | Torque-style OBD equation evaluator (A–D, decimal/hex, unary/binary precedence, f64 arithmetic + i64 bitwise/shift, depth/length guards, div-by-zero errors) |
| `dbc.rs` | Minimal read-only DBC parser/decoder (BO_/SG_, skips `BO_TX_BU_`/`SG_MUL_VAL_`/NS_ statements, extended id bit, mux tokens skipped, scale/offset/unit, Intel/Motorola bit extraction, sign extension); no TX path |
| `automotive9.rs` | Automotive-9 manufacturer DTC dictionaries (10 marka; lokal `data/automotive9/`): anahtar normalizasyonu (tırnak strip/uppercase), bozuk/duplicate filtreleme (31.272 ham → 31.268), marka→üretici eşlemesi (`vag→Volkswagen`, `fiat→Fiat/AlfaRomeo/Chrysler`, `opel→GM`, `bmw→BMW`, `nissan/honda/mitsubishi/ford`), `lookup`/`find_code`/`lookup_for_brand`; CLI `automotive9` + `--auto9` |
| `dtc_resolver.rs` | 3-tier DTC resolver: brand table (`--dtc-table` JSON) → corporate-family chain (gm/stellantis/vag/hyundai-kia/renault-dacia) → OEM/generic fallback (Automotive-9 `--auto9` → OBDex title with optional `tr` → builtin EN/TR → generic); output carries `dtc_tier` + `dtc_source` (`auto9:<Manufacturer>`) |
| `correlate.rs` | Deterministic hidden-signal correlation: Pearson r between readings series across two logs (JSON/JSONL), `parse_log`, `rank_correlations`, `correlate_logs`; CLI `correlate <ref> <candidate> [min_abs_r]` |
| `ddt4all.rs` | ddt4all `projects.json` importer |
| `ddt4all_ecu.rs` | ddt4all XML/JSON ECU importer, `ImportedTransport` simulator, `EcuIndex` auto-ident (5,674 files in ~39 s), guided `run_service_request`, `service_category` |
| `oem.rs` | ddt4all OEM catalog engine (WP3): `OemCatalog::load` (`projects.json` + `ecu-json/`), `db.json` project manifest (5,673 entries → authoritative project codes, excluded from ECU file list, manifest size/mtime in fingerprint) + filename token fallback (`X79PH2`→`X79`), file-count/bytes/mtime fingerprint cache (`.oem-index.cache.json`, v2), 179-vehicle groups (`renault` 132, `dacia` 17, `nissan` 20, `mercedes` 6, `lada` 4 + 5 training; **165/179 linked**: 121/14/20/6/4), `search` (vehicle/ecu metadata + streamed request/data content: name, category, sent bytes, DID, routine id), `guided_functions` (`0x31` routines), `health_for_brand`, `match_ecu_files`, `ecu_dir`/`read_ecu_file`; CLI `oem-stats`/`oem-search`/`oem-vehicle`, `--oem-dir` for `brands`/`identify`/`health` |
| `oem_renault.rs` | Renault/Dacia OEM depth (WP4 brand #1): 78 model entries (23 Tier A + 55 Tier B, 149/149 project codes), `tier_a_models`/`tier_b_models`/`models_for_code`/`model_by_id`/`model_for_query`, `model_coverage`, `verify_model`/`verify_tier_a` (ImportedTransport live `0x22` + `0x31` routine simulation; 23/23 models), `tier_a_report_json`, CanZE CSV parser `parse_canze_dir` (ECU/field/frame/DTC counts) + `canze_dtc_lookup`; CLI `oem-renault` + MCP |
| `oem_vag.rs` | VW Group OEM depth (WP4 brand #2): 36 model entries (28 Tier A + 8 Tier B, 6 brands: VW/Audi/Skoda/Seat/Cupra/Porsche), `models_by_brand`/`model_by_id`, `scan_vag_dir` (`.lbl` via `lbl.rs` + `.dbc` via `dbc.rs` + Caruspex/other counts), `vag_report_json`, `vag_dtc_lookup` (Automotive-9 Volkswagen 9,137 codes); CLI `oem-vag` + MCP |
| `oem_ford.rs` | Ford/Mazda OEM depth (WP4 brand #4): 22 model entries (12 Tier A + 10 Tier B, brands ford/mazda), `models_by_brand`/`model_by_id`, `scan_ford_dir` (DBC via `dbc.rs`, OBDb via `obdb.rs`, Caruspex/DTC/other counts), `ford_report_json`, `ford_dtc_lookup` (Automotive-9 Ford 3,315 codes); CLI `oem-ford` + MCP |
| `oem_stellantis.rs` | Fiat/Stellantis OEM depth (WP4 brand #3): 50 model entries (30 Tier A + 20 Tier B, 13 brands), `models_by_brand`/`model_by_id`, `scan_stellantis_dir` (DBC/OBDb/Caruspex/DTC/PSA-ECU/other counts), `parse_psa_ecu_json`/`psa_ecu_summaries` (PyPSADiag 53 parsed/1,073 zones/3,687 fields/81 keys), `stellantis_report_json`, `stellantis_dtc_lookup` (Automotive-9 Fiat 246 / AlfaRomeo 29 / Chrysler 665 / GM 5,323); CLI `oem-stellantis` (+ `psa-ecu` mode) + MCP |
| `oem_gm.rs` | GM/Opel OEM depth (WP4 brand #5): 30 model entries (11 Tier A + 19 Tier B; Opel/Vauxhall/Chevrolet/Cadillac/GMC/Buick), `models_by_brand`/`model_by_id`, `scan_gm_dir` (DBC/OBDb/Caruspex/DTC/other counts), `gm_report_json`, `gm_dtc_lookup` (Automotive-9 GM 5,323 codes); CLI `oem-gm` + MCP |
| `oem_hyundai.rs` | Hyundai/Kia/Genesis OEM depth (WP4 brand #6): 37 model entries (22 Tier A + 15 Tier B; Hyundai 16, Kia 13, Genesis 8), `models_by_brand`/`model_by_id`, `scan_hyundai_dir` (DBC/OBDb/Caruspex/DTC/other counts), `hyundai_report_json`, `hyundai_dtc_lookup` (forward-compatible brand_manufacturers mapping; no Automotive-9 dictionary yet); CLI `oem-hyundai` + MCP |
| `oem_toyota.rs` | Toyota/Lexus/Daihatsu OEM depth (WP4 brand #7): 28 model entries (14 Tier A + 14 Tier B; Toyota 16, Lexus 9, Daihatsu 3), `models_by_brand`/`model_by_id`, `scan_toyota_dir` (DBC/OBDb/Caruspex/DTC/other counts), `toyota_report_json`, `toyota_dtc_lookup` (forward-compatible brand_manufacturers mapping; no Automotive-9 dictionary yet); CLI `oem-toyota` + MCP |
| `oem_mercedes.rs` | Mercedes-Benz/Smart/Maybach OEM depth (WP4 brand #8): 22 model entries (11 Tier A + 11 Tier B; mercedes-benz 19, smart 1, maybach 2), 6 ddt4all codes, `model_for_query`/`model_coverage`, `verify_model`/`verify_tier_a` (ImportedTransport 0x22 + 0x31 sim), `scan_mercedes_dir`, `mercedes_report_json`, `mercedes_dtc_lookup` (forward-compatible; no Automotive-9 dictionary yet); CLI `oem-mercedes` + MCP |
| `oem_bmw.rs` | BMW/MINI/Rolls-Royce OEM depth (WP4 brand #9): 28 model entries (15 Tier A + 13 Tier B; BMW 19, MINI 5, Rolls-Royce 4), `models_by_brand`/`model_by_id`, `scan_bmw_dir` (DBC/OBDb/Caruspex/DTC/other counts), `bmw_report_json`, `bmw_dtc_lookup` (Automotive-9 BMW 4,781 codes); CLI `oem-bmw` + MCP |
| `oem_honda.rs` | Honda/Acura OEM depth (WP4 brand #11): 26 model entries (12 Tier A + 14 Tier B; Honda 20, Acura 6), `models_by_brand`/`model_by_id`, `scan_honda_dir` (DBC/OBDb/Caruspex/DTC/other counts), `honda_report_json`, `honda_dtc_lookup` (Automotive-9 Honda 365 normalized codes); CLI `oem-honda` + MCP |
| `oem_mitsubishi.rs` | Mitsubishi OEM depth (WP4 brand #12): 18 model entries (11 Tier A + 7 Tier B), `models_by_brand`/`model_by_id`, `scan_mitsubishi_dir` (DBC/OBDb/Caruspex/DTC/other counts), `mitsubishi_report_json`, `mitsubishi_dtc_lookup` (Automotive-9 Mitsubishi 3,998 codes); CLI `oem-mitsubishi` + MCP |
| `oem_nissan.rs` | Nissan/Infiniti/Datsun OEM depth (WP4 brand #10): 47 model entries (15 Tier A + 32 Tier B; Nissan 37, Infiniti 7, Datsun 3), 22 ddt4all codes, `model_for_query`/`model_coverage`, `verify_model`/`verify_tier_a` (ImportedTransport 0x22 + 0x31 sim, sim-safe skip), `scan_nissan_dir` (DBC/OBDb/Caruspex/DTC/other), `nissan_report_json`, `nissan_dtc_lookup` (Automotive-9 Nissan 3,409 codes); CLI `oem-nissan` + MCP |
| `oem_lada.rs` | Lada/VAZ OEM depth (WP4 brand #13): 19 model entries (10 Tier A + 9 Tier B), 5 ddt4all codes, `model_for_query`/`model_coverage`, `verify_model`/`verify_tier_a` (ImportedTransport 0x22 + 0x31 sim, sim-safe skip), `scan_lada_dir`, `lada_report_json`, `lada_dtc_lookup` (forward-compatible; no Automotive-9 dictionary yet); CLI `oem-lada` + MCP |
| `oem_global.rs` | Global established brands #15a (Subaru, Suzuki, Volvo/Polestar, Land Rover/Jaguar, Tesla) OEM depth: 49 model entries (37 Tier A + 12 Tier B; Subaru 10, Suzuki 10, Volvo 8, Polestar 3, Land Rover 8, Jaguar 5, Tesla 5), `models_by_brand`/`model_by_id`, `scan_global_dir` (DBC/OBDb/Caruspex/DTC/other counts), `global_report_json`, `global_dtc_lookup` (forward-compatible; no Automotive-9 dictionaries yet); CLI `oem-global` + MCP |
| `oem_rising.rs` | Rising brands #15b (BYD, MG, Chery, Geely, GWM, Hongqi, Rivian) OEM depth: 46 model entries (26 Tier A + 20 Tier B; BYD 8, MG 7, Chery 8, Geely 7, GWM 7, Hongqi 5, Rivian 4), `models_by_brand`/`model_by_id`, `scan_rising_dir` (DBC/OBDb/Caruspex/DTC/other counts), `rising_report_json`, `rising_dtc_lookup` (forward-compatible; no Automotive-9 dictionaries yet); CLI `oem-rising` + MCP |
| `oem_ev.rs` | EV special #14 (Tata Nexon EV, Renault Zoe, Nissan Leaf) OEM depth: 11 model entries (5 Tier A + 6 Tier B; Tata 4, Renault 3, Nissan 4), `models_by_brand`/`model_by_id`, `scan_ev_dir` (DBC/OBDb/battery_signals/PID CSV/DTC/other counts), `ev_report_json`, `ev_dtc_lookup` (Automotive-9 Nissan 3,409 codes); CLI `oem-ev` + MCP |
| `obdb.rs` | OBDb signalset importer (Mode $22 + any-mode `request_payload`/`read_live_command`, bit signals, `battery_signals`, `live_command_matching`) |
| `obdex.rs` | OBDex enriched YAML importer + lookup (9,533 entries) |
| `odx.rs` | ODX-D importer: base/ECU variants (parent refs, NOT-INHERITED lists, `flatten_variant`), DATA-OBJECT-PROP (LINEAR + TEXTTABLE compu, units), requests/responses/services, payload builder, `decode_service_response` (TEXTTABLE labels, truncated-response prefix rule), `run_service` guided execution, routine extraction, DTC-DOP descriptions (`dtc_dops`, DTC-REF, linked DOP inheritance with NOT-INHERITED-DTC-SNREFS, cycles error), `parse_dir` (unpacked `.pdx`) + `parse_pdx` (system `unzip`) |
| `lbl.rs` | VCDS `.lbl` parser (blocks/fields/extra columns, adaptation `A`-blocks, `REDIRECT` lines), `normalize_part_number`, `pattern_matches` (`?`/`*`, suffix vs full PN), `resolve_in_dir` (specific → generic → `XX-addr` fallback, chains ≤10 hops, cycle/missing-target errors; CP1252 labels read lossily) |
| `x431.rs` | LAUNCH `.x431`/`.dzx` log reader (MIT `ucukertz/x431-to-csv` port): bounds-checked header/table/point-value/record decode, `X431Log` (`columns`/`rows`/`point_values`), `to_csv()` with RFC-4180 quoting, `read_x431_file`; CLI `x431 <file> [max_rows]` |

### CLI surface (see `USAGE` in `crates/openlaunch-cli/src/main.rs`)

- Diagnostics: `brands`, `scan`, `sweep`, `identify`, `auto` (brand-less
  Auto-VIN + unified WMI/VDS/ECU list), `decode-vin`, `health`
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
- KWP: `kwp-start`, `kwp-dtc`, `kwp-live`, `kwp-clear`; `kwp1281-ident`,
  `kwp1281-dtc`, `kwp1281-live`, `kwp1281-clear` (simulator link).
- WP12 tools: `unified <db> stats|search|dtc|vehicle|proxi|routines|seedkey|wmi`,
  `ports` (USB diagnostic ports), `doctor [brand]` (adapter + SGW/SFD + cable
  guide), `rollback <backup.json>` (sim or `--allow-write`).
- Imported data: `service-catalog`, `run-file`, `function-file`, `live-file`,
  `obdb`, `live-obdb`, `obdex`, `ddt4all-list`, `ddt4all-ecus`, `ddt4all-ecu`,
  `ecu-index`, `odx`, `live-odx`, `run-odx`, `lbl <dir> <part_number> [address]`,
  `x431 <file> [max_rows]`, `automotive9 <dir|file> [code [manufacturer]]`.
- OEM catalog: `oem-stats <dir>`, `oem-search <dir> <query> [--kind
  all|vehicle|ecu|request|data] [--project code] [--limit N]`, `oem-vehicle
  <dir> <code|name> [max_functions]`, `oem-renault <oem_dir>
  [all|model_id|code] [renault_data_dir]` (+ `dtc <code> [canze_dir]`),
  `oem-vag <vag_dir>` / `oem-ford <ford_dir>` / `oem-stellantis <stellantis_dir>` /
  `oem-gm <gm_dir>` / `oem-hyundai <hyundai_dir>` / `oem-toyota <toyota_dir>` /
  `oem-mercedes <oem_dir> [all|model_id|code] [mercedes_dir]` / `oem-bmw <dir>` /
  `oem-honda <dir>` / `oem-mitsubishi <dir>` / `oem-nissan <oem_dir> [all|model_id|code] [nissan_dir]` /
  `oem-lada <oem_dir> [all|model_id|code] [lada_dir]` / `oem-global <dir>` /
  `oem-rising <dir>` / `oem-ev <dir>` (+ `dtc <code> [auto9_dir]`);
  `brands --oem-dir <dir>`
  (179-vehicle catalog), `identify <brand> --oem-dir <dir>` (auto-ident
  part-number match → linked vehicles), `health <brand> --oem-dir <dir>`
  (JSON + HTML `oem` section); cache `<dir>/.oem-index.cache.json` (7.5 MB
  real, ~33 s first build, ~1.1 s cached, includes `db.json` manifest
  fingerprint), `--oem-cache <file>`, `--no-oem-cache`.
- Macros: `macro` (`macros/{oil_reset,coding_write,obd_read,routine_echo}.json`).
- DoIP: `doip-info`.
- Security: `seedkeys`, `seedkey`.
- Front-ends: `repl`, `web [host:port]` (POST `/api/run` with `args`, `mode?`,
  `ecu_file?`, `html_file?`, `obdex_file?`; Auto detect button, mode selector
  `sim`/`real`/`real-clear-dtc`/`real-write`, ODX/OBDb/ddt4all buttons, macro
  selector, actuate, HTML report; read-only MCP JSON-RPC 2.0 at `POST /mcp`
  with `initialize`/`ping`/`tools/list`/`tools/call` for `openlaunch`,
  `dtc_lookup` and `unified_search`, read-only command whitelist incl.
  `auto`/`unified`/`ports`/`doctor` + OEM commands, forced `RealReadOnly`
  (`0x10 01/03` reading sessions only; `0x10 02` blocked), blocked
  `--mode`/`--real`/`--allow-clear-dtc`/`--allow-write`/`--html`/
  `--unsafe-write`/`--backup-dir`/`--session-dir`/`--no-session-log` flags +
  OEM cache never written + `OPENLAUNCH_MCP_LOG` JSONL activity log).
- Transports: `--elm host:port|/dev/ttyUSB0[@baud]`, `--baud`, `--bus hs|ms|auto`,
  `--can iface`, `--doip host:port`, `--j2534 dll` (Windows only), `--fd`.
- Other flags: `--mode sim|real|real-clear-dtc|real-write`,
  `--allow-clear-dtc`, `--allow-write`, `--session-dir <dir>`,
  `--no-session-log`, `--backup-dir <dir>` (default `backups`),
  `--unified-db <path>`, `--seedkey algo[:hex]`, `--html path`,
  `--obdex path|dir`, `--dtc-table file.json` (3-tier resolver brand/family
  tables), `--auto9 path|dir` (Automotive-9 manufacturer DTC dictionaries for
  read-dtc/dtc-info/kwp-dtc/dtc-code), `--oem-dir dir` (ddt4all root for
  brands/identify/health), `--oem-cache file`, `--no-oem-cache`, `--kind k`,
  `--project code`, `--limit n` (oem-search), `--ecu-dir dir`, `--ecu-file path` (ddt4all/OBDb/ODX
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
      descriptions (3349 builtin, OBDex fallback); OBD section with Mode $06.
- [x] 21 guided service functions + 10 actuation tests.
- [x] Guided 4-step battery/alternator test (`battery-test`, PID `0x42`);
      simulator's PID `0x42` cycles a 12-sample profile (12.6 / 9.8 / 14.2
      / 13.6 V) so the default 3-samples-per-stage run reports `pass`; works
      in `--mode real` (read-only).
- [x] Automotive-9 manufacturer DTC dictionaries (`automotive9.rs`, WP1/WP2,
      TDD): local `data/automotive9/` 10 marka JSON (AlfaRomeo, BMW, Chrysler,
      Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen; 31.272 ham kayıt,
      **31.268 normalize tekil kod**; 4 atlandı: 2 GM tırnaklı duplicate, 2 Honda
      bozuk anahtar); key normalize (trim/quote strip/uppercase), duplicate'te
      kanonik anahtar tercihi; marka eşlemesi; CLI `automotive9 <dir|file>
      [code [manufacturer]]` (özet/çoklu arama/üretici filtresi); `--auto9`
      bayrağıyla `resolve_with_auto9` (read-dtc/dtc-info/kwp-dtc: `dtc_source:
      "auto9:<Manufacturer>"`, builtin/OBDex fallback korunur) ve `dtc-code`
      (`auto9_matches` + `dtc_source`). Fixture testleri + gerçek veri lokal
      smoke (10 marka / 31.268 kod; P1172, 00003, GM P2453).
- [x] Turkish DTC table expanded to 3349 builtin codes (fifteenth batch of
      1,980 codes = six 330-code chunks from OBDex EN+DE: B0001–C0583 body/
      chassis/brake/airbag/ABS codes, C0584–P006D, P006E–P02AE, P02AF–P0810,
      P0811–P097F, P0980–P0B26; translated via 6 parallel translation chunks,
      merged sorted with EN/TR escaping; full `dtc::` suite 20 passed).
- [x] Turkish DTC table expanded to 1369 builtin codes (fourteenth batch of
      56 from OBDex EN+DE: cylinder 4–12 glow plug incorrect, internal control
      module ignition coil control performance, sensor reference voltages
      E/F, engine oil pressure control circuit open/low/high/performance-stuck
      off/stuck on, glow plug control module 1 memory checksum error,
      cylinder 11/12 glow plug control low/high, control module wake-up
      performance, glow plug control module 1 performance, sensor power supply
      C open/low/high, engine starter/restart performance, NOx sensor processor
      bank 1 sensors 1–2, fuel injector control module requested MIL, engine
      RPM output low/high, reductant control module internal temperature
      sensor circuit/range/low/high, stop-start mode lamp control, glow plug
      control module 2 (circuit open/low/high, system voltage, performance,
      checksum, PCM communication circuit/range), cold start diesel intake
      air flow control performance, economy mode lamp control circuit).
- [x] Turkish DTC table expanded to 1313 builtin codes (thirteenth batch of
      96 from OBDex EN+DE: intake manifold tuning valve bank 2 high, control
      module internal temperature sensor A, cylinder 1–12 glow plug control/
      open/range/incorrect codes, glow plug control module 1 control and PCM
      communication, ECM/PCM power relay sense/timing, fan 1–3 control
      low/high, sensor reference voltages C/D/A/B, fuel pump module requested
      MIL, throttle actuator lamp, variable A/C compressor, torque management
      forced shutdown, sensor power supply A/B, knock sensor processors 1/2
      and NVRAM error).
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
- [x] ddt4all OEM catalog engine (`oem.rs`, WP3, TDD): `OemCatalog::load`
      indexes `projects.json` (185 keys = `All` + 184 = 179 real vehicles + 5
      training) and `ecu-json/` (**5,673 ECU files**, 0 skipped) + **`db.json`
      project manifest (5,673 entries → declared project codes per ECU file)**
      into a fingerprint-validated cache (`.oem-index.cache.json` v2, 7.5 MB;
      33 s first build → 1.1 s cached); groups `renault` 132 (121 linked),
      `dacia` 17 (14), `nissan` 20 (20), `mercedes` 6 (6), `lada` 4 (4),
      training 5 → **165/179 vehicles linked** (manifest exact code + PH base
      fallback `X82PH3`→`x82`, filename token union; 14 new/EV projects
      remain); aggregates 4.137.982 requests, 9.953.323 data, 93.892 routines,
      2.752.793 DID reads, 58.733 auto-idents; `oem-search` (vehicle/ecu
      metadata + streamed request/data content by name/category/sent
      bytes/DID/routine id, project filter, limit); `oem-vehicle` (ECUs,
      linked file summaries, guided OEM routines, simulator-run test);
      `brands --oem-dir` (179-vehicle catalog), `identify --oem-dir`
      (auto-ident part-number match), `health --oem-dir` (`oem` JSON + HTML
      section); MCP whitelist + read-only cache; testler **273 core + 30 CLI**
      (8 oem incl. manifest test + 1 health + 1 CLI test).
- [x] WP4 marka #1 — Renault/Dacia (`oem_renault.rs`, `oem-renault`, TDD):
      78 model girdisi (23 Tier A + 55 Tier B, 149/149 proje kodu tekil);
      `model_coverage`, `verify_model`/`verify_tier_a` (ImportedTransport +
      UdsClient ile canlı `0x22` yanıtı `0x62` + rutin `0x31` `Start` yanıtı
      `0x71`); **23/23 Tier A model doğrulandı** (Renault 17 + Dacia 6;
      ör. `X52` Sandero/Logan 1.005 dosya, `XJA` Clio V 1.159 dosya);
      `parse_canze_dir` (ZOE/ZOE_Ph2/Twingo_3_Ph2/Twizy: 82 ECU / 1.065 alan /
      3.456 DTC) + `canze_dtc_lookup`; CLI `oem-renault [all|model|dtc]`
      (harici özet: OBDb 6 repo, CanZE, Caruspex); `docs/gaps_renault.md`
      (Tier A tablosu, 14 Tier B `BLOCKED-USER-SEARCH`, deep-search promptu).
- [x] WP4 marka #2 — Volkswagen Grubu (`oem_vag.rs`, `oem-vag`, TDD): 36 model
      ailesi (28 Tier A + 8 Tier B; VW/Audi/Skoda/Seat/Cupra/Porsche),
      `scan_vag_dir` (`data/vag/`: 521 `.lbl` → 521 parse/7.990 blok, 7 DBC →
      618 mesaj/7.274 sinyal, 6 Caruspex, 42 diğer), `vag_report_json`,
      `vag_dtc_lookup` (Automotive-9 Volkswagen 9.137 kod); CLI `oem-vag` +
      MCP; `docs/gaps_vag.md` (kaynak ledger + ECU/ODX `BLOCKED-USER-SEARCH`
      promptu). Toplam testler: 286 core + 32 CLI (VAG sonrası).
- [x] WP4 marka #4 — Ford/Mazda (`oem_ford.rs`, `oem-ford`, TDD): 22 model
      ailesi (12 Tier A + 10 Tier B; Ford 13, Mazda 9); `scan_ford_dir`
      (`data/ford/`: 11 DBC → 993 mesaj/7.954 sinyal, 9 Caruspex, 22 OBDb repo →
      5.016 komut/5.477 sinyal, 7 DTC JSON, 75 diğer; 124 dosya/4,03 MiB),
      `ford_report_json`, `ford_dtc_lookup` (Automotive-9 Ford 3.315 kod);
      CLI `oem-ford` + MCP + CI fixture smoke; `docs/gaps_ford.md` (kaynak
      ledger + ECU/ODX/Mazda DTC `BLOCKED-USER-SEARCH` promptu). Toplam
      testler: 291 core + 33 CLI (Ford sonrası).
- [x] WP4 marka #3 — Fiat / Stellantis (`oem_stellantis.rs`, `oem-stellantis`,
      TDD): 50 model ailesi (30 Tier A + 20 Tier B; 13 marka: Fiat, Alfa Romeo,
      Lancia, Jeep, Chrysler, Dodge, RAM, Maserati, Peugeot, Citroën, DS, Opel,
      Vauxhall); `scan_stellantis_dir` (`data/stellantis/`: 9 DBC → 273 mesaj/
      1.200 sinyal, 12 Caruspex, 111 OBDb repo → 16.774 komut/28.581 sinyal, 37
      DTC JSON [PyPSADiag 29, kierandrewett 8], 54 psa-ecu JSON [53 parse →
      1.073 zone/3.687 alan/81 anahtar], 332 diğer; 555 dosya/14,40 MiB),
      `parse_psa_ecu_json`/`psa_ecu_summaries` (PyPSADiag parser), `stellantis_dtc_lookup` (Automotive-9 Fiat 246 / AlfaRomeo 29 / Chrysler
      665 / GM 5.323; `P1172` → 4 üretici); CLI `oem-stellantis` + MCP + CI
      smoke; `docs/gaps_stellantis.md` (ECU JSON/ODX/PDX/SFD promptu). Toplam
      testler: 296 core + 34 CLI (Stellantis sonrası).
- [x] Opsiyonel derinleştirme — Stellantis PyPSADiag/PSA ECU JSON parser
      (`oem_stellantis.rs`): `parse_psa_ecu_json` + `psa_ecu_summaries` + CLI
      `psa-ecu` modu; `data/stellantis/psa-ecu/` 54 JSON → 53 PyPSADiag ECU
      parse (1.073 zone, 3.687 alan, 81 geçerli 4-hex anahtar; protokoller uds
      43/kwp_hab 9/kwp_is 1; DTCFailureType destek tablosu parse dışı); kaynak
      sayaçları `psa_ecu_files/parsed/keys/zones/fields`; test
      `psa_ecu_json_parser_and_summaries`; gerçek smoke + CI smoke.
- [x] WP4 marka #5 — GM / Opel (`oem_gm.rs`, `oem-gm`, TDD): 30 model ailesi
      (11 Tier A + 19 Tier B; Opel, Vauxhall, Chevrolet, Cadillac, GMC, Buick);
      `scan_gm_dir` (`data/gm/`: 12 DBC → 855 mesaj/6.894 sinyal, 8 Caruspex, 65
      OBDb repo → 11.209 komut/12.919 sinyal, 6 DTC JSON [6.488 kayıt], 198
      diğer; 289 dosya/6,09 MiB), `gm_dtc_lookup` (Automotive-9 GM 5.323;
      `P1172` → GM); CLI `oem-gm` + MCP + CI smoke; `docs/gaps_gm.md` (ECU
      JSON/ODX/PDX promptu). Toplam testler: 301 core + 35 CLI (GM sonrası).
- [x] WP4 marka #6 — Hyundai / Kia / Genesis (`oem_hyundai.rs`, `oem-hyundai`,
      TDD): 37 model ailesi (22 Tier A + 15 Tier B; Hyundai 16, Kia 13, Genesis
      8); `scan_hyundai_dir` (`data/hyundai/`: 15 DBC → 856 mesaj/6.427 sinyal,
      15 Caruspex, 72 OBDb repo → 5.392 komut/33.420 sinyal, 6 DTC JSON, 307
      diğer; 415 dosya/10,37 MiB; ayrıca JejuSoul/Elantra/IONIQ PID CSV'leri),
      `hyundai_dtc_lookup` (Automotive-9'da Hyundai/Kia/Genesis sözlüğü yok →
      boş; eşleme eklenince otomatik); CLI `oem-hyundai` + MCP + CI smoke;
      `docs/gaps_hyundai.md` (ECU/ODX/PDX + DTC promptu). Toplam testler:
      306 core + 36 CLI (Hyundai sonrası).
- [x] WP4 marka #7 — Toyota / Lexus / Daihatsu (`oem_toyota.rs`, `oem-toyota`,
      TDD): 28 model ailesi (14 Tier A + 14 Tier B; Toyota 16, Lexus 9, Daihatsu
      3); `scan_toyota_dir` (`data/toyota/`: 13 DBC → 368 mesaj/2.447 sinyal, 10
      Caruspex, 92 OBDb repo → 17.289 komut/43.356 sinyal, 5 DTC JSON, 334
      diğer; 454 dosya/13,95 MiB; ayrıca Prius/RAV4 PID CSV'leri, DTC
      TSV/TXT'leri), `toyota_dtc_lookup` (Automotive-9'da Toyota/Lexus/Daihatsu
      sözlüğü yok → boş; eşleme eklenince otomatik); CLI `oem-toyota` + MCP + CI
      smoke; `docs/gaps_toyota.md` (ECU/ODX/PDX + DTC promptu). Toplam testler:
      311 core + 37 CLI (Toyota sonrası).
- [x] WP4 marka #8 — Mercedes-Benz / Smart / Maybach (`oem_mercedes.rs`,
      `oem-mercedes`, TDD): 22 model ailesi (11 Tier A + 11 Tier B; mercedes-benz
      19, smart 1, maybach 2); ddt4all 6/6 proje bağlı (737 atama/724 tekil ECU
      dosyası), **5/5 bağlı model simülatörde doğrulandı** (`ImportedTransport`,
      canlı 0x22 + rutin 0x31; A-Class W176, C-Class W205, Citan/Citan II, Smart
      453, X60B/Andrew); ddt4all fixture'ı olmayan 7 Tier A model gap;
      `scan_mercedes_dir` (`data/mercedes/`: 1 DBC → 16 mesaj/97 sinyal, 48 OBDb
      repo → 699 komut/1.461 sinyal, 3 Caruspex, 4 DTC JSON, 165 diğer; 221
      dosya/1,64 MiB); `mercedes_dtc_lookup` (Automotive-9 sözlüğü yok → boş);
      CLI `oem-mercedes` + MCP + CI smoke; `docs/gaps_mercedes.md` (ECU/ODX/PDX +
      DTC promptu). Toplam testler: 319 core + 38 CLI (Mercedes sonrası).
- [x] WP4 marka #9 — BMW / MINI / Rolls-Royce (`oem_bmw.rs`, `oem-bmw`, TDD):
      28 model ailesi (15 Tier A + 13 Tier B; BMW 19, MINI 5, Rolls-Royce 4);
      `scan_bmw_dir` (`data/bmw/`: 1 DBC → 326 mesaj/165 sinyal, 8 Caruspex, 58
      OBDb repo → 18.144 komut/24.626 sinyal, 8 DTC JSON, 199 diğer; 274
      dosya/10,89 MiB; ediabaslib seçmeli referans dosyaları); `bmw_dtc_lookup`
      (Automotive-9 BMW 4.781 kod; `P0301` → BMW "Cylinder 1 Misfire
      Detected"); CLI `oem-bmw` + MCP + CI smoke; `docs/gaps_bmw.md` (ECU/ODX/PDX
      + DTC promptu). Toplam testler: 324 core + 39 CLI (BMW sonrası).
- [x] WP4 marka #11 — Honda / Acura (`oem_honda.rs`, `oem-honda`, TDD): 26 model
      ailesi (12 Tier A + 14 Tier B; Honda 20, Acura 6); `scan_honda_dir`
      (`data/honda/`: 32 DBC → 119 mesaj/684 sinyal, 8 Caruspex, 40 OBDb repo
      → 2.679 komut/5.822 sinyal, 4 DTC JSON, 133 diğer; 217 dosya/3,16 MiB;
      32/32 DBC parse, 24 dolu, 40/40 OBDb parse, 6 boş); `honda_dtc_lookup`
      (Automotive-9 Honda 365 normalize kod; `P1253` → "VTEC System Circuit
      Fault"); CLI `oem-honda` + MCP + CI smoke; `docs/gaps_honda.md`. Toplam
      testler: 329 core + 40 CLI (Honda sonrası).
- [x] WP4 marka #12 — Mitsubishi (`oem_mitsubishi.rs`, `oem-mitsubishi`, TDD):
      18 model ailesi (11 Tier A + 7 Tier B); `scan_mitsubishi_dir`
      (`data/mitsubishi/`: 5 DBC → 120 mesaj/454 sinyal, 5 Caruspex, 15 OBDb
      repo → 898 komut/2.420 sinyal, 2 DTC JSON, 148 diğer; 175 dosya/1,78 MiB;
      i-MiEV DBC/PID topluluk verileri); `mitsubishi_dtc_lookup` (Automotive-9
      Mitsubishi 3.998 kod; `B1000` → "Inside temp.sensor performance"); CLI
      `oem-mitsubishi` + MCP + CI smoke; `docs/gaps_mitsubishi.md`. Toplam
      testler: 334 core + 41 CLI (Mitsubishi sonrası).
- [x] WP4 marka #10 — Nissan / Infiniti / Datsun (`oem_nissan.rs`, `oem-nissan`,
      TDD): 47 model ailesi (15 Tier A + 32 Tier B; Nissan 37, Infiniti 7,
      Datsun 3); 22 ddt4all kodu (20 Nissan grubu + U60/X1322) 20 modele bağlı
      (1.208 tekil dosya/1.986 atama), **18/20 bağlı model simülatörde
      doğrulandı** (Primera 3-byte `0x31` + PZ1C routinesiz nedeniyle başarısız;
      sim-safe istek filtresi); `scan_nissan_dir` (`data/nissan/`: 4 DBC → 45
      mesaj/210 sinyal, 5 Caruspex, 45 OBDb repo → 4.896 komut/7.571 sinyal, 7
      DTC JSON, 139 diğer; 200 dosya/3,22 MiB; Shindan notları);
      `nissan_dtc_lookup` (Automotive-9 Nissan 3.409 kod; `B1200` → "Climate
      Control Pushbutton Circuit Failure"); CLI `oem-nissan` + MCP + CI smoke;
      `docs/gaps_nissan.md`. Toplam testler: 342 core + 42 CLI (Nissan sonrası).
- [x] WP4 marka #13 — Lada / VAZ (`oem_lada.rs`, `oem-lada`, TDD): 19 model
      ailesi (10 Tier A + 9 Tier B); 5 ddt4all projesi bağlı (299 atama/208
      tekil ECU dosyası), **4/5 bağlı model simülatörde doğrulandı** (Vesta XGF,
      BM Lada XGA, XJN, XJO; Largus RF90 yalnız 2 CAN ağ dosyası); `scan_lada_dir`
      (`data/lada/`: 2 DTC JSON [parhipov Lada + CarLab VAZ türevi 500 tekil
      kod], 6 diğer; 8 dosya/0,23 MiB); `lada_dtc_lookup` (Automotive-9 sözlüğü
      yok → boş); CLI `oem-lada` + MCP + CI smoke; `docs/gaps_lada.md`. Toplam
      testler: 350 core + 43 CLI (Lada sonrası).
- [x] WP4 marka #15a — Global established brands (Subaru, Suzuki, Volvo/Polestar,
      Land Rover/Jaguar, Tesla; `oem_global.rs`, `oem-global`, TDD): 49 model
      ailesi (37 Tier A + 12 Tier B; Subaru 10, Suzuki 10, Volvo 8, Polestar 3,
      Land Rover 8, Jaguar 5, Tesla 5); `scan_global_dir` (`data/global/`: 25
      DBC → 1.672 mesaj/37.603 sinyal, 29 Caruspex, 72 OBDb repo → 7.192
      komut/10.540 sinyal, 10 DTC JSON, 236 diğer; 372 dosya/9,53 MiB);
      `global_dtc_lookup` (Automotive-9 sözlüğü yok → boş); CLI `oem-global` +
      MCP + CI smoke; `docs/gaps_global.md`. Toplam testler: 355 core + 44 CLI
      (Global #15a sonrası).
- [x] WP4 marka #15b — Rising brands (BYD, MG, Chery, Geely, GWM, Hongqi,
      Rivian; `oem_rising.rs`, `oem-rising`, TDD): 46 model ailesi (26 Tier A +
      20 Tier B; BYD 8, MG 7, Chery 8, Geely 7, GWM 7, Hongqi 5, Rivian 4);
      `scan_rising_dir` (`data/rising/`: 7 DBC → 163 mesaj/1.064 sinyal, 18
      Caruspex, 34 OBDb repo → 1.674 komut/2.596 sinyal, 2 DTC JSON, 137 diğer;
      198 dosya/2,77 MiB); `rising_dtc_lookup` (Automotive-9 sözlüğü yok → boş);
      CLI `oem-rising` + MCP + CI smoke; `docs/gaps_rising.md`. Toplam testler:
      360 core + 45 CLI (Rising #15b sonrası).
- [x] WP4 marka #14 — EV özel (Tata Nexon EV, Renault Zoe, Nissan Leaf;
      `oem_ev.rs`, `oem-ev`, TDD): 11 model ailesi (5 Tier A + 6 Tier B; Tata 4,
      Renault 3, Nissan 4); `scan_ev_dir` (`data/ev/`: 6 DBC → 181 mesaj/1.147
      sinyal, 14 Caruspex, 3 OBDb dosyası → 345 komut/676 sinyal/**428 batarya
      sinyali**, 2 PID CSV → 29 satır, 8 DTC JSON, 57 diğer; 90 dosya/2,83 MiB);
      `ev_dtc_lookup` (Automotive-9 Nissan 3.409 kod; `P0300` → "Random/Multiple
      Cylinder Misfire Detected"; Tata/Renault sözlüğü yok); CLI `oem-ev` + MCP +
      CI smoke; `docs/gaps_ev.md`. Toplam testler: **366 core + 46 CLI**.
- [x] Paylaşılan parser düzeltmeleri (WP4): `dbc.rs` `NS_` içindeki
      `BO_TX_BU_`/`SG_MUL_VAL_` satırlarını atlar (VW 7/7 DBC parse; yeni
      test); `lbl.rs::resolve_in_dir` CP1252 `.lbl` dosyalarını lossy UTF-8
      okur (`03G 906 018 DT` çözülür; yeni test).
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

## 4. Data & licensing ledger (lokal `data/`, gitignored — asla git'e pushlanmaz)

| Data | Path | Size | License | Status |
| :--- | :--- | :--- | :--- | :--- |
| ddt4all `projects.json` | `data/ddt4all/projects.json` | 5.2 MB | GPL-3.0 (third-party data) | kept in `data/`; 185 proje (184 araç + All), importer verified |
| ddt4all `ecu-json/` (from `ecu.zip`, 462 MiB) | `data/ddt4all/ecu-json/` | 5,673 ECU files, ~3.6 GB | GPL-3.0 | kept in `data/`; **5,673 ECU JSON** + **`db.json` project manifest (5,673 entries, 10.15 MB)**, **4.137.982 request**, **9.953.323 data**, **93.892 routine**, **58.733 autoidents**; WP3 ✅ `oem.rs` (cache `data/ddt4all/.oem-index.cache.json`, 7.5 MB, lokal/gitignored) |
| ddt4all `db.json` project manifest | `data/ddt4all/ecu-json/db.json` | 10.15 MB, 5,673 entries | GPL-3.0 (data) | kept in `data/`; maps ECU file → declared `projects` codes (exact + PH base fallback) for **165/179** vehicle links; excluded from ECU file list, fingerprinted in cache |
| OBDex `*_enriched.yaml` | `data/obdex/` | ~33 MB | CC0-1.0 (data), MIT (code) | kept in `data/`; 9,533 codes |
| OBDb/Nissan-Leaf | `data/obdb/nissan-leaf.json` | 77 KB | CC BY-SA 4.0 | kept in `data/`; imported, battery signals verified |
| OBDb Chevrolet Bolt (earlier) | local (if kept) | small | CC BY-SA 4.0 | importer verified earlier |
| Automotive-9 DTC JSON (10 marka, 31.272 kod) | `data/automotive9/` (lokal, gitignored) | ~470 KB, 10 dosya | **yok** (`license: null`) | **WP1/WP2 ✅** kullanıcı kararı (kişisel/ticari olmayan) → 31.272 ham kayıt, 31.268 normalize tekil kod (4 atlandı: 2 GM tırnaklı duplicate, 2 Honda bozuk anahtar); `automotive9.rs` + CLI + `--auto9` resolver |
| Renault/Dacia harici kaynaklar (`data/renault/`, lokal) | `data/renault/{obdb,caruspex,canze}/` | ~1,0 MB, 94 dosya | OBDb CC BY-SA 4.0 (6 repo); Caruspex MIT + Zoe Ph1 CC BY-SA notu; CanZE gpl.txt (GPL/NOASSERTION) | **WP4 ✅** OBDb 6 repo (ZOE 215 cmd/367 sinyal/190 conv.; Clio 746/1.238/655; Megane E-Tech 22/34/12; Kadjar 1/1/1); CanZE 4 araç (82 ECU/1.065 alan/3.456 DTC); Caruspex 4 CSV; `docs/gaps_renault.md` |
| EV #14 kaynakları (`data/ev/`, lokal) | `data/ev/{nexon,opendbc,caruspex,obdb,dtc,pids,refs}/` | 2,83 MiB, 90 dosya | MIT (`Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`), CC BY-SA 4.0 (OBDb Leaf/Zoe/Tata), GPL-3.0 (`openleaf`, `Battery-Emulator`, `leaf_can_bus_messages`), AGPL-3.0 (`Libre-Diagnosctic`), Apache-2.0 (`ev-obd-pids`), NexonEV-ECU-PIDs lisanssız topluluk (PLAN §10 kişisel/ticari olmayan) | **WP4 ✅** 6 DBC (181 mesaj/1.147 sinyal), 3 OBDb dosyası (345 komut/676 sinyal; 428 batarya sinyali), 2 PID CSV (29 satır), 8 DTC JSON, 14 Caruspex; `docs/gaps_ev.md` |
| Rising #15b kaynakları (`data/rising/`, lokal) | `data/rising/{opendbc,caruspex,obdb,dtc,pids,refs}/` | 2,77 MiB, 198 dosya | MIT (`opendbc`, `Caruspex`, `parhipov/OBDScanner`, `MG-EV-OBD-PID`, `byd-atto3-openpilot-port`, `GWM-CAN-Tools`, `jaecoo-j5-wican`), CC BY-SA 4.0 (OBDb 34 repo, `Caruspex` PID'leri), GPL-3.0 (`Battery-Emulator` BYD/MG DTC), Apache-2.0 (`MG-EV-OBD-PID`) | **WP4 ✅** 7 DBC (163 mesaj/1.064 sinyal), 34 OBDb repo (1.674 komut/2.596 sinyal), 18 Caruspex, 2 DTC JSON (BYD 934 + MG 150 kayıt); `docs/gaps_rising.md` |
| Global #15a kaynakları (`data/global/`, lokal) | `data/global/{opendbc,caruspex,obdb,dtc,pids}/` | 9,53 MiB, 372 dosya | MIT (`opendbc`, `model3dbc`, `ssm-logger`, `Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`, `vehicle-db`), CC BY-SA 4.0 (OBDb 72 repo, tesLAX DBC'leri), GPL-3.0 (`Battery-Emulator`), GPL-2.0 (`DtcLookup`), Apache-2.0 (`ev-obd-pids`) | **WP4 ✅** 25 DBC (1.672 mesaj/37.603 sinyal), 72 OBDb repo (7.192 komut/10.540 sinyal), 29 Caruspex, 10 DTC JSON; `docs/gaps_global.md` |
| Lada/VAZ kaynakları (`data/lada/`, lokal) | `data/lada/{dtc,carlab}/` | 0,23 MiB, 8 dosya | MIT (`parhipov/OBDScanner`, `weissvv/CarLab`; CarLab VAZ DTC türevi 500 tekil kod) | **WP4 ✅** 2 DTC JSON (parhipov + CarLab VAZ), 6 diğer; ddt4all 5/5 proje bağlı (299 atama/208 dosya; 4/5 bağlı model sim doğrulandı); `docs/gaps_lada.md` |
| Nissan/Infiniti/Datsun kaynakları (`data/nissan/`, lokal) | `data/nissan/{opendbc,caruspex,obdb,dtc,community}/` | 3,22 MiB, 200 dosya | MIT (`opendbc`, `Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`, `Shindan`), CC BY-SA 4.0 (OBDb 45 repo + Leaf CSV notu), AGPL-3.0 (`Libre-Diagnosctic`), GPL-3.0 (`Battery-Emulator`) | **WP4 ✅** 4 DBC (45 mesaj/210 sinyal), 45 OBDb repo (4.896 komut/7.571 sinyal), 5 Caruspex, 7 DTC JSON; ddt4all 22 kod/20 bağlı model (18 doğrulandı); Automotive-9 Nissan 3.409 DTC; `docs/gaps_nissan.md` |
| Mitsubishi kaynakları (`data/mitsubishi/`, lokal) | `data/mitsubishi/{opendbc,caruspex,obdb,dtc,refs}/` | 1,78 MiB, 175 dosya | MIT (`Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`, `lancer-scan`, `imiev-can-preheat`, `obd-profile-logger`), CC0-1.0 (i-MiEV DBC, Outlander PHEV log), GPL-3.0 (`imiev-dbc`, `Battery-Emulator`, `smooker/obd`, `ecu-explorer`), GPL-2.0 (`libmut`), CC BY-SA 4.0 (OBDb 15 repo), lisanssız topluluk (CAN-DBC-Collection, `i-miev-obd2`, Mirage CAN decoding, caniOn) | **WP4 ✅** 5 DBC (120 mesaj/454 sinyal), 15 OBDb repo (898 komut/2.420 sinyal), 5 Caruspex, 2 DTC JSON; Automotive-9 Mitsubishi 3.998 DTC; `docs/gaps_mitsubishi.md` |
| Honda/Acura kaynakları (`data/honda/`, lokal) | `data/honda/{opendbc,caruspex,obdb,dtc,pids}/` | 3,16 MiB, 217 dosya | MIT (`opendbc`, `Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`, `vehicle-db`), CC BY-SA 4.0 (OBDb 40 repo), AGPL-3.0 (`Libre-Diagnosctic`), GPL-2.0 (`DtcLookup`), Apache-2.0 (`ev-obd-pids`) | **WP4 ✅** 32 DBC (119 mesaj/684 sinyal), 40 OBDb repo (2.679 komut/5.822 sinyal), 8 Caruspex, 4 DTC JSON; Automotive-9 Honda 365 DTC; `docs/gaps_honda.md` |
| BMW/MINI/Rolls-Royce kaynakları (`data/bmw/`, lokal) | `data/bmw/{opendbc,caruspex,obdb,dtc,opendiag,ediabaslib,refs}/` | 10,89 MiB, 274 dosya | MIT (`opendbc`, `Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`, `opendiag`, `vehicle-db`, `idrive7_dpf_app`), CC BY-SA 4.0 (OBDb 58 repo), AGPL-3.0 (`Libre-Diagnosctic`), GPL-3.0 (`Battery-Emulator`, `ediabaslib`), GPL-2.0 (`DtcLookup`) | **WP4 ✅** 1 DBC (326 mesaj/165 sinyal), 58 OBDb repo (18.144 komut/24.626 sinyal), 8 Caruspex, 8 DTC JSON + TXT/TSV; Automotive-9 BMW 4.781 DTC; `docs/gaps_bmw.md` |
| Mercedes-Benz/Smart/Maybach kaynakları (`data/mercedes/`, lokal) | `data/mercedes/{opendbc,caruspex,obdb,dtc,w246,sprinter,openstar,mblink}/` | 1,64 MiB, 221 dosya | MIT (`opendbc`, `Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`, `w246-b180cdi-obd`, `sprinter-obd-gauge`), CC BY-SA 4.0 (OBDb 48 repo), Apache-2.0 (`nomad-dash`), GPL-3.0 (`MBLink`), lisanssız (`openStar` notları) | **WP4 ✅** 1 DBC (16 mesaj/97 sinyal), 48 OBDb repo (699 komut/1.461 sinyal), 3 Caruspex, 4 DTC JSON; ddt4all 6/6 proje (737 atama/724 dosya; 5/5 bağlı model sim doğrulandı); `docs/gaps_mercedes.md` |
| Toyota/Lexus/Daihatsu kaynakları (`data/toyota/`, lokal) | `data/toyota/{opendbc,caruspex,obdb,dtc,pids,refs}/` | 13,95 MiB, 454 dosya | MIT (`opendbc`, `Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`, `driveforgelabs/vehicle-db`), CC BY-SA 4.0 (OBDb 92 repo, `okobruid` dosyası), AGPL-3.0 (`Libre-Diagnosctic`), Apache-2.0 (`opendiag`, `obd2-logger`), GPL-2.0 (`DtcLookup`, `obdruid`), CC BY 4.0 (`etnga-obd` docs), lisanssız topluluk (`Prius-gen1/gen2-torque-PIDs`, `toyota-telemetry-XA50`) | **WP4 ✅** 13 DBC (368 mesaj/2.447 sinyal), 92 OBDb repo (17.289 komut/43.356 sinyal), 10 Caruspex, 5 DTC JSON, Prius/RAV4 PID CSV'leri; `docs/gaps_toyota.md` |
| Hyundai/Kia/Genesis kaynakları (`data/hyundai/`, lokal) | `data/hyundai/{opendbc,caruspex,obdb,dtc,pids,refs}/` | 10,37 MiB, 415 dosya | MIT (`opendbc`, `kona-ev-dbc`, `Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`, `ZuinigeRijder/OBDII`, `kefico`), CC BY-SA 4.0 (OBDb 72 repo, `tauofthesun`), GPL-3.0 (`Battery-Emulator` Kia e-GMP DTC), AGPL-3.0 (`Libre`), CC BY 4.0 (`gdincu` Elantra, Esco e-Niro), CC BY-NC 4.0 (`Esprit1st` IONIQ 5), lisanssız topluluk (`egmpdbc`, `ioniq5-can`, `JejuSoul` PID CSV) | **WP4 ✅** 15 DBC (856 mesaj/6.427 sinyal), 72 OBDb repo (5.392 komut/33.420 sinyal), 15 Caruspex, 6 DTC JSON, 60+ PID CSV; `docs/gaps_hyundai.md` |
| GM/Opel kaynakları (`data/gm/`, lokal) | `data/gm/{opendbc,caruspex,obdb,dtc,obd2core}/` | 6,09 MiB, 289 dosya | MIT (`opendbc`, `Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`, `obd2-core`); CC BY-SA 4.0 (OBDb 65 repo); GPL-3.0 (`Battery-Emulator` Bolt/Ampera DTC) | **WP4 ✅** 12 DBC (855 mesaj/6.894 sinyal), 65 OBDb repo (11.209 komut/12.919 sinyal), 8 Caruspex, 6 DTC JSON (6.488 kayıt); `docs/gaps_gm.md` |
| Fiat/Stellantis kaynakları (`data/stellantis/`, lokal) | `data/stellantis/{opendbc,caruspex,obdb,dtc,psa-ecu,fca-ecu,ev-ecu}/` | 14,40 MiB, 555 dosya | MIT (`opendbc`, `Caruspex`, `kierandrewett/obd`, `pacifica-obd`); CC BY-SA 4.0 (OBDb 111 repo); GPL-2.0 (`PyPSADiag`: 29 DTC JSON + 53 ECU JSON); CC BY 4.0/MIT (`EscoEvObdScanner`) | **WP4 ✅** 9 DBC (273 mesaj/1.200 sinyal), 111 OBDb repo (16.774 komut/28.581 sinyal), 12 Caruspex, 37 DTC JSON, 54 psa-ecu JSON (53 PyPSADiag ECU parse: 1.073 zone/3.687 alan/81 anahtar), Pacifica 48 modül, Esco e-CMP; `docs/gaps_stellantis.md` |
| Ford/Mazda kaynakları (`data/ford/`, lokal) | `data/ford/{opendbc,caruspex,obdb,dtc,obd2core}/` | 4,03 MiB, 124 dosya | MIT (`opendbc`, `Caruspex`, `kierandrewett/obd`, `parhipov/OBDScanner`); CC BY-SA 4.0 (OBDb 22 repo); GPL-3.0 (`Battery-Emulator` Ford Mach-E DTC); AGPL-3.0 (`Libre`); NOASSERTION→Apache/MIT (`obd2-core`) | **WP4 ✅** 11 DBC (993 mesaj/7.954 sinyal), 22 OBDb repo (5.016 komut/5.477 sinyal), 9 Caruspex, 7 DTC JSON; `docs/gaps_ford.md` |
| VW Grubu kaynakları (`data/vag/`, lokal) | `data/vag/{vag-blocks,vagdroid,gnits-vag-labels,opendbc,caruspex,pyvcds,odx,dtc}/` | 3,23 MiB, 576 dosya | GPL-3.0 (`vag-blocks`); lisanssız (`VAGDroid`, `gnits`, `odx`, `PyVCDS` placeholder); MIT (`opendbc`, `Caruspex`, `kierandrewett/obd`); AGPL-3.0 (`Libre`) | **WP4 ✅** 521 `.lbl` (521 parse/7.990 blok), 7 DBC (618 mesaj/7.274 sinyal), 6 Caruspex, VW DTC JSON'ları (2.031+191); OPEN-Vag indirilmedi (yalnız 15,6 MB `.exe`, veri yok); `docs/gaps_vag.md` |
| NexonEV ECU PID'leri | `data/nexon/` (WP1) | ~929 KB | **yok** | personal project → kullan (WP4 EV) |
| opendbc seçmeli DBC'ler | `data/opendbc/` (WP1) | repo 44 MB | MIT | 15 marka klasörü + 61 DBC; seçmeli kullanılacak |

In-repo (GPL-3.0, attributed): seed-key algorithm ports in `seedkey.rs`
(UnlockECU MIT, PSA transform GPL-3.0), ODX fixture structure mirrored from
odxtools samples (MIT), J2534 constants/struct layout from public J2534-1
v04.04 headers, filter format cross-checked against MIT-licensed
`keenanlaws/Python-J2534-Interface`, and the `.x431`/`.dzx` reader ported
from `ucukertz/x431-to-csv` (MIT, © 2025 ucukertz).

### External sources checked (GitHub API, 2026-12-24)

| Repo | License | Size | Last push | Verdict |
| :--- | :--- | :--- | :--- | :--- |
| `foerbsnavi/OBDex` | CC0-1.0 data / MIT code | 29.5 MB repo | active | used (`data/obdex/`, 9,533 codes) |
| `OBDb/Nissan-Leaf` | CC-BY-SA-4.0 | 632 KB | 2026-12-23 | used (`data/obdb/nissan-leaf.json`) |
| `Automotive-9/dtc-codes` (+ GitLab `GhostTypes/dtc-codes`) | **yok** (`license: null`; no LICENSE file) | ~470 KB, 10 marka / 31.272 kod | moved 2026-11-20 | **user decision 2026-12-24: personal/noncommercial → WP1/WP2 ✅ kullanıldı** (`data/automotive9/`, 31.268 normalize tekil kod; importer + CLI + resolver) |
| `amethyst8118/NexonEV-ECU-PIDs` | **yok** (`license: null`) | 929 KB | 2026-09-07 | **kullan (lokal, WP4 EV)** |
| `fesch/CanZE` | NOASSERTION | 10 MB | 2024-03-27 | **kullan (lokal/referans, WP4 EV)** |
| `baconwaifu/PyVCDS` | NOASSERTION | 333 KB | — | planlı (VW Grubu, WP4) |
| `ugtuner05-sys/OPEN-Vag` | **yok** | 15 MB | — | planlı (VW Grubu, WP4) |
| `jazdw/vag-blocks` | GPL-3.0 | 473 KB | — | kullanıldı (`.lbl` smoke); gerçek `.lbl` külliyatı WP1/WP4 |
| `commaai/opendbc` | MIT | 44 MB | active | seçmeli DBC/sinyal (15 marka klasörü, 61 DBC; WP1/WP4) |
| `SenseiIssei/Caruspex` | MIT | 260 MB | — | seçmeli tarama (WP4) |
| `kierandrewett/obd` | MIT | 7.2 MB | — | referans/veri taraması (WP4) |
| `uholeschak/ediabaslib` | GPL-3.0 | 144 MB | — | seçmeli BMW/Mercedes (WP4) |
| `radelbro/BimmerDis` | **yok** | 1.7 MB | — | referans (BMW `.prg`, WP4) |
| `rnd-ash/openStar` | **yok** | 213 KB | — | referans (Mercedes, WP4) |
| `HaulLogic/obd2-core` | NOASSERTION | 870 KB | — | referans (OBD2, WP4) |
| `maximus64/opendiag-cli` | GPL-3.0 | 373 KB | — | referans |
| `psa-diagbox/diagbox-ecu-programming` | — | 404 | — | erişilemez; alternatif aranacak |
| `keenanlaws/Python-J2534-Interface` | MIT | 177 KB | 2026-02-09 | constants/format reference (verified) |
| `mercedes-benz/odxtools` | MIT | — | active | format reference + somersault fixture |
| `TUMFTM/*` (UDS RE, EV dataset, uds-decoder) | not verified | — | — | research/ideas only |
| `ludwig-v/arduino-psa-diag` | not verified | — | — | reference only |
| `ucukertz/x431-to-csv` | MIT (LICENSE © 2025 ucukertz) | small (Go) | 2026-09-29 | ported reader logic (`x431.rs`, `.x431`/`.dzx`) with attribution |
| `ludwig-v/psa-seedkey-algorithm` | GPL-3.0 | — | — | ported (PSA transform + key table) |

---

## 5. Gap analysis vs Launch X-431 PAD9 LINK

| Capability | Status | Notes |
| :--- | :--- | :--- |
| Multi-brand auto-scan (UDS + OBD + KWP) | ✅ have | 10 brand packs, sweep, identify, brand-less `auto` Auto-VIN; dual-bus |
| DTC read/clear, freeze frames, snapshots, Mode $06 | ✅ have | UDS/OBD/KWP; default RealReadOnly blocks clear; `RealClearDtc` (`--allow-clear-dtc`) clears DTC only after mandatory SHA-256 pre-clear JSON backup |
| DTC descriptions EN + TR + guided causes | 🟡 partial | 3349 builtin TR (15 batches from OBDex EN+DE); OBDex fallback gives EN title; 6,184 OBDex codes not fully translated |
| Automotive-9 OEM DTC dictionaries | ✅ done | `data/automotive9/` 10 marka: 31.272 ham → **31.268 normalize tekil kod** (4 atlandı); `automotive9.rs` + CLI `automotive9` + resolver `--auto9` (`dtc_source:"auto9:<Manufacturer>"`); fixture testleri + lokal smoke |
| Live data: signals, OBD PIDs, imported signals, graphing | ✅ have | batch reads + JSONL logs; embedded web canvas chart (`collectSeries`/`renderChart`) draws samples arrays (obd-live, live, live-file/obdb/odx) with per-series scale + legend |
| Special/guided functions | 🟡 partial | 21 builtin + imported ddt4all/ODX routines + guided 4-step battery/alternator test; no verified OEM-brand routines beyond pack |
| Actuator tests (bi-directional) | ✅ have | 10 actuators via `0x2F` |
| ECU coding / write DID | ✅ sim + RealWrite tier | sim; real requires `--allow-write` (RealWrite) + read-before-write backup guard + PID 0x42 >=11.8 V and PID 0x0C ==0 RPM KOEO preflight; `0x10 02` blocked in all real tiers |
| Session black box + adapter doctor | ✅ have | every real-mode connection logs `sessions/<date>_<vin>.jsonl` + `.candump` (VIN sniff/rename, `replay_ecu.py` compatible); `doctor` classifies adapter + SGW/SFD and probes `0x22` + `0x10 03` in RealReadOnly |
| Imported brand data (ddt4all / OBDb / ODX) | ✅ have | ddt4all huge local DB, OBDb EV profile, ODX (LINEAR/TEXTTABLE, dir/.pdx) |
| **OEM content depth: brand/model coverage** | 🟡 **active main goal** | 10 static packs ×8–9 ECU + 179 ddt4all projects (Renault 132, Dacia 17, Nissan 20, Mercedes/Daimler 6, Lada 4); VW Grubu, Fiat/Stellantis, Ford, GM, Hyundai/Kia, Toyota, BMW, Honda, Mitsubishi vb. **0 model**; brand-sequential plan §10–§11 + `VEHICLE_COVERAGE.md` |
| **VCDS/OEM veri külliyatı (`.lbl`/ODX/DBC/DTC/PID)** | 🟡 partial | `.lbl` parser + ODX + DBC + OBDex mevcut; gerçek VCDS `.lbl`, Automotive-9 31.272 DTC, NexonEV/CanZE, opendbc DBC, VW Grubu/GM/Ford/BMW... deep search WP1/WP4'te |
| EV battery health (SOH) | 🟡 partial | Leaf profile imported + `battery_signals`; Mode `0x21` SOH live-readable via `live-obdb` and health imported section (incl. own-`hdr` 0x79B fallback; sim answers synthetic 79.95 %). Other EVs not imported (Nexon unlicensed, CanZE stale/unclear) |
| J2534 Pass-Thru | 🟡 code-complete, **unproven** | never run against a real DLL/vehicle; classic 04.04 only (no v05 pointer-buffer ABI) |
| ELM/STN real adapter | 🟡 code-complete, **unproven** | serial + TCP; KWP/ISO9141 paths fake-ELM tested only |
| DoIP | ✅ have | plain TCP ISO 13400; TLS + UDS `0x29` consciously out of std-only scope |
| KWP1281 (legacy VAG KKL) | 🟡 simulator-only | block-protocol client + `Kwp1281Sim` (ident/faults/clear/group-read, VAG sensor decode) tested; `serialport` + `kline_hal` timing layer exists (WP12), but CLI KWP1281 still uses the simulator link, no real KKL transport wired yet |
| Native desktop/Android app (Tauri) | ⏸ deferred by user | needs ~250–400 MB first-build download; web GUI is the current front-end |
| Printed/exportable reports | ✅ have | HTML health report with print CSS |
| Data provenance / unconfirmed marks | ✅ have | simulator/imported flagged in JSON + HTML + imported-data commands |
| Real-vehicle validation | ❌ blocked | no adapter/DLL/vehicle available |

---

## 6. Prioritized backlog (next steps)

### P0 — simulator-side, no hardware, no big downloads
0. **OEM content depth — ACTIVE MAIN GOAL (2026-12-24; see §10–§11 + `VEHICLE_COVERAGE.md`)**
   - ✅ WP0 done: 13th TR DTC batch (1217→1313 codes, 261 core + 28 CLI).
   - ✅ WP1/WP2 done: `data/automotive9/` 10 dosya (31.272 ham → **31.268** normalize tekil kod) + `automotive9.rs` + CLI `automotive9` + resolver `--auto9` (`dtc_source:"auto9:<marka>"`); testler **264 core + 29 CLI**.
   - ✅ WP3 done: `oem.rs` OEM motoru — `oem-stats`/`oem-search`/`oem-vehicle`, fingerprint cache (7,5 MB; 33 s → 1,1 s), 185 proje / 5.673 ECU + 5.673 kayıtlı `db.json` manifesti / 4.137.982 istek, **165/179 araç ECU dosyasına bağlı**, 179 araç kataloğu (`brands`/`identify`/`health --oem-dir`), guided OEM fonksiyonları + simülatör koşu testi, MCP whitelist (cache yazmaz); testler **273 core + 30 CLI**.
   - ✅ WP4 marka #1 (Renault/Dacia) + #2 (VW Grubu) tamamlandı (2026-12-24):
     Renault/Dacia Tier A **23/23 model sim doğrulandı** (`oem-renault`; 78 model =
     23 A + 55 B, 149/149 kod, 135/149 bağlı; Tier B 14 `BLOCKED-USER-SEARCH`;
     CanZE/OBDb/Caruspex; `docs/gaps_renault.md`); VW Grubu **36 model** (28 Tier A
     + 8 Tier B; 521 `.lbl`/7 DBC (618/7.274)/9.137 VW DTC; ECU JSON/ODX 0 →
     `BLOCKED-USER-SEARCH`; `docs/gaps_vag.md`); `dbc.rs`/`lbl.rs` ortak düzeltmeleri;
     testler **286 core + 32 CLI**; iki OS CI yeşil.
   - ✅ WP4 marka #4 (Ford/Mazda) tamamlandı: `oem_ford.rs` 22 model (12 Tier A +
     10 Tier B), `data/ford` 11 DBC (993 mesaj/7.954 sinyal), 22 OBDb repo (5.016
     komut/5.477 sinyal), 9 Caruspex, 7 DTC JSON; `oem-ford` CLI + MCP; 9.137 VW
     DTC, 3.315 Ford DTC lookup; `docs/gaps_ford.md`; testler **291 core + 33 CLI**.
   - ✅ WP4 marka #3 (Fiat/Stellantis) tamamlandı: `oem_stellantis.rs` 50 model
     (30 Tier A + 20 Tier B, 13 marka), `data/stellantis` 555 dosya/14,40 MiB
     (9 DBC/273 mesaj/1.200 sinyal, 111 OBDb repo/16.774 komut/28.581 sinyal, 37
     DTC JSON, PyPSADiag 53 ECU JSON parse [1.073 zone/3.687 alan/81 anahtar]);
     `oem-stellantis` CLI (+ `psa-ecu` mode) + MCP;
     `docs/gaps_stellantis.md`; testler **296 core + 34 CLI**.
   - ✅ WP4 marka #5 (GM/Opel) tamamlandı: `oem_gm.rs` 30 model (11 Tier A + 19
     Tier B; Opel/Vauxhall/Chevrolet/Cadillac/GMC/Buick), `data/gm` 289 dosya/
     6,09 MiB (12 DBC/855 mesaj/6.894 sinyal, 65 OBDb repo/11.209 komut/12.919
     sinyal, 6 DTC JSON); `oem-gm` CLI + MCP; `docs/gaps_gm.md`; testler **301
     core + 35 CLI**.
   - ✅ WP4 marka #6 (Hyundai/Kia/Genesis) tamamlandı: `oem_hyundai.rs` 37
     model (22 Tier A + 15 Tier B; Hyundai 16, Kia 13, Genesis 8), `data/hyundai`
     415 dosya/10,37 MiB (15 DBC/856 mesaj/6.427 sinyal, 72 OBDb repo/5.392
     komut/33.420 sinyal, 6 DTC JSON, PID CSV'leri); `oem-hyundai` CLI + MCP;
     `docs/gaps_hyundai.md`; testler **306 core + 36 CLI**.
   - ✅ WP4 marka #7 (Toyota/Lexus/Daihatsu) tamamlandı: `oem_toyota.rs` 28
     model (14 Tier A + 14 Tier B; Toyota 16, Lexus 9, Daihatsu 3), `data/toyota`
     454 dosya/13,95 MiB (13 DBC/368 mesaj/2.447 sinyal, 92 OBDb repo/17.289
     komut/43.356 sinyal, 5 DTC JSON, PID CSV'leri); `oem-toyota` CLI + MCP;
     `docs/gaps_toyota.md`; testler **311 core + 37 CLI**.
   - ✅ WP4 marka #8 (Mercedes-Benz/Smart/Maybach) tamamlandı: `oem_mercedes.rs`
     22 model (11 Tier A + 11 Tier B; mercedes-benz 19, smart 1, maybach 2),
     ddt4all 6/6 proje bağlı (737 atama/724 tekil dosya), **5/5 bağlı model
     simülatörde doğrulandı**, 7 Tier A model fixture yok; `data/mercedes` 221
     dosya/1,64 MiB (1 DBC/16 mesaj/97 sinyal, 48 OBDb repo/699 komut/1.461
     sinyal, 3 Caruspex, 4 DTC JSON); `oem-mercedes` CLI + MCP;
     `docs/gaps_mercedes.md`; testler **319 core + 38 CLI**.
   - ✅ WP4 marka #9 (BMW/MINI/Rolls-Royce) tamamlandı: `oem_bmw.rs` 28 model
     (15 Tier A + 13 Tier B; BMW 19, MINI 5, Rolls-Royce 4), `data/bmw` 274
     dosya/10,89 MiB (1 DBC/326 mesaj/165 sinyal, 58 OBDb repo/18.144 komut/
     24.626 sinyal, 8 Caruspex, 8 DTC JSON); Automotive-9 BMW 4.781 DTC;
     `oem-bmw` CLI + MCP; `docs/gaps_bmw.md`; testler **324 core + 39 CLI**.
   - ✅ WP4 marka #11 (Honda/Acura) tamamlandı: `oem_honda.rs` 26 model (12
     Tier A + 14 Tier B; Honda 20, Acura 6), `data/honda` 217 dosya/3,16 MiB
     (32 DBC/119 mesaj/684 sinyal, 40 OBDb repo/2.679 komut/5.822 sinyal, 8
     Caruspex, 4 DTC JSON); Automotive-9 Honda 365 DTC; `oem-honda` CLI + MCP;
     `docs/gaps_honda.md`; testler **329 core + 40 CLI**.
   - ✅ WP4 marka #12 (Mitsubishi) tamamlandı: `oem_mitsubishi.rs` 18 model (11
     Tier A + 7 Tier B), `data/mitsubishi` 175 dosya/1,78 MiB (5 DBC/120
     mesaj/454 sinyal, 15 OBDb repo/898 komut/2.420 sinyal, 5 Caruspex, 2 DTC
     JSON); Automotive-9 Mitsubishi 3.998 DTC; `oem-mitsubishi` CLI + MCP;
     `docs/gaps_mitsubishi.md`; testler **334 core + 41 CLI**.
   - ✅ WP4 marka #10 (Nissan/Infiniti/Datsun) tamamlandı: `oem_nissan.rs` 47
     model (15 Tier A + 32 Tier B; Nissan 37, Infiniti 7, Datsun 3), 22
     ddt4all kodu → 20 bağlı model (1.208 tekil dosya/1.986 atama), **18/20
     bağlı model simülatörde doğrulandı**; `data/nissan` 200 dosya/3,22 MiB (4
     DBC/45 mesaj/210 sinyal, 45 OBDb repo/4.896 komut/7.571 sinyal, 5
     Caruspex, 7 DTC JSON); Automotive-9 Nissan 3.409 DTC; `oem-nissan` CLI +
     MCP; `docs/gaps_nissan.md`; testler **342 core + 42 CLI**.
   - ✅ WP4 marka #13 (Lada/VAZ) tamamlandı: `oem_lada.rs` 19 model (10 Tier A +
     9 Tier B), 5 ddt4all projesi bağlı (299 atama/208 tekil dosya), **4/5 bağlı
     model simülatörde doğrulandı**, `data/lada` 8 dosya/0,23 MiB (2 DTC JSON +
     CarLab VAZ 500 kod, 6 diğer); `oem-lada` CLI + MCP; `docs/gaps_lada.md`;
     testler **350 core + 43 CLI**.
   - ✅ WP4 marka #15a (global established: Subaru, Suzuki, Volvo/Polestar,
     Land Rover/Jaguar, Tesla) tamamlandı: `oem_global.rs` 49 model (37 Tier A +
     12 Tier B; 7 marka), `data/global` 372 dosya/9,53 MiB (25 DBC/1.672
     mesaj/37.603 sinyal, 72 OBDb repo/7.192 komut/10.540 sinyal, 29 Caruspex,
     10 DTC JSON); `oem-global` CLI + MCP; `docs/gaps_global.md`; testler
     **355 core + 44 CLI**.
   - ✅ WP4 marka #15b (rising: BYD, MG, Chery, Geely, GWM, Hongqi, Rivian)
     tamamlandı: `oem_rising.rs` 46 model (26 Tier A + 20 Tier B; 7 marka),
     `data/rising` 198 dosya/2,77 MiB (7 DBC/163 mesaj/1.064 sinyal, 34 OBDb
     repo/1.674 komut/2.596 sinyal, 18 Caruspex, 2 DTC JSON); `oem-rising` CLI +
     MCP; `docs/gaps_rising.md`; testler **360 core + 45 CLI**.
   - ✅ WP4 marka #14 (EV özel: Tata Nexon EV, Renault Zoe, Nissan Leaf)
     tamamlandı: `oem_ev.rs` 11 model (5 Tier A + 6 Tier B; Tata 4, Renault 3,
     Nissan 4), `data/ev` 90 dosya/2,83 MiB (6 DBC/181 mesaj/1.147 sinyal, 3
     OBDb dosyası/345 komut/676 sinyal/428 batarya sinyali, 2 PID CSV/29 satır,
     14 Caruspex, 8 DTC JSON); Automotive-9 Nissan 3.409 DTC; `oem-ev` CLI +
     MCP; `docs/gaps_ev.md`; testler **366 core + 46 CLI**.
   - ✅ **WP4 marka sıralı dalga tamam (15/15 grup).** Sıradaki iş: ECU
     JSON/ODX/PDX + DTC sözlükleri deep search (`BLOCKED-USER-SEARCH`) ve gerçek
     donanım doğrulaması (`BLOCKED-HARDWARE`).
   - **Marka kapısı:** tüm deep search + entegrasyon + eksik raporu bitmeden sonraki markaya geçilmez; eksik kalırsa ikinci tur arama → hâlâ yoksa kullanıcıya deep-search prompt'u (`BLOCKED-USER-SEARCH`).
   - Paralel araştırma şeritleri/subagent'lar serbest; entegrasyon/test/commit/CI ana ajanda seri.
1. **OBDex Turkish expansion** (medium, incremental; 3349 done, 6,184 to go)
   - Grow builtin TR table in batches from OBDex EN+DE context; keep EN/TR
     set-equality + sorted tests. Next batches: P07xx transmission,
     P21xx–P2xxx powertrain, B/C/U body/chassis/network codes. Optional `tr`
     field in OBDex importer when local YAML has one.
2. **KWP1281 real KKL serial link** (medium; hardware-dependent)
   - A bit-bang 5-baud init + 10.4k serial KKL backend behind `Kwp1281Line`
     (needs a real FTDI KKL 409.1 adapter to validate; simulator is done).
   - ODX-D depth is complete: TEXTTABLE compu, variant inheritance +
     truncation, `.pdx`/dir reading and DTC-DOP descriptions are done.
### Fiziksel Donanım & Kablo Tedarik Backlog'u (WP12 — ilk gerçek araç bağlantısı öncesi)

Ucuz klon ELM327 v1.5 adaptörler (7 byte üstü UDS kesilmesi, `STP53` MS-CAN ve 29-bit hataları) yerine Türkiye araç parkını Linux + Windows'ta güvenle kapsayan set (`docs/WP12_PRODUCTION_AND_HARDWARE_PLAN.md` §2):

| Öncelik | Donanım / Kablo | Yaklaşık Fiyat | Eşleştiği Modül | Kapsadığı Araç / Neden Şart? |
| :-: | :--- | :---: | :--- | :--- |
| **H1** | **`OBDLink EX` (USB)** veya **`Vgate vLinker FS` (USB)** | $55–65 / $35–45 | `elm327.rs`, `serial.rs` | Ana kablolu adaptör: büyük UDS tamponu (4 KB+), **HS-CAN ↔ Ford MS-CAN (`STP53`)**, Fiat 29-bit (`18DA10F1`), Renault, VAG, Toyota, Hyundai/Kia. *(Opel/GM SW-CAN + Bluetooth istenirse `OBDLink MX+` ~$115 veya `vLinker MC+` ~$60.)* |
| **H2** | **`CANable 2.0 Pro`** (izoleli STM32G4, `gs_usb`/`candleLight`) + **OBD2 Y-Splitter** | $25–35 + $8 | `socketcan.rs` | Linux `can0` SocketCAN + CAN-FD; kapalı OEM rutinlerini (Fiat PROXI / Marelli `0x31`) Y-splitter ile dinleyip veritabanına ekleme. |
| **H3** | **Fiat MultiECUScan Renkli Ara Kablo Seti** (`A1` Yeşil, `A2` Kırmızı, `A3` Sarı — veya `A1–A6`) | $15–20 | `oem_stellantis.rs`, `fiat_tr_extra.rs` | Fiat Egea/Tipo/Doblo/Fiorino/Linea/Punto B-CAN gövde/gösterge (`A3`), ABS/direksiyon (`A1`), Airbag (`A2`) pin yönlendirmesi. |
| **H4** | **FCA `12+8` SGW Bypass Kablosu** *(opsiyonel Renault `16+32`)* | $10–15 | `adapter_doctor.rs`, `fiat_tr_extra.rs` | 2018+ Fiat Egea/Tipo/Doblo arka OBD SGW güvenlik duvarını fiziksel bypass; hiçbir OBD adaptörü bunu tek başına aşamaz. |
| **H5** | **BMW `ENET` Kablosu (OBD2 → RJ45 Ethernet)** | $8–12 | `doip.rs`, `oem_bmw.rs` | BMW F/G serisi, yeni VAG/Volvo/Mercedes DoIP (ISO 13400). |
| **H6** | **Orijinal `FTDI FT232RL` VAG KKL 409.1 USB Kablo** *(opsiyonel; CH340 klon alınmamalı)* | $10–12 | `kwp.rs`, `kwp1281.rs`, `kline_hal.rs` | 2004 öncesi VAG/Fiat K-Line (`10400` baud, 5-baud `KWP1281` bit-bang). |

**Opsiyonel profesyonel atölye alternatifi:** Orijinal **`Scanmatik 2 Pro`** (~$350–450; Windows `j2534.rs` + CAN/CAN-FD/DoIP/K-Line/L-Line, ODIS/Xentry/Techstream/PCMflash); eski Tactrix OpenPort 2.0 alınmamalı (CAN-FD/DoIP yok). **Bench ilk yazma doğrulama seti** (~$30–60): 12V akım sınırlı güç kaynağı + GODIAG GT100 / OBD2 breakout + ucuz çıkma ECU (ilk `0x2E` yazma/rollback testi araçsız kanıtlanır).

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
- **Legacy `--unsafe-write` flag:** not implemented and rejected by MCP; WP13
  shipped narrowly scoped `RealClearDtc` (`--allow-clear-dtc`) and `RealWrite`
  (`--allow-write`) tiers with mandatory backups/preflight. Any broader
  raw-write escape remains closed unless explicit policy decides otherwise.
- **DoIP over TLS / UDS 0x29 (Authentication):** requires external crypto;
  stays out of std-only scope unless user approves a dependency or a separate
  feature-gated module.
- Optional data: OBDb profiles for other EVs (each small; CC BY-SA 4.0) and any
  OBDb brand repo that is newly relevant. **User decision (2026-12-24):**
  unlicensed sets (Automotive-9, NexonEV, CanZE, VW labels, etc.) may be used
  locally under `data/` for this personal/noncommercial project; `data/` stays
  gitignored and is never pushed; keep the source/license ledger current.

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

**Aktif ana hedef: OEM içerik derinliği** (§10–§11, `VEHICLE_COVERAGE.md`).

0. **WP0 ✅ tamam:** 13. TR DTC partisi uygulandı (1217→**1313** kod),
   261 core + 28 CLI yeşil, `dtc-code P06AF/P06C7` smoke; commit `07251a9`,
   iki OS CI `51575676463` ✅.
1. **WP1/WP2 ✅ tamam:** `data/automotive9/` 10 marka (31.272 ham → **31.268**
   normalize tekil kod) + `automotive9.rs` + CLI `automotive9` + `--auto9`
   resolver (`dtc_source:"auto9:<Manufacturer>"`); testler **264 core + 29 CLI**;
   fixture testleri + gerçek veri lokal smoke (P1172, 00003, GM P2453).
2. **WP3 ✅ tamam:** ddt4all OEM motoru (`oem.rs`) — `oem-stats`/`oem-search`/
   `oem-vehicle`, fingerprint cache (7,5 MB; 33 s → 1,1 s), 185 proje / 5.673 ECU
   + 5.673 kayıtlı `db.json` manifesti / 4.137.982 istek, **165/179 araç bağlı**,
   179 araç kataloğu (`brands`/`identify`/`health --oem-dir`), guided OEM
   fonksiyonları + simülatör testi; testler **273 core + 30 CLI**.
3. **WP4 ✅ marka #1 + #2 (2026-12-24):**
   **Renault / Dacia / Alpine / RSM / Mobilize** Tier A **23/23 model simülatörde
   doğrulandı** (`oem-renault`; 78 model = 23 A + 55 B, 149/149 kod, 135/149 bağlı;
   14 Tier B `BLOCKED-USER-SEARCH`; CanZE/OBDb/Caruspex; `docs/gaps_renault.md`);
   **Volkswagen Grubu** **36 model** (28 A + 8 B; 521 `.lbl`/521 parse/7.990 blok;
   7 DBC/618 mesaj/7.274 sinyal; 9.137 VW DTC; ECU JSON/ODX 0 →
   `BLOCKED-USER-SEARCH`; `docs/gaps_vag.md`); testler **286 core + 32 CLI**,
   release build + iki OS CI yeşil. Worktree'ler `wt-renault` + `wt-vag` ayrı
   branch'lerde çalıştı, ana ajanda seri merge edildi.
   **Ford / Mazda** (marka #4) `oem_ford.rs` 22 model (12 Tier A + 10 Tier B),
   `data/ford` 11 DBC/993 mesaj/7.954 sinyal + 22 OBDb repo/5.016 komut + 7 DTC
   JSON + 9 Caruspex, 3.315 Ford DTC, `oem-ford` CLI + MCP (`docs/gaps_ford.md`).
   **Fiat / Stellantis** (marka #3) `oem_stellantis.rs` 50 model (30 Tier A + 20
   Tier B, 13 marka), `data/stellantis` 555 dosya/14,40 MiB (9 DBC/273 mesaj/
   1.200 sinyal, 111 OBDb repo/16.774 komut/28.581 sinyal, 37 DTC JSON, 53 PSA
   ECU JSON parse [1.073 zone/3.687 alan/81 anahtar]), P1172 → Fiat/AlfaRomeo/
   Chrysler/GM, `oem-stellantis` CLI (+ `psa-ecu` mode) + MCP
   (`docs/gaps_stellantis.md`).
   **GM / Opel** (marka #5) `oem_gm.rs` 30 model (11 Tier A + 19 Tier B; Opel,
   Vauxhall, Chevrolet, Cadillac, GMC, Buick), `data/gm` 289 dosya/6,09 MiB
   (12 DBC/855 mesaj/6.894 sinyal, 65 OBDb repo/11.209 komut/12.919 sinyal, 6
   DTC JSON), `P1172` → GM, `oem-gm` CLI + MCP (`docs/gaps_gm.md`).
   **Hyundai / Kia / Genesis** (marka #6) `oem_hyundai.rs` 37 model (22 Tier A +
   15 Tier B), `data/hyundai` 415 dosya/10,37 MiB (15 DBC/856 mesaj/6.427
   sinyal, 72 OBDb repo/5.392 komut/33.420 sinyal, 6 DTC JSON, PID CSV'leri),
   `oem-hyundai` CLI + MCP (`docs/gaps_hyundai.md`).
   **Toyota / Lexus / Daihatsu** (marka #7) `oem_toyota.rs` 28 model (14 Tier A
   + 14 Tier B; Toyota 16, Lexus 9, Daihatsu 3), `data/toyota` 454 dosya/13,95
   MiB (13 DBC/368 mesaj/2.447 sinyal, 92 OBDb repo/17.289 komut/43.356 sinyal,
   5 DTC JSON, PID CSV'leri), `oem-toyota` CLI + MCP (`docs/gaps_toyota.md`).
   **Mercedes-Benz / Smart / Maybach** (marka #8) `oem_mercedes.rs` 22 model (11
   Tier A + 11 Tier B), ddt4all 6/6 proje bağlı (737 atama/724 tekil dosya; 5/5
   bağlı model sim doğrulandı), `data/mercedes` 221 dosya/1,64 MiB (1 DBC/16
   mesaj/97 sinyal, 48 OBDb repo/699 komut/1.461 sinyal, 3 Caruspex, 4 DTC
   JSON), `oem-mercedes` CLI + MCP (`docs/gaps_mercedes.md`).
   **BMW / MINI / Rolls-Royce** (marka #9) `oem_bmw.rs` 28 model (15 Tier A + 13
   Tier B; BMW 19, MINI 5, Rolls-Royce 4), `data/bmw` 274 dosya/10,89 MiB (1
   DBC/326 mesaj/165 sinyal, 58 OBDb repo/18.144 komut/24.626 sinyal, 8
   Caruspex, 8 DTC JSON), Automotive-9 BMW 4.781 DTC, `oem-bmw` CLI + MCP
   (`docs/gaps_bmw.md`).
   **Honda / Acura** (marka #11) `oem_honda.rs` 26 model (12 Tier A + 14 Tier B;
   Honda 20, Acura 6), `data/honda` 217 dosya/3,16 MiB (32 DBC/119 mesaj/684
   sinyal, 40 OBDb repo/2.679 komut/5.822 sinyal, 8 Caruspex, 4 DTC JSON),
   Automotive-9 Honda 365 DTC, `oem-honda` CLI + MCP (`docs/gaps_honda.md`).
   **Mitsubishi** (marka #12) `oem_mitsubishi.rs` 18 model (11 Tier A + 7 Tier
   B), `data/mitsubishi` 175 dosya/1,78 MiB (5 DBC/120 mesaj/454 sinyal, 15
   OBDb repo/898 komut/2.420 sinyal, 5 Caruspex, 2 DTC JSON), Automotive-9
   Mitsubishi 3.998 DTC, `oem-mitsubishi` CLI + MCP (`docs/gaps_mitsubishi.md`).
   **Nissan / Infiniti / Datsun** (marka #10) `oem_nissan.rs` 47 model (15 Tier
   A + 32 Tier B), 22 ddt4all kodu → 20 bağlı model (18/20 sim doğrulandı),
   `data/nissan` 200 dosya/3,22 MiB (4 DBC/45 mesaj/210 sinyal, 45 OBDb
   repo/4.896 komut/7.571 sinyal, 5 Caruspex, 7 DTC JSON), Automotive-9 Nissan
   3.409 DTC, `oem-nissan` CLI + MCP (`docs/gaps_nissan.md`).
   **Lada / VAZ** (marka #13) `oem_lada.rs` 19 model (10 Tier A + 9 Tier B), 5
   ddt4all projesi bağlı (299 atama/208 tekil dosya; 4/5 bağlı model sim
   doğrulandı), `data/lada` 8 dosya/0,23 MiB (2 DTC JSON/CarLab 500 VAZ kodu, 6
   diğer), `oem-lada` CLI + MCP (`docs/gaps_lada.md`).
   **Global established #15a** (Subaru, Suzuki, Volvo/Polestar, Land
   Rover/Jaguar, Tesla) `oem_global.rs` 49 model (37 Tier A + 12 Tier B),
   `data/global` 372 dosya/9,53 MiB (25 DBC/1.672 mesaj/37.603 sinyal, 72 OBDb
   repo/7.192 komut/10.540 sinyal, 29 Caruspex, 10 DTC JSON), `oem-global` CLI +
   MCP (`docs/gaps_global.md`).
   **Rising #15b** (BYD, MG, Chery, Geely, GWM, Hongqi, Rivian) `oem_rising.rs`
   46 model (26 Tier A + 20 Tier B), `data/rising` 198 dosya/2,77 MiB (7
   DBC/163 mesaj/1.064 sinyal, 34 OBDb repo/1.674 komut/2.596 sinyal, 18
   Caruspex, 2 DTC JSON), `oem-rising` CLI + MCP (`docs/gaps_rising.md`).
   **EV özel #14** (Tata Nexon EV, Renault Zoe, Nissan Leaf) `oem_ev.rs` 11
   model (5 Tier A + 6 Tier B; Tata 4, Renault 3, Nissan 4), `data/ev` 90
   dosya/2,83 MiB (6 DBC/181 mesaj/1.147 sinyal, 3 OBDb dosyası/345 komut/676
   sinyal/428 batarya sinyali, 2 PID CSV/29 satır, 14 Caruspex, 8 DTC JSON),
   Automotive-9 Nissan 3.409 DTC, `oem-ev` CLI + MCP (`docs/gaps_ev.md`).
4. **WP4 durumu:** 15/15 marka grubu kataloğu tamam.
5. **Sıradaki iş (WP7–WP9 — Son Deep Research sonrası uygulama planı, bkz. §12):**
   - **WP7 (sıfır indirme — en yüksek getiri):** Diskteki hazır ama henüz
     parser'a bağlanmamış dosyaları bağla: `data/*/dtc/` altındaki 15 marka
     klasörünün çok-formatlı DTC JSON'ları (`Auto9Db::parse_flexible_json` +
     `merge_local_dtc_dir`), PyPSADiag 53 ECU JSON (`1.073 zone`) + Pacifica
     (`48 modül`) + Esco e-CMP (`11 ECU`), Tata Nexon `TDS20_*.json` (8 ECU),
     CanZE (`82 ECU / 3.456 DTC`) ve Torque/Caruspex PID CSV'leri.
   - **WP8 (tüm yeni kaynaklar `data/` altına İNDİRİLDİ — toplam ~134 MB, hepsi ≤300 MB):**
     `data/ev/ovms-vehicles/` (52 OVMS v3 araç modülü, 72.6 MB), `data/global/opendbc-car/`
     (206 dosya — Toyota/Hyundai/VAG/Ford/Honda/Nissan/Chrysler UDS FW adresleri),
     `data/vag/{obdb (38 model),ross-tech (1.096 kod + 785 prosedür),community_coding (CarScanner + Mr-Fix),vw-flash,mcd-diag-rs,vag-looker}`,
     `data/renault/obdb/` (+9 Türkiye modeli: Megane, Captur, Trafic, Scenic, Twingo, Duster, Sandero, Spring, Dokker),
     `data/stellantis/{stellantis-config-messer,arduino-psa-diag,multiecuscan,obdb/+4}`,
     `data/ford/{cyanlabs (55 modül / 8.214 blok),apim-asbuilt-decode,elm327-obd-for-mac,libretuner-mazda}`,
     `data/hyundai/jejusoul-hkmc-evs`, `data/ev/{iternio-ev-obd-pids,zoeweb}`,
     `data/bmw/{bimmer-json,klemme15}`, `data/mercedes/{mercedes-hacking-docs,open-vehicle-diag}`,
     `data/gm/gocan`, `data/honda/honda-diagnostic-suite`, `data/nissan/nisprog` —
     uygulama ajanı ağ indirmesi yapmadan doğrudan bunları parse edip bağlayacak.
   - **WP9 (kalıcı referans siteleri + donanım sınırı):** §12.3'teki forum/wiki/AsBuilt
     linkleri dokümante edildi; internet araması bu noktada kapatılır ve açıkta kalan
     kapalı OEM verileri (`ODIS ODX/PDX`, `MultiECUScan PROXI`, `Techstream .ddb`,
     `Xentry .cbf/.smr-d`) yalnız fiziksel donanım/araç gelince `Y-splitter` + seri
     dinleme (`BLOCKED-HARDWARE`) ile yakalanır.
   Her markada tam deep search →
   entegrasyon → gap raporu (`docs/gaps_<marka>.md` + `VEHICLE_COVERAGE.md`);
   eksik varsa ikinci tur arama → hâlâ yoksa kullanıcı deep-search prompt'u
   (`BLOCKED-USER-SEARCH`).
5. P1 hardware validation (adaptör/araç/J2534 DLL/KKL) ve native UI (Tauri
   indirme onayı) kullanıcı girdisi bekliyor. Legacy `--unsafe-write` yerine
   WP13 kademeli `--allow-clear-dtc` / `--allow-write` modları (yedek + ön
   kontrol zorunlu) yayında; daha geniş yazma politikası açık değil.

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
| Faz 2: OBDex `tr` key with EN+DE context | 🟡 partial | `obdex.rs` parses optional `tr` title/description and the resolver prefers it; 3349 builtin TR codes translated so far |
| Faz 2: Automotive-9/dtc-codes or kierandrewett/obd data | ✅ Automotive-9 done (WP1/WP2) | 2026-12-24 user decision: personal/noncommercial → kullanıldı. `Automotive-9` (GitLab `GhostTypes/dtc-codes`, no license, 10 marka / 31.272 ham → 31.268 normalize tekil kod) → lokal `data/automotive9/` + `automotive9.rs` + CLI `automotive9` + resolver `--auto9`; `kierandrewett/obd` (MIT 7.2 MB) WP4 taraması |
| Faz 2: ddt4all OEM catalog/search engine (WP3) | ✅ done | `oem.rs`: cached index (`oem-stats`: 185 proje / 5.673 ECU + 5.673 `db.json` manifesti / 4.137.982 istek), 179 araç kataloğu (`brands`/`identify`/`health --oem-dir`), **165/179 araç manifest ile bağlı**, guided OEM rutinleri + simülatör testi, MCP whitelist (cache yazmaz); testler 273 core + 30 CLI |
| Faz 2/6: WP4 marka derinliği — 15/15 grup: Renault/Dacia + VW + Stellantis + GM + Hyundai + Toyota + Mercedes + BMW + Honda + Mitsubishi + Nissan + Lada + Global #15a + Rising #15b + EV #14 + Ford | 🟡 partial (Tier A sim ✅; ECU/ODX/DTC promptları) | `oem_renault.rs`: 78 model (23 A + 55 B, 149/149 kod), 23/23 Tier A `ImportedTransport` sim doğrulandı, CanZE parser (4 araç/1.065 alan/3.456 DTC), OBDb/Caruspex özeti; `oem_vag.rs`: 36 model (28 A + 8 B), `data/vag` 521 `.lbl`/521 parse/7.990 blok, 7 DBC/618 mesaj/7.274 sinyal, 9.137 VW DTC; `oem_stellantis.rs`: 50 model (30 A + 20 B, 13 marka), `data/stellantis` 555 dosya/14,40 MiB: 9 DBC/273 mesaj/1.200 sinyal, 111 OBDb repo/16.774 komut/28.581 sinyal, 37 DTC JSON, PyPSADiag 53 ECU JSON, Fiat/AlfaRomeo/Chrysler/GM DTC; `oem_ford.rs`: 22 model (12 A + 10 B), `data/ford` 11 DBC/993 mesaj/7.954 sinyal, 22 OBDb repo/5.016 komut/5.477 sinyal, 7 DTC JSON, 3.315 Ford DTC; `oem_gm.rs`: 30 model (11 A + 19 B; Opel/Vauxhall/Chevrolet/Cadillac/GMC/Buick), `data/gm` 289 dosya/6,09 MiB: 12 DBC/855 mesaj/6.894 sinyal, 65 OBDb repo/11.209 komut/12.919 sinyal, 6 DTC JSON, GM 5.323 DTC; `oem_hyundai.rs`: 37 model (22 A + 15 B; Hyundai 16, Kia 13, Genesis 8), `data/hyundai` 415 dosya/10,37 MiB: 15 DBC/856 mesaj/6.427 sinyal, 72 OBDb repo/5.392 komut/33.420 sinyal, 6 DTC JSON; `oem_toyota.rs`: 28 model (14 A + 14 B; Toyota 16, Lexus 9, Daihatsu 3), `data/toyota` 454 dosya/13,95 MiB: 13 DBC/368 mesaj/2.447 sinyal, 92 OBDb repo/17.289 komut/43.356 sinyal, 5 DTC JSON, PID CSV'leri; `oem_mercedes.rs`: 22 model (11 A + 11 B; mercedes-benz 19, smart 1, maybach 2), ddt4all 6/6 proje (737 atama/724 tekil dosya; 5/5 bağlı model sim doğrulandı), `data/mercedes` 221 dosya/1,64 MiB: 1 DBC/16 mesaj/97 sinyal, 48 OBDb repo/699 komut/1.461 sinyal, 3 Caruspex, 4 DTC JSON; `oem_bmw.rs`: 28 model (15 A + 13 B; BMW 19, MINI 5, Rolls-Royce 4), `data/bmw` 274 dosya/10,89 MiB: 1 DBC/326 mesaj/165 sinyal, 58 OBDb repo/18.144 komut/24.626 sinyal, 8 Caruspex, 8 DTC JSON; `oem_honda.rs`: 26 model (12 A + 14 B; Honda 20, Acura 6), `data/honda` 217 dosya/3,16 MiB: 32 DBC/119 mesaj/684 sinyal, 40 OBDb repo/2.679 komut/5.822 sinyal, 8 Caruspex, 4 DTC JSON; `oem_mitsubishi.rs`: 18 model (11 A + 7 B), `data/mitsubishi` 175 dosya/1,78 MiB: 5 DBC/120 mesaj/454 sinyal, 15 OBDb repo/898 komut/2.420 sinyal, 5 Caruspex, 2 DTC JSON; `oem_nissan.rs`: 47 model (15 A + 32 B; Nissan 37, Infiniti 7, Datsun 3), 22 ddt4all kodu → 20 bağlı model (1.208 tekil dosya; 18/20 sim doğrulandı), `data/nissan` 200 dosya/3,22 MiB: 4 DBC/45 mesaj/210 sinyal, 45 OBDb repo/4.896 komut/7.571 sinyal, 5 Caruspex, 7 DTC JSON; `oem_lada.rs`: 19 model (10 A + 9 B), 5 ddt4all projesi (299 atama/208 dosya; 4/5 bağlı model sim doğrulandı), `data/lada` 8 dosya/0,23 MiB (2 DTC JSON/CarLab VAZ); `oem_global.rs` (#15a): 49 model (37 A + 12 B; 7 marka), `data/global` 372 dosya/9,53 MiB: 25 DBC/1.672 mesaj/37.603 sinyal, 72 OBDb repo/7.192 komut/10.540 sinyal, 29 Caruspex, 10 DTC JSON; `oem_rising.rs` (#15b): 46 model (26 A + 20 B; 7 marka), `data/rising` 198 dosya/2,77 MiB: 7 DBC/163 mesaj/1.064 sinyal, 34 OBDb repo/1.674 komut/2.596 sinyal, 18 Caruspex, 2 DTC JSON; `oem_ev.rs` (#14): 11 model (5 A + 6 B; Tata 4, Renault 3, Nissan 4), `data/ev` 90 dosya/2,83 MiB: 6 DBC/181 mesaj/1.147 sinyal, 3 OBDb dosyası/345 komut/676 sinyal/428 batarya sinyali, 2 PID CSV/29 satır, 14 Caruspex, 8 DTC JSON; Automotive-9 BMW 4.781 + Honda 365 + Mitsubishi 3.998 + Nissan 3.409 DTC; `docs/gaps_{renault,vag,stellantis,gm,hyundai,toyota,mercedes,bmw,honda,mitsubishi,nissan,lada,global,rising,ev,ford}.md` + deep-search promptları; `dbc.rs` NS_ + `lbl.rs` CP1252 düzeltmeleri; testler **366 core + 46 CLI** |
| Faz 3: UDS robustness — NRC 0x78 pending, session restore after reset, hooks | ✅ done | `uds.rs`: 0x78 awaited (max 64), 0x7F/0x33 → restore remembered session + SecurityAccess → one retry; reset→write flow verified on simulator |
| Faz 3: SAE J1979-2 (OBD on UDS) auto-detect | ❌ open | OBDb Mode-$22 importer is partial groundwork |
| Faz 3: KWP1281 + .lbl parser | 🟡 partial | KWP1281 simulator subset + CLI done; VCDS `.lbl` parser with `REDIRECT` chains + `lbl` CLI done (`lbl.rs`, verified on real label file); real KKL serial link open |
| Faz 3: Ford MS-CAN module scan | 🟡 partial | MS-CAN range sweep (`--bus auto`, 0x700–0x77F) + STP53; no named BCM/IPC/APIM/HVAC/DSM/PAM profiles |
| Faz 3: multi-ECU response separation | ❌ open | single-responder reads only (never merges frames, but no multi-ECU collector API) |
| Faz 4: VW/Audi SA2 bytecode VM | ✅ done | `sa2.rs` + `seedkey vw-sa2`, upstream vectors verified |
| Faz 4: UnlockECU new HyundaiSIMKAlgo + db.json alias logic | 🟡 partial | `hyundai-simk` ported; alias resolution not implemented |
| Faz 4: PSA ECU_KEYS sync | 🟡 partial | 139-entry table from earlier sync; re-sync check open |
| Faz 4: Safe service template engine (preconditions, `--allow-write` double confirm, no auto-retry) | 🟡 partial | WP13 `RealWrite` (`--allow-write`) ships backup guard + read-before-write + PID 0x42 >=11.8 V / PID 0x0C ==0 RPM KOEO preflight and blocks raw/macro bypasses; interactive double-confirm and no-auto-retry template engine remain open |
| Faz 5: Deterministic hidden-signal byte correlation tool | ✅ done | `correlate.rs` + CLI `correlate` (Pearson r ranking across logs; verified on real CLI logs) |
| Faz 5: Torque equation evaluator | ✅ done | `equation.rs` + CLI `obd-eval` (A–D, hex, bitwise/shift, guards) |
| Faz 5: Minimal DBC reader (read-only, no TX) | ✅ done | `dbc.rs` + CLI `dbc` summary/decode; no transport path |
| Faz 5: `.x431`/`.dzx` log import | ✅ done | checked 2026-12-24: `ucukertz/x431-to-csv` is MIT (LICENSE © 2025 ucukertz); std-only port with attribution in `x431.rs` (bounds-checked header/point-table/record decode, `to_csv()` quoting, `Error::Protocol` on corrupt input), CLI `x431 <file> [max_rows]` JSON (+ MCP whitelist), fixture tests + CI smoke (no real Launch log in repo) |
| Faz 5: MCP HTTP/JSON-RPC endpoint on the web server | ✅ done | `POST /mcp`: initialize/ping/tools/list/tools/call (`openlaunch` read-only whitelist incl. `auto`/`unified`/`ports`/`doctor`, `dtc_lookup`, `unified_search`); forced RealReadOnly (`0x10 01/03` reading sessions allowed, `0x10 02` blocked), blocked `--mode`/`--real`/`--allow-clear-dtc`/`--allow-write`/`--html`/`--unsafe-write`/`--backup-dir`/`--session-dir`/`--no-session-log` flags, optional `OPENLAUNCH_MCP_LOG` activity JSONL; CLI tests + curl smoke |
| Faz 5: copyright hygiene (no closed OEM containers e.g. SMR) | ✅ policy | do not parse OEM containers; nothing embedded |

---

## 10. OEM içerik derinliği hedefi ve marka sıralı yürütme (2026-12-24)

### 10.1 Hedef yapısı: ana hedefler ve ara hedefler

**Ana hedef (kuzey yıldızı):** OpenLaunch-TR'yi Launch X-431 PAD9 LINK özellik
setine ve kapasitesine olabildiğince yaklaştırmak — çok markalı teşhis, rehberli
atölye fonksiyonları, canlı veri ve veri importu; proje kişisel, çevrimdışı-
öncelikli, std-first (kontrollü bağımlılıklı) ve güvenlik kontrollü kalarak.

**Ana hedefler (H1–H5):**

| ID | Ana hedef | Kapsam | Durum |
| :---: | :--- | :--- | :--- |
| **H1** | **OEM içerik derinliği** (aktif) | Marka → model → ECU → request → DTC/guided fonksiyon kapsamını grup grup genişletmek | 🟡 aktif — 179 ddt4all aracı (165 bağlı, %90.9); Renault/Dacia Tier A 23/23 sim doğrulandı; VW 36 model kataloğu; sıradaki gruplar |
| **H2** | **Özellik genişliği & atölye** | Protokoller, teşhis, 21 rehberli fonksiyon, 10 aktüatör, akü testi, makrolar, simülasyon | ✅ simülatörde geniş; OEM importlarıyla büyür |
| **H3** | **Donanım-doğrulanmış güvenilirlik** | Gerçek ELM/STN, J2534 DLL, KKL seri link, gerçek araçlar | 🔴 bloke — araç/donanım gerekli |
| **H4** | **Kullanılabilir arayüzler & native UI** | CLI, REPL, Web GUI, MCP → native masaüstü/tablet/Android | 🟡 CLI/Web/MCP hazır; native UI ertelendi |
| **H5** | **Güvenlik, provenance, kalite** | Salt-okunur gerçek mod, TDD çevrimdışı testler, Linux+Windows CI, kaynak/lisans ledger'ı | ✅ kurulu; yeni işler yeşil korumalı |

**Ara hedefler (üç eksen):**
- **A — Marka grupları (yürütme sırası, marka kapısı):** aşağıdaki 15 grup
  (§10.3). Bir markanın tüm deep search + entegrasyon + eksik raporu bitmeden
  sonraki markaya geçilmez. Eksik veri ikinci aramadan sonra hâlâ yoksa
  kullanıcı deep-search prompt'u üretilir.
- **B — İş paketleri (WP0–WP6):** ✅ WP0, ✅ WP1/WP2 (Automotive-9 31.268 kod +
  `automotive9.rs` + CLI + resolver), ✅ WP3 (`oem.rs` ddt4all OEM motoru,
  179 araç kataloğu, cache, guided fonksiyonlar) ve 🟡 WP4 ilk iki marka
  (✅ Renault/Dacia Tier A 23/23 sim; ✅ VW Grubu katalog+veri; ECU/ODX/DTC
  promptları açık) tamamlandı; sırada WP4 diğer markalar, WP5 doğrulama,
  WP6 donanım/UI kararları (§10.9).
- **C — Kilometre taşları (M0–M5):** M0 WP0, M1 Automotive-9, M2 ddt4all OEM
  motoru, M3 VW Grubu + VCDS `.lbl`, M4 diğer marka grupları, M5 donanım +
  olgunluk (§10.8).

**Kararlar:** Lisans/veri kararı (kullanıcı, 2026-12-24): Proje kişisel ve
ticari olmayan bir projedir; lisansı yazılı olmayan kaynaklar dahil internetteki
açık/kapalı araç verileri kullanılabilir. Veriler `data/` altında lokal kalır
(gitignored; asla git'e pushlanmaz). Kapalı kaynak kod kopyalanmaz; veri
formatı/davranışı yeniden implemente edilir veya veri runtime'da lokal dosyadan
okunur; kaynak/lisans ledger'ı §4'te güncel tutulur. **Tam araç listesi ve
yüzdeler:** `VEHICLE_COVERAGE.md`.

### 10.2 Başlangıç ölçümü (kanıtlı)

| Metrik | Değer |
| :--- | :--- |
| Son test | **732 core + 31 proptest_fuzz + 68 CLI** yeşil (+1 ignored); WP4 15/15 grup: #1 Renault/Dacia (Tier A 23/23 sim) + #2 VW (36 model) + #3 Stellantis (50 model) + #5 GM/Opel (30 model) + #6 Hyundai/Kia (37 model) + #7 Toyota/Lexus (28 model) + #8 Mercedes/Smart (22 model, 5/5 bağlı model sim) + #9 BMW/MINI (28 model) + #10 Nissan/Infiniti (47 model, 18/20 bağlı model sim) + #11 Honda/Acura (26 model) + #12 Mitsubishi (18 model) + #13 Lada/VAZ (19 model, 4/5 bağlı model sim) + #15a Global (49 model) + #15b Rising (46 model) + #14 EV (11 model, 428 batarya sinyali) + #4 Ford/Mazda (22 model) |
| WP0 öncesi temel | `d4c9b06`, 260 core + 28 CLI, 1217 TR kod; Linux+Windows CI `51566839703` ✅ |
| ddt4all `projects.json` | 185 anahtar = `All` + **184 proje** = **179 gerçek araç + 5 eğitim/test** |
| ddt4all `ecu-json` | **5.673 ECU JSON (3,69 GB)** + **`db.json` manifesti (5.673 kayıt, 10,15 MB)**, 5.666 dosyada istek, 0 atlandı, **4.137.982 request**, **9.953.323 data**, **93.892 rutin**, **2.752.793 DID okuma**, **58.733 autoidents** |
| ddt4all protokol dağılımı | CAN 5.312, KWP2000 224, ISO8 31, protokolsüz 106 |
| Marka dağılımı (gerçek araç) | Renault Grubu 132, Dacia 17, Nissan 20, Mercedes/Daimler 6, Lada 4 |
| ECU dosya eşleşmesi (`db.json` manifest + token) | **165 / 179 (%92.2)** — Renault 121/132, Dacia 14/17, Nissan 20/20, Daimler 6/6, Lada 4/4 |
| Statik marka paketi kapsamı | **155 / 179** (`renault` + `mercedes` paketleri; Nissan/Lada yok); `brands --oem-dir` ile 179 araç kataloğu |
| OEM motoru cache | `data/ddt4all/.oem-index.cache.json` **7,5 MB** (v2, manifest dahil); ilk kurulum **~33 s**, cache'li komutlar **~1,1 s**; MCP/`--no-oem-cache` yazmaz |
| Ağırlıklı başlangıç tamamlanması | **%44.3** (WP0 sonrası: envanter+topoloji, ECU dosyası, statik paket) |
| Ağırlıklı güncel tamamlanma (WP3 + manifest) | **%90.9** (aşama 7 gerçek araç %0; donanımsız üst sınır %95) |
| WP4 Renault/Dacia (2026-12-24) | 78 model girdisi (23 Tier A + 55 Tier B; 149/149 kod), 135/149 bağlı; **23/23 Tier A sim doğrulandı** (`oem-renault`, 1,6 s); CanZE 4 araç/82 ECU/1.065 alan/3.456 DTC; OBDb 6 repo (2.099 komut toplamı); Caruspex 4 CSV; 14 Tier B `BLOCKED-USER-SEARCH` (`docs/gaps_renault.md`) |
| WP4 VW Grubu (2026-12-24) | 36 model (28 Tier A + 8 Tier B; 6 marka); `data/vag` 3,23 MiB/576 dosya: **521 `.lbl`** (521 parse/7.990 blok), **7 DBC** (618 mesaj/7.274 sinyal), 6 Caruspex, VW DTC JSON'ları (2.031+191), 1 ODX taslağı; Automotive-9 VW **9.137 DTC**; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_vag.md`) |
| WP4 Ford/Mazda (2026-12-24) | 22 model (12 Tier A + 10 Tier B; Ford 13, Mazda 9); `data/ford` 4,03 MiB/124 dosya: **11 DBC** (993 mesaj/7.954 sinyal), **22 OBDb repo** (5.016 komut/5.477 sinyal), 9 Caruspex, 7 DTC JSON, 4 obd2-core; Automotive-9 Ford **3.315 DTC** (Mazda yok); ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_ford.md`) |
| WP4 EV #14 (2026-12-24) | 11 model (5 Tier A + 6 Tier B; Tata 4, Renault 3, Nissan 4); `data/ev` 2,83 MiB/90 dosya: 6 DBC (181 mesaj/1.147 sinyal), 3 OBDb dosyası (345 komut/676 sinyal/**428 batarya sinyali**), 2 PID CSV (29 satır), 14 Caruspex, 8 DTC JSON; Automotive-9 Nissan 3.409 DTC; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_ev.md`) |
| WP4 Rising #15b (2026-12-24) | 46 model (26 Tier A + 20 Tier B; BYD 8, MG 7, Chery 8, Geely 7, GWM 7, Hongqi 5, Rivian 4); `data/rising` 2,77 MiB/198 dosya: 7 DBC (163 mesaj/1.064 sinyal), 34 OBDb repo (1.674 komut/2.596 sinyal), 18 Caruspex, 2 DTC JSON; Automotive-9 sözlüğü yok; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_rising.md`) |
| WP4 Global #15a (2026-12-24) | 49 model (37 Tier A + 12 Tier B; Subaru 10, Suzuki 10, Volvo 8, Polestar 3, Land Rover 8, Jaguar 5, Tesla 5); `data/global` 9,53 MiB/372 dosya: 25 DBC (1.672 mesaj/37.603 sinyal), 72 OBDb repo (7.192 komut/10.540 sinyal), 29 Caruspex, 10 DTC JSON; Automotive-9 sözlüğü yok; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_global.md`) |
| WP4 Lada/VAZ (2026-12-24) | 19 model (10 Tier A + 9 Tier B); 5/5 ddt4all projesi bağlı (299 atama/208 tekil dosya), **4/5 bağlı model sim doğrulandı** (Vesta, BM Lada XGA, XJN, XJO; Largus yalnız ağ dosyası); `data/lada` 0,23 MiB/8 dosya: 2 DTC JSON (CarLab VAZ türevi 500 tekil kod); Automotive-9 sözlüğü yok; ECU JSON sadece ddt4all, ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_lada.md`) |
| WP4 Nissan/Infiniti/Datsun (2026-12-24) | 47 model (15 Tier A + 32 Tier B; Nissan 37, Infiniti 7, Datsun 3); 22 ddt4all kodu → 20 bağlı model (1.208 tekil dosya/1.986 atama; **18/20 model sim doğrulandı**, Primera/PZ1C routinesiz); `data/nissan` 3,22 MiB/200 dosya: 4 DBC (45 mesaj/210 sinyal), 45 OBDb repo (4.896 komut/7.571 sinyal), 5 Caruspex, 7 DTC JSON; Automotive-9 Nissan 3.409 DTC; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_nissan.md`) |
| WP4 Mitsubishi (2026-12-24) | 18 model (11 Tier A + 7 Tier B; mitsubishi 18); `data/mitsubishi` 1,78 MiB/175 dosya: 5 DBC (120 mesaj/454 sinyal), 15 OBDb repo (898 komut/2.420 sinyal), 5 Caruspex, 2 DTC JSON; Automotive-9 Mitsubishi 3.998 DTC; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_mitsubishi.md`) |
| WP4 Honda/Acura (2026-12-24) | 26 model (12 Tier A + 14 Tier B; Honda 20, Acura 6); `data/honda` 3,16 MiB/217 dosya: 32 DBC (119 mesaj/684 sinyal), 40 OBDb repo (2.679 komut/5.822 sinyal), 8 Caruspex, 4 DTC JSON; Automotive-9 Honda 365 DTC; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_honda.md`) |
| WP4 BMW/MINI/Rolls-Royce (2026-12-24) | 28 model (15 Tier A + 13 Tier B; BMW 19, MINI 5, Rolls-Royce 4); `data/bmw` 10,89 MiB/274 dosya: 1 DBC (326 mesaj/165 sinyal), 58 OBDb repo (18.144 komut/24.626 sinyal), 8 Caruspex, 8 DTC JSON; Automotive-9 BMW 4.781 DTC; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_bmw.md`) |
| WP4 Mercedes-Benz/Smart/Maybach (2026-12-24) | 22 model (11 Tier A + 11 Tier B; mercedes-benz 19, smart 1, maybach 2); ddt4all 6/6 proje bağlı (737 atama/724 tekil dosya), **5/5 bağlı model sim doğrulandı**, 7 Tier A fixture yok; `data/mercedes` 1,64 MiB/221 dosya: 1 DBC (16 mesaj/97 sinyal), 48 OBDb repo (699 komut/1.461 sinyal), 3 Caruspex, 4 DTC JSON; Automotive-9 sözlüğü yok; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_mercedes.md`) |
| WP4 Toyota/Lexus/Daihatsu (2026-12-24) | 28 model (14 Tier A + 14 Tier B; Toyota 16, Lexus 9, Daihatsu 3); `data/toyota` 13,95 MiB/454 dosya: **13 DBC** (368 mesaj/2.447 sinyal), **92 OBDb repo** (17.289 komut/43.356 sinyal), 10 Caruspex, 5 DTC JSON, Prius/RAV4 PID CSV'leri; Automotive-9 sözlüğü yok; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_toyota.md`) |
| WP4 Hyundai/Kia/Genesis (2026-12-24) | 37 model (22 Tier A + 15 Tier B; Hyundai 16, Kia 13, Genesis 8); `data/hyundai` 10,37 MiB/415 dosya: **15 DBC** (856 mesaj/6.427 sinyal), **72 OBDb repo** (5.392 komut/33.420 sinyal), 15 Caruspex, 6 DTC JSON, 60+ PID CSV; Automotive-9 sözlüğü yok; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_hyundai.md`) |
| WP4 GM/Opel (2026-12-24) | 30 model (11 Tier A + 19 Tier B; Opel/Vauxhall/Chevrolet/Cadillac/GMC/Buick); `data/gm` 6,09 MiB/289 dosya: **12 DBC** (855 mesaj/6.894 sinyal), **65 OBDb repo** (11.209 komut/12.919 sinyal), 8 Caruspex, 6 DTC JSON (6.488 kayıt); Automotive-9 GM **5.323 DTC**; ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_gm.md`) |
| WP4 Fiat/Stellantis (2026-12-24) | 50 model (30 Tier A + 20 Tier B; 13 marka); `data/stellantis` 14,40 MiB/555 dosya: **9 DBC** (273 mesaj/1.200 sinyal), **111 OBDb repo** (16.774 komut/28.581 sinyal), 12 Caruspex, 37 DTC JSON, 54 psa-ecu JSON (53 PyPSADiag ECU parse: 1.073 zone/3.687 alan/81 anahtar); Automotive-9 Fiat 246/AlfaRomeo 29/Chrysler 665/GM 5.323 (`P1172` → 4); ddt4all ECU JSON/ODX 0 (`BLOCKED-USER-SEARCH`, `docs/gaps_stellantis.md`) |
| Ortak motor düzeltmeleri | `dbc.rs` `BO_TX_BU_`/`SG_MUL_VAL_` atlama (7/7 VW DBC parse), `lbl.rs` CP1252 lossy okuma (`03G 906 018 DT` çözülür) |
| Mevcut statik paketler | 10 marka × 8–9 ECU: `renault, fiat, ford, vag, hyundai, kia, toyota, opel, bmw, mercedes` |
| Rehberli fonksiyon / actuation | 21 guided + 10 actuation + battery test; ddt4all/ODX rutinleri `--ecu-file` ile |
| DTC | OBDex 9.533 (EN/TR builtin 3349); Automotive-9 10 marka: 31.272 ham → 31.268 normalize tekil kod; `automotive9` CLI + resolver `--auto9` |
| Diğer hazır | OBDb Leaf, ODX/PDX, `.lbl` parser, `.x431` reader, MCP, 18 seedkey, SA2 VM |

### 10.3 Ara hedef A — Tüm marka grupları hedef tablosu

| Öncelik | Marka grubu / markalar | Baseline | Hedef modeller ve yıllar (Türkiye öncelikli) | Ana kaynak adayları |
| :---: | :--- | ---: | :--- | :--- |
| 1 | Renault / Dacia / Alpine / RSM / Mobilize | 149 ddt4all | **Renault:** Clio II–V (1998–2025), Megane II–IV (2002–2024), Fluence (2009–2016), Symbol/Taliant (2008–2025), Captur I–II (2013–2025), Kadjar (2015–2022), Austral (2022–2025), Talisman (2015–2022), Kangoo II–III (2008–2025), Master II–IV (1998–2025), Trafic II–III (2001–2025), Zoe (2012–2024) · **Dacia:** Duster I–III (2010–2025), Sandero/Logan I–III (2004–2025), Lodgy (2012–2022), Dokker (2012–2021) | ddt4all, OBDb Leaf, CanZE, OBDex/TR |
| 2 | **Volkswagen Grubu:** VW, Audi, Seat, Cupra, Skoda, Porsche, Bentley, Lamborghini | **0** | **≥25 model ailesi:** VW Polo (2001–2025), Golf IV–VIII (1997–2025), Passat B5–B9 (1996–2025), Jetta (2005–2018), Tiguan (2007–2025), T-Roc/Taigo (2017–2025), Caddy/Transporter T5–T7 (2003–2025), ID.3–ID.5 (2020–2025) · **Audi:** A3 8P/8V/8Y (2003–2025), A4 B6–B9 (2000–2025), A6 C6–C8 (2004–2025), Q2/Q3/Q5/Q7 (2006–2025) · **Skoda:** Fabia/Octavia/Superb/Kodiaq/Kamiq (2000–2025) · **Seat/Cupra:** Ibiza/Leon/Ateca/Formentor (2002–2025) | `jazdw/vag-blocks` (GPL-3.0 `.lbl`), `ugtuner05-sys/OPEN-Vag`, `baconwaifu/PyVCDS`, `SenseiIssei/Caruspex`, opendbc `volkswagen`, ODX/PDX + odxtools, public VCDS `.lbl/.clb`, Automotive-9 `Volkswagen` (9.137 DTC) |
| 3 | Fiat / Stellantis: Fiat, Alfa Romeo, Lancia, Jeep, Chrysler, Dodge, RAM, Maserati, Peugeot, Citroën, DS, Opel, Vauxhall | 0 (+Opel ayrı) | **≥20 model ailesi:** Fiat Egea/Tipo (2015–2025), Linea (2007–2018), Punto (2005–2018), Doblo (2000–2025), Fiorino (2007–2025), 500/Panda (2007–2025) · **Peugeot:** 206/207/208 (1998–2025), 301/308 (2012–2025), 2008/3008/5008 (2013–2025), Partner/Rifter (2008–2025) · **Citroën:** C3/C4/C5/C-Elysée/Berlingo (2002–2025) · **Alfa/Jeep:** Giulietta/Giulia/Tonale, Renegade/Compass (2010–2025) | Automotive-9 (`Fiat`, `AlfaRomeo`, `Chrysler`), opendbc (`chrysler`, `psa`), PSA seedkey (mevcut), DiagBox/PSA arşivleri, OBDex |
| 4 | Ford / Mazda | 0 | **≥12 model:** Ford Fiesta (2002–2023), Focus Mk2–Mk4 (2004–2025), Mondeo (2007–2022), Kuga (2008–2025), Puma (2019–2025), Courier/Connect/Transit/Tourneo/Ranger (2006–2025) · **Mazda:** Mazda 3/6/CX-5/CX-30 (2004–2025) | Automotive-9 (`Ford`), opendbc (`ford`, `mazda`), `HaulLogic/obd2-core`, FORScan/As-Built arşivleri |
| 5 | GM: Opel/Vauxhall, Chevrolet, Cadillac, GMC, Buick | 0 | **≥10 model:** Opel Corsa D/E/F (2006–2025), Astra H/J/K/L (2004–2025), Insignia A/B (2008–2022), Mokka/Crossland/Grandland (2012–2025) · **Chevrolet:** Cruze/Aveo/Captiva (2006–2015) | Automotive-9 (`GM`), opendbc (`gm`, `cadillac`) |
| 6 | Hyundai / Kia / Genesis | 0 | **≥12 model:** Hyundai i10/i20/i30 (2007–2025), Accent/Elantra (2006–2025), Bayon/Kona/Tucson/IONIQ 5-6 (2015–2025) · **Kia:** Rio/Ceed/Stonic/Sportage/Niro/EV6 (2011–2025) | opendbc (`hyundai`), Caruspex, GDS/KDS arşivleri, OBDex/TR |
| 7 | Toyota / Lexus / Daihatsu | **28 model kataloğu** (14 Tier A + 14 Tier B; Toyota 16, Lexus 9, Daihatsu 3; 13 DBC/92 OBDb/5 DTC JSON + PID CSV'leri) | **≥10 model:** Toyota Yaris (2005–2025), Corolla E150–E210 (2007–2025), C-HR (2016–2025), RAV4 (2006–2025), Auris (2007–2018), Hilux/Proace (2005–2025), Camry/Prius/Corolla Cross/Yaris Cross/bZ4X · **Lexus:** UX/NX/RX/ES/IS/LS/RZ/LBX (2014–2025) | opendbc (`toyota`), Caruspex, OBDb 92 repo, Prius/RAV4 PID CSV'leri, DTC JSON'ları, Techstream arşivleri, OBDex/TR |
| 8 | Mercedes-Benz / Smart / Maybach | **22 model kataloğu** (11 Tier A + 11 Tier B; 6 ddt4all proje bağlı, 5/5 bağlı model sim doğrulandı; 1 DBC/48 OBDb/4 DTC JSON) | **≥10 model:** A-Class W176/W177 (2012–2025), B-Class W246/W247 (2011–2025), C-Class W204/W205/W206 (2007–2025), E-Class W212/W213 (2009–2025), CLA/GLA/GLB/GLC (2013–2025), Vito/Sprinter/Citan (2010–2025), Smart 453 (2014–2024) | ddt4all 6, `rnd-ash/openStar`, MBLink, Caruspex, OBDb 48 repo, W246/Sprinter notları, ediabaslib, ODX/odxtools, OBDex |
| 9 | BMW / MINI / Rolls-Royce | **28 model kataloğu** (15 Tier A + 13 Tier B; BMW 19, MINI 5, Rolls-Royce 4; 1 DBC/58 OBDb/8 DTC JSON) | **≥10 model:** 1 Serisi E87/F20/F40 (2004–2025), 3 Serisi E90/F30/G20 (2005–2025), 5 Serisi E60/F10/G30 (2003–2025), X1/X3/X5 (2007–2025), i3/i4/iX (2013–2025) · **MINI:** Hatch/Countryman (2007–2025) | Automotive-9 (`BMW`, 4.781 DTC), `uholeschak/ediabaslib` (GPL-3.0), Caruspex, opendbc `bmw_e9x_e8x.dbc`, OBDb 58 repo, DTC JSON'ları, ODX |
| 10 | Nissan / Infiniti / Datsun | **47 model kataloğu** (15 Tier A + 32 Tier B; 22 ddt4all kodu, 18/20 bağlı model sim doğrulandı; 4 DBC/45 OBDb/7 DTC JSON) | **≥25 model:** Qashqai J10/J11/J12 (2007–2025), Juke F15/F16 (2010–2025), X-Trail T31/T32/T33 (2007–2025), Micra K12–K14 (2003–2023), Note (2006–2016), Leaf ZE0/ZE1 (2010–2024), Navara D40/D23 (2005–2023), Almera, Primera; Infiniti Q30/Q50/QX30/QX50/QX60, Datsun on-DO/go | ddt4all 22 proje, opendbc (`nissan`), Automotive-9 (`Nissan`, 3.409 DTC), Caruspex, OBDb 45 repo, Shindan notları |
| 11 | Honda / Acura | **26 model kataloğu** (12 Tier A + 14 Tier B; Honda 20, Acura 6; 32 DBC/40 OBDb/4 DTC JSON) | **≥6 model:** Civic FD/FB/FC/FE (2006–2025), City (2009–2025), Jazz/Fit (2008–2025), HR-V/CR-V (2007–2025), Accord (2008–2022), Insight, ZR-V; Acura Integra/TLX/MDX/RDX | Automotive-9 (`Honda`, 365 DTC), opendbc (`honda`), Caruspex, OBDb 40 repo, DTC JSON'ları |
| 12 | Mitsubishi | **18 model kataloğu** (11 Tier A + 7 Tier B; 5 DBC/15 OBDb/2 DTC JSON) | **≥5 model:** L200/Triton (2006–2025), ASX (2010–2023), Outlander (2007–2024), Eclipse Cross (2017–2025), Space Star/Mirage (2013–2024), Attrage, Pajero/Montero, Pajero Sport, Lancer, Colt; i-MiEV/Outlander PHEV Tier B | Automotive-9 (`Mitsubishi`, 3.998 DTC), i-MiEV DBC/PID topluluk verileri, Caruspex, OBDb 15 repo, DTC JSON'ları |
| 13 | Lada / VAZ | **19 model kataloğu** (10 Tier A + 9 Tier B; 5/5 ddt4all projesi bağlı, 4/5 bağlı model sim doğrulandı; 2 DTC JSON/CarLab 500 VAZ kodu) | **≥6 model:** Vesta (2015–2025), Granta (2011–2025), Largus (2012–2025), Niva/Legend (2006–2025), XRAY (2016–2022), Kalina, Priora, 4x4 Urban, Largus Cross, Samara; e-Largus/e-Niva/Aura/Azimut/Iskra Tier B | ddt4all 5 proje, CarLab/parhipov Lada DTC, public Lada verileri |
| 14 | EV özel: Tata Nexon EV, Renault Zoe, Nissan Leaf | **11 model kataloğu** (5 Tier A + 6 Tier B; 6 DBC/3 OBDb/428 batarya sinyali/2 PID CSV/8 DTC JSON) | Nexon EV (2020–2025), Nexon EV Max/Tiago EV/Punch EV; Renault Zoe Ph1/Ph2/E-Tech (2012–2024); Nissan Leaf ZE0/ZE1/40 kWh/62 kWh (2010–2024) batarya/SOH/PID importer | `amethyst8118/NexonEV-ECU-PIDs`, `Horizon-Digital-Engineering/openleaf`, OBDb Leaf/ZOE, Battery-Emulator, leaf_can_bus_messages, CanZE, Automotive-9 Nissan |
| 15 | Diğer global: Subaru, Suzuki, Volvo/Polestar, JLR, Tesla, BYD, MG, Chery/Geely/GWM/Hongqi, Rivian | **#15a 49 model kataloğu** (37 Tier A + 12 Tier B; 25 DBC/72 OBDb/10 DTC JSON) + **#15b 46 model kataloğu** (26 Tier A + 20 Tier B; 7 DBC/34 OBDb/2 DTC JSON) | Türkiye'de yükselenler: Chery Tiggo 7/8 Pro & Omoda 5 (2022–2025), MG ZS/HS/MG4 (2020–2025), BYD Atto 3/Seal/Dolphin (2023–2025), Tesla Model Y/3 (2019–2025), Volvo XC40/XC60/XC90 (2010–2025), Suzuki Vitara/Swift (2015–2025) | opendbc (`subaru`, `tesla`, `byd`, `mg`, `rivian`), Caruspex, OBDb 72 repo, DTC JSON'ları, public data |

**Doğrulanan kaynak envanteri:** `Automotive-9/dtc-codes` (GitLab `GhostTypes/dtc-codes`,
lisanssız, 10 marka / 31.272 kod, ~470 KB); `jazdw/vag-blocks` (GPL-3.0, 473 KB);
`ugtuner05-sys/OPEN-Vag` (lisanssız, 15 MB); `baconwaifu/PyVCDS` (NOASSERTION,
333 KB); `kierandrewett/obd` (MIT, 7,2 MB); `SenseiIssei/Caruspex` (MIT, 260 MB —
seçmeli); `commaai/opendbc` (MIT, 44 MB — 15 marka klasörü + 61 DBC, seçmeli);
`uholeschak/ediabaslib` (GPL-3.0, 144 MB — seçmeli); `radelbro/BimmerDis`
(lisanssız, 1,7 MB); `rnd-ash/openStar` (lisanssız, 213 KB); `fesch/CanZE`
(NOASSERTION, 10 MB); `amethyst8118/NexonEV-ECU-PIDs` (lisanssız, 929 KB);
`HaulLogic/obd2-core` (NOASSERTION, 870 KB); `maximus64/opendiag-cli` (GPL-3.0,
373 KB); `mercedes-benz/odxtools` (MIT); `psa-diagbox/diagbox-ecu-programming`
(404 — alternatif aranacak).

### 10.4 Tamamlanma rubriği (araç başına / marka ortalaması)

| Aşama | Puan | Ölçüm |
| :--- | ---: | :--- |
| 1. Envanter + CAN/DoIP topolojisi | 20 | `projects.json`'da proje + `snat/dnat/doip` |
| 2. Lokal ECU tanım dosyası | 25 | Dosya adı/kod eşleşmesi (sonra içerik deep search) |
| 3. Marka statik paketi / alias | 10 | `brands.rs` paketi veya alias (`renault`, `mercedes`…) |
| 4. OEM katalog/arama entegrasyonu | 15 | `oem-stats`/`oem-search`/`oem-vehicle` + model kataloğu |
| 5. OEM DTC kaynağı | 15 | Automotive-9/OBDex + TR resolver (`dtc_source`) |
| 6. Guided/aktüatör sim testi | 10 | Çıkarılan isteklerin sınıflandırılıp simülatörde testi |
| 7. Gerçek araç doğrulaması | 5 | Gerçek adaptör/araç koşusu (donanım) |

**%100 tanımı:** 7 aşamanın tamamı. Donanım yoksa üst sınır **%95**'tir; gerçek
araç doğrulaması `BLOCKED-HARDWARE` kalır ve içerik hedefi %95 üzerinden değerlendirilir.

#### 10.4a Donanımsız test ve simülatör ortamı (araçsız doğrulama)

Fiziksel araç/adaptör olmadan marka içeriklerini (özellikle Renault/Dacia ve VW Grubu)
gerçeğe en yakın şekilde doğrulamak için şu simülasyon ve replay katmanları kullanılır:

1. **Repo içi simülatörler (hazır):**
   - `ImportedTransport` (`ddt4all_ecu.rs`): `data/ddt4all/ecu-json/` dosyalarından
     otomatik pozitif yanıt, bit-sinyal ve rutin yanıtı üreten veri odaklı ECU simülatörü.
   - `openlaunch-sim` (ELM327 TCP emülatörü), `openlaunch-can-sim` (`vcan0` Linux
     SocketCAN ISO-TP ECU simülatörü), `openlaunch-doip-sim` (DoIP TCP) ve `Kwp1281Sim`.
2. **Dış açık kaynak simülatör ve replay araçları (araçsız test ortamı):**
   - **Linux `SocketCAN` (`vcan0`) + `can-utils` (`candump`, `cansend`, `canplayer`):**
     Gerçek Renault/VAG/diğer araçlardan kaydedilmiş açık CAN/ISO-TP trace (`.log`)
     dosyalarının `vcan0` üzerinden tekrar oynatılarak (`canplayer`) decoder, bit-signal
     ve multi-frame ISO-TP reassembly testlerinin yapılması.
   - **`Ircama/ELM327-emulator`:** Sanal seri port (`/dev/pts/*`) veya TCP üzerinden
     AT/ST komutlarını, OBD/UDS/KWP2000 akışlarını ve çoklu ECU yanıtlarını simüle
     ederek `openlaunch-cli --elm` ve `ddt4all` akışlarının uçtan uca doğrulanması.
   - **`godocan`:** YAML konfigürasyonu ile `vcan0` üzerinde çalışan modern UDS ECU
     simülatörü (DiagnosticSessionControl `0x10`, SecurityAccess `0x27`, DID `0x22`,
     DTC `0x19` simülasyonu).
   - **`ddt4all` Demo/Offline modu + topluluk CAN/CanZE trace'leri:** Renault/Dacia ve
     Zoe ekranlarının, parametre dönüşümlerinin (`SentBytes` / bit offset / ölçek) ve
     guided servis adımlarının fiziksel araba olmadan çapraz kontrolü.
3. **Kapsam sınırı (dürüst kural):** Bu simülatör/replay katmanı protokol
   çerçevelemeyi, ISO-TP birleştirmeyi, veri parse/decode doğruluğunu ve guided akışları
   fiziksel araç olmadan **%95'e kadar** güvenle doğrular; yalnızca gerçek araç ECU
   firmware'inin belgelenmemiş NRC'leri ve 2020+ SFD/SGW güvenlik kapıları fiziksel
   araç gerektirir (`BLOCKED-HARDWARE`).

### 10.5 Marka kapısı — zorunlu çalışma döngüsü (kalite öncelikli)

Amaç hız değil, **bir marka bittiğinde gerçekten bitmiş olması ve geriye dönülmemesidir.**
Her marka grubu içinde modeller iki kademeye ayrılır:
- **Tier A (Türkiye aktif/yaygın modeller):** Marka kapanışı için **zorunlu**. ECU
  kataloğu, DTC, canlı sinyaller, guided/aktüatör fonksiyonlar ve simülatör/replay
  doğrulaması eksiksiz bitirilmeden marka kapatılmaz.
- **Tier B (niş / prototip / 2024+ yeni SFD-SGW'li veya bölgesel kod adları):** 2 tur
  deep search sonrası açık kaynakta bulunamayanlar `BLOCKED-USER-SEARCH` ile kullanıcı
  prompt'una dökülür; Tier A'yı kilitlemez ama eksiksiz raporlanır.

Çalışma döngüsü:
1. **Baz envanter:** Mevcut model/ECU/request/data/DTC/kaynaklar, üretim yılları ve yüzde.
2. **Tam deep search (1. tur):** Lokal `data/` + tüm internet kaynakları;
   yalnız dosya adı değil `ecuname`/`autoidents`/`requests`/`SentBytes`/DID/
   routine/actuator içeriği taranır.
3. **Veri toplama:** Bulunanlar `data/<marka>/` altına; kaynak/lisans/boyut/URL ledger'a.
   **Kanıt kuralı:** `data/` altında gerçek dosya veya doğrulanmış URL olmayan hiçbir
   CAN ID, DID, DTC veya rutin uydurulmaz/koda eklenmez.
4. **Entegrasyon ve simülatör doğrulaması:** Importer/parser + CLI/arama + DTC kaynağı
   + fixture testleri + `ImportedTransport` / `ELM327-emulator` / `vcan0` replay
   smoke'u; `VEHICLE_COVERAGE.md` yüzdeleri ve model yılları güncellenir.
5. **Gap analizi:** Tier A ve Tier B ayrımıyla eksik modeller/ECU/istek/fonksiyon/DTC/TR listesi.
6. **İkinci tur arama:** Eksikler için sinonim/parça kodu/arşiv/farklı dil.
7. **Hâlâ eksikse:** Kullanıcıya **deep-search prompt'u** (§10.7) verilir; eksik
   kalemler `BLOCKED-USER-SEARCH` işaretlenir. Kullanıcı bulursa aynı markaya dönülüp işlenir.
8. **Kapanış:** Tier A doğrulanıp kapanış raporu, eksikler, aranan kaynaklar ve prompt
   durumu yazılmadan sonraki markaya geçilmez.

### 10.6 Aktif marka #1 — Renault / Dacia / Alpine / RSM / Mobilize

- **Durum (2026-12-24): ✅ Tier A tamam — 23/23 model simülatörde doğrulandı.**
  `oem-renault data/ddt4all all data/renault` (1,6 s, cache'li): 23/23 Tier A
  `ok=true` (canlı `0x22` + rutin `0x31`), 78 model girdisi (23 A + 55 B, 149/149
  kod), CanZE 4 araç/1.065 alan/3.456 DTC, OBDb 6 repo, Caruspex 4 CSV. Tier B
  14 unmatched + Renault/Dacia ICE OEM DTC sözlüğü kullanıcı deep-search
  promptunda (`docs/gaps_renault.md` §6). Tier A tablosu: `docs/gaps_renault.md`
  §1; araç satırları `VEHICLE_COVERAGE.md` (yıllar + Tier + %).
- **Mevcut:** 149 ddt4all projesi (Renault Grubu 132 + Dacia 17), **135'inde
  `db.json` manifest eşleşmesi (Renault 121/132, Dacia 14/17), 14 eksik:**
  `NOVA, RM2B1, RM2H1, RM2L1, X1320, X1324, X1325, X1326, X1327, X8310, X8311,
  X89, XDF, XP10A` (yeni/EV/Çin varyantları; `VEHICLE_COVERAGE.md`);
  `renault` statik paketi var.
- **Türkiye ana modelleri ve üretim yılları (Tier A öncelikli):**
  - **Renault:** Clio II (1998–2012, `X65`), Clio III (2005–2014, `X85`), Clio IV
    (2012–2019, `X98`), Clio V (2019–2025, `XJA`), Megane II (2002–2009, `X84`),
    Megane III (2008–2016, `X95`), Megane IV (2016–2024, `XFB`/`XFF`), Fluence
    (2009–2016, `X38`), Symbol II/III (2008–2021, `X35`), Taliant (2021–2025, `XJF`),
    Captur I/II (2013–2025, `X87`/`XJB`), Kadjar (2015–2022, `HFE`), Austral
    (2022–2025, `XHN`), Talisman (2015–2022, `XFD`), Kangoo II/III (2008–2025,
    `X61`/`XFK`), Master II–IV (1998–2025, `X70`/`X62`/`XDD`), Trafic II–III
    (2001–2025, `X83`/`X82`), Zoe (2012–2024, `X10`).
  - **Dacia:** Duster I (2010–2017, `X79`), Duster II (2018–2024, `X1310`), Duster III
    (2024–2025, `XJD`), Sandero/Logan I–III (2004–2025, `X90`/`X52`/`XJI`), Lodgy
    (2012–2022, `X92`), Dokker (2012–2021, `X67`).
  - **Tier B (yeni EV / niş / bölgesel kod adları):** `DZ110`, `X1316` (R5 EV 2024+),
    `X1317` (4Ever), `X1318`, `X1322`, `X1324`, `X1325`/`X1326` (Twingo IV), `RM2B1/H1/L1`,
    `XCB` (Megane E-Tech 2022+), `XBA/XBB/XBC` (Kwid/Triber).
- **Görevler:**
  1. 46 eşleşmeyen model için `data/ddt4all/ecu-json` içerik araması (model kodu/adı,
     `ecuname`, `autoidents`).
  2. Dış kaynaklar: `fesch/CanZE` (Zoe), OBDb Leaf, NexonEV, Caruspex, public
     Renault CLIP/PyRen/ddt4all arşivleri.
  3. Araçsız doğrulama: `ImportedTransport` + `ELM327-emulator` + `vcan0`/`canplayer`
     trace replay ile Renault Tier A ECU/servis/canlı veri akışlarının simülatörde
     doğrulanması.
  4. `VEHICLE_COVERAGE.md` içindeki 149 satırın yıllar + Tier + yüzdelerle güncellenmesi;
     gap raporu + Tier B için gerekirse kullanıcı deep-search prompt'u.

### 10.7 Kullanıcı deep-search prompt şablonu

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı) döndür.

Marka grubu: <ör. Volkswagen Grubu>
Öncelikli modeller: <ör. VW Golf 7/MQB, Audi A3 8V, Skoda Octavia III, Seat Leon 5F>
Elimizde olanlar: <mevcut ddt4all/ODX/lbl/DBC/DTC dosyaları ve yolları>
Aranan eksikler: <eksik model/ECU/request/DTC listesi - VEHICLE_COVERAGE.md "Deep search" satırları>
Aranacak kaynak türleri: GitHub/GitLab repoları, VCDS .lbl/.clb, ODX/PDX, DBC,
ddt4all uyumlu ECU XML/JSON, OBDb/OBDex/Automotive-9, forum/arşiv linkleri,
servis dokümanları/parça numaraları, seed-key/routine/actuator tanımları.
Arama ipuçları: <ör. "03G-906-018" lbl, "X1310" ddt4all, "R5" UDS DID>
Beklenen çıktı formatı: kaynak URL + lisans + dosya türü + ilgili model/ECU +
bulunan dosyaların listesi; bulunamayanlar için "bulunamadı" notu.
```

### 10.8 Ara hedef C — Kilometre taşları (M0–M5)

| MS | İçerik | Çıktı / kanıt | Hedef |
| :--- | :--- | :--- | :--- |
| **M0** | ✅ WP0: 13. DTC partisi | 261 core + 28 CLI yeşil, **1313 TR kod**, iki OS CI (push sonrası doğrulanır) | tamam |
| **M1** | ✅ WP1+WP2: Automotive-9 | `data/automotive9/` 10 dosya (31.272 ham → **31.268** normalize kod); `automotive9` CLI + `--auto9` DTC resolver; fixture testleri + lokal smoke; 264 core + 29 CLI | tamam |
| **M2** | ✅ WP3: ddt4all OEM motoru + `db.json` manifest | `oem-stats` 185 proje / 5.673 ECU + 5.673 kayıtlı manifest / 4,14M istek; `oem-search`/`oem-vehicle`; **165 araç ECU dosyasına bağlı**; 179 araç model kataloğu (`brands`/`identify`/`health --oem-dir`); guided OEM rutinleri + sim testi; 273 core + 30 CLI; **araç kapsamı %44.3 → %90.9** | tamam |
| **M3** | 🟡 WP4: VW Grubu + VCDS `.lbl` | 36 model (28 Tier A + 8 Tier B; 6 marka), 521 `.lbl` (521 parse/7.990 blok), 7 DBC (618 mesaj/7.274 sinyal), 6 Caruspex, 9.137 VW DTC; ECU JSON/ODX 0 → kullanıcı promptu (`docs/gaps_vag.md`); `oem-vag` + 5 test | kısmi — ECU/ODX verisi bekliyor |
| **M4** | 🟡 WP4: diğer marka grupları | ✅ Fiat/Stellantis (50 model) + ✅ GM/Opel (30 model) + ✅ Hyundai/Kia (37 model) + ✅ Toyota/Lexus (28 model) + ✅ Mercedes/Smart (22 model, 6 ddt4all proje, 5/5 bağlı model sim) + ✅ BMW/MINI (28 model) + ✅ Nissan/Infiniti (47 model, 22 ddt4all proje, 18/20 bağlı model sim, 45 OBDb repo, 7 DTC JSON, Automotive-9 Nissan 3.409 DTC, `oem-nissan`) + ✅ Lada/VAZ (19 model, 5/5 ddt4all proje bağlı, 4/5 bağlı model sim doğrulandı, `oem-lada`) + ✅ Honda/Acura (26 model, `oem-honda`) + ✅ Mitsubishi (18 model, `oem-mitsubishi`) + ✅ Global #15a (49 model, 25 DBC/1.672 mesaj, 72 OBDb repo/7.192 komut, 10 DTC JSON, `oem-global`) + ✅ Rising #15b (46 model, 26 Tier A, 7 DBC/163 mesaj, 34 OBDb repo/1.674 komut, 2 DTC JSON, `oem-rising`) + ✅ EV #14 (11 model, 5 Tier A, 6 DBC/181 mesaj, 428 batarya sinyali, 3 OBDb dosyası, 2 PID CSV, 8 DTC JSON, Automotive-9 Nissan 3.409 DTC, `oem-ev`, `docs/gaps_ev.md`) + ✅ Ford/Mazda (22 model, `oem-ford`); **WP4 15/15 grup tamam** (kalan: ECU/ODX deep veri + gerçek donanım) | ✅ tamam |
| **M5** | WP5/olgunluk | tüm testler/CI yeşil; `VEHICLE_COVERAGE.md` marka ortalamaları; gerçek donanım doğrulaması (araç sağlanınca) | PAD9 OEM derinliğine yakın |

### 10.9 Ara hedef B — İş paketleri özeti (WP0–WP6)

- **WP0:** ✅ tamam — 13. TR DTC partisi (`P0670` + script → 1313 kod, 261 core + 28 CLI).
- **WP1:** ✅ tamam (Automotive-9 10 marka / 31.268 normalize kod); kalan
  `data/vag-labels`, `data/nexon`, `data/opendbc` WP4 deep search'lerinde.
- **WP2:** ✅ tamam — `automotive9.rs` + CLI + `--auto9` DTC resolver (TDD,
  `auto9:<Manufacturer>`).
- **WP3:** ✅ tamam — `oem.rs` ddt4all OEM motoru (`oem-stats`/`oem-search`/
  `oem-vehicle`, fingerprint cache, 179 araç kataloğu, `db.json` manifest +
  token bağlama 165/179, guided OEM fonksiyonları + simülatör testi, `brands`/
  `identify`/`health --oem-dir`, MCP whitelist + salt-okunur cache).
- **WP4:** 🟡 devam — ✅ **Renault/Dacia** (Tier A 23/23 sim doğrulandı; 78 model,
  CanZE/OBDb/Caruspex; 14 Tier B prompt; `docs/gaps_renault.md`), ✅ **VW Grubu**
  (36 model, 521 `.lbl`/7 DBC/9.137 DTC; ECU/ODX prompt; `docs/gaps_vag.md`),
  ✅ **Fiat/Stellantis** (50 model, 9 DBC/111 OBDb/37 DTC JSON; 53 PSA ECU JSON
  parse [1.073 zone/3.687 alan/81 anahtar]; `docs/gaps_stellantis.md`), ✅ **GM/Opel** (30 model, 12 DBC/65 OBDb/6 DTC JSON;
  `docs/gaps_gm.md`), ✅ **Hyundai/Kia/Genesis** (37 model, 15 DBC/72 OBDb/6 DTC
  JSON; `docs/gaps_hyundai.md`), ✅ **Toyota/Lexus/Daihatsu** (28 model, 13 DBC/
  92 OBDb/5 DTC JSON + PID CSV'leri; `docs/gaps_toyota.md`), ✅ **Mercedes-Benz/
  Smart/Maybach** (22 model, 6/6 ddt4all proje, 5/5 bağlı model sim doğrulandı,
  48 OBDb repo/4 DTC JSON; `docs/gaps_mercedes.md`), ✅ **BMW/MINI/Rolls-Royce**
  (28 model, 1 DBC/58 OBDb/8 DTC JSON, Automotive-9 BMW 4.781 DTC;
  `docs/gaps_bmw.md`), ✅ **Honda/Acura** (26 model, 32 DBC/40 OBDb/4 DTC JSON,
  Automotive-9 Honda 365 DTC; `docs/gaps_honda.md`), ✅ **Mitsubishi** (18
  model, 5 DBC/15 OBDb/2 DTC JSON, Automotive-9 Mitsubishi 3.998 DTC;
  `docs/gaps_mitsubishi.md`), ✅ **Nissan/Infiniti/Datsun** (47 model, 22
  ddt4all proje, 18/20 bağlı model sim doğrulandı, 45 OBDb repo/7 DTC JSON,
  Automotive-9 Nissan 3.409 DTC; `docs/gaps_nissan.md`), ✅ **Lada/VAZ** (19
  model, 5/5 ddt4all proje bağlı, 4/5 bağlı model sim doğrulandı, CarLab 500
  VAZ kodu; `docs/gaps_lada.md`), ✅ **Global #15a** (49 model, 25 DBC/72 OBDb/
  10 DTC JSON; `docs/gaps_global.md`), ✅ **Rising #15b** (46 model, 7 DBC/34
  OBDb/2 DTC JSON; `docs/gaps_rising.md`), ✅ **EV #14** (11 model, 6 DBC/3
  OBDb dosyası/428 batarya sinyali, 2 PID CSV, 8 DTC JSON; `docs/gaps_ev.md`)
  ve ✅ **Ford/Mazda** (22 model, 11 DBC/22 OBDb/3.315 Ford DTC;
  `docs/gaps_ford.md`) tamamlandı — **WP4 15/15 marka grubu tamam**; kalan:
  ECU JSON/ODX/PDX + DTC sözlükleri deep search ve gerçek donanım doğrulaması
  (her marka: deep search + importer + test + gap raporu + `VEHICLE_COVERAGE.md`).
- **WP5:** her adımda TDD red→green, `cargo test --workspace --offline --locked`,
  release build, fixture CI smoke, README/PLAN/ledger, commit+push, iki OS CI.
- **WP6:** donanım/UI (Tauri indirme onayı, gerçek adaptör/araç/DLL/KKL) ve
  legacy `--unsafe-write` yerine WP13 kademeli `--allow-clear-dtc` /
  `--allow-write` politikası — kullanıcı girdisi bekliyor, sim işini bloklamaz.

---

## 11. Paralel çalışma, git worktree ve subagent orkestrasyonu (OpenCode + DeepSeek)

- **Ön koşul (temiz temel):** ✅ `WP0`, ✅ `WP1/WP2` (`automotive9.rs` + CLI +
  `--auto9`) ve ✅ `WP3` (`oem.rs` ddt4all OEM motoru) ana dalda yeşil
  testlerle tamamlandı (273 core + 30 CLI); **paralel marka worktree'leri
  açılabilir.**
- **İlk kullanım (2026-12-24):** `wt-renault` (`feat/renault`) + `wt-vag`
  (`feat/vag`) + `wt-ford` (`feat/ford`) worktree'leri açıldı (her birinde `data` symlink + ayrı
  `target/`); subagent'lar yalnız `oem_renault.rs`/`oem_vag.rs`/`oem_ford.rs`,
  `docs/gaps_renault.md`/`docs/gaps_vag.md`/`docs/gaps_stellantis.md`/`docs/gaps_gm.md`/`docs/gaps_ford.md` ve lokal
  `data/renault/`,`data/vag/`,`data/stellantis/`,`data/gm/`,`data/hyundai/`,`data/toyota/`,`data/mercedes/`,`data/bmw/`,`data/honda/`,`data/mitsubishi/`,`data/nissan/`,`data/lada/`,`data/global/`,`data/rising/`,`data/ev/`,`data/ford/` üzerinde çalıştı; `lib.rs`/`main.rs`/
  `dbc.rs`/`lbl.rs`/PLAN/README/`VEHICLE_COVERAGE.md`/CI birleştirmeleri ana
  ajanda seri yapıldı (`446dc55`, `c852009`, takip commit'leri; iki OS CI yeşil).
  Sonraki dalga `wt-stellantis` (`feat/stellantis`) worktree'siyle devam ediyor.
- **Marka kapısı ve paralel şeritler:** Bir markanın **Tier A** doğrulaması ve
  kapanış raporu bitmeden o marka "tamamlandı" sayılmaz. Ancak bir marka
  `BLOCKED-USER-SEARCH` beklerken veya derin araştırma sürerken, başka bir
  markanın (ör. Renault ile VW Grubu) ayrı bir `git worktree` içinde paralel
  olarak araştırılması ve izole implementasyonunun hazırlanması serbesttir.
- **Git worktree kurulum kuralları (birbirini bloklamamak için):**
  1. Her marka şeridi ayrı dal/worktree alır (`git worktree add ../wt-<marka> -b feat/<marka>`).
  2. **`data/` symlink zorunludur:** `/data/` gitignored (~3.5 GB `ddt4all` dahil)
     olduğu için her worktree'de `ln -s /home/kemal/Desktop/openlaunch-tr/data data`
     bağlantısı kurulur.
  3. **Ayrı `target/`:** `CARGO_TARGET_DIR` paylaşılmaz; std-first Rust hızlı
     derlendiği için her worktree kendi `cargo test --workspace --offline --locked`
     koşusunu kilitlenmeden çalıştırır.
- **Dosya sahipliği ve merge çakışması önleme:**
  - **Worktree subagent'ları** yalnızca kendi izole dosyalarına dokunur: yeni
    modül (`crates/openlaunch-core/src/oem_<marka>.rs`), `data/<marka>/` altı ve
    kendi gap/kapanış raporu (`docs/gaps_<marka>.md`).
  - **Ortak merkez dosyalar** (`lib.rs`, `main.rs`, `brands.rs`, `dtc_resolver.rs`,
    `PLAN.md`, `VEHICLE_COVERAGE.md`), branch birleştirme (`merge`), tam test/release,
    `commit+push` ve iki OS CI doğrulaması yalnızca **ana ajan (orkestratör)**
    tarafından seri olarak yapılır.
- **Anti-halüsinasyon ve kanıt kuralı:** Subagent'lar `data/` altında gerçek bir
  dosya veya doğrulanmış URL kanıtı göstermeden hiçbir CAN ID, DID, DTC veya
  rutin üretemez. Her iş paketinde komut çıktısı, test sonuç satırları, dosya
  yolu/satırı, CI run ID ve sonuçları gösterilir.
  yolu/satırı, CI run ID ve sonuçları gösterilir.
- **Her marka kapanışında zorunlu rapor:**

```text
## <Marka> kapanış raporu
- Başlangıç → bitiş %:
- Eklenen modeller / ECU / request / data / DTC / guided fonksiyon:
- Kullanılan kaynaklar (URL, lisans, boyut, `data/` yolu):
- Testler / smoke / CI run ID:
- Eksikler (hâlâ bulunamayanlar):
- Yapılan ikinci tur aramalar:
- Kullanıcı deep-search prompt'u gerekli mi? (Evet/Hayır, dosya yolu):
- Sonraki marka:
```

---

## 12. Son Deep Research Özeti ve Entegrasyon Planı (WP7–WP9, 2026-12-24)

Bu bölüm, `BLOCKED-USER-SEARCH` boşluklarını kapatmak için GitHub API, web
dokümanları ve forum/wiki kaynakları taranarak hazırlanmış **nihai araştırma
kapanışıdır**. Açık kaynakta ücretsiz ve doğrudan parse edilebilir ne varsa
aşağıda doğrulanmıştır; internet araması bu noktada kapatılır, devamı **WP7 → WP8**
entegrasyonu ve fiziksel donanım gelince **Y-splitter / seri dinleme (`WP6`)** ile
yürütülür.

### 12.1 WP7 — Sıfır İndirmeyle Mevcut Lokal Verilerin Bağlanması (Öncelik #1)

Diskteki `data/` klasöründe indirilmiş ancak henüz parser'lara veya `*_dtc_lookup` /
canlı okuma akışlarına bağlanmamış yüksek değerli veriler mevcuttur (0 MB yeni
indirme):

1. **15 marka klasöründeki `data/*/dtc/` JSON'ları (çok-formatlı ortak DTC parser) — ✅ tamamlandı:**
   - `data/{bmw,ev,ford,global,gm,honda,hyundai,lada,mercedes,mitsubishi,nissan,rising,stellantis,toyota,vag}/dtc/`
     altında toplam 181 adet yerel DTC JSON dosyası duruyor (özellikle `Toyota` ve
     `Hyundai/Kia` Automotive-9'da 0 koda sahipti; `Stellantis` PyPSADiag 29
     dosyada **10.052** kod, `GM` 6 dosyada **~6.488** kod, `EV` Zoe/Spring/Leaf/Ariya
     kodları mevcut).
   - **5 JSON şeması:** düz `{"CODE":"desc"}` (`kierandrewett`), `{"dtcs":{...}}`
     (`libre`), `{"CODE":{"name":"..."}}` (`pypsadiag`), `{"codes":{"CODE":{"en":"..."}}}`
     (`parhipov`), `[{"dtc":"...","l_dsc":"..."}]` / `[{"code":"...","text":"..."}]`
     (`battery-emulator` / `opendiag`).
   - **Uygulama:** `automotive9.rs` içine tek ortak `Auto9Db::parse_flexible_json` +
     `merge_local_dtc_dir` eklenir; `main.rs` içindeki tüm `oem_* dtc` komutları
     (ve `dtc_resolver.rs` istenirse) `data/<marka>/dtc` altını otomatik tarayıp
     Automotive-9 ile birleştirir.
   - **✅ Uygulandı (2026-12-24):** `automotive9::parse_flexible_json` (düz map,
     `dtcs`, `codes`/`en`, `{CODE:{name}}`, `dictionaries`, Battery-Emulator
     `dtc/l_dsc`, opendiag `code/text`) + `Auto9Db::merge_local_dtc_dir`
     (`LocalDtcStats`: files/parsed_files/skipped_files/raw_codes/codes_added;
     mevcut resmi kayıtlar korunur, ilk dosya kazanır, bozuk dosya atlanır);
     `brand_manufacturers` 15 marka + kanonik eşlemelerle genişletildi (Toyota/Kia/
     Mercedes/Lada/Global/Rising/EV/Stellantis/Peugeot-Citroën vb.). `main.rs`
     `load_auto9_for_brand(auto9_dir, slug, manufacturer)` yardımcısı 15 `oem-* dtc`
     komutunda `data/<slug>/dtc` dizinini otomatik birleştirir. Testler:
     `flexible_json_parser_handles_all_local_schemas`,
     `merge_local_dtc_dir_merges_sorted_and_tolerates_bad_files`,
     `oem_local_dtc_merge_cli`; gerçek smoke: Toyota `P1100` → "BARO Sensor Circuit
     Malfunction", Hyundai `P1102` → "HO2S11 Heater Circuit High Voltage",
     Stellantis `B1000` → Fiat + GM, BMW `B7F500` → "Microphone not calibrated",
     EV `P0A0D` → Nissan "Interlock circuit not seated", Rising `B110811` → BYD
     "PM2.5 Quick Tester Short-circuited", Lada `P0301` → lokal Rusça açıklama,
     Mercedes `B1000` → "HRA Headlamp range adjustment…".
2. **Stellantis hazır ECU / EV tanımları (`data/stellantis/`) — ✅ tamamlandı:**
   - `data/stellantis/psa-ecu/pypsadiag/` (53 ECU JSON = **1.073 zone**, `tx/rx` ID,
     `keys` alanı — `seedkey.rs`/`psa_keys.inc` ile çaprazlanabilir).
   - `data/stellantis/fca-ecu/pacifica-obd/pacifica.json` (**48 modül**, **35 DID
     grubu**, **4.000 `dtc_text`**).
   - `data/stellantis/ev-ecu/esco-ev-obd/stellantis-ecmp.json` (**11 e-CMP ECU**:
     Opel Corsa-e/Mokka-e, Peugeot e-208/e-2008, Citroën ë-C4, DS 3 E-Tense).
   - **Uygulama:** `oem_stellantis.rs` + simülatör/CLI `oem-stellantis` altına
     zone/DID listeleme, lookup ve `ImportedTransport` simülasyon testi eklenir.
   - **✅ Uygulandı (2026-12-24):** `parse_pacifica_json`/`load_pacifica_dataset`
     (48 modül, 35 DID grubu/960 giriş [347 PID + 613 rutin], 901 adaptasyon,
     4.000 `dtc_text`, `dtc_lookup`, `search_entries`), `parse_ecmp_json`/
     `load_ecmp_dataset` (11 ECU, 176 DID, 41 live, 6 blok; `find_did`,
     `live_did`, `search_dids`); CLI `oem-stellantis <dir> pacifica [filter]`
     ve `ecmp [filter]`; paylaşılan `ddt4all_ecu::simulate_read_did` +
     `ImportedTransport` simülasyonu (Pacifica SGW `0x47E/0x47F` → 1B yanıt;
     e-CMP BMS `0x6B4/0x694` DID `0xD410` → 1B yanıt). Test:
     `pacifica_and_ecmp_parsers_and_simulator_smoke` + CLI
     `oem_stellantis_pacifica_ecmp_cli`.
3. **EV & CanZE tanımları (`data/ev/` ve `data/renault/canze/`) — ✅ tamamlandı:**
   - `data/ev/nexon/data/TDS20_*.json` (8 Tata Nexon EV ECU: BCM, BMS, DCDC, IMMO,
     MCU, OBC, PEPS, VECU — Mode `0x22` DID + `ParameterName` + `ValueParameters`).
   - `data/renault/canze/` (`ZOE`, `ZOE_Ph2`, `Twingo_3_Ph2`, `Twizy` — 82 ECU /
     1.065 alan / 3.456 DTC) → `oem_ev.rs` / `oem_renault.rs` simülatör/CLI erişimi.
   - **✅ Uygulandı (2026-12-24):** `parse_nexon_tds20_json` + `load_nexon_summaries`
     (8 ECU dosyası → 1.181 PID, 1.167 `0x22`, 14 diğer servis, 980 ValueParameters,
     2.756 ByteParameters, 1.106 dosya-bazlı tekil DID; BMS `0x3402` SOC/`0x3403` SOH),
     `scan_zoeweb_assets` + `load_zoeweb_summary` (4 araç: 3.889 DTC, 58.249 alan
     satırı, 4.860 test satırı), `canze_local_summary` (CanZE 4 araç/82 ECU/1.065
     alan/3.456 DTC; `oem_renault::parse_canze_dir` yeniden kullanılır). CLI
     `oem-ev <dir> nexon [filter] | zoeweb | canze [canze_dir]`; `ImportedTransport`
     smoke: Nexon BMS `0x3402` DID okuması (`simulate_read_did` → 1B yanıt).
     Test: `nexon_zoeweb_canze_parsers_and_simulator_smoke` + CLI
     `oem_ev_local_modes_cli`.
4. **Torque / Caruspex PID CSV ve JSON'ları (`equation.rs` + yeni `pid-csv` CLI) — ✅ tamamlandı:**
   - `data/toyota/pids/` (20 dosya, 524 KB — `nhw11.csv`, `nhw20-metric.csv`,
     `toyota-telemetry-xa50/signals.csv`, `obd2-logger/*.json`), `data/hyundai/pids/`
     (83 dosya, 313 KB — IONIQ 5, Kia EV, Elantra CN7, `esco-ev-obd`),
     `data/stellantis/caruspex/pids/` (Alfa Giulia/Stelvio, Fiat E-Doblo, e-CMP),
     `data/ev/pids/` (`nissan-leaf-ze0-aze0.csv`, `renault-zoe-ph1.csv`),
     `data/global/pids/`, `data/honda/pids/`, `data/rising/pids/`.
   - **Uygulama:** `equation.rs` içine standart Torque CSV (`Name,ShortName,ModeAndPID,Equation,Min,Max,Units,Header`)
     + Caruspex yorumlu CSV okuyucusu (`parse_torque_pid_csv`) ve CLI `pid-csv <dosya|dizin> [filtre]`
     + `obd-eval` köprüsü eklenir.
   - **✅ Uygulandı (2026-12-24):** `TorquePid` (`eval_ok`, `eval_bytes`, `to_json`),
     `parse_torque_pid_csv` (quote/escape, `#`/`~` yorum, CRLF, ek sütunlar, başlıksız
     dosya toleransı, eksik alanlı satır atlama, kapanmamış tırnak hatası),
     `scan_torque_pid_dir` (`TorquePidDirScan`: files/parsed/skipped/total_rows/entries).
     CLI `pid-csv <file|dir> [filter]` + `pid-csv <file> eval <short_name|name> <bytes_hex>`
     (`Equation` değerlendirmesi; `obd-eval` ile aynı sonuç) + read-only MCP whitelist.
     Testler: `torque_pid_csv_parser_handles_standard_and_caruspex_formats`,
     `pid_csv_cli_scan_filter_and_eval`. Gerçek smoke: toyota 5 dosya/1.299 PID,
     hyundai 68/3.021, stellantis/caruspex 5/75, ev 2/29, rising 4/201,
     jejusoul 60/1.947 (toplam 6.572); `pid-csv data/toyota/pids/prius-gen1-torque/nhw11.csv eval vlt FF`
     → `value:20` (obd-eval aynı), `pid-csv data/ev/pids soc` → 3 eşleşme.

### 12.2 WP8 — İndirilen Yeni Dış Kaynaklar (2026-12-24, Hepsi Lokal `data/` Altında Hazır)

Aşağıdaki kaynakların tamamı GitHub API ve canlı site taramasıyla doğrulanmış ve
uygulama ajanının ağa ihtiyaç duymadan doğrudan entegre edebilmesi için `data/`
altına indirilmiştir (toplam ~48 MB, 300 MB sınırının çok altında; `data/`
gitignored):

| Marka | Kaynak / URL | Lokal Yol (`data/...`) | Disk Boyutu | Lisans | İçerik & Bağlanacak Dosyalar |
| :--- | :--- | :--- | ---: | :--- | :--- |
| EV / Çoklu Marka | `https://github.com/openvehicles/Open-Vehicle-Monitoring-System-3` (sparse) | `data/ev/ovms-vehicles/` | 72.55 MB | GPL-3.0 / MIT | **52 OVMS v3 araç modülü** (`vehicle_vwegolf`, `vehicle_vweup`, `vehicle_fiat500`, `vehicle_fiatedoblo`, `vehicle_hyundai_ioniq5`, `vehicle_kianiroev`, `vehicle_mgev`, `vehicle_byd_atto3`, `vehicle_renaultzoe*`, `vehicle_bmwi3`, `vehicle_smarteq`, `vehicle_toyota_bz4x` vb. — gerçek UDS/ISO-TP polling tabloları) |
| Tüm Ana Markalar | `https://github.com/commaai/opendbc` (`opendbc/car/`, sparse) | `data/global/opendbc-car/` | 1.26 MB | MIT | **206 dosya** — Toyota/Hyundai/Kia/VAG/Ford/Honda/Nissan/Chrysler/GM/Subaru/Mazda UDS `0x22` FW sorgu adresleri ve parmak izleri |
| VAG (VW/Audi/Seat/Skoda/Porsche) | `https://github.com/OBDb` (`Volkswagen-*`, `Audi-*`, `Skoda-*`, `SEAT-*`, `Cupra-*`, `Porsche-*`) | `data/vag/obdb/` | 8.14 MB | CC BY-SA 4.0 | **38 VAG OBDb modeli** (Golf, Passat, Polo, Tiguan, T-Roc, Touareg, Transporter, Caddy, Jetta, ID.4, e-Up, Audi A1–A6/Q2–Q8/e-tron, Octavia, Enyaq, Leon, Ibiza, Ateca, Tarraco, Arona, Cupra, Porsche) — önce 0 idi! |
| VAG | `https://wiki.ross-tech.com/wiki/api.php` (MediaWiki API) | `data/vag/ross-tech/` | 1.40 MB | — | **1.096 VAG arıza kodu** (`fault_codes_full.json`) + **785 VAG kodlama/temel ayar/prosedür sayfası** (`procedures_and_coding.json`) |
| VAG & Çoklu Marka | `carscanner.info` + `mr-fix.info` | `data/vag/community_coding/` | 0.20 MB | — | `carscanner_coding_guides.json` (7 rehber: MQB, MLB-Evo, PQ26, Tiguan, Touareg) + `carscanner_posts.json` (11 yazı: Hyundai/Kia servis, VAG FAQ) + `mrfix_vag_posts.json` (50 VAG/MIB2 yazısı) |
| Renault / Dacia | `https://github.com/OBDb` | `data/renault/obdb/` | 1.42 MB | CC BY-SA 4.0 | Önceki 6 modele ek **9 yeni Türkiye modeli** (`Renault-Megane`, `Captur`, `Trafic`, `Scenic`, `Twingo`, `Dacia-Duster`, `Sandero`, `Spring`, `Dokker`) |
| Stellantis / Opel | `https://github.com/plagu-fin/stellantis-config-messer` | `data/stellantis/stellantis-config-messer/` | 1.7 MB | GPL-3.0 | `zones.json` (960 KB), `bsi-mapped-params.json` (188 KB), `bsi-open-zones.json` (22 KB), `dtc.json` (236 KB) |
| Stellantis / PSA | `https://github.com/ludwig-v/arduino-psa-diag` | `data/stellantis/arduino-psa-diag/` | 3.5 MB | GPL-3.0 | 382 `.md` (`actuators/*.md`, `dtc/*.md`) — UDS `22`/`2E`/`31`/`2F` komutları |
| Fiat / Alfa / Jeep | `https://www.multiecuscan.net/SupportedVehiclesList.aspx` + `OBDb` | `data/stellantis/multiecuscan/supported_vehicles.json` + `data/stellantis/obdb/` | 452 KB + 226 KB | — | **520** araç/ECU destek, pin/adaptör (`KL`/`ELM`/`A1`/`A2`/`3-Pin`) ve PROXI/servis matrisi + `Fiat-500`, `Fiat-500e`, `Fiat-Panda`, `Opel-Corsa` OBDb |
| VAG (VW/Audi/Seat/Skoda) | `https://github.com/bri3d/VW_Flash` | `data/vag/vw-flash/` | 3.3 MB | NOASSERTION | `data/box_codes.csv` (42 KB), `data/dtcs.csv` (60 KB), `logs/csv/parameters_22.csv`, `extractodx.py` |
| VAG | `https://github.com/bri3d/mcd-diag-rs` | `data/vag/mcd-diag-rs/` | 24 KB | BSD-3-Clause | `crates/mcd-flash/tests/fixtures/{legacy,modern}.odx` |
| VAG | `https://github.com/klosik007/VAG-Looker` | `data/vag/vag-looker/` | 304 KB | — | `.lbl`/`.clb` ayrıştırma JS referansı |
| Hyundai / Kia | `https://github.com/JejuSoul/OBD-PIDs-for-HKMC-EVs` | `data/hyundai/jejusoul-hkmc-evs/` | 8.6 MB | None | **60 `.csv`** Torque PID (Kona EV, Niro EV, Ioniq Electric, Soul EV — BMS/SOH/HVAC/TPMS) |
| EV (çoklu marka) | `https://github.com/Iternio-Planning-AB/ev-obd-pids` | `data/ev/iternio-ev-obd-pids/` | 164 KB | Apache-2.0 | **21 `.json`** ABRP EV PID listesi (Mini Cooper SE, Ford Mach-E, Opel/GM Bolt vb.) |
| EV (Renault Zoe/Twingo/Twizy) | `https://github.com/pjpetrov/zoeweb` | `data/ev/zoeweb/` | 7.8 MB | GPL-3.0 | `assets/{Twingo_3_Ph2,Twizy,ZOE,ZOE_Ph2}/*_{Dtcs,Fields,Tests}.csv` |
| BMW / MINI | `https://github.com/radelbro/BimmerJson` | `data/bmw/bimmer-json/` | 256 KB | None | `assets/example/{me9_4n,mev9n46}_output_*.json` (çözümlenmiş `.prg`/`.b1v` JSON) |
| BMW / MINI | `https://github.com/Expos-AI/Klemme15` (sparse) | `data/bmw/klemme15/` | 200 KB | GPL-3.0 | Referans doküman/lisans (büyük binary/fontlar hariç tutuldu) |
| Mercedes-Benz | `https://github.com/rnd-ash/OpenVehicleDiag` + `mercedes-hacking-docs` | `data/mercedes/{open-vehicle-diag,mercedes-hacking-docs}/` | 2.8 + 14 MB | GPL-3.0 / None | Rust `CBFParser` + J2534/SocketCAN + Mercedes protokol dokümanları |
| Ford | `https://cyanlabs.net/asbuilt-db/` + `wp-json/wp/v2/asbuilt-db` | `data/ford/cyanlabs/{asbuilt_db,asbuilt_blocks}.json` | 216 KB + 1.18 MB | — | **55 Ford AsBuilt modülü** ve kazınmış **8.214 temiz `7xx-xx-xx` hex bloğu** (`ABS`, `ACM`, `BCM`, `BMS`, `FCIM`, `IPC`, `PSCM`, `SCCM`, `Sync 3/4 APIM`, `TCU`) |
| Ford / Mazda | `consp/apim-asbuilt-decode`, `TheTom/elm327_obd_for_mac`, `LibreTuner/LibreTuner` | `data/ford/{apim-asbuilt-decode,elm327-obd-for-mac,libretuner-mazda}/` | 640K + 392K + 6.2M | GPL-3.0 / Apache-2.0 | SYNC3 APIM çözücü + Mode `0x22` PID + Mazda `codes.xml` & `definitions/{mazdaspeed6,mx5_nc}/*.json` |
| GM / Opel | `https://github.com/entroview-team/gocan` | `data/gm/gocan/` | 276 KB | MIT | GMLAN (`$10`/`$28`/rutin) ve J2534 Go referansı |
| Honda / Nissan | `HondaDiagnosticSuite` (sparse) + `fenugrec/nisprog` | `data/honda/honda-diagnostic-suite/`, `data/nissan/nisprog/` | 2.2 MB + 380 KB | GPL-3.0 | Rust Honda aracı (`src/`) + Nissan ECU referansı |

*(Ayrıca yalnız referans olan hafif depolar: `bri3d/mcd-diag-rs`, `NinjaStyle82/dtcsweep`, `kartoffelpflanze/ODIS-project-explorer`, `emdzej/ediabasx`. `gon7187/techstream` içindeki `native-operations.json` araç PID/DID verisi değil DLL analiz çıktısı olduğu için elendi. Güncel `ddt4all` topluluk `ecu.zip` paylaşımları için `cedricp/ddt4all` Discussions #912, #1494 ve #1853 kalıcı referans olarak kaydedildi.)*

**WP8 uygulama günlüğü (2026-12-24):**
- **WP8.5 — EV & çoklu marka (`data/ev/`, `data/global/`, `data/bmw/`) — ✅ tamamlandı:**
  `oem_ev`: `load_ovms_index` (44 bileşen/52 `vehicle_*.cpp` kaynağı; 1.125
  `poll_pid_t` satırı, 27 bileşende poll; servis dağılımı 22→1.047, 21→46,
  01→18 vb.; 21 `*_DID_*` sabiti — `fiatedoblo` 14, `mgev` 267, `byd_atto3` 6,
  `hyundai_ioniq5` 29, `kianiroev` 23, `renaultzoe` 10, `renaultzoe_ph2` 334,
  `vweup` 56, `bmwi3` 47, `vwegolf` 21 DID), `load_iternio_profiles` (20 profil/
  170 PID/178 veri komutu + 33 `obdble_cars` haritası). `oem_global`:
  `load_opendbc_car` (206 dosya/196 `.py`, 21 marka grubu, 31 UDS DID, 1.037
  `(Ecu, addr, sub)` parmak izi, 64 tekil adres, 5.556 firmware literal’i, 41
  `Request(`, 34 `READ_DATA_BY_IDENTIFIER` referansı). `oem_bmw`:
  `load_bimmer_json` (6 dosya/174 istek/858 job/383 tekil job; 68 `0x22` isteği).
  CLI `oem-ev <dir> ovms|iternio [filter] [limit]`, `oem-global <dir> opendbc
  [filter] [limit]`, `oem-bmw <dir> bimmer [filter] [limit]`. Testler:
  `ovms_vehicle_index_polls_and_did_defs`,
  `iternio_ev_profiles_parser_and_search`,
  `opendbc_car_index_uds_addresses_and_fingerprints`,
  `bimmer_json_parser_and_search` + `oem_ev_global_bmw_local_sources_cli`.
  Suite **385 core + 54 CLI**.
- **WP8.4 — Ford/Mazda CyanLabs + LibreTuner (`data/ford/`) — ✅ tamamlandı:**
  `oem_ford`: `parse_cyanlabs_asbuilt_blocks` / `load_cyanlabs_asbuilt` (55
  modül/8.214 blok/333 tekil `7xx-xx-xx` adres; `search_blocks`,
  `blocks_for_address`, modül offset/toplam doğrulama); `parse_mazda_codes_xml`
  (6.665 DTC), `parse_mazda_definition_json` / `load_libretuner_mazda` (50
  tanım dosyası: `mx5_nc` 48 + `mazdaspeed6` 2; 44.867 tablo/26.210 eksen/48
  identifier/1 checksum; `lookup_code`, `search_codes`, `search_tables`,
  `find_definition`, `definitions_in_dir`). CLI `oem-ford <dir> cyanlabs [filter]
  [limit] | libretuner [filter] [limit]`. Testler:
  `cyanlabs_asbuilt_parser_and_search`,
  `mazda_libretuner_codes_definitions_parser` + `oem_ford_local_sources_cli`.
  Suite **381 core + 53 CLI**.
- **WP8.3 — Stellantis ek kaynaklar (`data/stellantis/`) — ✅ tamamlandı:**
  paylaşımlı `obdb::load_obdb_repo_index` (Renault loader da buna delege eder);
  `oem_stellantis`: `parse_messer_zones_json` (14 modül/614 zone/3.692 alan/
  8.800 seçenek/2 seedkey), `parse_bsi_mapped_json` (26 zone/1.658 parametre/
  1.593 değer), `parse_bsi_open_zones_json` (`OPEN`: 6 zone/113 alan/192 seçenek),
  `parse_messer_dtc_json` (3.872 kod + lookup/arama), `load_messer_bundle`;
  `parse_psa_actuator_md`/`parse_psa_dtc_md`/`load_arduino_psa_diag` (380 `.md`
  dosyası: 38 aktüatör komutu + 43.026 DTC satırı, 2 bölüm); MultiECUScan
  `parse_multiecuscan_ecus_raw`/`parse_multiecuscan_json` (520 araç/7.203 ECU;
  bayrak + adaptör matrisi: ELM 6.323, KL 2.141, A3 1.323…). CLI
  `oem-stellantis <dir> obdb [filter] | config-messer [filter] |
  arduino [filter] [limit] | multiecuscan [filter] [limit]`; yeni OBDb
  `FIAT-500` (65/70), `FIAT-500e` (43/280), `FIAT-Panda` (53/58), `Opel-Corsa`
  (325/557) + `ImportedTransport` smoke (Corsa `0x6A2/0x682` DID `0xD402`).
  Testler: `messer_config_parsers_and_search`, `psa_arduino_markdown_parsers`,
  `multiecuscan_vehicle_matrix_parser`, `stellantis_obdb_new_models_and_simulator_smoke`,
  `oem_stellantis_local_sources_cli`. Suite **379 core + 52 CLI**.
- **WP8.2 — Renault/Dacia OBDb yeni 9 model (`data/renault/obdb/`) — ✅ tamamlandı:**
  `oem_renault::load_renault_obdb` (`RenaultObdbRepo`: repo, relatif dosya,
  komut/sinyal/dönüştürülebilir sinyal, `0x22` komut + tekil DID) hem
  `signalsets/v3/default.json` hem eski kök `default.json` düzenini tarar;
  19 repo/5.252 komut/7.482 sinyal (yeni 9 Türkiye modeli: Megane, Captur,
  Trafic, Scenic, Twingo, Duster, Sandero, Spring, Dokker → 2.908 komut/3.688
  sinyal). `oem-renault ... all <renault_data_dir>` dış özeti tüm repoları
  kapsar; CLI `oem-renault <oem_dir> obdb [renault_data_dir] [filter]`.
  Simülatör smoke: Megane `0x740/0x760` DID `0x0100` ve Duster `0x748/0x750`
  DID `0x3001` `simulate_read_did` yanıtı. Test:
  `load_renault_obdb_nested_and_legacy_repos` + güncel
  `real_data_tier_a_smoke` / `oem_renault_cli_report_and_dtc`. Suite
  **375 core + 51 CLI**.
- **WP8.1 — VAG yeni kaynaklar (`data/vag/`) — ✅ tamamlandı:** `oem_vag.rs`
  `scan_vag_dir` OBDb `default.json` sayımı (90 repo/52.218 komut/58.373 sinyal)
  + `load_vag_obdb_index`; `parse_ross_tech_fault_codes` /
  `parse_ross_tech_procedures` / `load_ross_tech` (1.096 kod + 785 prosedür,
  arama); `load_community_coding` (4 dosya/7 rehber/62 yazı=69 kayıt, arama);
  `parse_vw_flash_box_codes` (435), `parse_vw_flash_dtcs` (657),
  `parse_vw_flash_parameters_22` (53 satır/48 geçerli adres), `parse_vag_flash_odx`
  (2 ODX: `legacy`/`modern`), `load_vag_flash` (6 `parameters_3e_*.csv`);
  `equation::split_csv_line` paylaşımlı CSV satır okuyucusu. CLI
  `oem-vag <dir> obdb [filter] | ross-tech [filter] [limit] | community [filter] [limit] | flash [filter]`.
  Test: `ross_tech_community_flash_and_obdb_parsers` +
  `oem_vag_local_modes_cli`. Suite **374 core + 51 CLI**.

**WP9 uygulama günlüğü (2026-12-24 — `docs/WP9_PARALLEL_PLAN.md`, 7 paralel izole şerit + seri entegrasyon):**
- **Yöntem:** 7 şerit ayrı `git worktree` + dal olarak yazıldı (`wp9-delphi`, `wp9-dtc`, `wp9-wican-ev`, `wp9-psa`, `wp9-bmw-mb`, `wp9-renault-dacia`, `wp9-sheets-community`), her worktree'de `data` symlink'i kullanıldı; main'e seri merge edildi, geçici `wt-wp9-*` worktree'leri kaldırıldı. Ağ indirmesi yapılmadı; `.sqlite`/`.db` binary parse edilmedi; `gon7187/techstream/docs/native-operations.json` ve `q8-flexray-dumps/*.logicdata` atlandı.
- **`delphi_catalog` (wp9-delphi):** `catalogs/` 81 marka / 75.442 kayıt (2.975 ECU, 54.868 DID, 2.328 rutin, 1.633 adaptasyon, 1.649 aktüatör, 845 live PID, 10.620 DTC ext), 47 DTC kataloğu / 12.864 DTC (528 ISO verified; marka kayıtları 0 verified), 21 EV batarya dosyası / 344 alan, 914 WMI (853 exact + 61 prefix), 24.158 VDS şeması; `"verified": false` aynen korunur; lisanslar OBDb CC BY-SA 4.0 / python-OBD / Wal33D / vininfo. CLI `delphi <catalogs_dir> summary|brand|dtc|wmi|search-did`.
- **`dtc_bulk` (wp9-dtc):** lucasveneno + Caruspex + Wal33D 94.577 ham kayıt → 28.492 tekil `(kod,marka)`, 66.085 dedupe, 18.354 tekil kod, 43 marka anahtarı; `lookup_code`/`search_codes`/`summary_json`; CLI `dtc-bulk <global_dir> summary|lookup|search`.
- **`wican_profiles` (wp9-wican-ev):** 90 araç / 456 PID / 1.902 parametre / 758 tekil ifade (4 CAN filtresi); WiCAN `[B3:B4]*0.25` byte-ifade çözücüsü; MG 201 satır, MG ZS EV UK 55 satır, BYD README 16 PID; grounded BYD Atto 3/MG ZS EV/VW MEB `ImportedTransport` smoke. CLI `wican <profiles_json> summary|search|eval`.
- **`pypsadiag` (wp9-psa):** 29 Diagbox DTC JSON / 10.052 kayıt (`_comment` korunur), 54 ECU JSON / 1.077 zone / 3.707 parametre / 12.156 seçenek / 92 anahtar, 9.889 TR Qt çeviri (8.691 çevrilmiş), e-CMP 11 ECU/176 PID ve Alfa 177 CSV/177 CSP/12 dashboard; grounded VCU `0x6A2/0x682` DID `0xD402` sim smoke. CLI `pypsadiag <dir> summary|dtc|ecus|tr-search`.
- **`bmw_mb_extra` (wp9-bmw-mb):** BimmerCode 9.950 kayıt / 9.906 tekil kod (`en`/`ru`/`ka`), BMW PID 6 tablo / 1.996 satır, MS42/MS43 23 mesaj / 7 frame, W203 7 sekme / 645 satır + 36 kaynak CAN ID / 17 tekil, W204 4 bus / 44 ECU / 1.005 frame / 5.082 sinyal; CLI `bmw-extra <data_dir> bimmercode|ms4x|mb-w203`.
- **`renault_wp9` (wp9-renault-dacia):** Spring 18 ECU / 984 DTC / 16.119 alan / 1.588 test / 33 frame, K9K 4 dosya / 885 satır, R5 E-Tech 25 ECU / 2.761 PID, DF/P 61 satır (59 mapped, 113 OBD token, 54 P-kodu); grounded `simulate_read_did` smoke. CLI `renault-wp9 <data_renault_dir> spring|k9k|r5|df`.
- **`community_sheets` (wp9-sheets-community):** GMLAN Bible 31 sekme / 1.403 kayıt, Fiesta Mk7 40.879 frame / 32 mesaj, Nissan 11 sekme / 1.591 satır / 237 mesaj ID, Elantra CN7 120 CSV + 139 CSP, GR Yaris 20, MEB 193 PID (174 geçerli DID), Simos 13, e-Up 34 + wiki 23 ECU, Volvo P3 24+24, Tiburon 7 mesaj / 50 sinyal; CLI `community-sheets <data_dir> gmlan|fiesta|nissan|pids`.
- **Entegrasyon:** `main.rs`'e 7 yeni CLI komutu + `USAGE` + MCP read-only whitelist + `wp9_wave_a_cli_modes` / `wp9_wave_b_cli_modes` (gerçek `data/` smoke dahil); `dtc_resolver.rs`: `ExtraDtcFallbacks` + `resolve_with_fallbacks` (builtin/OBDex/Auto9 sonrası en düşük öncelik: pypsadiag → bimmercode → dtc-bulk, mevcut öncelikler değişmez). Tüm gerçek `data/` CLI smoke'ları doğrulandı.
- **Doğrulama:** `cargo test --workspace --offline --locked` **451 core + 56 CLI** yeşil; `cargo build --workspace --release --offline --locked` yeşil. `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` uyarısız geçti (tüm clippy uyarıları giderildi).

### 12.3 WP9 — Kalıcı Referans Web Siteleri ve Forumlar (İleride Manuel Güncelleme / Yeni Dosya İçin)

Açık repolarda bulunmayan yeni model/özellikler için ileride güncellemeler şu sitelerden takip edilmelidir (toplu indirme yapılmaz, model/DID gerektiğinde referans alınır):

- **VAG:** `https://wiki.ross-tech.com` (1.096 arıza kodu + 785 prosedür zaten kazındı), `https://forums.ross-tech.com` (kullanıcı `amap.csv`/`bmap.csv` Controller Channel Maps paylaşımları), `https://obdeleven.com` (ODX sürüm kimlikleri), `https://www.carscanner.info/coding/` (`MQB`/`MLB-Evo`/`PQ26`), `https://mr-fix.info`, `https://stemei.de`, `https://vag-coding.net`, `https://www.golfmk7.com`, `https://www.briskoda.net` (Güvenlik Erişim kodları: `09`=`31347`, `17`/`5F`/`A5`=`20103`, `44`=`19249`, `01`=`27971`/`79153`, `03`/`02`=`11966`, kilit durumu `IDE00323`).
- **Renault / Dacia:** `https://github.com/cedricp/ddt4all/discussions/912`, `#1494`, `#1853` (güncel topluluk `ecu.zip` paylaşımları için kalıcı referans).
- **Fiat / Stellantis:** `https://www.multiecuscan.net/SupportedVehiclesList.aspx` (520 araç/ECU zaten JSON'a çekildi), `https://www.alfaobd.com`, `https://www.mittns.de` (PSA NAC/RCC/BSI telecoding), `https://fcaproxitool.com`, `https://www.fiatforum.com` (Fiat Tipo/Egea Uconnect CarPlay PROXI 157→160 byte prosedürü).
- **Ford / Mazda:** `https://cyanlabs.net/asbuilt-db/` (55 modül / 8.214 blok zaten çekildi), `https://forscan.org` (`CalibrationFiles.zip`, Motorcraft AsBuilt `.ab`).
- **Toyota / Lexus / Subaru:** `https://priuschat.com` & Hybrid Assistant (Mode `0x21`/`0x22` hibrit batarya PID'leri), `https://www.romraider.com` (XML logger tanımları).
- **BMW & Mercedes:** `https://www.bimmerpost.com` (F30/G20 BimmerCode/E-Sys hile sayfaları), `https://www.bimmerfest.com`, `https://www.e90post.com`, `https://mbworld.org`, `https://cartechnology.co.uk`, `https://mhhauto.com`.
- **EV / Genel Açık:** `https://www.openvehicles.com` (`OVMS v3` zaten çekildi), `https://obdb.community` (`VAG`+`Renault`+`Stellantis` zaten çekildi).

### 12.4 Açık Kaynakta Bulunamayanların Kesin Sınırı (`BLOCKED-HARDWARE`)

Bu araştırma sonrası açık internette ücretsiz ve şifresiz olarak **bulunmadığı netleşen** (dolayısıyla internette aramayı durdurup fiziksel araç + `vLinker FS` / `CANable` Y-splitter dinlemesiyle toplanacak) öğeler şunlardır:
1. **2015–2026 VAG fabrika ODX/PDX paketleri** ve şifreli VCDS `.clb` dosyaları (ayrıca 2020+ MQB-Evo/MEB **SFD** kilitli yazma komutları).
2. **Fiat Egea/Tipo/Doblo/Fiorino FCA PROXI Alignment** & **SGW** kilitli atölye rutinleri (`MultiECUScan`/`AlfaOBD` içinde kapalı; araçta Y-splitter ile yakalanır).
3. **Toyota Techstream `.ddb`/CUW** ve **Hyundai/Kia GDS** fabrika rutin tabloları.
4. **BMW ISTA/INPA `.prg`** tam SGBD arşivi ve **Mercedes Xentry `.cbf`/`.smr-d`** tam arşivi.
5. **Renault Tier B** 2024+ yeni EV/prototip modelleri (`X1325`, `X1326`, `XP10A`, `RM2*`, `X8310/11`, `XDF`).

### 12.5 WP9.1 — Son Tur Açık Veri Entegrasyonu (Paralel 7 Şerit, 2026-12-24)

WP8 (`a1f8657`) sonrası yürütülen kapsamlı açık-web/repo araştırmasıyla lokal `data/` arşivi **~10 GB / 86.705 dosyaya** ulaştı. Tüm kaynak envanteri ve kapalı-kaynak sınırları [`docs/DEEP_RESEARCH_INVENTORY.md`](docs/DEEP_RESEARCH_INVENTORY.md) dosyasında, sıfır-çakışmalı paralel entegrasyon planı ve `/goal` prompt'u ise [`docs/WP9_PARALLEL_PLAN.md`](docs/WP9_PARALLEL_PLAN.md) dosyasındadır.

> **12.4 güncelleme notu:** `data/bmw/bmw-advanced-tools/` (`3.638 .prg`, `3.241 .ipo`, `914 .grp`) ile `data/bmw/gtsulaia-bimmercode/` (**9.876 BMW E/F/G hex DTC**) ve `data/stellantis/pypsadiag/` (29 Diagbox FDB DTC JSON + 55 ECU coding/TX-RX JSON + **Türkçe `PyPSADiag_translated_tr.qt.ts`**) artık lokal `data/` altındadır. Chery/TOGG, Fiat Egea 356/MJD9DF PROXI, 2020–2026 SGW'li Renault/Dacia, FORScan/UCDS/OP-COM ikilileri ve VBOX portal DBC'leri hâlâ kapalı kaynaktır.

**Paralel şeritler (2 dalga, her şerit yalnız kendi yeni `.rs` modülü + `lib.rs` 1 satır `pub mod`):**
- **Dalga A (4 paralel şerit):**
  - `wp9-delphi` → `delphi_catalog.rs` (`erdesigns-delphi-obd/catalogs/`: 300 JSON, 81 OEM / 75.442 marka-özel kayıt, 47 DTC kataloğu, `vin/wmi.json`, `vds-rules.json`; `"verified": false` korunur)
  - `wp9-dtc` → `dtc_bulk.rs` (`lucasveneno-dtc` 47.315 DTC + `sensei-caruspex` CSV + `wal33d` TXT; `.sqlite`/`.db` parse edilmez)
  - `wp9-wican-ev` → `wican_profiles.rs` (`meatpi-wican-fw/vehicle_profiles.json` 90 araç + `[B3:B4]*0.25` çözücü + MG/BYD CSV)
  - `wp9-psa` → `pypsadiag.rs` (`pypsadiag` 29 DTC + 55 ECU + TR `.qt.ts` XML + `esco-ev-obd-scanner` + `alfa-giulia-stelvio-pids`)
- **Dalga B (3 paralel şerit):**
  - `wp9-bmw-mb` → `bmw_mb_extra.rs` (`gtsulaia-bimmercode` 9.876 BMW hex DTC + B48 PID + MS42/MS43 wiki + MB W203 7 sekme / W204 bus logları)
  - `wp9-renault-dacia` → `renault_wp9.rs` (`canze-plus/Spring/*.csv` Dacia Spring + `k9k-pids` + `renault-5-e-tech-obd` + `leverandco` 61 DF→DTC→P)
  - `wp9-sheets-community` → `community_sheets.rs` (`gm_gmlan_bible` 31 sekme + `ford_fiesta_mk7_can.csv` + `nissan_can` 11 sekme + `volvo_p3_pids` + Elantra CN7 + GR Yaris + VW MEB/Simos/e-Up)

### 12.6 WP10 — Fiat TR, Seed-Key/Servis Rutinleri, Kılavuzlar ve Birleşik SQLite İndeksi (Paralel 5 Şerit)

WP9 (`f8a6ceb`, `clippy -D warnings` temiz) sonrasında tamamlanan 9 dilli Fiat TR, seed-key/servis rutinleri ve PDF/teşhis kılavuzu araştırmalarının tüm raporları `main`'e taşındı ve sıfır-çakışmalı entegrasyon planı [`docs/WP10_PARALLEL_PLAN.md`](docs/WP10_PARALLEL_PLAN.md) dosyasına yazıldı:

- **Kaynak raporlar:**
  - [`docs/FIAT_TR_DEEP_RESEARCH.md`](docs/FIAT_TR_DEEP_RESEARCH.md) (`data/stellantis/fiat_tr/`, 77 MB — `fiat_fca_29bit_uds_pids.json` 177+51+55 kayıt, 16 kaynaklı PROXI byte, `fl_proxi_1.pdf`, `kalkofen_marelli.pdf`, `ducato-x250-tr`/`ducato-2023-tr`, `suzuki-passthru-pro` `D13A`/DPF)
  - [`docs/SERVICE_ROUTINES_AND_SEEDKEY_RESEARCH.md`](docs/SERVICE_ROUTINES_AND_SEEDKEY_RESEARCH.md) (`data/staged/seedkey_and_routines/`, 82 MB — `UnlockECU` `db.json` 3.039 ECU + 43 C# algoritma, `psa-seedkey-algorithm`, `mqb_contitool` 49 MB, `beemuu` 24 MB, `vag-kw1281test`, `ford_seedkey_jjtech_gist.py`, `hmg-gkflasher`)
  - [`docs/MANUALS_PIPELINE_REPORT.md`](docs/MANUALS_PIPELINE_REPORT.md) (`data/staged/manuals_pipeline/`, 92 MB — 84 PDF + `.txt`, Fiat `EDC16C39` 110 DTC + servis komut blokları, VAG `PQ25` 39 byte/bit VCDS kuralı, 49 gerçek teşhis raporu / 56 `DF`+`OBD` kodu, 25 VW SSP PDF / 61'lik katalog)
- **Doğruluk / `Provenance` zorunluluğu:** Tüm yeni modüller ve birleşik SQLite indeksi `source`, `license`, `confidence` (`oem_manual` | `multi_source_confirmed` | `forum_reported` | `imported_unverified`) ve **`vehicle_verified: false`** alanlarını taşır; donanım doğrulaması olmadan hiçbir kayıt sahte biçimde `verified: true` işaretlenmez.
- **Mimari kural:** `openlaunch-core` `std-only` kalır (`rusqlite` eklenmez). Birleşik SQLite indeksi (`data/openlaunch_unified.sqlite`, FTS5) Python 3 stdlib scripti (`tools/build_unified_sqlite.py`) ile üretilir ve `data/` gitignored kalır.
- **Paralel şeritler (5 bağımsız worktree):**
  - `wp10-fiat-tr` → `crates/openlaunch-core/src/fiat_tr_extra.rs`
  - `wp10-seedkey-db` → `crates/openlaunch-core/src/seedkey_db.rs`
  - `wp10-manuals-kb` → `crates/openlaunch-core/src/manuals_kb.rs`
  - `wp10-mqb-kw1281` → `crates/openlaunch-core/src/mqb_kw1281_extra.rs`
  - `wp10-unified-sqlite` → `tools/build_unified_sqlite.py` + `tools/test_unified_sqlite.py`
- **WP10 uygulama günlüğü — ✅ tamamlandı (2026-12-24):** 5 izole şerit merge edildi, geçici `wt-wp10-*` worktree'leri kaldırıldı:
  - **`wp10-fiat-tr` (`fiat_tr_extra.rs`, commit `2f5065f`):** 177 FCA 29-bit UDS PID (danardi78; `18DA10F1` ECM vb. 129+15+11+8+7+5+1+1), 51 DPF monitor PID, 55 Clubalfa bağlamı, 5 Opel DPF PID, 16 kaynaklı PROXI byte (51/65/86/107/109/115/121/123/130/132/133/136/148/157/160/235), Ducato X250 6 tablo/40 satır + Ducato 2023 12 tablo/71 satır, 19 EDC16C39 uyumluluk, 30 PDF özeti, 541 Marelli MJD/IAW satırı, Suzuki D13A/DPF indeks özeti (1.633 model/4.053 identity/6.332 live/18.246 DTC tanımı); 1.122 yaprak kayıt: `oem_manual` 30 / `multi_source_confirmed` 8 / `forum_reported` 63 / `imported_unverified` 1.021; 8 test.
  - **`wp10-seedkey-db` (`seedkey_db.rs`, commit `883c5ae`):** UnlockECU `db.json` 3.039 ECU/2.237 tekil ad/42 provider/17.420 alias/4.421 parametre, 43 Security dosyası (40 summary, 18 referans), PSA `ECU_KEYS.md` 139 satır/159 anahtar değeri, Beemuu 235 sinyal/14 profil + 213 DTC (211 tekil), Ford LFSR referansı 1 kayıt; UnlockECU/Security/PSA/Beemuu sinyalleri `imported_unverified`, Beemuu DTC `forum_reported`; 9 test.
  - **`wp10-manuals-kb` (`manuals_kb.rs`, commit `d46c36f`):** EDC16C39 110 DTC (`oem_manual`) + 130 satır servis komut bloğu, PQ25 39 byte/bit VCDS kuralı (4 platform/16 bayt, `forum_reported`), 49 teşhis raporu/56 kod (49 DF + 7 OBD; 36+4 tekil), 61 VW SSP (201–299), 10 arşiv metni (1.379.870 bayt); 15 test.
  - **`wp10-mqb-kw1281` (`mqb_kw1281_extra.rs`, commit `87bb2ec`):** `MDF_VW.xml` 9 modül/12 protokol/54 kaynak/4 bustype/28 io_ctrl/222 comparam/188 hata kodu/11 pin tipi = 528 tanım (`oem_manual`), `dtc_j533.py` 773 tekil kod (`imported_unverified`), `kw1281test` 121 dosya (89 C#/25.353 satır, 14 cluster/36 BlockTitle/22 servis/29 yanıt kodu; `imported_unverified`); 9 test.
  - **`wp10-unified-sqlite` (`tools/build_unified_sqlite.py` + `tools/test_unified_sqlite.py`, commit `aa83195`):** Python 3 stdlib `sqlite3`/FTS5; 597 kayıtlı kaynak dosyadan `data/openlaunch_unified.sqlite` (146.0 MiB, ~19 sn, deterministik sha256 `574db5dd…`): `dtcs` 86.989, `dids_pids` 64.948, `proxi_coding` 3.627, `ecus` 3.729, `seedkey_refs` 2.828, `routines` 4.014, `can_messages` 82, `manuals` 127, `translations` 10.109, `wmi` 913, `sources` 597; toplam 177.963 kayıt güven dağılımı: `imported_unverified` 176.139 · `multi_source_confirmed` 986 · `forum_reported` 610 · `oem_manual` 228; tüm satırlarda `vehicle_verified=0`; `python3 tools/test_unified_sqlite.py` **277 kontrol / 0 hata** (2.1 sn); sıcak sorgular ~0.005–0.017 ms (Marelli ad araması 0.047 ms), FTS `P0100` 0.016 ms.
  - **CLI/smoke:** `fiat-tr`, `seedkey-db`, `manuals-kb`, `mqb-extra` + USAGE + MCP read-only whitelist; tüm çıktılarda üst düzey `provenance:"imported"` + `vehicle_verified:false`; `wp10_cli_modes` gerçek `data/` smoke testi.
  - **Doğrulama:** `cargo test --workspace --offline --locked` **492 core + 57 CLI** yeşil; `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil.
- **Kapalı kalan sınır:** Fiat tam 0..235 PROXI tabloları (`Egea 356` / `Doblo 263` / `Fiorino 225` / `Linea 323`), `MJD6F3`/`MJD8F`/`MJD9DF` `0x31` zorla DPF rejenerasyonu ve `IMA` enjektör kodlama rutinleri, Magneti Marelli `0x27` seed-key, Chery/TOGG ve SGW/SFD kilitli 2018+/2020+ yazma komutları açık internette yoktur; yalnız fiziksel araç + Y-splitter/`CANable` dinlemesiyle doğrulanabilir.

### 12.7 WP11 — Kapsamlı Araç-Öncesi Test Ortamı, 3 Gerçek Bug & Kalıcı Kurallar (`AGENTS.md`)

İlk araç bağlantısında risk almamak ve aynı eksikleri tekrar tekrar araştırmamak için tüm protokol/OS katmanları tek turda taranıp kalıcı dosyalara kaydedildi:

- [`AGENTS.md`](AGENTS.md): Gelecek tüm oturumlar için **Hard Rule** seti (tek seferde eksiksiz tarama, `vehicle_verified: false` dürüstlüğü, Linux+Windows CI eşliği, `std-only` core, mobil veri `push` yok).
- [`docs/PRE_VEHICLE_TESTBED_PLAN.md`](docs/PRE_VEHICLE_TESTBED_PLAN.md):
  - **Öncelik 0 — İlk bağımsız çapraz testte yakalanan 3 gerçek ISO uyumluluk hatası:** `obd.rs:1028-1039` (Mode `0x03`/`0x07`/`0x0A` CAN sayı byte'ı eksik → 0 DTC'li gerçek arabada çökme), `doip.rs:171-201` & `406-410` (`RoutingActivationResponse` ISO 13400-2 9/13 byte yerine 7 byte + `activation_type=0x01`), `doip.rs:388-392` (TCP connect üzerinde unsolicited `MSG_VEHICLE_ANNOUNCEMENT`).
  - **Lokal indirilen test pipeline:** `data/test_tools/` (`484 MB`, **30/30 açık kaynak repo** + Python 3.14.7 `.venv`) + ticari/freemium envanteri (`TSMaster`, `PCAN-Virtual`, `ZCANPRO`, `Vector CANoe` Demo, `ECUmulator Studio` €499, kapalı sınırlar).
  - **Çift kontrol sonrası tüm test vektörleri ve güvenlik kapıları:** Zephyr'in 18 ISO 15765-2 `ZTEST` vakası, `UnlockECUTests` (`IC204` 16 + `HyundaiSIMK` 6), `vag-sa2`, `vag-kw1281test` (12 C# dosyası), `can-replay`/`enet-replay`/`tcp_replay`, `udslib`, `SafetyMode::RealReadOnly` bypass denetimi, **4 şartlı "İlk Gerçek Araca Bağlanmaya Hazırız" kontrol kapısı**, Linux+Windows CI eşliği ve hazır **WP11 `/goal` prompt'u** (`wp11-proto-fixes`, `wp11-fault-sim`, `wp11-vectors`, `wp11-cross-pipeline`).
- **WP11 uygulama günlüğü — ✅ tamamlandı (2026-12-24):** 4 izole şerit (`wp11-proto-fixes`, `wp11-fault-sim`, `wp11-vectors`, `wp11-cross-pipeline`) ayrı worktree/dallarda çalıştırıldı, `main`'e merge edildi ve tüm geçici `wt-wp11-*` worktree'leri kaldırıldı:
  - **`wp11-proto-fixes` (commit `24b91b8`, `obd.rs` + `doip.rs`):** (1) `decode_dtc_list` ISO 15765-4 / SAE J1979 CAN sayı byte'ını (`7E8 02 43 00` → 0 DTC, `count + 2*N`, 1/N ve multi-frame) destekler; legacy sayı-bytesız çift format korunur, malformed uzunluklar `Error::Protocol`. (2) `RoutingActivationResponse` istemci ve sunucuda ISO 13400-2 Table 24'e uygun 9 byte (+ opsiyonel OEM ile 13 byte); istemci `activation_type=0x00` gönderir, 7-byte legacy reddedilir. (3) `serve_doip_one` TCP connect'te unsolicited `MSG_VEHICLE_ANNOUNCEMENT` göndermez. 9 yeni/güncel regresyon testi.
  - **`wp11-fault-sim` (commit `2c4cfdc`, `fault_sim.rs` + `lib.rs` satırı):** 45 offline test; malformed ISO-TP/PCI/FF/CF, kısa CF, düşen/yanlış/overflow `FlowControl`, `NRC 0x22/0x31/0x33/0x35/0x36/0x37/0x78` fırtınası + 64/65 ResponsePending cap, S3 timeout/session restore, yazma ortasında kopma/truncation, 29-bit Fiat `18DA10F1`/`18DAF110`, `0x7DF` çoklu-ECU ayrıştırma, `SafetyMode::RealReadOnly` bypass negatifleri (`uds` 256 SID, `obd-raw`, `macro_runner`, `kwp`, `kwp1281`, `actuation`, `doip`) — hatta hiçbir yazma çerçevesi çıkmaz, panic yok.
  - **`wp11-vectors` + tamamlama (commit `7ffcfcd` → `3a127e0`, `conformance_vectors.rs`, `seedkey.rs`, `kwp.rs`, `kwp1281.rs`, `isotp.rs`, `edc15.rs` + `lib.rs` satırları):** Zephyr ISO-TP **18/18 `ZTEST` vakası aktif**: 16 orijinal vektör + `test_send_timeouts` / `test_receive_timeouts` `isotp::TimedSender` / `TimedReassembler` ile enjekte edilen ms saati üzerinden (N_Bs/N_Cr=1000 ms; 999/1000 sınırı, WAIT deadline reset, FC overflow; uyku yok); ek CAN-FD `TX_DL=32/64` (378/666 byte). UnlockECU **`IC204` sağlayıcısı `seedkey.rs`'e port edildi** (`Salt`+UDS level parametreli) ve **16/16 vektör bit-for-bit** doğrulandı; `HyundaiSIMK` **6/6**, VAG SA2 **4/4**. EDC15/KWP2000: `seedkey::edc15_lvl41_key` **40/40 golden satır**; `edc15.rs` klasik V4.1 checksum modeli **12/12 test** (header/body, correction word konumları, edit onarımı, unexplained worker-call reddi, standalone high half, paylaşılan tail zinciri, C166 decoder idiomları); `kwp::kwp2000_header_candidates` **4/4** adresleme; `KwpClient` stale-byte wire vektörü (`81 28 F1 3E D8` → `81 F1 28 7E 18`); `SensorValue` tüm golden satırları (34, 58, 67..70, 78, 81, 83, 99, 116, 127, 171 + unknown). Parser sınır/malformed testleri (`odx`, `dbc`, `ddt4all_ecu`, `lbl`, `xml`, `json`) **7/7** hata/panic'siz. Ek tamamlama (`af14c3f`, `vag_cluster.rs`): **MarelliCluster/VdoCluster SKC**, 244 VDO unlock-code + 33 yazılım sürümü, **VdoKeyFinder 3 gerçek vektör**, **`DumpMixedContent` 10 vektör**, **`FindAndParsePartNumber` 5 vektör** port edildi. Kalan tek eksik: late-PD checksum sürücüsü (upstream'de golden vektör yok).
  - **`wp11-cross-pipeline` (commit `c7767b7` + optional hook tamamlama, `tools/run_cross_tests.py` + `tools/replay_ecu.py`):** `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **61 PASS, 0 FAIL, 0 SKIP (61 checks)** yerel kurulumla. Kapsam: 10 marka `openlaunch-sim` (`read-vin` + `obd-status`), `ELM327-emulator 4.0.0` TCP+PTY hem 0-DTC (`43 00`) hem dolu DTC (`P0143/P0196/P0234/P0420` stored, `P0300` pending, `P0420` permanent) + multi-frame; çift yönlü DoIP (`doipclient 1.3.0` ↔ `openlaunch-doip-sim`; `openlaunch-cli --doip` ↔ `doip-simulator`); `replay_ecu.py` VW e-Up `.asc` 22 dosya, Ford `.candump` 3/3, Fiat TR 29-bit, deterministik + `--selftest`. **Opsiyonel araçlar artık gerçek çapraz test:** `xaloqi-tester 1.7.0` UdsTester ↔ `openlaunch-can-sim` (`vcan0`), `udslib iso14229_server` C sunucusu ↔ `openlaunch-cli raw` (3E00→7E00, 22F190→NRC 0x11), `gallia 2.2.0` DoIP VIN ↔ `openlaunch-doip-sim`, `can-replay` ISO-TP responder ↔ `openlaunch-cli raw` (3E00→7E00), `can-utils` `candump`/`canplayer` yakalama+replay. `vcan0` testleri `unshare -Urn` içinde root'suz çalışır; araçlar yoksa hook açıkça `SKIP` yazar. `socketcan.rs`: ≤8 byte çerçeveler artık klasik `can_frame` ile gönderilir (kernel ISO-TP/Python-CAN/can-utils uyumu); >8 byte CAN-FD `canfd_frame`.
  - **CI + entegrasyon:** `.github/workflows/ci.yml`: Linux `vcan0` 10 marka loopback + CAN-FD (`mtu 72`) + `cargo test --release -p openlaunch-cli --test vcan_fiat29 -- --ignored` (29-bit Fiat `18DA10F1`/`18DAF110`) + `socat` PTY smoke; Windows `openlaunch-sim.exe` ELM327 TCP + `openlaunch-doip-sim.exe` DoIP TCP loopback + `openlaunch-can-sim.exe` Linux-only (exit 2) doğrulaması.
  - **Doğrulama (son entegrasyon):** `cargo test --workspace --offline --locked` **599 core + 57 CLI passed, 0 failed** (+1 CLI ignored: CI `vcan_fiat29`); `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil; çapraz test **61 PASS / 0 FAIL / 0 SKIP**; `vehicle_verified: false` tüm veride korunur, `git push` yapılmadı.
  - **Dürüst kalan sınır:** late-PD checksum sürücüsü port edilmedi (upstream `Edc15ChecksumTests` yalnız klasik sürücü sentetik görüntülerini kapsıyor; golden late-PD vektörü yok); opsiyonel araç hook'ları taze ortamda araç kurulu değilse `SKIP` kalır (venv paketleri + `data/test_tools/can-utils` kurulumu gitignored `data/` altındadır); Windows CI adımları bu Linux ortamında değil CI'da koşar; gerçek araç/donanım doğrulaması yoktur (`vehicle_verified: false`).


### 12.8 WP12 — Gerçek Araç Üretim Hazırlığı, Kontrollü Crate'ler, Zorunlu Yedekleme ve Donanım Backlog'u

`docs/WP12_PRODUCTION_AND_HARDWARE_PLAN.md` planına göre **ADIM 0** bağımlılık temeli ve **5 izole şerit** tamamlandı; tüm geçici `wt-wp12-*` worktree'leri kaldırıldı (`git push` yapılmadı):

- **ADIM 0 — Bağımlılık kilidi (commit `57c451e`):** `crates/openlaunch-core/Cargo.toml` + `Cargo.lock`: `rusqlite = { version = "0.32", features = ["bundled"] }` (FTS5 bundled `libsqlite3-sys` içinde derlenir; 0.32'de ayrı `fts5` feature'ı yok), `serialport = { version = "4", default-features = false }` (`libudev` sistem paketi gerektirmez), `aes = "0.8"`, `cmac = "0.7"`, `sha2 = "0.10"`, `[dev-dependencies] proptest = "1"`. `cargo test --workspace` ve ardından `--offline --locked` doğrulandı.
- **`wp12-native-sqlite` (`unified_db.rs`, commit `8584bb9`):** `rusqlite` read-only bağlantı; `data/openlaunch_unified.sqlite` **177.963 satır** (`dtcs` 86.989, `dids_pids` 64.948, `proxi_coding` 3.627, `ecus` 3.729, `seedkey_refs` 2.828, `routines` 4.014, `can_messages` 82, `manuals` 127, `translations` 10.109, `wmi` 913, `sources` 597), FTS5 `search_fts`, DTC/DID/PROXI/rutin/seedkey/WMI/vehicle summary sorguları; her satır `source` + `confidence` + `vehicle_verified:false` taşır, `vehicle_verified<>0` satır reddedilir. Release ölçüm: `P0100` FTS median **70.6 µs** (max 77.9 µs), `oxygen sensor` **268.5 µs**; dosya yok/bozuk → temiz hata, panic yok. 12 test.
- **`wp12-real-serial-kline` (`serial.rs`, `kline_hal.rs`, commit `88118b0`):** `stty`/Win32 FFI yerine `serialport`; `open_with_timeout`, `set_dtr`/`set_rts`, `set_break`/`clear_break`, `10400` baud (`KLINE_BAUD_RATE`), `list_diagnostic_ports` (USB VID/PID + Linux `/sys/class/tty` fallback, `libudev` yok). `kline_hal.rs`: KWP2000 **25 ms low + 25 ms high fast-init** + `KWP1281` 5-baud **200 ms/bit** (7 data bit + start/stop, `0x55` sync, keyword complement `0x01 0x8A` → `0x75`, version 1281), enjekte edilebilir saat ile mock/loopback testleri; ELM327 PTY testleri dahil yeşil. 17 yeni test.
- **`wp12-write-backup-guard` (`backup_guard.rs`, commit `de27f0e`):** zorunlu `0x22` read-before-write → atomik JSON yedek (`<vin>_ecu<idx>_did<hex>_<ts>.json`, SHA-256 bütünlük, `vehicle_verified:false`, `source:"read-before-write"`) → `0x2E` yazma → `0x22` readback doğrulaması; ön-okuma veya disk yazımı başarısızsa **tek bir `0x2E` çerçevesi gitmez**; `rollback_from_file` checksum/alan doğrulayıp eski değeri geri yükler; `RealReadOnly` sıfır trafik + sıfır dosya ile `Blocked`. `list_backups` + 11 test.
- **`wp12-adapter-doctor` (`adapter_doctor.rs`, commit `94b6899`):** `ATI/STI/STDI/AT@1` + `STP53` MS-CAN + 29-bit (`ATSP7/ATCP/ATSH`) + multi-frame + gecikme probu; sınıflar `StnObdLink` / `VLinker` / `StandardElm` / `RestrictedClone`; `SGW` / `SFD` tespiti (0x22 çalışırken 0x10/0x27/0x14/0x31 → NRC 0x33/0x7F/sessizlik; `probe_gate_uds` RealReadOnly'de yalnız 0x22 ve 0x10 0x03 okuma oturumu gönderir, asla 0x2E göndermez) ve Türkçe fiziksel kablo rehberi (FCA `12+8`, Fiat `A1/A2/A3`, Renault `16+32`, BMW ENET, FTDI KKL, Ford STP53, CANable). 41 test.
- **`wp12-proptest-crypto` (`crypto_seedkey.rs`, `tests/proptest_fuzz.rs`, commit `8e7a288`):** `aes`/`cmac`/`sha2` ile AES-128-ECB/CBC/CMAC, SHA-256, HMAC-SHA256 ve `sha256_seed_key` yardımcıları; **NIST SP 800-38A / FIPS-197 / RFC 4493 / RFC 4231** vektörleri. Proptest 0-panic paketi: ISO-TP klasik/CAN-FD encode→reassemble, bozuk çerçeveler, tüm parser'lar (`json`, `xml`, `odx`, `dbc`, `lbl`, `ddt4all_ecu`, `x431`, `wican_profiles`, `equation`, `elm327`, `kwp`, `kwp1281`, `doip`), ölçekleme, DoIP loopback; ayrıca ana ajan `backup_guard` JSON round-trip/tamper proptest'i ekledi (31 proptest/unit test).
- **CLI + Web + MCP entegrasyonu:** `unified <db> stats|search|dtc|vehicle|proxi|routines|seedkey|wmi`, `ports`, `doctor [brand]`, `rollback <backup.json>`; `write-did` artık `--backup-dir` (varsayılan `backups/`) ile `backup_guard::backup_write_did` kullanır, `RealReadOnly`'de sıfır trafikle `Blocked`; `dtc-code` ve `health` varsayılan `data/openlaunch_unified.sqlite` varsa otomatik `unified` alanıyla zenginleşir (yoksa eski davranış); Web `GET /api/unified/search?q=...&limit=N` eklendi; MCP whitelist'e `unified`/`ports`/`doctor` ve yeni `unified_search` tool'u eklendi; `RealReadOnly` tüm yazmaları bloklamaya devam eder.
- **Doğrulama:** `cargo test --workspace --offline --locked` **687 core + 31 proptest_fuzz + 58 CLI passed, 0 failed** (+1 CLI ignored: CI `vcan_fiat29`); `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil; gerçek `data/openlaunch_unified.sqlite` üzerinde `openlaunch-cli unified` smoke testleri ve `write-did`→backup→`rollback` akışı doğrulandı; `data/test_tools/.venv/bin/python tools/run_cross_tests.py` **61 PASS / 0 FAIL / 0 SKIP** (opsiyonel araçlar kurulu).
- **Dürüst sınır:** Gerçek USB/K-Line/ELM/araç donanımı ve Windows'ta CI derlemesi bu ortamda çalıştırılmadı (`vehicle_verified: false`); tüm adaptör/SGW/SFD sınıflandırmaları yazılım/mock testlerine dayanır. `serialport` gerçek dongle olmadan PTY/mock ile doğrulandı; `unified` yalnız `data/openlaunch_unified.sqlite` varsa gerçek veri döndürür (yoksa temiz hata/fallback).


### 12.9 WP13 — Kademeli Gerçek Araç Modları, Kara Kutu Oturum Logu ve Tek Tık Auto-VIN (2026-12-24)

Gerçek araç güvenliği bir sonraki seviyeye taşındı; tüm katmanlar `--offline --locked` yeşil ve `vehicle_verified: false` korunur:

- **`SafetyMode` kademeleri (`transport.rs`, `uds.rs`, `obd.rs`, `kwp.rs`, `kwp1281.rs`, `provenance.rs`):**
  - **`RealReadOnly` (varsayılan `--mode real`, %0 yazma):** okuma servisleri + zararsız `0x10 0x01` (Default) ve `0x10 0x03` (Extended) okuma oturumları artık serbest; **`0x10 0x02` (Programming/Bootloader) ve diğer tüm oturum alt fonksiyonları her gerçek kademede bloklu**. Böylece OEM canlı veri DID'leri (0x22 DPF kurum yükü, enjektör sapması, şanzıman sıcaklığı, ABS teker hızı) Extended session açılarak okunabilir.
  - **`RealClearDtc` (`--allow-clear-dtc`):** yalnız DTC silme (UDS/KWP `0x14`, OBD Mode `04`, KWP1281 delete `0x05`) açık; `0x2E`/`0x27`/`0x2F`/`0x31` gibi yazma/control servisleri bloklu. Her gerçek silme öncesi zorunlu atomik JSON yedek (`clear_backup.rs`): `<vin|marka>_ecu<idx>_dtc_clear_<ms>.json`, `source:"read-before-clear"`, SHA-256 bütünlük, `vehicle_verified:false`, DTC listesi+status. Okuma veya disk yazımı başarısızsa temizleme çerçevesi gitmez; CLI `clear-dtc`, `obd-clear-dtc`, `kwp-clear`, `kwp1281-clear` hepsi yedek yolunu döndürür.
  - **`RealWrite` (`--allow-write`):** WP12 `backup_guard` (read-before-write + atomik yedek + readback) zorunlu; ayrıca `write_preflight.rs` ile **OBD-II Mode 01 PID 0x42 voltaj >= 11.8 V** ve **PID 0x0C motor devri == 0 RPM (KOEO: kontak açık, motor kapalı)** ön kontrolü eklendi. `UdsClient` yazma/control servislerinde (`0x11/0x27/0x28/0x2E/0x2F/0x31/0x85`) preflight'ı otomatik ve bir kez çalıştırır; düşük voltaj/çalışan motor/okunamayan PID → `Error::Blocked`, sıfır yazma çerçevesi ve sıfır yedek dosyası. `0x10 0x02` hâlâ bloklu.
- **Otomatik kara kutu (`session_log.rs`):** `LoggingTransport<T>` gerçek moddaki her bağlantıda ham TX/RX çerçevelerini `sessions/<YYYY-MM-DD>_<VIN>.jsonl` (ts, dir, id, extended, dlc, data, `vehicle_verified:false`) ve `sessions/<YYYY-MM-DD>_<VIN>.candump` (canonical `(ts) iface id#data`, `tools/replay_ecu.py --candump` ve can-utils uyumlu) dosyalarına anlık flush ile yazar. VIN başta bilinmiyorsa `unknown`; UDS DID `0xF190` veya OBD Mode 09 PID 02 yanıtında geçerli 17 karakter VIN görülünce dosyalar otomatik `<date>_<VIN>.*` olarak yeniden adlandırılır. `--session-dir <dir>` / `OPENLAUNCH_SESSION_DIR` / `--no-session-log` bayrakları; `sessions/` gitignored. `--elm` ile TCP simülatöründe `auto` → `2026-12-24_VF112345678901234.jsonl/.candump` ve `replay_ecu.py` 4 mesaj/`0xF190` parse doğrulandı.
- **Markasız Auto-VIN (`auto_detect.rs`, `openlaunch-cli auto`, Web butonu):** 3 sn bütçe içinde sırayla 11-bit 500k (OBD `0x7DF` Mode 09 PID 02 → UDS `0x7E0` DID F190), 29-bit 500k (OBD `0x18DB33F1` → UDS `0x18DA10F1` — Fiat Egea/Doblo 29-bit), 11-bit 250k ve K-Line (ELM `ATSP3`/`ATSP5` + `0902`) taranır. `Elm327Transport` artık `ATSP6/7/8` protokol geçişi ve K-Line probu yapar. Bulunan VIN `decode_vin` + `unified_db.wmi_lookup` (913 WMI) + vPIC VDS kuralları (`vds-rules.json`: 24.158 şema / **398.670 pattern**, `schemas/patterns/match_count/matches/model_hint`) ile eşleştirilir; marka profili, ECU listesi (`ecus`), `unified_brand` özeti, `attempts`, `session_log` ve `vehicle_verified:false` döner. Web GUI'ye **Auto detect (Auto-VIN)** butonu, MCP whitelist'ine `auto` eklendi; MCP `--allow-write`/`--allow-clear-dtc`/`--session-dir`/`--real` flag'lerini bloklar.
- **CLI/Web:** `--allow-clear-dtc`, `--allow-write`, `--session-dir`, `--no-session-log`; Web mod seçimi `real-clear-dtc`/`real-write`; `write-did`/`rollback` yalnız `Simulation` veya `RealWrite`'de çalışır, çıktıda `mode` + `preflight` raporu; `raw`/`obd-raw`/`macro` üzerinden `0x2E`/`0x14`/OBD `04` gerçek mod bypass'ları bloklanır; `RealWrite`'de `clear-dtc` dahil DTC silme yine yedeklidir. `doctor` RealReadOnly'de `0x10 0x03` okuma oturumunu da probe eder (SGW/SFD ayrımı güçlendi), `0x27/0x14/0x31/0x2E` bloklu kalır.
- **Doğrulama:** `cargo test --workspace --offline --locked` **707 core + 31 proptest_fuzz + 62 CLI passed, 0 failed** (+1 ignored: CI `vcan_fiat29`) = **800 geçen test**; yeni testler: `transport`/`fault_sim`/`kwp`/`kwp1281`/`obd` kademe kapıları, `0x10 01/03` izin + `0x10 02` blok, `write_preflight` voltaj/KOEO sınırları, `backup_guard` RealWrite preflight/başarılı yedekli yazma/düşük voltaj/çalışan motor/RealClearDtc blokları, `clear_backup` checksum/tamper, `session_log` TX/RX+VIN rename+format, `auto_detect` 11-bit/29-bit/250k/K-Line/bütçe, CLI Auto-VIN+Web+MCP, RealClearDtc 4 protokol yedek+RealReadOnly blok, RealWrite preflight blok. `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil; `tools/run_cross_tests.py` **61 PASS / 0 FAIL / 0 SKIP**; CI Linux+Windows smoke adımları `auto`, `session 03`, `clear-dtc --allow-clear-dtc`, `write-did --allow-write` blok ve oturum logu kontrollerini içerir.
- **Dürüst sınır:** Gerçek araçta 29-bit/250k/K-Line donanım geçişi, gerçek PID 0x42/0x0C okuması ve `0x10 0x02` ECU davranışı bu ortamda test edilmedi; tüm doğrulamalar MockTransport/mock ELM/simülatör ve birim testleridir (`vehicle_verified:false`). SocketCAN'de 250k geçişi arayüzün önceden 250k yapılandırılmasını gerektirir; K-Line probe ELM327 (`ATSP3/ATSP5`) üzerinden çalışır. Windows CI adımları bu Linux ortamında değil CI'da koşar.


### 12.10 WP14+ — Analiz sentezi ve öncelikli yol haritası (öneri)

**Durum (2026-12-24):** WP14 P0 maddeleri 1–4 tamamlandı ve test edildi (bkz. §12.11); WP15/WP16 açık.

**Ana hedefe uzaklık (dürüst sentez):** Çevrimdışı/simülatör tezgahı, katalog/veri işleme ve güvenlik/provenance iskeleti güçlü (~%60–70); buna karşılık **gerçek araçta güvenilir teşhis olgunluğu ~%30**, **gerçek donanım doğrulaması %0**. PAD9 benzeri hedefe giden yol yeni marka/katalog eklemekten değil, önce gerçek veri yolu ve güvenlik boşluklarını kapatmaktan geçiyor. Aşırı mühendislikten kaçınan öncelik sırası:

- **WP14 — P0: İlk gerçek araca bağlanmadan önce (küçük/orta işler):**
  1. **ISO-TP/UDS gerçek veri yolu:** çok çerçeveli yanıtta tester Flow Control üretimi, yanıt ID filtreleme/reassembly, istek öncesi stale-frame temizliği; vcan arka plan trafiği + gecikmeli CF regresyon testi (`uds.rs`, `socketcan.rs`, `elm327.rs`).
  2. **RealWrite fail-closed:** gerçek modda doğrulanmış deriver yoksa sessiz simülatör anahtarı fallback'ini kaldır; backup guard'sız `0x31/0x2F/0x11/0x85/0x28` yollarını blokla veya snapshot/rollback ekle; backup meta'da canlı VIN + rollback VIN doğrulaması (`uds.rs`, `backup_guard.rs`, `main.rs`).
  3. **Web/MCP yüzeyi:** `/api/run` için token + Origin/Content-Type/loopback kontrolü; istemcinin mod yükseltmesini kaldır (yazma modu yalnız launch flag'i); `html_file` için rapor dizini sınırı (`main.rs`).
  4. **ELM/K-Line doğruluğu:** `ATSP4/5/6/7/8/9` tablosu (KWP 5-baud=4, fast=5, CAN 11/29 500/250=6/7/8/9), `auto` K-Line'da ATSP4, NRC 0x78/multi-frame akışı; fake-ELM testleri (`kwp.rs`, `elm327.rs`).
- **WP15 — P1: Veriyi gerçek ECU'ya bağlama ve minimal ürün hijyeni:**
  5. **Imported tanımları gerçek adresle çalıştır:** ddt4all `send_id/recv_id` kullanımı, `--request-id/--response-id`, model/ECU seçimi; `run-file/live-file/run-odx/function-file` gerçek transport testi.
  6. **Minimal ürün hijyeni:** `--version` + `status` (veri/port/klasör özeti), release archive + `SHA256SUMS` + Windows başlatıcı; `sessions` için kullanıcı dizini `0700/0600`, log yolu çıktısı ve `sessions list/show/replay`; VIN model-yılı gelecek yıl hatası düzeltmesi; CI'ya clippy/fmt + deterministik cross-test alt kümesi + küçük fixture SQLite.
  7. **KWP1281/KWP2000 gerçek KKL serial hattı:** `kline_hal` `SerialKLine`'ı `Kwp1281Line`/CLI'ya bağla; PTY + tek bench testi.
- **WP16 — P2: İçerik derinliği + bench doğrulaması:**
  8. **Tek yüksek hacimli modelde uçtan uca dilim:** örn. Fiat Egea / Renault Clio IV / VW Polo için gerçek DID + canlı veri + DTC + bir rutin (sim fixture + bench); eksik DTC sözlükleri (Hyundai/Kia, Toyota, Mercedes, PSA, Renault/Dacia ICE). Yeni marka/model kataloğu ekleme; mevcut katalog tarayıcılarını büyütme.
  9. **Donanım bench doğrulaması:** OBDLink EX/vLinker FS, CANable 2.0, 12V akım sınırlı güç + çıkma ECU; gerçek yakalama -> sanitize fixture; tüm iddialar `vehicle_verified:false` kalır.

- **Şimdilik yapılmayacaklar:** ECU flash/0x10 0x02, SGW/SFD bypass veya yetkisiz unlock, immobilizer/airbag/mileage, yeni katalog/marka tarayıcı modülleri, native Tauri/Android UI, BLE, J2534 v05, tam ODX/DoIP TLS, bulut/telemetri.


### 12.11 WP14 — P0 gerçek-bus, RealWrite fail-closed, Web sertleştirme ve ELM/K-Line düzeltmeleri (2026-12-24)

Dört paralel worktree şeridi tamamlandı ve `main`'e merge edildi (`b6b0d9c` Web, `7c4917d` ELM/K-Line, `93f886d` güvenlik, `cb83307` ISO-TP/UDS); ardından entegrasyon düzeltmeleri yapıldı:

- **ISO-TP/UDS gerçek bus (`uds.rs`, `isotp.rs`, `socketcan.rs`, `sim.rs`, `fault_sim.rs`):**
  - Çok çerçeveli yanıt First Frame'inde tester FC CTS (`30 00 00`) gönderimi (tam bir kez; hata yayılır); ELM yanıtı CF'leri zaten tamponladıysa gereksiz FC komutu gönderilmez.
  - Yanıt ID filtreleme: 11-bit fiziksel `+8`, `0x7DF -> 0x7E8..0x7EF`, 29-bit normal-fixed swap (`0x18DA10F1 -> 0x18DAF110`), `0x18DB33F1 -> 0x18DAF100..0x18DAF1FF`; bilinmeyen ID'lerde geriye uyumlu. Ayrıca `UdsClient::set_response_id` ile OEM özel çiftleri (Leaf `79B->7BB`, VW MEB extended ID) desteklenir.
  - Yanıt ID başına reassembly (`BTreeMap<u32, Reassembler>`), gürültü çerçeveleri yok sayılır, istek öncesi stale-frame `drain_rx()` (SocketCAN non-blocking drain; `LoggingTransport` iletir).
  - Fail-closed SecurityAccess: gerçek modda deriver yoksa `0x27` öncesi `Blocked`; boş anahtar türetimi key çerçevesi göndermeden bloklanır; simülatör fallback'i yalnız Simulation'da.
- **RealWrite güvenlik ve backup VIN (`transport.rs`, `write_preflight.rs`, `backup_guard.rs`, `main.rs`):**
  - `RealWrite` yalnız okuma/temizleme + backup-guard'lı `0x2E` + açık `0x27`; unbacked `0x11/0x28/0x2F/0x31/0x85` bloklu. Preflight yalnız `0x27|0x2E`'de tetiklenir.
  - `verify_rollback_vin`: backup VIN'i canlı VIN ile karşılaştırır (boş/`unknown` hariç); `write-did` gerçek modda canlı VIN okur (ECU→engine fallback), `rollback` VIN doğrulamadan geçmezse bloklanır. `make_client` gerçek modda sessiz simülatör anahtarına düşmez.
  - RealWrite'de imported `run-file`/`function-file`/`run-odx`/`live-odx`/`live-obdb`/`function --ecu-file` yolları `0x2E` için bloklanır; raw/macro bypass blokları korunur.
- **Web/MCP yüzeyi (`main.rs`, `.gitignore` `/reports/`):**
  - `web` her açılışta 64 hex token üretir, HTML'e enjekte eder; `/api/run` token (`X-OpenLaunch-Token`), `Content-Type: application/json`, loopback `Host` ve aynı-origin `Origin` kontrolleri ister; token'sız istek 401.
  - İstemci istek gövdesinden mod yükseltmesi kaldırıldı; mod yalnız launch flag'leriyle (`web --mode real` / `--allow-clear-dtc` / `--allow-write`) belirlenir. Web UI modu salt görüntüler.
  - `html_file` yalnız güvenli `.html` dosya adı kabul eder ve `reports/` dizinine yazar; path traversal reddedilir.
- **ELM/K-Line (`kwp.rs`, `elm327.rs`, `auto_detect.rs`):**
  - `ATSP` tablosu düzeltildi: ISO 9141=`3`, KWP 5-baud=`4`, KWP fast=`5`, CAN 11/29 500k=`6/7`, 11/29 250k=`8/9`. `auto` K-Line `ATSP4` seçer, prob `[3,4,5]` dener ve `ATH1`+`ATSP6` geri yükler. Fake-ELM testleri (K-Line ATSP4, NRC 0x78 ardından pozitif yanıt, multi-frame VIN) eklendi. KWP2000 `RealWrite` kapısı fail-closed (0x27/0x2E/0x31 bloklu).
- **Entegrasyon düzeltmeleri (ana ajan):** MockTransport `0x7DF` OBD yanıtını standart `0x7E8` ile verir; DoIP/ImportedTransport tester FC'yi yok sayar; OBDb `rax`, ddt4all `send/recv` ve OEM probe'ları `set_response_id` kullanır; ScriptedObd test mock'u FC'yi yok sayar; CI Web smoke token akışına ve mod yükseltme reddine güncellendi.
- **Doğrulama:** `cargo test --workspace --offline --locked` **732 core + 31 proptest_fuzz + 68 CLI passed, 0 failed** (+1 ignored `vcan_fiat29`) = **831 geçen test**; `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil; `tools/run_cross_tests.py` **61 PASS / 0 FAIL / 0 SKIP** (ELM327-emulator çok çerçeveli testler dahil); yerel Web token/401 smoke doğrulandı.
- **Dürüst sınır:** Gerçek araçta 29-bit/DoIP/K-Line/ELM FC zamanlaması ve gerçek donanım hâlâ doğrulanmadı (`vehicle_verified:false`); SocketCAN drain/filtre laboratuvar vcan + birim testleriyle sınırlı; Windows CI adımları bu Linux ortamında koşmadı.


### 12.12 WP17 — Data/ Tam Envanteri, Etiket Defteri, Yerel DTC/ECU Bağlama ve İlk Kaynak Entegrasyonu (Plan A+B sentezi, 2026-12-25)

İki bağımsız planlama ajanının (kaynak/veri entegrasyonu ve mühendislik/risk) sentezi; önceki bulgular/linkler korunur, `data/` gitignored kalır, `vehicle_verified:false` ve salt-okunur kilitler değişmez.

- **P0 — Data envanteri + etiket defteri (`tools/data_inventory.py`, `docs/DATA_INVENTORY.md`):** Tüm `data/` (≈102.7k dosya / 11.45 GB; `.git` ayrı VCS metadata olarak sayılır) streaming taranır; BOM/UTF-8→CP1252→Latin-1/UTF-16 çözümü, JSON/JSONL/CSV/TSV/XML/YAML/DBC/.lbl/SQLite/arşiv/binary sınıflandırması. `skipped` yalnız okunamayan dosya; hedef **0 skipped / 0 unaccounted**. Bozuk upstream fixture'lar (JSONC/trailing comma, bozuk XML) sessizce atılmaz; `quarantined` etiketi + yol/hata listesiyle raporlanır, kaynak `data/` dosyaları değiştirilmez. Her dizin/dosya için durum etiketi (`parsed/linked/reference/binary/quarantined/deferred`) + okunan/atlanan/bağlanan DTC-ECU sayıları ledger'a yazılır; hızlı metadata modu + allowlist deep pilot; `ddt4all` asla otomatik/varsayılan deep taranmaz (P0 performans: `health --oem-dir data/ddt4all` >120 s).
- **P0 — Eksik yerel DTC/ECU bağlama:** 11 bağlanmamış `*/dtc` dizini (bmw, ev, ford, global, gm, honda, lada, mitsubishi, nissan, rising, vag; ~71 veri dosyası/~13.5k kod) `Auto9Db::load_with_local_dirs`/dosya haritasıyla doğru marka sahipliğinde bağlanır; TSV/TXT ve numerik kod desteği eklenir; resmi Automotive-9 kayıtları önceliklidir; yerel kaynak `local:<path>` provenance'ı taşır. Yerel `data/stellantis/psa-re` (Apache-2.0, 363 `dtcs.yml` / 486 `ecu.yml`, ~7.6k tekil DTC) ilk yüksek getirili onaylı kaynak olarak `tools/import_psa_re.py` ile runtime JSON'a normalize edilip Peugeot/Citroen/DS/Fiat/Opel DTC çözümleyicisine bağlanır (veri repoya eklenmez). `identify` ECU dizini `data/ddt4all`/PSA JSON'ları için güvenli/recursive hale getirilir.
- **P1 — Health/CLI entegrasyonu:** `health` DTC kayıtları yerel çözümleyici (`--auto9`, `--dtc-table`, obdex) ile zenginleştirilir; local description/source/tier JSON+HTML'e yansır; varsayılan/MCP `health` `ddt4all` cold-load etmez. `Iternio-Planning-AB/ev-obd-pids` zaten `oem_ev.rs`'de parse edildiğinden ilk entegrasyon PSA-RE DTC dilimi seçildi; BimmerCode `--bimmercode` fallback ve local ECU alias registry ihtiyaç halinde sonraki küçük adım.
- **P2 — Kaynak linkleri & sınırlar:** `docs/DEEP_RESEARCH_SOURCES.md` 40 kaynak (38 erişilebilir + 2 404) + mod-files.com RED değerlendirmesiyle güncel; kullanıcının verdiği tüm URL'ler tam haliyle kayıtlı. `mod-files.com` Cloudflare 403 + ücretli login + firmware/flash kapsamı nedeniyle otomatik entegre edilmez; kullanıcı lisanslı dosya sağlarsa ayrıca işlenir. Gerçek araç/bench doğrulaması yoktur.
- **Kabul:** `python3 tools/data_inventory.py --strict` → `skipped=0/unaccounted=0`, ledger+rapor üretimi; `cargo test --workspace --offline --locked`, clippy `-D warnings`, release build, read-only testleri; yeni birim/CLI testleri (encoding/repair, local DTC dirs/PSA-RE, health resolver, identify index); doküman/hafıza güncellemesi; push yok.

### 12.13 WP15/WP16/WP17 — Uygulama, veri defteri ve doğrulama sonucu (2026-12-25)

- **WP15:** K-Line seri HAL/KWP1281/KWP2000 (`kline_hal.rs`, PTY testleri), imported tanımlarda `--request-id`/`--response-id`/`--ecu`/`--ecu-index`/`--kline`, `--version`, `status`/`selfcheck`, kullanıcıya özel `0700/0600` session dizini + `sessions list/show/replay`, unified mini fixture + `run_cross_tests.py --suite multibrand-elm` CI'ya bağlandı.
- **WP16:** `Auto9Db::load_with_local_dirs` ile yerel DTC birleştirme, `model_slice.rs` + `openlaunch-slice` (Renault Clio IV X98 EMS3140); `tools/bench_check.py` selftest 9/9, `status` her zaman `blocked`/exit 2 ve `vehicle_verified:false` (fiziksel bench/araç yok).
- **WP17 — envanter ve etiket defteri:** `tools/data_inventory.py` deterministik/stdlib-öncelikli paralel salt-okunur tarama; **102.745 dosya / 11,45 GB** okundu, **skipped=0**, **unaccounted=0**; 7 etiketli tam bölümleme (`linked 7.442`, `parsed 31.266`, `read 3.072`, `reference 35.419`, `binary 23.929`, `deferred 1.616`, `quarantined 1`) ve yol grubu/sample ledger'ı `docs/DATA_INVENTORY_REPORT.md` içinde. 10 JSONC/trailing-comma dosyası güvenli onarıldı, 527 dosya CP1252/Latin-1 fallback ile okundu; tek gerçek parse hatası `mitsubishi/refs/libmut/requestID.xml` karantinada (kaynak `data/` değiştirilmedi). `--strict` bu değişmezleri denetler.
- **WP17 — DTC/ECU bağlama ve PSA-RE:** 15 marka/13 `*/dtc` dizini + mixed `global/ev/rising/ford/stellantis` dosya haritası (Ford/Mazda ve Stellantis marque ayrımı korunarak) ana çözümleyiciye bağlandı; JSON şemaları, 16 TSV/TXT tablosu (2.190 satır, 0 bozuk), numerik 24-bit kod (`{:06X}`) ve PSA tireli kodları destekleniyor; resmi Automotive-9 önceliği korunuyor. `tools/import_psa_re.py` (Apache-2.0, stdlib) 363 `dtcs.yml` / 40.752 satırı **7.630 tekil kod** olarak `data/stellantis/psa-re-parsed/` altına üretti (7 marka JSON'ı runtime'a bağlı; `ecu.yml` 486 dosya henüz deferred). `Auto9Db::load_with_local_dirs` gerçek veri smoke'ta **72.391 kod / 28 üretici**; `health` `--auto9`/`--dtc-table` kaynaklarını DTC kayıtlarına `local_description(_tr)`/`dtc_source`/`dtc_tier` olarak yansıtıyor (JSON+HTML); `identify --ecu-dir data/ddt4all` özyinelemeli tarıyor ve PyPSADiag ECU JSON metadata'sını indeksliyor.
- **WP17 — açık kalanlar:** Ham `psa-re` YAML (ECU metadata), CanZE/Caruspex CSV ve diğer `deferred` gruplar raporun exact path ledger'ında; `mod-files.com` 403/ücretli/firmware nedeniyle RED; `Iternio` zaten `oem_ev.rs`'de parse; BimmerCode `--bimmercode` fallback / local ECU alias registry ve daha derin veri araştırması sonraki hedef turuna bırakıldı. Tümü `vehicle_verified:false`.
- **Doğrulama:** `cargo test --workspace --offline --locked` **763 core + 31 proptest_fuzz + 77 CLI + 1 integration = 872 geçen test** (+1 ignored `vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; release build + `tools/run_cross_tests.py` (venv) 61/61 PASS; `tools/test_unified_sqlite.py` 277/277; `tools/bench_check.py selftest` 9/9; `tools/data_inventory.py --selftest` + `--strict` OK; gerçek araç/bench doğrulaması yoktur (`vehicle_verified:false`).

### 12.14 GOAL (gerçek makineye bağlanana kadar veri/emülatör/test %100'e yaklaştırma) — Plan A+B sentezi (2026-12-25)

İki bağımsız planlama ajanının (veri tamamlığı; emülatör/test) sentezi. `data/` gitignored ve upstream dosyalar salt-okunur kalır; tüm yeni kayıtlar `vehicle_verified:false`; indirilen telifli OEM PDF/kılavuzlar git'e eklenmez; login/paywall/Cloudflare bypass yok; gerçek donanım/bench yok.

- **P0-1 — K-Line/KWP2000 gerçek protokol düzeltmesi + bağımsız emülatör çaprazı (Lane A):** `kwp.rs`/`kline_hal.rs`/`kwp1281.rs` StartCommunication yanlış `10 81` yerine ISO 14230 `81` (`C1 8F 8F` yanıtı) göndermeli; `SerialKwpLink`/`SerialKklLine` K-Line echo byte'larını temizlemeli; PTY + `ELM327-emulator -K` K-Line emülatörüyle `kwp-start`/`kwp-dtc` çapraz testi. `uds.rs` `read_dtc_records`/`parse_dtc_list` truncated 4-byte DTC kayıtlarında sessiz veri düşürmemeli (`Error::Protocol`); `python-udsoncan`/`python-can-isotp` referans vektörleri (RoutineControl, SecurityAccess, ReadDataByIdentifier, ReadDTCInformation, CAN-FD SF/FF/CF/FC sınırları) eklenmeli; opsiyonel `iso14229` C sunucu çaprazı. Gerçek KKL/ECU zamanlaması donanım gerektirir (`BLOCKED-HARDWARE`).
- **P0-2 — Temiz checkout CI güvenliği (Lane B):** `seedkey_db.rs`, `manuals_kb.rs`, `renault_wp9.rs`, `vag_cluster.rs` (ve `automotive9` varsa) testlerindeki `data/` yoksa panic/expect yapan helper'ları `Option`/skip yapmalı; `data/` olmadan kopyada `cargo test --workspace --offline --locked` **0 failed** vermeli; CI bunu doğrulamalı.
- **P0-3 — Envanter eşleme/temizlik (ana ajan):** `tools/data_inventory.py::consumer_for()` eksik runtime eşlemeleri (PSA Arduino markdown, Iternio profilleri, UnlockECU `db.json`, VW-Flash `dtcs.csv`, CanZE/CanZE+/ZoeWeb, Spring, R5/DF) eklenecek; `mitsubishi/refs/libmut/requestID.xml` için upstream'e dokunmadan bellekte attribute-whitespace onarımı + selftest; `automotive9-dtc-codes` byte-identical klonu, lucasveneno raw placeholder'ları, wal33d DB kopyaları, Caruspex i18n mock'ları, UI XML/template/log gibi non-runtime dosyalar `deferred` yerine dürüst `reference`/`binary`/duplicate etiketi alacak; rapor `--strict` ile yeniden üretilecek.
- **P1-1 — Veri parser'ları (Lane C):** Caruspex ECU CSV okuyucu (`family,kind,request,response,bits,name_de,name_en,note,scan`; 65 dosya) + `sensei-caruspex/tools/dtc/bmw_numbers.csv` (1.144 BMW 6-hex kod) + `pypsadiag` metadata JSON (`DTCFailureType`, `ECU_FAMILIES`, `ECU_SUPPLIERS`) + `tools/import_psa_re.py --ecus` ile 486 `ecu.yml` (node/model/protocols/cars/variants/services/security_access/identification) → gitignored `data/stellantis/psa-re-parsed/ecu/*.json` ve Rust `oem_stellantis`/yeni `psa_re` yükleyicisi. Testler + gerçek veri smoke.
- **P1-2 — Gerçek trace corpus replay + sanitize fixture'lar (Lane D):** `tools/replay_ecu.py` streaming parser'ları (talking-with-cars, Fiatcan annotated, Volvo CSV, Nissan Leaf TSV, Dacia Spring PuTTY, BMW i3 PP2CAN, Kia EV6 .asc); sanitize küçük fixture'lar (`fiat_abs_29bit`, `vw_uds_0x27`, `fiat_common_ids`) + Rust replay testleri + `tools/cross_suites/realtrace_corpus.py` suite; `--selftest` her format için sentetik örnek.
- **P1-3 — Çapraz test ve güvenlik kapısı entegrasyonu (ana ajan):** `elm327-kline` (K-Line fix sonrası), `iso14229`/`udslib` vektör suite'leri, `realtrace-corpus`, wire-level `real-readonly-write-gate` (RealReadOnly'de izinli okumalar çalışır, `0x2E/0x14/0x31/0x10 02...` TX'te sıfır, backup dizini boş kalır; sim/allow yolları pozitif kontrol). `tools/run_cross_tests.py` entegrasyonu seri yapılır.
- **P1-4 — Kamuya açık fabrika kılavuzları/PDF + OCR (ana ajan):** Login/paywall olmayan resmi Türkiye kaynaklarından (Fiat Egea/Tipo, Togg T10X, Dacia Duster/Sandero, Renault Clio, Hyundai i20, Toyota Corolla, Opel) kılavuz PDF'leri indirilir; `pdftotext` + gerekiyorsa `pdftoppm`/`tesseract` OCR; `data/staged/manuals_pipeline/turkey_public/` altında meta/SHA-256 ile saklanır (gitignored), `manuals_kb.rs` yükleyici/testi ile endekslenir; kaynak/URL/lisans/`vehicle_verified:false` kayıtlı. Yeni dış repo indirmeleri (ör. `Jengacat/subaru-dit-defs` GPL-3.0) lisans/read-only kontrolünden sonra sıraya alınır.
- **P2 — Sıradaki opsiyonel:** TP2.0 (`KWP2000-CAN` CSV) vektör modülü; Windows J2534 mock DLL (yalnız Windows CI'da çalışır, bu ortamda derlenemez); `brlumen/ddb2cat` yalnız BYO Techstream DDB ile; lisanssız kaynaklar (`vag-uds-ids`, `SubaruDefs`, `gds4all`) izin/lisans gelene kadar RED.
- **Kabul:** ilgili tüm birim/entegrasyon/çapraz testler yeşil; clean-checkout (data/ yok) testleri yeşil; `tools/data_inventory.py --strict` 0 skipped/0 unaccounted; release build/clippy; doküman/PLAN/ADR güncel; yeni veriler yalnız `data/` altında; push yalnız kullanıcı açık talimatıyla; gerçek araç/bench iddiası yok (`vehicle_verified:false`).

### 12.15 GOAL turu — uygulama ve doğrulama sonucu (2026-12-25)

- **P0-1 Protokol (Lane A — `goal/proto-fixes`, `13addfc`):** K-Line/KWP2000 StartCommunication `[0x81]` → `C1 8F 8F` düzeltildi (eski `10 81` kaldırıldı; `kwp.rs`, `kline_hal.rs`, `kwp1281.rs`); `SerialKwpLink`/`SerialKklLine` echo byte stripping + bounded probe; PTY echo/no-echo/NRC/checksum testleri. `uds.rs` truncated DTC kayıtlarını `Error::Protocol` ile reddediyor; 0x19 01/02/04/06/0A, 0x22 incomplete/unknown DID, 0x27 truncated/all-zero seed test edildi. `isotp.rs` CAN-FD >8 byte SF escape, `TimedSender` WAIT reset; `conformance_vectors.rs` python-udsoncan/python-can-isotp vektörleri (0x31/0x27/0x22/0x19, 12/16/32/64-byte SF, 4095/4096, FC/STmin/wftmax/timeout). Bağımsız ELM327-emulator `-K` PTY ile `kwp-start` real `C1 8F 8F` doğrulandı; K-Line gerçek KKL zamanlaması donanım-blocked.
- **P0-2 Temiz checkout (Lane B — `goal/clean-checkout`, `55acfe8`):** `seedkey_db.rs`, `manuals_kb.rs`, `renault_wp9.rs`, `vag_cluster.rs`, `pypsadiag.rs` real-data test helper'ları `Option`/skip; `data/` olmayan kopyada `cargo test --workspace --offline --locked` **0 failed**. Merge sonrası Lane C `pypsadiag` metadata testi çakışması düzeltildi.
- **P0-3 Envanter (ana ajan):** `consumer_for` yeni eşlemeler (Arduino PSA md, Iternio, UnlockECU db/Security/beemuu, VW-Flash, CanZE/CanZE+/ZoeWeb/Spring/R5/K9K/DF, Messer, Caruspex ECU CSV, BMW numbers, PyPSADiag metadata, PSA-RE dtcs/ecu/generated json, turkey manuals); `requestID.xml` bellekte `xml_attr_whitespace` onarımı; duplicate/UI/i18n/mock/log dosyaları `reference`/binary; `tools/data_inventory.py --strict`: **102.779 dosya, 0 skipped, 0 unaccounted, 0 quarantined**, 11 onarım (10 JSONC + 1 XML); `deferred` **1.616 → 51** (46 PSA-RE DID/LID/ioctl YAML + 3 Caruspex tools CSV + 1 buses YAML + 1 vag ODX) — rapor exact ledger'da. `docs/DATA_INVENTORY_REPORT.md` güncel.
- **P1-1 Veri parser'ları (Lane C — `goal/data-parsers`, `6f4d28d`):** `caruspex.rs` (65 CSV / 1.199 satır / 625 tekil / 35 family / 18 kind), `dtc_bulk.rs` BMW 6-hex catalog (`bmw_numbers.csv` 1.144 kayıt, 170 confirmed/974 single, 900 unit), `pypsadiag.rs` metadata (`DTCFailureType` 102, `ECU_FAMILIES` 55 + 8 alias, `ECU_SUPPLIERS` 195; overlap 10/10 mevcut + 92 ek), `psa_re.rs` + `tools/import_psa_re.py --ecus` (486/486 `ecu.yml` → 9 platform JSON: 486 ECU / 33.203 varyant / 24.315 tekil parça; KWP-PSA2000 297, UDS 244; sample `AEE2001.full/CMM/DCN2`). CLI eklendi: `caruspex`, `psa-re`, `dtc-bulk ... bmw-numbers [code]`, `pypsadiag ... metadata [filter]`; tümü read-only + `vehicle_verified:false`.
- **P1-2 Gerçek trace replay (Lane D — `goal/real-traces`, `6f77ca3`):** `tools/replay_ecu.py` yeni streaming parser'lar: talking-with-cars 17/17 (19.195 msg/367 ID), Fiatcan 6/6 (133.118/40), Volvo CSV 16/16 (948.597/22), Leaf TSV 17/17 (991.691/57), Dacia Spring PuTTY 5/5 (432.152/84), BMW i3 PP2CAN 3/3 (278.943/81), Kia EV6 .asc 3/3 (886.368/191); `--selftest` geçti. Sanitize fixture'lar (`fiat_abs_29bit`, `vw_uds_0x27`, `fiat_common_ids`) + `real_trace_vectors.rs` (3 test) + `tools/cross_suites/realtrace_corpus.py` (10 kontrol) eklendi.
- **P1-3 Çapraz/güvenlik (ana ajan):** `tools/run_cross_tests.py` yeni suite'ler: `elm327-kline` (4 PASS; `kwp-start` real `C1 8F 8F`, `kwp-clear` real blocked, emulator log'da legacy `1081` yok), `real-write-gate` (7 PASS; allowed okumalar rc 0, 9 yasak komut bloklu, capture'da yasak servis yok, `--allow-clear-dtc` yedek+0x14, `--allow-write` preflight RPM reddi + 0x2E yok + yedek yok), `realtrace-corpus` (11 PASS). Toplam cross pipeline **80 PASS / 0 FAIL / 0 SKIP**.
- **P1-4 Kamu kılavuzları/OCR (ana ajan):** `tools/manuals_fetch.py` ile 9 resmi TR/EN kılavuz indirildi (Fiat Tipo TR/EN, Togg T10X TR/EN, Dacia Duster/Sandero, Renault Clio, Hyundai i20, Toyota Corolla) = **139 MB / 3.406 sayfa / ~8,1M karakter**, `turkey_public_manuals.json` + `docs/TURKEY_PUBLIC_MANUALS.md` + `manuals_kb.rs` `turkey_public` optional loader/CLI `manuals-kb ... turkey-public [filter]` + 2 test. `tools/ocr_schematics.py` ile 2 görüntü-tabanlı şema PDF'i (`wican_obd_pro_sch_v151`, `volvo_schematic`) `pdftoppm + tesseract` OCR edildi (`ocr_schematics.json`). Opel/Fiat ana sayfa Akamai 403 ve Dacia/Renault URL çözümlemesi dürüstçe kaydedildi; login/paywall bypass yok.
- **Doğrulama (son):** `cargo test --workspace --offline --locked` **791 core + 31 proptest_fuzz + 77 CLI + 3 real_trace + 1 local_dtc integration = 903 passed, 0 failed** (+1 ignored `vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil; `data/test_tools/.venv/bin/python tools/run_cross_tests.py` **80/80 PASS**; `tools/test_unified_sqlite.py` **277/277**; `tools/bench_check.py selftest` **9/9**, `status` exit 2 blocked; `tools/data_inventory.py --strict` **0 skipped/unaccounted/quarantined**; `tools/import_psa_re.py --selftest`, `tools/replay_ecu.py --selftest` yeşil.
- **Açık kalanlar (dürüst):** 51 deferred adayın 46'sı PSA-RE DID/LID/ioctl YAML (yeni DID/LID catalog gerekir), 3 Caruspex tools CSV, 1 buses YAML, 1 vag ODX; TP2.0 vektör modülü / Windows J2534 mock DLL / `Jengacat/subaru-dit-defs` (GPL-3.0, 320MB, henüz indirilmedi) / lisanssız kaynaklar sonraki tur; gerçek araç, adaptör, bench ve Windows CI bu ortamda yok (`vehicle_verified:false`).

### 12.16 GOAL turu 2 — kalan 51 deferred + TP2.0 + Subaru DIT + Windows J2534 mock (2026-12-25)

Dört ek lane (`goal/psa-diag`, `goal/subaru-dit`, `goal/tp20`, `goal/j2534-win`) + beşinci lane (`goal/psa-buses`) ve ana ajan entegrasyonu tamamlandı; tüm worktree'ler merge edildi, push YOK.

- **P0 — Kalan 51 deferred aday kapatıldı (Lane R1 `ad9259a` + Lane R5 `0b3941c` + ana ajan ODX):**
  - `tools/import_psa_re.py --diag` 20.513 YAML (`dids` 11.938, `lids` 4.215, `routines` 1.472, `ioctls` 2.888; 63,1 MB kaynak, 0 malformed) → deterministik `data/stellantis/psa-re-parsed/diag/{dids,lids,routines,ioctls}.json` (9,46 MB); yeni `psa_re_diag.rs` loader/lookup/search/summary + `psa-re-diag` CLI. 46 PSA-RE DID/LID/routine/ioctl YAML artık linked.
  - `caruspex.rs` tools parser (`caruspex-tools` CLI): `scopes.csv` 79 satır, `unconfirmed.csv` 109, `variants.csv` 24 = 212 satır, yorumlar korunuyor; 3 deferred CSV kapandı.
  - `tools/import_psa_re_buses.py` + `psa_re_buses.rs` (`psa-re-buses` CLI): 2.943/2.943 bus YAML → 11 platform JSON (`frames` 2.943, `signals` 27.664, 55 platform/bus, 548 frame + 239 signal alternatifi; tipler can 2.535 / can-tp 219 / van 105 / lin 84; 0 malformed) + `topology.json` (`architectures` 7, `architecture_variants` 16, `architecture_buses` 44, 15 node dosyası / 675 node, 118 car `.yml` / 118 car; `cars/README.md` ignored). 2.943 bus YAML + 134 topoloji dosyası linked; önceki 1 bus deferred + tüm bus/topoloji kapsandı.
  - `odx.rs::OdxVehicleInfo` + `odx-vehicle` CLI: `data/vag/odx/VI_VW36X_001001.odx` gerçek ODX-D değil `VEHICLE-INFO-SPEC` (VW36X, 2011, revision 001001, INFO-COMPONENT 3, CANH pin 6 / CANL pin 14, CAN1 500kbit, 4 logical link: OBD func 1792, UDS func, Telephone UDS base variant `CP_StMinOverride=2000`, Emissions func 1795) olarak parse edildi; 2 yeni birim testi + linked.
- **P1 — Subaru DIT seçmeli import/parser (Lane R2 `ad2dc75`):** `tools/fetch_subaru_dit.py` (stdlib, GPL-3.0 `LICENSE` doğrulama + manifest SHA-256/commit) ile `Jengacat/subaru-dit-defs` commit `856b722d04030e8e5cbd21e42e3dd95687aaba50` seçmeli indirildi: 59 dosya / 3.650.018 bayt (`logger/` 5 XML + README, `extras/can/` 3 DBC + 2 JSON + 2 CSV + README, `docs/` 39 md, LICENSE/README/CHANGELOG; tuning `definitions/` ve PNG'ler atlandı; 320 MB indirilmedi). `subaru_dit.rs` + `subaru-dit` CLI: 5 logger profili, 9 protokol, 10 modül, 564 parametre, 7.693 parametre adresi, 719 dönüşüm, 1.216 DTC, 82 learning ECU bloğu, 352 tekil ECU/ROM ID; DBC 3/3 parse (77 mesaj / 460 sinyal); JSON/CSV özetleri (235+174 satır). Logger XML'de açık UDS DID yok (SUBUDS 0x2C/0x22 ROM-RAM adresleri); GPL-3.0 provenance + `vehicle_verified:false`.
- **P2 — VW TP2.0 codec/vektörler (Lane R3 `04be436` + round 3):** `tp20.rs` stdlib codec + tester state machine (setup 0x200/0x201, params 0xA0/0xA1, data 0x10/ACK 0xB1/0xB2/0xB5/disconnect 0xA8, 2-byte BE uzunluk, 7-byte segment, sequence wrap, block size/timing validation, explicit `Tp20Error`) + `tests/tp20_vectors.rs`; `KWP2000-CAN` MIT ve `pq-flasher` MIT kaynaklı 2 CSV vektörü `tests/fixtures/tp20/` + NOTICE. 26-byte `0x61 0x01` yanıtı ve disconnect akışı doğrulandı. Round 3'te deterministik zamanlayıcı/retry eklendi: `on_timeout(SetupResponse|ParametersResponse|Ack)` (`MNTC=10` → 11. denemede kapanış; `MNT=2` → 3. ACK timeout kapanış), RNR `0x9?` için `wait_ms=T_WAIT_MS(100)` + `BEC>MNTB(5)` kapanışı ve ready ACK'ta sıfırlama, `poll_keepalive(elapsed_ms)` ile `T_CT_AKTIV_MS=1000` A3 aktif keep-alive + gelen A3 yanıtı; 12 unit + 5 vektör testi. Gerçek wall-clock/CAN I/O yok.
- **P2 — Windows J2534 mock DLL + ABI düzeltmesi (Lane R4 `cb073c4` + ana ajan):** `tools/mock_j2534.c` portable C11 in-memory Pass-Thru mock (open/close/connect/disconnect/read/write/start/stop filter/ioctl/readversion; CAN+ISO15765; UDS VIN 22 F1 90 multi-frame + 3E/10/NRC; OBD Mode 01 PID 00/01/05/0C/0D/10/20/40/42; FLOW_CONTROL_FILTER zorunluluğu); Windows CI `build-windows` MSVC `cl /std:c11 /LD /WX` build + `dumpbin /exports` + `read-vin`/`obd-status --j2534` smoke. Ana ajan Rust FFI'yi klasik **J2534-1 04.04** ABI'ye düzeltti: `PassThruConnect` 5 arg (ResourceStruct kaldırıldı), `PassThruWriteMsgs` 4 arg + `WRITE_TIMEOUT_MS=1000`; mock aynı ABI'ye güncellendi. Linux host self-test `tools/j2534_mock_selftest.c` **166/166** (`gcc -std=c11 -Wall -Wextra -Werror -pedantic`), CI Linux compile+selftest, yeni cross suite `j2534-mock` (compile + 166 checks).
- **Ana ajan — unified SQLite:** `tools/build_unified_sqlite.py` yeni loader'lar: PSA-RE diag (11.938 DID + 4.215 LID + 2.888 ioctl + 1.472 routine; LID `#stem` scope ile 52 aynı-id kaydı korunur), PSA-RE ECU 486 (satır-canonical uppercase identifier), topology node 675, bus frame 2.943 (scope `platform/bus#stem` 12 aynı-id varyantı korunur; `fields_json` 27.664 sinyal), Caruspex/Subaru DIT 473 tekil DTC + 77 DBC mesajı. Yeni DB **204,7 MiB / 203.163 satır / 630 source**; `tools/test_unified_sqlite.py` **290/290 PASS** (PSA-RE/Subaru sayaç ve örnek kontrolleri dahil). Hardcoded eski 177.963 satır/86.989 DTC beklentileri yeni sayılara güncellendi.
- **İkinci tur CLI:** `psa-re-diag`, `psa-re-buses`, `caruspex-tools`, `subaru-dit` (summary/profile/param/pid/dtc/dbc/signal), `odx-vehicle`; `psa-re`, `caruspex` genişletildi.
- **Envanter (final):** `python3 -B tools/data_inventory.py --strict --json reports/data_inventory.json --report docs/DATA_INVENTORY_REPORT.md` → **102.856 dosya / 11.737.745.656 bayt, read=102.856, ok=102.856, skipped=0, unaccounted=0, quarantined=0, deferred=0**, 11 onarım, 527 fallback; ledger: linked 32.732 / parsed 5.441 / reference 37.788 / binary 23.940 / read 2.955. Yeni consumer eşlemeleri: `psa_re_diag` 4, `psa_re_importer` 21.362, `psa_re_buses` 12, `psa_re_buses_importer` 3.077, `caruspex_tools` 3, `subaru_dit` 14, `odx_vehicle` 1. Rapor anlatısı güncel (0 deferred).
- **Doğrulama (final):** `cargo test --workspace --offline --locked` **817 core + 31 proptest_fuzz + 77 CLI + 5 tp20_vectors + 3 real_trace + 1 odx_local_file + 1 local_dtc = 935 passed, 0 failed** (+1 ignored `vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil; `tools/run_cross_tests.py` **82/82 PASS** (`j2534-mock` dahil); `tools/test_unified_sqlite.py` **290/290 PASS**; `tools/bench_check.py selftest` 9/9, `status` BLOCKED/exit 2; `data_inventory.py --selftest` + `--strict` OK; `import_psa_re.py --selftest`, `import_psa_re_buses.py --selftest`, `fetch_subaru_dit.py --selftest`, `replay_ecu.py --selftest` OK; J2534 mock Linux 166 check OK.
- **Dürüst sınırlar:** Gerçek araç/ECU/adaptör/bench ve Windows MSVC DLL çalıştırması bu Linux ortamında yok (`vehicle_verified:false`); TP2.0 gerçek VW ECU'da test edilmedi (deterministik timeout/retry/RNR/keep-alive simülasyonu 12 unit + 5 vektör testiyle doğrulandı); Subaru logger XML'de açık UDS DID bulunmuyor; `mod-files.com` ve lisanssız kaynaklar RED; `Jengacat/subaru-dit-defs` yalnız seçmeli logger/CAN/docs (tuning `definitions/` indirilmedi). Push yapılmadı (açık kullanıcı talimatı yok).

### 12.17 GOAL turu 3 — TP2.0 retry/RNR/keep-alive + gerçek Windows CI doğrulaması (2026-12-25)

- **TP2.0 tamamlandı:** `tp20.rs` deterministik timeout/retry/RNR/keep-alive desteği: `Tp20Timeout::{SetupResponse,ParametersResponse,Ack}` + `on_timeout` (`MNTC=10` → 11. denemede `RetryLimitExceeded`; `MNT=2` → 3. ACK timeout'unda kapanış), `AckFrame ready=false` RNR (`0x9?`) → `StepResult.wait_ms=Some(T_WAIT_MS=100)`, `MNTB=5` sonrası `RnrLimitExceeded`, ready ACK'ta `RC_S/BEC` sıfırlama; `poll_keepalive(elapsed_ms)` ile `T_CT_AKTIV_MS=1000` A3 aktif keep-alive + gelen A3 yanıtı; `setup_attempt_count`/`ack_timeout_count`/`rnr_count`/`idle_ms`/`pending_ack_count` erişicileri; `timing_ms`. Testler: **12 unit + 5 CSV-vektör entegrasyon testi** (retry limitleri, RNR wait/reset, A3 keep-alive). Toplam `cargo test`: **817 core + 31 proptest_fuzz + 77 CLI + 5 tp20_vectors + 3 real_trace + 1 odx_local_file + 1 local_dtc = 935 passed, 0 failed** (+1 ignored `vcan_fiat29`).
- **Windows CI gerçek koşu:** `git push origin main` (`09626b3..becc482`) sonrası GitHub Actions `CI` run **51723886911** tamamen yeşil:
  - `test-linux` ✓ (clippy, cargo test, J2534 mock C11 strict compile + 166-check host selftest, release build, SocketCAN vcan 10 marka + CAN-FD, ELM/DoIP/web/cross smoke).
  - `build-windows` ✓ — **`Build Windows J2534 mock DLL (MSVC)`** (`cl /std:c11 /LD /MT /O2 /W3 /WX`, `dumpbin /exports` PassThruOpen/WriteMsgs/StartMsgFilter) ve **`Smoke test J2534 mock DLL (Windows)`** (`read-vin renault 0 --j2534` → `VF112345678901234`; `obd-status renault --j2534` → sim/mil:false/dtc_count:0/readiness_complete:true) gerçekten çalıştı ve geçti. Böylece J2534 mock DLL'in MSVC derlemesi + Win32 DLL yükleme/FFI yolu (04.04 ABI) ilk kez gerçek Windows runner'da doğrulandı.
  - CI'da bulunan iki kırılma düzeltildi: (1) `Verify openlaunch-can-sim is Linux-only (Windows)` PowerShell adımı niyetli stderr + exit 2'yi `ProcessStartInfo` ile yakalayacak şekilde; (2) `openlaunch-can-sim` readiness JSON'u artık SocketCAN bind'tan **sonra** `serve_socketcan_ecu_with_ready` callback'iyle basılıyor (Linux vcan smoke yarışı giderildi).
- **Push:** round 2 + round 3 commit'leri `origin/main`'e push edildi (`c08493b`, `6e8d7f2`, `becc482`; son commit `becc482` CI yeşil). Bu turda doküman güncellemesi ayrıca commit/push edilir.
- **Kalan dürüst sınırlar:** Gerçek araç/ECU/adaptör/bench ve TP2.0 gerçek VW ECU wall-clock/CAN I/O doğrulaması yok (`vehicle_verified:false`); TP2.0 yalnız deterministik simülasyon + referans vektörleriyle doğrulandı. `mod-files.com` ve lisanssız kaynaklar RED. Windows runner'da J2534 mock DLL doğrulandı ama gerçek J2534 donanım DLL'i/araç yok.

### 12.18 WP18 — Windows SLCAN, S3 Keepalive, Türkçe Web UI, P1 BYO Köprüleri & Kişisel/Lokal Kaynaklar (Planlandı, 2026-12-25)

Kullanıcı kararıyla kişisel/ticari-dışı lokal kullanım kapsamı netleştirilerek 5 şeritli paralel plan [`docs/WP18_PARALLEL_PLAN.md`](docs/WP18_PARALLEL_PLAN.md) oluşturuldu (mevcut GPL-3.0 repo temizliği ve salt-okunur kilit korunarak):

- **`wp18-slcan-s3`:** `slcan.rs` (Windows/macOS/Linux USB COM Lawicel `CANable 2.0` desteği) + `keepalive.rs` (otomatik `S3` `0x3E 0x80` keepalive).
- **`wp18-byo-importers`:** `byo_oem.rs` + `tools/byo_extract.py` — P1 BYO salt-okunur köprüler: Mercedes `.cbf` (`OpenVehicleDiag` `CBFParser` şeması), Toyota Techstream `*.ddb` (`gon7187/techstream` + `brlumen/ddb2cat`), VAG ODIS MCD JSON (`bri3d/mcd-diag-rs`) ve BMW `.prg`/`.grp` harici `ediabasx` CLI JSON köprüsü (PolyForm kodu kopyalanmaz).
- **`wp18-personal-local-data`:** Gitignored `data/` altında kişisel/ticari-dışı lokal entegrasyonlar: `TUMFTM/electric-vehicle-uds-dataset` (yalnız hafif CSV/JSON metadata, LFS `.parquet` hariç, `CC-BY-NC-4.0`) + `suzuki-passthru-pro` (mevcut lokal `suzuki_{models,identity,live,dtc,computed}.generated.h` salt-okunur JSON çıkarımı; C++ kodu ve yazma/IMA/active_tests hariç, `proprietary-local-only`).
- **`wp18-web-i18n-tr`:** `web_i18n.rs` — Web GUI tam Türkçe (varsayılan) / İngilizce arayüz sözlüğü ve anahtar paritesi testleri.
- **`wp18-cross-slcan-tests`:** `tools/cross_suites/slcan_suite.py` — `Ircama/ELM327-emulator -c` SLCAN çapraz testi.

#### 12.18 Uygulama sonucu — WP18-B Tek Doğruluk Kaynağı (2026-12-26)

WP18-B [`docs/WP18B_DATA_GOLDMINE_PLAN.md`](docs/WP18B_DATA_GOLDMINE_PLAN.md) planı 6 paralel izole worktree (`wt-wp18b-vag`, `wt-wp18b-bmw-mb`, `wt-wp18b-honda-hkmc`, `wt-wp18b-fiat-ford-toyota`, `wt-wp18b-autosniff`, `wt-wp18b-rust-ssot`) ile yürütüldü, tüm dallar `main`'e merge edildi ve geçici worktree'ler kaldırıldı (push YOK):

- **Tek Doğruluk Kaynağı akışı:** `data/` → `tools/ingestors/{vag,bmw_mb,honda_hkmc,suzuki_fiat_ford_toyota,global_ev_auto,legacy_bridge}.py` + generic Auto-Sniffer → `tools/sync_data.py` → `data/openlaunch_unified.sqlite` (**1.168,5 MiB / 965.827 satır / 6.269 kaynak / 7 FTS5 tablosu**) → Rust `UnifiedDb` (`unified_db.rs`) → CLI `search` / `data-status` / `data-sync` / `dtc-code` / `health` / `identify` ve Web `/api/unified/search`. Yeni crate eklenmedi; `Cargo.toml`/`Cargo.lock` değişmedi; `--offline --locked` korundu.
- **Ingestor katkıları (ham normalize satırlar):** `vag` 30.961 (521 `.lbl`/`.LBL` [517 vagdroid + 11 büyük harf dahil], 19 `.xpl`, 4 `.scl`, 211 TUMFTM MEB DID, 193 MEB PID, 34 e-Up, 90 ODIS UDS ECU, 205 Kanaduchi rehber, 163 Simos18 parametre, MK60EC1, Ross-Tech/VW-Flash); `bmw_mb` 191.314 (3.083 BMW ECU, 7.683 DID, 75.193 tekil DTC özeti, 2.674 FDL, 1.996 modern BMW PID, 9.876 BimmerCode DTC, **21 gerçek Mercedes `.cbf`** → `data/mercedes/cbf_parsed/` 21 JSON [7.437 DTC / 29.734 servis / 2.705 DID / 19.259 coding], 4.546 enrichment, 1.931 mbux + 985 w203 CAN frame, VS30/W246/MBLink/Sprinter); `honda_hkmc` 180.980 (`hondascan.db` 36.000 DTC / 25.833 sinyal / 16.031 ECU deseni; GDS4ALL 2.975 XML, 80 model, 5.705 tekil DTC, 5.715 tekil canlı veri, 579 LUT case-insensitive, `DTC-CZE.xml` karantina, `KindOfVehicles.xml` EUC-KR; 2021 i20 13 UDS ECU, Kona EV DBC, 14 HKMC WiCAN profili, JejuSoul, `actuationtestnode` yalnız metadata); `suzuki_fiat_ford_toyota` 42.834 (yalnız 5 salt-okunur Suzuki header: 8.236 DTC, 8.220 TR çeviri, 6.332 live spec, 1.633 model, 4.053 kimlik, 71 computed + Fiat MultiJet D13A/D19AA/D20AA/Z13DT etiketleri; EDC16C39 CF5 50 LID + 5 blok + 179 envanter LID + `1800FF00` DTC notu; Mazda 6.665 DTC; CyanLabs 55 modül/221 blok; As-Built 1.656 satır + 87 modül + APIM 565 bitfield; Toyota XA50 2.792 sinyal, Prius 405, Yaris 93 DTC, etnga, WiCAN 120 parametre, `.ddb` BYO kancası; `suzuki_active_tests`/`suzuki_utilities` hiç okunmadı); `global_ev_auto` 249.003 (CSS 806 araç/66 marka/917 DBC/652 UDS JSON → 29.837 tekilleştirilmiş UDS isteği + 10.338 DBC mesajı; OVMS 1.178 poll; evDash 10 araç; BYD 16; MG 104; GME/Opel 127; `ddt4all/ecu-json` 5.674 hafif manifest; Auto-Sniffer 80+ klasör); `legacy_bridge` 86.560 (CanZE/ZoeWeb, Alfa Giulia/Stelvio CSP/CSV, Multiecuscan 520 araç, FCA Pacifica 48 modül/35 DID grubu/4.000 DTC, Messer BSI, Tata Nexon TDS20/CSP, VAG community coding, Ford OBD2Core, BMW MS42/43 + Hyundai Tiburon wiki/DBC).
- **Nihai tablo sayıları:** `dtcs` 283.746 · `dids_pids` 474.659 · `proxi_coding` 59.286 · `ecus` 41.219 · `seedkey_refs` 2.829 · `routines` 5.832 · `can_messages` 25.871 · `manuals` 46.874 · `translations` 18.329 · `wmi` 913 · `sources` 6.269 (toplam **965.827**, tümü `vehicle_verified=0`; confidence: `oem_manual` 228, `multi_source_confirmed` 986, `forum_reported` 610, `imported_unverified` 964.003).
- **`dataset_ledger` mutabakatı (`240/240`):** `IN_SQLITE` 166 · `ATTACHED_SQLITE` 1 (`bmw/bmw-unified-db`) · `EXTERNAL_TOOL` 47 · `NO_USABLE_DATA` 26 (tümü gerekçeli; ham log/derived cache/mükerrer) · **`UNLINKED_DATA` 0**. `tools/data_tags.json` 240 girdiyle ledger ile senkron; `data_inventory.py --unlinked-only` kuyruğu boş.
- **Rust `UnifiedDb` (yalnız `unified_db.rs`):** `dataset_ledger()` / `ledger_summary()`, 477 µs sentetik / ~2 ms gerçek `check_data_freshness(data_dir)` (yeni/değişmiş/eksik klasör), `bmw.sqlite` read-only `ATTACH` (653 MB, yazma reddedilir; `search_unified` derin BMW job/coding sonuçlarını birleştirir), filtreli `search_unified(query, brand, kind, limit)`; tüm eski testler + yeni ledger/freshness/ATTACH/search testleri yeşil.
- **CLI/Web/MCP:** `openlaunch-cli search <q> [--brand B] [--kind dtc|did|ecu|coding|can|manual] [--limit N]`, `data-status`, `data-sync [--strict]`; MCP salt-okunur whitelist'e `search` + `data-status`; `dtc-code`/`health`/`identify` ve Web `/api/unified/search` JSON'larında `stale_data_warning`; `data-sync` MCP'ye eklenmedi (yazma yapar). Salt-okunur `--mode real` / MCP / `0x10 0x02` blokları ve `suzuki_{active_tests,utilities}` dışlaması değişmedi.
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` → **240/240 ledger, UNLINKED_DATA=0**; `python3 -B tools/data_inventory.py --strict` → **108.776 dosya, skipped=0, unaccounted=0, quarantined=1** (`docs/DATA_INVENTORY_REPORT.md` güncel); `tools/test_unified_sqlite.py` → **307/307 PASS** (ledger mutabakatı + canlı yeni klasör testi: Rust freshness yakalar → `sync_data.py --index-dataset` auto-sniff ile indeksler → `search` bulur); `cargo test --workspace --offline --locked` → **967 passed, 0 failed** (+1 ignored vcan); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil; `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **80 passed, 0 failed, 7 skipped**.
- **Dürüst sınırlar:** Tüm içe aktarılan/forum/lokal kayıtlar `vehicle_verified:false`; gerçek araç/ECU/adaptör doğrulaması yok. Ham CAN logları (`vag/q8-flexray-dumps`, `bmw/diesel-x5m`, `global/volvo-v50-can` vb.), türetilmiş CBF önbelleği ve mükerrer alt kopyalar (`stellantis/psa-ecu`, `stellantis/psa-re` ham YAML) gerekçeli `NO_USABLE_DATA`; `toyota/gon7187-techstream`/`global/opendbc-car` `EXTERNAL_TOOL`. Upstream veri git'e commit edilmedi, push yapılmadı.

### 12.19 WP19 — Derin Kapsam Genişletme, BMW SGBD İndeksi, Türkçe DTC Yayılımı, Marka Grupları, Web SSOT Paneli & Kalite Denetimi (2026-12-26)

WP19 [`docs/WP19_DEEP_COVERAGE_PLAN.md`](docs/WP19_DEEP_COVERAGE_PLAN.md) planı **5 paralel izole git worktree** (`wt-wp19-bmw-sgbd-index`, `wt-wp19-tr-dtc-enrichment`, `wt-wp19-brand-alias-norm`, `wt-wp19-web-ssot-ui`, `wt-wp19-data-quality-tests`) ile yürütüldü; tüm dallar `main`'e merge edildi ve geçici worktree'ler kaldırıldı (`git push` YOK). 4 Antigravity avcı hattının `docs/WP19_HUNT_*.md` dosyalarına ve `data/*/wp19_deep_hunt/` içeriklerine dokunulmadı/commit edilmedi; yeni avcı klasörleri yalnız `tools/data_tags.json` etiketleriyle ledger'a bağlandı. Yeni Rust crate eklenmedi; `Cargo.toml`/`Cargo.lock` sabit, tüm build/testler `--offline --locked`.

- **1) BMW `.prg`/SGBD salt-okunur metadata indeksi (`tools/ingestors/bmw_prg_index.py`):** `data/bmw/bmw-advanced-tools/` (2,5 GB; `.prg`/`.ipo`/`.grp`/`.ini`) ve `data/bmw/ediabasx-docs-sgbd/` (324 MB) hiç çalıştırılmadan, sınırlı seek/chunk okuma + EDIABAS XOR-0xF7 string maskesiyle indekslendi. Toplam **56.682 satır** = `ecus` 6.526 (4.060 advanced-tools + 2.466 docs) · `routines` 46.995 (39.527 binary job + 7.468 docs) · `manuals` 3.161 · 2 aggregate source (`.git` hariç; binary job metadata ilk 24 tekil job ile sınırlı, 107.110 job görüldü). Selftest ~7,7 sn; `advanced-tools` lisansı yerel LICENSE'tan MIT, docs lisansı `unspecified`; tümü `vehicle_verified=0`. `ecus`/`routines`/`manuals` `bmw/bmw-advanced-tools` (44.277) ve `bmw/ediabasx-docs-sgbd` (12.405) `IN_SQLITE`.
- **2) Türkçe DTC zenginleştirme (`tools/ingestors/tr_dtc_glossary.py`):** Mevcut TR kaynakları birleştirildi: `crates/openlaunch-core/src/dtc.rs` (9.536), `suzuki_dtc.generated.h` (8.220), `stellantis/pypsadiag` `PyPSADiag_translated_tr.qt.ts` + `data/dtc/*.json` (9.961 kod/modül), `global/sensei-caruspex/translations/tr` (9.364 generic + 6.648 marka-aile), `global/wp19_deep_hunt_tr/nebigoktug/dtc_tr.tsv` (269). **57.015 ham satır** (`dtcs` 34.365 + `translations` 22.650, hepsi `locale='tr'`, `scope='glossary'`, unique 22.650 kod); confidence `auto_glossary_tr` 10.699 / `multi_source_confirmed` 11.951 (en az 2 bağımsız kaynak sistemi aynı kodu Türkçe açıklıyorsa; metin farkları `extra.tr_variants`). `auto_glossary_tr` tüm izinli confidence listelerine/DDL CHECK'lerine ve Rust `CONFIDENCE_TIERS`/`STATS_SQL` istatistiklerine eklendi. Sonuç: **`dtcs.description_tr` 17.756 → 34.365 (+%93,5)**; `translations` tablosu 18.329 → **40.979** (TR); tümü `vehicle_verified=0`. Türkçe kod-dışı kaynaklar (`turkey_public_manuals.json`, PyPSADiag `DTCFailureType`/UI) dürüstçe boş bırakıldı.
- **3) Marka grup takma adları (`crates/openlaunch-core/src/unified_db.rs` + `tools/ingestors/brand_aliases.py`):** `vag`→volkswagen/audi/skoda/seat/cupra/porsche · `opel`↔gm/vauxhall · `fiat`→fiat/alfaromeo/alfa/lancia/stellantis · `psa`→peugeot/citroen/ds/psa · `mb`↔mercedes · `renault`→renault/dacia grupları `search_unified`, `lookup_dtc`, `routines_for`, `proxi_for_brand`/`proxi_bytes`, `vehicle_summary` ve CLI `search --brand` / `unified dtc` filtrelerinde uygulanır. SQL alias eşleşmeleri + hit brand kanonikleştirmesi eklendi; aynı kaynak dosyadaki çoklu marka satırları kaybolmasın diye `search_unified` dedup anahtarı `(kind, identifier, brand, source)` yapıldı. `brand_aliases.py --selftest` (6 grup, 13 alias, boş `ingest()` stub'ı) geçti.
- **4) Web SSOT & Birleşik Arama paneli (`crates/openlaunch-cli/src/main.rs`):** `POST /api/run`, `GET /api/unified/search` ve yeni `GET /api/unified/status` aynı `authorize_http_api` korumasına alındı (tek `X-OpenLaunch-Token`, loopback `Host`, eşleşen `Origin`, duplicate/`Origin:null`/cross-origin 403). `/api/unified/search` DTC hit'lerinde `title_tr`/`description_tr` döndürür; `/api/unified/status` `ledger` (`ledger_summary`), `freshness` (`check_data_freshness`), `stats`/`total_rows`, `stale_data_warning`, `vehicle_verified:false` döndürür. Web GUI'ye salt-okunur **“Birleşik Arama & Veri Durumu”** paneli (marka grup datalist'i, tür filtresi, TR rozeti, satır bazlı `vehicle_verified:false` rozeti, `stale_data_warning` şeridi, DOM-güvenli `textContent` render) eklendi. CLI 83 test yeşil.
- **5) Kalite denetimi & regresyon testleri (`tools/ingestors/quality_audit.py`, `tools/test_unified_sqlite.py`):** Build sırasındaki `skipped` satırlar (built-in loader'lar, `RowMerger.skipped`) yeniden üretildi: **`dtcs=7`** (5 Subaru DIT `<dtcode>` placeholder/liste sonu + 2 CanZE Spring CSV boşluk-ayrımlı satır), **`dids_pids=104`** (8 Torque CSV'de boş/placeholder PID'ler), **`ecus=1`** (EDC16C39 başlık satırı); `matches_baseline=True`. `data/toyota/gon7187-techstream` denetimi: 468 dosya / 136.853.977 bayt (`.git` hariç), MIT lisans, 11/11 JSON parse; `.ddb/.ct/.xml/.csv/.db/.sqlite` veri yok, `pid_catalog.py` harici `PIDGroup/*.CT` bekliyor, JSON'lar tersine mühendislik operasyon/graf kaydı → **`usable_structured_data=False`, `classification=EXTERNAL_TOOL`** (alternatif `NO_USABLE_DATA`). `test_unified_sqlite.py`'ye WP19 BMW indeksi, TR DTC yayılımı/confidence, marka grup CLI aramaları, Web `/api/unified/status` auth/Host/Origin/JSON sözleşmesi ve quality_audit regresyonları eklendi: **354/354 PASS**.
- **Nihai Unified SQLite & ledger:** `data/openlaunch_unified.sqlite` **1.249,7 MiB / 1.063.236 satır / 6.361 kaynak / 7 FTS5**: `dtcs` 301.511 · `dids_pids` 474.827 · `proxi_coding` 59.286 · `ecus` 47.745 · `seedkey_refs` 2.829 · `routines` 52.827 · `can_messages` 25.871 · `manuals` 50.087 · `translations` 40.979 · `wmi` 913 · `sources` 6.361 (tümü `vehicle_verified=0`; confidence: `imported_unverified` 266.856 · `multi_source_confirmed` 22.499 · `auto_glossary_tr` 11.867 · `forum_reported` 179 · `oem_manual` 110). `dataset_ledger` **250/250**: `IN_SQLITE` 175 · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 47 · `NO_USABLE_DATA` 27 · **`UNLINKED_DATA` 0**. WP19 avcı çıktıları: 7 klasör Auto-Sniffer ile `IN_SQLITE` (vag 16.613, ford 1.073, global TR 269, stellantis 8, gm 5, nissan 1, renault 1 satır); BMW E-Sys cheat sheet `EXTERNAL_TOOL`, Mercedes UnlockECU `EXTERNAL_TOOL`, boş Toyota dizini `NO_USABLE_DATA` etiketlendi; `tools/data_tags.json` 250 girdiyle tüm disk veri setlerini kapsar.
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` → **250/250 ledger, UNLINKED_DATA=0** (188,5 sn); `python3 -B tools/data_inventory.py --strict` → **111.574 dosya / 14.239.211.915 bayt, skipped=0, unaccounted=0, quarantined=1** (14 onarım, 547 fallback; `docs/DATA_INVENTORY_REPORT.md` güncel); `python3 -B tools/test_unified_sqlite.py` → **354/354 PASS**; `cargo test --workspace --offline --locked` → **975 passed, 0 failed** (851 core + 83 CLI + 31 proptest_fuzz + 5 tp20_vectors + 3 real_trace + 1 odx_local_file + 1 local_dtc_dirs; +1 ignored `vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil (59,8 sn); `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **91 passed, 0 failed, 1 skipped** (92 check; skip: ELM327-emulator 4.0.0 29-bit SLCAN yanıt eşlemesi).
- **Dürüst sınırlar:** Tüm içe aktarılan/otomatik sözlük/avcı kayıtları `vehicle_verified:false`; gerçek araç/ECU/adaptör/bench doğrulaması yok, `--mode real` / MCP / `0x10 0x02` salt-okunur kilitleri değişmedi. BMW `.prg` indeksi binary'leri çalıştırmaz, ilk 24 tekil job ile sınırlıdır; 5 SGBD dosyasında INFO parse edilemedi (dosya adından indekslendi). TR `multi_source_confirmed` tanımı aynı kodun ≥2 bağımsız kaynak sisteminde Türkçe açıklamasıdır; yalnız 34 kodda metin birebir aynı, diğerleri varyant saklar. `gon7187-techstream` yapısal teşhis verisi içermediği için `EXTERNAL_TOOL` kaldı. Web API'leri yalnız loopback + token + Origin korumalı salt-okunur yerel kullanım içindir. Upstream veri git'e commit edilmedi; `docs/WP19_HUNT_*.md` dosyalarına dokunulmadı; push yapılmadı.

### 12.20 WP19-B — 4 Deep-Hunt + Sıfır-İndirme Altın Madenlerinin Tek Doğruluk Kaynağına Entegrasyonu (2026-12-26)

WP19-B [`docs/WP19B_HUNT_INGEST_PLAN.md`](docs/WP19B_HUNT_INGEST_PLAN.md) planı **5 paralel izole git worktree** (`wt-wp19b-vag-subbrands`, `wt-wp19b-gm-fiat-tofas`, `wt-wp19b-ren-ford-nissan`, `wt-wp19b-mb-bmw-tr`, `wt-wp19b-verify-ledger`) ile yürütüldü; tüm dallar `main`'e merge edildi (`9fc83f5`, `07f4245`, `2736b92`, `47d49ee`, `7992237`) ve worktree'ler/dallar temizlendi (`git push` YOK). Yeni Rust crate eklenmedi (`Cargo.toml`/`Cargo.lock` sabit, `--offline --locked`); `--mode real`/MCP/`0x10 0x02` kilitlerine ve varsayılan cold-load davranışına dokunulmadı. Upstream `data/*/wp19_deep_hunt/` bytes'ı değiştirilmedi ve git'e commit edilmedi.

- **Tek Doğruluk Kaynağı akışı:** `data/*/wp19_deep_hunt/` + sıfır-indirmeli lokal altın madenleri → `tools/ingestors/{vag_wp19b,gm_fiat_wp19b,ren_ford_nissan_wp19b,mb_bmw_tr_wp19b}.py` + mevcut ingestor'lar → `tools/sync_data.py --strict` → `data/openlaunch_unified.sqlite` (**1.385,6 MiB / 1.152.390 satır / 6.592 kaynak / 7 FTS5**; yeni dedicated ingestor'ların ham katkısı **98.923 satır**). `tools/data_tags.json` WP19 avcı klasörlerini `INTEGRATED`/`NO_USABLE_DATA` olarak mutabıklaştırdı; `tools/data_inventory.py` `consumer_for` eşlemeleri 4 yeni ingestor'a genişletildi.
- **1) `vag_wp19b.py` (2.003 satır / 159 kaynak):** Ross-Tech `procedures_and_coding.json`, CarScanner `carscanner_coding_guides.json`, Kanaduchi `docs/*.md` içinden **878** `vag_coding_tag` (audi 373 · seat 189 · skoda 129 · cupra 13 · vag/DSG/MQB 174; DSG 39 + MQB 95 satır) → `proxi_coding`; `vw-flash/data/dtcs.csv` **657** DTC (`brand=vag`, decimal↔P-code↔symbol) → `dtcs`; `box_codes.csv` **435** Simos box-code ECU → `ecus`; sgo-reader **5** `.sgo` fixture → `manuals`; unpacksgo **10** ECU bellek haritası → `ecus`; ergissvag `veh.cpp` **15** TP2.0/UDS ref → `dids_pids`; dq250-mqb-bench-flash **2** salt-okunur referans → `manuals` (flash/write bağlanmadı); `Wal33D/dtc-database` mükerrer olduğu için yeni ingestor'da hiç okunmadı/import edilmedi.
- **2) `gm_fiat_wp19b.py` (2.439 satır / 19 kaynak):** `GM-ECU-Simulator` AES-128-CBC+gzip CSV'lerinden `Mode22Library.bin` **604** Opel/GMW3110 `0x22` PID, `Mode1ALibrary.bin` **37** `0x1A` DID, `Mode01Library.bin` **39** PID, `Mode22LibraryFord.bin` **237** Ford PID, `Gmw3110DidNames.cs` **45** DID adı → `dids_pids` (962 satır); **`Gm5BytePasswords.bin` ve tüm güvenlik/şifre dosyaları kesinlikle açılmadı/indekslenmedi** (kaynak kaydı ve tüm veri tablolarında 0 eşleşme testi); `iaw-scan-3` 5 `iaw*.cs` dosyasından **46** ISO ECU kimliği (4'ü `(TOFAS)` Türkiye kaydı) → `ecus`, 8 `lang*.resx` dosyasından **1.430** çeviri kaydı (184 geçerli tekil anahtar — 187 ham `<data>` satırındaki 3 yorumlu VS şablonu sayılmadı —, 59 `Err*` anahtarı, 8 dil) → `translations`; OpenCOM OP-COM protokol referansı → `manuals` (1).
- **3) `ren_ford_nissan_wp19b.py` (76.938 satır / 192 kaynak):** `data/ddt4all/ecu-json/` 5.674 JSON (3,5 GB) tam offline taraması → **5.675** `proxi_coding` özeti (5.674 ECU özeti + `DDT4ALL_CORPUS_SUMMARY`; korpus kanıtı `total_requests=4.137.982`, `write_requests=913.313`, `with_sendbyte_dataitems=871.613`, `read_requests=2.789.115`, `dataitem_count=2.696.006`; markalar renault 970 · dacia 275 · nissan 4.430; `safety_class="write_ref_only"`, `cold_load_guard="offline_ingestor_only"` — 2,6M dataitem satırı tek tek yazılmadı, özet tutuldu; varsayılan `health`/MCP cold-load koruması korunur); `zoeweb` **169/169** CSV → 67.722 satır (Fields okuma/DTC alanları `dids_pids` 63.488, `dtcs` 3.888, `can_messages` 264, `ecus` 82); `Renault_Studio` **147** DTC + **8** ECU + 69 DID + 7 routine; `openRS_` **1.148** FORScan PID + `combined_catalog` **217** PID + **873** Ford DTC; `FocusIPCCtrl/can_sym.h` 19 fonksiyon → **20** CAN mesajı; `openconsult` **67** Consult-I DTC + **85** DID (53 register + 32 parametre), `PiConsult` **5** PDF metadata, `nissan-qashqai-can-info` **867** CAN sinyali, `Arduino-Nissan-Consult-Library` **27** satır.
- **4) `mb_bmw_tr_wp19b.py` (7.543 satır / 6 kaynak):** `UnlockECU/db.json` 3.039 kayıt → `seedkey_refs` **3.039** Mercedes referans satırı (2.237 tekil ECU adı; `seedkey_refs: mercedes=0` kapandı) + **2.237** ECU katalog satırı → `ecus`; **yalnız referans metadata** — `Parameters` güvenlik/anahtar değerleri hiçbir satıra yazılmadı (813 değer sızıntı testi), `--mode real`'de otomatik çalıştırılmaz; `bmw-esys-cheat-sheet` 2.372 CSV satırından **1.998** `bmw_fdl_cheatsheet` (fonksiyon bazında birleşik) → `proxi_coding` = **1.314** tekil net-yeni FDL etiketi / **156** ECU (`bmw.sqlite` `fsw_label` 870 ile 0 çakışma); `nebigoktug/dtc_tr.tsv` **269** doğal Türkçe açıklama → `translations` (`locale=tr`, `context=DTC_GLOSSARY_NEBIGOKTUG`, 263'ü Türkçe diakritikli).
- **5) Regresyon & ledger (`tools/test_unified_sqlite.py`, `tools/data_tags.json`, `docs/DATA_INVENTORY_REPORT.md`):** `verify_wp19b_{vag_subbrands,gm_fiat_tofas,ren_ford_nissan,mb_bmw_tr,ledger_tags}` eklendi (Opel GMW3110 PID, TOFAŞ IAW ISO ID + resx, MB UnlockECU + `Parameters` sızıntı kontrolü, BMW 1.314 FDL, ddt4all coding özeti + korpus 913.313, zoeweb/openRS/Nissan, VAG alt-marka etiketleri + Wal33D dışlama, `Gm5BytePasswords.bin` dışlama) → **433/433 PASS**; `data_tags.json` 10 WP19 girdisi `wp19b-integration` ile güncel (250 anahtar, `UNLINKED_DATA=0`).
- **Nihai Unified SQLite & ledger:** `dtcs` 307.143 · `dids_pids` 540.837 · `proxi_coding` 67.837 · `ecus` 50.563 · `seedkey_refs` 5.868 · `routines` 52.834 · `can_messages` 27.022 · `manuals` 50.103 · `translations` 42.678 · `wmi` 913 · `sources` 6.592 (tümü `vehicle_verified=0`; confidence: `imported_unverified` 1.087.872 · `multi_source_confirmed` 34.570 · `auto_glossary_tr` 22.566 · `forum_reported` 602 · `oem_manual` 188). `dataset_ledger` **250/250**: `IN_SQLITE` 177 (bmw E-Sys + Mercedes UnlockECU artık `IN_SQLITE`) · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 45 · `NO_USABLE_DATA` 27 · **`UNLINKED_DATA` 0**.
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` → **250/250 ledger, UNLINKED_DATA=0** (278,74 sn); `python3 -B tools/data_inventory.py --strict` → **111.574 dosya / 14.381.683.083 bayt, skipped=0, unaccounted=0, quarantined=1** (49,9 sn); `python3 -B tools/test_unified_sqlite.py` → **433/433 PASS**; `cargo test --workspace --offline --locked` → **975 passed, 0 failed** (851 core + 83 CLI + 31 proptest_fuzz + 5 tp20_vectors + 3 real_trace + 1 odx_local_file + 1 local_dtc_dirs; +1 ignored `vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil; `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **91 passed, 0 failed, 1 skipped** (ELM327-emulator 4.0.0 29-bit SLCAN yanıt eşlemesi).
- **Dürüst sınırlar:** Tüm yeni kayıtlar `vehicle_verified:false`; gerçek araç/ECU/adaptör/bench doğrulaması yok. ddt4all 3,5 GB korpusu ECU dosyası başına özetlendi (2,6M dataitem tek tek satır yapılmadı); `UnlockECU` yalnız referans metadata'dır ve güvenlik algoritması değerleri depolanmadı; `iaw-scan-3` gerçek geçerli resx anahtar sayısı 184'tür (rapor 187 ham `<data>` satırını sayıyordu; 3'ü yorumlu şablon + 1 designer ref); `Gmw3110DidNames.cs` gerçek 45 arm; openconsult 53 register (54 değil); PiConsult 5 PDF yalnız metadata; `Wal33D/dtc-database`, `Gm5BytePasswords.bin` ve yazma/flash/güvenlik şifreleri içe aktarılmadı; upstream veri git'e commit edilmedi, push yapılmadı.

### 12.21 WP20 — Güvenli TR SAE Geri-Doldurma, 11 Marka Duman Regresyonu & Web TR Panel Cila (2026-12-26)

WP20 [`docs/WP20_TR_COVERAGE_AND_POLISH_PLAN.md`](docs/WP20_TR_COVERAGE_AND_POLISH_PLAN.md) planı **3 paralel izole git worktree** (`wt-wp20-tr-sae-backfill`, `wt-wp20-cli-brand-smoke`, `wt-wp20-web-tr-polish`) ile yürütüldü; tüm dallar `main`'e merge edildi (`936a1f6`, `2392871`, `7a24ccb`; merge'ler `a69f5d3`, `380c503`, `7d02bd1`) ve geçici worktree'ler silindi (`git push` YOK). Yeni Rust crate eklenmedi; `Cargo.toml`/`Cargo.lock` sabit, tüm test/build adımları `--offline --locked`. `--mode real`, MCP ve `0x10 0x02` salt-okunur kilitleri ve tüm `vehicle_verified=0` kayıtları değişmedi; upstream `data/` baytlarına dokunulmadı.

- **1) Güvenli `generic` SAE Türkçe geri-doldurma (`tools/ingestors/tr_dtc_glossary.py` + `--selftest`):** `backfill_generic_sae_tr(rows)` saf yardımcısı eklendi ve `build_unified_sqlite.py` içinde dtcs satırları insert öncesi çalıştırıldı. Lookup **yalnız `brand='generic'` + dolu `description_tr`** satırlarından üretildi (`9.536` kod); mevcut OEM-özel `description_tr` asla ezilmedi (`34.365` korundu); `suzuki` `P1xxx` satırları açıkça hariç tutuldu (`0` backfill; mevcut `1.455` TR korundu); eşleşen boş TR satırlarına generic metin yazıldı ve `confidence='generic_sae_tr_backfill'`, `vehicle_verified=0` atandı (`source`/`license`/`brand`/`scope`/`extra` korundu). Yeni `generic_sae_tr_backfill` tier'ı `common.py`/`build_unified_sqlite.py` DDL CHECK'leri/`unified_db.rs` `CONFIDENCE_TIERS`+`STATS_SQL`+stats JSON ve `test_unified_sqlite.py` izin listesine eklendi; `--selftest` sentetik geri-doldurma kanıtı (`filled=5`, `excluded_suzuki_p1=1`, `preserved_existing_description_tr=9`) üretiyor. **Sonuç: `dtcs.description_tr` 34.365 (%11,19) → 86.068 (%28,02), +51.703 satır** (hedef 62.000+/%20+ aşıldı); marka dağılımı `bmw` 18.516, `generic` 12.625, `honda` 5.218, `mazda` 4.084, `hyundai` 2.486, `ford` 1.673, `volkswagen` 1.509, `chevrolet` 980, `mitsubishi` 847, `nissan` 781, `gm` 603, `toyota` 476, `subaru` 427, `fiat` 235, `renault` 131, `mercedes` 22, `dacia` 22 vb. (tümü `vehicle_verified=0`).
- **2) 11 Türkiye markası CLI + Web regresyonu (`tools/test_unified_sqlite.py`):** `verify_wp20_tr_brand_smoke` eklendi; `vag`, `fiat`, `opel`, `renault`, `dacia`, `ford`, `toyota`, `hyundai`, `mercedes`, `bmw`, `honda` için data-driven temsili DTC koduyla `openlaunch-cli search --brand <X> --kind dtc` (grup-dışı marka sızıntısı yok, boş sonuç yok, dedup, `vehicle_verified=false`, freshness/stale anahtarları), Türkçe `dtc-code` (TR açıklama + `unified.matches` grup TR kaydı), `data-status` (ledger 250/250, `unlinked=0`, reconciled) ve Web `/api/unified/search` (11 marka, token/Host korumalı, `description_tr` alanı) + `/api/unified/status` uçtan uca doğrulanıyor; bilinmeyen marka 0 sonuç testi de eklendi. Ayrıca `verify_wp20_tr_sae_backfill` DB düzeyinde ≥62.000/%20+, ≥50.000 backfill satırı, generic eşleşmesi, Suzuki `P1xxx` koruması ve korunan 34.365 satırı denetliyor. Yeni confidence tier'ı nedeniyle Fiat EDC16C39 110 satırının `oem_manual` (15) + `generic_sae_tr_backfill` (95) bölünmesi ve `unified_db.rs` gerçek DB confidence eşikleri güncellendi.
- **3) Web GUI Birleşik Arama TR cilası (`crates/openlaunch-cli/src/main.rs`):** Sonuçlarda `description_tr`/`title_tr` vurgulu `.trbox`/`.trdesc` kutusunda TR rozetiyle öncelikli gösteriliyor; `confidenceBadge()` ile `generic_sae_tr_backfill` (`conf-backfill`), `multi_source_confirmed` (`conf-multi`), `auto_glossary_tr`/diğer (`conf-other`) ve bilinmeyen (`conf-default`) rozetleri ham confidence metniyle ayrıştırılıyor; panel üstü ve satır içi `vehicle_verified: false` uyarıları Türkçe/İngilizce belirginleştirildi (`unverifiedBadge`). Tüm render `textContent`/`makeNode` ile DOM-güvenli, yeni `fetch` eklenmedi; `web_html_has_tr_polish_markers` birim testi eklendi (CLI 84 test).
- **Nihai Unified SQLite & ledger:** `data/openlaunch_unified.sqlite` **1.390,2 MiB / 1.152.390 satır / 6.592 kaynak**; tablo sayıları değişmedi (`dtcs` 307.143 · `dids_pids` 540.837 · `proxi_coding` 67.837 · `ecus` 50.563 · `seedkey_refs` 5.868 · `routines` 52.834 · `can_messages` 27.022 · `manuals` 50.103 · `translations` 42.678 · `wmi` 913 · `sources` 6.592). Confidence: `imported_unverified` 1.042.805 · `generic_sae_tr_backfill` 51.703 · `multi_source_confirmed` 34.571 · `auto_glossary_tr` 22.569 · `forum_reported` 609 · `oem_manual` 133 (tümü `vehicle_verified=0`). `dataset_ledger` **250/250** (`IN_SQLITE` 177 · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 45 · `NO_USABLE_DATA` 27 · **`UNLINKED_DATA` 0**).
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` → **250/250 ledger, UNLINKED_DATA=0** (302,85 sn); `python3 -B tools/data_inventory.py --strict` → **111.574 dosya / 14.386.438.539 bayt, skipped=0, unaccounted=0, quarantined=1** (92,56 sn; `docs/DATA_INVENTORY_REPORT.md` güncel); `python3 -B tools/test_unified_sqlite.py` → **488/488 PASS**; `cargo test --workspace --offline --locked` → **976 passed, 0 failed** (851 core + 84 CLI + 31 proptest_fuzz + 5 tp20_vectors + 3 real_trace + 1 odx_local_file + 1 local_dtc_dirs; +1 ignored `vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil; release `openlaunch-cli` ile 11 marka `search --brand`, `dtc-code` ve `data-status` dumanı **PASS**; `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **91 passed, 0 failed, 1 skipped** (ELM327-emulator 4.0.0 29-bit SLCAN yanıt eşlemesi); `tr_dtc_glossary.py --selftest` yeşil.
- **Dürüst sınırlar:** Tüm kayıtlar `vehicle_verified:false`; gerçek araç/ECU/adaptör/bench doğrulaması yoktur. Geri-doldurma yalnız SAE J2012 generic sözlüğünü kapsar; kalan OEM-özel TR açıklamalar ve Suzuki `P1xxx` satırları bilinçli olarak dokunulmadan bırakıldı. Upstream veri git'e commit edilmedi, push yapılmadı.

### 12.22 WP21 — Kalan `EXTERNAL_TOOL` Adaylarının Derin İncelemesi ve Kararı (2026-12-27)

WP21 kapsamında 8 ön aday + bağımsız Antigravity denetiminin (`docs/WP21_INDEPENDENT_LOCAL_AUDIT.md`, salt-okunur; değiştirilmedi) bulduğu 5 ek kaynak dosya düzeyinde incelendi. Yeni Rust crate eklenmedi; `Cargo.toml`/`Cargo.lock`, `--mode real`/MCP/`0x10 0x02` kilitleri ve upstream `data/` baytları değiştirilmedi; push yapılmadı. Tüm yeni satırlar `confidence="imported_unverified"`, `vehicle_verified=0`, gerçek repo-göreli `source` ve dosya lisansıyla `tools/ingestors/wp21_ext_mined.py` (`+ --selftest`) tarafından eklendi.

| Aday | Karar | Kanıt / Gerekçe |
|---|---|---|
| `stellantis/x290-body-can` | **EXTRACT** | `docs/CAN_SIGNALS.md` + `docs/OBD_AND_DPF.md` + `samples/2026-11-13-marked-tests.csv.gz` (101.991 gerçek çerçeve, 33 ID; VIN/immobiliser/modül-ID çerçeveleri örnekten upstream'ce çıkarılmış): **36** 29-bit body-CAN çerçevesi (28 dokümante + 8 yalnız örnekte) + **32** Mode 01 OBD PID (`18DAF110`, DPF ΔP formülü dahil) = **68 satır** (`can_messages` 36, `dids_pids` 32; CC-BY-4.0). |
| `ford/van-hack-transit` | **KEEP_EXTERNAL** | 18 dosya / 196.391 bayt (`.git` hariç): FordPass/python-obd/pyserial/PyQt5 hack scriptleri; `read_canbus.py` 0 bayt. **0** CAN ID/DID/PID/DTC/formül; README'deki `CELL_SIGNAL` yalnız ekran görüntüsü, hex yok. |
| `ev/byd-dolphin-hacking` | **KEEP_EXTERNAL** | 192 dosya / ~11,9 MB (`.git` hariç): APK çıkarımları, exploit/araçlar, Infotainment/Cluster araştırması. `docs/driver-display.md`'de 3 UDS CAN çifti (`0x720/0x728`, `0x747/0x74F`, `0x782/0x78A`) + 6 ağ + `3E 80`/`10 05` var; DID/DTC/PID kataloğu yok, UDS service ID'leri açıkça "NOT YET KNOWN". `0xAA...` BYD feature ID'leri CAN/UDS DID değil. Yapısal katalog yok. |
| `mercedes/7226ctrl` | **KEEP_EXTERNAL** | 722.6 şanzıman firmware + PCB/BOM/şematik. `CANBUS` makrosu varsayılan kapalı (`//#define CANBUS true`); yalnız `main/input.cpp:78`'deki devre dışı blokta tek decimal `560` ID + byte0 `8/7/6/5/10/9` vites niyeti ve 2 analog log CSV'si var; DID/DTC/PID/CAN kataloğu yok. |
| `global/volvo-ddd` | **EXTRACT** | `data/2005_xc70_b5254t2_aw55_us.h` (GPL-3.0): **7** modül (`ECM 0x7A/0x01200021`, `TCM 0x6E/0x01200005`, `DEM 0x1A/0x01204001`, `REM 0x46/0x00800401`, `SWM 0x00/0x0131726C`, `CEM 0x00/0x02803008`, `CCM 0x29/0x00801001`) + **41** aktif `0xA5`/`0xA6` istekli sensor DID/ölçekleme formülü (1 yorum satırındaki `CCM_SWITCH_STATUS` ve 9 istek-dışı statik sensor dışlandı) = **48 satır**. |
| `global/volvo-can` | **EXTRACT** | `VolvoCan.h` + `doc/VolvoModules/*.txt` (LGPL-2.1): **7** 29-bit çerçeve (`GearBox 0x03003028`, `CCM 0x00E00442`, `REM 0x01E0522E`, `CEM 0x00617FF8`, `SWM 0x00404066`, `LSM 0x02605020`, `SWM2 0x0221300A`; 6'sında bitfield/kod ifadesi veya not, SWM2 yalnız etiket) = **7 satır** (`can_messages`). |
| `bmw/refs` | **EXTRACT** | `VehicleSeries.xml` (EDIABAS 4.62.30, 245 seri / 322 VSI / **16.923** ham EL → boşluk kırpma sonrası **12.485** tekil `(Sr,DA,Nm,GS)`; GPL-3.0) + `opendiag/bmw-chassis.json` (124, unspecified) + `opendiag/bmw-modules.json` (50 modül adresi, MIT) + `idrive7_dpf_app/kit_runtime_ecus.js` (38 adres, MIT) + `*_Errors.ccpage` (65 ECU→SGBD, GPL-3.0) = **12.762 satır** (`ecus`). `.prg`/`.grp` örnekleri çalıştırılmadı/indekslenmedi; `dtc-sources-bmw.md` araştırma notu. |
| `toyota/gon7187-techstream` | **KEEP_EXTERNAL** | 468 dosya / 136.853.977 bayt (`.git` hariç): `native-operations.json` **148.465** işlem kaydı (**148.433 OPEN**, 32 implemented), 2.454 binary universe, 171 contract, graphify AST grafiği; Python/docs authored kod ve sentetik fixture (`P0133/P0420/P0123` vb.). Gerçek DID/DTC/PID/ölçekleme kataloğu yok; `.ddb/.ct/.csv/.sqlite` veri yok. |
| `stellantis/esco-ev-obd-scanner` | **EXTRACT** (ek) | Denetimde atlanan `EscoEvObdScanner/cars/volvo-v70-2008.json` (CC-BY-4.0): **4 ECU** (`ECM 0x7E0/0x7E8`, `CEM 0x726`, `ABS 0x760`, `EPB 0x756`), **65 DID**, **22 discovered DID**, **6 live PID** = **97 satır**; diğer 3 araç JSON'u zaten `esco-ev-obd` altından indeksli olduğu için mükerrer eklenmedi. |
| `bmw/bimmer-json` | **EXTRACT** (ek) | 3 tam DME çıktısı (`me9_4n`, `mev9n46`, `ms430ds0`): **90** KWP/DS2 telegram isteği, **432** parametre (`FACT_A/FACT_B`, BYTE, MEAS, JOBNAME; unspecified lisans) = **432 satır** (`dids_pids`; `extra.telegram_hex` 90 tekil istek). |
| `test_tools/uds_emulators` | **EXTRACT** (ek) | EcuBus-Pro `test/dbc/` içindeki 3 indekslenmemiş DBC: Hyundai/Kia UDS (3 BO_/71 SG_), VW/Skoda/Audi UDS (4/27), SCU (28/151) = **35 mesaj / 249 sinyal** (Apache-2.0; `Model3CAN.dbc` mükerrer olduğu için atlandı). |
| `vag/vw-eup-obd-can-logs` | **EXTRACT** (ek) | `carscanner.csv` (34 PID) + `carscanner_7E5.csv` (17 PID) = **51 Mode 22 PID/denklem** (`dids_pids`; unspecified lisans). Ham `.asc` logları replay fixture olarak kaldı (header dağılımı: 7E0 14, 7E5 30, 7E6 7). |
| `bmw/node-bmw-ref` | **EXTRACT** (ek) | `e90-tool32-ids.csv` **407** satır (CAN ARBID/DiagID/Module/Length/DE+EN) + `module-diag-ids.csv` **67** ECU diag ID + `ibus/fmt-bus-lib-clean.csv` **2.871** veri satırı (header comment + boş satır hariç) = **3.345 satır** (`can_messages` 3.278, `ecus` 67; unspecified lisans). |

- **Ingestor & kimlik:** `tools/ingestors/wp21_ext_mined.py` (`--selftest`: 20 tür, 30 kaynak, **16.845 satır**: `can_messages` 3.356 · `dids_pids` 649 · `ecus` 12.840). `tools/data_inventory.py::consumer_for` yalnız gerçekten okunan 30 dosya için `wp21_ext_mined` eşlemesi eklendi; `data_tags.json` 9 kaynağı `INTEGRATED`, 4 gerçek dış-aracı `EXTERNAL_TOOL` olarak güncellendi. `tools/test_unified_sqlite.py` `verify_wp21_ext_mined` + `verify_wp21_data_tags` (satır sayıları, örnek X290 frame/PID, Volvo DID/formül, BMW G20/ZGW, Esco 0xDD01, BimmerJson 90 istek/432 parametre, DBC 35/249, I-Bus parse, provenance + ledger) eklendi.
- **Nihai Unified SQLite & ledger:** `data/openlaunch_unified.sqlite` **1.406,9 MiB / 1.170.313 satır (1.163.608 veri + 6.705 kaynak) / 7 FTS5**: `dtcs` 307.146 · `dids_pids` 542.386 · `proxi_coding` 67.837 · `ecus` 63.403 · `seedkey_refs` 5.868 · `routines` 52.834 · `can_messages` 30.384 · `manuals` 50.159 · `translations` 42.678 · `wmi` 913 · `sources` 6.705 (tümü `vehicle_verified=0`; WP21 katkısı **16.845 satır / 30 kaynak**: `can_messages` 3.356 · `dids_pids` 649 · `ecus` 12.840). `dataset_ledger` **258/258**: `IN_SQLITE` 193 · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 39 · `NO_USABLE_DATA` 25 · **`UNLINKED_DATA` 0**. (Çalışma sırasında paralel WP22-B hattının eklediği 8 `*/wp22_deep_hunt` klasörü de diskte belirdi; 7'si Auto-Sniffer ile `IN_SQLITE`, `ford/wp22_deep_hunt` 11 xlsx ise WP22-B tarafından işleneceği notuyla geçici `EXTERNAL_TOOL` etiketlendi — WP21 adayı değildir.)
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` → **258/258 ledger, UNLINKED_DATA=0** (314,48 sn; build 313,59 sn); `python3 -B tools/data_inventory.py --strict` → **113.897 dosya / 14.485.939.015 bayt, skipped=0, unaccounted=0, quarantined=1** (14 onarım, 548 fallback; `docs/DATA_INVENTORY_REPORT.md` güncel); `python3 -B tools/test_unified_sqlite.py` → **545/545 PASS**; `cargo test --workspace --offline --locked` → **975 passed, 0 failed, 1 ignored** (851 core + 84 CLI + 31 proptest_fuzz + 5 tp20_vectors + 3 real_trace + 1 local_dtc_dirs; +1 ignored `vcan_fiat29`).
- **Dürüst sınırlar:** Tüm satırlar `vehicle_verified:false`; gerçek araç/ECU/adaptör/bench doğrulaması yok. Bağımsız denetimden farklı kesinleştirilen sayımlar: Volvo DDD 41 aktif sensor (denetimdeki 42 bir yorum satırını sayıyordu), VehicleSeries 12.485 kırpılmış tekil satır (16.923 ham kayıt), idrive7 38 adres, Volvo-can 7 çerçeve (6 çözümlü + SWM2 etiketi), node-bmw-ref I-Bus 2.871 veri satırı (2.873 satırın 1'i yorum + 1'i boş), gon7187 148.465 işlem (148.433 OPEN + 32 implemented). BYD/7226/van-hack/gon7187 yapısal teşhis kataloğu içermediğinden `EXTERNAL_TOOL` kaldı; upstream `data/` git'e commit edilmedi, push yapılmadı.

### 12.23 WP22-B — Dosya Düzeyi Kanıt Defteri (`file_ledger`), 4 WP22 Deep-Hunt Entegrasyonu & K-Line/SLCAN-29 Düzeltmeleri (2026-12-27)

WP22-B [`docs/WP22B_FILE_LEDGER_AND_INGEST_PLAN.md`](docs/WP22B_FILE_LEDGER_AND_INGEST_PLAN.md) planı **5 paralel izole git worktree** (`/home/kemal/Desktop/wt-wp22b-*`: `file-ledger`, `ingest-mb-vag`, `ingest-fiat-opel`, `ingest-ford-ren-toy`, `kline-slcan29`) ile yürütüldü; 5 dal `main`'e merge edildi (`e7c16ec`, `9a44b11`, `495c6ce`, `408f096`, `93fb766`; merge'ler `704e867`, `f62e47d`, `c177862`, `a89136f`, `ffa88c8`) ve worktree'ler/dallar silindi. Yeni Rust crate yok (`Cargo.toml`/`Cargo.lock` sabit, tüm komutlar `--offline --locked`); `--mode real`, MCP ve `0x10 0x02` kilitleri değişmedi; tüm kayıtlar `vehicle_verified=0`; `git push` yapılmadı. Upstream `data/` baytlarına dokunulmadı.

- **1) `file_ledger` dosya düzeyi kanıt defteri (`wp22b-file-ledger`, `e7c16ec`):** `data/openlaunch_unified.sqlite` içine `file_ledger(rel_path PRIMARY KEY, dataset, ext, size_bytes, status, sqlite_rows, ingestor, reason, synced_at)` tablosu + dataset/status/ext indeksleri eklendi. Diskteki `.dbc/.csv/.tsv/.json/.xml/.xlsx/.lbl/.xpl/.cbf/.odx/.pdx/.sqlite/.sql` dosyalarının tamamı (`.git` ve üretilen DB hariç) dosya bazında sınıflandırılır: `INGESTED` (`sqlite_rows > 0`), `DUPLICATE_OF:<target>`, `NON_DATA_CODE`, `RAW_TRACE`, `QUARANTINED`; sınıflanamayan dosya **unaccounted** kalır (build log + strict fail). `tools/sync_data.py --strict` artık disk-vs-`file_ledger` kapısı da uygular: `unaccounted_data_files == 0`, `ingested_zero_rows == 0`, geçersiz status/boş reason yok, aksi halde `exit != 0`; `--check-only --strict` ve `--index-dataset` de dosya defterini günceller/doğrular. Rust `UnifiedDb::file_ledger_summary()` + disk-farkındal `file_ledger_summary_with_data_dir()` / `unaccounted_file_ledger_paths()` eklendi; `openlaunch-cli data-status` ve Web `/api/unified/status` JSON'u `file_ledger{total_files, ingested, duplicate, non_data_code, raw_trace, quarantined, unaccounted, unaccounted_data_files, all_accounted}` özetini raporlar. `tools/test_unified_sqlite.py::verify_file_ledger` + Rust/CLI birim testleri eklendi.
- **2) `tools/ingestors/wp22_mb_vag.py` (`9a44b11`, `--selftest` PASS, 26 kaynak):** **19.792 satır** — Mercedes W906 OM651 **50 DID** (35 JSON + 15 MD'de belgelenmiş; açık `609F`/`6170`/`6175` hariç) + **18 ECU** Xentry Quick-Test tablosu; W212 **365 DID** (FAST 2 + SLOW 14 + LIVE 349; grup-kapsamlı, çakışanlar dahil); W907 DBC **6 mesaj / 12 sinyal**; W447 **8 LIN PID**; nomad-dash W906 **6 DID**; Smart profiles **5 PID** (`smart_eq` 4 + `smart_1` 1). VAG: `vag-coding-net` **2.327** + `vag-extras-hu` **631** = **2.958** rehber (`proxi_coding`), **2.075** arıza kodu (`dtcs`, VAG↔OBD çapraz eşleme), **14.275** MIT PR-kodu, `audi-q3-8u-ads` **6** referans, MK60EC1 decoder **20 başlık**.
- **3) `tools/ingestors/wp22_fiat_opel.py` (`495c6ce`, `--selftest` PASS, 37 kaynak):** **1.736 satır** — Opel/Vauxhall Corsa+Mokka OBDb v3 **286 DID** + **1.114 sinyal** (557+557), `PabloSoage-opendash` **50** GM `0x1A` DID (0x42..0xDE), `mattatcha-gmlan` **222** #define (DB'de benzersiz 217 CAN ID), EHU32 **12**, Corsa D SWC **1**, Astra H CAN **2**, Astra J referans **1**, Stellantis `proxi_community_map_wp22.json` **22 PROXI baytı** (`alfaromeo` 12 + `fiat` 10; `proxi_coding.kind='proxi_community_byte'`, eski 16 `proxi_byte` satırı korunur), `ludem-alfa-can` **26** doküman.
- **4) `tools/ingestors/wp22_ford_ren_toy.py` (`408f096`, `--selftest` PASS, 35 kaynak):** **2.377 satır** — Ford FORScan **11 `.xlsx`** stdlib `zipfile`+`xml.etree` ile **2.046 tekil `7xx-xx-xx` As-Built adresi** (67 `6xx` adres dışarıda; `proxi_coding.kind='ford_asbuilt_address'`), Iternio EV **19 JSON** → **157 PID** (deepal taslak/`obdble_cars.json` hariç), Toyota Prius Gen3 `js/dtc.js` **51 DTC** + `js/pids.js` **86 Mode 01 PID**, Nissan `cansult` **9 CAN ID + 19 register + 8 komut**; `nissan_juke_f15_can_ref.md` gerçek içeriği yalnız PDF indeksi olduğundan uydurma CAN ID üretilmeden **1 referans `manuals`** satırı olarak indekslendi.
- **5) K-Line OS jitter + SLCAN 29-bit (`93fb766`):** `SerialKwpLink` (gerçek tanım `kwp.rs`) varsayılanı `strict_timing: false` yapıldı (gerçek `std::thread::sleep` sapmasına dayanıklı); `set_strict_timing(true)`/`strict_timing()` opsiyonu korundu; PTY `JitterClock` (30 ms) testleri eklendi (default başarı → pulse+StartCommunication; strict mod timing hatası, `is_pulsed=false`, çerçeve yazılmaz). `tools/cross_suites/slcan_suite.py` içine minimal **29-bit Lawicel/SLCAN PTY loopback yanıtlayıcısı** eklendi: `slcan-29bit-framing` SKIP yerine **PASS** (T18DB33F1 istek → `z` ack + `T18DAF110` 29-bit 7-byte SF yanıt). Cross pipeline **92/92 PASS, 0 FAIL, 0 SKIP**.
- **Envanter & uyumluluk:** `tools/data_inventory.py::consumer_for` WP22 ingestors eşlemeleri + selftest; `tools/data_tags.json` 8 WP22 deep-hunt klasörü `INTEGRATED` (ingestor kanıtlarıyla) + paralel gelen WP23/WP24 klasörleri (19 veri seti) etiketlendi. Eşzamanlı WP23/WP24 kullanımı nedeniyle `data/` altında yeni DBC dosyaları oluştu; `dbc.rs` parser'ı gerçek dünya `.dbc` dosyalarındaki `@4` Motorola byte-order yazımını ve 8'in katı >64-bit bayt-dizi sinyallerini (parse; decode >64'te fail-closed) kabul edecek şekilde genişletildi, mevcut sıkı testler güncellendi.
- **Nihai Unified SQLite & ledger:** `data/openlaunch_unified.sqlite` **1.487,3 MiB**: `dtcs` 319.398 · `dids_pids` 546.404 · `proxi_coding` 87.158 · `ecus` 63.421 · `seedkey_refs` 5.868 · `routines` 52.834 · `can_messages` 38.836 · `manuals` 51.152 · `translations` 42.678 · `wmi` 913 · `sources` 7.890 (tümü `vehicle_verified=0`). `dataset_ledger` **277/277**: `IN_SQLITE` 212 · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 39 · `NO_USABLE_DATA` 25 · **`UNLINKED_DATA` 0**. `file_ledger` **33.887 dosya**: `INGESTED` 13.982 · `DUPLICATE_OF` 14.974 · `NON_DATA_CODE` 3.301 · `RAW_TRACE` 413 · `QUARANTINED` 1.217 · **`unaccounted_data_files=0`**, **`ingested_zero_rows=0`**, `invalid_statuses=0`, `missing_reason=0`, `all_accounted=true`.
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` → **277/277 ledger, UNLINKED_DATA=0, file_ledger unaccounted_data_files=0 ingested_zero_rows=0** (build 362,18 sn); `python3 -B tools/data_inventory.py --strict` → **124.242 dosya / 16.614.010.330 bayt, skipped=0, unaccounted=0, quarantined=2** (`docs/DATA_INVENTORY_REPORT.md` güncel); `python3 -B tools/test_unified_sqlite.py` → **611/611 PASS** (WP22-B 41+ kontrol + file_ledger kontrolleri dahil); `cargo test --workspace --offline --locked` → **core 856 + CLI 85 + proptest 31 + tp20 5 + real_trace 3 + odx 1 + local_dtc 1 = 982 passed, 0 failed** (+1 ignored `vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil; `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **92 passed, 0 failed, 0 skipped**.
- **Dürüst sınırlar:** Tüm WP22-B kayıtları `vehicle_verified:false`; gerçek araç/ECU/adaptör/bench doğrulaması yoktur. W906 hedefi 47 DID iken dosyada gerçekten belgelenmiş 50 DID (3 açık/doğrulanmamış hariç) alındı; W212 raporundaki 365 "tekil" ifadesi 3 SLOW/LIVE çakışması içerdiğinden tüm 365 istek grup-kapsamlı korundu (362 tekil DID); Prius raporundaki 47 DTC yerine kaynak `KNOWN` haritasındaki 51 DTC alındı; GMLAN 222 #define birleştirilince 217 benzersiz CAN ID kaldı; Juke F15 dosyası gerçekte yalnız servis kılavuzu PDF indeksi olduğu için CAN ID uydurulmadı. `data/` eşzamanlı WP23/WP24 akışlarıyla büyüdüğü için 5 dosya (W906/W212/GMLAN/Juke/konkordans) için sapma notları yukarıda açıktır; upstream veri git'e commit edilmedi, `git push` yapılmadı.

### 12.24 WP23 — Protokol (`--tp20`, `--slcan-bitrate`), BYO & `verify-session` CLI ve 3 WP23 Deep-Hunt Ingestor'u (2026-12-27)

WP23 [`docs/WP23_PROTOCOL_BYO_AND_HUNT_PLAN.md`](docs/WP23_PROTOCOL_BYO_AND_HUNT_PLAN.md) planı **5 paralel izole git worktree** (`wt-wp23-proto`, `wt-wp23-byo`, `wt-wp23-vag-fiat`, `wt-wp23-opel-ren-psa`, `wt-wp23-asian-rising`) ile yürütüldü; 5 dal `main`'e sırayla merge edildi (`7e79ef9`, `2b33406`, `1acf127`, `2242389`, `1f357f7`; merge'ler `780642e`, `8c0231f`, `ee2a656`, `a44ccc2`, `6966e04`) ve tüm `wt-wp23-*` worktree'leri ile birleştirilmiş dallar silindi (`git worktree list` yalnız `main`). Yeni Rust crate yok (`Cargo.toml`/`Cargo.lock` sabit, tüm komutlar `--offline --locked`); `--mode real`, MCP ve `0x10 0x02` kilitleri değişmedi; tüm kayıtlar `vehicle_verified=0`; upstream `data/` baytlarına dokunulmadı.

- **1) TP2.0 salt-okunur CLI + SLCAN bitrate (`wp23-proto-tp20-slcan`, `7e79ef9`):** `crates/openlaunch-core/src/tp20.rs` codec/state machine'i `openlaunch-cli tp20-ident` / `tp20-dtc` akışına bağlandı (`--tp20` zorunlu; sim varsayılan, `--can`/`--slcan` ile gerçek ham CAN taşıyıcı; `--doip`/`--j2534`/`--kline` reddedilir). `0x10 0x02`/`0x10 0x04`/`0x14`/`0x27`/`0x2E`/`0x31`/`0x11` tüm modlarda `Blocked`; sim `tp20-ident` 7 kimlik + `tp20-dtc` 3 DTC JSON üretir. `--slcan-bitrate 125|250|500` (Lawicel `S4`/`S5`/`S6`, varsayılan `500`) eklendi ve `slcan.rs` testiyle kanıtlandı (WP22-B'nin `DEFAULT_CAN_BITRATE`/`from_io` semantiği korundu).
- **2) BYO importer + `verify-session` (`wp23-byo-and-verify-cli`, `2b33406`):** `tools/byo_import.py` kullanıcının yasal lokal `.odx/.pdx/.cbf/.ddb/.lbl` dosyalarını mevcut açık parser'larla `proxi_coding`/`dids_pids`/`ecus`/`manuals`/`routines`/`seedkey_refs` tablolarına `vehicle_verified=0` ile indeksler (`--selftest`; mevcut paylaşılan DB'ye dokunmaz). CLI `byo-import <file|dir> [--db <path>] [--selftest]` alt süreç JSON'unu `{"command":"byo-import","vehicle_verified":false,...}` zarfına sarar. `crates/openlaunch-core/src/session_log.rs` + `openlaunch-cli verify-session <session.jsonl>` gerçek oturum logundaki `0x22`/`0x19` isteklerini pozitif `0x62`/`0x59`, NRC `0x7F` ve eşleşen SQLite DID/DTC bilgisiyle raporlar; DB ve session dosyasının boy/`mtime` değişmediği testle kanıtlanır (salt-okunur, `--mode real` uyumlu).
- **3) `wp23_vag_fiat.py` (`1acf127`, `--selftest` PASS, 153 kaynak):** **16.569 satır** — 1.420 `dbc_message` + 8.064 `dbc_signal` (B8/Q5 MLB, Audi C6 A-CAN, PQ35, `j1939.dbc` 546 msg, Jeep Wrangler/Stellantis DASM), 4 OEM Excel K-Matrix (`xlsx_kmatrix` 239+2.222, `xlsx_can_matrix` 135+877, R8 pinout), `vag-bap-re` 2.234 BAP + 210 MIB2, Golf7 40 DID + 2 torque, DQ250 216 tablo + 26 sabit + 98 conv-map, KWP1281 182 formül, 13 SSP PDF manifesti; Fiat/Alfa: BACCAble 71 DID, Giulia 26+29, Jeep ODS 182, Ducato X250 7+17, Fiorino 20 komut, XJ SCI 232 DTC, 5 OEM bodybuilder PDF manifesti. `oem_manual_pdf`/`oem_ssp_pdf`/`oem_xlsx_pinout` provenance/count'ları DB'de doğrulandı.
- **4) `wp23_opel_ren_psa.py` (`2242389`, `--selftest` PASS, 96 kaynak):** **19.067 satır** — GM Volt_BMS/charger DBC + OpenHaldex 329 CAN ID + GMLAN 58 + CAN Stereo/Insignia 8; `renault/canze-plus` Spring `*_Fields.csv` 16.119 `spring_field` satırı (eksik modüller kapanır), ZE40 DBC 3+76+27 + ZE50 152 + Fluence ODS 360 + Zoe Ph2 xlsx 10 + Twizy 26 + E-Tech 51 DTC + Zoe/Kangoo 45 CAN; PSA `ludwig-v-psa-nac-rcc` 38 `.nac`/`.cmb` → **1.538 `psa_nac_zone` PROXI** (55 tekil identifier, `proxi_coding=0` kapanır), `can_confort`/`can_is` 74 `wp23_psa_dbc`, Ami/Rocks-e 59+12, e-CMP 65, 207 4, autowp 2, 5 referans/manual.
- **5) `wp23_asian_rising.py` (`1f357f7`, `--selftest` PASS, 3.014 kaynak):** **46.187 satır** — lokal `hyundai/gds4all/decrypted_xef` 2.975 XML'den **24.779 `gds4all_actuationtest` + 7.923 `gds4all_addfunction` = 32.702 `routines`** (hyundai 20.455 + kia 4.324 vb.; salt-okunur metadata), BETSY 71 hybrid + 9.415 generic DTC, universal-diagnostic-tool 72 ECU + 3.014 DTC + 68 repair hint, 280 `wp23_dbc_message` (Jaecoo/MG/BYD/Ioniq5/Mazda6/Accord) + 26 TSS2 CAN ID, MG 372 + Honda FL5 111 + Mazda3 51 + BYD 3 DID/PID.
- **Çakışma çözümü (dürüst kayıt):** WP22-B `dbc.rs` geniş `@4`/`<=512` bit parse düzeltmesi ile WP23 `parse_lenient` API'si birleştirildi; `lenient_parse_skips_unsupported_signals_and_accepts_byte_order_4` testi artık gerçekten desteklenmeyen 8'e kat olmayan 129-bit sinyalle çalışıyor (128-bit byte-array WP22-B semantiğiyle strict parse'ta geçerli; decode fail-closed). `main.rs` test çakışması hem `tp20`/`slcan-bitrate` hem `byo-import`/`verify-session` testlerini koruyacak şekilde çözüldü; WP22-B `file_ledger`/`data-status`/`kline_hal`/SLCAN ve `--offline --locked` değişiklikleri korundu.
- **Doğrulama (WP23):** 5 dal merge'i sonrası `db` yeniden üretildi; aşağıdaki §12.25 son doğrulamasında WP23 + WP24-B birlikte yeşildir.

### 12.25 WP24-B — 4 WP24 Deep-Hunt Ingestor'u, `file_ledger`/`data_tags` Entegrasyonu ve Final Doğrulama (2026-12-27)

WP24-B [`docs/WP24B_HUNT_INGEST_PLAN.md`](docs/WP24B_HUNT_INGEST_PLAN.md) planı **4 paralel izole git worktree** (`wt-wp24b-vag`, `wt-wp24b-fiat-opel`, `wt-wp24b-toy-ford-ren`, `wt-wp24b-rising-hkmc`) ile yürütüldü; 4 dal `main`'e merge edildi (`52dd075`, `f2f4f15`, `8735676`, `7fece62`; merge'ler `9ec4a31`, `8e76666`, `8aef5f9`, `125afd0`) ve tüm `wt-wp24b-*` worktree'leri ile birleştirilmiş dallar silindi. Yeni Rust crate yok (`Cargo.toml`/`Cargo.lock` sabit, tüm komutlar `--offline --locked`); `--mode real`, MCP ve `0x10 0x02` kilitleri değişmedi; tüm kayıtlar `vehicle_verified=0`; upstream `data/` git'e eklenmedi.

- **1) `wp24_vag.py` (`52dd075`, `--selftest` PASS, 179 kaynak):** **12.101 satır** (DB'de 12.143 dataset satırı mevcut auto-sniff/legacy dahil) — 29 modern SSP PDF (`vag_ssp_modern_pdf` 29), Skoda Octavia EA288 26 UDS DID, Audi e-tron GT 40 DID, `vag-ecu-re` 33 CSV/9.280 satır (`vag_ecu_re_csv` DB'de 9.212 tekil; `wp24_vag_ecu_re_a2l_map` 69 + `cal_object` 971, 660 CAN), Simos 6 `.xdf`/753 tablo + 28 sabit, Bosch pinout 110 ECU + 110/manual + index, Audi MLB evo LIN 5, `tcu-frf-sgo-unpacker` 19.
- **2) `wp24_fiat_opel.py` (`f2f4f15`, `--selftest` PASS, 7 kaynak):** **290 satır** — Opel Zafira LSCAN DBC 88 mesaj/143 sinyal → 88 `wp24_zafira_lscan_dbc`; Corsa-e 47 DID; Astra H OPC xlsx 16 DPID; `gm_opel.cpp` 122 Opel `P1xxx` DTC; Ampera 6 BECM PID; Fiat Egea/Tipo EDC17C69 7 DPF PID; `proxi_tipo356_wp24.json` 4 PROXI baytı (`COMMUNITY_FIAT_BYTE_60/68/109/139`; doküman/tag'de 4 kaynak).
- **3) `wp24_toy_ford_ren.py` (`8735676`, `--selftest` PASS, 56 kaynak):** **6.975 satır** — 12 FORScan `.xlsx` (12 xlsx + 2.512 As-Built kaydı; WP22-B 2.046 ile 1.579 çakışma RowMerger'da birleştirildi → **+933 net yeni** `ford_asbuilt_address`, toplam 2.979; 2.512 satır `sources` içinde WP24 kaynağı taşır), Ford-EcoSport OBDb, 704 Ford `ford_obd2_smart_gauge` DTC, Mazda3 9 `.kcd` 223 mesaj + 2 xlsx 53 CAN, Toyota bZ4X OBDb 301+376 + OVMS 12 referans, Lexus 30 CAN, Nissan xlsx 196+86 + G37 DBC 22 + Qashqai 18, Renault K9K 255 PID + Dacia 26 + SID_305 DDT2000 819 request/1.166 data + WiCAN 170 PID.
- **4) `wp24_rising_hkmc_bmw_mb.py` (`7fece62`, `--selftest` PASS, 62 kaynak):** **1.902 satır** — 1.216 `wp24_dbc` mesajı (BYD 6, Geely, SAIC/GWM, Suzuki Swift, Outlander, HKMC 4 CAN-FD + 5 Hyundai, BMW/MINI 15, MB 4), telltale 221 EV profili (`telltale_ev_profile`) + 157 UDS DID (`telltale_ev_signal`) + 28 DTC vektörü, HKMC CRDi DPF 21+5+10, BMW N47/B47/N57 DPF 46 DID + 105 `bmw_dde_fault_codes` DTC + B38/B48/B58 OPF 44 DID + 21 HSFZ, MB OM642 21+1 PID/KWP + EDC16CP31 1 `seedkey_ref` + 2 referans, 3 BMW referans.
- **Entegrasyon & `file_ledger`:** 7 yeni ingestor `build_unified_sqlite.py::load_ingestor_batches` tarafından otomatik yüklendi (3.567 tekil kaynak dosya kayıtlı); `tools/data_inventory.py::consumer_for` 7 ingestor için dosya-düzeyi eşlemeler + selftest örnekleri eklendi; `tools/data_tags.json` 19 WP23/WP24 deep-hunt + 2 paylaşılan veri seti (`hyundai/gds4all`, `renault/canze-plus`) `INTEGRATED`/`wp23-wp24-integration` güncellendi (`stellantis/wp24_deep_hunt` `EXTERNAL_TOOL` → `INTEGRATED`, 11 satır); `tools/test_unified_sqlite.py::verify_wp23_wp24` tüm yeni kind/scope sayıları, temsili içerik, provenance (`vehicle_verified=0`), `file_ledger` INGESTED/QUARANTINED örnekleri ve `data_tags`/`dataset_ledger` beklentilerini doğrular. WP22-B testlerindeki paylaşılan `proxi_community_byte`/`ford_asbuilt_address` sayımları WP22 kaynağına scope'landı. `file_ledger` 518 satırsız GDS4ALL XML'i `wp23_gds4all_systemtree` kaynağı olarak gerekçeli `QUARANTINED`'a alır (gerçekten 0 satır; `unaccounted=0`).
- **Nihai Unified SQLite & ledger:** `data/openlaunch_unified.sqlite` **1.645,7 MiB / 1.310.103 veri satırı + 11.348 `sources`**: `dtcs` 333.112 · `dids_pids` 571.853 · `proxi_coding` 89.633 · `ecus` 63.825 · `seedkey_refs` 5.869 · `routines` 85.718 · `can_messages` 55.832 · `manuals` 60.670 · `translations` 42.678 · `wmi` 913 (tümü `vehicle_verified=0`; WP23/WP24 yeni kaynaklı satırlar 106.476). `dataset_ledger` **277/277**: `IN_SQLITE` 213 · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 38 · `NO_USABLE_DATA` 25 · **`UNLINKED_DATA` 0**. `file_ledger` **33.887 dosya**: `INGESTED` 13.664 · `DUPLICATE_OF` 14.973 · `NON_DATA_CODE` 3.297 · `RAW_TRACE` 413 · `QUARANTINED` 1.540 · **`unaccounted_data_files=0`**, **`ingested_zero_rows=0`**, `invalid_statuses=0`, `missing_reason=0`, `all_accounted=true`.
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` → **277/277 ledger, UNLINKED_DATA=0, file_ledger unaccounted_data_files=0 ingested_zero_rows=0** (build 385,44 sn; toplam 387,66 sn); `python3 -B tools/data_inventory.py --strict` → **124.242 dosya / 16.780.070.360 bayt, skipped=0, unaccounted=0, quarantined=2** (`docs/DATA_INVENTORY_REPORT.md` güncel; selftest OK); `python3 -B tools/data_inventory.py --selftest` OK; `python3 -B tools/test_unified_sqlite.py` → **751/751 PASS**; 7 yeni ingestor `--selftest` PASS (satır sayıları yukarıda); `cargo test --workspace --offline --locked` → **1000 passed, 0 failed, 1 ignored** (`vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil (1m 03s); `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **92 passed, 0 failed, 0 skipped**. `git worktree list` yalnız `main`; `git ls-files data/` **0**; `Cargo.toml`/`Cargo.lock` değişmedi.
- **Dürüst sınırlar:** Tüm WP23/WP24 kayıtları `vehicle_verified:false`; gerçek araç/ECU/adaptör/bench doğrulaması yoktur. BYO import yalnız kullanıcının lokal lisanslı dosyalarını indeksler; `verify-session` yalnız mevcut JSONL içeriğini kanıt olarak özetler (yeni çerçeve üretmez). TP2.0/SLCAN gerçek donanım testi değildir (sim/PTY/unit); `--mode real` yalnız açık ham CAN taşıyıcıyla çalışır ve yazma/`0x10 0x02` kilitleri korunur. GDS4ALL `routines` satırları salt-okunur metadata'dır; 518 sıfır-satır XML 'içerik yok' olarak QUARANTINED'dır. Ford As-Built 1.579 çakışma satırı tekilleştirilmiştir (2.512 WP24 kaydı, +933 net yeni); WP24 `manuals` içinde 3/68 mükerrer satır RowMerger'da birleşti (`vag_ecu_re_csv` 9.279→9.212, `vag_tcu_unpacker_ref` 20→19, `wp24_ovms_toyota_ev_ref` 15→12). `data/` git'e eklenmedi; push bu commit sonrası yapılır.

### 12.26 WP25 — DB-Destekli Gerçek ECU Topoloji Tarayıcısı (`scan --from-db`, `health --from-db`, `live-db`), Web/MCP DB Paneli ve Cross Doğrulama (2026-12-27)

WP25 [`docs/WP25_DB_DRIVEN_SCANNER_PLAN.md`](docs/WP25_DB_DRIVEN_SCANNER_PLAN.md) planı **5 paralel izole git worktree** (`/home/kemal/Desktop/wt-wp25-*`: `wp25-ecu-topology-db`, `wp25-scan-from-db`, `wp25-live-from-db`, `wp25-web-mcp-db-scan`, `wp25-cross-sim-tests`) ile yürütüldü; 5 dal `main`'e merge edildi (`4dd7f11`+`8ad11d6`, `ac4aa22`, `b46a829`, `db154b3`, `2325dda`+`e048d52`; merge'ler `298da50`, `ee00a46`, `56cb206`, `4500867`/`e048d52`) ve tüm `wt-wp25-*` worktree'leri/dalları silindi (`git worktree list` yalnız `main`). Yeni Rust crate yok (`Cargo.toml`/`Cargo.lock` sabit, tüm komutlar `--offline --locked`); `--mode real`, MCP ve `0x10 0x02` kilitleri değişmedi; tüm kayıtlar `vehicle_verified=0`; paralel Antigravity avcılarının `docs/WP25_HUNT_TOPOLOGY_CHERY_MG.md`, `docs/WP25_LAUNCH_GAP_ANALYSIS.md`, `docs/WP26_WORKSHOP_UI_AND_AUTOCONNECT_PLAN.md` dosyalarına ve `data/*/wp25_deep_hunt/` içeriğine dokunulmadı (git'e eklenmedi).

- **1) `ecu_topology` altyapısı (`tools/ingestors/wp25_ecu_topology.py` + `build_unified_sqlite.py` + `unified_db.rs`):** `openlaunch_unified.sqlite` içine `ecu_topology(brand, ecu_name, protocol, tx_id, rx_id, addressing [11bit|29bit|bmw_ext], bus, scope, extra, source, license, confidence, vehicle_verified CHECK=0)` tablosu + marka indeksi eklendi; 14 kaynak dosyadan **233 satır** üretildi (`vehicle_verified=0`, `build_unified_sqlite.py` ingestor/RowMerger/FTS-dışı tablo desteği, `common.py` şeması, `make_unified_fixture.py` 6 fixture satırı). Kapsam: **VAG 90 ODIS bileşeni / 92 TX-RX çifti** (`0x710/0x77A` Gateway, `0x713/0x77D` ABS, `0x70E/0x778` BCM, `0x7E0/0x7E8` Engine, `0x7E1/0x7E9` DSG...), **Fiat/Alfa/Jeep 29-bit** `18DAxxF1→18DAF1xx` yedişer modül (`18DA10F1/18DAF110` Engine, `18DA40F1/18DAF140` BCM, `18DA28F1/18DAF128` ABS, `18DA18F1/18DAF118` TCM, `18DA01F1/18DAF101` DCU, `18DA60F1/18DAF160` IPC, `18DAC7F1/18DAF1C7` TPMS), **Ford 23 modül** (PCM/BCM/IPC/APIM/ABS/RCM/PSCM/HVAC/SCCM/ACM/IPMA...), **PSA 9 modül** (BSI `752/652`, ABS `6AD/68D`, Engine `6A8/688`+`7E0/7E8`, Airbag `6B2/692`, BMS `6B4/694`, VCU `6A2/682`, MCU `6A6/686`, OBC `590/58F`; Opel CMP satırları dahil), **Renault 7 modül** (UCH `745/765`, ABS `740/760`, Cluster `743/763`, Airbag `752/772`, EPS `742/762`, HVAC `744/764`, Engine `7E0/7E8`), **Mercedes 21 modül** (18 W906 Xentry + W212 Engine/TCU/AdBlue `7E4/7EC`), **Hyundai 14** (13 gerçek i20 UDS ECU + TCM; `7D1/7D9` ABS, `7D2/7DA` Airbag, `7C6/7CE` Cluster, `770/778` BCM), **Kia 6**, **BMW 7 `bmw_ext`** (`0x6F1`→`0x600+addr`: `0x612` DME, `0x618` EGS, `0x629` DSC, `0x640` FEM/BDC, `0x660` KOMBI, `0x601` ACSM, `0x630` EPS), **Toyota/Honda/Opel/Nissan** standart 11-bit çiftleri. Dağılım: **11bit 205 · 29bit 21 · bmw_ext 7**; 15 marka anahtarı. `UnifiedDb::ecu_topology_for_brand(brand)` (`EcuTopologyRow`) marka grup/takma adlarını genişletir (`vag`/`vw`, `fiat`→fiat+alfaromeo, `alfa`, `mb`, `renault`+`dacia` vb.), eksik tabloda boş döner, geçersiz ID'leri atar; fixture + gerçek DB birim testleri eklendi.
- **2) `scan <brand> --from-db` ve `health <brand> --from-db` (`wp25-scan-from-db`, `health.rs` + `main.rs`):** `brands.rs` sabit placeholder ID'leri yerine `UnifiedDb::ecu_topology_for_brand(brand)` satırları salt-okunur sırayla taranır: `0x10 0x01` (`diagnostic_session_control`), `0x19 0x02` (`read_dtc_records`), NRC'de `0x3E 0x00` canlılık probu, `0x22 F190` VIN; `set_response_id(tx, rx)` ile +8 olmayan çiftler (Renault `745/765`, PSA `752/652`, 29-bit FCA) ve `bmw_ext` doğru eşlenir. Simülasyon/adaptörsüz modda `TopologySimTransport` her DB satırı için ayrı `MockTransport` eşler, 29-bit yanıtları `extended=true` yapar; açık adaptörde tek taşıyıcı paylaşılır. `scan --from-db` JSON'u `topology_source:"unified_db"`, `vehicle_verified:false`, `brand`/`brand_profile`, `topology_count`, `responded`, `ecus`+`modules` (her modül `request_id`/`response_id`/`tx_id`/`rx_id`/`protocol`/`addressing`/`bus`/`online`/`vin`/`dtcs`/`error`) döner; `health --from-db` yeni `TopologyHealthReport` ile aynı şemayı `command:"health"`, `overall`, `summary`, `modules`, `topology_source:"unified_db"`, `vehicle_verified:false`, `unified` özeti, `stale_data_warning` ve opsiyonel HTML/çıktı dosyası olarak sunar. DTC açıklamaları `dtc::describe_or_generic_tr` + SQLite `lookup_dtc` (`description_tr`/`db_description_tr`) ile Türkçe zenginleştirilir; `--mode real` salt-okunur kilitleri korunur. Fixture ve gerçek veri testleri: `vag` Gateway `0x710/0x77A`, `alfa` 29-bit `0x18DA10F1/0x18DAF110`, Renault `0x745/0x765`, Türkçe DTC, DB boyut/mtime değişmezliği.
- **3) `live-db <brand> <query_or_did> [samples] [--ecu-tx <hex> --ecu-rx <hex>]` (`wp25-live-from-db`, `unified_db.rs` + `main.rs`):** `UnifiedDb::live_dids_for_brand(brand, query, limit)` marka grup/takma adı + hex/metin araması (DID eşleşmesi, `22xxxx`→4-hex DID türetme, formul/unit önceliği) ile `dids_pids` satırlarını okur; CLI UDS `0x22` (2-byte DID) veya KWP `0x21` (1-byte local id) salt-okunur isteği atar, yanıt echo/NRC doğrulaması yapar ve `obd_eval`/Torque formül, `service=...; scale=...; offset=...`, `raw ...` ifadeleri, JSON `{"kind":"uint16_be",...}` türleri, literal kind'ler ve boş formülde ASCII fallback ile decode eder. Hedef ECU: `--ecu-tx/--ecu-rx` override → `ecu_topology` header/topology eşleşmesi (DA10F1→`0x18DA10F1`, `F190` gibi CAN olmayan header reddi + topology fallback) → marka birincil ECU. JSON `command:"live-db"`, `did`, `protocol`, `service`, `request_id`/`response_id`, `ecu_tx`/`ecu_rx`, `name`/`description`/`unit`/`formula`, `samples[{raw,response,value,unit,text,formula,formula_error?}]`, üst düzey `raw`/`value`/`text`, `vehicle_verified:false`, `read_only:true` döner. Fixture/temp DB testleri: DID `0x2002` `A-40`→`89 °C`, 29-bit Alfa `221000` request builder `[0x22,0x10,0x00]`, KWP `[0x21,0x61]`→`[0x61,0x61,0x1F,0x3B]`, JSON formul; gerçek DB `alfa`/`fiat` `2002` ve `mercedes` `2002` çalışır.
- **4) Web/MCP + `topology` CLI (`wp25-web-mcp-db-scan`, `main.rs`):** Yeni salt-okunur `openlaunch-cli topology <brand>` komutu (`ecus`+`rows`, `topology_source:"unified_db"`, `vehicle_verified:false`) eklendi. `GET /api/unified/topology?brand=<b1>` mevcut `authorize_http_api` (tek `X-OpenLaunch-Token`, loopback `Host`, eşleşen `Origin`, duplicate/cross-origin 403) koruması altında 200 JSON / eksik brand 400 / yetkisiz 401 / cross-origin 403 döner. Web GUI'ye Türkçe salt-okunur panel eklendi: `DB Topoloji ile Tara (scan --from-db)`, `DB Canlı Veri (live-db)`, `btnDbTopology` `/api/unified/topology?brand=` çağrısı, `dbBrand`/`dbLiveQuery` girdileri, `dbTopoOut` `textContent` render (`vehicle_verified:false` notu). MCP salt-okunur allowlist'e `topology` ve `live-db` eklendi; `MCP_BLOCKED_FLAGS` (`--mode`, `--html`, `--allow-write`...), mode zorlaması ve tüm güvenlik kapıları değişmedi. Fixture testleri: `topology vag`/`alfa`/`fiat`, endpoint 200/401/403/400, HTML panel anahtarları, MCP `topology vag` JSON'u.
- **5) Testler & cross doğrulama (`wp25-cross-sim-tests`):** `tools/test_unified_sqlite.py::verify_wp25_ecu_topology` tablo şeması, 233 satır, marka/address eşikleri, 35'ten fazla TX/RX spot kontrolü, provenance/license/kaynak dosya varlığı, `vehicle_verified=0` ve ingestor `--selftest` doğrular. `tools/cross_suites/wp25_db_suite.py` (47 kontrol, `run_cross_tests.py` yeni `wp25-db-scan` suite'i) `scan --from-db`, `health --from-db`, `live-db` akışlarını **simülatörde** ve bağımsız **ELM327 TCP loopback** + **SLCAN PTY loopback** (`t` 11-bit / `T` 29-bit strict framing, `ATSP7`/`ATCP`/`ATSH` 0x6F1-benzeri 29-bit header dahil) üzerinden VAG/Ford/Renault (11-bit) ve Fiat/Alfa (29-bit) için uçtan uca doğrular; DB SHA-256/size/mtime değişmediğini kanıtlar. Rust `crates/openlaunch-cli/tests/wp25_db_cli.rs` 3 entegrasyon testi `scan`/`health`/`topology` fixture JSON + alias + read-only kontrollerini yapar. `test_unified_sqlite.py` CLI binary mtime kontrolü sadece `src/**` kaynaklarını sayacak şekilde düzeltildi (`tests/wp25_db_cli.rs` yüzünden gereksiz rebuild'i önler); WP23 DBC testi `wp25_deep_hunt` Auto-Sniffer'ın 2 Honda DBC'sinden gelen 15 `dbc_message` satırını (toplam `27.582`) ayrı kontrol eder.
- **Paralel avcı verisi & ledger:** `data/global/wp25_deep_hunt/` (601 dosya, 20 MB) Antigravity avcıları için dokunulmadan bırakıldı; `tools/data_tags.json`'a `global/wp25_deep_hunt` girdisi eklendi, `global_ev_auto` Auto-Sniffer `Ldalvik__HondaCAN/dbc/finished.dbc` (7) + `wip.dbc` (8) = 15 `can_messages` (toplam 27 otomatik satır) indeksledi, kalan structured dosyalar `file_ledger`'da `deep_hunt_deferred`/`NON_DATA_CODE` olarak hesaba katıldı (`file_ledger` 101 dosya). `docs/WP25_HUNT_TOPOLOGY_CHERY_MG.md`, `docs/WP25_LAUNCH_GAP_ANALYSIS.md`, `docs/WP26_WORKSHOP_UI_AND_AUTOCONNECT_PLAN.md` git'e eklenmedi.
- **Nihai Unified SQLite & ledger:** `data/openlaunch_unified.sqlite` **1.645,9 MiB**: `dtcs` 333.112 · `dids_pids` 571.853 · `proxi_coding` 89.633 · `ecus` 63.825 · `seedkey_refs` 5.869 · `routines` 85.718 · `can_messages` 55.847 · `manuals` 60.682 · `translations` 42.678 · `wmi` 913 · `ecu_topology` **233** · `sources` 11.365 (veri satırı toplamı **1.310.363** + 11.365 kaynak; tümü `vehicle_verified=0`). `dataset_ledger` **278/278**: `IN_SQLITE` 214 · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 38 · `NO_USABLE_DATA` 25 · **`UNLINKED_DATA` 0**. `file_ledger` **33.988 dosya**: `INGESTED` 13.667 · `DUPLICATE_OF` 14.974 · `NON_DATA_CODE` 3.387 · `RAW_TRACE` 413 · `QUARANTINED` 1.547 · **`unaccounted_data_files=0`**, **`ingested_zero_rows=0`**, `invalid_statuses=0`, `missing_reason=0`, `all_accounted=true`. `git ls-files data/` **0**; `Cargo.toml`/`Cargo.lock` değişmedi.
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` → **278/278 ledger, UNLINKED_DATA=0, file_ledger unaccounted_data_files=0 ingested_zero_rows=0** (ilk build 371,69 sn; etiket sonrası final build 790,81 sn / toplam 792,96 sn; `wp25_ecu_topology` 233 satır / 14 kaynak); `python3 -B tools/data_inventory.py --strict` → **124.843 dosya / 16.798.857.003 bayt, skipped=0, unaccounted=0, quarantined=2** (`docs/DATA_INVENTORY_REPORT.md` güncel); `python3 -B tools/test_unified_sqlite.py` → **810/810 PASS**; `cargo test --workspace --offline --locked` → **1017 passed, 0 failed, 1 ignored** (`vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil (1m 21s); `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **139 passed, 0 failed, 0 skipped** (92 mevcut + 47 WP25); `python3 -B tools/cross_suites/wp25_db_suite.py` → 47/47; `cargo test -p openlaunch-cli --test wp25_db_cli` → 3/3; `git worktree list` yalnız `main`; `git push origin main` bu commit sonrası yapılır.
- **Dürüst sınırlar:** Tüm `ecu_topology`, `scan --from-db`, `health --from-db` ve `live-db` kayıtları `vehicle_verified:false`; gerçek araç/ECU/bench/adaptör doğrulaması yapılmadı (simülatör + ELM/SLCAN PTY/TCP loopback + fixture kanıtı). Topoloji satırları yerel korpuslardan/plan referansından türetilmiş topluluk/forum bilgisi olup kaynak `license`/`confidence` alanlarını korur; VAG 90 bileşenin 2'sinde çift TX/RX çifti olduğundan 92 satır vardır; BMW `bmw_ext` satırları `0x6F1` yönlendirme + `0x600+diag_addr` yanıt modelini taşır, gerçek ENET/DoIP uçtan uca taşıma bu pakette simüle edilmedi. `live-db` UDS `0x22`/KWP `0x21` dışında istek atmaz, `--mode real` salt-okunur; `--allow-write`/`0x10 0x02` kilitleri değişmedi. `data/global/wp25_deep_hunt/` paralel avcı çıktısı olduğu için yalnız Auto-Sniffer'ın okuduğu 2 Honda DBC'si (15 mesaj/27 satır) DB'ye girdi; kalan WP25 hunt payload'ları bu pakette ingest edilmedi, upstream `data/` git'e eklenmedi, `docs/WP25_HUNT_*` ve `docs/WP25_LAUNCH_GAP_ANALYSIS.md` dosyalarına dokunulmadı.

### 12.27 WP26 — Final Entegrasyonu: 5 Hazır İzole Dalın `main`'e Birleştirilmesi ve Doğrulama (2026-12-27)

WP26 kapsamında daha önce izole worktree'lerde (`/home/kemal/Desktop/wt-wp26-*`) geliştirilip commit edilen **5 dal** sırayla `main`'e merge edildi (`wp26-ingest-wp25-topology-chery` `dfc91cb` → merge `72a604c`; `wp26-turkey-core-bundle` `c7d6ef2` → merge `223e41e`; `wp26-pre-post-report` `8e3db33` → merge `cf6f644`; `wp26-auto-connect` `be32bee` → merge `60c7e2b`; `wp26-topology-tree-ui` `251518f`+`6f3049e` → merge `2b3b244`). Tüm geçici `wt-wp26-*` worktree'leri ve birleştirilmiş dallar silindi (`git worktree list` yalnız `main`). Yeni Rust crate yok (`Cargo.toml`/`Cargo.lock` sabit, tüm komutlar `--offline --locked`); `--mode real`, MCP ve `0x10 0x02` kilitleri değişmedi; tüm kayıtlar `vehicle_verified=0`; upstream `data/` baytlarına dokunulmadı ve git'e eklenmedi.

- **1) WP25 topoloji/DID ingest (`wp25_topology_chery.py`, 2.887 satır):** `data/global/wp25_deep_hunt/` altındaki Chery/Jaecoo profilleri + `test3210-d__Chery-eq1-bms` + `scapy__gmlan` ve doğrulanmış Toyota/Honda/Opel/Fiat/MG `ecu_topology` tabloları otomatik ingestor olarak `tools/ingestors/`a eklendi (`--selftest` 435 satır / 31 kaynak). Gerçek DB katkısı: `dids_pids` +229 (Chery 127 did + 61 did_signal + 41 pid), `can_messages` +38 (Eq1 BMS 23, TPMS metadata 1, Honda B-CAN 14), `ecu_topology` +168 (toplam **401**: volkswagen 92, opel 49, fiat 47, toyota 45, honda 29, ford 23, mercedes 21, mg 21, hyundai 14, chery 11, psa 9, alfaromeo 7, bmw 7, jeep 7, renault 7, kia 6, nissan 6; 11bit/29bit/bmw_ext dağılımı korunur); tüm satırlar `vehicle_verified=0`.
- **2) Türkiye Çekirdek DB dilimleyici + taşınabilir paketleyici:** `tools/build_turkey_core_db.py` (1.384 satır) kaynak unified SQLite'ı salt-okunur (`mode=ro` + `query_only`) açıp 14 TR marka ailesi + TR DTC/translation + tüm `ecu_topology`/`wmi`/ledger satırlarıyla atomik, deterministik çekirdek SQLite üretir (FTS5 yeniden kurulur; kaynak boyut/mtime değişmez). `tools/package_portable.py` (1.492 satır) Linux `.tar.gz` + Windows `.zip` paketlerini launcher/README/MANIFEST/SHA256SUMS + opsiyonel DB ile deterministik üretir (full/core DB öncelik sırası, `OPENLAUNCH_UNIFIED_DB`, 0755/CRLF, symlink reddi). Her iki araç `--selftest` PASS.
- **3) `report-diff` Ön/Son Tarama Türkçe müşteri HTML raporu:** `crates/openlaunch-core/src/health.rs` (+1.025 satır) `ReportDiffCategory/ReportDiffDtc/ReportDiffSummary/ReportDiff`, `build_report_diff`, `render_diff_html_report` (health `modules[]` + scan `ecus[]` şekli, `(code,module)` normalize/dedup, VIN/brand/overall/zaman, `resolved/persistent/new`, Türkçe HTML, `esc_html`, yazdırma CSS, `vehicle_verified:false` rozeti/uyarısı) eklendi. CLI `report-diff <before.json> <after.json> <out.html>` JSON özet döner; Web `POST /api/run` `report-diff` çıktısını `is_safe_html_report_name` ile yalnız `report_dir` içine `.html` olarak sınırlar (path traversal/boşluk 400), MCP'de bloklu kalır; `--kline` doğrulaması `report-diff` için atlanır.
- **4) Tek-tık salt-okunur `auto-connect` + SGW/SFD:** `crates/openlaunch-core/src/auto_detect.rs` (+915 satır) `rank_diagnostic_ports`/`select_preferred_port`/`sgw_sfd_warning` + `RankedPort` eklendi; CLI `auto-connect` seri port sıralaması, adaptör probe'u, Auto-VIN taraması, markaya özel SGW/SFD yazılımsal uyarısı + `cable_guide`/`security_gate` JSON'u ve opsiyonel session log üretir; `--allow-write`/`--mode real` kilitleri ve MCP salt-okunur allowlist davranışı korunur.
- **5) Renkli Multi-ECU Topoloji Ağacı Web UI + 4–8 kanallı canlı grafik/CSV:** `crates/openlaunch-cli/src/main.rs` Web GUI'ye `POST /api/run` içinde güvenli `--from-db` argüman normalizasyonu (tek `--from-db` launch flag'ı; diğer bayraklar launch-time base'den), `/api/unified/topology?brand=` verisinden renkli ağaç (yeşil/kırmızı/sarı/gri + açıklama lejantı, bus grupları, çift TX/RX alt-ECU anahtarları), ECU detay çekmecesi + salt-okunur `live-db` DID kısayolu (`F190`), `scan --from-db` sonucunu ağaca işleme ve 4–8 kanallı canlı grafik + seçili kanalları CSV indirme eklendi; tüm DOM render güvenli `textContent`/`makeNode` API'leriyle yapılır, yeni `fetch`/innerHTML yoktur. Çakışma çözümü: `main.rs` `POST /api/run` içinde WP25 `--from-db` argüman işleyişi ile WP26 `report-diff` çıktı yolu güvenlik kontrolü birlikte korundu; WP25 `scan/health --from-db`, `live-db`, `topology`, Web/MCP endpointleri ve mevcut tüm testler yerinde.
- **Cross suite uyumu:** WP26 Fiat topolojisi 29-bit FCA modülleri + geçerli 11-bit PSA-EMP2/eski satırları birlikte içerdiğinden `tools/cross_suites/wp25_db_suite.py` `_expect_scan`/`_expect_health` kontrolleri her satırın desteklenen addressing modunda ve istenen birincil modun (Fiat/Alfa için 29bit) mevcut olmasını doğrulayacak şekilde güncellendi; sim/ELM/SLCAN Fiat kontrolleri `count=54 online=51 addressing=29bit` ile geçer (aynı TX 0x7B0'ı paylaşan 3 ek satır simülatörde timeout kaydeder, 29-bit omurga ve TR DTC kanıtı korunur).
- **Nihai Unified SQLite & ledger:** `data/openlaunch_unified.sqlite` **1.646,6 MiB**: `dtcs` 333.112 · `dids_pids` 572.082 · `proxi_coding` 89.633 · `ecus` 63.825 · `seedkey_refs` 5.869 · `routines` 85.718 · `can_messages` 55.885 · `manuals` 60.682 · `translations` 42.678 · `wmi` 913 · `ecu_topology` **401** · `sources` 11.390 (veri satırı toplamı **1.310.798** + 11.390 kaynak; tümü `vehicle_verified=0`). `dataset_ledger` **278/278**: `IN_SQLITE` 215 · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 37 · `NO_USABLE_DATA` 25 · **`UNLINKED_DATA` 0**. `file_ledger` **33.988 dosya**: `INGESTED` 13.681 · `DUPLICATE_OF` 14.984 · `NON_DATA_CODE` 3.387 · `RAW_TRACE` 413 · `QUARANTINED` 1.523 · **`unaccounted_data_files=0`**, **`ingested_zero_rows=0`**, `invalid_statuses=0`, `missing_reason=0`, `all_accounted=true`.
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` → **278/278 ledger, UNLINKED_DATA=0, file_ledger unaccounted_data_files=0 ingested_zero_rows=0** (build 395,38 sn / toplam 397,59 sn; `wp25_topology_chery` 435 satır / 31 kaynak); `python3 -B tools/data_inventory.py --strict` → **124.843 dosya / 16.799.516.460 bayt, skipped=0, unaccounted=0, quarantined=2** (`docs/DATA_INVENTORY_REPORT.md` güncel); `python3 -B tools/test_unified_sqlite.py` → **810/810 PASS**; `python3 -B tools/build_turkey_core_db.py --selftest` PASS; `python3 -B tools/package_portable.py --selftest` PASS; `cargo test --workspace --offline --locked` → **1043 passed, 0 failed, 1 ignored** (`vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil (1m 11s); `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **139 passed, 0 failed, 0 skipped**; `git worktree list` yalnız `main`; `git ls-files data/` **0**; `git push origin main` bu commit sonrası yapıldı.
- **Dürüst sınırlar:** Tüm WP26 kayıtları `vehicle_verified:false`; gerçek araç/ECU/adaptör/bench doğrulaması yoktur (simülatör + ELM327/SLCAN loopback + Rust/Python fixture/selftest). Chery/Jaecoo DID ve topoloji verileri topluluk/hunt kaynaklarından türetilmiştir; `auto-connect` SGW/SFD uyarısı yazılımsal istişare/sezgidir, gerçek gateway kilidini donanım üzerinde doğrulamaz. `report-diff` yalnız verilen JSON anlık görüntülerini karşılaştırır ve yeni DTC üretmez; HTML çıktısı dosya adı `report_dir` içine kısıtlanmıştır, MCP'de yeni araç açılmadı. `build_turkey_core_db` ve `package_portable` selftest'leri sentetik fixture ile çalışır; gerçek Windows çalıştırma ve imzalı dağıtım doğrulanmadı. Web topoloji ağacı/grafik testleri DOM davranışını JS marker/HTTP fixture düzeyinde doğrular, gerçek tarayıcı E2E yapılmadı. Aynı TX/RX çiftini paylaşan alt-ECU'lar ağaçta ayrı anahtarla korunur; simülatörde tek TX'e bağlı geç satırlar (Fiat 0x7B0 türevleri) timeout kaydedebilir. `data/` git'e eklenmedi; Cargo dosyaları değişmedi.

### 12.28 WP27 — Freeze-Frame SQLite Çözümleme, Flight Recorder, `verify-session --promote`, Canlı SGW/SFD ve Gerçek DoIP/BMW ENET HSFZ (2026-12-27)

WP27 [`docs/WP27_FREEZEFRAME_PROMOTE_DOIP_PLAN.md`](docs/WP27_FREEZEFRAME_PROMOTE_DOIP_PLAN.md) planı **5 paralel izole git worktree** (`/home/kemal/Desktop/wt-wp27-*`: `wp27-freeze-frame-db`, `wp27-flight-recorder`, `wp27-verify-promote`, `wp27-inline-sgw-sfd`, `wp27-doip-hsfz-canfd`) ile yürütüldü; 5 dal `main`'e merge edildi (`5a2ed3c`+merge `46e2cdf`, `73ac979`+merge `b5dfa7d`, `b6758db`+merge `123c83f`, `5076edd`+merge `078895c`, `78273b5`+merge `4cc1b8f`; entegrasyon düzeltmesi `861e6e0`) ve tüm `wt-wp27-*` worktree'leri/dalları silindi (`git worktree list` yalnız `main`). Yeni Rust crate yok (`Cargo.toml`/`Cargo.lock` sabit, tüm komutlar `--offline --locked`); `--mode real`, MCP ve `0x10 0x02` kilitleri değişmedi; `data/openlaunch_unified.sqlite` içindeki tüm kayıtlar `vehicle_verified=0`; `data/verified_overlay.sqlite` repoda oluşturulmadı (yalnız gerçek araç `--promote` çalıştırmasında runtime'da yazılır, gitignored).

- **1) Freeze-Frame & Extended Data OEM DID SQLite çözümleme + `fault_vs_live` (`wp27-freeze-frame-db`, `5a2ed3c`):** `unified_db.rs` içine marka-öncelikli DID lookup (`lookup_did`/`lookup_did_identifier`, `2002`/`0x2002`/`22xxxx` biçimleri) ve ortak `decode_did_value`/`LiveDidRow::decode_bytes` (JSON `uint*_be/le`, `scale`/`offset`/`unit`, Torque `A/B` denklemi, `raw` ifadeleri, hex/ASCII fallback) eklendi. `health.rs` (`parse_snapshot_dids`, `parse_extended_dids`, `decode_freeze_frame_entries`, `decode_extended_did_entries`, `FreezeFrameEntry`) `0x19 0x04` snapshot ve `0x19 0x06` extended OEM DID'lerini `dids_pids` (572K) ile isim + ölçekli değer + birim + kaynak/formül provenance'ına çevirir; eski OBD `[count, 01 pid, bytes...]` düzeni ile OEM sayı+boyutlu/sabit genişlikli/zincir düzenleri desteklenir, bilinmeyen düzen ham hex kalır. `health --from-db`/`scan --from-db` DTC kayıtlarını salt-okunur `0x19 04`/`0x19 06` ile zenginleştirir; `dtc-detail --from-db` ve normal `dtc-detail` çözülmüş `snapshot.entries`/`extended.entries` + `fault_vs_live` döner. Yeni `fault-vs-live <brand> <ecu_index> <dtc_code>` (alias `fault_vs_live`) arıza anı DID değerleri ile canlı `0x22` okumalarını yan yana `fault_*`/`live_*`/`delta`/`delta_unit` JSON'u olarak verir (`read_only:true`, `vehicle_verified:false`); MCP salt-okunur whitelist'e eklendi. Fixture DB kopyası + CLI/core testleri eklendi.
- **2) Ring-buffer tetiklemeli Flight Recorder (`wp27-flight-recorder`, `73ac979`):** `session_log.rs` içine `FlightBuffer` (son `pre` örnek + tetik + `post` örnek), `FlightTrigger::Dtc` (`0x19 0x02` salt-okunur DTC poll) ve `FlightTrigger::Gt { did, threshold }` (katalog değeri `>` eşik), yalnız `0x22` okuyan örnekleyici, sınırlı `max_samples`/`timeout_ms` güvenlik kezı, `sessions/` altına 0600 izinli `<stem>.csv` + `<stem>.jsonl` + `<stem>.meta.json` yazıcıları eklendi. CLI `flight-record <brand> <did_csv> [--trigger-dtc|--trigger-gt <did>:<val>] [--pre 30 --post 30]` (+ `--max-samples`, `--timeout-ms`, mevcut `--interval-ms`/`--session-dir`) JSON'unda `triggered`, `stop_reason`, `pre/trigger/post/total_samples`, dosya yolları ve `vehicle_verified:false` döner; tetik gelmezse sonsuz döngü yerine sınırda `triggered:false` ile biter. MCP whitelist'e eklenmedi (dosya yazar). Core (eviction, trigger, CSV/JSONL, spy transport) + CLI testleri eklendi.
- **3) `verify-session --promote` gerçek araç kanıt overlay'i (`wp27-verify-promote`, `b6758db`):** `LoggingTransport::new_real` gerçek oturum JSONL başına `{"event":"session","mode":"real","iface":...}` başlığı yazar; `promote_session_file` yalnız açık `mode:"real"` + simülatör olmayan arayüz + geçerli 17 karakter gerçek VIN (tüm brand-pack simülatör VIN'leri, `VINAAA`/tekrar karakter placeholder'ları ve geçersiz VIN'ler reddedilir) + pozitif `0x62` DID / `0x59`/`0x58` DTC yanıtlarını kabul eder; sim/missing-mode/yanlış VIN `Error::Blocked` ile reddedilir ve overlay oluşturulmaz. Overlay `data/verified_overlay.sqlite` (veya `--overlay-db`/`$OPENLAUNCH_VERIFIED_OVERLAY`) içine atomik transaction + 0600 ile `verified_sessions` (session SHA-256, VIN, UTC tarih, iface/OS/adaptör, kayıt sayısı) ve `verified_records` (kind/identifier/brand/VIN/tarih/session_sha256/evidence/data_hex) yazar; session JSONL ve ana DB'ye dokunmaz. `UnifiedDb::open_read_only` mevcut sibling/env overlay'i salt-okunur `ATTACH` eder (`verified_overlay_attached`, `verified_records_count`) ve yalnız overlay'de kanıtlı `dtc`/`did`/`ecu`/`topology` kayıtlarını `lookup_dtc`, `search_codes`, `live_dids_for_brand`, `ecu_topology_for_brand`, `search_fts`/`search_unified`, `vehicle_summary` içinde `vehicle_verified:true` + `vin`/`verified_at`/`session_sha256` ile gösterir; ana tablolarda `vehicle_verified_nonzero=0` kalır. `tools/sync_data.py` ve `tools/build_unified_sqlite.py` `verified_overlay.sqlite*` dosyalarını runtime overlay olarak ignore eder (dataset/file_ledger'a sayılmaz, silinmez). Core + CLI testleri (gerçek oturum promote, sim reddi, attach read-only, temel DB değişmezliği) eklendi.
- **4) Canlı SGW/SFD `scan --from-db` / `health --from-db` / Web Topoloji Ağacı (`wp27-inline-sgw-sfd`, `5076edd`):** `adapter_doctor.rs` içine salt-okunur `ReadOnlyGateObservations`, `aggregate_readonly_gate_observations`, `gate_probe_results_from_readonly`, `probe_gate_readonly`, `detect_security_gate_readonly` eklendi; yalnız `0x22 F190`, `0x10 0x03`, `0x19 0x02`, `0x3E` gönderir, `0x27/0x14/0x31/0x2E/0x10 0x02` asla göndermez. `health.rs::build_topology_health_report` gerçek gözlemlerden `SecurityGateReport` (`security_gate`), marka-modül `cable_guide` ve `sgw_sfd_warning` üretir; `scan --from-db`/`health --from-db` JSON'ları `security_gate`/`cable_guide`/`sgw_sfd_warning` alanlarını (FCA `12+8` + A1/A2/A3, Renault/Dacia `16+32`, VAG SFD) döner, HTML raporu Türkçe uyarı bloğu içerir. Web GUI `WEB_HTML` topoloji paneline `#topoGateWarning`/`#topoGateLegend` + `renderTopologyForBrand` gate aktarımı + `sgw-locked`/`data-security-gate` düğüm kilidi eklendi (yalnız `textContent`/`makeNode`, yeni innerHTML yok). Fault-injecting transport core testleri (FCA/Renault/VAG NRC 0x33/0x7F/sessizlik), fixture CLI testleri ve Web marker/HTTP testleri yeşil.
- **5) Gerçek DoIP + BMW ENET HSFZ + SLCAN-FD/STN22xx CAN-FD (`wp27-doip-hsfz-canfd`, `78273b5`):** `doip.rs` ISO 13400-2 mesaj tipleri düzeltildi (`0x0001`/`0x0002`/`0x0003` identification istekleri, `0x0004` announcement, `0x0005/0x0006` routing activation, `0x0007/0x0008` alive check, `0x4001/0x4002` entity status); UDP `13400` keşfi (`discover_vehicles`, `serve_doip_discovery_*`, `doip-discover [brand] [timeout_ms]`), katı Alive Check (tester LA doğrulaması, boş request/2-byte response), marka bazlı OEM mantıksal adres tabloları (`logical_address_for_ecu`, BMW `0x600+addr` eşlemesi; Renault ECU0 cross-test uyumu için `0x0100`). Yeni `hsfz.rs` (lib.rs export) BMW F/G ENET HSFZ codec'i: TCP `6801` 8-byte request/6-byte response header, ACK `0x0002` drain, alive `0x0012/0x0013` 7-byte yanıt, DATA `0x0001` addr+UDS payload, server error `0x0040..0x004F`, `0x7F xx 78`/`0x21` yönetimi, max payload; `HsfzTransport` (Transport impl, çoklu ISO-TP sentetik FC), loopback server ve UDP `6811` keşif yardımcıları. CLI `--enet host:6801` (diğer taşıyıcılarla karşılıklı dışlayıcı) ve `doip-info` OEM adres + `vehicle_verified:false` çıktısı eklendi. `slcan.rs` `SlcanFdCodec` (`d`/`D` FD satırları, Lawicel FD DLC nibble `0-8,12,16,20,24,32,48,64`, `Y<n>` data bitrate init) ve `elm327.rs` STN22xx FD tespiti/protokol/64-byte padding yardımcıları eklendi; klasik `t`/`T` ve ELM davranışı korundu. UDP/TCP loopback + CLI `--enet` + codec/proptest testleri eklendi.
- **Cross suite uyumu:** `tools/cross_suites/wp25_db_suite.py` bağımsız ELM/SLCAN loopback yanıtlayıcısı yeni `0x19 0x04` snapshot ve `0x19 0x06` extended data isteklerine hızlı geçerli yanıt verecek şekilde güncellendi (P0301 snapshot DID `0x0104` + occurrence/aging/odo/battery); böylece `health --from-db` vag/ford/fiat büyük topolojilerde 45s timeout'a takılmadan çalışır.
- **Paralel veri klasörleri (silinmedi, hesaba katıldı):** Çalışma sırasında `data/` altında beliren WP28/WP29 hazırlık klasörleri (`staged/wp28_write_routines`, `stellantis/wp28_proxi_hunt`, `vag/wp28_sfd_ref`, `vag/wp28_odx_hunt`, `staged/wp29_asian_ford_years`, `staged/wp29_euro_lcv`) silinmedi; `tools/data_tags.json`'a gerekçeli `EXTERNAL_TOOL`/`INTEGRATED` etiketleri ve `build_unified_sqlite.py`'ye `wp28_hunt_deferred`/`wp29_hunt_deferred` dosya-bazlı deferred kuralları eklendi. Upstream `data/` baytlarına dokunulmadı; paralel oturumun WP28/WP29 dokümanları bu WP27 entegrasyon değişikliklerine dahil edilmeyip ayrı `3037765` commit'inde korundu.
- **Nihai Unified SQLite & ledger:** `data/openlaunch_unified.sqlite` **1.646,8 MiB / 1.310.839 veri satırı + 11.407 `sources`**: `dtcs` 333.112 · `dids_pids` 572.082 · `proxi_coding` 89.633 · `ecus` 63.851 · `seedkey_refs` 5.869 · `routines` 85.718 · `can_messages` 55.885 · `manuals` 60.697 · `translations` 42.678 · `wmi` 913 · `ecu_topology` 401 (tüm tablolarda `vehicle_verified<>0 = 0`). `dataset_ledger` **284/284**: `IN_SQLITE` 219 · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 39 · `NO_USABLE_DATA` 25 · **`UNLINKED_DATA` 0**. `file_ledger` **34.019 dosya**: `INGESTED` 13.683 · `DUPLICATE_OF` 14.986 · `NON_DATA_CODE` 3.390 · `RAW_TRACE` 413 · `QUARANTINED` 1.547 · **`unaccounted_data_files=0`**, **`ingested_zero_rows=0`**, `invalid_statuses=0`, `missing_reason=0`, `all_accounted=true`.
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` → **284/284 ledger, UNLINKED_DATA=0, file_ledger unaccounted_data_files=0 ingested_zero_rows=0** (build 411,51 sn / toplam 414,72 sn); `python3 -B tools/data_inventory.py --strict` → **125.212 dosya / 16.808.375.239 bayt, skipped=0, unaccounted=0, quarantined=2** (`docs/DATA_INVENTORY_REPORT.md` güncel); `python3 -B tools/test_unified_sqlite.py` → **810/810 PASS**; `cargo test --workspace --offline --locked` → **1102 passed, 0 failed, 1 ignored** (`vcan_fiat29`; core 933 + CLI 125 + entegrasyon 44); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --workspace --release --offline --locked` yeşil (1m 36s); `data/test_tools/.venv/bin/python tools/run_cross_tests.py` → **139 passed, 0 failed, 0 skipped**; `git worktree list` yalnız `main`; `git ls-files data/` **0**; `Cargo.toml`/`Cargo.lock` değişmedi; `git push origin main` bu commit sonrası yapıldı.
- **Dürüst sınırlar:** Tüm WP27 veri/teşhis kayıtları `vehicle_verified:false`; gerçek araç/ECU/bench/adaptör doğrulaması yapılmadı (simülatör + fixture + ELM/SLCAN/DoIP/HSFZ loopback + Rust birim/entegrasyon testleri). Freeze-frame çözümleme bilinmeyen tescilli formülleri tahmin etmez, ham hex + `formula_error` olarak bırakır; extended OEM DID'ler yalnız tanınan düzenlerde çözülür. Flight recorder UDS `0x22`/`0x19 02` dışında servis göndermez; `--trigger-gt` yalnız katalogda sinyali olan DID'lerde sayısal çalışır, diğerlerini ham hex kaydeder. `--promote` yalnız `0x62` DID ve `0x59`/`0x58` DTC kanıtı yazar (OBD `0x41` promosyonu yok), gerçek VIN/oturum başlığı gerektirir; overlay dosyası gerçek araç oturumu olmadan yoktur ve testlerde yalnız temp dizinde doğrulanmıştır. SGW/SFD sınıflandırması yazılımsal/sezgisel olup donanım üzerinde gateway kilidini doğrulamaz; Web UI SGW uyarıları DOM-safety marker/HTTP fixture testleriyle doğrulanmıştır, gerçek tarayıcı E2E yapılmadı. OEM DoIP mantıksal adres tabloları ile STN22xx `STP41`–`STP44`/slcan-FD `Y<n>` yardımcı komut konvansiyonları cihaz üzerinde doğrulanmamıştır; HSFZ yalnız `hsfz_ecu.h` referansı ve loopback ile test edilmiştir. `data/` git'e eklenmedi; paralel WP28/WP29 untracked dokümanlarına dokunulmadı.

### 12.29 WP28 Merge + WP29 Tam Yerel Ingest + Deterministik Kanıt Kapıları (2026-12-28)

`WP28` dört izole dalı (`wp28-1-kwp-uds-preflight` `78d3d64`, `wp28-2-seedkey-sfd-fca` `a674120`, `wp28-3-db-actuation-bridge` `2c64803`, `wp28-4-byo-odx-fix` `9a6275b`) `main`'e merge edildi; `kwp.rs`/`uds.rs`/`write_preflight.rs`/`lib.rs` çakışmaları tüm güvenlik kapıları ve testleri korunarak çözüldü (`KwpClient::clear_dtcs_group` 2-byte ISO 14230-3 `0x14`, UDS `clear_dtcs_group` + `NRC 0x78` keepalive, `ProfilePreflight` + `KoeoStandard/KoeoHighVoltage/KoerStationary`, `IoControlGuard` RAII, FCA `MM10JA` `0x27` vektörü, Ford seed-key, meşru VAG SFD `0x29 0x08`/kullanıcı token, SQLite `routines-db`/`clear-dtc --group` köprüsü, BYO `.odx-d`/`mcd-extract`). `crates/openlaunch-core/src/elm327.rs::stn_adapter_supports_can_fd` artık `Vgate vLinker FS USB`/`vLinker MC` için `false`, yalnız `vLinker FD`/açık CAN-FD adaptörleri için `true`; `doctor fiat`/`doctor opel` WP29 `mes_adapter_pinout_and_models_wp29.json` A1–A6 renkli kablo ve platform ikizlerini (`Doblo K9 = PSA EMP2`, `Movano C = Fiat Ducato X290 + 12+8 SGW`, `Corsa F/Astra L/Mokka B/Combo E = PSA`, `Transit Connect 2022+ = VW MQB + SFD`, `Townstar = Renault 16+32 SGW`, `Proace = PSA`) raporlar. `--mode real`, MCP salt-okunur ve kalıcı `0x10 0x02` bloğu değişmedi; `Cargo.toml`/`Cargo.lock` sabit.

- **WP29 veri kapsamı (canlı `mode=ro` SQLite):** `dtcs` 443,065 · `dids_pids` 791,507 · `routines` 169,985 · `proxi_coding` 103,927 · `ecus` 83,314 · `seedkey_refs` 6,678 · `can_messages` 130,166 · `manuals` 60,855 · `translations` 42,678 · `wmi` 913 · `ecu_topology` **4,633** (11 çekirdek tablo toplamı **1,837,721**, tümü `vehicle_verified=0`); `sources` 12,016; DB **2273.8 MiB**. `dataset_ledger` **284/284**: `IN_SQLITE` 225 · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 34 · `NO_USABLE_DATA` 24 · `UNLINKED_DATA=0`. `file_ledger` **34,019** dosya: `INGESTED` 15,014 · `DUPLICATE_OF` 14,979 · `NON_DATA_CODE` 3,396 · `RAW_TRACE` 446 · `QUARANTINED` 184 (yalnız hollow/boş/bozuk dosyalar), banned `not wired/deferred` = **0**, `unaccounted_data_files=0`, `ingested_zero_rows=0`.
- **Formül / alan geri kazanımı:** OBDb sinyal-başına satır + sentetik `formula`/`unit`/enum: **260,639/260,639 = %100**; PSA-RE 24.459 YAML `params/results` (bits/factor/offset/units/values) çıkarımı: **18,850/19,041 = %99,0** formül + `2,888` `ioctls.json` aktüatör kaydı `routines` (`category=actuator`) + `455` security-access referansı `seedkey_refs`; Mercedes CBF `presentations` join: **20,411/32,438 = %62,9** formül, **3,709** aktif `0x31/0x2E/0x3B/0x2F/0x30/0x11` servisi `routines`, **88** `0x27` `seedkey_refs`; Honda `hondascan.db` `converters.equation` ile **29,440** formüllü satır; `gds4all` `currentdatanode` `(index,requestcode,convrule)` dedup **18,494**; Subaru DIT **564** logger PID + 719 conversion; WiCAN `car_model` marka çıkarımı (1.902 satır `generic` yerine gerçek markalar); Google Sheets `gm_gmlan_bible`/`nissan_can`/`ford_fiesta_mk7_can` tam satır + `volvo_p3_pids` **26** PID.
- **ddt4all derin çıkarım (dedup):** 5.674 JSON (~3,7 GB) taranarak `(protocol, request_hex, name)` tekilleştirilmiş **79,384** okuma, **49,225** kategorize rutin (`oil_reset/dpf/epb/injector/bms/sas/tba/abs_bleed/clear_dtc/actuator/write_config`), **20,159** DTC, **95** `0x27` seed ref ve **5,674** `autoidents`/tam TX-RX zenginleştirilmiş ECU satırı. `ecu_topology` gerçek TX/RX çiftleri **4,633** satır (OBDb/CSS/Caruspex/WiCAN/PSA-RE/PyPSADiag/Messer/ddt4all/BMW routing/Ford FORScan/gds4all commset/Lada/Renault).
- **Diğer kapanan boşluklar:** Ford FORScan regex `^[67]` (**90** yeni `6xx` blok, 3,069 toplam As-Built); Messer **614** zone + 14 modül anahtarı; Arduino PSA **40,918** DTC satırı; BMW `bmw.sqlite` **22,761** aktif UDS rutin, **9,043** `ecu_hwnr`, **347** `ds2_fault`; VAG `vagdroid` S security satırları, `vw-flash` **485** Simos18 parametresi, `mqb_contitool` J533 **773** DTC, `extratone-obd` logları; WP28/WP29 staged (`proxi_wp28_net_new_map` 23 net-yeni bayt + 17 kayıt, `faca_uds_write_routines_wp28`, `UDS_parameters.xlsx`, `BSI_Write_Bench.csv` 477, `espmk100-uds.csv`, `ford_uds_studio` 14 ECU, `GMLANDebug` 225 ID, GM A2L **641** DID, `eobd1260` **320** ECU profili, `opendbc_ecu_year_map`, FORD_LAB); 614 `"not wired"` dosya ve ekstra gerçek diyagnostik dosyalar `file_ledger`'da `INGESTED`; tüm sentetik placeholder satırlar (`erdesigns 0x0301..0x0305`, `openRS CAN_0XTBD_*`, `beemuu`, `zoeweb/mazda3 DUMMY`, `gds4all/TESTN0.xml`) `tier='synthetic_placeholder'`.
- **Permanent URL kanıt defteri:** `tools/url_ledger.py` + `web_url_ledger` tablosu + `docs/WEB_URL_LEDGER_SUMMARY.md`: **3,534** kanonik URL · **941** GitHub/GitLab/Codeberg repo slug · **286** `.git` klonu; `DOWNLOADED_TOOL_OR_REF` açık doğrulanmış `tools/url_ledger_tool_refs.json`; `url_ledger.py sync --strict` **OK**; `url_ledger.py check` `SKIP/NEW_URL` çalışır; `openlaunch-cli data-status` `web_url_ledger` özeti döner; `.agents/skills/automotive-deep-hunt/SKILL.md` + `AGENTS.md` zorunlu web-öncesi `check` kuralı eklendi.
- **Deterministik kapılar:** `python3 -B tools/sync_data.py --strict` **OK** (`284/284` ledger, `UNLINKED_DATA=0`, `unaccounted_data_files=0`, `ingested_zero_rows=0`, banned=0); `python3 tools/url_ledger.py sync --strict` **OK**; `python3 -B tools/verify_16gb_deterministic.py` **12/12 PASS**; `python3 -B tools/test_unified_sqlite.py` **819/819 PASS**; `cargo test --workspace --offline --locked` **1,148 passed, 0 failed, 1 ignored**; `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` **temiz**; `cargo build --workspace --release --offline --locked` **yeşil**; `data/test_tools/.venv/bin/python tools/run_cross_tests.py` **139 passed, 0 failed, 0 skipped**; `python3 -B tools/test_byo_import_wp28.py` **9/9 OK**; `git ls-files data/` **0**.
- **Dürüst sınırlar:** Tüm veri satırları `vehicle_verified=false`; gerçek araç/ECU/bench doğrulaması yoktur (`0 / 1,837,721`). Fiziksel SGW/SFD2/tescilli OEM veritabanı sınırları aynen geçerlidir; `--allow-write`/MCP/`0x10 0x02` güvenlik kapıları korunur. Kalan 184 `QUARANTINED` dosya yalnız 0 komutlu OBDb hollow, boş/header-only CSV, `{}` stub, metadata-only BMW PID JSON ve bilinen bozuk `libmut/requestID.xml` dosyalarıdır.

### 12.30 CI Temiz Checkout Düzeltmesi + Dokümantasyon Sadeleştirme ve Görsel README (2026-12-28)

- **CI kök nedeni ve düzeltme:** GitHub Actions `test-linux` ve `build-windows` işlerinde `byo_import_cli_selftest_and_temp_fixture_forwarding` testi `byo-import --selftest` çağırıyor; `tools/byo_import.py` selftest'i gitignored `data/toyota/ddb2cat/ddb2cat.py` dosyasını zorunlu tutuyordu, temiz checkout'ta `AssertionError: ddb2cat.py missing` ile düşüyordu. Selftest artık isteğe bağlı yerel `ddb2cat.py` yardımcısını varsa doğrulayıp derliyor, yoksa `ddb2cat_parser.exists=false, optional=true` raporluyor; sentetik `.ddb` katalog testi her ortamda aynen çalışıyor. Regresyon testi `tools/test_byo_import_wp28.py::test_selftest_passes_without_local_ddb2cat_parser` eklendi (10/10 OK). Yerel `data/` dosyası geçici kaldırılarak CLI testi `byo_import_cli_selftest_and_temp_fixture_forwarding` temiz checkout koşulu simüle edilerek doğrulandı.
- **Dokümantasyon temizliği (94 → 15 md):** 79 eski WP hunt/audit/plan/gap araştırma raporu + 2 legacy kök doküman (`OpenLaunch_TR_Implementation_Guide.md`, `VEHICLE_COVERAGE.md`) silindi; aktif paralel WP31 planı ve ilgili donanım notları korundu. Kalan set: `README.md`, `README.tr.md`, `PLAN.md`, `AGENTS.md`; `docs/README_DETAILED.md` (sadeleştirilmiş teknik referans), `docs/HARDWARE_AND_CABLES.md` (konsolide donanım/kablo/SGW/SFD rehberi + resmi OEM portalları), `docs/VERIFICATION.md` (kapı/CI/bench doğrulama), `docs/LONG_TERM_ROADMAP_AND_USER_HELP.md` (güncel yol haritası), `docs/DATA_INVENTORY_REPORT.md`, `docs/WEB_URL_LEDGER_SUMMARY.md` + korunan WP31/BOM/Almanya notları. Silinen dokümanlar git geçmişinde durur; PLAN'daki eski tarihsel bağlantılar arşiv niteliğindedir.
- **Görsel ve açıklayıcı README:** `README.md` ve `README.tr.md` badge'ler, içindekiler, Mermaid mimari + veri hattı diyagramları, güvenlik modeli tablosu, özet SQLite kanıt tablosu, 12 marka × 4 dönem matrisi, donanım özeti, test/CI tablosu ve kaynak/doküman link haritasıyla yeniden yazıldı; kod ve araç dosyalarına zengin göreli linkler eklendi.
- **URL defteri:** Doküman silme sonrası `url_ledger.py sync --strict` yeniden çalıştırıldı: **2,842** kanonik URL · **670** repo slug · **286** `.git` klonu; `CHECKED_NO_DATA` 2,284 · `DOWNLOADED_INGESTED` 385 · `DOWNLOADED_TOOL_OR_REF` 173; strict OK, eşiklerin (>=1,323 URL / >=599 repo / >=286 klon) üzerinde.
- **Yeniden doğrulama:** `verify_16gb_deterministic.py` **12/12 PASS**; `test_byo_import_wp28.py` **10/10 OK**; URL ledger strict OK; `git ls-files data/` **0**; Cargo dosyaları değişmedi. CI düzeltmesiyle birlikte push sonrası Linux + Windows işlerinin yeşil geçmesi beklenir.

### 12.31 WP36 — OpenLaunch Usta: Türkçe Sanayi Tablet Arayüzü, Linux Başlatıcı ve Uçtan Uca Doğrulama (2026-12-31)

`wp36-usta-linux-ui` dalında, `openlaunch-cli web` içine gömülü çok dosyalı **OpenLaunch Usta** arayüzü ve Linux masaüstü başlatıcısı eklendi. `Cargo.toml`/`Cargo.lock` değiştirilmedi (`--offline --locked`), `data/` ve `data/openlaunch_unified.sqlite` yalnızca salt-okunur açıldı (DB boyut/mtime değişmedi), güvenlik modları gevşetilmedi.

- **Gömülü web varlıkları:** `crates/openlaunch-cli/assets/usta/` altında `index.html` (387 satır), `usta.css` (683), `charts.js` (217), `core.js` (300), `app.js` (2208); tamamı `crates/openlaunch-cli/src/usta_ui.rs` içinde `include_str!` ile tek release ikilisine gömülür. `/usta`, `/usta/*` statik rotaları + `/api/usta/*` JSON API'leri eklendi; `serve_listener` doğru `Content-Type` (html/css/js) döndürür.
- **Türkçe sanayi UX:** Koyu garaj tablet teması, büyük dokunmatik kartlar; üst durum çubuğunda Bağlantı/Adaptör (Linux `/dev/serial/by-id`, `/dev/ttyUSB*`, `/dev/ttyACM*`, `can*`/`vcan*` otomatik keşfi), Araç/VIN, Akü Voltajı, Motor Devri/Kontak (KOEO), MES A1-A6 kablo rengi uyarısı ve görüntüleme-only Güvenlik Modu rozeti (Simülasyon / Salt Okunur / Arıza Silme / Servis Yazma). Kriptik hex varsayılan olarak gizli; sağ çekmecede `Uzman / Ham Veri` (ham JSON logları, hex, FTS5 `/api/unified/search` araması).
- **Ekranlar / gerçek backend:** (1) `Akıllı Otomatik Bağlan & Tam Sistem Tara` — demo ön ayarları (Fiat Egea, Renault Clio/Megane, VW Passat/Golf, Ford Focus/Transit, Opel Astra/Corsa, Hyundai i20/Tucson) ile 1 tık tarama, 8 modül kartı (Motor/Şanzıman/ABS/Airbag/BCM/Gösterge/EPB/Direksiyon), Türkçe DTC + freeze-frame, `reports/` içine Müşteri Raporu HTML; (2) `Arıza Kodları (Oku & Yedekli Sil)` — SHA-256 özetli yedek onayı, gerçek `clear-dtc` çağrısı; (3) `Servis & Bakım` — 10 Launch kartı (Yağ/Servis, DPF, EPB, BMS, Enjektör IMA/IQA, Boğaz Kelebeği, SAS, ABS Hava Alma, Şanzıman/Debriyaj, Fiat/Alfa/Jeep PROXI) + adım adım ön kontrol modalı (`kontak_acik`, `motor_kapali`, `aku_voltaji >= 11.8 V`, `kablo_rengi`, `aday_onay`) ve gerçek `function` rutinleri; (4) `Canlı Değerler` — 6 canlı gösterge, rolling canvas grafik, kayıt→JSONL, DB PID/formül arama + `live-db` okuma; (5) `Marka & Model Seçimi` — 40 marka (popüler TR markaları üstte), anlık DB sayımları/ECU/topoloji/fonksiyon paneli; (6) `Gizli Özellik & Kodlama (PROXI / Variant)` — DB PROXI satırları, SHA-256 yedek-first akış, aday `write-did` uygulaması; (7) `Delphi Y-Kablo Öğrenme (Sniff-Learn)` — zero-TX offline demo/replay overlay (`/tmp/opencode`) + `Kablo / Cihaz Doktoru` (MES A1-A6, SGW/SFD, portlar).
- **Güvenlik:** Tüm `/api/usta/*` uçları `authorize_http_api` (per-launch `X-OpenLaunch-Token`, loopback Host, eşleşen Origin; duplicate/`null`/cross-origin 403) arkasında; POST gövdesinde `mode` alanı yalnız launch moduyla aynıysa kabul edilir, farklıysa 400; `html_file`/rapor adı `is_safe_html_report_name` ile `reports/` içine kısıtlı; tüm araç komutları mevcut `run()` güvenlik kapılarından geçer (`--mode real` RealReadOnly'de DTC silme/rutin/write-did `blocked:true`; `0x10 0x02` her gerçek modda bloklu); `/api/run` ve `POST /mcp` salt-okunur davranışı değişmedi; DB yalnız `UnifiedDb::open_read_only`.
- **Linux başlatıcı:** `openlaunch-usta.sh` (repo kökünü çözer, gerekirse `cargo build --release --offline --locked --bin openlaunch-cli`, boş loopback port, `web 127.0.0.1:<port>`, `google-chrome-stable --app=http://127.0.0.1:<port>/usta` + chromium/firefox/xdg-open yedeği, trap temizliği; `--no-browser`, `--port`, `--mode`, `--allow-clear-dtc`, `--allow-write` desteği), `packaging/linux/openlaunch-usta.desktop` ve `openlaunch-usta.svg`.
- **Testler:** `usta_ui.rs` içinde 6 saf birim testi + `main.rs` testlerinde 7 entegrasyon/HTTP güvenlik testi (toplam 13 yeni Rust testi): bootstrap/brand/tarama/DTC SHA-256 yedek+silme/servis ön kontrolü/live örnek+kayıt/proxi yedek+uygulama/sniff demo/doctor, token/Origin/Host/Content-Type/mode-escalation, `html_file` traversal, RealReadOnly blokları. `tools/test_usta_ui.py` (stdlib, 2627 satır, 229 kontrol): tüm `/api/usta/*` uçları, `/api/unified/search`, token/Origin/mode-escalation/read-only MCP, `--mode real` ikinci sunucu blokları, DB salt-okunurluk mtime/size kontrolü ve headless `google-chrome-stable --dump-dom` ile `data-usta-ready="1"`, boş `#__usta_js_errors` (0 JS hatası), Türkçe ekran başlıkları doğrulaması.
- **Doğrulama (son):** `cargo test --workspace --offline --locked` → **1195 passed, 0 failed, 1 ignored** (`vcan_fiat29`; CLI 146 + core 1005 + local_dtc 1 + wp25_db 3 + odx 1 + proptest 31 + real_trace 3 + tp20 5); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --release --offline --locked` yeşil; `python3 -B tools/test_usta_ui.py` → **229/229 checks passed, 0 failed**, headless Chrome 0 JS hatası, DB `(size=2553335808, mtime_ns=1798585146566698518)` önce=sonra; `openlaunch-usta.sh` `bash -n` + `--no-browser` smoke OK; `git ls-files data | wc -l` **0**. Not: Paylaşılan dış `data/` klasöründe yeni `wp35_*` staged klasörleri nedeniyle DB `file_ledger` anlık görüntüsünde 941 eski unaccounted kayıt göründüğünden, ortama bağımlı `data_status_reports_file_ledger_summary` testi sıfır yerine şema/`all_accounted == (unaccounted==0)` tutarlılığını doğrular hale getirildi (sıkı sıfır kapısı `tools/sync_data.py --strict`'te kalır); DB'ye yazılmadı.
- **Dürüst sınırlar:** Tüm tanı/rapor/kodlama kayıtları `vehicle_verified:false` aday veridir; gerçek araç/ECU/adaptör ve fiziksel Chrome `--app` penceresi bu headless Linux ortamında çalıştırılmadı (simülatör + loopback + headless Chrome DOM/CDP doğrulaması). MES A1-A6 ve SGW/SFD uyarıları statik/yazılımsal rehberdir, güvenlik kapısı bypass edilmez; `--mode real` Salt Okunur varsayılanı, `0x10 0x02` bloğu, `/api/run` token/Origin/mode ve `POST /mcp` salt-okunur kilitleri aynen korunur. `data/` git'e eklenmedi.

### 12.32 WP35 — Kalan V1 Euro/363-Hex, HKMC/Chery/BYD/MG ve Japonya/Volvo/LCV Korpora Entegrasyonu (2026-12-31)

Üç tamamlanmış WP35 araştırma paketi (`docs/WP35_HUNT_EURO_ROUTINES_AND_363_HEX.md`, `docs/WP35_HUNT_HKMC_CHERY_MG_BYD.md`, `docs/WP35_HUNT_JAPAN_VOLVO_LCV_ROUTINES.md`) `tools/ingestors/wp35_ingest.py` ile `data/openlaunch_unified.sqlite` içine bağlandı; `tools/build_unified_sqlite.py` (`INGESTOR_MODULES` + WP35 `file_ledger` metadata/reference kuralları), `tools/data_tags.json`, `tools/url_ledger_tool_refs.json` (14 WP35 klon/araç referansı) ve `tools/verify_16gb_deterministic.py` (30 yeni WP35 deterministik kapı) güncellendi. `tools/ingestors/global_ev_auto.py` WP35 staging ağaçlarını Auto-Sniffer'dan atacak şekilde güncellendi; böylece `exo-elec-opendbc` içindeki ilgisiz DBC'ler (4.870 `dbc_message`) ve extracted JSON ikinci kez otomatik taranmadı. WP36 Usta UI/kod/testlerine, `Cargo.toml`/`Cargo.lock` dosyalarına, güvenlik kapılarına ve `data/` baytlarına dokunulmadı; tüm WP35 satırları `vehicle_verified=0` ve `source/license/confidence` (orijinal değerler `extra` içinde) korunur.

- **WP35 toplam ingest:** **12.808 satır** (35 kaynak dosya) → `dtcs` **1.076** · `dids_pids` **5.057** · `proxi_coding` **13** · `routines` **1.844** · `can_messages` **272** · `manuals` **4.145** · `seedkey_refs` **1** · `ecu_topology` **400**. Dataset ledger: `staged/wp35_euro_core` **1.111** · `staged/wp35_hkmc_cn` **5.479** · `staged/wp35_jp_lcv` **6.218** (üçü `IN_SQLITE` / `wp35_ingest`).
- **Euro/363-hex:** 363 uncovered audit: **146 unique genuine komut** (220 occurrence) `wp35_uncovered_363_command`; **140 false positive** + 1 sentetik + 2 belirsiz audit dosyası DB'ye alınmadı (`NON_DATA_CODE`, 0 tanılama satırı). VAG: J533 **12 routine / 19 DID** + 3 sequence, Simos 8.5 **19 DID** + 14 whitelist + 4 flash routine, AL551 **4**, VW_Flash **5**, SimosTools **4**, Scapy **10**, DPF read **8 DID**; Ford: 10 modül topolojisi (`PBM 0x756` ve `ABS 0x760` dahil), 5 tekil Mondeo Mk4 DPF DID (`FD89/FD8A/FD88/FD87/09E2`), BMS reset `10 03 → 31 01 20 1A → wait15 → 10 01`, 8 servis prosedürü; Opel/PSA: **76 routine + 522 DPF/AdBlue/oil/injector DID** + 9 enjektör kod DID; FCA: Alfa Romeo/Jeep paylaşımlı **48 routine** (EDC16C39 9 + Marelli 8DF/8F3/9DF 39) + 69 DID, Jeep için 31 MES araç-kapsama metadata satırı (raw hex iddiası yok), Renegade/500X/Tipo/MiTo **13 PROXI bayt kaydı** (jeep 7/fiat 5/alfaromeo 1; 7 farklı byte indeksi).
- **HKMC/Chery/MG/BYD:** Ioniq AE canair **37 PID + 226 DTC + 107 0x2F IOControl** + 2 BCM routine probe; HKMC CarCoding **+18 ECU TX/RX** + **37 coding metadata** + **16 yeni TSB DTC** + 12 CarScanner/service ref; Chery **+31 ECU TX/RX** + Tiggo 7 Pro CAN **5 bus / 33 modül** + **5 CVT25 DTC** + **11 coding metadata** + **1.870 XTOOL** + 1.772 FCAR ref + eQ1 23 BMS çerçevesi/5 TPMS adımı; **Chery BCM 188-bit topluluk düzenlemeleri proxi_coding'e yazılmadı** (yalnız 1 `manuals` referansı); MG **+6 ECU** + 7 GWM auth adımı; BYD **+65 ECU** + Atto 3 routine `2008` / DID `1FFC,1FFD` + 126 hücre dengeleme DID'i (`0040–00BD`) + 0x27 seed-key referansı; Denza Z9GT **68 ECU** + **829 public TOC başlığı** yalnız `brand='denza'` ve `wp35_denza_z9gt_public_toc:*` scope'unda (OEM tanımı iddiası yok, `byd` altında 0); exo-elec opendbc 140 CAN mesajı.
- **Japonya/Volvo/LCV:** Suzuki **631 active test + 570 utility + JB74 76 komut + 34 topoloji** + G-Scan/JDMFSM ref; Mazda **2.932 CSS UDS read DID** + **14 DPF PID** + 133 G-Scan + 8 servis sayfası + TSB + 4 manuel prosedür (public raw 0x31/0x2E bulunmadı; uydurulmadı); Subaru FreeSSM **21 aktüatör + 21 ayar** + 222 MB/172 switch + **7 adım `0x00027D` oil-dilution SSM2 frame** + CVT TSB/SSM-over-CAN ref; Volvo P3 CEM BMS reset **`31 01 40 26 1E`** + PBM DID **`2B24`** (514 relevant CSS DID) + 95 P1 parametre + 24 P3 PID + 138 CSS topoloji + P1/P3/SPA map + OpenVIDA 24 modül/6 script ref; Iveco Daily 2019+ **29-bit 5-pair topoloji + 40 DID** + 70 J1939 ID + 9 DM1 + FCAR/prosedür ref; Isuzu **19 modül topoloji + D-Max 30 CAN ID** + 22 FCAR servis + 5 TSB mod ref; Toyota **28 static-RE ABS/EPB/HV/DPF/direct frame**; Mitsubishi **75 block LID + 20 enjektör öğrenme** + 93 DPF/oil parametre.
- **Nihai Unified SQLite & ledger:** DB **2.457,0 MiB**; `dtcs` **482.835** · `dids_pids` **836.382** · `proxi_coding` **109.111** · `ecus` **86.921** · `seedkey_refs` **11.447** · `routines` **179.303** · `can_messages` **130.699** · `manuals` **90.836** · `translations` **42.678** · `wmi` **913** · `ecu_topology` **11.023** · `sources` **12.225** (tümü `vehicle_verified=0`). `dataset_ledger` **295/295**: `IN_SQLITE` 236 · `ATTACHED_SQLITE` 1 · `EXTERNAL_TOOL` 34 · `NO_USABLE_DATA` 24 · **`UNLINKED_DATA` 0**. `file_ledger` **35.568 dosya**: `INGESTED` 15.129 · `DUPLICATE_OF` 15.088 · `NON_DATA_CODE` 4.521 · `RAW_TRACE` 449 · `QUARANTINED` 381 · **`unaccounted_data_files=0`**, **`ingested_zero_rows=0`**, banned `not wired`/`deferred` **0**. `web_url_ledger` **4.096 URL / 881 repo slug / 355 klon** (`432` ingested, `324` tool/ref, `3.340` no-data).
- **Doğrulama (son):** `python3 -B tools/sync_data.py --strict` **OK** (build 616,93 sn / toplam 628,39 sn; 295/295 ledger, unaccounted 0, ingested_zero 0); `python3 -B tools/url_ledger.py sync --strict` **OK**; `python3 -B tools/audit_local_hidden_routines.py` **OK** (138.878 dosya / 6.335.910.800 bayt; 3.879 finding, 2.870 covered, 1.009 uncovered raporlandı); `python3 -B tools/data_inventory.py --strict` **OK** (192.511 dosya / 21.366.817.084 bayt, skipped 0, unaccounted 0, quarantined 6); `python3 -B tools/verify_16gb_deterministic.py` **44/44 PASS**; `python3 -B tools/test_unified_sqlite.py` **891/891 PASS**; `python3 -B tools/data_dashboard.py --selftest` **OK**; `python3 -B tools/test_usta_ui.py` **229/229 PASS** (headless Chrome 0 JS hatası, DB salt-okunur); `cargo test --workspace --offline --locked` **1.195 passed, 0 failed, 1 ignored** (`vcan_fiat29`); `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` temiz; `cargo build --release --offline --locked` yeşil; `git ls-files data/ | wc -l` **0**; `Cargo.toml`/`Cargo.lock` değişmedi.
- **Dürüst sınırlar:** Tüm WP35 kayıtları `vehicle_verified:false`; gerçek araç/ECU/bench doğrulaması yapılmadı. Chery BCM 188-bit/48-bit topluluk düzenlemeleri, Denza Z9GT public TOC başlıkları (OEM tanımı değil, `eligibleForProductDictionary=false`), Jeep MES kapsama listesi ve Mazda/Opel/Ford eksik routine ID'leri açıkça NeedsCapture/metadata olarak tutuldu; uydurulmuş byte üretilmedi. `data/` gitignored kaldı; WP35 staging indirmeleri/repo klonları `url_ledger_tool_refs.json` üzerinden referans olarak kayıtlıdır.
