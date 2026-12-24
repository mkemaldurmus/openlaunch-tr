# WP4 — Ford / Mazda Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/ford` (`/home/kemal/Desktop/wt-ford`) ·
Kod: `crates/openlaunch-core/src/oem_ford.rs` (yeni) · Lokal veri: `data/ford/`
(gitignored, toplam **124 dosya / 4.226.887 bayt ≈ 4,03 MiB**; 5 MB tercih
hedefinin ve 40 MB bütçesinin altında). Hiçbir paylaşılan dosya değiştirilmedi;
`git add/commit/push/merge` yapılmadı, hiçbir repo klonlanmadı.

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| Ford/Mazda ddt4all projesi | **0** (lokal `data/ddt4all/` yalnız Renault 132, Dacia 17, Nissan 20, Mercedes/Daimler 6, Lada 4 projeleri; Ford/Mazda yok) |
| Ford/Mazda ECU JSON / ddt4all `ecu-json` | **0** |
| Ford/Mazda ECU tanım dosyası (ODX/PDX/`.clb`/As-Built) | **0** |
| Opendbc Ford/Mazda DBC | Lokal veri yoktu |
| Caruspex Ford/Mazda CSV | Lokal veri yoktu |
| OBDb Ford/Mazda signalset | Lokal veri yoktu (yalnız `data/obdb/Nissan-Leaf`) |
| Automotive-9 `Ford` | **3.315 DTC** (mevcut `data/automotive9/Ford.json`, 215.828 B) |
| Automotive-9 `Mazda` | **YOK** (`data/automotive9/` 10 dosya: AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen; Mazda dosyası ve `brand_manufacturers("mazda")` eşlemesi yok) |
| OBDex genel DTC | 9.533 kayıt (marka bağımsız; Ford/Mazda özel sözlük değil) |
| Rehberli fonksiyon / actuation | 21 guided + 10 actuation yalnız simülatör/ddt4all/ODX rutinleri; Ford/Mazda rutin verisi yok |
| Statik `ford` marka paketi | `brands.rs` içinde 9 ECU'lu simülasyon profili (PCM, ABS, BCM 0x726, şanzıman, airbag, gösterge, EPS, HVAC, park sensörü) + 2 örnek DTC; gerçek DID/rutin verisi değil |
| FORScan / As-Built | FORScan **kapalı kaynak** ticari araç; ikilisi/kod kopyalanmadı, veri kaynağı olarak kullanılmadı |

### 1.2 Bu iş paketiyle gelenler

- `oem_ford.rs` içinde **22 model ailesi** (hedef ≥12 Tier A, toplam ≥18):
  **12 Tier A** (Ford 8 + Mazda 4) + **10 Tier B** (Ford 5 + Mazda 5), 2 marka
  (`ford`, `mazda`). Girdiler yalnız açıklayıcı metadata (id, marka, model,
  yıllar, platform, tier); hiçbir CAN ID/DID/DTC/rutin uydurulmadı.
- `scan_ford_dir("data/ford")` gerçek tarama: **11 `.dbc` (tamamı parse →
  993 mesaj / 7.954 sinyal)**, **9 Caruspex dosyası**, **22 OBDb repo
  (5.016 komut / 5.477 sinyal; 22/22 `default.json` parse)**, **7 DTC JSON**,
  **75 diğer dosya**.
- `ford_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak sayıları
  (deterministik JSON; marka sırası `ford`, `mazda`).
- `ford_dtc_lookup`: `ford` + `mazda` marka kimlikleri için
  `automotive9::brand_manufacturers` üzerinden `lookup_named` (bugün yalnız
  `ford → Ford`; dedupe, sıra korumalı); `Auto9Db::manufacturer_codes("Ford")`
  = **3.315**.
- Opendbc Ford/Mazda DBC (11), Caruspex Ford/Mazda CSV/çeviri (9), OBDb
  Ford/Mazda signalset (22 repo × 4 dosya), DTC JSON'ları (4 sağlayıcı, 7 dosya)
  ve `HaulLogic/obd2-core` Ford Power Stroke spec'i lokal `data/ford/` altına
  seçmeli indirildi (ledger §2).

### 1.3 Mevcut repo yetenekleri (Ford/Mazda ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| Salt-okunur DBC reader + sinyal decode | `dbc.rs` | `DbcDatabase::parse`, `BO_`/`SG_`; `NS_` içindeki `BO_TX_BU_`/`SG_MUL_VAL_` atlanır; 11/11 Ford/Mazda DBC parse (993 mesaj / 7.954 sinyal) |
| OBDb Mode-$22/$21 importer | `obdb.rs` | `ObdbFile::parse`; 22/22 Ford/Mazda `default.json` parse (5.016 komut / 5.477 sinyal); canlı okuma yolu yalnız simülatör/fixture testli |
| Automotive-9 DTC sözlüğü | `automotive9.rs` + `data/automotive9/` | `ford` → `Ford` 3.315 kod; `mazda` eşlemesi yok; `ford_dtc_lookup` iki marka kimliğini de tarar |
| DTC resolver | `dtc_resolver.rs` | `ford` için `--auto9` tek üretici (`Ford`) döner; aile zinciri yok (`family_chain("ford")` boş); Mazda kapsam dışı |
| OBDex genel DTC | `obdex.rs` | 9.533 kayıt; Ford/Mazda'ya özel DTC açıklaması/çevirisi değil |
| Statik marka paketi | `brands.rs` | `ford` 9 ECU simülasyon profili; gerçek tanım değil |
| ODX/PDX parser | `odx.rs` | Mevcut; Ford/Mazda ODX/PDX dosyası yok |
| Modül tarayıcı / health | `health.rs` | `--bus auto` HS/MS-CAN sweep + STP53; Ford MS-CAN adlandırılmış modül profili yok (PLAN Faz 3 partial) |

### 1.4 `FORD_MODELS` katalogu (22 model ailesi)

| id | Marka | Model | Yıllar | Platform | Tier |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `ford-fiesta` | ford | Fiesta | 2002–2023 | B2/B3 | A |
| `ford-focus` | ford | Focus Mk2–Mk4 | 2004–2025 | C1 / C2 | A |
| `ford-mondeo` | ford | Mondeo Mk4–Mk5 | 2007–2022 | EUCD | A |
| `ford-kuga` | ford | Kuga | 2008–2025 | C1 / C2 | A |
| `ford-puma` | ford | Puma | 2019–2025 | B2E | A |
| `ford-transit-tourneo` | ford | Transit / Tourneo | 2006–2025 | V347 / V363 | A |
| `ford-transit-courier-connect` | ford | Transit Courier / Connect | 2006–2025 | B2E / C1 | A |
| `ford-ranger` | ford | Ranger | 2006–2025 | T6 | A |
| `ford-mustang` | ford | Mustang | 2005–2025 | S197 / S550 / S650 | B |
| `ford-f-150` | ford | F-150 | 2006–2025 | P221 / P552 / P702 | B |
| `ford-mustang-mach-e` | ford | Mustang Mach-E | 2020–2025+ | GE1 | B |
| `ford-explorer-ev` | ford | Explorer EV | 2024–2025+ | MEB | B |
| `ford-f-150-lightning` | ford | F-150 Lightning | 2022–2025+ | P702 Electric | B |
| `mazda-3` | mazda | Mazda 3 | 2003–2025 | BK/BL / BM/BP (SkyActiv) | A |
| `mazda-6` | mazda | Mazda 6 | 2002–2025 | GG/GH / GJ/GL (SkyActiv) | A |
| `mazda-cx-5` | mazda | CX-5 | 2012–2025 | KE/KF (SkyActiv) | A |
| `mazda-cx-30` | mazda | CX-30 | 2019–2025 | CX-30 (SkyActiv) | A |
| `mazda-mx-5` | mazda | MX-5 | 2005–2025 | NC / ND (SkyActiv) | B |
| `mazda-mx-30` | mazda | MX-30 | 2020–2025 | CX-30-based (SkyActiv / EV) | B |
| `mazda-cx-60` | mazda | CX-60 | 2022–2025 | SkyActiv Multi-Solution (Large) | B |
| `mazda-cx-80` | mazda | CX-80 | 2024–2025 | SkyActiv Multi-Solution (Large) | B |
| `mazda-cx-90` | mazda | CX-90 | 2023–2025 | SkyActiv Multi-Solution (Large) | B |

Marka dağılımı: `ford` 13 (8 A + 5 B), `mazda` 9 (4 A + 5 B). Toplam
**22 = 12 Tier A + 10 Tier B**. PLAN §10.3 Ford/Mazda satırındaki tüm hedef
aileler Tier A kapsamındadır; F-150/Mustang/MX-5 opsiyonelleri ve yeni EV/niş
aileler Tier B'dedir. (Ford Couriers, PLAN'da "Courier/Connect" olarak tek
kalemdir; katalogda `ford-transit-courier-connect` altında birleştirildi.)

---

## 2. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / gerçek sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com`
URL'leriyle yapıldı; hiçbir repo klonlanmadı, 100 MB üzeri indirme yok, en
büyük indirilen dosya 807.422 B (`ford_lincoln_base_pt.dbc`). `data/ford/`
toplamı **124 dosya / 4.226.887 B (≈4,03 MiB)**. Lisans dosyaları her kaynağın
altına kopyalandı. Lisansı belirsiz/NOASSERTION kaynaklarda proje kararı
(2026-12-24: kişisel/ticari olmayan kullanım, veri lokal ve gitignored)
geçerlidir; FORScan gibi kapalı kaynak ikililer kopyalanmadı.

