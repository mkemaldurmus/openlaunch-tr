# WP27 — Freeze-Frame SQLite Çözümleme, Flight Recorder, `verify-session --promote`, Canlı SGW/SFD & Gerçek DoIP / BMW ENET HSFZ

> **Tarih:** 2026-12-27  
> **Dayanak:** [WP25_LAUNCH_GAP_ANALYSIS.md](WP25_LAUNCH_GAP_ANALYSIS.md) (#3 `WP27-A` + #4 `WP27-B` + #5 `WP28-A`).  
> **Güvenlik:** **%100 salt-okunur (`--mode real`, MCP, `0x10 0x02` blok sabit)**, yeni Rust crate yok (`Cargo.toml`/`Cargo.lock` sabit, `--offline --locked`), simülatör oturumları `--promote` ile **asla** `vehicle_verified: true` olamaz.

## 5 Paralel İzole Worktree (`wt-wp27-*`)
1. **`wp27-freeze-frame-db`** (`crates/openlaunch-core/src/{health,unified_db,uds}.rs`, `crates/openlaunch-cli/src/main.rs`):
   - `0x19 0x04` (Snapshot / Freeze-Frame) ve `0x19 0x06` (Extended Data) içindeki OEM DID'lerini `572K` `dids_pids` SQLite kataloğuyla ham hex yerine **isim + ölçekli değer + birim** olarak çöz (`dtc-detail --from-db` ve `health --from-db`).
   - *"Arıza Anı vs. Şu Anki Canlı Veri"* (`fault_vs_live`) yan yana fark JSON'u + birim/entegrasyon testleri.
2. **`wp27-flight-recorder`** (`crates/openlaunch-core/src/session_log.rs`, `crates/openlaunch-cli/src/main.rs`):
   - **Ring-Buffer Tetiklemeli Kara Kutu (`openlaunch-cli flight-record <brand> <did_csv> [--trigger-dtc|--trigger-gt <did>:<val>] [--pre 30 --post 30]`)** — tetik öncesi/sonrası canlı örnekleri `sessions/` altına CSV + JSONL kaydeder + birim/CLI testleri.
3. **`wp27-verify-promote`** (`crates/openlaunch-core/src/unified_db.rs`, `tools/sync_data.py`, `crates/openlaunch-cli/src/main.rs`):
   - **`openlaunch-cli verify-session <session.jsonl> --promote`** — yalnızca gerçek araç oturumlarından (`mode: "real"`, simülatör VIN/oturumu reddedilir!) gelen pozitif `0x62`/`0x59` yanıtlarını kalıcı **`data/verified_overlay.sqlite`** (gitignored, `sync_data.py` yeniden kurulumundan etkilenmez!) içine yazar.
   - `UnifiedDb` mevcutsa `verified_overlay.sqlite`'ı salt-okunur `ATTACH` eder ve yalnızca orada kanıtlı kayıtları `vehicle_verified: true` (VIN + tarih + oturum kanıtıyla) gösterir + tam birim/regresyon testleri.
4. **`wp27-inline-sgw-sfd`** (`crates/openlaunch-core/src/{adapter_doctor,health}.rs`, `crates/openlaunch-cli/src/main.rs`):
   - `adapter_doctor::detect_security_gate()` işlevini doğrudan **`scan --from-db`**, **`health --from-db`** ve **Web GUI Topoloji Ağacı** çıktılarına bağla: 2018+ FCA (`12+8`), Renault (`16+32`) ve VAG (`SFD`) için anlık Türkçe uyarı + kablo rehberi + birim testleri.
5. **`wp27-doip-hsfz-canfd`** (`crates/openlaunch-core/src/{doip,slcan,elm327}.rs`, `crates/openlaunch-cli/src/main.rs`):
   - Gerçek **DoIP UDP `13400` keşif (`0x0001`–`0x0004`)**, **Alive Check (`0x0007`/`0x0008`)** ve gerçek OEM mantıksal adres haritası (placeholder `0x0100 + i*0x10` yerine).
   - **BMW F/G ENET `HSFZ` (TCP `6801`)** salt-okunur transport (`--enet host:6801`) + loopback birim testleri.
   - **SLCAN-FD / STN22xx** salt-okunur CAN-FD çerçeveleme yardımcısı + birim testleri.

## Doğrulama & Güvenli Push
- 5 `wt-wp27-*` dalını `main`'e merge et, worktree'leri temizle.
- `python3 -B tools/sync_data.py --strict` (`UNLINKED_DATA == 0`, `unaccounted_data_files == 0`), `data_inventory.py --strict`, `test_unified_sqlite.py`.
- `cargo test --workspace --offline --locked`, `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`, `cargo build --workspace --release --offline --locked`, `data/test_tools/.venv/bin/python tools/run_cross_tests.py` (`0 FAIL, 0 SKIP`).
- `PLAN.md` (§12.28) güncelle, `git ls-files data/` == `0` doğrula ve `git push origin main` yap!
