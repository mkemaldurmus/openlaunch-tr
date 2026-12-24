# WP4 — Honda / Acura Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/honda` (`/home/kemal/Desktop/wt-honda`) ·
Kod: `crates/openlaunch-core/src/oem_honda.rs` (yeni) · Lokal veri: `data/honda/`
(gitignored, toplam **217 dosya / 3.316.835 B ≈ 3,16 MiB**; 30 MB bütçesinin ve
12 MB tercih hedefinin çok altında). Hiçbir paylaşılan dosya değiştirilmedi;
`git add/commit/push/merge/branch` yapılmadı, hiçbir repo klonlanmadı, 100 MB
üzeri indirme yapılmadı. En büyük indirilen dosya **291.340 B**
(`data/honda/caruspex/data/shapes/jp_toyota_honda_nissan.csv`); 2 MB üzeri
dosya yok (skip listesi boş).

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| Honda/Acura ddt4all projesi | **0** — lokal `data/ddt4all/projects.json` 185 proje girdisi (179 gerçek araç projesi + `All` vb.; PLAN baseline 179) içinde `honda`/`acura` adlı **0** proje; `data/ddt4all/ecu-json/` 5.674 ECU JSON içinde **0** Honda/Acura dosyası (yalnız Renault/Dacia/Nissan/Mercedes/Lada grupları) |
| Honda/Acura ECU JSON / ddt4all `ecu-json` | **0** (ECU DID/rutin/aktüatör tanımı yok) |
| Honda/Acura ECU tanım dosyası (ODX/PDX/`.clb`/HDS `.ddb`) | **0** — Honda HDS / i-HDS kapalı kaynak ticari yazılım; ikililer/kod kopyalanmadı, veri kaynağı olarak kullanılmadı |
| Opendbc / topluluk Honda/Acura DBC | Başlangıçta lokal veri yoktu |
| Caruspex Honda/Acura CSV | Başlangıçta lokal veri yoktu |
| OBDb Honda/Acura signalset | Başlangıçta yoktu (`data/obdb/` yalnız `nissan-leaf.json`) |
| Automotive-9 `Honda` / `Acura` | **Honda VAR** — `data/automotive9/Honda.json`: 367 ham anahtar, 2 bozuk anahtar (`"Press"`, `"Valve"`, rakam yok) `Auto9Db` tarafından atlanır → **365 normalize kod**; Acura dosyası **YOK**. `data/automotive9/` 10 dosya / **31.268 normalize kod**: AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen. `brand_manufacturers("honda") == ["Honda"]`, `brand_manufacturers("acura") == ["Honda"]` |
| OBDex genel DTC | 9.533 marka bağımsız kayıt (7 YAML; Honda/Acura özel sözlüğü değil) |
| Rehberli fonksiyon / actuation | **21 guided** (`SERVICE_FUNCTIONS`) + **10 actuation** (`ACTUATORS`) yalnız simülatör/ddt4all/ODX rutinleri; Honda/Acura rutin/aktüatör verisi yok |
| Seed-key | `seedkey.rs` 16 algo; **`honda`** algo mevcut: `HondaAlgo1` (UnlockECU MIT; 2 B seed/key, `K: xor u16BE \| mul u16BE \| mod u16BE` 6 B; `key = ((seed*mul) mod mod) ^ (xor+seed)`). ECU başına Honda parametre tablosu yok; bu modül algo/parametre eklemez |
| Statik marka paketleri | `brands.rs` içinde `honda`/`acura` simülasyon profili **yok**; gerçek DID/rutin verisi de yok |
| VIN/WMI | `vin.rs` içinde Honda/Acura WMI eşlemesi **yok** |
| DTC resolver aile zinciri | `dtc_resolver.rs` içinde Honda/Acura aile kaydı **yok** (`--auto9` doğrudan `automotive9` üzerinden Honda sözlüğünü kullanır) |

### 1.2 Bu iş paketiyle gelenler

- `oem_honda.rs` içinde **26 model ailesi (12 Tier A + 14 Tier B; 2 marka)**:
  **Honda 20** (8 A + 12 B), **Acura 6** (4 A + 2 B). Girdiler yalnız
  açıklayıcı metadata (id, marka, model, yıllar, platform, tier); hiçbir
  CAN ID/DID/DTC/rutin uydurulmadı.
- `scan_honda_dir("data/honda")` gerçek tarama: **32 `.dbc` (32/32 parse →
  119 mesaj / 684 sinyal; 24 dosya mesaj içeriyor, 8 IMPORT-only sarmalayıcı
  0/0)**, **8 Caruspex dosyası**, **40 OBDb repo (40/40 `default.json` parse;
  34 dolu + 6 boş → 2.679 komut / 5.822 sinyal)**, **4 DTC JSON**, **133 diğer
  dosya** (lisans/README/YAML/CSV/TSV/TXT/JSON notları).
