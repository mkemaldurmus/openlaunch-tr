# WP19 — Derin Kapsam Genişletme, Diskteki Dev Varlıklar & Türkçe DTC Zenginleştirme Planı

> **Tarih:** 2026-12-26  
> **Başlangıç noktası (`main`):** `fb4b637` (`WP18-B` Tek Doğruluk Kaynağı: `965.827` birincil satır, `240/240` `dataset_ledger`, `UNLINKED_DATA=0`, `967` Rust testi, `80/80` cross testi).  
> **Çalışma modeli:** Ana ajan koordinasyonunda **9 paralel iş hattı** = **4 Antigravity derin araştırma alt ajanı** (`docs/WP19_HUNT_*.md` + gitignored `data/*/wp19_deep_hunt/`) + **5 OpenCode izole worktree kodlama alt ajanı** (`wt-wp19-*`, kod + ingestor + CLI/Web + test).  
> **Politika:** Kişisel/ticari-dışı (`AGENTS.md` §5), upstream veriler gitignored `data/` altında, `vehicle_verified: false`, salt-okunur `--mode real`/MCP/`0x10 0x02` kilitleri değişmez, yeni Rust crate eklenmez, `git push` yapılmaz.

---

## 1. WP18-B Sonrası Gerçek Veri Boşlukları (SQLite Ölçümü)

| Marka / Alan | DTC | DID / PID | ECU | Kodlama / PROXI | CAN | Öncelik / Not |
|---|---:|---:|---:|---:|---:|---|
| `fiat` / `alfaromeo` | 747 / 52 | 4.452 / 740 | 941 / 111 | **98 / 0** | 50 / 17 | **P0 — TR Kritik:** Egea/Doblo/Linea/Giulietta/Mito PROXI + DTC |
| `opel` (`gm`) | **152** (7.922) | **783** (1.404) | **5** (58) | **0** (6) | 43 (0) | **P0 — TR Kritik:** Astra J/K/L, Corsa, Insignia OP-COM/DID/DTC |
| `skoda` / `seat` / `cupra` | **0 / 0 / 0** | 2.628 / 7.162 / 2.681 | 11 / 8 / 6 | **0 / 0 / 0** | 39 / 79 / 49 | **P0 — VAG:** VW/Audi dışında DTC & kodlama sıfır |
| `audi` | **128** | 22.835 | 33 | **0** | 478 | **P0 — VAG:** Audi DTC & kodlama tabloları |
| `renault` / `dacia` | 8.109 / 1.035 | 50.291 / 1.789 | 257 / 45 | **0 / 1** | 404 / 22 | **P1 — TR Kritik:** `télécodage`/kodlama + DF kodları |
| `toyota` / `nissan` | 1.236 / 4.372 | 20.790 / 5.553 | 195 / 73 | **31 / 3** | 1.482 / 482 | **P1:** DTC/DID/Techstream `.ddb` + Consult |
| `ford` | 4.354 | 13.142 | 300 | 3.427 | 1.747 | **P1:** Focus/Fiesta/Transit/Courier DTC & FORScan |
| **Türkçe (`description_tr`)** | **17.756 / 283.746 (%6,2)** | — | — | — | — | **P0:** SAE/OEM Türkçe sözlük & çeviri yaygınlaştırma |
| **Diskte `EXTERNAL_TOOL` (BMW)** | `bmw-advanced-tools` (**2,50 GB** `.prg`/`.ipo`/`.grp`) + `ediabasx-docs-sgbd` (**324 MB**) | — | — | — | — | **P0:** Hiç ağ indirmeden SQLite metadata/job indeksi |

---

## 2. 4 Paralel Antigravity Araştırma Hattı (`.rs` düzenlemez!)