URL biçimi: `https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<path>`.

### 2.1 `commaai/opendbc` — MIT · commit `dfc2b59919384371df3ae7fcd931f86515ea9c77` (master)

Lokal kök: `data/ford/opendbc/` (`opendbc/dbc/<dosya>` + `LICENSE`).
Toplam **12 dosya / 1.693.933 B**; 11/11 DBC parse → **993 mesaj / 7.954 sinyal**.

| Upstream path (`opendbc/dbc/…` hariç `LICENSE`) | Lokal yol | Boyut (B) | Parse (mesaj / sinyal) |
| :--- | :--- | ---: | ---: |
| `opendbc/dbc/FORD_CADS.dbc` | `data/ford/opendbc/opendbc/dbc/FORD_CADS.dbc` | 215.720 | 81 / 811 |
| `opendbc/dbc/FORD_CADS_64.dbc` | `data/ford/opendbc/opendbc/dbc/FORD_CADS_64.dbc` | 484.651 | 81 / 1.881 |
| `opendbc/dbc/ford_cgea1_2_bodycan_2011.dbc` | `data/ford/opendbc/opendbc/dbc/ford_cgea1_2_bodycan_2011.dbc` | 49.588 | 102 / 829 |
| `opendbc/dbc/ford_cgea1_2_ptcan_2011.dbc` | `data/ford/opendbc/opendbc/dbc/ford_cgea1_2_ptcan_2011.dbc` | 69.133 | 143 / 1.164 |
| `opendbc/dbc/ford_fusion_2018_adas.dbc` | `data/ford/opendbc/opendbc/dbc/ford_fusion_2018_adas.dbc` | 14.069 | 64 / 256 |
| `opendbc/dbc/ford_fusion_2018_pt.dbc` | `data/ford/opendbc/opendbc/dbc/ford_fusion_2018_pt.dbc` | 4.914 | 14 / 67 |
| `opendbc/dbc/ford_lincoln_base_pt.dbc` | `data/ford/opendbc/opendbc/dbc/ford_lincoln_base_pt.dbc` | 807.422 | 331 / 2.150 |
| `opendbc/dbc/mazda_2017.dbc` | `data/ford/opendbc/opendbc/dbc/mazda_2017.dbc` | 29.344 | 102 / 515 |
| `opendbc/dbc/mazda_3_2019.dbc` | `data/ford/opendbc/opendbc/dbc/mazda_3_2019.dbc` | 14.180 | 59 / 246 |
| `opendbc/dbc/mazda_radar.dbc` | `data/ford/opendbc/opendbc/dbc/mazda_radar.dbc` | 1.586 | 9 / 18 |
| `opendbc/dbc/mazda_rx8.dbc` | `data/ford/opendbc/opendbc/dbc/mazda_rx8.dbc` | 2.267 | 7 / 17 |
| `LICENSE` | `data/ford/opendbc/LICENSE` | 1.059 | — (MIT) |

Not: `opendbc/dbc/generator/ford/FORD_CADS_64.sh` (kod üreteci, 165 KB) ve
`opendbc/car/ford|mazda/*` Python kaynak dosyaları veri olmadığı için
indirilmedi; repo 44 MB olduğundan klonlanmadı.

### 2.2 `SenseiIssei/Caruspex` — MIT · commit `f1643d7dd8c2cf26452d377c872a14adf5bdba1d` (main)

Lokal kök: `data/ford/caruspex/`. Toplam **9 dosya / 35.326 B**.
`ecus/ford.csv` 48 veri satırı (Ford/Lincoln CAN modül adres listesi; kaynak
notları sütununda), `ecus/mazda.csv` 19 satır, `opendbc-ford.csv` 9 satır,
`pids/mazda-6e.csv` 10 satır (Mazda 6e EV PID'leri), `translations/` altındaki
dosyalar Caruspex'in TR/kaynak arayüz–DTC etiket dizgileri (Automotive-9 DTC
sözlüğü DEĞİL; `c-dtcford62-*`, `c-mazda-6e-*` anahtarları).

