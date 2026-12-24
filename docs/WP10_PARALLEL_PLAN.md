# WP10 — Fiat TR, Seed-Key/Servis Rutinleri, Kılavuzlar & Birleşik SQLite İndeksi (Paralel Plan)

> **Tarihsel not:** Bu WP10 planı, `openlaunch-core`'un o dönemki `std-only`
> kuralını yansıtır. WP12'de kontrollü crate politikası (`rusqlite` bundled/FTS5,
> `serialport`, `aes`/`cmac`/`sha2`, dev `proptest`) benimsendi; WP13'te gerçek
> modlar kademelendi (bkz. [`PLAN.md`](../PLAN.md) §12.8–§12.9 ve
> [`AGENTS.md`](../AGENTS.md)).

> **Ön koşul:** WP9 `main` üzerinde yeşil ve `clippy -D warnings` temiz (`f8a6ceb`).  
> **Kaynak raporlar:**
> - [`docs/FIAT_TR_DEEP_RESEARCH.md`](FIAT_TR_DEEP_RESEARCH.md) (`data/stellantis/fiat_tr/`, 77 MB)
> - [`docs/SERVICE_ROUTINES_AND_SEEDKEY_RESEARCH.md`](SERVICE_ROUTINES_AND_SEEDKEY_RESEARCH.md) (`data/staged/seedkey_and_routines/`, 82 MB)
> - [`docs/MANUALS_PIPELINE_REPORT.md`](MANUALS_PIPELINE_REPORT.md) (`data/staged/manuals_pipeline/`, 92 MB)
>
> **Kural:** `openlaunch-core` **`std-only`** (`cargo test --workspace --offline --locked`) kalır; Rust tarafına `rusqlite` **eklenmez**. Birleşik SQLite indeksi (`data/openlaunch_unified.sqlite`) ayrı Python 3 scriptiyle (`tools/build_unified_sqlite.py`) oluşturulur.

---

## 1. Doğrulama / Gerçeklik (`Provenance` & `Confidence`) Kuralı

