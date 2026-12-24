# WP9 — Paralel Veri Entegrasyon Planı & OpenCode Orkestrasyonu

> **Tarihsel not:** Bu WP9 kaydı o dönemki `std-only` kuralını ve test sayılarını
> yansıtır; WP12 kontrollü crate politikası ve WP13 kademeli gerçek modları için
> [`PLAN.md`](../PLAN.md) §12.8–§12.9'a bakın.

> **Durum:** ✅ Tamamlandı (2026-12-24) — 7 şerit birleştirildi, CLI + düşük öncelikli `dtc_resolver` fallback entegrasyonu yapıldı; testler **451 core + 56 CLI** yeşil.  
> **Worktree:** `/home/kemal/Desktop/wt-research` (`research/data-deep-hunt`)  
> **Kaynak envanter:** [`docs/DEEP_RESEARCH_INVENTORY.md`](DEEP_RESEARCH_INVENTORY.md)  
> **Kural:** `std-only` Rust (`cargo test --workspace --offline --locked`). Ağ indirmesi yok; tüm veriler lokal `data/` altında hazırdır (~10 GB, 86.705 dosya). SQLite binary `.db`/`.sqlite` dosyaları parse edilmez (ekstra crate eklenmez); aynı verilerin `.json`/`.csv`/`.txt` kopyaları kullanılır.

---

## 1. Sıfır-Çakışmalı Paralel Şerit (Worktree) Mimarisi

Mevcut `oem_*.rs` dosyalarını birden fazla ajanın aynı anda düzenlemesini önlemek için **her paralel şerit yalnızca kendi YENİ izole modül dosyasını** (`crates/openlaunch-core/src/<modul>.rs`) yazar.