| Upstream path | Lokal yol | Boyut (B) |
| :--- | :--- | ---: |
| `LICENSE` | `data/ford/caruspex/LICENSE` | 1.068 |
| `data/ecus/ford.csv` | `data/ford/caruspex/ecus/ford.csv` | 5.482 |
| `data/ecus/mazda.csv` | `data/ford/caruspex/ecus/mazda.csv` | 2.755 |
| `data/opendbc/opendbc-ford.csv` | `data/ford/caruspex/opendbc-ford.csv` | 1.569 |
| `data/pids/mazda-6e.csv` | `data/ford/caruspex/pids/mazda-6e.csv` | 2.481 |
| `translations/source/core_dtcford62.json` | `data/ford/caruspex/translations/source/core_dtcford62.json` | 14.438 |
| `translations/source/core_mazda-6e.json` | `data/ford/caruspex/translations/source/core_mazda-6e.json` | 409 |
| `translations/tr/core_dtcford62.json` | `data/ford/caruspex/translations/tr/core_dtcford62.json` | 6.928 |
| `translations/tr/core_mazda-6e.json` | `data/ford/caruspex/translations/tr/core_mazda-6e.json` | 196 |

Not: `data/dtcs/` altında Ford/Mazda CSV'si yok (yalnız `uncertain.md`);
`shapes/` (us_ford_gm.csv 249.594 B, world_ford.csv 125.390 B, world_mazda.csv
45.291 B) ve `vehicles/` (23–41 KB) diyagnostik veri olmadığı için indirilmedi.
Opencode 261 MB repo klonlanmadı.

### 2.3 OBDb organizasyonu — CC-BY-SA-4.0 · 22 repo (her biri kendi `main` commit'i)

Lokal kök: `data/ford/obdb/<Repo>/`. Her repo için **4 dosya** indirildi:
`signalsets/v3/default.json`, `generations.yaml`, `README.md`, `LICENSE`
(hepsi 20.145 B CC-BY-SA-4.0 lisans metni). Toplam **88 dosya / 2.212.956 B**;
22/22 `default.json` parse → **5.016 komut / 5.477 sinyal**. Tüm dosyalar için
URL tabanı `https://raw.githubusercontent.com/OBDb/<Repo>/<commit>/<path>`.
OBDb org taraması 954 repo döndürdü (51 Ford, 23 Mazda, 10 Lincoln); hedef
modeller + Tier B EV/niş için 14 Ford + 8 Mazda repo seçildi; hiçbir dosya
2 MB üzeri değildi (en büyük `default.json` 123.763 B).

| Repo | Commit | `default.json` / `generations.yaml` / `README.md` / `LICENSE` (B) | Toplam (B) | Komut / sinyal |
| :--- | :--- | :--- | ---: | ---: |
| `Ford-Explorer` | `b5380a17f2b45c075e3c196211f860c29a147e8b` | 98.024 / 7.193 / 1.835 / 20.145 | 127.197 | 295 / 312 |
| `Ford-F-150` | `fa8b0a78816071635531d7b03cdedc126fc7b0b8` | 55.038 / 5.958 / 1.826 / 20.145 | 82.967 | 159 / 167 |
| `Ford-F-150-Lightning` | `e3c04fa04ae6aa636948ee98fb64e54e5cda3fd4` | 49.648 / 1.207 / 1.856 / 20.145 | 72.856 | 152 / 165 |
| `Ford-Fiesta` | `639c1bf4f01ee77188be09a9256edecfd71cbd1d` | 66.126 / 6.214 / 1.829 / 20.145 | 94.314 | 211 / 222 |
| `Ford-Focus` | `e7bd3728fbd14937d24e6edd36b701e7d8ad2045` | 89.328 / 5.567 / 1.826 / 20.145 | 116.866 | 275 / 292 |
| `Ford-Kuga` | `3030861dc19a64432052c19028afadf9f82ed00f` | 96.875 / 3.228 / 993 / 20.145 | 121.241 | 316 / 334 |
| `Ford-Mondeo` | `d69ad243ef9ea966ba4638ee234924a97be2063a` | 80.092 / 2.536 / 1.829 / 20.145 | 104.602 | 246 / 262 |
| `Ford-Mustang` | `713fe7ac0ff593c492e87f41595b7bfabadc3431` | 99.837 / 5.963 / 1.832 / 20.145 | 127.777 | 304 / 321 |
| `Ford-Mustang-Mach-E` | `9c314e9ee0e74f9b0ec33a7ea2f376c440098b3d` | 59.195 / 2.226 / 1.853 / 20.145 | 83.419 | 169 / 188 |
| `Ford-Puma` | `df3df14255da2cf157b52cae0fbd02d62ad62ec1` | 63.791 / 2.774 / 2.080 / 20.145 | 88.790 | 206 / 220 |
| `Ford-Ranger` | `d1c7faca0b7264e74bb27b5189ea74e18d0eb8f5` | 82.173 / 6.977 / 1.829 / 20.145 | 111.124 | 260 / 274 |
| `Ford-Tourneo` | `3233e6fa56018ab4db2a6629cf287840a440aec2` | 84.917 / 426 / 1.832 / 20.145 | 107.320 | 289 / 303 |
| `Ford-Transit` | `1fb13b56ea6978ec2fb8d4c2a38b61769e62e2b1` | 123.763 / 6.504 / 1.832 / 20.145 | 152.244 | 376 / 398 |
| `Ford-Transit-Connect` | `0aed59e6235bfae9d2a53863d1b11236cc62a1cc` | 92.014 / 2.220 / 1.856 / 20.145 | 116.235 | 284 / 301 |
| `Mazda-3` | `5e792a32c77d8ca9da4586d196cbb215ca7f865c` | 98.474 / 8.181 / 1.817 / 20.145 | 128.617 | 260 / 327 |
| `Mazda-6` | `0bd7b9d3290957912e309a5d345bf3e61d6c061e` | 94.691 / 4.492 / 1.817 / 20.145 | 121.145 | 284 / 325 |
| `Mazda-CX-30` | `b95c1238223b85e3c225dc390afc4b5567336416` | 83.851 / 2.084 / 994 / 20.145 | 107.074 | 265 / 296 |
| `Mazda-CX-5` | `265de436be803015d70c7cb11b5093de7744d9dc` | 91.440 / 5.351 / 1.826 / 20.145 | 118.762 | 278 / 319 |
| `Mazda-CX-60` | `6c68752045a9c517dd7d472e784f0f192578201f` | 38.637 / 2.332 / 1.829 / 20.145 | 62.943 | 118 / 134 |
| `Mazda-CX-90` | `9c6b66e9de5fa21d10d82c4a9a3bee44a4daaec8` | 38.870 / 2.168 / 1.829 / 20.145 | 63.012 | 118 / 134 |
| `Mazda-MX-30` | `a9d8f3cf3c3db38689e3a40a19f177367655cccb` | 25.448 / 2.183 / 1.829 / 20.145 | 49.605 | 77 / 92 |
| `Mazda-MX-5` | `a7132db51501bb4308e748fdeb49b345e7601ae4` | 27.078 / 5.797 / 1.826 / 20.145 | 54.846 | 74 / 91 |

Notlar:
- `Ford-Explorer` repo'sunun `generations.yaml` dosyası 1990–2025 ICE nesillerini
  listeler (6. nesil 2020+); ayrı bir MEB tabanlı 2024 **Explorer EV** nesli /
  repo'su yoktur. `Ford-Tourneo` repo'su
  "Tourneo Custom and Tourneo Connect" (2012+); "Courier" adlı ayrı OBDb repo'su
  yoktur (Transit Courier için `Ford-Transit-Connect`/`Ford-Tourneo` kapsamı
  sınırlı). `Mazda-CX-80` repo'su yoktur (CX-60/CX-90 var).