Kodumuz mevcut durumda `provenance.rs` (`Simulator` / `Vehicle` / `Imported`), `delphi_catalog.rs` (`verified` boolean'ı koruma; sahte `true` üretmeme) ve `dtc_resolver.rs` (`tier` + `source`) ile **kaynak takibini** yapar; **ancak donanım olmadan hiçbir kaydın gerçek araçta çalıştığını kanıtlayamaz.**

Bu yüzden WP10'da **tüm yeni modüller ve SQLite indeksi** aşağıdaki alanları zorunlu olarak taşır:
- `source`: exact dosya yolu / üst repo / URL
- `license`: biliniyorsa açık lisans, bilinmiyorsa `"unspecified"`
- `confidence`: `"oem_manual"` | `"multi_source_confirmed"` | `"forum_reported"` | `"imported_unverified"`
- `vehicle_verified`: **her zaman `false`** (yalnızca ileride fiziksel araçta `SafetyMode::RealReadOnly` / Y-splitter doğrulamasından geçen kayıtlar `true` olabilir!)
- Negatif/boş alanlar uydurulmaz; çakışan değerler üstüne yazılmak yerine kaynaklarıyla birlikte saklanır.

---

## 2. Paralel Şeritler (5 Bağımsız Worktree — Sıfır Dosya Çakışması)

| Şerit / Dal | Worktree | Sahip Olduğu Dosya | Lokal Kaynaklar (`data/...`) | Görev & Çıktı |
| :--- | :--- | :--- | :--- | :--- |
| `wp10-fiat-tr` (`feat/wp10-fiat-tr`) | `../wt-wp10-fiat-tr` | `crates/openlaunch-core/src/fiat_tr_extra.rs` | `stellantis/fiat_tr/parsed/{fiat_fca_29bit_uds_pids,fiat_proxi_bytes_verified,opel_diesel_dpf_pids}.json`, `stellantis/fiat_tr/{ducato-x250-tr,ducato-2023-tr}/docs/CAN_MESSAGES.md`, `stellantis/fiat_tr/dpf-monitor/compatibile_ecu.txt`, `stellantis/fiat_tr/parsed/{fiat_nuova_tipo_pdf_extracts.md,marelli_kalkofen_ecus.txt}`, `stellantis/fiat_tr/suzuki-passthru-pro/` (`D13A`/`DPF` indeks özeti) | Fiat Egea/Tipo/Doblo/Fiorino/Linea/Ducato 29-bit UDS PID (`18DA10F1` vb.), **16 kaynaklı PROXI byte**, Ducato X250/2023 CAN çerçeve tabloları, EDC16C39 uyumluluk listesi, Marelli `MJD`/`IAW` katalog satırları ve `D13A`/1.3 MultiJet özeti. `confidence` + `vehicle_verified: false` zorunlu. |
| `wp10-seedkey-db` (`feat/wp10-seedkey-db`) | `../wt-wp10-seedkey-db` | `crates/openlaunch-core/src/seedkey_db.rs` | `staged/seedkey_and_routines/unlock-ecu/UnlockECU/db.json` (**3.039** ECU), `unlock-ecu/UnlockECU/UnlockECU/Security/*.cs` (43 dosya), `psa-seedkey-algorithm/ECU_KEYS.md`, `ford_seedkey_jjtech_gist.py`, `beemuu/src/js/signal_index.json`, `beemuu/research/bmw_diag_dim01_dtcs.md` | `UnlockECU` `db.json` parser & arama (`lookup_ecu`, `providers_summary`), PSA `ECU_KEYS.md` parser, `beemuu` BMW sinyal/DTC indeksleyici. **Mevcut `seedkey.rs`/`sa2.rs` dosyalarına subagent dokunmaz** (güvenlik/lisans incelemesi ve entegrasyon ana ajandadır). |
| `wp10-manuals-kb` (`feat/wp10-manuals-kb`) | `../wt-wp10-manuals-kb` | `crates/openlaunch-core/src/manuals_kb.rs` | `staged/manuals_pipeline/parsed/{fiat_ducato_edc16c39_manual.json, vag_pq25_vcds_coding.json, archive_diag_reports_dtcs.json}`, `staged/manuals_pipeline/volkspage_ssp_catalog.json` (61 SSP), `staged/manuals_pipeline/archive_pdfs/*.txt` indeks özeti (`N.T.6006A` K9K, `fiat_ducato_course_outline`, `seat_ibiza_6j_vcds_options`, `magneti_marelli_2011`) | Fiat `EDC16C39` **110 DTC** + servis komut blokları, VAG `PQ25` **39 byte/bit VCDS** kodlama kuralı (`Polo 6R / Ibiza 6J / Fabia II / A1`), **49 gerçek teşhis raporu / 56 `DF`+`OBD` kodu**, VW SSP dizin araması. |
| `wp10-mqb-kw1281` (`feat/wp10-mqb-kw1281`) | `../wt-wp10-mqb-kw1281` | `crates/openlaunch-core/src/mqb_kw1281_extra.rs` | `staged/seedkey_and_routines/mqb_contitool/dpdu/VW_PDUAPI_27.2/MDF_VW.xml` (308 KB), `mqb_contitool/src/contitool/core/dtc_j533.py` (118 KB), `vag-kw1281test/` (C# protokol/cluster referans özeti) | VAG MQB `MDF_VW.xml` modül/protokol parser (`crate::xml`), `dtc_j533.py` gateway DTC çıkarıcı ve `kw1281test` referans envanteri. Mevcut `kwp1281.rs`'e subagent dokunmaz. |
| `wp10-unified-sqlite` (`feat/wp10-unified-sqlite`) | `../wt-wp10-unified-sqlite` | `tools/build_unified_sqlite.py` + `tools/test_unified_sqlite.py` | Tüm `data/` JSON/CSV/TXT kaynakları (OBDex TR, `automotive9`, `lucasveneno`, `delphi_catalog`, `pypsadiag` TR, `bimmercode`, `fiat_tr`, `manuals_pipeline`, `seedkey_and_routines/unlock-ecu`) | Standart Python 3 `sqlite3` ile tek bir **`data/openlaunch_unified.sqlite`** (FTS5 destekli, `<1 ms` sorgu) üretir. Tablolar: `dtcs`, `dids_pids`, `proxi_coding`, `ecus`, `seedkey_refs`, `sources`. Her satırda **`source`, `tier`, `confidence`, `vehicle_verified` (`0`)** zorunlu; `test_unified_sqlite.py` şema, tekilleştirme, boşluk ve sorgu süresini doğrular. |

---

## 3. Seri Entegrasyon Fazı (Yalnızca Ana Orkestratör)

1. 5 dalı sırayla `main` içine merge et (`lib.rs` içine yalnız 4 yeni `pub mod` satırı eklenir).
2. `crates/openlaunch-cli/src/main.rs` içine ince CLI alt komutlarını ekle:
   - `openlaunch fiat-tr <dir> summary | pids [filter] | proxi [byte] | ducato | marelli [filter]`
   - `openlaunch seedkey-db <dir> summary | lookup <ecu> | psa-keys | beemuu [filter]`
   - `openlaunch manuals-kb <dir> summary | edc16 [code] | pq25 [filter] | reports [filter] | ssp [filter]`
   - `openlaunch mqb-extra <dir> summary | mdf [filter] | j533 [code]`
3. `tools/build_unified_sqlite.py` çalıştırarak `data/openlaunch_unified.sqlite` indeksini üret ve `tools/test_unified_sqlite.py` ile doğrula (`data/` gitignored olduğu için SQLite dosyası git'e eklenmez).
4. **Opsiyonel güvenlik/kalite denetimi:** `provenance.rs` veya ortak CLI çıktısında yeni modüllerin tümü `vehicle_verified: false` / `provenance: "imported"` uyarısını açıkça yazsın.
5. `cargo test --workspace --offline --locked` + `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` yeşil olmalı.
6. `PLAN.md`, `VEHICLE_COVERAGE.md` ve `README.md` güncelle; geçici `wt-wp10-*` worktree'lerini kaldır. *(Mobil veri kuralı: `push` yapma.)*

---

## 4. OpenCode Orkestratör `/goal` Prompt'u

```text
/goal WP10 paralel veri & doğrulama entegrasyonunu docs/WP10_PARALLEL_PLAN.md planına göre tamamla.

Ön koşul: `git status` temiz ve `cargo test --workspace --offline --locked` yeşil olmalı; değilse dur ve bildir.

Paralel çalıştırma kuralları:
- `docs/WP10_PARALLEL_PLAN.md` içindeki 5 izole şeridi (wp10-fiat-tr, wp10-seedkey-db, wp10-manuals-kb, wp10-mqb-kw1281, wp10-unified-sqlite) ayrı `git worktree` ve ayrı dallarda subagent'lara paralel ver.
- Her worktree'de `ln -s /home/kemal/Desktop/openlaunch-tr/data data` oluştur; `CARGO_TARGET_DIR` paylaşma.
- Rust şeritleri YALNIZ kendi yeni `crates/openlaunch-core/src/<modul>.rs` dosyasını yazar ve `lib.rs` içine tek satırlık `pub mod <modul>;` ekler. `main.rs`, `seedkey.rs`, `sa2.rs`, `kwp1281.rs`, `dtc_resolver.rs`, `oem_*.rs`, `PLAN.md`, `VEHICLE_COVERAGE.md` dosyalarına subagent'lar DOKUNMAZ.
- Python şeridi (`wp10-unified-sqlite`) YALNIZ `tools/build_unified_sqlite.py` ve `tools/test_unified_sqlite.py` yazar (yalnız Python stdlib `sqlite3`).
- `openlaunch-core` `std-only` kalır (`rusqlite`/yeni crate ekleme, ağ indirmesi yapma).
- Provenance/doğruluk kuralı: Tüm yeni kayıtlar `source`, `confidence` (`oem_manual`/`multi_source_confirmed`/`forum_reported`/`imported_unverified`) ve `vehicle_verified: false` alanlarını taşısın; hiçbir kaydı sahte olarak `verified: true` işaretleme ve eksik veriyi uydurma.

Entegrasyon (seri, ana ajan):
1. 5 dalı `main`'e merge et (`lib.rs` satırlarını koruyarak).
2. `crates/openlaunch-cli/src/main.rs` içine plandaki 4 yeni CLI alt komutunu ekle ve her biri için gerçek `data/` üzerinde smoke çıktısı doğrula.
3. `python3 tools/build_unified_sqlite.py` ve `python3 tools/test_unified_sqlite.py` çalıştır (üretilen `data/openlaunch_unified.sqlite` gitignored kalır; kaynak sayıları + örnek sorgu süreleri raporlansın).
4. `cargo test --workspace --offline --locked` ve `cargo clippy --workspace --offline --locked --all-targets -- -D warnings` yeşil yap.
5. `PLAN.md` (WP10 günlüğü), `VEHICLE_COVERAGE.md` ve `README.md` güncelle; geçici `wt-wp10-*` worktree'lerini kaldır; commit özetini, doğrulanan kaynak/güven dağılımını ve test sayılarını raporla. (Mobil veri kuralı: `push` yapma.)
```
