# WP20 — Türkçe DTC Kapsamı (`%11,2 → %22+`), Sürüm Doğrulaması & Türkiye Marka Duman Testleri

> **Tarih:** 2026-12-26  
> **Başlangıç noktası (`main`):** `4927130` (`WP19-B`: `1.385,6 MB`, `dtcs` `307.143`, `dids_pids` `540.837`, `ecus` `50.563`, `proxi_coding` `67.837`, `routines` `52.834`, `seedkey_refs` `5.868`, `translations` `42.678`, `dataset_ledger` `250/250`, `UNLINKED_DATA=0`, `975` Rust testi, `433/433` SQLite testi).

## Hedef
Mevcut `data/` verilerini kullanarak **sıfır yeni indirmeyle** üç yüksek getirili iyileştirmeyi kapatmak:
1. **Güvenli Türkçe DTC Yayılımı (`description_tr`):** `WP19_HUNT_MB_TR.md` bulgusunu uygula — **yalnız `brand='generic'` (SAE J2012)** Türkçe açıklamalarını aynı koda sahip OEM satırlarına (`bmw`, `honda`, `mazda`, `stellantis`, `hyundai`, `volkswagen`, `ford`, `fiat`, `opel`, `toyota`, vb.) yay (`suzuki` `P1xxx` kodlarını asla kopyalama!; `confidence='generic_sae_tr_backfill'`, `vehicle_verified=0`). Hedef: `description_tr` **34.365 (%11,2) → 62.000+ (%20+)**.
2. **Release Binary & Türkiye Marka Arama Kalite Kapısı:** `cargo build --workspace --release --offline --locked` sonrası `openlaunch-cli search` ve `dtc-code` komutlarını tüm ana Türkiye markaları için (`vag`, `fiat`, `opel`, `renault`, `dacia`, `ford`, `toyota`, `hyundai`, `mercedes`, `bmw`, `honda`) test et; boş/çökmüş/gürültülü sonuçları temizle ve regresyon testi ekle.
3. **Çapraz Emülatör & Envanter Son Doğrulaması:** `sync_data.py --strict`, `data_inventory.py --strict`, `test_unified_sqlite.py`, `cargo test/clippy/build --release --offline --locked`, `run_cross_tests.py` (`0 FAIL`) ve `PLAN.md` (§12.21) güncellemesi.

## 3 Paralel İzole Worktree (`wt-wp20-*`)
1. **`wp20-tr-sae-backfill`** (`tools/ingestors/tr_dtc_glossary.py` + `--selftest`): Güvenli `brand='generic'` SAE Türkçe geri-doldurma (`description_tr` boş olan eşleşen kodlara yay; mevcut OEM-özel `description_tr`'yi asla ezme; `suzuki` `P1xxx` kesinlikle hariç).
2. **`wp20-cli-brand-smoke`** (`tools/test_unified_sqlite.py` + gerekiyorsa `unified_db.rs`): Tüm 11 Türkiye markası için `search --brand <X>` + Türkçe `dtc-code` + `data-status` + Web `/api/unified/{search,status}` uçtan uca regresyon testleri.
3. **`wp20-web-tr-polish`** (`crates/openlaunch-cli/src/main.rs` — Web GUI): Birleşik Arama panelinde `description_tr` varsa öncelikli/vurgulu gösterim, `confidence` rozeti (`generic_sae_tr_backfill` vs `multi_source_confirmed`) ve güvenli `vehicle_verified: false` uyarısı + birim testi.

## Güvenlik ve Kurallar
- Yeni Rust crate ekleme (`Cargo.toml`/`Cargo.lock` sabit, `--offline --locked`, `git push` yok, ağ indirmesi yok).
- Salt-okunur kilit (`--mode real`, MCP, `0x10 0x02` blok) değişmez; tüm kayıtlar `vehicle_verified = 0`.