- `Ford-Ranger` repo'sundaki ek `signalsets/v3/0000-2004.json` (644 B) ve
  `2005-2018.json` (3.788 B) indirilmedi; yalnız `default.json` alındı.
- Diğer Ford/Mazda repoları (Bronco, Escape, Edge, Expedition, F-250/350,
  Transit Custom, Focus ST/RS/Electric, Mazda 2/5/CX-3/CX-50/CX-7/CX-9,
  Mazdaspeed vb.) ve Lincoln repoları hedef dışı olduğu için indirilmedi.

### 2.4 DTC JSON sözlükleri (4 sağlayıcı, 7 JSON + 4 lisans)

Lokal kök: `data/ford/dtc/`. Toplam **11 dosya / 268.432 B**; tarayıcıda
`dtc_files=7` (JSON'lar sayılır, parse edilmez), lisanslar `other_files`.

| Kaynak / commit | Lisans | Upstream path | Lokal yol | Boyut (B) | Kayıt |
| :--- | :--- | :--- | :--- | ---: | ---: |
| `kierandrewett/obd` · `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | `dtc_codes/ford.json` | `data/ford/dtc/ford.json` | 64.069 | **863** (üst düzey kod→açıklama) |
| aynı | MIT | `dtc_codes/mazda.json` | `data/ford/dtc/mazda.json` | 7.873 | **139** |
| aynı | MIT | `LICENSE` | `data/ford/dtc/LICENSE` | 1.071 | — |
| `parhipov/OBDScanner` · `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/dtc/ford.json` | `data/ford/dtc/parhipov-ford.json` | 67.034 | **413** (`codes` → en/ru; kaynak Wal33D dtc-database MIT) |
| aynı | MIT | `core/data/dtc/mazda.json` | `data/ford/dtc/parhipov-mazda.json` | 34.987 | **233** |
| aynı | MIT | `LICENSE` | `data/ford/dtc/LICENSE-parhipov-obdscanner` | 1.071 | — |
| `Libre-Diagnosctic/libre-automotive-diagnostic` · `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | `assets/manufacturer_specific_dtc/ford.json` | `data/ford/dtc/libre-ford.json` | 9.776 | **154** (`{"dtcs":{…}}`) |
| aynı | AGPL-3.0 | `assets/manufacturer_specific_dtc/mazda.json` | `data/ford/dtc/libre-mazda.json` | 9.714 | **169** |
| aynı | AGPL-3.0 | `LICENSE` | `data/ford/dtc/LICENSE-libre-diagnostic` | 34.523 | — |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | `web_data/dtc/ford_machE_dtc.json` | `data/ford/dtc/battery-emulator-ford-mache.json` | 3.165 | **24** (JSON dizi; Mustang Mach-E) |
| aynı | GPL-3.0 | `LICENSE` | `data/ford/dtc/LICENSE-battery-emulator` | 35.149 | — |

Bu JSON'lar farklı şemalardadır (`kierandrewett` düz kod→metin,
`parhipov` `{set,source,codes:{code:{en,ru}}}`, `Libre` `{dtcs:{...}}`,
`Battery-Emulator` dizi `[{dtc,l_dsc,…}]`); `Auto9Db` şemasına bağlanmadı,
`oem_ford` yalnız sayar. Mazda için ilk kez lokal DTC sözlük adayları
(139 + 233 + 169 = 541 kayıt, mükerrer olabilir) oluştu; `ford_dtc_lookup`
bunları değil, `Auto9Db`'yi kullanır.

### 2.5 `HaulLogic/obd2-core` — API `NOASSERTION`; repoda çift lisans `LICENSE-APACHE` + `LICENSE-MIT` (Apache-2.0 OR MIT) · commit `8470fdc625f94b503b8db6d989bd89df8ca91c49`

Lokal kök: `data/ford/obd2core/`. Toplam **4 dosya / 16.240 B**.

| Upstream path | Lokal yol | Boyut (B) | İçerik |
| :--- | :--- | ---: | :--- |
| `crates/obd2-core/src/specs/embedded/ford_powerstroke_67.yaml` | `data/ford/obd2core/ford_powerstroke_67.yaml` | 1.709 | Ford Super Duty Power Stroke 6.7 (2011–2025) spec'i: kimlik/yıl/eşik iskeleti, CAN 11-bit 500 kbps PCM 0x7E0/0x7E8; yorumda "inferred placeholders" olarak işaretli |
| `LICENSE-MIT` | `data/ford/obd2core/LICENSE-MIT` | 1.066 | MIT |
| `LICENSE-APACHE` | `data/ford/obd2core/LICENSE-APACHE` | 673 | Apache-2.0 |
| `README.md` | `data/ford/obd2core/README.md` | 12.792 | Proje README; lisans "Apache-2.0 OR MIT" satırı |

Not: Repo araç spesifikasyonları ve Rust kaynağı ağırlıklıdır; Ford dışındaki
spec'ler (Chevy Duramax, Ram Cummins) ve `vehicle-specs/*.yaml` (103 KB / 40 KB)
indirilmedi. Bu YAML bir ECU tanım/teşhis veri tabanı değil, araç sağlık eşiği
spec'idir; `oem_ford` tarafından parse edilmez (`other_files`).

### 2.6 `scan_ford_dir("data/ford")` çıktısı (gerçek)

| Kaynak dizini | `dbc_files` | `dbc_messages` | `dbc_signals` | `caruspex_files` | `obdb_repos` | `obdb_commands` | `obdb_signals` | `dtc_files` | `other_files` |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `caruspex` | 0 | 0 | 0 | 9 | 0 | 0 | 0 | 0 | 0 |
| `dtc` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 7 | 4 |
| `obd2core` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 4 |
| `obdb` | 0 | 0 | 0 | 0 | 22 | 5.016 | 5.477 | 0 | 66 |
| `opendbc` | 11 | 993 | 7.954 | 0 | 0 | 0 | 0 | 0 | 1 |
| **TOPLAM** | **11** | **993** | **7.954** | **9** | **22** | **5.016** | **5.477** | **7** | **75** |

Dosya bütünlüğü: 24 dbc/1 opendbc LICENSE + 9 caruspex + 88 obdb + 11 dtc +
4 obd2core = 124 dosya; bayt toplamı **4.226.887 B**. Tüm 11 DBC ve 22 OBDb
`default.json` başarıyla parse edildi (0 parse hatası).

### 2.7 İkinci tur arama notları (GitHub code search)

`gh api search/code` ile yapılan sorgular (10 istek/dk sınırı; iki sorgudan
sonra ikincil rate-limit 403 alındı, kalan sorgular tamamlanamadı):