- `honda_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak
  sayıları (deterministik JSON; marka sırası `honda`, `acura`).
- `honda_dtc_lookup`: `honda`, `acura` marka kimlikleri için
  `automotive9::brand_manufacturers` → `lookup_named` (çift bazında dedupe,
  sıra korumalı). Bugün her iki marka da `Honda` sözlüğüne eşleniyor →
  bilinen Honda kodu için tek `("Honda", açıklama)` çifti döner; bilinmeyen kod
  veya yalnız başka üreticide olan kod için boş.
- Seçmeli indirilen kaynaklar (ledger §3): commaai/opendbc 32 DBC + LICENSE;
  Caruspex 7 CSV + LICENSE; OBDb 40 repo (158 dosya; `Acura` ve `Honda`
  repolarında `generations.yaml` yok); 5 lisanslı DTC kaynağı (4 JSON + 2 TXT
  + 2 TSV + 6 lisans); 2 PID/ECU kaynağı (parhipov `cars/honda.json` +
  `cars/obdb/honda.json`, Iternio `ev-obd-pids` `honda/eny1.json`).

### 1.3 `HONDA_MODELS` kataloğu (26 model ailesi)

| id | Marka | Model | Yıllar | Platform | Tier |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `honda-civic` | honda | Civic FD/FB/FC/FE | 2006–2025 | FD / FB / FC / FE | A |
| `honda-city` | honda | City | 2009–2025 | GM2 / GM6 / GN2 / GR9 (City) | A |
| `honda-jazz-fit` | honda | Jazz / Fit | 2008–2025 | GE / GK / GR (Fit/Jazz) | A |
| `honda-hr-v` | honda | HR-V | 2015–2025 | RU / RV (HR-V) | A |
| `honda-cr-v` | honda | CR-V | 2007–2025 | RE / RM / RW / RT (CR-V) | A |
| `honda-accord` | honda | Accord | 2008–2022 | CU / CR / CV (Accord) | A |
| `honda-insight` | honda | Insight | 2009–2022 | ZE2 / ZE4 (Insight hybrid) | A |
| `honda-zr-v` | honda | ZR-V | 2022–2025 | RZ (ZR-V; Civic-based SUV) | A |
| `honda-civic-type-r` | honda | Civic Type R | 2015–2025 | FK2 / FK8 / FL5 (Civic Type R) | B |
| `honda-e` | honda | e | 2020–2023 | e:Platform (Honda e BEV) | B |
| `honda-e-ny1` | honda | e:Ny1 / e:NP1 | 2023–2025 | e:N Architecture F (e:Ny1 / e:NP1) | B |
| `honda-prologue` | honda | Prologue | 2024–2025 | Ultium (Prologue BEV; GM Ultium-based) | B |
| `honda-cr-z` | honda | CR-Z | 2010–2016 | ZF1 / ZF2 (CR-Z hybrid) | B |
| `honda-s660` | honda | S660 | 2015–2022 | JW5 (S660 kei roadster) | B |
| `honda-br-v` | honda | BR-V | 2016–2025 | Brio-derived SUV platform (BR-V) | B |
| `honda-brio-amaze` | honda | Brio / Amaze | 2011–2025 | Brio platform (Brio / Amaze) | B |
| `honda-pilot` | honda | Pilot | 2008–2025 | Honda large SUV platform (Pilot) | B |
| `honda-odyssey` | honda | Odyssey | 2008–2025 | RB / RC / RL (Odyssey) | B |
| `honda-ridgeline` | honda | Ridgeline | 2008–2025 | Pilot-derived pickup platform (Ridgeline) | B |
| `honda-clarity` | honda | Clarity | 2017–2021 | Clarity FCV / PHEV / EV platform | B |
| `acura-integra` | acura | Integra | 2022–2025 | DE4 / DE5 (Integra) | A |
| `acura-tlx` | acura | TLX | 2014–2025 | UB (TLX) | A |
| `acura-mdx` | acura | MDX | 2007–2025 | YD2 / YD3 / YE1 (MDX) | A |
| `acura-rdx` | acura | RDX | 2006–2025 | TB / TC (RDX) | A |
| `acura-zdx` | acura | ZDX | 2023–2025 | Ultium (ZDX BEV; GM Ultium-based) | B |
| `acura-nsx` | acura | NSX | 2016–2022 | NC1 (NSX hybrid) | B |

Marka dağılımı: `honda` 20 (8 A + 12 B), `acura` 6 (4 A + 2 B). Toplam
**26 = 12 Tier A + 14 Tier B**. PLAN §10.3 Honda/Acura satırındaki tüm hedef
aileler Tier A kapsamındadır: Civic FD/FB/FC/FE (2006–2025), City (2009–2025),
Jazz/Fit (2008–2025), HR-V (2015–2025), CR-V (2007–2025), Accord (2008–2022);
Acura Integra (2022–2025), TLX (2014–2025), MDX (2007–2025), RDX (2006–2025).
Ek Tier A olarak Honda Insight (2009–2022) ve ZR-V (2022–2025) alınmıştır.
Prompt'taki Tier B "EV/niche/new" aileleri (Honda Civic Type R, e, e:Ny1/e:NP1,
Prologue, CR-Z, S660, BR-V, Brio/Amaze, Pilot, Odyssey, Ridgeline, Clarity;
Acura ZDX, NSX) Tier B'dir.

Platform adları yalnız açıklayıcıdır (ör. `FD/FB/FC/FE`, `GE/GK/GR`, `RU/RV`,
`RE/RM/RW/RT`, `e:Platform`, `e:N Architecture F`, `Ultium`, `NC1`); hiçbir
CAN ID/DID/DTC/rutin/platform içeriği iddiası olarak kullanılmaz. Yıllar PLAN
§10.3 hedef penceresine göre geniş tutulmuştur (Accord 2022'de, Insight 2022'de,
Honda e 2023'te, Clarity 2021'de, NSX 2022'de sona erer).

### 1.4 Mevcut repo yetenekleri (Honda/Acura ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| Salt-okunur DBC reader + sinyal decode | `dbc.rs` | `DbcDatabase::parse`, `BO_`/`SG_`; `NS_` içindeki `BO_TX_BU_`/`SG_MUL_VAL_` atlanır; **32/32** Honda/Acura DBC parse (119 mesaj / 684 sinyal; 8 IMPORT-only sarmalayıcı 0 mesaj) |
| OBDb Mode-$22/$21 importer | `obdb.rs` | `ObdbFile::parse`; **40/40** `default.json` parse (2.679 komut / 5.822 sinyal; 6 repo boş) |
| Automotive-9 DTC sözlüğü | `automotive9.rs` + `data/automotive9/Honda.json` | 10 marka / 31.268 normalize kod; **Honda 365 normalize kod** (367 ham − 2 bozuk); `brand_manufacturers("honda"\|"acura") == ["Honda"]`; Acura ayrı sözlük yok |
| DTC resolver | `dtc_resolver.rs` | Honda/Acura aile zinciri kaydı yok; `--auto9` Honda sözlüğünü kullanır |
| OBDex genel DTC | `obdex.rs` | 9.533 kayıt (7 YAML); marka bağımsız, Honda/Acura özel açıklama/çeviri değil |
| Statik marka paketleri | `brands.rs` | `honda`/`acura` paketi yok; gerçek tanım değil |
| VIN/WMI | `vin.rs` | Honda/Acura WMI yok (parhipov `cars/honda.json` yalnız referans WMI listesi içerir, `vin.rs`'e bağlanmadı) |
| Seed-key | `seedkey.rs` | `honda` algo (`HondaAlgo1`, 2 B seed/key, 6 B param) mevcut; ECU başına parametre tablosu yok |
| ODX/PDX parser | `odx.rs` | Mevcut; Honda/Acura ODX/PDX dosyası yok |
| Rehberli fonksiyon / actuation | `functions.rs`, `actuation.rs` | 21 guided + 10 actuation simülatör rayı; Honda/Acura rutin/aktüatör verisi yok |
| Modül tarayıcı / health | `health.rs` | Honda/Acura adlandırılmış OEM modül profili yok |

---

## 2. Gerçek tarama sayıları (özet)

`oem_honda::scan_honda_dir("data/honda")` (test `real_data_honda_smoke`,
`--nocapture`):

```text
root=../../data/honda dbc_files=32 dbc_messages=119 dbc_signals=684
caruspex_files=8 obdb_repos=40 obdb_commands=2679 obdb_signals=5822
dtc_files=4 other_files=133
```

Alt dizin dağılımı:

| Alt dizin | Dosya | Boyut (B) | Tarayıcı sınıfı / sayı |
| :--- | ---: | ---: | :--- |
| `data/honda/opendbc` | 33 | 48.814 | 32 `.dbc` → 119 mesaj / 684 sinyal; 1 LICENSE → `other_files` |
| `data/honda/caruspex` | 8 | 422.507 | `caruspex_files=8` (7 CSV + LICENSE) |
| `data/honda/obdb` | 158 | 2.706.711 | 40 `default.json` → `obdb_repos=40` (2.679 komut / 5.822 sinyal); 118 diğer dosya → `other_files` |
| `data/honda/dtc` | 14 | 107.682 | 4 `.json` → `dtc_files=4`; 4 TXT + 2 TSV + 6 lisans → `other_files=10` |
| `data/honda/pids` | 4 | 31.121 | `other_files=4` (2 parhipov JSON + Iternio LICENSE + `eny1.json`) |
| **Toplam** | **217** | **3.316.835 (≈3,16 MiB)** | **32 DBC / 8 Caruspex / 40 OBDb / 4 DTC JSON / 133 diğer** |

Parse doğrulaması: `dbc_parsed=32 dbc_failed=0 obdb_parsed=40
obdb_empty=6 obdb_failed=0`.

- **DBC**: 32/32 dosya parse; 24 dosya mesaj içeriyor (119 mesaj / 684 sinyal),
  8 dosya yalnız `CM_ "IMPORT ..."` sarmalayıcısı olduğu için 0/0
  (`acura_ilx_2016_can`, `acura_rdx_2020_can`,
  `honda_civic_hatchback_ex_2017_can`, `honda_common_canfd`,
  `honda_crv_touring_2016_can`, `honda_e_advance_2020_can`,
  `honda_odyssey_exl_2018`, `honda_odyssey_twn_2018`). Sarmalayıcıların
  `IMPORT` ettiği parçalar (`_honda_common`, `_nidec_common`, `_bosch_2018`,
  `_gearbox_common` vb.) ayrı dosyalar olarak parse edilir; `DbcDatabase` `CM_`
  import satırlarını çözmez (beklenen davranış, `dbc.rs` kapsamı).
- **OBDb boş signalsetler** (0 komut / 0 sinyal; lisans/README'leri indi):
  `Acura-CL`, `Honda-Brio`, `Honda-M-NV`, `Honda-WRV`, `Honda-e`, `Honda-eNP2`.

---

## 3. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com`
URL'leriyle yapıldı (`https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<path>`);
hiçbir repo klonlanmadı. Lisans dosyaları her kaynağın altına kopyalandı.
`gh api` ile repo/commit/tree incelemesi yapıldı; OBDb org 10 sayfa
(`per_page=100`) tarandı: 954 repo içinden `Honda`/`Acura` önekli **40 repo**
bulundu. Lisanssız/uygunsuz adaylar kopyalanmadı ve §6/§7'de işaretlendi.
Honda HDS / i-HDS kapalı kaynak ikilileri kullanılmadı.

### 3.1 `commaai/opendbc` — MIT · commit `dfc2b59919384371df3ae7fcd931f86515ea9c77` (master)

Lokal kök: `data/honda/opendbc/` (üst seviye DBC düz dosya adıyla; generator
parçaları `honda/` altında + `LICENSE` 1.059 B).
Toplam **33 dosya / 48.814 B**; 32/32 DBC parse → **119 mesaj / 684 sinyal**.