1. **`WP19 Hunter 1 — VAG Multi-Brand & ODX/CLB`** → `docs/WP19_HUNT_VAG.md`
   - Diller: `DE`, `RU`, `PL`, `EN`, `ZH`.
   - Hedef: **Audi, Skoda, Seat, Cupra, VW** için yeni DTC listeleri, `.lbl`/`.clb`/`.odx`/`.pdx`/`.frf`/`.sgo` ayrıştırıcı/verileri, DSG (`DQ200/DQ250/DQ381/DQ500`), MQB/PQ25/PQ35/MEB kodlama ve ölçüm blokları.
2. **`WP19 Hunter 2 — Fiat / Alfa / Opel / Stellantis TR`** → `docs/WP19_HUNT_FIAT_OPEL.md`
   - Diller: `IT`, `PL`, `RU`, `TR`, `EN`.
   - Hedef: **Fiat** (Egea/Tipo/Doblo/Linea/Fiorino/500/Ducato), **Alfa Romeo** (Giulietta/Mito/159/Giulia), **Opel** (Astra J/K/L, Corsa D/E/F, Insignia, Mokka) PROXI bayt haritaları, MultiECUScan/AlfaOBD açık tablolar, OP-COM/VauxCom `.dtc`/`.ecu`/`.lbl`, Marelli/EDC16/EDC17/MJD8/MJD9 DID/DTC.
3. **`WP19 Hunter 3 — Renault / Dacia / Ford / Toyota / Nissan`** → `docs/WP19_HUNT_REN_FORD_TOY.md`
   - Diller: `FR`, `RU`, `TR`, `PL`, `JA`, `EN`.
   - Hedef: **Renault/Dacia** (`télécodage`/kodlama, DF kodları), **Toyota/Lexus** (Techstream `.ddb`/PID/DTC açık çıkarımları), **Nissan** (Consult/Qashqai/Juke), **Ford** (Focus/Fiesta/Transit/Courier FORScan tabloları).
4. **`WP19 Hunter 4 — Mercedes CBF/SMR-D & Türkçe DTC`** → `docs/WP19_HUNT_MB_TR.md`
   - Diller: `DE`, `RU`, `ZH`, `EN`, `TR`.
   - Hedef: Mevcut 21 Mercedes `.cbf` dışında yeni açık `.cbf`/`.smr-d`/`.cff` kaynakları, BMW FDL/CAFD açık cheat sheet'leri ve **Türkçe DTC/arıza kodu sözlükleri** (`arıza kodu`, `OBD Türkçe`, marka bazlı TR açıklamalar).

*Her araştırma hattı `.agents/skills/automotive-deep-hunt/SKILL.md` kurallarına uyar: ham içerik doğrulama, 5 filtre, Dead-End Ledger, küçük/yüksek değerli indirmeler yalnız gitignored `data/*/wp19_deep_hunt/` altında (`>100 MB` indirme öncesi onay gerekir; mobil veri kuralı).*

---

## 3. 5 Paralel OpenCode İzole Worktree Hattı (`wt-wp19-*`)

> **Çakışma Önleme:** OpenCode alt ajanları `docs/WP19_HUNT_*.md` dosyalarına ve `data/*/wp19_deep_hunt/` klasörlerine **dokunmaz**.

1. **`wp19-bmw-sgbd-index`** (`tools/ingestors/bmw_prg_index.py` + `--selftest`):
   - Diskte mevcut `data/bmw/bmw-advanced-tools/` (**2,50 GB**, `.prg`/`.ipo`/`.grp`/`.ini`) ve `data/bmw/ediabasx-docs-sgbd/` (**324 MB**) arşivlerinden **çalıştırmadan, salt-okunur** ECU aile adı, dosya boyutu, SGBD/job metadata ve doküman başlıklarını `openlaunch_unified.sqlite` (`ecus`, `routines`, `manuals`, `sources`) içine indeksler.