| Sorgu | Sonuç | Bulunanlar / karar |
| :--- | ---: | :--- |
| `ford dtc json in:path` | 54 | Caruspex `core_dtcford62` çevirileri (zaten indirildi); `dalathegreat/Battery-Emulator` `ford_machE_dtc.json` (indirildi, 24 kayıt, GPL-3.0) |
| `mazda dtc json in:path` | 32 | `parhipov/OBDScanner` `core/data/dtc/mazda.json` + `ford.json` (indirildi, MIT, 233+413); `Libre-Diagnosctic` `ford.json` + `mazda.json` (indirildi, AGPL-3.0, 154+169); `kierandrewett/obd` (zaten indirildi); `petrpatek/obd2-mcp-server` (lisans yok, indirilmedi); `erdesigns-eu/Delphi-OBD` (NOASSERTION, indirilmedi); `abrahdev/karter` (AGPL-3.0, indirilmedi) |
| `ford ecu json in:path` | 1.368 | Azure/Defender/politika gürültüsü; Ford ECU JSON'u yok |
| `extension:odx ford` | — | GitHub search rate-limit 403; sonuç alınamadı |
| `ford uds did in:path` | — | GitHub search rate-limit 403; sonuç alınamadı |
| `mazda obd pid in:path` | 1 | `miskibin/obd2-dashboard` `MazdaPids.kt` (Kotlin kaynağı, lisans tespit edilemedi; indirilmedi) |

Sonuç: açık kaynakta Ford/Mazda **gerçek ECU tanım JSON'u, ODX/PDX DiagLayer
paketi, DID/rutin/seed-key/As-Built tablosu, ddt4all projesi bulunamadı**.
Ford/Mazda için bulunanlar: opendbc DBC'leri, OBDb signalset'leri, Caruspex
modül adres listeleri + Mazda 6e PID'leri ve yukarıdaki DTC JSON'larıdır.
FORScan/As-Built arşivleri kapalı kaynak/ticari araç ekosistemidir; açık
lisanslı veri bulunamadı.

---

## 3. Entegrasyon: `oem_ford.rs` API

Dosya: `crates/openlaunch-core/src/oem_ford.rs` (yalnız std + crate içi
modüller; harici crate yok).

```rust
pub enum FordTier { A, B }                       // as_str() -> "A" | "B"
pub struct FordModel { pub id, brand, model, years, platform: &'static str, pub tier: FordTier }
pub static FORD_MODELS: &[FordModel];             // 22 kayıt, ilk-görülme sırası: ford (13), mazda (9)

pub fn tier_a_models() -> Vec<&'static FordModel>;   // 12
pub fn tier_b_models() -> Vec<&'static FordModel>;   // 10
pub fn models_by_brand(brand: &str) -> Vec<&'static FordModel>; // case-insensitive, trim
pub fn model_by_id(id: &str) -> Option<&'static FordModel>;     // case-insensitive, trim

pub struct FordSources {
    pub root: String,
    pub dbc_files: usize,        // keşfedilen *.dbc (uzantı case-insensitive)
    pub dbc_messages: usize,     // parse olan DBC mesaj toplamı
    pub dbc_signals: usize,      // parse olan DBC sinyal toplamı
    pub caruspex_files: usize,   // 'caruspex' dizin bileşeni altındaki DBC dışı dosyalar
    pub obdb_repos: usize,       // 'obdb' altında parse olan default.json sayısı
    pub obdb_commands: usize,    // parse olan OBDb komut toplamı
    pub obdb_signals: usize,     // parse olan OBDb sinyal toplamı
    pub dtc_files: usize,        // 'dtc' altındaki *.json (parse edilmez)
    pub other_files: usize,      // kalan her şey
}
impl FordSources { pub fn to_json(&self) -> Json; } // 10 alan, struct sırasıyla

pub fn scan_ford_dir(dir: &str) -> Result<FordSources>;
pub fn ford_report_json(sources: Option<&FordSources>) -> Json;
pub fn ford_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)>;
```

Davranış notları:

- `scan_ford_dir`: özyinelemeli `std::fs::read_dir` (sıralı, deterministik);
  dosya değeri UTF-8 değilse lossy UTF-8 okunur. Öncelik sırası: (1) `*.dbc`
  (case-insensitive) → `dbc_files += 1`, `DbcDatabase::parse` başarısızsa
  yalnız dosya sayılır; (2) yolun üst bileşenlerinden biri `caruspex` ise
  (case-insensitive) → `caruspex_files += 1`; (3) `json` + üst bileşen `obdb`
  + dosya adı `default.json` → `ObdbFile::parse`: başarılıysa `obdb_repos += 1`
  ve komut/sinyal toplamları eklenir, başarısızsa tarama bozulmaz ve dosya
  `other_files`'a yazılır; (4) `json` + üst bileşen `dtc` → `dtc_files += 1`;
  (5) kalanlar → `other_files += 1`. Sembolik bağlantılı dosyalar izlenir,
  dizinler izlenmez. Kök yoksa/dizin değilse `Err(Error::Io(...))`.
- `ford_report_json(None)` çıktısı deterministik: `models_total` (22),
  `tier_a_total` (12), `tier_b_total` (10), `brands` (ilk görülme sırası:
  `ford` 13/8A/5B, `mazda` 9/4A/5B), `models` (22 nesne: `id`, `brand`,
  `model`, `years`, `platform`, `tier`). `Some(&sources)` verilirse
  `"sources": sources.to_json()` eklenir. `json::stringify` çıktısı tekrarlı
  çağrıda aynıdır.
- `ford_dtc_lookup`: `for brand in ["ford", "mazda"]` →
  `automotive9::brand_manufacturers(brand)` → `lookup_named(manufacturer, code)`;
  `(üretici, açıklama)` çiftlerini sırayla ve tekrarsız döner; bilinmeyen kod
  veya başka üreticiye ait kod için boş `Vec`. Bugün `brand_manufacturers("ford")
  = ["Ford"]`, `brand_manufacturers("mazda") = []`; ileride paylaşılan
  `automotive9.rs`'ye `"mazda" => vec!["Mazda"]` + `data/automotive9/Mazda.json`
  eklenirse bu fonksiyon değişiklik gerektirmeden Mazda'yı da döndürür.
- CLI bağlama önerisi (ana ajan `main.rs`'de yapar, bu iş paketinde
  dokunulmadı): `oem-vag` ile simetrik `oem-ford <ford_dir> [dtc <code>
  [auto9_dir]]` komutu `ford_report_json(Some(&scan_ford_dir(dir)?))` +
  `Auto9Db::manufacturer_codes("Ford")` (3315) alanı; `dtc` alt komutu
  `ford_dtc_lookup(&auto9, code)` + kaynak etiketi. `dtc_resolver`/`--auto9`
  tarafında `ford` zaten `Ford`'a gider; Mazda eşlemesi ana ajanda
  `automotive9.rs`'ye eklenmeli. `MCP` whitelist'e `oem-ford` eklenmesi
  önerilir.

---

## 4. Eksikler (gap list) ve entegrasyon uyarıları

### 4.1 Kritik içerik eksikleri

1. **ECU tanım dosyaları yok:** Ford/Mazda için ddt4all uyumlu ECU JSON/XML,
   ODX/PDX DiagLayer/BaseVariant, coding/adaptation, DID/routine/actuator
   tanımları **0**. `data/ddt4all/` içinde Ford/Mazda projesi yok.
   `kierandrewett`/`Caruspex`/`OBDb` dosyaları teşhis isteği/ECU tanımı değil,
   DTC listesi/sinyal seti/modül adresidir.