| Upstream path | Lokal yol | Boyut (B) | Parse (mesaj / sinyal) |
| :--- | :--- | ---: | ---: |
| `opendbc/dbc/acura_ilx_2016_nidec.dbc` | `opendbc/acura_ilx_2016_nidec.dbc` | 5.237 | 36 / 69 |
| `opendbc/dbc/generator/honda/_bosch_2018.dbc` | `opendbc/honda/_bosch_2018.dbc` | 10.129 | 20 / 166 |
| `opendbc/dbc/generator/honda/_bosch_radar_acc.dbc` | `opendbc/honda/_bosch_radar_acc.dbc` | 1.697 | 2 / 25 |
| `opendbc/dbc/generator/honda/_bosch_standstill.dbc` | `opendbc/honda/_bosch_standstill.dbc` | 309 | 1 / 6 |
| `opendbc/dbc/generator/honda/_community.dbc` | `opendbc/honda/_community.dbc` | 727 | 2 / 10 |
| `opendbc/dbc/generator/honda/_gearbox_common.dbc` | `opendbc/honda/_gearbox_common.dbc` | 2.257 | 2 / 25 |
| `opendbc/dbc/generator/honda/_honda_common.dbc` | `opendbc/honda/_honda_common.dbc` | 9.432 | 23 / 160 |
| `opendbc/dbc/generator/honda/_lkas_hud_5byte.dbc` | `opendbc/honda/_lkas_hud_5byte.dbc` | 1.295 | 1 / 20 |
| `opendbc/dbc/generator/honda/_lkas_hud_8byte.dbc` | `opendbc/honda/_lkas_hud_8byte.dbc` | 1.435 | 1 / 21 |
| `opendbc/dbc/generator/honda/_nidec_common.dbc` | `opendbc/honda/_nidec_common.dbc` | 3.014 | 5 / 44 |
| `opendbc/dbc/generator/honda/_nidec_scm_group_a.dbc` | `opendbc/honda/_nidec_scm_group_a.dbc` | 968 | 2 / 14 |
| `opendbc/dbc/generator/honda/_nidec_scm_group_b.dbc` | `opendbc/honda/_nidec_scm_group_b.dbc` | 889 | 2 / 13 |
| `opendbc/dbc/generator/honda/_steering_control_a.dbc` | `opendbc/honda/_steering_control_a.dbc` | 897 | 2 / 13 |
| `opendbc/dbc/generator/honda/_steering_control_b.dbc` | `opendbc/honda/_steering_control_b.dbc` | 849 | 2 / 12 |
| `opendbc/dbc/generator/honda/_steering_control_c.dbc` | `opendbc/honda/_steering_control_c.dbc` | 850 | 2 / 12 |
| `opendbc/dbc/generator/honda/_steering_sensors_a.dbc` | `opendbc/honda/_steering_sensors_a.dbc` | 472 | 1 / 8 |
| `opendbc/dbc/generator/honda/_steering_sensors_b.dbc` | `opendbc/honda/_steering_sensors_b.dbc` | 240 | 1 / 4 |
| `opendbc/dbc/generator/honda/_steering_sensors_c.dbc` | `opendbc/honda/_steering_sensors_c.dbc` | 303 | 1 / 4 |
| `opendbc/dbc/generator/honda/acura_ilx_2016_can.dbc` | `opendbc/honda/acura_ilx_2016_can.dbc` | 245 | 0 / 0 (IMPORT-only) |
| `opendbc/dbc/generator/honda/acura_rdx_2018_can.dbc` | `opendbc/honda/acura_rdx_2018_can.dbc` | 516 | 1 / 4 |
| `opendbc/dbc/generator/honda/acura_rdx_2020_can.dbc` | `opendbc/honda/acura_rdx_2020_can.dbc` | 239 | 0 / 0 (IMPORT-only) |
| `opendbc/dbc/generator/honda/honda_bosch_radarless.dbc` | `opendbc/honda/honda_bosch_radarless.dbc` | 1.963 | 5 / 29 |
| `opendbc/dbc/generator/honda/honda_civic_hatchback_ex_2017_can.dbc` | `opendbc/honda/honda_civic_hatchback_ex_2017_can.dbc` | 239 | 0 / 0 (IMPORT-only) |
| `opendbc/dbc/generator/honda/honda_civic_touring_2016_can.dbc` | `opendbc/honda/honda_civic_touring_2016_can.dbc` | 556 | 2 / 5 |
| `opendbc/dbc/generator/honda/honda_clarity_hybrid_2018_can.dbc` | `opendbc/honda/honda_clarity_hybrid_2018_can.dbc` | 882 | 2 / 12 |
| `opendbc/dbc/generator/honda/honda_common_canfd.dbc` | `opendbc/honda/honda_common_canfd.dbc` | 239 | 0 / 0 (IMPORT-only) |
| `opendbc/dbc/generator/honda/honda_crv_ex_2017_body.dbc` | `opendbc/honda/honda_crv_ex_2017_body.dbc` | 379 | 2 / 4 |
| `opendbc/dbc/generator/honda/honda_crv_touring_2016_can.dbc` | `opendbc/honda/honda_crv_touring_2016_can.dbc` | 245 | 0 / 0 (IMPORT-only) |
| `opendbc/dbc/generator/honda/honda_e_advance_2020_can.dbc` | `opendbc/honda/honda_e_advance_2020_can.dbc` | 239 | 0 / 0 (IMPORT-only) |
| `opendbc/dbc/generator/honda/honda_insight_ex_2019_can.dbc` | `opendbc/honda/honda_insight_ex_2019_can.dbc` | 523 | 1 / 4 |
| `opendbc/dbc/generator/honda/honda_odyssey_exl_2018.dbc` | `opendbc/honda/honda_odyssey_exl_2018.dbc` | 245 | 0 / 0 (IMPORT-only) |
| `opendbc/dbc/generator/honda/honda_odyssey_twn_2018.dbc` | `opendbc/honda/honda_odyssey_twn_2018.dbc` | 245 | 0 / 0 (IMPORT-only) |
| `LICENSE` | `opendbc/LICENSE` | 1.059 | — (MIT) |

Not: `opendbc/car/honda/*.py`, `opendbc/safety/modes/honda.h`, testler ve
`fingerprints.py` kod olduğu için indirilmedi. Üst seviye `opendbc/dbc/`
altında Honda/Acura için yalnız `acura_ilx_2016_nidec.dbc` vardır; diğer
araç DBC'leri `generator/honda/` parçalarından üretilir.

### 3.2 `SenseiIssei/Caruspex` — MIT · commit `2f28b1a41973f5711304e7f7663133d4e21007d7` (main)

Lokal kök: `data/honda/caruspex/`. Toplam **8 dosya / 422.507 B**;
`caruspex_files=8` (7 CSV + `LICENSE`).

| Upstream path | Lokal yol | Boyut (B) | İçerik / satır |
| :--- | :--- | ---: | :--- |
| `data/ecus/honda.csv` | `data/honda/caruspex/data/ecus/honda.csv` | 3.381 | Honda/Acura ECU aileleri (2006+ CAN, 29-bit adres notu); 44 satır (21 yorum) |
| `data/opendbc/opendbc-honda.csv` | `data/honda/caruspex/data/opendbc/opendbc-honda.csv` | 2.064 | OBDb/opendbc Honda dinleme PID'leri; 34 satır (22 yorum) |
| `data/pids/honda-eny1.csv` | `data/honda/caruspex/data/pids/honda-eny1.csv` | 1.232 | Honda e:Ny1 batarya/gösterge PID'leri (Iternio `honda/eny1.json` türevi); 22 satır (16 yorum) |
| `data/shapes/jp_toyota_honda_nissan.csv` | `data/honda/caruspex/data/shapes/jp_toyota_honda_nissan.csv` | 291.340 | JP pazarı Toyota/Honda/Nissan şekilleri; 439 satır |
| `data/shapes/world_honda.csv` | `data/honda/caruspex/data/shapes/world_honda.csv` | 69.519 | Honda gövde/nesil şekilleri; 149 satır |
| `data/vehicles/jp_toyota_honda_nissan.csv` | `data/honda/caruspex/data/vehicles/jp_toyota_honda_nissan.csv` | 23.872 | JP pazarı Toyota/Honda/Nissan araç/nesil eşleşmeleri; 427 satır |
| `data/vehicles/world_honda.csv` | `data/honda/caruspex/data/vehicles/world_honda.csv` | 30.031 | Honda araç/nesil eşleşmeleri; 154 satır |
| `LICENSE` | `data/honda/caruspex/LICENSE` | 1.068 | MIT |

Not: Caruspex'te ayrı `acura.csv` yoktur; `ecus/honda.csv` başlığı "Honda and
Acura with CAN" der. `data/dtc/` yalnız `uncertain.md` içerir; Honda/Acura DTC
CSV'si yoktur.

