# WP22-B — Dosya Düzeyinde Kanıt Defteri (`file_ledger`), 4 WP22 Deep-Hunt Entegrasyonu & Protokol Düzeltmeleri

> **Tarih:** 2026-12-26  
> **Kural dayanağı:** `AGENTS.md` §6 (*Tahmin Yok — No Folder-Level Guessing*), [WP21_HARDWARE_TEST_PLAYBOOK.md](WP21_HARDWARE_TEST_PLAYBOOK.md), [WP22_HUNT_MERCEDES.md](WP22_HUNT_MERCEDES.md), [WP22_HUNT_VAG_EXT.md](WP22_HUNT_VAG_EXT.md), [WP22_HUNT_FIAT_OPEL_EXT.md](WP22_HUNT_FIAT_OPEL_EXT.md), [WP22_HUNT_TOY_FORD_REN.md](WP22_HUNT_TOY_FORD_REN.md).

## Neden `file_ledger`? (Kök Neden Kapatma)
`dataset_ledger` klasör düzeyinde (`data/<top>/<dataset>`) çalıştığı için `EXTERNAL_TOOL` veya `NO_USABLE_DATA` etiketli klasörlerin içindeki tekil veri dosyaları (`volvo-v70-2008.json`, `EcuBus-Pro/test/dbc/*.dbc`, `vw-eup-obd-can-logs/carscanner*.csv`) gözden kaçabiliyordu.

**Kalıcı çözüm:**
- `data/openlaunch_unified.sqlite` içine **`file_ledger`** tablosu eklenir: `(rel_path PRIMARY KEY, dataset, ext, size_bytes, status, sqlite_rows, ingestor, reason, synced_at)`.
- `status` değerleri: `INGESTED` (`sqlite_rows > 0`), `DUPLICATE_OF:<target>`, `NON_DATA_CODE`, `RAW_TRACE`, `QUARANTINED`.
- **`tools/sync_data.py --strict` kapısı:** Diskte `.dbc`, `.csv`, `.tsv`, `.json`, `.xml`, `.xlsx`, `.lbl`, `.xpl`, `.cbf`, `.odx`, `.pdx`, `.sqlite`, `.sql` uzantılı **tek bir dosya bile** `file_ledger`'da tanımsızsa (`unaccounted_data_files > 0`) veya `INGESTED` olup `sqlite_rows == 0` ise `exit != 0` ile **kesin başarısız olur**.
- **`openlaunch-cli data-status`:** `dataset_ledger` yanında `file_ledger` özetini (`total_files`, `ingested`, `duplicate`, `non_data_code`, `raw_trace`, `quarantined`, `unaccounted == 0`) raporlar.

## 5 Paralel İzole Worktree (`wt-wp22b-*`)
1. **`wp22b-file-ledger`** (`tools/build_unified_sqlite.py`, `tools/sync_data.py`, `crates/openlaunch-core/src/unified_db.rs`, `crates/openlaunch-cli/src/main.rs`): `file_ledger` şeması, otomatik dosya-düzeyi mutabakat kapısı (`unaccounted_data_files == 0`), `UnifiedDb::file_ledger_summary()`, `data-status` JSON çıktısı ve birim testleri.
2. **`wp22b-ingest-mb-vag`** (`tools/ingestors/wp22_mb_vag.py` + `--selftest`):
   - `data/mercedes/wp22_deep_hunt/` (`wican-w906` 47 DID + 18-ECU tablosu, `w212-logger` 365 DID, `sprinter-w907-2024` DBC, `w447-can-lin` 8 PID, `nomad-dash-w906`, `wican-smart-profiles`)
   - `data/vag/wp22_deep_hunt/` (`vag-coding-net` 2.327 Audi/Škoda/SEAT/Cupra rehberi + 2.075 arıza kodu, `vag-extras-hu` 631 rehber, `obd-tools-pr-codes` 14.275 PR-kodu, `audi-q3-8u-ads`, `vw-mk60ec1-abs-decoder`)
3. **`wp22b-ingest-fiat-opel`** (`tools/ingestors/wp22_fiat_opel.py` + `--selftest`):
   - `data/gm/wp22_deep_hunt/` (`OBDb-VauxhallOpel-Corsa` + `Mokka`: **+286 yeni DID / 1.114 sinyal**, `PabloSoage-opendash` 50 `0x1A` DID, `mattatcha-gmlan`, `Opel-Astra-H-opc-CAN-Gauge`, `EHU32`, `CAN_Hacking`, `corsa-d-swc`)
   - `data/stellantis/wp22_deep_hunt/` (`proxi_community_map_wp22.json`: **22** Alfa/Fiat PROXI bayt/bit haritası — `alfaromeo` `0 → 12`, `ludem-alfa-can`)
4. **`wp22b-ingest-ford-ren-toy`** (`tools/ingestors/wp22_ford_ren_toy.py` + `--selftest`):
   - `data/ford/wp22_deep_hunt/forscan_spreadsheets/` (**11 `.xlsx`**, stdlib `zipfile` + `xml.etree` ile sıfır harici bağımlılık, **2.046 tekil `7xx-xx-xx` As-Built adresi**)
   - `data/renault/wp22_deep_hunt/ev-obd-pids/` (`Iternio` 19 EV UDS JSON)
   - `data/toyota/wp22_deep_hunt/prius-obd/` (47 HV/ECM DTC + PID)
   - `data/nissan/wp22_deep_hunt/` (`cansult`, `nissan_juke_f15_can_ref.md`)
5. **`wp22b-kline-slcan29`** (`crates/openlaunch-core/src/kline_hal.rs` + `tools/cross_suites/slcan_suite.py`):
   - `SerialKwpLink::send_bytes` gerçek OS zamanlama sapmasına dayanıklı `strict_timing: false` varsayılanı (birim testli; `strict_timing: true` opsiyonu korunur).
   - Minimal **29-bit Lawicel/SLCAN PTY loopback yanıtlayıcısı** ile `SLCAN :: slcan-29bit-framing` atlanan kontrolünü kapat (`92/92 PASS, 0 SKIP` hedefi!).

## Doğrulama & Güvenlik
- `python3 -B tools/sync_data.py --strict` (`UNLINKED_DATA == 0` **ve** `unaccounted_data_files == 0`), `data_inventory.py --strict`, `test_unified_sqlite.py`, `cargo test/clippy/build --release --offline --locked`, `run_cross_tests.py` (`0 FAIL, 0 SKIP`), `PLAN.md` (§12.23).
- Yeni Rust crate yok, `git push` yok, `--mode real`/MCP kilitleri değişmez, tüm veriler `vehicle_verified = 0`.