2. **PDX/ODX yok:** Açık aramada Ford/Mazda ODX/PDX paketi bulunamadı;
   `extension:odx ford` sorgusu rate-limit nedeniyle tamamlanamadı. MEB
   tabanlı Explorer EV, GE1 Mach-E, F-150 Lightning ve SkyActiv Multi-Solution
   (CX-60/80/90) için UDS tanımları yok.
3. **As-Built / FORScan verisi yok:** FORScan kapalı kaynak ticari araçtır;
   As-Built (BCM/IPC/APIM/ACM vb.) modül kodlama blokları, PID/DID listeleri
   ve servis prosedürleri açık lisanslı kaynakta bulunamadı. İkili/kod
   kopyalanmadı.
4. **Mazda DTC sözlüğü Automotive-9'da yok:** `data/automotive9/Mazda.json`
   ve `brand_manufacturers("mazda")` eşlemesi yok; `ford_dtc_lookup` Mazda için
   boş döner. Lokal `data/ford/dtc/` altında 3 Mazda DTC JSON'u (139 + 233 +
   169 kayıt, farklı şemalar) ve 2 Ford DTC JSON'u + 1 Mach-E listesi var;
   bunlar `Auto9Db` şemasına normalize edilmedi (ikinci tur işi).
5. **DBC kapsamı sınırlı:** 11 DBC parse (993 mesaj / 7.954 sinyal) ancak
   ağırlıklı olarak Kuzey Amerika Ford (CADS, Fusion 2018, Lincoln base) ve
   birkaç Mazda (2017, Mazda3 2019, radar, RX-8) dosyası; Avrupa Fiesta/Focus/
   Mondeo/Kuga/Puma/Transit ve Türkiye'de yaygın motor/şanzıman CAN
   matrislerinin tamamı yok. DBC okuma salt-okunur; TX/encoder yolu yok.
6. **OBDb kapsamı sınırlı:** 22 repo hedef aileleri kapsıyor (5.016 komut /
   5.477 sinyal) ama yalnız `default.json` alındı; alt nesil sinyal setleri
   (ör. Ranger 2005–2018) ve diğer Ford/Mazda/Lincoln repoları indirilmedi.
   Explorer EV (MEB), Transit Courier ve Mazda CX-80 için OBDb repo'su yok;
   `Ford-Explorer` ICE nesilleridir. OBDb sinyal setleri canlı okuma için
   `obdb.rs` üzerinden simülatörde kullanılabilir; gerçek araçta doğrulanmadı.
7. **Caruspex verisi teşhis tanımı değil:** 9 dosya: modül adres listeleri
   (Ford 48, Mazda 19 satır), opendbc-Ford sinyal CSV'si (9 satır), Mazda 6e
   PID'leri (10 satır) ve TR/kaynak UI-DTC etiket çevirileri. ECU başına
   DID/routine/DTC eşlemesi yok; `data/dtcs/` altında Ford/Mazda CSV'si yok.
8. **Seed-key / güvenlik / CAN ID / DID / rutin yok:** Ford/Mazda seed-key
   algoritması, SecurityAccess seviyeleri, UDS DID/istek/yanıt tanımları,
   aktif test/ rutin/ kalibrasyon verisi yok. Katalogda yalnız açıklayıcı
   model/yıl/platform metadata vardır; hiçbir CAN ID/DID/DTC uydurulmadı.
   `brands.rs` `ford` paketi (9 ECU) ve health `--bus auto` MS-CAN sweep'i
   yalnız simülasyon/genel tarama; adlandırılmış BCM/IPC/APIM/HVAC/DSM/PAM
   profilleri yok.
9. **Statik marka kimliği:** `brands.rs`'de yalnız `ford` paketi var; `mazda`
   marka paketi yok. `vin.rs` WMI tablosunda `NM0` Ford Otosan kayıtlı; Mazda
   WMI'ları ayrıca kontrol edilmeli.
10. **Gerçek araç doğrulaması — `BLOCKED-HARDWARE`:** Adaptör/araç olmadan
    Ford/Mazda ECU'larında canlı okuma, MS-CAN modül taraması, seed-key,
    UDS rutin/aktüatör doğrulaması yapılamaz. Mevcut doğrulama
    parser/simülatör/fixture düzeyindedir (5 test + gerçek veri smoke).
11. **Kullanıcı deep-search — `BLOCKED-USER-SEARCH`:** ECU JSON/ODX/PDX/
    As-Built/DID/rutin/seed-key ve Mazda DTC sözlüğü eksikleri için §5 prompt'u
    kullanıcıya sunulur.

### 4.2 Önerilen sıradaki adımlar (küçük, izole)

- `data/ford/dtc/` içindeki 3 Mazda + 2 Ford JSON'unu normalize edip
  `data/automotive9/Mazda.json`/`Ford.json` ile çapraz doğrulama (paylaşılan
  `automotive9.rs` + `data/automotive9/` ana ajanın alanı).
- `Caruspex` modül adres listelerini (`ecus/ford.csv`, `ecus/mazda.csv`) MS-CAN
  tarayıcı adlandırması için salt-okunur metadata olarak kullanma (kod
  değişikliği ayrı iş).
- `data/ford/obdb/*/generations.yaml` nesil aralıklarını `oem_ford` raporuna
  opsiyonel detay olarak ekleme (şu an yalnız katalog yılları).
- Kullanıcıdan gelen ECU JSON/ODX/PDX/As-Built/DTC dosyalarını `data/ford/`
  altına alıp mevcut `ddt4all_ecu.rs`/`odx.rs`/`obdb.rs` importer'larıyla
  işleme; `docs/gaps_ford.md` ledger'ını güncelleme.
- Sıradaki marka: **#5 GM / Opel** (PLAN §10.3 sırası).

---

## 5. Kullanıcı deep-search prompt'u — `BLOCKED-USER-SEARCH`

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki Ford / Mazda model/ECU/veri eksiklerini deep
search ile internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve
içerik özetlerini (mümkünse indirilebilir ham dosya/bağlantı) döndür.

Marka grubu: Ford / Mazda (opsiyonel Lincoln)
Öncelikli modeller: Ford — Fiesta (2002–2023), Focus Mk2–Mk4 (2004–2025),
Mondeo Mk4–Mk5 (2007–2022), Kuga (2008–2025), Puma (2019–2025), Transit /
Tourneo / Transit Courier / Transit Connect / Ranger (2006–2025); opsiyonel
F-150, Mustang; EV: Mustang Mach-E (GE1), Explorer EV (MEB), F-150 Lightning.
Mazda — Mazda 3 (2003–2025), Mazda 6 (2002–2025), CX-5 (2012–2025), CX-30
(2019–2025); opsiyonel MX-5; yeni: MX-30, CX-60, CX-80, CX-90.