### 3.3 OBDb (`github.com/OBDb/*`, CC-BY-SA-4.0) — 40 repo · 158 dosya · 2.706.711 B

Lokal kök: `data/honda/obdb/<Repo>/` (`signalsets/v3/default.json`,
`generations.yaml`, `README.md`, `LICENSE`). 40 repo commit-pinli indirildi
(her repo için commit SHA, `default.json` baytı, komut/sinyal ve durum Ek A'da).
Dosya türü dağılımı: `default.json` 40 dosya / 1.709.070 B; `generations.yaml`
38 dosya / 115.453 B (`Acura` ve `Honda` repolarında yok); `README.md` 40
dosya / 76.388 B; `LICENSE` 40 dosya / 805.800 B (20.145 B CC-BY-SA-4.0 metni
×40).

| Grup | Repo sayısı | Repolar | `default.json` parse |
| :--- | ---: | :--- | :--- |
| Acura (`Acura` + `Acura-*`) | 11 | `Acura`, `Acura-CL`, `Acura-CSX`, `Acura-ILX`, `Acura-Integra`, `Acura-MDX`, `Acura-RDX`, `Acura-TL`, `Acura-TLX`, `Acura-TSX`, `Acura-ZDX` | 11/11 parse; 1 boş (`Acura-CL`), 10 dolu |
| Honda (`Honda` + `Honda-*`) | 29 | `Honda`, `Honda-Accord`, `Honda-Accord-Hybrid`, `Honda-Brio`, `Honda-City`, `Honda-Civic`, `Honda-Clarity`, `Honda-CR-V`, `Honda-CR-V-Hybrid`, `Honda-CR-Z`, `Honda-Crosstour`, `Honda-Element`, `Honda-Fit`, `Honda-HR-V`, `Honda-Insight`, `Honda-Jazz`, `Honda-M-NV`, `Honda-Odyssey`, `Honda-Passport`, `Honda-Pilot`, `Honda-Prelude`, `Honda-Prologue`, `Honda-Ridgeline`, `Honda-S2000`, `Honda-Shuttle`, `Honda-WRV`, `Honda-ZR-V`, `Honda-e`, `Honda-eNP2` | 29/29 parse; 5 boş (`Honda-Brio`, `Honda-M-NV`, `Honda-WRV`, `Honda-e`, `Honda-eNP2`), 24 dolu |
| **Toplam** | **40** | | **40/40 parse; 6 boş; 2.679 komut / 5.822 sinyal** |

En büyük 5 signalset: `Honda` 191.642 B (303 komut / 615 sinyal), `Acura`
190.518 B (303 / 614), `Honda-Civic` 160.946 B (266 / 437), `Honda-Fit`
139.612 B (257 / 376), `Honda-Pilot` 136.827 B (254 / 333). Hiçbir dosya 2 MB
sınırını aşmadı (skip listesi boş). OBDb'de karşılığı **olmayan** katalog
aileleri: Honda Civic Type R (ayrı repo yok; `Honda-Civic` kapsar), e:Ny1
(`Honda-eNP2` farklı model ve boş), BR-V, Amaze (ayrı repo yok), S660, Acura
NSX. OBDb'de olup katalogda ayrı aile açılmayan repolar: `Acura-CL`,
`Acura-CSX`, `Acura-TL`, `Acura-TSX`, `Honda-Crosstour`, `Honda-Element`,
`Honda-Prelude`, `Honda-S2000`, `Honda-Shuttle`, `Honda-eNP2` (e:NP2),
`Honda-M-NV` (M-NV) — veri ağaçta durur, `other_files`/`obdb_repos` sayılır.

### 3.4 DTC kaynakları — 14 dosya / 107.682 B (`dtc_files=4`, diğer 10)

| Kaynak / commit | Lisans | Upstream path → lokal yol | Boyut (B) | Kayıt |
| :--- | :--- | :--- | ---: | ---: |
| `kierandrewett/obd` · `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | `dtc_codes/honda.json` → `data/honda/dtc/kierandrewett_honda.json` | 8.099 | 103 |
| aynı | MIT | `dtc_codes/acura.json` → `data/honda/dtc/kierandrewett_acura.json` | 4.797 | 103 |
| aynı | MIT | `LICENSE` → `data/honda/dtc/kierandrewett_LICENSE.txt` | 1.071 | — |
| `parhipov/OBDScanner` · `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/dtc/honda.json` → `data/honda/dtc/parhipov_honda.json` | 13.017 | 94 kod (`en` + `ru`; kaynak: Wal33D dtc-database MIT) |
| aynı | MIT | `LICENSE` → `data/honda/dtc/parhipov_LICENSE.txt` | 1.071 | — |
| aynı | MIT | `core/data/licenses/dtc-database-mit.txt` → `data/honda/dtc/parhipov_dtc_LICENSE.txt` | 1.078 | — |
| `Libre-Diagnosctic/libre-automotive-diagnostic` · `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | `assets/manufacturer_specific_dtc/honda.json` → `data/honda/dtc/libre_honda.json` | 3.896 | 74 (`dtcs` objesi) |
| aynı | AGPL-3.0 | `LICENSE` → `data/honda/dtc/libre_LICENSE.txt` | 34.523 | — |
| `dsoprea/DtcLookup` · `450f48cf61729ef143ce5483f6f6ff0fe891a74e` | GPL-2.0 | `dtc/resource/lists/codes-Honda.txt` → `data/honda/dtc/dsoprea_honda.txt` | 3.059 | 74 (non-JSON → `other_files`) |
| aynı | GPL-2.0 | `dtc/resource/lists/codes-Acura.txt` → `data/honda/dtc/dsoprea_acura.txt` | 1.857 | 53 (non-JSON → `other_files`) |
| aynı | GPL-2.0 | `LICENSE` → `data/honda/dtc/dsoprea_LICENSE.txt` | 18.093 | — |
| `driveforgelabs/vehicle-db` · `f8900a7ec7f29a33d25a4d0fadb6d3a37e4760f7` | MIT | `data/dtc/honda.tsv` → `data/honda/dtc/driveforgelabs_honda.tsv` | 8.020 | 94 veri satırı (non-JSON → `other_files`) |
| aynı | MIT | `data/dtc/acura.tsv` → `data/honda/dtc/driveforgelabs_acura.tsv` | 8.016 | 94 veri satırı (non-JSON → `other_files`) |
| aynı | MIT | `LICENSE` → `data/honda/dtc/driveforgelabs_LICENSE.txt` | 1.085 | — |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | Tree 678 blob tarandı; Honda/Acura yolu **yok** (Honda e batarya DTC'si yok) | 0 indirildi | 0 |
| `HaulLogic/obd2-core` · `8470fdc625f94b503b8db6d989bd89df8ca91c49` | NOASSERTION (MIT + Apache-2.0) | Tree 168 blob tarandı; Honda/Acura verisi **yok** | 0 indirildi | 0 |
| `abasheer-rion/opendiag` · `479c92d5ddaf66e2f9647ca628bef0e774474566` | Apache-2.0 | Tree tarandı; Honda/Acura dosyası **yok** | 0 indirildi | 0 |

Toplam ham DTC kaydı: **374 JSON kaydı** (103 + 103 + 94 + 74) + **315
TXT/TSV kaydı** (74 + 53 + 94 + 94) = **689 ham kayıt** (dedupe edilmedi;
kaynaklar arasında tekrar olabilir; hiçbiri Automotive-9/`obd.rs` sözlüğüne
işlenmedi). Lisanslar: MIT, AGPL-3.0, GPL-2.0 (karışık; veri lokal/gitignored,
lisans dosyaları yanında).

### 3.5 Topluluk PID / ECU kaynakları — 4 dosya / 31.121 B (`pids/`)

| Kaynak / commit | Lisans | Upstream path → lokal yol | Boyut (B) | İçerik |
| :--- | :--- | :--- | ---: | :--- |
| `parhipov/OBDScanner` (yukarıda §3.4) | MIT | `core/data/cars/honda.json` → `data/honda/pids/parhipov_cars_honda.json` | 17.779 | `family: honda`, başlık "Honda / Acura"; 2 marka (Honda/Acura WMI listeleri), 14 model (CR-V, Civic vb. nesil/yıl/motor), 0 komut, 3 özellik (dialect/araç tanımı) |
| `parhipov/OBDScanner` | MIT | `core/data/cars/obdb/honda.json` → `data/honda/pids/parhipov_obdb_honda.json` | 141 | OBDb dönüşüm artefaktı; `family: honda`, `commands: []` (boş) |
| `Iternio-Planning-AB/ev-obd-pids` · `1cb4f34b1d50208d99de5a0d019667a5340f9f25` | Apache-2.0 | `LICENSE` → `data/honda/pids/ev-obd-pids/LICENSE` | 11.357 | Apache-2.0 metni |
| aynı | Apache-2.0 | `honda/eny1.json` → `data/honda/pids/ev-obd-pids/honda/eny1.json` | 1.844 | Honda e:Ny1 (2023+) batarya akımı/sıcaklığı: 29-bit adres notları (`18DA01F1` BMS, `18DA60F1` gösterge) + `22202A`/`227022`/`227028` komutları (Torque tarzı JSON) |

Not: Caruspex `data/pids/honda-eny1.csv` (§3.2) aynı Iternio kaynağından
türetilmiştir; orijinal JSON + lisans da ayrıca saklandı. Lisanssız Honda PID
adayları (`kerpz/ArduinoHondaOBD` vb.) kopyalanmadı — §7.

---

## 4. Entegrasyon ve API özeti

Dosya: `crates/openlaunch-core/src/oem_honda.rs` (yalnız bu dosya + bu rapor
+ gitignored `data/honda/` eklendi/değiştirildi; `lib.rs` zaten
`pub mod oem_honda;` içeriyordu, dokunulmadı). Yeni harici crate bağımlılığı
yok (std-only, offline testler).

| Öğe | İmza / davranış |
| :--- | :--- |
| `HondaTier` | `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum HondaTier { A, B }`; `as_str() -> &'static str` (`"A"`/`"B"`) |
| `HondaModel` | `#[derive(Clone, Copy, Debug, PartialEq, Eq)]`; alanlar `id`, `brand`, `model`, `years`, `platform`, `tier` (`&'static str` / `HondaTier`) |
| `HONDA_MODELS` | `pub static &[HondaModel]`: 26 kayıt (12 A + 14 B); marka sırası `honda`, `acura`; id'ler tekil lowercase-kebab ve marka önekli (`honda-`, `acura-`) |
| `tier_a_models()` / `tier_b_models()` | `Vec<&'static HondaModel>`; sırasıyla 12 / 14 |
| `models_by_brand(brand)` | Case-insensitive, trim; bilinmeyen/boş marka → boş `Vec` |
| `model_by_id(id)` | Case-insensitive, trim; bulunamazsa `None` |
| `HondaSources` | `#[derive(Clone, Debug, PartialEq)]`; alanlar `root`, `dbc_files`, `dbc_messages`, `dbc_signals`, `caruspex_files`, `obdb_repos`, `obdb_commands`, `obdb_signals`, `dtc_files`, `other_files` (hepsi `usize`/`String`); `to_json() -> Json` aynı 10 alan |
| `scan_honda_dir(dir: &str) -> Result<HondaSources>` | Özyinelemeli, sıralı tarama. `*.dbc` (case-insensitive) → `DbcDatabase::parse` (dosya her durumda sayılır; parse başarısızsa mesaj/sinyal eklemez). `caruspex` yol bileşeni altındaki DBC olmayan dosyalar → `caruspex_files`. `obdb` bileşeni altındaki `default.json` → `obdb_repos` + `ObdbFile::parse` komut/sinyal (bozuk/okunamazsa repo sayılır, 0 ekler). `dtc` bileşeni altındaki `*.json` → `dtc_files` (parse edilmez). Kalan her şey → `other_files`. Eksik/okunamayan/dizin olmayan yol → `Err(Error::Io)` |
| `honda_report_json(Option<&HondaSources>) -> Json` | Deterministik nesne: `models_total`, `tier_a_total`, `tier_b_total`, `brands` (`[{brand, models, tier_a, tier_b}]`, ilk görülme sırası `honda`, `acura`), `models` (`[{id, brand, model, years, platform, tier}]`), opsiyonel `sources` (`HondaSources::to_json()`) |
| `honda_dtc_lookup(&Auto9Db, code: &str) -> Vec<(String, String)>` | `["honda","acura"]` → `automotive9::brand_manufacturers` → `lookup_named`; çift bazında dedupe, sıra korumalı. Her iki marka `Honda` sözlüğüne eşlenir → bilinen kod için tek `("Honda", açıklama)`; Acura adlı ayrı sözlük sızmaz; bilinmeyen kod → boş |

CLI entegrasyon notu (ana agent için): paylaşılan
`crates/openlaunch-cli/src/main.rs` bu worktree'de değiştirilmedi. Ana agent
`oem-honda` alt komutunu
`openlaunch-core::oem_honda::{honda_report_json, scan_honda_dir,
honda_dtc_lookup, HONDA_MODELS, HondaTier, HondaModel, HondaSources,
tier_a_models, tier_b_models, models_by_brand, model_by_id}` çağrılarıyla
bağlayabilir; JSON raporu `honda_report_json(sources.as_ref())` doğrudan
`json::stringify` ile serileştirilebilir. `data/honda` gitignored ve symlink
`data -> ...` üzerinden çalışır; smoke testi `data/honda` ve
`../../data/honda` yollarını dener, veri yoksa erken döner (CI'da veri
bağımlılığı yoktur).

---

## 5. DTC lookup kanıtı

`honda_dtc_lookup(&auto9, code)` gerçek `data/automotive9/` yüklemesiyle
(`Auto9Db::load`, 10 marka / 31.268 normalize kod; `Honda=Some(365)`,
`Acura=None`):

| Kod | Girdi | Sonuç | Açıklama |
| :--- | :--- | :--- | :--- |
| `P1253` | `"P1253"`, `" p1253 "` | `[("Honda", "VTEC System Circuit Fault")]` | Honda'ya özgü VTEC devre arızası; `honda` ve `acura` marka zinciri aynı `Honda` sözlüğüne çözülür, dedupe tek çift bırakır |
| `P0300` | `"P0300"` | `[("Honda", "Random Misfire")]` | Genel ateşleme kaçağı kodu; Honda sözlüğünde mevcut |
| `P99999` | `"P99999"` | `[]` | Bilinmeyen kod |

Ek gözlemler: `data/automotive9/Honda.json` 367 ham anahtar içerir; `Auto9Db`
`"Press"` ve `"Valve"` (rakam içermeyen bozuk anahtarlar) girdilerini atlar →
**365 normalize kod**. `P1172` Honda sözlüğünde yoktur. `brand_manufacturers`
için ayrı `Acura` üreticisi tanımlı değildir; bir fixture'da yalnız `Acura`
sözlüğü olsa bile sonuç boş kalır (test bunu doğrular). `P1456`/`P1457`
(Honda EVAP) gibi Honda'ya özgü ek kodlar sözlükte ham olarak bulunur; bu
modül yalnız lookup yapar, sözlüğü değiştirmez.

---

## 6. Test kanıtları

Çalıştırılan komutlar (worktree `/home/kemal/Desktop/wt-honda`,
`export PATH="$HOME/.cargo/bin:$PATH"`):

```text
cargo test --offline --locked -p openlaunch-core oem_honda -- --nocapture
  → running 5 tests
    oem_honda::tests::catalog_has_unique_ids_valid_brands_and_tiers ... ok
    oem_honda::tests::scan_honda_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files ... ok
    oem_honda::tests::honda_report_json_is_deterministic_and_carries_sources ... ok
    oem_honda::tests::honda_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers ... ok
    oem_honda::tests::real_data_honda_smoke ... ok
  → test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 319 filtered out; finished in 1.53s

cargo test --workspace --offline --locked
  → openlaunch-cli: test result: ok. 38 passed; 0 failed; 0 ignored
  → openlaunch-core: test result: ok. 324 passed; 0 failed; 0 ignored; 0 measured; finished in 23.82s
  → bin/doc-test hedefleri: 0 passed; 0 failed
```

Smoke çıktısı (özet):

```text
oem_honda smoke: root=../../data/honda dbc_files=32 dbc_messages=119 dbc_signals=684 caruspex_files=8 obdb_repos=40 obdb_commands=2679 obdb_signals=5822 dtc_files=4 other_files=133
oem_honda source: caruspex caruspex_files=8
oem_honda source: dtc dtc_files=4 other_files=10
oem_honda source: obdb obdb_repos=40 obdb_commands=2679 obdb_signals=5822 other_files=118
oem_honda source: opendbc dbc_files=32 dbc_messages=119 dbc_signals=684 other_files=1
oem_honda source: pids other_files=4
oem_honda obdb: 6 repo EMPTY commands=0 signals=0 (yukarıda listelendi)
oem_honda parse: dbc_parsed=32 dbc_failed=0 obdb_parsed=40 obdb_empty=6 obdb_failed=0
oem_honda auto9: dir=../../data/automotive9 total=31268 manufacturers=10 Honda=Some(365) Acura=None
oem_honda dtc: P1253 -> [("Honda", "VTEC System Circuit Fault")]
oem_honda dtc: P0300 -> [("Honda", "Random Misfire")]
```

Testlerde sentetik `TempTree` fixture'ları kullanılır (DBC 2 mesaj/4 sinyal
×2 + 1 bozuk; 3 OBDb repo: 2 geçerli + 1 bozuk; 2 Caruspex, 2 DTC JSON, 9
diğer dosya). Gerçek veri testi `data/honda` yoksa erken döner; normal birim
testleri `data/` ağacından bağımsızdır. DTC lookup testi `Honda`, `Acura`
(ayrı, eşlenmemiş) ve `Ford` fixture sözlükleriyle dolu bir `Auto9Db` kurar;
`honda`/`acura` marka kimliklerinin ikisinin de `["Honda"]`'ya eşlendiğini,
sonucun tek çift olduğunu ve Acura/Ford'un sızmadığını doğrular.

Değişen/eklenen dosyalar: `crates/openlaunch-core/src/oem_honda.rs` (yeni
içerik), `docs/gaps_honda.md` (yeni), `data/honda/**` (gitignored, 217 dosya /
3.316.835 B). Paylaşılan dosya değiştirilmedi.

---

## 7. Gap listesi ve engeller

| # | Eksik | Durum | Etki / not |
| :---: | :--- | :--- | :--- |
| 1 | Honda/Acura ECU JSON / ddt4all projesi | **0** — `BLOCKED-USER-SEARCH` | `data/ddt4all/` 185 proje girdisi / 5.674 ECU JSON içinde Honda/Acura yok; ECU DID/rutin/aktüatör tanımı yok; `ecu-json` / `oem-search` bu markalar için boş. |
| 2 | ODX/PDX / HDS `.ddb` | **0** — `BLOCKED-USER-SEARCH` | Honda HDS/i-HDS kapalı kaynak ticari yazılım; `.ddb`/kurulum ikilileri kopyalanmadı, kullanılmadı. Kamuya açık lisanslı Honda/Acura ODX/PDX bulunamadı. |
| 3 | Acura DTC sözlüğü (Automotive-9 / resolver / TR) | **KISMİ** — Honda sözlüğü var | Automotive-9'da yalnız `Honda` (365 normalize kod) var; `acura` marka kimliği Honda'ya eşlenir, ayrı Acura sözlüğü yok. Yerelde 4 DTC JSON + 2 TXT + 2 TSV (689 ham kayıt, §3.4) var; hiçbiri `dtc_resolver`/paylaşılan sözlüğe işlenmedi (paylaşılan dosyalar bu iş paketinde yasak), dedupe/TR çevirisi yok. OBDex 9.533 genel kayıt marka bağımsız. |
| 4 | DID / rutin / aktüatör / seed-key parametreleri | **0** (yapılandırılmış) | `seedkey.rs`'de `honda` algo (`HondaAlgo1`) var; ECU başına xor/mul/mod parametre tablosu yok. `functions.rs`/`actuation.rs` 21 guided + 10 actuation simülatör rayı; Honda/Acura rutin/aktüatör verisi yok. |
| 5 | CAN/DBC kapsamı | Kısmi | 32 opendbc DBC parse edilir (24 dolu: 119 mesaj / 684 sinyal; 8 IMPORT-only sınıf 0/0); CAN FD/common dosyası sarmalayıcı; ddt4all/body/powertrain ECU tanımları ve CAN FD sinyal içeriği yok; DBC'ler sinyal decode içindir, UDS/DID/rutin tanımı değildir. |
| 6 | OBDb model kapsaması | Kısmi | 40 repo (34 dolu, 6 boş). Honda e, Brio, M-NV, WR-V, eNP2, Acura-CL boş; S660, NSX, Amaze, BR-V, e:Ny1 için özel repo yok; `generations.yaml` `Acura` ve `Honda` repolarında eksik. |
| 7 | EV/şarj verisi (Honda e, e:Ny1, Prologue, ZDX) | Kısmi | e:Ny1 için Iternio/Caruspex PID'leri (batarya akım/sıcaklık) var; Honda e OBDb repo boş; Prologue/ZDX Ultium tabanlı, ayrı BMS/şarj DID/aktüatör tanımı yok; `HondaDiagnosticSuite` HDS türevi olduğu ve kapalı veri içerdiği için kullanılmadı. |
| 8 | Gerçek araç doğrulaması | **BLOCKED-HARDWARE** | Gerçek adaptör/araç koşusu yok; simülatör ve parse testleriyle sınırlı. |
| 9 | Lisans / köken riski | Dikkat | OBDb CC-BY-SA-4.0 (atıf/zorunlu paylaşım); AGPL-3.0 (Libre), GPL-2.0 (dsoprea), Apache-2.0 (Iternio), MIT (opendbc, Caruspex, kierandrewett, parhipov, driveforgelabs); veri lokal/gitignored, lisans dosyaları yanında; kamu dağıtımından önce lisans uyumu netleştirilmeli. |
| 10 | Katalog vs veri eşlemesi | Bilinçli | OBDb'deki bazı repolar (Acura-CL/CSX/TL/TSX, Honda-Crosstour/Element/Prelude/S2000/Shuttle/eNP2/M-NV) katalogda ayrı aile değil; veri yine `data/honda/obdb` altında taranır. Katalog hedef aileler + Tier B kapsamına odaklıdır. |

---

## 8. 2. tur arama notları (eksik ECU JSON / ODX / PDX / DTC / seed-key)

İkinci turda GitHub repo/tree aramaları ve doğrudan tree incelemeleri yapıldı
(`gh api search/repositories`, `gh api repos/.../git/trees`); bulunan adaylar
ve neden kullanılmadığı:

| Repo / commit | Bulgu | Neden kopyalanmadı |
| :--- | :--- | :--- |
| `petrpatek/obd2-mcp-server` · `03d351e7cc33c0985ca816716273804d9bb24bfc` | `src/obd2_mcp/dtc_db/{honda,acura}/{codes,index,procedures,submodels}.json` (Honda ~261 KB, Acura ~261 KB; prosedür/submodel metinleri) | Repo lisansı **yok**; lisanssız çoğaltma riski nedeniyle indirilmedi |
| `peyo/dtc-and-vin-data` · `91c6aaa952b5806b00cd5e1aeecfb5099ba1d2a8` | `dtc/p/honda.json` 6.317 B + `dtc/p/per_manufacturer/honda.json` 7.427 B | Lisans **yok**; indirilmedi |
| `huhwhatbruh/HondaDiagnosticSuite` · `ca33524153fda4e8312ebf6d331814d04ba98da0` | GPL-3.0; "dealer-level Honda diagnostics", 36.000 Honda DTC + araç veritabanı `hondascan/data/hondascan.db` **21.090.304 B** (şifreli/DB kopyası); README verinin Honda'nın HDS teşhis verisinden türetildiğini açıkça söylüyor; `src/seedkey.rs` public kaynakta anahtar hesaplamıyor (`None`/0) | Kapalı HDS verisinden türetilmiş 21 MB veritabanı; prompt "closed HDS/i-HDS binaries not used" ve veri bütçesi (<12 MB tercih) nedeniyle kullanılmadı/indirilmedi; yalnız araştırma notu |
| `kerpz/ArduinoHondaOBD` · (lisans yok) | Honda OBD PID/ELM çeviri kodu (194 yıldız) | Lisans **yok**, kod ağırlıklı; veri olarak kullanılmadı |
| `kerpz/ArduinoHondaUNI` · (lisans yok) | Honda OBD protokolü Arduino kodu | Lisans **yok**, kod; kullanılmadı |
| `yzhang10/Acura-MDX-OBD2` · (lisans yok) | Acura MDX CAN bus araştırması | Lisans **yok**; kullanılmadı |
| `raayyymond/accord-eps-torque-mod` (GPL-3.0) | Accord EPS firmware modu | Teşhis verisi değil, firmware modu; kullanılmadı |
| `sophienyaa/Honda-Motorcycle-Dash` (GPL-3.0), `sylwek1234/Honda-Diagnostic-Tool` (GPL-3.0) | Honda motosiklet HDS/K-Line araçları | Otomobil değil, motosiklet; kapsam dışı |
| `iDoka/awesome-automotive-can-id` · `07da73e39f2559f901698cd85ea4b14cb61bf528` | CC0-1.0 CAN ID koleksiyonu; tree'de Honda/Acura dosyası **yok** | Veri yok; indirilmedi |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0; 678 blob; Honda e batarya tanımı **yok** | Honda/Acura yolu yok; 0 indirildi |
| `HaulLogic/obd2-core` · `8470fdc625f94b503b8db6d989bd89df8ca91c49` | 168 blob; Honda verisi yok | 0 indirildi |
| `abasheer-rion/opendiag` · `479c92d5ddaf66e2f9647ca628bef0e774474566` | Apache-2.0; Honda/Acura DTC dosyası yok | 0 indirildi |

Sonuç: Honda/Acura için **kamuya açık, lisanslı, genel geçer bir UDS ECU
DID/rutin/aktüatör veri tabanı veya ODX/PDX bulunamadı**; `seedkey.rs`'deki
`honda` algo (HondaAlgo1) dışında açık lisanslı yeni bir Honda seed-key
parametre tablosu yok. Bulunan lisanssız DTC kümeleri ve HDS türevi 21 MB
veritabanı bilinçli olarak dışarıda bırakıldı.

---

## 9. Kullanıcı deep-search prompt'u (PLAN §10.7)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı; lisans bilgisiyle) döndür.

Marka grubu: Honda / Acura (WP4 marka #11)
Öncelikli modeller:
- Honda Tier A: Civic FD/FB/FC/FE (2006–2025), City (2009–2025), Jazz/Fit
  (2008–2025), HR-V (2015–2025), CR-V (2007–2025), Accord (2008–2022),
  Insight (2009–2022), ZR-V (2022–2025)
- Honda Tier B: Civic Type R (FK2/FK8/FL5, 2015–2025), e (2020–2023),
  e:Ny1/e:NP1 (2023–2025), Prologue (2024–2025), CR-Z (2010–2016), S660
  (2015–2022), BR-V (2016–2025), Brio/Amaze (2011–2025), Pilot (2008–2025),
  Odyssey (2008–2025), Ridgeline (2008–2025), Clarity (2017–2021)
- Acura Tier A: Integra (2022–2025), TLX (2014–2025), MDX (2007–2025),
  RDX (2006–2025)
- Acura Tier B: ZDX (2023–2025), NSX (2016–2022)
Elimizde olanlar:
- data/honda/opendbc: 32 DBC (commaai/opendbc MIT; 32/32 parse; 24 dolu → 119
  mesaj / 684 sinyal; 8 IMPORT-only sarmalayıcı 0/0)
- data/honda/obdb: 40 OBDb repo (CC-BY-SA-4.0; 40 default.json parse; 34 dolu,
  6 boş → 2.679 komut / 5.822 sinyal; Acura 11 + Honda 29)
- data/honda/caruspex: 7 CSV + LICENSE (MIT; Honda/Acura ECU/araç/şekil
  listeleri, e:Ny1 PID CSV)
- data/honda/dtc: 4 DTC JSON + 2 TXT + 2 TSV + lisanslar (689 ham kayıt; MIT,
  AGPL-3.0, GPL-2.0 karışık; dedupe/entegrasyon yok)
- data/honda/pids: parhipov Honda/Acura araç tanımı (2 marka, 14 model),
  Iternio ev-obd-pids honda/eny1.json (Apache-2.0)
- data/automotive9: 10 marka / 31.268 kod; Honda 365 normalize kod (367 ham −
  2 bozuk); Acura ayrı sözlük YOK
- data/ddt4all: 185 proje girdisi / 5.674 ECU JSON; Honda/Acura YOK
Aranan eksikler (BLOCKED-USER-SEARCH):
1. Honda/Acura ECU tanım dosyaları: ddt4all uyumlu ECU JSON/XML, DID listeleri
   (0x22 okuma), rutin kontrolleri (0x31), aktüatör testleri (0x2F/0x31),
   güvenlik erişimi (0x27) tanımları — özellikle Tier A modeller (Civic
   FD/FB/FC/FE, City, Jazz/Fit, HR-V, CR-V, Accord, Insight, ZR-V; Acura
   Integra, TLX, MDX, RDX) ve Tier B (Civic Type R, e, e:Ny1, Prologue, ZDX,
   CR-Z, S660, BR-V, Brio/Amaze, Pilot, Odyssey, Ridgeline, Clarity, NSX).
2. ODX/PDX veya açık lisanslı Honda/Acura tabanlı veri setleri (HDS/i-HDS
   ikilileri, lisans anahtarları, HDS'ten çıkarılmış kapalı veritabanları
   kopyalanmamalı; yalnız yasal ve lisansa uygun kamu kaynakları).
3. Honda/Acura DTC sözlüğü: marka/model bazlı DTC JSON/CSV/TSV, description +
   sistem + model/yıl eşleşmesi; özellikle Acura'ya özel kodlar ve eksik Honda
   kodları (Automotive-9'da 365 kod); mümkünse Türkçe açıklamalar (Automotive-9
   veya OBDex formatında); mevcut 689 ham kaydın dedupe/doğrulama kaynakları.
4. Seed-key / SecurityAccess: Honda/Acura ECU'ları için `HondaAlgo1`
   (`xor/mul/mod`) parametre tabloları (ECU/kod başına) veya açık lisanslı
   ek algoritmalar; lisanssız/tersine mühendislik kısıtı olmayan kaynaklar.
5. Topluluk PID/Torque/telemetry setleri: Civic FC/FE, City, Jazz/Fit GK/GR,
   HR-V, CR-V RW/RT, Accord, Insight ZE2/ZE4, e:Ny1 (batarya/SOH/şarj),
   Honda e, Prologue/ZDX (Ultium), Civic Type R, CR-Z, BR-V, Brio/Amaze,
   Pilot/Odyssey/Ridgeline; Acura Integra/TLX/MDX/RDX/ZDX/NSX (commit-pinli,
   lisanslı CSV/JSON; lisanssız olanlar işaretlenmeli).
Aranacak kaynak türleri: GitHub/GitLab repoları (code search: honda ecu json,
honda did list, honda routine json, honda odx, acura odx/pdx, honda seed key,
honda 18DA10F1 DID, honda civic pid csv, honda eny1 pid, honda e battery pid,
acura tlx mdx rdx pid, honda dtc json), ddt4all/OpenVehicleDiag/Caruspex tarzı
topluluk veri tabanları, OBDb yeni repoları, forum ekleri (CivicX, DriveAccord,
CR-V Owners Club, Honda Insight Forum, AcuraZine vb. — kalıcı URL + lisans
notu ile), servis dokümanları/parça numaraları (ör. 18DA..F1 adresleri),
OBDex/TR kaynakları, açık lisanslı tez/araştırma raporları.
Arama ipuçları: "honda" "did" "0x22" json; "honda" "routine" "0x31"; "acura"
"ecu" "did"; "honda" "18DA10F1"; "honda" "seed key" "xor" "mul" "mod";
"honda civic" "torque" csv; "honda eny1" pid; "honda e" battery pid; "acura
mdx" obd pid; "honda" "dtc" json; "honda" "odx"/"pdx". Kapalı kaynak HDS/
i-HDS kurulum dosyaları, lisans anahtarları veya izinsiz OEM veri tabanı
kopyalarını önerme.
Beklenen çıktı formatı: her kaynak için URL + commit/tarih + lisans + dosya
türü + ilgili model/ECU + bayt boyutu + içerik özeti + indirilebilir ham
dosya/bağlantı; bulunamayanlar için "bulunamadı" notu; lisansı belirsiz
kaynaklar açıkça "lisanssız/izin gerekli" olarak işaretlenmeli.
```

---

## 10. Sıradaki marka

Sıradaki WP4 markası **#12 Mitsubishi** (`wt-mitsubishi`). Bu iş paketinde
`data/mitsubishi` ve Mitsubishi ile ilgili hiçbir dosyaya dokunulmadı; paralel
worktree yalnız `data/mitsubishi` altında çalışır. Honda/Acura verisi
`data/honda/` altında izole tutuldu; `data/bmw`, `data/nissan` gibi diğer
worktree dizinlerine yazılmadı.

---

## Ek A — OBDb repo commit pinleri (40 repo)

Biçim: `Repo | commit | default.json bayt | komut / sinyal | parse | generations.yaml`
(`EMPTY` = parse edildi, 0 komut/0 sinyal; `ok` = dolu; `yok` = dosya upstream'de
yok). Tüm repo'lar `https://raw.githubusercontent.com/OBDb/<Repo>/<commit>/...`
URL'siyle indirildi; lisans CC-BY-SA-4.0 (`LICENSE` her repo altında).
Toplam 40 repo / 158 dosya / 2.706.711 B; `default.json` 40 dosya /
1.709.070 B; `generations.yaml` 38 dosya / 115.453 B; `README.md` 40 dosya /
76.388 B; `LICENSE` 40 dosya / 805.800 B.

| Repo | Commit | default.json (B) | Komut / sinyal | Parse | generations.yaml |
| :--- | :--- | ---: | ---: | :--- | :--- |
| `Acura` | `f70f757f01ae1cd03c6d395907a18163dc636443` | 190518 | 303 / 614 | ok | yok |
| `Acura-CL` | `5928e7aa35677e786870afe1d66a5244295c5b22` | 381 | 0 / 0 | EMPTY | var |
| `Acura-CSX` | `97bc4c830a5eb6df0eab621d802aeb5275bd3320` | 35384 | 34 / 178 | ok | var |
| `Acura-ILX` | `8f47d1a60de09d5b3f4a58db4b66ab30b693baac` | 51030 | 34 / 268 | ok | var |
| `Acura-Integra` | `158ad59f76b5ebf27f6cb2ca0366e3600f8ef986` | 13735 | 22 / 48 | ok | var |
| `Acura-MDX` | `c7ca5206b3f11395871181533a405bf4821ce037` | 30288 | 47 / 119 | ok | var |
| `Acura-RDX` | `d1bae3b18afc0de1648304a703716f31821e624f` | 29568 | 48 / 123 | ok | var |
| `Acura-TL` | `ad748288bb729841935bf22bbacd4ea8bcd30fb7` | 18039 | 32 / 84 | ok | var |
| `Acura-TLX` | `248158a6dcc5cebe4a2a596fc1e7e5ecbe5199ea` | 17224 | 26 / 59 | ok | var |
| `Acura-TSX` | `4b8cd2117b10c30db8579ed4a88bcd6f2e2e70dc` | 26942 | 49 / 116 | ok | var |
| `Acura-ZDX` | `cb06090cd52a64f6b1f0726fb7a8cfe62a9f372b` | 9347 | 25 / 30 | ok | var |
| `Honda` | `a82fd613e08ceb977ec4f4c57dcd8c97539bdddb` | 191642 | 303 / 615 | ok | yok |
| `Honda-Accord` | `6ab81c8701e57744be2b70a58bac4414dc39b12f` | 126210 | 243 / 282 | ok | var |
| `Honda-Accord-Hybrid` | `91ba275837fe70687f87e2daaf698b9bfff4c7be` | 36281 | 36 / 160 | ok | var |
| `Honda-Brio` | `e95c89c8ae281e0df7db5c22c03d6e151ecb9f7b` | 381 | 0 / 0 | EMPTY | var |
| `Honda-City` | `a8daec10d073da24c4c18df3615aad81323fd1e3` | 8554 | 17 / 35 | ok | var |
| `Honda-Civic` | `722ae73df7a6f2709a03c0ea6b6e3945a232d556` | 160946 | 266 / 437 | ok | var |
| `Honda-Clarity` | `ba5bc4ea8a8d9331c083c081a7912bdc7e21cc01` | 62870 | 57 / 304 | ok | var |
| `Honda-CR-V` | `6b8bdb2e624e0ee92be98a2e49d9c54ae2027942` | 25127 | 41 / 93 | ok | var |
| `Honda-CR-V-Hybrid` | `ff1f50db0680933ad8ee8e709222cebe1ef191fd` | 61674 | 53 / 296 | ok | var |
| `Honda-CR-Z` | `dbf442e58e905d887c4dc89b9af3ccf1373246e1` | 17533 | 30 / 61 | ok | var |
| `Honda-Crosstour` | `07f18d7c7d07a5d4c0e0502b21029ea890462262` | 12742 | 21 / 58 | ok | var |
| `Honda-e` | `d7619fb5f385a758970f1f04283f5d60556809a5` | 381 | 0 / 0 | EMPTY | var |
| `Honda-Element` | `f1daec60db0ef7e62d56b2955e2eadd39029f6f0` | 26424 | 44 / 108 | ok | var |
| `Honda-eNP2` | `7407f7159da3753fad7fa83e627805897b33dec0` | 381 | 0 / 0 | EMPTY | var |
| `Honda-Fit` | `19fb641ad42a2bbdd704977161a997b2d3a63c35` | 139612 | 257 / 376 | ok | var |
| `Honda-HR-V` | `ff7538d4397bc632be9a552c83a468d05e56ca8f` | 24300 | 40 / 101 | ok | var |
| `Honda-Insight` | `6a591d804513cce07adb8c4147ab499478bc66fe` | 39710 | 43 / 174 | ok | var |
| `Honda-Jazz` | `eb87458a0b4cbbe7d2836f04b769edc4445bc29d` | 17015 | 32 / 70 | ok | var |
| `Honda-M-NV` | `888b6f155cdfa954a7301f3cbee0072e9383e8a3` | 381 | 0 / 0 | EMPTY | var |
| `Honda-Odyssey` | `74d2a10b29e228c8c43a120e46ebbadc54bae444` | 29379 | 46 / 110 | ok | var |
| `Honda-Passport` | `fd429a774355837617b342c550cf8457d4d07ce1` | 57049 | 107 / 129 | ok | var |
| `Honda-Pilot` | `886c26afb718827bf788a9bbe9a6e0725eaebe0f` | 136827 | 254 / 333 | ok | var |
| `Honda-Prelude` | `611f7739f6fbe2636f0cd38c2e8dfe9e709e8313` | 31139 | 23 / 139 | ok | var |
| `Honda-Prologue` | `70b768b3a1230d74f919a3e0fa5a53658aeed0f9` | 10040 | 25 / 30 | ok | var |
| `Honda-Ridgeline` | `652d474c3e4cae32a627edacae13c9137f66567c` | 19998 | 34 / 73 | ok | var |
| `Honda-S2000` | `b0eda347170d884ac35e6e40193c6ff1ea5de5f7` | 4551 | 8 / 17 | ok | var |
| `Honda-Shuttle` | `7aa62b30a2cf55e6cecff73216a990dbe4a9a974` | 9794 | 18 / 42 | ok | var |
| `Honda-WRV` | `ca1b485635600b269dd459d4fd1e2e5d54edec9a` | 381 | 0 / 0 | EMPTY | var |
| `Honda-ZR-V` | `bfb4faa7eb60958b5edc7abf603d74d8f2ce6f7f` | 35292 | 61 / 140 | ok | var |

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/honda` -> `main` merge (`lib.rs` çakışması `oem_bmw` + `oem_honda` birlikte çözüldü); ana ajan CLI/MCP entegrasyonu: `oem-honda <dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-honda` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-honda data/honda` -> `models_total=26` (12 Tier A + 14 Tier B; honda 20 [8 A + 12 B], acura 6 [4 A + 2 B]); `sources`: 32 DBC -> 119 mesaj / 684 sinyal, 8 Caruspex, 40 OBDb repo -> 2.679 komut / 5.822 sinyal, 4 DTC JSON, 133 diğer (217 dosya / 3,16 MiB).
  - `oem-honda data/honda dtc P1253 data/automotive9` -> `count=1`, `manufacturer=Honda`, `description="VTEC System Circuit Fault"` (Automotive-9 `Honda` 365 normalize kod; P0300 -> "Random Misfire").
- Toplam ana dal testleri: **329 core + 40 CLI** yeşil.


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak — `WP7`):** `data/honda/dtc/` (14 dosya / 105 KB) ve `data/honda/pids/` (4 dosya / 30 KB) ortak parser'a bağlanacak.
- **Doğrulanmış yeni GitHub kaynakları (`WP8`):**
  - `https://github.com/huhwhatbruh/HondaDiagnosticSuite` (20.09 MB, GPL-3.0): Rust tabanlı açık kaynak Honda diyagnostik aracı (GD101 J2534 referansı).
- **Kesin sınır (`BLOCKED-HARDWARE`):** Honda HDS kapalı servis/kalibrasyon rutinleri fiziksel araçta Y-splitter ile yakalanacaktır.