**Altın kurallar (tüm subagent'lar için):**
1. Her şerit ayrı worktree + ayrı dal alır (`git worktree add ../wt-wp9-<serit> -b feat/wp9-<serit>`).
2. Her worktree'de `ln -s /home/kemal/Desktop/openlaunch-tr/data data` bağlantısı kurulur.
3. **`CARGO_TARGET_DIR` paylaşılmaz** — her worktree kendi `target/` klasöründe derler ve kendi testlerini koşturur.
4. Subagent'lar **yalnızca kendi tek `.rs` dosyasına** (ve isterse `docs/wp9_<serit>.md` notuna) dokunur.
   - `lib.rs`, `main.rs`, `brands.rs`, `dtc_resolver.rs`, `oem_*.rs`, `PLAN.md`, `VEHICLE_COVERAGE.md` **yasaktır** (yalnızca ana orkestratör entegrasyon fazında seri düzenler).
5. **Şerit çalışırken `lib.rs` değiştirilemediği için derleme doğrulaması:** Subagent kendi modülünü geçici olarak yerel `rustc --test crates/openlaunch-core/src/<modul>.rs` ile veya orkestratöre bırakmadan **modül bağımlılıksız `#[cfg(test)]`** olarak test eder; ya da kendi dalındaki `lib.rs` dosyasına sadece tek satır `pub mod <modul>;` ekler (orkestratör merge sırasında sadece `lib.rs` satırlarını kolayca birleştirir). **Önerilen (en hızlı ve güvenli):** Her şerit kendi `.rs` modülünü **mevcut `crate::json`, `crate::xml`, `crate::equation` yardımcılarını kullanabilecek şekilde** yazar ve dalında **yalnızca `lib.rs` içine tek satırlık `pub mod <modul>;`** ekler; orkestratör `merge` aşamasında yalnız `lib.rs` ek satırlarını tutup `main.rs` CLI bağlantılarını tek seferde ekler.
6. **Önerilen eşzamanlılık:** CPU/RAM dengesi için aynı anda **3–4 subagent** (Dalga A + Dalga B). Yüksek çekirdekli sistemde 7 şerit aynı anda da koşabilir.

---

## 2. Şerit Tablosu (7 Bağımsız Şerit, 2 Dalga)

### Dalga A — En Yüksek Değerli 4 Şerit (İlk Başlat)

| Şerit / Dal | Worktree | Sahip Olduğu Dosya | Lokal Kaynaklar (`data/...`) | Görev & API Hedefi |
| :--- | :--- | :--- | :--- | :--- |
| `wp9-delphi` (`feat/wp9-delphi`) | `../wt-wp9-delphi` | `crates/openlaunch-core/src/delphi_catalog.rs` | `global/erdesigns-delphi-obd/catalogs/` (300 JSON: 81 OEM, 75.442 marka-özel kayıt, 47 DTC kataloğu / 12.864 DTC, `ev-battery/*.json`, `vin/wmi.json`, `vin/vds-rules.json`) | `load_delphi_brand(path)`, `load_delphi_dtcs(path)`, `load_delphi_wmi(path)`, `search_dids`, `lookup_wmi`. Provenance kuralı: `"verified": false` alanı **aynen korunur** (sahte doğrulama yok). Lisans kaynaklarını (`OBDb CC BY-SA 4.0`, `python-OBD`, `Wal33D`, `vininfo`) struct içinde taşı. |
| `wp9-dtc` (`feat/wp9-dtc`) | `../wt-wp9-dtc` | `crates/openlaunch-core/src/dtc_bulk.rs` | `global/lucasveneno-dtc/data/processed/{merged_total_v2,generic,manufacturer}.json` (**47.315 DTC**), `global/sensei-caruspex/tools/dtc/{extended,brand_codes}.csv` (7.987 + 6.511 satır), `global/wal33d-dtc-database/data/source-data/*.txt` | Tekilleştirilmiş birleşik DTC indeksi (`parse_lucasveneno_json`, `parse_caruspex_dtc_csv`, `parse_wal33d_txt`, `load_dtc_bulk_dir`). `.sqlite`/`.db` dosyalarını **atla**. `lookup_code(code, brand?)`, `search_codes(query, brand?, limit)`, istatistik özeti (`total`, `by_brand`, `deduped`). |
| `wp9-wican-ev` (`feat/wp9-wican-ev`) | `../wt-wp9-wican-ev` | `crates/openlaunch-core/src/wican_profiles.rs` | `global/meatpi-wican-fw/vehicle_profiles.json` (**90 araç**: BYD Atto 2/3/Dolphin/Seal/Seal U, MG5/Marvel/ZS, Dacia Spring, VW MEB/MQB/PQ, Hyundai/Kia, Toyota Corolla/RAV4/bZ4X, Renault 5/Scenic/Zoe, Peugeot e-208, Opel Corsa/Mokka-e), `ev/mg-ev-obd-pid/*.csv`, `ev/mgzsev-uk-torque-pids/*.csv`, `ev/byd-pid-list/` | JSON parser (`cars[].{car_model, init, pids[].{pid, parameters[].{name, expression, unit, class}}}`), **WiCAN `[B3:B4]*0.25` byte-ifade çözücüsü**, `eval_wican_expr(expr, bytes)`, MG/BYD Torque CSV yükleyici, `search_profiles(filter)` + simülatör `ImportedTransport` smoke testleri (BYD Atto 3, MG ZS EV, VW MEB). |
| `wp9-psa` (`feat/wp9-psa`) | `../wt-wp9-psa` | `crates/openlaunch-core/src/pypsadiag.rs` | `stellantis/pypsadiag/data/dtc/*.json` (29 Diagbox FDB JSON), `stellantis/pypsadiag/json/**/*.json` (55 ECU `tx_id`/`rx_id`/`protocol`/`key_type`/`keys`/`coding`), `stellantis/pypsadiag/i18n/PyPSADiag_translated_tr.qt.ts` (3.4 MB **TR çeviri XML**), `stellantis/esco-ev-obd-scanner/`, `stellantis/alfa-giulia-stelvio-pids/` | `parse_pypsadiag_dtc_dir` (`_comment` metadata + kod→açıklama), `parse_pypsadiag_ecu_json` (55 ECU coding zone/key/TX-RX), `parse_qt_ts_translations` (**Türkçe PSA terim/DTC sözlüğü** `crate::xml` ile), e-CMP / Alfa Giulia-Stelvio PID CSV/JSON yükleyici + `lookup_dtc`, `search_coding_zones`. |

### Dalga B — Tamamlayıcı 3 Şerit (Dalga A merge olurken veya eşzamanlı)

| Şerit / Dal | Worktree | Sahip Olduğu Dosya | Lokal Kaynaklar (`data/...`) | Görev & API Hedefi |
| :--- | :--- | :--- | :--- | :--- |
| `wp9-bmw-mb` (`feat/wp9-bmw-mb`) | `../wt-wp9-bmw-mb` | `crates/openlaunch-core/src/bmw_mb_extra.rs` | `bmw/gtsulaia-bimmercode/data/{data,codes}.json` (**9.876 BMW E/F/G hex DTC** EN/RU/KA), `bmw/bmw-pid-data/*.csv` (B48), `bmw/{ms42,ms43}_can_wiki.txt`, `mercedes/mbux-port/204/{BODY_BUS,CHASSIS_BUS,POWERTRAIN}.txt`, `mercedes/w203-canbus/`, `staged/google_sheets/mercedes_w203_can__*.csv` (7 sekme) | `parse_bimmercode_json` (hex kod + `en`/`ru`/`ka` başlık, arama & kod lookup), BMW B48 PID CSV, MS42/MS43 CAN ID tablo ayrıştırıcı, Mercedes W203 CSV + W204 bus log özetleyici. (`bmw-advanced-tools` binary `.prg`/`.ipo` doğrudan parse kapsam dışı — sadece dokümante referans.) |
| `wp9-renault-dacia` (`feat/wp9-renault-dacia`) | `../wt-wp9-renault-dacia` | `crates/openlaunch-core/src/renault_wp9.rs` | `renault/canze-plus/app/src/main/assets/Spring/*.csv` (Dacia Spring `_Ecus.csv`, `*_Dtcs.csv`, `*_Fields.csv`, `*_Tests.csv`), `renault/k9k-pids/*.csv` (1.5 dCi K9K), `renault/renault-5-e-tech-obd/data/*.csv`, `renault/renault_df_dtc_pcode_leverandco.json` (**61 DF → DTC → P-kodu**) | `load_canze_spring_dir` (`Airbag,756,V,772,752,...` formatı), `load_k9k_pids`, `load_r5_etech_pids`, `parse_renault_df_pcode_map` (`DFxxx → DTC / Pxxxx` çift yönlü lookup: `df_to_obd`, `obd_to_df`). |
| `wp9-sheets-community` (`feat/wp9-sheets-community`) | `../wt-wp9-sheets-community` | `crates/openlaunch-core/src/community_sheets.rs` | `staged/google_sheets/{gm_gmlan_bible__*.csv (31 sekme), ford_fiesta_mk7_can.csv (2 MB), nissan_can__*.csv (11 sekme), volvo_p3_pids__*.csv}`, `hyundai/elantra-cn7-pids/CN7.{csv,csp}`, `hyundai/Tiburon_SIMK4x.dbc`, `toyota/gr-yaris/exportedPIDs.csv`, `vag/{meb-ev-can,mqb-simos-logs,vw_eup_carscanner.csv,goingelectric_eup_wiki.txt}` | Multi-tab GMLAN Bible yükleyici (11-bit/29-bit header + arbitration ID arama), Ford Fiesta Mk7 CAN mesaj indeksi, Nissan 11-sekme CAN/EV-CAN, Hyundai Elantra CN7 + Toyota GR Yaris + VW MEB/Simos/e-Up PID CSV yükleyici. **Atlanacaklar:** `gon7187/techstream/docs/native-operations.json` (DLL analizi), `q8-flexray-dumps/*.logicdata` (ham Saleae dalgası). |

---

## 3. Seri Entegrasyon Fazı (`wp9-integrate` — Yalnızca Ana Orkestratör)

Tüm şeritler yeşil döndükten sonra ana ajan **seri olarak**:
1. 7 dalı sırayla `main` içine merge eder (`lib.rs` `pub mod` çakışmalarını tüm satırları koruyarak çözer).
2. `crates/openlaunch-cli/src/main.rs` içine ince CLI alt komutlarını ekler:
   - `openlaunch delphi <catalog_dir> summary | brand <key> | dtc <key> | wmi <code> | search-did <q>`
   - `openlaunch dtc-bulk <data_global_dir> summary | lookup <code> [brand] | search <q> [limit]`
   - `openlaunch wican <profiles_json> summary | search <q> | eval <profile> <expr> <hex_bytes>`
   - `openlaunch pypsadiag <dir> summary | dtc [filter] | ecus [filter] | tr-search <q>`
   - `openlaunch bmw-extra <data_dir> bimmercode <code_or_query> | ms4x | mb-w203 [filter]`
   - `openlaunch renault-wp9 <data_renault_dir> spring | k9k | r5 | df <code>`
   - `openlaunch community-sheets <data_dir> gmlan [filter] | fiesta | nissan | pids <brand>`
3. İsteğe bağlı: `dtc_resolver.rs` içinde geri dönüş (fallback) zincirine `dtc_bulk` ve `bimmercode` / `pypsadiag` bağlanır (`verified` önceliği korunur: `builtin TR/OBDex` → `automotive9/oem` → `pypsadiag/bimmercode/delphi/dtc_bulk`).
4. `cargo test --workspace --offline --locked` + `cargo clippy --workspace --offline --locked --all-targets` çalıştırılır, tüm smoke çıktıları doğrulanır.
5. `PLAN.md`, `VEHICLE_COVERAGE.md` ve `README.md` güncellenir, `git push` (yalnızca kullanıcı isterse).
6. Kullanılmayan geçici `wt-wp9-*` worktree'leri temizlenir (`git worktree remove`).

---

## 4. OpenCode Orkestratör `/goal` Prompt'u (WP8 Bittiğinde Doğrudan Yapıştır)

```text
/goal WP9 paralel veri entegrasyonunu docs/WP9_PARALLEL_PLAN.md planına göre tamamla.

Ön koşul: WP8 main'de yeşil olmalı. Önce `git status` ve `cargo test --workspace --offline --locked` kontrol et; geçmezse dur ve bildir.

Paralel çalıştırma kuralları:
- `docs/WP9_PARALLEL_PLAN.md` içindeki 7 izole şeridi (Dalga A: wp9-delphi, wp9-dtc, wp9-wican-ev, wp9-psa; Dalga B: wp9-bmw-mb, wp9-renault-dacia, wp9-sheets-community) ayrı `git worktree` ve ayrı dallarda subagent'lara paralel ver.
- Her worktree'de `ln -s /home/kemal/Desktop/openlaunch-tr/data data` oluştur; `CARGO_TARGET_DIR` paylaşma.
- Her subagent YALNIZ kendi yeni `crates/openlaunch-core/src/<modul>.rs` dosyasını yazar ve `crates/openlaunch-core/src/lib.rs` içine tek satırlık `pub mod <modul>;` ekler. `main.rs`, `brands.rs`, `dtc_resolver.rs`, `oem_*.rs`, `PLAN.md`, `VEHICLE_COVERAGE.md` dosyalarına subagent'lar DOKUNMAZ.
- Ağ indirmesi yapma; `.sqlite`/`.db` binary parse etme (JSON/CSV/TXT kullan); `std-only` Rust koru; `gon7187/techstream/docs/native-operations.json` ve `q8-flexray-dumps/*.logicdata` atla; `erdesigns-delphi-obd` içindeki `"verified": false` bilgisini dürüstçe koru; `data/` altındaki gerçek dosyalarla unit test ve simülatör smoke testleri yaz.

Entegrasyon (seri, ana ajan):
1. 7 dalı `main`'e merge et (`lib.rs` satırlarını koruyarak).
2. `crates/openlaunch-cli/src/main.rs` içine plandaki CLI alt komutlarını ekle ve gerekiyorsa `dtc_resolver.rs` fallback zincirine düşük öncelikli olarak bağla.
3. Tüm workspace için `cargo test --workspace --offline --locked` yeşil yap; her yeni CLI komutu için en az 1 gerçek `data/` smoke çıktısını doğrula.
4. `PLAN.md` (WP9 günlüğü), `VEHICLE_COVERAGE.md` ve `README.md` güncelle; geçici `wt-wp9-*` worktree'lerini kaldır; commit özetini ve test sayılarını raporla. (Mobil veri kuralı: `push` yapma, kullanıcı isterse yap.)
```

---

## 5. Paralelleştirme Kazancı ve Risk Notları

- **Gerçek paralelleşme:** 7 yeni `.rs` modülü sıfır dosya çakışmasıyla ayrıldığından (sadece `lib.rs`'de 1'er satırlık ekleme), WP8'deki seri `oem_*.rs` düzenlemelerine göre merge çatışması **pratikte sıfırdır**.
- **Risk kontrolü:**
  - `data/` **symlink** zorunludur; unutulursa gerçek-veri testleri atlanır veya hata verir.
  - Aynı anda **3–4** `cargo test` koşusu idealdir; 7'si aynı anda çalıştırılırsa RAM/CPU çekişmesi yüzünden toplam süre uzayabilir (Dalga A = 4 şerit, Dalga B = 3 şerit).
  - Büyük dosyalar (`merged_total_v2.json` 30 MB, `vds-rules.json` 29 MB, `data.json` 19 MB) için testlerde lazy/hedefli okuma veya tek seferlik yükleme kullan; `parse_json` özyineleme/bellek kullanımını `std-only` sınırlarında doğrula.