Elimizde olanlar:
- data/ford/opendbc/: 11 Ford/Mazda DBC (993 mesaj / 7.954 sinyal; FORD_CADS,
  FORD_CADS_64, ford_cgea1_2_bodycan/ptcan_2011, ford_fusion_2018_adas/pt,
  ford_lincoln_base_pt, mazda_2017, mazda_3_2019, mazda_radar, mazda_rx8)
- data/ford/obdb/: 22 OBDb repo (5.016 komut / 5.477 sinyal; Ford-Fiesta, Focus,
  Mondeo, Kuga, Puma, Transit, Transit-Connect, Tourneo, Ranger, F-150,
  Mustang, Mustang-Mach-E, F-150-Lightning, Explorer; Mazda-3, Mazda-6, CX-5,
  CX-30, CX-60, CX-90, MX-30, MX-5)
- data/ford/caruspex/: 9 dosya (ford.csv 48, mazda.csv 19, opendbc-ford.csv 9,
  pids/mazda-6e.csv 10, TR/kaynak UI-DTC etiket çevirileri)
- data/ford/dtc/: 7 DTC JSON (kierandrewett Ford 863 / Mazda 139; parhipov
  Ford 413 / Mazda 233; Libre Ford 154 / Mazda 169; Battery-Emulator Mach-E 24)
