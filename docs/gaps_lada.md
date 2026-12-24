# Lada / VAZ Derin Arama + Entegrasyon + Gap Raporu (WP4 Marka #13)

**Tarih:** 2026-12-24 · **Branch/worktree:** `feat/lada` (`/home/kemal/Desktop/wt-lada`) ·
**Kod:** `crates/openlaunch-core/src/oem_lada.rs` (dolduruldu) · **Lokal veri:** `data/lada/`
(gitignored, **8 dosya / 244.272 B ≈ 238,5 KiB**; 20 MB bütçesinin çok altında; en büyük dosya
121.436 B `data/lada/dtc/carlab/vaz-dtc.json`, en büyük tek indirme 45.919 B
`data/lada/carlab/vaz-powertrain.ts`). Hiçbir paylaşılan dosya değiştirilmedi; `git add/commit/branch/push/merge`
yapılmadı, repo klonlanmadı, 100 MB üzeri indirme yapılmadı. `data/ddt4all/.oem-index.cache.json`
yalnız **read-only** okundu (`OemCatalog::load_readonly`; smoke çıktısı: `cache_hit=true`,
`cache_written=false`).

> **Kural:** Bu modülde hiçbir CAN ID / DID / DTC / routine / seed-key uydurulmadı. Katalog yalnız
> metadata taşır (id, marka, model, yıllar, platform, ddt4all proje kodları, Tier). Tüm simülatör
> probları çalışma anında lokal ddt4all ECU JSON dosyalarından okunur; DTC kaynakları lisanslı
> (MIT) dosyalardan alıntıdır ve ledger'da commit-pinlidir.

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Başlangıç durumu |
| :--- | :--- |
| Lada ile ilişkili ddt4all projeleri | **5 proje** (`projects.json` 185 anahtar = `All` + 184 proje = 179 gerçek araç + 5 eğitim/test): `[RF90] - Lada Largus` (`RF90`), `[XGA] - Dacia BM Lada` (`XGA`), `[XGF] - Lada Vesta` (`XGF`), `[XJN] - Lada XJN` (`XJN`), `[XJO] - Lada XJO` (`XJO`) |
| Grup sınıflandırması (`oem.rs`) | `OemGroup::Lada` = **4** (`RF90`, `XGF`, `XJN`, `XJO`); `XGA` adı "Dacia ..." ile başladığı için `classify_project` tarafından **`OemGroup::Dacia`** sayılır. `oem_renault.rs` statik kataloğunda da `dacia-bm-lada` (Tier B, `XGA`) olarak zaten kayıtlıdır (paylaşılan dosya; dokunulmadı). `projects.json` içinde `lada/vaz/vesta/largus/xray/niva/granta` taraması yalnız bu 5 anahtarı buldu; `db.json` dosya adı/`ecuname` alanlarında aynı terimler için **0 ek eşleşme** var |
| Bağlantı (manifest/ECU JSON) | **5/5 proje bağlı** (`manifest_present=true`, `manifest_entries=5673`, `ecus=5673`); proje başına bağlı dosya: `RF90` **2**, `XGA` **115**, `XGF` **13**, `XJN` **79**, `XJO` **90** → toplam **299 atama**, **208 tekil** ECU JSON dosyası |
| Bağlı dosya kesişimleri | `XGA ∩ XGF` = **13** (Vesta'nın tüm dosyaları XGA manifestinde de var); `XJN ∩ XJO` = **75**; `CAN_500_kbds.json` **5/5** projede; `500_kbps_CAN2.json` **3/5** projede (`RF90`, `XGA`, `XGF`); diğer ikili kesişimler 1–2 dosya (yalnız ağ dosyaları) |
| Proje içerikleri | `RF90`: yalnız `500_kbps_CAN2.json` + `CAN_500_kbds.json` (ikisi de 0 istek / 0 DID / 0 routine); `XGF`: 13 dosya (BCM `T4_VS_*`, `EMS312X_*` vb.); `XGA`: 115 dosya (Dacia/Renault B0 platformu: `BCM_T4_VS_*`, `T4_VS_*`, `EMS312X_*`, `A-IVI_*`, `ABSESC_*`, `ClimBoxGen2_*`, `ULC_*` vb.); `XJN`: 79 dosya (`C1A_*` BCM/CGW, `4WD_C1Axx_*`, `CEPS_NSK_C1ALS_*` vb.); `XJO`: 90 dosya (aynı C1A ailesi + ek dosyalar) |
| CAN / DoIP slotları | Proje `snat` toplamı: `RF90` 143, `XGA` 143, `XGF` 143, `XJN` 143, `XJO` 141; **DoIP 0** (5 projenin tümünde `DoIP={}`) |
| Eksik model ECU JSON / ODX / PDX | Vesta dışındaki tüm modeller (Granta, Niva Legend/4x4, XRAY, Kalina, Priora, 4x4 Urban, Largus Cross, Samara, e-Largus, e-Niva, Aura/Azimut, Iskra, Granta FL, Niva Travel) için **0** ECU JSON / ODX / PDX; `RF90` yalnız 2 ağ dosyası (istek yok); Vesta yalnız `XGF` 13 dosyası |
| opendbc / Caruspex / OBDb | opendbc'te 120 `.dbc` içinde **0 Lada/VAZ**; Caruspex `data/ecus` + `data/pids` + `data/dtc` içinde **0 Lada/VAZ**; OBDb org'unda **954 repo** tarandı, **0 Lada/VAZ** reposu |
| Automotive-9 | **YOK** — `data/automotive9/` 10 dosya / 31.272 ham → **31.268 normalize kod** (AlfaRomeo 29, BMW 4.781, Chrysler 665, Fiat 246, Ford 3.315, GM 5.325, Honda 367, Mitsubishi 3.998, Nissan 3.409, Volkswagen 9.137); `brand_manufacturers("lada")` ve `brand_manufacturers("vaz")` **boş** |
| OBDex genel DTC | **9.533** marka bağımsız genel kayıt; Lada/VAZ'a özel sözlük değil |
| Rehberli fonksiyon / actuation | **21 guided + 10 actuation** jenerik simülatör yolu; Lada'ya özel çıkarılmış rutin/actuator yok; `actuation.rs` `ALL_BRANDS` listesinde `lada` yok (ddt4all rutinleri `--ecu-file` ile simülatörde çalışır) |
| Seed-key | `seedkey.rs` 16 algoritma (`sim`, `esp9212`, `esp-level1`, `array-reverse`, `rbtm`, `hu45`, `xor`, `vgs`, `daimler-standard`, `honda`, `hyundai-simk`, `marquardt`, `powertrain-bosch-conti-1`, `powertrain`, `psa`, `vw-sa2`); **VAZ / Lada / Itelma algoritması yok** |
| Statik marka paketi / VIN / resolver | `brands.rs` içinde `lada` profili yok; `vin.rs` WMI tablosunda Lada WMI `XTA` yok (parhipov profilinde `XTA` belgeli); `dtc_resolver.rs` içinde `lada` aile eşlemesi yok |
| Harici kaynak külliyatı | Başlangıçta `data/lada/` yoktu (0 dosya) |

### 1.2 Bu iş paketiyle gelenler

- `crates/openlaunch-core/src/oem_lada.rs` (2.248 satır):
  - `LadaTier`, `LadaModel`, `LADA_MODELS`: **19 model ailesi = 10 Tier A + 9 Tier B**, tek marka `lada`.
    Tüm 5 gerçek Lada ile ilişkili ddt4all kodu (`RF90`, `XGA`, `XGF`, `XJN`, `XJO`) **tam olarak
    birer kez** sahiplenildi; lokal ddt4all projesi olmayan aileler boş `project_codes` ile dürüstçe
    boş bırakıldı.
  - `tier_a_models`, `tier_b_models`, `models_by_brand`, `model_by_id`, `model_for_query`
    (id veya ddt4all kodu, büyük/küçük harf duyarsız, trim).
  - `LadaCoverage` + `model_coverage` (katalog sırasında tekil bağlı dosya sayımı, CAN/DoIP toplamı,
    `missing_codes` yalnız boş değilse JSON'a eklenir; `to_json`).
  - `SimCheck`, `ModelVerification`, `verify_model`, `verify_tier_a`: `ImportedTransport` + `UdsClient`
    simülasyonunda live `0x22` (yanıt `0x62`, ≥1 decode item) ve routine `0x31` `Start` (yanıt `0x71`)
    probu; `max_probe_files.max(1)` dosya sınırı; katalog sırası; ilk bulunanlar alınır, ikisi de
    bulununca durulur; hata mesajları kısa ve nedensel; `did`/`routine_id` JSON'da `"0x%04X"` veya `null`.
  - `LadaSources`, `scan_lada_dir`: `data/lada/` ağacında DBC / Caruspex / OBDb / DTC JSON / diğer
    dosya sayımı (eksik veya dosya yolu → `Error::Io`; deterministik sıralı gezinme).
  - `lada_report_json`: deterministik rapor (`models_total`, `tier_a_total`, `tier_b_total`,
    `linked_models`, `verified_models`, `brands` [brand/models/tier_a/tier_b/linked/verified],
    `models` [coverage + verification], opsiyonel `sources`).
  - `lada_dtc_lookup`: `lada`, `vaz` marka zincirleri üzerinden `brand_manufacturers` →
    `Auto9Db::lookup_named` (dedupe, sıra korumalı); bugün eşleme/sözlük olmadığı için boş,
    eşleme eklendiğinde kod değişmeden çalışır.
  - **Simülatör güvenlik önlemi:** paylaşılan `ddt4all_ecu.rs::synth_field`, 8 bayttan uzun ve
    `bytesascii` olmayan alanlarda `u64` shift overflow (panic) üretir. Paylaşılan motor dosyası
    değiştirilemediği için `oem_lada.rs` içinde Mercedes'teki ile aynı `request_sim_safe` ön kontrolü
    eklendi: received item'ları güvenli olmayan (`bytes_ascii=false && bytescount>8`) istekler prob
    hedefi olarak atlanır (çökme yok, sahte yanıt yok); bir sonraki güvenli istek/dosya denenir.
    `bytesascii=true` uzun alanlar (VIN vb.) güvenli sayılır ve testle doğrulanır.
  - 8 test: 7 sentetik fixture testi + 1 opsiyonel gerçek veri smoke testi (veri yoksa erken döner).
- `docs/gaps_lada.md`: bu rapor.
- Seçmeli indirilen kaynaklar (ledger §2): parhipov/OBDScanner Lada araç profili (MIT) ve
  weissvv/CarLab VAZ/LADA DTC sözlükleri (MIT, 500 tekil kod) → `data/lada/` (8 dosya / 244.272 B).

### 1.3 `LADA_MODELS` katalogu (19 model ailesi = 10 Tier A + 9 Tier B)

Yıllar PLAN §10.3/§11 hedef penceresine ve MIT lisanslı parhipov Lada profilindeki model yılı
listesine göre geniş tutulmuştur; platform adları yalnız açıklayıcıdır. Hiçbir CAN ID/DID/DTC/rutin
katalogda gömülü değildir. `project_codes` yalnız lokal `projects.json` anahtarlarından kanıtlanmış
eşleşmeleri taşır.

| # | id | Marka | Model | Yıllar | Platform (açıklayıcı) | ddt4all kodları | Tier |
| ---: | :--- | :--- | :--- | :--- | :--- | :--- | :---: |
| 1 | `lada-vesta` | lada | Vesta | 2015-2025 | Lada B/C (2180, incl. SW/Cross) | `XGF` | A |
| 2 | `lada-granta` | lada | Granta | 2011-2025 | Lada B/C (2190) | — | A |
| 3 | `lada-largus` | lada | Largus | 2012-2025 | B0 / R90-F90 | `RF90` | A |
| 4 | `lada-niva-legend` | lada | Niva Legend / 4x4 | 2006-2025 | VAZ-2121 / 21214 | — | A |
| 5 | `lada-xray` | lada | XRAY | 2016-2022 | Lada B (GAB, incl. Cross) | — | A |
| 6 | `lada-kalina` | lada | Kalina | 2004-2018 | Lada B (1117/1118/1119, 2192/2194) | — | A |
| 7 | `lada-priora` | lada | Priora | 2007-2018 | Lada B (2170) | — | A |
| 8 | `lada-4x4-urban` | lada | 4x4 Urban | 2014-2020 | VAZ-2121 Urban | — | A |
| 9 | `lada-largus-cross` | lada | Largus Cross | 2015-2025 | B0 Cross (R90/F90) | — | A |
| 10 | `lada-samara` | lada | Samara / Samara 2 | 1987-2013 | VAZ-2108/2109/2113/2114/2115 | — | A |
| 11 | `lada-e-largus` | lada | e-Largus (EV) | 2023-2025 | B0 EV (R90/F90) | — | B |
| 12 | `lada-e-niva` | lada | e-Niva (EV) | 2023-2025 | 4x4 EV | — | B |
| 13 | `lada-aura-azimut` | lada | Aura / Azimut | 2024-2025 | Vesta tabanli | — | B |
| 14 | `lada-iskra` | lada | Iskra (planlanan) | 2024-2025 | Lada B/C (planlanan) | — | B |
| 15 | `lada-xjn` | lada | Lada XJN | Bilinmiyor | XJN (C1A ECU dosyalari) | `XJN` | B |
| 16 | `lada-xjo` | lada | Lada XJO | Bilinmiyor | XJO (C1A ECU dosyalari) | `XJO` | B |
| 17 | `lada-bm-lada-xga` | lada | Lada / Dacia BM Lada | Bilinmiyor | XGA (B0 / Dacia-Lada) | `XGA` | B |
| 18 | `lada-granta-fl` | lada | Granta FL | 2018-2025 | Lada B/C (2190 FL) | — | B |
| 19 | `lada-niva-travel` | lada | Niva Travel | 2021-2025 | VAZ-2123 | — | B |

**Kod eşleme kanıtı (uydurma yok):**
- `XGF` → `lada-vesta`: proje adı `[XGF] - Lada Vesta`; 13 bağlı dosya BCM `T4_VS` / `EMS312X` ailesi.
- `RF90` → `lada-largus`: proje adı `[RF90] - Lada Largus`; yalnız 2 CAN ağ dosyası, istek yok.
- `XGA` → `lada-bm-lada-xga` (**Tier B**): proje adı `[XGA] - Dacia BM Lada`; 115 dosya Dacia/Renault
  B0 platformu (`T4_VS_BCM_*`, `EMS312X_*`, `A-IVI_*`, `DP0_*`, `X52/X92` ikiz dosyaları) ve
  Vesta'nın 13 dosyasını da paylaşıyor. Üretim modeli kesin olmadığı ve `oem_renault` kataloğuyla
  (`dacia-bm-lada`) örtüştüğü için bilinçli olarak Tier B'de ayrı girdi.
- `XJN` / `XJO` → `lada-xjn` / `lada-xjo` (**Tier B**): proje adları yalnız kod adı ("Lada XJN",
  "Lada XJO"); dosyalar `C1A_*` platform ECU seti. Proje adı veya dosya adlarında XRAY / X-Cross 5
  gibi bir üretim modeli kanıtı yok → model metni "Lada XJN"/"Lada XJO", yıllar `Bilinmiyor`.

### 1.4 Başlangıçta mevcut repo yetenekleri (Lada / VAZ ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| ddt4all proje/ECU motoru | `oem.rs`, `ddt4all_ecu.rs` | 5 Lada ile ilişkili proje (`OemGroup::Lada` 4 + `XGA` Dacia); 208 tekil bağlı ECU JSON; `ImportedTransport` + `UdsClient` simülatörü |
| Statik marka paketi | `brands.rs` | `lada` profili **yok** |
| VIN / WMI | `vin.rs` | Lada `XTA` WMI eşlemesi **yok** (kaynak profilde belgeli) |
| Seed-key | `seedkey.rs` | 16 algoritma; VAZ/Lada/Itelma **yok** |
| DTC çözümleme | `automotive9.rs`, `dtc_resolver.rs`, `obdex.rs` | Automotive-9'da Lada/VAZ dosyası/eşlemesi yok; resolver `lada` ailesi yok; OBDex 9.533 genel kayıt |
| ODX/PDX, DBC, OBDb parser'ları | `odx.rs`, `dbc.rs`, `obdb.rs` | Parser'lar hazır; lokal Lada ODX/PDX/DBC/OBDb **yok** |
| Rehberli fonksiyon / actuation | `functions.rs`, `actuation.rs` | 21 guided + 10 actuation jenerik sim yolu; Lada'ya özel çıkarım yok; actuation `ALL_BRANDS` içinde `lada` yok |

---

## 2. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / gerçek sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com` URL'leriyle yapıldı; repo
klonlanmadı, 100 MB üzeri indirme yok, en büyük tek dosya 45.919 B. `data/lada/` toplamı
**8 dosya / 244.272 B ≈ 238,5 KiB**.

### 2.1 İndirilen / türetilen dosyalar

| Kaynak URL | Commit | Lisans | Boyut / dosya | Lokal `data/lada/` yolu | Tarayıcı sınıfı |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `https://raw.githubusercontent.com/parhipov/OBDScanner/af1ca44704281e1ff3e2ed84cb55bd92dd9bb996/core/data/cars/lada.json` | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | 20.491 B · 1 dosya (Lada araç profili: WMI `XTA`, model listesi, modül adresleri, 1 CAN PID komutu) | `data/lada/dtc/parhipov/lada.json` | `dtc_files` |
| `https://raw.githubusercontent.com/parhipov/OBDScanner/af1ca44704281e1ff3e2ed84cb55bd92dd9bb996/LICENSE` | aynı | MIT | 1.071 B · 1 dosya | `data/lada/dtc/parhipov/LICENSE` | `other_files` |
| `https://raw.githubusercontent.com/weissvv/CarLab/68b0f5b17137300eb0c47aa8553bbe9c30461df2/LICENSE` | `68b0f5b17137300eb0c47aa8553bbe9c30461df2` | MIT | 1.064 B | `data/lada/carlab/LICENSE` | `other_files` |
| `.../68b0f5b.../README.md` | aynı | MIT | 10.538 B | `data/lada/carlab/README.md` | `other_files` |
| `.../68b0f5b.../src/core/dtc-catalog/vaz-powertrain.ts` | aynı | MIT | 45.919 B | `data/lada/carlab/vaz-powertrain.ts` | `other_files` |
| `.../68b0f5b.../src/core/dtc-catalog/vaz-body-chassis.ts` | aynı | MIT | 40.830 B | `data/lada/carlab/vaz-body-chassis.ts` | `other_files` |
| Türetme: yukarıdaki iki TS dosyasından **VAZ/LADA** sözlükleri (GAZ/UAZ/ZAZ hariç; 10 sözlük: 8 birincil + 2 kompozit; 545 birincil / 971 toplam kayıt, **500 tekil kod**) | aynı | MIT | 121.436 B | `data/lada/dtc/carlab/vaz-dtc.json` | `dtc_files` |
| Bu raporun kaynak notu | — | — | 2.923 B | `data/lada/SOURCES.md` | `other_files` |

**Gerçek tarama çıktısı (`scan_lada_dir`, smoke):**
```json
{"root":"../../data/lada","dbc_files":0,"dbc_messages":0,"dbc_signals":0,"caruspex_files":0,"obdb_repos":0,"obdb_commands":0,"obdb_signals":0,"dtc_files":2,"other_files":6}
```
(`dtc_files=2`: `parhipov/lada.json` + `carlab/vaz-dtc.json`; `other_files=6`: 2 LICENSE + CarLab
README + 2 `.ts` + `SOURCES.md`.) `data/lada/` içinde `.dbc`, `caruspex/`, `obdb/` klasörü yoktur.

### 2.2 İncelenen, Lada dosyası bulunmayan kaynaklar (0 indirme)

| Kaynak URL | Commit / tarih | Lisans | Boyut / kapsam | Sonuç |
| :--- | :--- | :--- | :--- | :--- |
| `https://github.com/commaai/opendbc` | `dfc2b59919384371df3ae7fcd931f86515ea9c77` | MIT | tree 514 girdi, 120 `.dbc` | **0 Lada/VAZ DBC** |
| `https://github.com/SenseiIssei/Caruspex` | `2f28b1a41973f5711304e7f7663133d4e21007d7` | MIT | tree 5.179 girdi; `data/ecus` 35 üretici CSV, `data/pids` 36 CSV, `data/dtc` 1 dosya (`uncertain.md`) | **0 Lada/VAZ** dosyası (ecu/pid/dtc) |
| `https://github.com/OBDb` (org) | 2026-12-24 canlı liste | CC BY-SA 4.0 | **954 repo** (10 sayfa × 100) | **0 Lada/VAZ** reposu (yalnız `Kia-Carnival` alt-dizgi yanlış eşleşmesi) |
| `https://github.com/kierandrewett/obd` | `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | `dtc_codes/` 37 marka + `_generic.json` | **0 Lada** |
| `https://github.com/Libre-Diagnosctic/libre-automotive-diagnostic` | `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | tree 242 girdi; `assets/manufacturer_specific_dtc/` 10 marka | **0 Lada** |
| `https://github.com/dalathegreat/Battery-Emulator` | `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | tree 678 girdi | **0 Lada / e-Largus / e-Niva** dosyası |
| `https://github.com/HaulLogic/obd2-core` | `8470fdc625f94b503b8db6d989bd89df8ca91c49` | Apache-2.0 / MIT | tree 168 girdi | **0 Lada** (jenerik OBD-II/DTC kodu) |
| `https://github.com/apvargin-hash/largus-2025-diagnostics` | 2026-12-24 tree incelemesi | **lisans yok** | 5 dosya (~25 KB: `README.md` 8.671 B, `bcm_signals.json` 10.070 B, `evidence_examples.json` 5.841 B, `CHANGELOG.md` 806 B, `CONTRIBUTING.md` 2.275 B) | LADA Largus 2025 ITELMA BCM 8450093278 + gösterge 8450093283 SW020 read-only UDS gözlemleri; lisanssız → **kopyalanmadı**, 2. tur notu |

### 2.3 Topluluk araması (GitHub repository search, 2026-12-24)

Sorgular: `lada+obd`, `lada+diagnostic`, `lada+dtc`, `lada+can`, `lada+vesta`, `lada+granta`,
`lada+niva`, `lada+torque`, `lada+elm327`, `vaz+obd`, `lada+ecu`, `lada+pid`, `vaz+diagnostic`,
`lada+uds`, `lada+canbus`, `lada+eeprom`, `lada+obd2` (son sorgu `ваз+диагностика` GitHub API
hatası verdi). Bulunanlar:
- **weissvv/CarLab** (MIT, 2 yıldız) → **kullanıldı**: VAZ/LADA DTC sözlükleri (500 tekil kod) +
  Itelma/Avtel M73 ELM327 diagnostic scanner; `src/core/protocols/obd2.ts` (99 KB) 2. tur için aday.
- **apvargin-hash/largus-2025-diagnostics** (lisanssız) → kopyalanmadı, lisans/izin gerekli.
- İlgisiz / lisanssız: `TpuPyku/VestaHome` (Vesta multimedya arayüzü), `TpuPyku/VestaCore`
  (GPL-3.0 WinCE head-unit), `artinw86-eng/ladafw` (Granta/Kalina 2 gösterge FW, lisans yok),
  `milutintech/LADA` (Niva VCU, lisans yok), `weissvv/CarLab` dışında lisanslı Lada PID/DTC reposu
  bulunamadı; `ZiyaMammadov1/Lada-21074-ELM327` (lisans yok), `foreveryoungi/shturman-bk`
  (VAZ 2114 yol bilgisayarı, lisans yok).

---

## 3. Gerçek veri smoke sonuçları (kapsama + doğrulama, probe cap 48)

Komut: `cargo test --offline --locked -p openlaunch-core oem_lada real_data_lada_smoke -- --nocapture`
(`max_probe_files=48`, `OemCatalog::load_readonly`, `cache_hit=true`, `cache_written=false`).

**Katalog:** `manifest_present=true`, `manifest_entries=5673`, `ecus=5673`, `projects_total=185`.
Lada ile ilişkili 5 proje: `RF90` (grup lada, 2 dosya), `XGA` (grup dacia, 115), `XGF` (lada, 13),
`XJN` (lada, 79), `XJO` (lada, 90). **5/5 manifest bağlı**; 299 atama → **208 tekil dosya**.

### 3.1 Kod sahibi 5 model — coverage + verification (gerçek çıktı)

Simülatör live = `0x22` DID okuma (yanıt `0x62`, ≥1 decode item); routine = `0x31` `Start` (yanıt `0x71`).
Dosya/istek/DID/routine değerleri lokal ECU JSON'larından okunmuştur; bu rapor için uydurulmamıştır.
`did` / `routine_id` gerçek smoke çıktısındaki değerlerdir (routine `0x0000` bazı ECU JSON'larında
`SentBytes` içinde `00 00` olmasından gelir).

| Model (`id`) | Tier | Kod | linked_projects | linked_files | CAN / DoIP | probes | live dosya · istek · DID (items, len) | routine dosya · istek · ID (len) | ok | error |
| :--- | :---: | :--- | ---: | ---: | ---: | ---: | :--- | :--- | :---: | :--- |
| `lada-vesta` | A | `XGF` | 1 | 13 | 143 / 0 | 2 | `BCM_T4_VS_DDT_29_modified_20180802T092420.json` · `DataRead.ABSOLUTETIME` · **0x8005** (1, 7) | `BCM_T4_VS_DDT_29_modified_20180802T092420.json` · `SR_ENTER_CCP_UP_MODE` · **0x0000** (5) | ✅ | — |
| `lada-largus` | A | `RF90` | 1 | 2 | 143 / 0 | 2 | none (`500_kbps_CAN2.json`, `CAN_500_kbds.json` yalnız ağ dosyası) | none | ❌ | `no live 0x22 or routine 0x31 response verified in 2 probed file(s) of 2 linked` |
| `lada-bm-lada-xga` | B | `XGA` | 1 | 115 | 143 / 0 | 2 | `A-IVI_v1.3_20171018T112226.json` · `DataRead.BT_HW_identifier` · **0x7001** (1, 6) | `A-IVI_v1.3_20171018T112226.json` · `Routinecontrol.BluetoothRSSI` · **0x8001** (14) | ✅ | — |
| `lada-xjn` | B | `XJN` | 1 | 79 | 143 / 0 | 1 | `4WD_C1Axx_SW1.5_V1.0_20220323T155646.json` · `DataRead.BootVersion` · **0xF180** (2, 35) | `4WD_C1Axx_SW1.5_V1.0_20220323T155646.json` · `RoutineControl.Start` · **0x0000** (5) | ✅ | — |
| `lada-xjo` | B | `XJO` | 1 | 90 | 141 / 0 | 1 | `BCM_C1A_B2_DDT_76_4_V2_20210503T183245.json` · `DataRead.ABS_CARD_MAJOR_W_POLLING_TM_TP` · **0x20CB** (1, 5) | `BCM_C1A_B2_DDT_76_4_V2_20210503T183245.json` · `RoutineControl.AUTHORISE_ECM_PAIRING_AFTER_SALES` · **0x021E** (6) | ✅ | — |

**Özet (gerçek smoke):**
- `models_total=19`, `tier_a_total=10`, `tier_b_total=9`
- `linked_models=5`, `verified_models=4` (Vesta, BM Lada XGA, XJN, XJO); **Largus `RF90` bağlı ama doğrulanamıyor** (yalnız 2 ağ dosyası, istek yok — sahte verified yazılmadı)
- `verify_tier_a`: 10 model, `linked=2` (`lada-vesta`, `lada-largus`), `verified=1` (Vesta)
- `RF90` 2 dosya, `XGA` 115 dosya (Vesta'nın 13 dosyasını içerir), `XJN` 79, `XJO` 90 (75 dosya ortak)

### 3.2 ddt4all kodu olmayan 14 model (gap — linked_files=0, missing_codes boş)

| Tier | Modeller | Durum |
| :---: | :--- | :--- |
| A | `lada-granta`, `lada-niva-legend`, `lada-xray`, `lada-kalina`, `lada-priora`, `lada-4x4-urban`, `lada-largus-cross`, `lada-samara` | Lokal ddt4all projesi yok; `linked_projects=0`, `linked_files=0`, `verify_model` → `no linked ECU files for model` |
| B | `lada-e-largus`, `lada-e-niva`, `lada-aura-azimut`, `lada-iskra`, `lada-granta-fl`, `lada-niva-travel` | Lokal ddt4all projesi yok; aynı şekilde boş kapsama |

---

## 4. DTC lookup kanıtı

- `lada_dtc_lookup(auto9, code)` marka zinciri: `["lada", "vaz"]` → `automotive9::brand_manufacturers`
  → `Auto9Db::lookup_named`, sonuç `(manufacturer, description)` çiftleri dedupe edilir.
- **Bugün:** `brand_manufacturers("lada") == []`, `brand_manufacturers("vaz") == []`; `data/automotive9/`
  10 dosya (31.272 ham → 31.268 normalize kod) içinde Lada/VAZ sözlüğü **yok**. Bu yüzden
  `lada_dtc_lookup(&db, code)` her kod için **boş** döner (test bunu doğrular; "Lada", "VAZ", "BMW",
  "GM" fixture sözlükleriyle bugün boş, BMW/GM asla sızmaz; ileride eşleme eklenirse beklenen
  sonuç branch'i otomatik doğrular).
- **Lokal DTC külliyatı (kod içine bağlanmadı, paylaşılan `automotive9.rs` kapsam dışı):**
  `data/lada/dtc/carlab/vaz-dtc.json` → weissvv/CarLab (MIT) VAZ/LADA sözlükleri: 10 sözlük
  (M73 108, VAZ_ENGINE_EXTRA 156, VAZ_POWERTRAIN kompozit 264, VAZ_ABS 79, VAZ_EPS 57, VAZ_SRS 47,
  VAZ_BCM 47, VAZ_CLIMATE 30, VAZ_AMT 21, VAZ_BODY kompozit 162) → **500 tekil kod** (971 toplam
  kayıt; GAZ/UAZ/ZAZ sözlüğü hariç tutuldu). Bu dosya lisanslı ve commit-pinli; 2. turda
  `data/automotive9/`'e Lada/VAZ sözlüğü eklemek veya resolver'ı bu kaynağa bağlamak ana ajanın
  yapacağı küçük bir entegrasyondur.
- `data/lada/dtc/parhipov/lada.json` bir DTC sözlüğü değil, araç profilidir (WMI `XTA`, model listesi,
  modül adresleri, 1 CAN PID komutu); DTC lookup'ta kullanılmaz. `OBDex` 9.533 kaydı marka
  bağımsız genel sözlüktür, Lada/VAZ OEM kodu değildir.

---

## 5. Gap listesi

### 5.1 İçerik / veri eksikleri
1. **ECU JSON / XML eksikleri (BLOCKED-USER-SEARCH):** Granta (2011-2025), Niva Legend / 4x4
   (2006-2025), XRAY (2016-2022), Kalina (2004-2018), Priora (2007-2018), 4x4 Urban, Largus Cross,
   Samara, e-Largus, e-Niva, Aura/Azimut, Iskra, Granta FL, Niva Travel için ddt4all uyumlu tek bir
   ECU dosyası bile yok. Vesta yalnız `XGF` 13 dosyası ile (BCM `T4_VS`, `EMS312X`); tam model/yıl
   kapsaması (2015-2025, SW/Cross) yok. Largus `RF90` yalnız 2 CAN ağ dosyası (0 istek) — gerçek
   Largus BCM/EMS ECU JSON'ları (ör. ITELMA BCM) yok.
2. **XGA / XJN / XJO belirsizliği:** `XGA` "Dacia BM Lada" 115 dosya ile Dacia B0 platformu ve
   Vesta dosyalarının 13'ünü paylaşıyor; `XJN`/`XJO` 79/90 dosya C1A platformu (75 dosya ortak)
   ancak proje adları üretim modeli vermiyor (XRAY / X-Cross 5 / Vesta NG eşleşmesi kanıtlanmadı).
   Bu 3 kod bilinçli olarak Tier B ve model metinleri kod adıyla bırakıldı.
3. **ODX / PDX:** Lada için 0 ODX/PDX; `odx.rs` parser'ı hazır.
4. **DBC / Caruspex / OBDb:** opendbc 120 DBC içinde 0 Lada; Caruspex'te 0 Lada CSV; OBDb 954
   repoda 0 Lada reposu → `scan_lada_dir` gerçek sayıları: `dbc_files=0`, `caruspex_files=0`,
   `obdb_repos=0`, `dtc_files=2`, `other_files=6`.
5. **DTC sözlüğü:** Automotive-9'da Lada/VAZ yok; OBDex genel 9.533; `dtc_resolver.rs` içinde
   `lada` ailesi eşlemesi yok. Lokal MIT CarLab külliyatı (500 tekil kod) JSON olarak mevcut fakat
   `Auto9Db`'ye bağlanmadı (paylaşılan dosya kısıtı).
6. **Seed-key / WMI / marka profili:** `seedkey.rs`'de VAZ/Itelma (M73/M74/M86, Bosch ME17.9.7,
   BCM T4_VS/C1A) algoritması yok; `vin.rs`'de `XTA` WMI yok; `brands.rs`'de `lada` profili yok;
   `actuation.rs` `ALL_BRANDS` içinde `lada` yok; `dtc_resolver.rs` marka ailesi yok.
7. **Paylaşılan motor gap'i — `synth_field`:** `ddt4all_ecu.rs::synth_field`, `bytesascii=false` ve
   `bytescount>8` alanlarda `u64` shift overflow paniği üretir. `oem_lada.rs` içindeki
   `request_sim_safe` bu istekleri atlar; test hem unsafe (96-bit non-ASCII) hem `bytesascii=true`
   (17-byte VIN + 12-byte ASCII routine) senaryolarını kapsar. Kalıcı çözüm paylaşılan motordadır.
8. **Çapraz katalog örtüşmesi:** `oem.rs` `XGA`'yı `OemGroup::Dacia` sayar; `oem_renault.rs`
   kataloğunda `dacia-bm-lada` (`XGA`, Tier B) zaten vardır. `oem_lada.rs` `XGA`'yı görev gereği
   `lada-bm-lada-xga` olarak da sahiplenir. Paylaşılan dosyalar değiştirilmedi; CLI raporlarında
   marka modülleri arasında aynı kodun iki kez görünebileceği not edilmelidir.
9. **Lisanssız topluluk kaynağı:** `apvargin-hash/largus-2025-diagnostics` (Largus 2025 ITELMA BCM
   8450093278 + gösterge 8450093283 SW020 UDS gözlemleri) lisanssız olduğu için kullanılmadı;
   yazarından izin/lisans gerekir.

### 5.2 Donanım
10. **BLOCKED-HARDWARE:** Gerçek Lada aracı / VCI yok; tüm doğrulama `ImportedTransport` +
    `UdsClient` simülasyonudur. Gerçek araçta read-only doğrulama (Vesta XGF `T4_VS` BCM +
    `EMS312X`, XJN `4WD_C1Axx`, XJO `BCM_C1A`, XGA `A-IVI`) yapılmadı — gerçek araç doğrulaması
    **0/5**.

### 5.3 2. tur arama notları
- CarLab içindeki `src/core/protocols/obd2.ts` (99 KB), `src/core/dtc-catalog/obd2-base.ts` ve
  `src/features/dtc/` Itelma M73 PID/protokol tabloları için ikinci turda incelenebilir (MIT).
- `apvargin-hash/largus-2025-diagnostics` lisans eklenirse veya yazar izin verirse Largus 2025
  BCM/gösterge sinyalleri (10 KB `bcm_signals.json`) değerli aday.
- OBDb org (954 repo) periyodik taranmalı; yeni Lada reposu açılırsa `signalsets/v3/default.json`
  + `generations.yaml` + `LICENSE` indirilip `data/lada/obdb/<Repo>/` altına konabilir
  (`scan_lada_dir` `obdb_repos` sayar).
- GitHub code search ile "C1A_XJN", "XGF Lada", "T4_VS_BCM Lada", "8450093278", "Itelma M74 DTC",
  "XTA VIN Lada" aranabilir; kapalı Diag/ultra/Autocom/Lada Diag binary'leri kullanılmamalıdır.
- Resmi AvtoVAZ servis dokümanları / TИ 3100.25100 gibi kaynaklar telif riski nedeniyle doğrudan
  kopyalanmamalı; lisanslı/yeniden dağıtılabilir kaynak tercih edilmelidir.
- `oem_renault.rs` ile `XGA` örtüşmesi nedeniyle ileride ortak "Dacia BM Lada" eşlemesi ana ajan
  tarafından tek yerde tutulabilir (paylaşılan dosyalar bu iş paketinde değiştirilmedi).

---

## 6. Kullanıcı deep-search prompt'u (PLAN §10.7 şablonu)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı) döndür.

Marka grubu: Lada / VAZ (AvtoVAZ)
Öncelikli modeller: Lada Vesta (2015-2025), Granta (2011-2025), Largus (2012-2025),
Niva Legend / 4x4 (2006-2025), XRAY (2016-2022), Kalina (2004-2018), Priora
(2007-2018), 4x4 Urban, Largus Cross; Tier B: e-Largus, e-Niva, Aura / Azimut,
Iskra, Granta FL, Niva Travel; ddt4all kod adları XJN, XJO, XGA (Dacia BM Lada).
Elimizde olanlar: data/ddt4all/ 5 Lada ile ilişkili proje (RF90 2 ağ dosyası,
XGA 115, XGF 13, XJN 79, XJO 90; 208 tekil ECU JSON; simülatörde 4/5 doğrulandı;
XGF Vesta BCM T4_VS + EMS312X, XJN 4WD C1A, XJO BCM C1A, XGA A-IVI);
data/lada/ (parhipov OBDScanner lada.json araç profili + weissvv/CarLab MIT
VAZ/LADA DTC sözlükleri: 500 tekil kod); crates/openlaunch-core/src/oem_lada.rs
(19 model, 10 Tier A + 9 Tier B).
Aranan eksikler: (1) ddt4all uyumlu Lada ECU JSON/XML dosyaları (özellikle Granta,
Niva Legend, XRAY, Kalina, Priora, Largus RF90 gerçek BCM/EMS, Vesta tam yıl
kapsaması, C1A/XJN/XJO üretim model eşleşmesi); (2) ODX/PDX; (3) Lada DBC;
(4) OBD PID/DTC sözlükleri (Itelma M73/M74/M86, Bosch ME17.9.7, BCM T4_VS/C1A);
(5) seed-key (0x27) ve routine (0x31) / actuator (0x2F) tanımları; (6) Lada WMI
XTA VIN eşlemesi; (7) lisanslı topluluk PID listeleri.
Aranacak kaynak türleri: GitHub/GitLab repoları, ddt4all ECU JSON/XML, ODX/PDX,
DBC, OBD PID CSV/JSON, DTC sözlükleri, servis dokümanları/parça numaraları,
forum/arşiv linkleri, seed-key/routine/actuator tanımları (lisans bilgisiyle).
Arama ipuçları: "Lada Vesta BCM T4_VS DDT", "EMS312X Lada Vesta",
"Lada Largus RF90 ECU json", "ITELMA 8450093278 Largus", "BCM 8450093283",
"C1A BCM Lada XJN XJO", "Lada XRAY ECU diagnostics", "Lada Granta M74 CAN",
"Lada Niva Travel 2123 ABS", "ВАЗ M74 DTC", "XTA VIN Lada".
Beklenen çıktı formatı: kaynak URL + lisans + dosya türü + ilgili model/ECU +
bulunan dosyaların listesi; bulunamayanlar için "bulunamadı" notu.
```

---

## 7. Test kanıtı

**Komutlar ve sonuçlar (worktree `/home/kemal/Desktop/wt-lada`, `PATH="$HOME/.cargo/bin:$PATH"`):**

| Komut | Sonuç |
| :--- | :--- |
| `cargo test --offline --locked -p openlaunch-core oem_lada -- --nocapture` | **8 passed; 0 failed; 0 ignored** (319 filtered out), ~3,55 s; `real_data_lada_smoke` `--nocapture` çıktısı §3'teki sayıları verdi |
| `cargo test --workspace --offline --locked` | **openlaunch-core: 327 passed; openlaunch-cli: 38 passed** (+ 3 yardımcı bin 0 test, doc-tests 0); **0 failed** |

**Test listesi (`crates/openlaunch-core/src/oem_lada.rs`, 8 test):**
1. `static_catalog_invariants` — 19 model (10 A + 9 B), tekil lowercase-kebab `lada-` id'ler, marka yalnız `lada`, 5 gerçek kod (`RF90`, `XGA`, `XGF`, `XJN`, `XJO`) tam birer kez; `XGF→Vesta`, `RF90→Largus`, `XGA/XJN/XJO` Tier B; projesiz ailelerde boş `project_codes`.
2. `lookup_helpers_and_tier_filters` — `model_by_id`, `model_for_query` (id/kod, büyük-küçük harf, trim), `models_by_brand`, Tier filtreleri, `as_str`.
3. `synthetic_coverage_verification_and_report` — 3 projeli (`XGF`, `XGA` DoIP'li, `XJN`) + `db.json` manifestli sentetik fixture; coverage (linked_projects/files, can/doip, `missing_codes` yalnız doluysa), `verify_model` live+routine (Vesta tek dosya; BM Lada iki dosyada çapraz, `7E1` send id; cap 1 kısmi hata; XJN live-only hata; XJO/Granta eksik dosya hata), `verify_tier_a`, deterministik rapor şekli + opsiyonel `sources`.
4. `probe_cap_and_partial_failure` — boş ilk dosya + iyi dosya ile cap 1/2; routine-only dosya → yalnız routine kabul + `no live 0x22`; bozuk JSON `skipped_files`'a düşer, linked/probed sayılmaz.
5. `large_non_ascii_fields_are_skipped_without_panicking` — 96-bit non-ASCII live+routine istekleri panik olmadan atlanır; unsafe + güvenli dosya sırasıyla `ok`; `bytesascii=true` 17-byte VIN + 12-byte ASCII routine güvenli sayılır ve `did=0xF190` / `routine_id=0x0204` ile `ok`.
6. `scan_lada_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files` — sentetik ağaçta tam sayılar (`dbc_files=3`, `dbc_messages=4`, `dbc_signals=8`, `caruspex_files=2`, `obdb_repos=3`, `obdb_commands=3`, `obdb_signals=4`, `dtc_files=2`, `other_files=8`), `to_json` 10 alan, boş dizin sıfırları, eksik/dosya yolu → `Error::Io`.
7. `lada_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers` — `Lada`/`VAZ` fixture sözlükleri; bugün `brand_manufacturers("lada"|"vaz")` boş olduğu için sonuç boş; BMW/GM sızmaz; ileride eşleme eklenirse beklenen sonuç branch'i; bugünkü eşleme durumu assert edilir.
8. `real_data_lada_smoke` — `data/ddt4all/projects.json` yoksa erken döner; varsa `OemCatalog::load_readonly` (cache yazmaz), 5 Lada ile ilişkili proje + 5/5 manifest bağlı, 208 tekil dosya, kod sahibi modellerin kapsaması, tüm 19 modelde projesizlerin sıfır kapsaması, `verify_model(..., 48)` ve `verify_tier_a(..., 48)`, rapor sayıları (`19/10/9`, linked 5, verified 4), `data/lada` varsa `scan_lada_dir` gerçek sayıları (`dbc=0`, `dtc=2`, `other=6`) ve `sources` alanı.

**Değişen / eklenen dosyalar (yalnız sahiplenilen alanlar):**
- `crates/openlaunch-core/src/oem_lada.rs` (dolduruldu, 2.248 satır, 8 test)
- `docs/gaps_lada.md` (bu rapor)
- `data/lada/` (gitignored, 8 dosya / 244.272 B: `SOURCES.md`, `dtc/parhipov/{lada.json,LICENSE}`, `dtc/carlab/vaz-dtc.json`, `carlab/{LICENSE,README.md,vaz-powertrain.ts,vaz-body-chassis.ts}`)
- Paylaşılan dosyalar (`oem.rs`, `lib.rs`, `oem_renault.rs`, `ddt4all_ecu.rs`, `automotive9.rs`, CLI `main.rs`, `PLAN.md`, `README*`, `VEHICLE_COVERAGE.md`, `.github/*` vb.) **değiştirilmedi**; `git add/commit/push/merge` yapılmadı.

**Ana CLI entegrasyonu için API notları:** `openlaunch_core::oem_lada` içinden
`LADA_MODELS`, `tier_a_models()`, `tier_b_models()`, `models_by_brand("lada")`, `model_by_id`,
`model_for_query` (id veya kod), `model_coverage(&catalog, model)`, `verify_model(&catalog, model, 48)`,
`verify_tier_a(&catalog, 48)`, `scan_lada_dir(&lada_dir)`, `lada_report_json(&catalog, 48, sources.as_ref())`,
`lada_dtc_lookup(&auto9, code)` kullanılabilir. Önerilen CLI komutları:
`oem-lada <oem_dir> [all|model_id|code] [lada_dir]` ve `oem-lada <oem_dir> dtc <code> [auto9_dir]`.
`lada_dtc_lookup` bugün boş dizi döndürür (Automotive-9'da Lada sözlüğü yok); `scan_lada_dir` `data/lada`
için `dtc_files=2`, `other_files=6`, diğer sınıflar 0 verir.

---

## 8. Sonraki markalar

- **#14:** EV özel (PLAN §10.3 sırası; Nexon EV / e-C3 vb. EV'ye özel veri kaynakları).
- **#15:** diğerleri (kalan markalar / jenerik derinleştirme).
- Lada için 2. tur: lisanslı ECU JSON/ODX/PDX + `XJN`/`XJO` üretim model eşleşmesi + DTC
  sözlüğünün `Auto9Db`'ye bağlanması + gerçek araç doğrulaması (BLOCKED-HARDWARE).

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/lada` -> `main` merge (`lib.rs` çakışması `oem_bmw` + `oem_honda` + `oem_mitsubishi` + `oem_nissan` + `oem_lada` birlikte çözüldü); ana ajan CLI/MCP entegrasyonu: `oem-lada <oem_dir> [all|model_id|code] [lada_dir]` (+ `dtc <code> [auto9_dir]`) (`main.rs`), MCP whitelist'e `oem-lada` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-lada data/ddt4all all data/lada` -> `models_total=19` (10 Tier A + 9 Tier B), `linked_models=5`, `verified_models=4`; 5 ddt4all projesi bağlı (299 atama → 208 tekil ECU JSON): Vesta XGF ✅ (live `0x8005`, routine `0x0000`), Largus RF90 ❌ (yalnız 2 CAN ağ dosyası), BM Lada XGA ✅ (live `0x7001`, routine `0x8001`), XJN ✅ (live `0xF180`, routine `0x0000`), XJO ✅ (live `0x20CB`, routine `0x021E`).
  - `sources`: 0 DBC, 0 Caruspex, 0 OBDb, 2 DTC JSON, 6 diğer (8 dosya / 244.272 B ≈ 0,23 MiB: parhipov Lada JSON + CarLab VAZ DTC türevleri).
  - `oem-lada data/ddt4all dtc P0301 data/automotive9` -> `count=0` (Automotive-9'da Lada/VAZ sözlüğü yok; `lada_dtc_lookup` eşleme eklenince otomatik).
- Toplam ana dal testleri: **350 core + 43 CLI** yeşil.