2. **`wp19-tr-dtc-enrichment`** (`tools/ingestors/tr_dtc_glossary.py` + `--selftest`):
   - Mevcut Türkçe kaynakları (`suzuki-passthru-pro` 8.220 TR, `PyPSADiag` TR, `turkey_public_manuals.json`, `fiat_tr`, yerleşik `dtc.rs` TR sözlüğü) birleştirip **eşleşen SAE/OEM DTC kodlarına** `description_tr` + `translations` tablosu üzerinden Türkçe açıklama yayar (`confidence: "auto_glossary_tr"` / `"multi_source_confirmed"`, `vehicle_verified: 0`).
3. **`wp19-brand-alias-norm`** (`crates/openlaunch-core/src/unified_db.rs` + `tools/ingestors/brand_aliases.py`):
   - Marka takma adlarını tekilleştirir: `vag` → `volkswagen/audi/skoda/seat/cupra/porsche`, `opel` ↔ `gm/vauxhall`, `fiat` → `fiat/alfaromeo/alfa/lancia/stellantis`, `psa` → `peugeot/citroen/ds/psa`, `mb` ↔ `mercedes`, `renault` → `renault/dacia`.
   - `openlaunch-cli search --brand vag` ve `dtc-code` gibi sorgularda tüm grup markaları birleşik döner.
4. **`wp19-web-ssot-ui`** (`crates/openlaunch-cli/src/main.rs` veya `web_gui` modülü):
   - Mevcut Web GUI içine **Birleşik Arama & Veri Durumu** paneli ekler: `/api/unified/search`, `/api/unified/status` (salt-okunur, mevcut token + loopback + Origin korumasıyla), marka/tür filtresi, Türkçe açıklama rozeti, `vehicle_verified: false` uyarısı ve `stale_data_warning` şeridi.
5. **`wp19-data-quality-tests`** (`tools/ingestors/quality_audit.py` + `tools/test_unified_sqlite.py`):
   - `sync_data.py` çıktısındaki `skipped` (`dtcs=7`, `dids_pids=104`, `ecus=1`) kayıtlarını denetler/raporlar, `toyota/gon7187-techstream` (142 MB) içinden gerçekten kullanılabilir yapısal kayıt olup olmadığını doğrular ve yeni WP19 regresyon testlerini (BMW `.prg` indeksi, TR DTC yayılımı, marka takma ad araması, Web `/api/unified/status`) ekler.

---

## 4. Seri Entegrasyon & Doğrulama (OpenCode Ana Oturum)
1. 5 `wt-wp19-*` dalını `main`'e merge et ve geçici worktree'leri temizle.
2. `python3 -B tools/sync_data.py --strict` (`UNLINKED_DATA == 0`, tüm `dataset_ledger` mutabık).
3. `python3 -B tools/data_inventory.py --strict` (`skipped=0`, `unaccounted=0`).
4. `python3 -B tools/test_unified_sqlite.py` (tüm kontroller PASS).
5. `cargo test --workspace --offline --locked`, `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`, `cargo build --workspace --release --offline --locked`.
6. `data/test_tools/.venv/bin/python tools/run_cross_tests.py` (`0 FAIL`).
7. `PLAN.md` (§12.19) güncelle (`git push` yapma!).

---

## 5. Saatlik Zamanlayıcı Döngüsü (`0 * * * *`)
- Her saat başında Ana Ajan:
  1. 4 Antigravity araştırma hattının ve OpenCode `WP19` oturumunun durumunu kontrol eder.
  2. OpenCode `WP19` bittiyse tüm doğrulama süitini bağımsız çalıştırır; hata varsa düzeltme turu yollar.
  3. 4 `docs/WP19_HUNT_*.md` raporu hazır ve yeni veri setleri `data/*/wp19_deep_hunt/` altında indirilmişse, otomatik olarak **`WP19-B` (Yeni WP19 Veri Entegrasyonu)** görevini OpenCode'a `/goal` olarak gönderir ve gerekiyorsa bir sonraki araştırma turunu (`WP20`) açar.