- data/ford/obd2core/: ford_powerstroke_67.yaml (yalnız eşik spec'i)
- data/automotive9/Ford.json: 3.315 Ford DTC; Mazda sözlüğü YOK
- Kod: oem_ford.rs (22 model kataloğu + tarayıcı), dbc.rs, obdb.rs, automotive9.rs

Aranan eksikler (öncelik sırasıyla):
1. Ford/Mazda ddt4all uyumlu ECU XML/JSON projeleri (ecuname, requests/
   SentBytes, data/scaled, autoidents) — Fiesta/Focus/Kuga/Mondeo/Puma/Transit,
   Mazda 3/6/CX-5/CX-30/CX-60/CX-90, Mach-E/Lightning/Explorer EV.
2. ODX/PDX ECU tanımları (DiagLayer/BaseVariant, DID/DataObjectProp, DTC,
   routine, actuator, coding/adaptation) — özellikle 2015+ Ford (C1/C2/EUCD,
   GE1, MEB Explorer EV) ve Mazda SkyActiv (BM/BP, GJ/GL, KE/KF, Large).
3. As-Built / FORScan açık muadili veriler: BCM/IPC/APIM/ACM/SCCM/DSM/PAM
   As-Built blokları, modül kodlama tabloları, PID/DID listeleri (FORScan'ın
   kapalı kaynak ikilileri/kodları DEĞİL; açık lisanslı belge/CSV/JSON).
4. UDS DID/routine/adaptation/coding tabloları, ölçüm blokları, ECU adres ve
   parça numarası eşlemeleri (Ford PCM/BCM/APIM/IPC/ABS/PSCM; Mazda PCM/RCM/
   ABS/DSC/BCM/FSC).
5. Ford/Mazda seed-key / SecurityAccess algoritma ve seviye tabloları, PATS/
   immobilizer notları (açık lisanslı).
6. Mazda DTC sözlüğü (Automotive-9 formatına yakın kod→açıklama; EN/TR) ve
   Ford DTC sözlüğünün genişletilmiş/Türkçe karşılıkları.
7. Ford/Mazda Avrupa pazarı CAN/HS-CAN/MS-CAN DBC'leri ve gerçek araçlardan
   alınmış açık CAN/ISO-TP log/trace'leri (simülatör/replay için).

Aranacak kaynak türleri: GitHub/GitLab repoları ve arşivleri, ODX/PDX paketleri,
ddt4all çatalları, OBDb/OBDex/Automotive-9, açık As-Built/PID/DTC listeleri,
forum/arşiv paylaşımları, servis dokümanları/parça numaraları.
Arama ipuçları: "Ford BCM As-Built", "Ford APIM As-Built decoder", "Ford PCM
DID UDS", "Mazda PCM DID", "ddt4all Ford", "Ford ODX", "GE1 Mach-E ODX",
"Mazda SkyActiv DBC", "MS-CAN 0x726 BCM", "Ford PATS seed key", "Mazda CX-60
UDS", "Ford Fiesta DBC".
Beklenen çıktı formatı: her kaynak için URL + lisans + dosya türü + boyut +
ilgili model/ECU + indirilebilir dosya listesi; bulunamayanlar için
"bulunamadı" notu. 100 MB üzeri arşiv/repo yerine seçmeli dosya bağlantısı ver;
kapalı kaynak ikili/araç (FORScan vb.) önerme.
```

Durum işaretleri: ECU/ODX/PDX/As-Built/DID/rutin/Mazda DTC eksikleri
**`BLOCKED-USER-SEARCH`**; gerçek araç doğrulaması **`BLOCKED-HARDWARE`**.

---

## 6. Test kanıtı

Komutlar (worktree `/home/kemal/Desktop/wt-ford`, `cargo` PATH'e eklendi):

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --offline --locked -p openlaunch-core oem_ford -- --nocapture
cargo test --workspace --offline --locked
```

Hedefli sonuç (5 test: katalog değişmezleri, fixture taraması, rapor
determinizmi, DTC lookup fixture, gerçek veri smoke):

```text
running 5 tests
test oem_ford::tests::ford_dtc_lookup_uses_ford_dictionary_and_ignores_other_brands ... ok
test oem_ford::tests::scan_ford_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files ... ok
test oem_ford::tests::catalog_has_unique_tiers_and_both_brands ... ok
test oem_ford::tests::ford_report_json_is_deterministic_and_carries_sources ... ok
oem_ford smoke: root=../../data/ford dbc_files=11 dbc_messages=993 dbc_signals=7954 caruspex_files=9 obdb_repos=22 obdb_commands=5016 obdb_signals=5477 dtc_files=7 other_files=75
oem_ford source: caruspex dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=9 obdb_repos=0 obdb_commands=0 obdb_signals=0 dtc_files=0 other_files=0
oem_ford source: dtc dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 obdb_repos=0 obdb_commands=0 obdb_signals=0 dtc_files=7 other_files=4
oem_ford source: obd2core dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 obdb_repos=0 obdb_commands=0 obdb_signals=0 dtc_files=0 other_files=4
oem_ford source: obdb dbc_files=0 dbc_messages=0 dbc_signals=0 caruspex_files=0 obdb_repos=22 obdb_commands=5016 obdb_signals=5477 dtc_files=0 other_files=66
oem_ford source: opendbc dbc_files=11 dbc_messages=993 dbc_signals=7954 caruspex_files=0 obdb_repos=0 obdb_commands=0 obdb_signals=0 dtc_files=0 other_files=1
oem_ford auto9: dir=../../data/automotive9 total=31268 manufacturers=10 Ford=Some(3315) Mazda=None
oem_ford dbc: opendbc/opendbc/dbc/FORD_CADS.dbc messages=81 signals=811
oem_ford dbc: opendbc/opendbc/dbc/FORD_CADS_64.dbc messages=81 signals=1881
oem_ford dbc: opendbc/opendbc/dbc/ford_cgea1_2_bodycan_2011.dbc messages=102 signals=829
oem_ford dbc: opendbc/opendbc/dbc/ford_cgea1_2_ptcan_2011.dbc messages=143 signals=1164
oem_ford dbc: opendbc/opendbc/dbc/ford_fusion_2018_adas.dbc messages=64 signals=256
oem_ford dbc: opendbc/opendbc/dbc/ford_fusion_2018_pt.dbc messages=14 signals=67
oem_ford dbc: opendbc/opendbc/dbc/ford_lincoln_base_pt.dbc messages=331 signals=2150
oem_ford dbc: opendbc/opendbc/dbc/mazda_2017.dbc messages=102 signals=515
oem_ford dbc: opendbc/opendbc/dbc/mazda_3_2019.dbc messages=59 signals=246
oem_ford dbc: opendbc/opendbc/dbc/mazda_radar.dbc messages=9 signals=18
oem_ford dbc: opendbc/opendbc/dbc/mazda_rx8.dbc messages=7 signals=17
oem_ford obdb: obdb/Ford-Explorer/signalsets/v3/default.json commands=295 signals=312
... (22 repo için tek tek komut/sinyal satırı; toplam 5016 / 5477)
oem_ford obdb: obdb/Mazda-MX-5/signalsets/v3/default.json commands=74 signals=91
test oem_ford::tests::real_data_ford_smoke ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 286 filtered out; finished in 0.61s
```

Not: smoke testi `data/ford` yoksa erken döner (CI'da veri yok); cwd paket
dizini olduğu için `data/ford` ve `../../data/ford` adaylarını dener. Gerçek
veride `Ford=Some(3315)`, `Mazda=None`, `ford_dtc_lookup(&auto9,"P0301")` →
`[("Ford","Cylinder #1 Misfire Detected")]`, bilinmeyen kod `P99999` boş döner.
Fixture testleri `data/` gerektirmez (sentetik geçici dizin; DBC, OBDb, CSV,
JSON, bozuk dosya ve boş dizin senaryoları).

Tam workspace testi:

```text
test result: ok. 32 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s   (openlaunch-cli)
test result: ok. 291 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.73s  (openlaunch-core; 286 mevcut + 5 yeni)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s    (doc-tests)
```

Dokunulan dosyalar:

- `crates/openlaunch-core/src/oem_ford.rs` — placeholder yerine tam modül + 5 test.
- `docs/gaps_ford.md` — bu rapor (yeni).
- `data/ford/**` — lokal, gitignored 124 dosya / 4.226.887 B (indirme ledger'ı §2).
- Paylaşılan dosyalar (`lib.rs`, `oem.rs`, `oem_renault.rs`, `oem_vag.rs`,
  `ddt4all_ecu.rs`, `dbc.rs`, `lbl.rs`, `main.rs`, `PLAN.md`, `README*`,
  `VEHICLE_COVERAGE.md`, `.github/*`) değiştirilmedi. Başka worktree verisi
  (`data/stellantis` vb.) etkilenmedi.

---

## 7. Ana ajan entegrasyon notları

- CLI: `oem-ford <ford_dir> [dtc <code> [auto9_dir]]` komutu
  `ford_report_json(Some(&scan_ford_dir(dir)?))` ve `ford_dtc_lookup(&auto9, code)`
  ile bağlanabilir; `oem-vag` ile aynı çıktı şekli (`models_total`,
  `tier_a_total`, `tier_b_total`, `brands`, `models`, `sources`).
- Mazda DTC: `automotive9::brand_manufacturers("mazda")` şu an boş; paylaşılan
  `automotive9.rs`'ye `"mazda" => vec!["Mazda"]` ve `data/automotive9/Mazda.json`
  eklenirse `ford_dtc_lookup` Mazda'yı otomatik döndürür (dedupe mevcut).
- `brands.rs`'de `mazda` statik marka paketi yok; istenirse ayrı iş olarak
  eklenebilir (bu iş paketi kapsamı dışı).
- Sonraki marka: **#5 GM / Opel**.

## 8. Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/ford` (`439100e`) -> `main` merge; ana ajan CLI/MCP entegrasyonu: `oem-ford <ford_dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-ford` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`) eklendi.
- Ana dal gerçek smoke:
  - `oem-ford data/ford` -> 22 model (12 Tier A + 10 Tier B; Ford 13, Mazda 9); sources: 11 DBC → 993 mesaj / 7.954 sinyal, 9 Caruspex, 22 OBDb repo → 5.016 komut / 5.477 sinyal, 7 DTC JSON, 75 diğer (124 dosya / 4,03 MiB).
  - `oem-ford data/ford dtc P0301 data/automotive9` -> `Ford: Cylinder #1 Misfire Detected` (Mazda sözlüğü yok; Automotive-9'a Mazda eklenince otomatik).
- Toplam ana dal testleri (Stellantis entegrasyonu öncesi): **291 core + 33 CLI** yeşil.


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak — `WP7`):** `data/ford/dtc/` (11 dosya / 262 KB) ve `data/ford/obd2core/` (4 dosya) ortak parser'a bağlanacak.
- **Doğrulanmış yeni kaynaklar (indirilip `data/ford/` altına konuldu — `WP8`):**
  - `data/ford/cyanlabs/{asbuilt_db,asbuilt_blocks}.json` (`https://cyanlabs.net/asbuilt-db/`, 1.39 MB): **55 Ford AsBuilt modül veritabanı** ve kazınmış **8.214 temiz `7xx-xx-xx` hex bloğu** (`ABS`, `ACM`, `BCM`, `BMS`, `FCIM`, `IPC`, `PSCM`, `SCCM`, `Sync 3/4 APIM`, `TCU`).
  - `data/ford/apim-asbuilt-decode/` (`https://github.com/consp/apim-asbuilt-decode`, 640 KB, GPL-3.0): Ford SYNC3 APIM As-Built (`.ab`/`.abt`) çözücü.
  - `data/ford/elm327-obd-for-mac/` (`https://github.com/TheTom/elm327_obd_for_mac`, 392 KB, Apache-2.0): Ford Mode `0x22` PID & modül tarama referansı.
  - `data/ford/libretuner-mazda/` (`https://github.com/LibreTuner/LibreTuner`, 6.2 MB, GPL-3.0): Mazda `codes.xml` ve `definitions/{mazdaspeed6,mx5_nc}/*.json`.
  - Ayrıca `data/global/opendbc-car/opendbc/car/{ford,mazda}/` UDS `0x22` FW adresleri indirildi.
- **Kalıcı referans siteleri (`WP9`):** `https://cyanlabs.net/asbuilt-db/` (`sync-3/`, `sync-4/` AsBuilt veritabanları; BCM `726-`, IPC `720-`, APIM `7D0-`), `https://forscan.org` (Motorcraft AsBuilt `.ab` & modül prosedürleri).
- **Kesin sınır (`BLOCKED-HARDWARE`):** FORScan kapalı servis rutinleri (enjektör kodlama, DPF rejenerasyonu, modül kalibrasyonu) araçta `vLinker FS` + seri port tap (`IO Ninja` / `interceptty`) ile yakalanacaktır.
