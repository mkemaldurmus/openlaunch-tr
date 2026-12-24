# WP4 — Hyundai / Kia / Genesis Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/hyundai` (`/home/kemal/Desktop/wt-hyundai`) ·
Kod: `crates/openlaunch-core/src/oem_hyundai.rs` (yeni) · Lokal veri: `data/hyundai/`
(gitignored, toplam **415 dosya / 10.875.992 B ≈ 10,37 MiB**; 40 MB bütçesinin
altında, 10 MB tercih hedefinin ~0,4 MiB üzerinde). Hiçbir paylaşılan dosya
değiştirilmedi; `git add/commit/push/merge` yapılmadı, hiçbir repo klonlanmadı.

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| Hyundai/Kia/Genesis ddt4all projesi | **0** (lokal `data/ddt4all/` 179 gerçek araç projesi: Renault 132, Dacia 17, Nissan 20, Mercedes/Daimler 6, Lada 4; Hyundai/Kia/Genesis yok) |
| Hyundai/Kia/Genesis ECU JSON / ddt4all `ecu-json` | **0** (5.673 ECU JSON yalnız yukarıdaki 5 marka grubuna ait) |
| Hyundai/Kia/Genesis ECU tanım dosyası (ODX/PDX/`.clb`/GDS/KDS) | **0** |
| Opendbc / topluluk Hyundai/Kia/Genesis DBC | Başlangıçta lokal veri yoktu |
| Caruspex Hyundai/Kia/Genesis CSV | Başlangıçta lokal veri yoktu |
| OBDb Hyundai/Kia/Genesis signalset | Başlangıçta yoktu (yalnız `data/obdb/Nissan-Leaf`) |
| Automotive-9 `Hyundai` / `Kia` / `Genesis` | **YOK** — `data/automotive9/` 10 dosya: AlfaRomeo, BMW, Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen (31.268 normalize kod); `brand_manufacturers("hyundai"\|"kia"\|"genesis")` boş |
| OBDex genel DTC | 9.533 marka bağımsız kayıt (Hyundai/Kia/Genesis özel sözlüğü değil) |
| Rehberli fonksiyon / actuation | 21 guided + 10 actuation yalnız simülatör/ddt4all/ODX rutinleri; Hyundai/Kia/Genesis rutin verisi yok |
| Seed-key | `seedkey.rs` 16 algo; **`hyundai-simk`** (`HyundaiSIMKAlgo`, 2 B seed/key, 36 tur `key = ((key << 1) ^ seed) & 0xFFFF`, K: 2 B BE başlangıç değeri, UnlockECU MIT) mevcut; Kia/Genesis'e özel algo veya ECU başına SIMK parametre tablosu yok |
| Statik marka paketleri | `brands.rs` içinde `hyundai` ve `kia` 9'ar ECU simülasyon profili + 2 örnek DTC (`P0500`, `P0030`); `genesis` paketi yok; gerçek DID/rutin verisi değil |
| DTC resolver aile zinciri | `dtc_resolver.rs`: `hyundai`/`kia` → `hyundai-kia` ailesi + kardeş marka; `genesis` → `generic` (aile kaydı yok) |
| VIN/WMI | `vin.rs`: Hyundai `KMH/KMF/NLH`, Kia `KNA/KLE/KNE`; Genesis WMI eşlemesi yok |
| GDS/KDS | Hyundai GDS / Kia KDS kapalı kaynak ticari servis yazılımları; ikililer/kod kopyalanmadı, veri kaynağı olarak kullanılmadı |

### 1.2 Bu iş paketiyle gelenler

- `oem_hyundai.rs` içinde **37 model ailesi (22 Tier A + 15 Tier B; 3 marka)**:
  **Hyundai 16** (11 A + 5 B), **Kia 13** (6 A + 7 B), **Genesis 8** (5 A + 3 B).
  Girdiler yalnız açıklayıcı metadata (id, marka, model, yıllar, platform, tier);
  hiçbir CAN ID/DID/DTC/rutin uydurulmadı.
- `scan_hyundai_dir("data/hyundai")` gerçek tarama: **15 `.dbc` (15/15 parse →
  856 mesaj / 6.427 sinyal)**, **15 Caruspex dosyası**, **72 OBDb repo
  (72/72 `default.json` parse; 4'ü boş → 5.392 komut / 33.420 sinyal)**,
  **6 DTC JSON**, **307 diğer dosya** (lisans/README/CSV/JSON notları).
- `hyundai_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak
  sayıları (deterministik JSON; marka sırası `hyundai`, `kia`, `genesis`).
- `hyundai_dtc_lookup`: `hyundai`, `kia`, `genesis` marka kimlikleri için
  `automotive9::brand_manufacturers` → `lookup_named` (dedupe, sıra korumalı).
  Bugün üç marka için de eşleme/sözlük yok → sonuç boş; eşleme eklendiğinde
  kod değişmeden çalışır.
- Seçmeli indirilen kaynaklar (ledger §2): commaai/opendbc 8 DBC; topluluk DBC
  (projectgus Kona EV, dragz E-GMP IONIQ 5, Sterlingarcher2525 IONIQ 5 CAN);
  Caruspex 15 dosya; OBDb 72 repo × 4 dosya; 5 sağlayıcının DTC JSON'ları;
  Torque Pro / EV PID koleksiyonları (JejuSoul, ZuinigeRijder, gdincu,
  Esprit1st, tauofthesun, Esco) ve Kefico MED17 aktüatör referansı.

### 1.3 `HYUNDAI_MODELS` katalogu (37 model ailesi)

| id | Marka | Model | Yıllar | Platform | Tier |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `hyundai-i10` | hyundai | i10 | 2007–2025 | PA / BA / AC3 | A |
| `hyundai-i20` | hyundai | i20 | 2007–2025 | PB / GB-IB / BC3 | A |
| `hyundai-i30` | hyundai | i30 | 2007–2025 | FD / GD / PD | A |
| `hyundai-accent` | hyundai | Accent / Verna | 2006–2025 | MC / RB / HC | A |
| `hyundai-elantra` | hyundai | Elantra / Avante | 2006–2025 | HD / MD / AD / CN7 | A |
| `hyundai-bayon` | hyundai | Bayon | 2021–2025 | BC3 (i20-based) | A |
| `hyundai-kona` | hyundai | Kona / Kona Electric | 2017–2025 | OS / SX2 | A |
| `hyundai-tucson` | hyundai | Tucson | 2015–2025 | TL / NX4 | A |
| `hyundai-santa-fe` | hyundai | Santa Fe | 2015–2025 | DM / TM / MX5 | A |
| `hyundai-ioniq-5` | hyundai | IONIQ 5 | 2021–2025 | E-GMP (NE) | A |
| `hyundai-ioniq-6` | hyundai | IONIQ 6 | 2022–2025 | E-GMP (CE) | A |
| `hyundai-ix35` | hyundai | ix35 | 2010–2015 | LM (Tucson ix) | B |
| `hyundai-ix20` | hyundai | ix20 | 2010–2019 | JC (B-segment MPV) | B |
| `hyundai-casper` | hyundai | Casper | 2021–2025 | AX1 (city SUV) | B |
| `hyundai-ioniq-electric` | hyundai | IONIQ Electric / Hybrid | 2016–2022 | AE | B |
| `hyundai-ioniq-9` | hyundai | IONIQ 9 | 2025–2026+ | E-GMP (ME) | B |
| `kia-rio` | kia | Rio | 2011–2023 | QB / UB | A |
| `kia-ceed` | kia | Ceed | 2011–2025 | JD / CD | A |
| `kia-stonic` | kia | Stonic | 2017–2025 | YB (B-SUV) | A |
| `kia-sportage` | kia | Sportage | 2011–2025 | SL / QL / NQ5 | A |
| `kia-niro` | kia | Niro / e-Niro / Niro EV | 2016–2025 | DE / SG2 | A |
| `kia-ev6` | kia | EV6 | 2021–2025 | E-GMP (CV) | A |
| `kia-picanto` | kia | Picanto | 2011–2025 | TA / JA | B |
| `kia-sorento` | kia | Sorento | 2011–2025 | XM / UM / MQ4 | B |
| `kia-soul` | kia | Soul / Soul EV | 2011–2025 | AM / PS / SK3 | B |
| `kia-ev3` | kia | EV3 | 2024–2025 | E-GMP (compact EV SUV) | B |
| `kia-ev5` | kia | EV5 | 2025–2026+ | E-GMP (compact EV SUV) | B |
| `kia-ev9` | kia | EV9 | 2023–2025 | E-GMP (MV) | B |
| `kia-ray` | kia | Ray / Ray EV | 2012–2025 | LA (city EV) | B |
| `genesis-g70` | genesis | G70 | 2017–2025 | IK (Genesis RWD) | A |
| `genesis-g80` | genesis | G80 | 2017–2025 | DH / RG3 | A |
| `genesis-gv70` | genesis | GV70 | 2020–2025 | JK (Genesis RWD SUV) | A |
| `genesis-gv80` | genesis | GV80 | 2020–2025 | JX (Genesis RWD SUV) | A |
| `genesis-gv90` | genesis | GV90 | 2025–2026+ | E-GMP / eM (large EV SUV) | A |
| `genesis-gv60` | genesis | GV60 | 2021–2025 | E-GMP | B |
| `genesis-electrified-g80` | genesis | Electrified G80 | 2022–2025 | RG3 EV (G80-based) | B |
| `genesis-electrified-gv70` | genesis | Electrified GV70 | 2022–2025 | JK EV (GV70-based) | B |

Marka dağılımı: `hyundai` 16 (11 A + 5 B), `kia` 13 (6 A + 7 B), `genesis` 8
(5 A + 3 B). Toplam **37 = 22 Tier A + 15 Tier B**. PLAN §10.3 Hyundai/Kia/
Genesis satırındaki tüm hedef aileler Tier A kapsamındadır:
Hyundai i10/i20/i30, Accent/Elantra, Bayon/Kona/Tucson/Santa Fe/IONIQ 5/IONIQ 6
(11); Kia Rio/Ceed/Stonic/Sportage/Niro/EV6 (6); Genesis G70/G80/GV70/GV80/GV90
(5). Prompt'ta IONIQ 6 hem Tier A hedef grubunda hem Tier B "niche/new EV"
listesinde geçtiği için PLAN §10.3 hedef satırına göre **Tier A**'ya alındı;
Tier B'de Kia EV9/EV3/EV5/Ray, Hyundai Casper/IONIQ 9/IONIQ Electric, Genesis
GV60/Electrified G80/Electrified GV70 ve opsiyonel iX35/ix20/Picanto/Sorento/
Soul aileleri yer alır.

Platform adları yalnız açıklayıcıdır (ör. `PB`, `IB/BC3`, `CD`, `MQ4`,
`N3/NQ5`, `E-GMP`, `i-GMP` türevleri); hiçbir CAN ID/DID/DTC/rutin/platform
içeriği iddiası olarak kullanılmaz. Yıllar PLAN §10.3 hedef penceresine göre
geniş tutulmuştur (ör. i10/i20/i30 2007–2025, Accent/Elantra 2006–2025, Kia
Sportage 2011–2025, Genesis G70 2017–2025).

### 1.4 Mevcut repo yetenekleri (Hyundai/Kia/Genesis ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| Salt-okunur DBC reader + sinyal decode | `dbc.rs` | `DbcDatabase::parse`, `BO_`/`SG_`; `NS_` içindeki `BO_TX_BU_`/`SG_MUL_VAL_` atlanır; **15/15** Hyundai/Kia/Genesis DBC parse (856 mesaj / 6.427 sinyal) |
| OBDb Mode-$22/$21 importer | `obdb.rs` | `ObdbFile::parse`; **72/72** `default.json` parse (5.392 komut / 33.420 sinyal; 4 repo boş: Genesis-Coupe, Tiburon, Kia-K8, Kia-Rondo); canlı okuma yolu yalnız simülatör/fixture testli |
| Automotive-9 DTC sözlüğü | `automotive9.rs` + `data/automotive9/` | 10 marka / 31.268 normalize kod; **Hyundai/Kia/Genesis dosyası ve `brand_manufacturers` eşlemesi yok** |
| DTC resolver | `dtc_resolver.rs` | `hyundai`/`kia` → `hyundai-kia` ailesi + kardeş marka (`family_chain`), `genesis` → `generic`; `--auto9` bu markalar için boş; `tier2` aile tabloları lokal veri yok |
| OBDex genel DTC | `obdex.rs` | 9.533 kayıt; marka bağımsız, Hyundai/Kia/Genesis özel açıklama/çeviri değil |
| Statik marka paketleri | `brands.rs` | `hyundai` ve `kia` 9'ar ECU simülasyon profili + 2 örnek DTC; `genesis` yok; gerçek tanım değil |
| VIN/WMI | `vin.rs` | Hyundai 3 WMI, Kia 3 WMI; Genesis WMI yok |
| Seed-key | `seedkey.rs` | `hyundai-simk` (`HyundaiSIMKAlgo`) mevcut; Kia/Genesis özel algo yok, ECU başına SIMK başlangıç değeri tablosu yok |
| ODX/PDX parser | `odx.rs` | Mevcut; Hyundai/Kia/Genesis ODX/PDX dosyası yok |
| Rehberli fonksiyon / actuation | `functions.rs`, `actuation.rs` | 21 guided + 10 actuation simülatör rayı; Kefico MED17 referans README'si yalnız doküman (parse edilmez) |
| Modül tarayıcı / health | `health.rs` | `--bus auto` HS/MS-CAN sweep + STP53; Hyundai/Kia/Genesis adlandırılmış OEM modül profili yok |

---

## 2. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / gerçek sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com`
URL'leriyle yapıldı; hiçbir repo klonlanmadı, 100 MB üzeri indirme yok, en
büyük indirilen dosya **397.249 B** (`OBDb/Genesis/signalsets/v3/default.json`).
`data/hyundai/` toplamı **415 dosya / 10.875.992 B (≈10,37 MiB)**. Lisans
dosyaları her kaynağın altına kopyalandı; lisansı belirsiz/eksik topluluk
kaynaklarında proje kararı (2026-12-24: kişisel/ticari olmayan kullanım, veri
lokal ve gitignored) geçerlidir ve ledger'da açıkça işaretlendi. GDS/KDS gibi
kapalı kaynak ikililer kopyalanmadı.

URL biçimi: `https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<path>`.

### 2.1 `commaai/opendbc` — MIT · commit `dfc2b59919384371df3ae7fcd931f86515ea9c77` (master)

Lokal kök: `data/hyundai/opendbc/` (düz dosya adları + `LICENSE`).
Toplam **9 dosya / 429.063 B**; 8/8 DBC parse → **627 mesaj / 5.611 sinyal**
(15 DBC toplamının bir parçası).

| Upstream path | Lokal yol | Boyut (B) | Parse (mesaj / sinyal) |
| :--- | :--- | ---: | ---: |
| `opendbc/dbc/hyundai_2015_ccan.dbc` | `data/hyundai/opendbc/hyundai_2015_ccan.dbc` | 81.687 | 113 / 1.154 |
| `opendbc/dbc/hyundai_2015_mcan.dbc` | `data/hyundai/opendbc/hyundai_2015_mcan.dbc` | 77.667 | 171 / 1.184 |
| `opendbc/dbc/hyundai_i30_2014.dbc` | `data/hyundai/opendbc/hyundai_i30_2014.dbc` | 23.391 | 32 / 415 |
| `opendbc/dbc/hyundai_santafe_2007.dbc` | `data/hyundai/opendbc/hyundai_santafe_2007.dbc` | 3.823 | 13 / 49 |
| `opendbc/dbc/generator/hyundai/hyundai_can.dbc` | `data/hyundai/opendbc/hyundai_can.dbc` | 93.512 | 146 / 1.325 |
| `opendbc/dbc/generator/hyundai/hyundai_canfd.dbc` | `data/hyundai/opendbc/hyundai_canfd.dbc` | 99.751 | 51 / 648 |
| `opendbc/dbc/generator/hyundai/hyundai_palisade_2023.dbc` | `data/hyundai/opendbc/hyundai_palisade_2023.dbc` | 38.092 | 64 / 723 |
| `opendbc/dbc/generator/hyundai/_hyundai_canfd_common.dbc` | `data/hyundai/opendbc/_hyundai_canfd_common.dbc` | 10.081 | 37 / 113 |
| `LICENSE` | `data/hyundai/opendbc/LICENSE` | 1.059 | — (MIT) |

Not: `opendbc/car/hyundai/*` Python kaynak dosyaları (fingerprints/values/
carstate) veri değil kod olduğu için indirilmedi; `opendbc/dbc/generator/
hyundai/*.py` üreteç scriptleri de indirilmedi. `opendbc/dbc/hyundai_kia_*`
adlı ek dosya yoktur.

### 2.2 Topluluk DBC kaynakları (3 repo, 12 dosya / 91.580 B)

| Kaynak / commit | Lisans | Upstream path → lokal yol | Boyut (B) | Parse (mesaj / sinyal) |
| :--- | :--- | :--- | ---: | ---: |
| `projectgus/kona-ev-dbc` · `0b569b9ce00faedf560e694f4215d6b189a4fc69` | MIT | `pcan.dbc` → `opendbc/kona-ev-dbc/pcan.dbc` | 44.690 | 107 / 445 |
| aynı | MIT | `bcan.dbc` → `opendbc/kona-ev-dbc/bcan.dbc` | 482 | 7 / 4 |
| aynı | MIT | `ccan.dbc` → `opendbc/kona-ev-dbc/ccan.dbc` | 198 | 2 / 1 |
| aynı | MIT | `comp_can.dbc` → `opendbc/kona-ev-dbc/comp_can.dbc` | 1.466 | 5 / 12 |
| aynı | MIT | `Diagnostics.md`, `README.md`, `LICENSE` → `opendbc/kona-ev-dbc/` | 1.410 / 3.859 / 1.070 | — (diğer) |
| `dragz/egmpdbc` · `b234d7e0ff5ba881f80087580d6e86cf8af447f1` | lisans dosyası yok (topluluk) | `ioniq5-2022.dbc` → `opendbc/egmpdbc/ioniq5-2022.dbc` | 12.423 | 29 / 93 |
| aynı | — | `README.md` → `opendbc/egmpdbc/README.md` | 137 | — (diğer) |
| `Sterlingarcher2525/ioniq5-can` · `8351cc0317e6cd45a286c2ed9b3d64f65336f666` | lisans dosyası yok (topluluk) | `dbc/I5_with_torque_pids.dbc` → `opendbc/ioniq5-can/dbc/I5_with_torque_pids.dbc` | 20.737 | 77 / 259 |
| aynı | — | `dbc/DAS_motor_speeds.dbc` → `opendbc/ioniq5-can/dbc/DAS_motor_speeds.dbc` | 820 | 2 / 2 |
| aynı | — | `README.md` → `opendbc/ioniq5-can/README.md` | 4.288 | — (diğer) |

Not: `Sterlingarcher2525/ioniq5-can` reposundaki 18,2 MB `canlog3.csv` ve
analiz/replay scriptleri indirilmedi (100 MB kuralı ve veri hacmi nedeniyle).

### 2.3 `SenseiIssei/Caruspex` — MIT · commit `f1643d7dd8c2cf26452d377c872a14adf5bdba1d` (main)

Lokal kök: `data/hyundai/caruspex/` (`data/...` yapısı korundu).
Toplam **15 dosya / 117.093 B**. Caruspex `data/dtc/` altında yalnız
`uncertain.md` (Hyundai/Kia/Genesis CSV'si yok) bulundu; `data/ecus/hyundai.csv`
35 veri satırı CAN modül adres listesi, `data/opendbc/opendbc-hyundai-kia.csv`
15 satır, `data/pids/*` 10 CSV (aşağıda satır sayılarıyla), `data/shapes/
world_hyundai.csv` 107 satır, `data/vehicles/world_hyundai.csv` 107 satır.

| Upstream path | Lokal yol (`data/hyundai/caruspex/…`) | Boyut (B) | Veri satırı |
| :--- | :--- | ---: | ---: |
| `LICENSE` | `LICENSE` | 1.068 | — |
| `data/ecus/hyundai.csv` | `data/ecus/hyundai.csv` | 5.660 | 35 |
| `data/opendbc/opendbc-hyundai-kia.csv` | `data/opendbc/opendbc-hyundai-kia.csv` | 2.994 | 15 |
| `data/pids/hyundai-elantra-cn7.csv` | `data/pids/hyundai-elantra-cn7.csv` | 3.635 | 13 |
| `data/pids/hyundai-ioniq-28.csv` | `data/pids/hyundai-ioniq-28.csv` | 6.375 | 29 |
| `data/pids/hyundai-ioniq-5-kia-ev6.csv` | `data/pids/hyundai-ioniq-5-kia-ev6.csv` | 2.962 | 8 |
| `data/pids/hyundai-ioniq-phev.csv` | `data/pids/hyundai-ioniq-phev.csv` | 6.198 | 26 |
| `data/pids/hyundai-kia-egmp.csv` | `data/pids/hyundai-kia-egmp.csv` | 2.043 | 4 |
| `data/pids/hyundai-kona-niro-ev-body.csv` | `data/pids/hyundai-kona-niro-ev-body.csv` | 4.087 | 13 |
| `data/pids/hyundai-kona-niro-ev.csv` | `data/pids/hyundai-kona-niro-ev.csv` | 7.219 | 33 |
| `data/pids/kia-e-soul.csv` | `data/pids/kia-e-soul.csv` | 1.766 | 3 |
| `data/pids/kia-ev9.csv` | `data/pids/kia-ev9.csv` | 1.255 | 2 |
| `data/pids/kia-soul-ev.csv` | `data/pids/kia-soul-ev.csv` | 3.804 | 16 |
| `data/shapes/world_hyundai.csv` | `data/shapes/world_hyundai.csv` | 46.536 | 107 |
| `data/vehicles/world_hyundai.csv` | `data/vehicles/world_hyundai.csv` | 21.491 | 107 |

Not: Caruspex deposu 261 MB olduğundan klonlanmadı; yalnız Hyundai/Kia/Genesis
eşleşen 15 dosya API tree üzerinden seçildi.

### 2.4 OBDb organizasyonu — CC-BY-SA-4.0 · 72 repo (her biri kendi `main` commit'i)

`gh api "orgs/OBDb/repos?per_page=100&page=1..10"` taraması **954 repo**
döndürdü; ad/açıklama eşleşmesi 76 repo buldu. 4 yanlış pozitif elendi
(`Daihatsu-Terios`, `Honda-Brio`, `Jeep-Patriot`, `Maruti-Celerio` içindeki
`rio` alt dizgisi). Kalan **72 Hyundai/Kia/Genesis repo** indirildi. Her repo
için `signalsets/v3/default.json`, `generations.yaml` (varsa), `README.md`,
`LICENSE` alındı: **284 dosya / 9.806.989 B**. 72/72 `default.json` parse
edildi; **68 repo dolu (5.392 komut / 33.420 sinyal)**, 4 repo boş
(`Hyundai-Genesis-Coupe`, `Hyundai-Tiburon`, `Kia-K8`, `Kia-Rondo` → 0 komut /
0 sinyal). `Genesis`, `Hyundai`, `Kia` ve `Kia-K8` repolarında
`generations.yaml` yoktur (—). Hiçbir dosya 2 MB üzeri değildir (en büyük
`Genesis/default.json` 397.249 B). URL tabanı:
`https://raw.githubusercontent.com/OBDb/<Repo>/<commit>/<path>`.

| Repo | Commit | `default.json` / `gen.` / `README` / `LICENSE` (B) | Toplam (B) | Komut / sinyal |
| :--- | :--- | :--- | ---: | ---: |
| `Genesis` | `00be4dc6648d1fa9f431e4bf00b23255edad101f` | 397.249 / — / 996 / 20.145 | 418.390 | 150 / 1.671 |
| `Genesis-G70` | `843ec18c9bd745bed1abac137a58ec5bc7fce200` | 107.607 / 2.431 / 1.829 / 20.145 | 132.012 | 93 / 440 |
| `Genesis-G80` | `eddd64b68b4f2a7af247265277ae5e11a84a63e6` | 93.507 / 2.609 / 1.829 / 20.145 | 118.090 | 79 / 384 |
| `Genesis-GV60` | `a91dcffc804fd29a5ac2cf69b72bbcab8c8ce9cb` | 106.401 / 551 / 1.832 / 20.145 | 128.929 | 56 / 466 |
| `Genesis-GV80` | `3c95b62fd9ee6730707bfe34929a1e4e342b61bc` | 41.117 / 1.139 / 1.832 / 20.145 | 64.233 | 36 / 167 |
| `Hyundai` | `e333a002027217ebb33f963c93e236d8f1f7e8d0` | 378.450 / — / 3.881 / 20.145 | 402.476 | 150 / 1.592 |
| `Hyundai-Accent` | `c365147c8862db4b07db809b822ae37a4ccebc5c` | 78.552 / 4.651 / 993 / 20.145 | 104.341 | 65 / 308 |
| `Hyundai-Avante` | `1f0db075cff0f1a7938821d92bc07842246eac44` | 84.253 / 7.771 / 2.133 / 20.145 | 114.302 | 60 / 354 |
| `Hyundai-Azera` | `fc61c01e20167c510debb5246e13d19052bde865` | 40.006 / 874 / 1.835 / 20.145 | 62.860 | 34 / 160 |
| `Hyundai-Bayon` | `c0fc628c69e99baba8a1caf0c21cb9ccef2c5034` | 64.935 / 344 / 1.835 / 20.145 | 87.259 | 57 / 264 |
| `Hyundai-Elantra` | `5a3ee07f4eef29c324af4252b5f50eb444a9598a` | 134.893 / 10.806 / 1.841 / 20.145 | 167.685 | 95 / 534 |
| `Hyundai-Genesis` | `3838459c7f7936fb64edded0a5fe8a3043fbd462` | 60.579 / 679 / 1.841 / 20.145 | 83.244 | 41 / 236 |
| `Hyundai-Genesis-Coupe` | `c220bfd1b48f5a4be394e5c70b4b67f8f6f77184` | 381 / 2.546 / 1.859 / 20.145 | 24.931 | 0 / 0 |
| `Hyundai-HB20` | `5c9ea8188566b513c1210f68ea072c9f64b19bbc` | 84.174 / 365 / 1.832 / 20.145 | 106.516 | 60 / 325 |
| `Hyundai-HB20S` | `adfa8954878dfe02236b83c4353d1c8308352cb9` | 84.589 / 383 / 1.835 / 20.145 | 106.952 | 60 / 325 |
| `Hyundai-IONIQ-5` | `92541f276ef96869b39aba0431b1f2de41e99972` | 110.796 / 1.952 / 2.819 / 20.145 | 135.712 | 57 / 483 |
| `Hyundai-IONIQ-6` | `f45d0de0c27e2d89aec5ed6fb60deb124f2b904e` | 93.364 / 2.256 / 2.524 / 20.145 | 118.289 | 42 / 412 |
| `Hyundai-IONIQ-9` | `23060e661f9667d730eab952f25ffc02979073a0` | 86.563 / 252 / 1.841 / 20.145 | 108.801 | 48 / 389 |
| `Hyundai-IONIQ-Electric` | `1e54e95ebe2450fbd9178a99d17d99e40ad68034` | 151.803 / 1.830 / 1.862 / 20.145 | 175.640 | 83 / 682 |
| `Hyundai-IONIQ-Hybrid` | `6839ea53098537b8ff9947b8cbf579d53ff3f6e0` | 94.370 / 400 / 1.856 / 20.145 | 116.771 | 51 / 440 |
| `Hyundai-IONIQ-PlugIn-Hybrid` | `cef8aed367c5579c2c1646479df3f80d2d28d0f1` | 52.873 / 1.748 / 1.494 / 20.145 | 76.260 | 42 / 238 |
| `Hyundai-Kona` | `9ec1b666bd558ed5c7f380d8022bb0e09cb4230b` | 55.809 / 2.870 / 1.832 / 20.145 | 80.656 | 39 / 245 |
| `Hyundai-Kona-Electric` | `102bdd3083a7226a422fbed11c74c21a103ce4b4` | 115.715 / 3.270 / 2.260 / 20.145 | 141.390 | 66 / 507 |
| `Hyundai-Palisade` | `6a4242fc19e4f3b889fb134c9fcd2d31d1026b92` | 162.693 / 1.930 / 993 / 20.145 | 185.761 | 102 / 681 |
| `Hyundai-Santa-Cruz` | `7c52009c8eaa0ae14f4c3f6d1feab14146e13247` | 41.895 / 2.040 / 1.850 / 20.145 | 65.930 | 41 / 162 |
| `Hyundai-Santa-Fe` | `bab0e27d45f9656fbc343aee5c088cb2b316d249` | 130.019 / 6.357 / 1.844 / 20.145 | 158.365 | 106 / 499 |
| `Hyundai-Santa-Fe-Hybrid` | `d3111129e4bbf41bd7b41238a45fd9230df62c5b` | 198.022 / 3.351 / 1.865 / 20.145 | 223.383 | 125 / 854 |
| `Hyundai-Sonata` | `3bad33104d18ed5ec80f233e5d253b86a8fbb83d` | 203.141 / 12.430 / 1.838 / 20.145 | 237.554 | 123 / 872 |
| `Hyundai-Staria` | `307dfc6f5ebfc8a0a39e180befa30e52c1716175` | 82.195 / 563 / 1.838 / 20.145 | 104.741 | 61 / 340 |
| `Hyundai-Tiburon` | `45b0b41cb42922910fb8cf82c526962b6e6d88f5` | 381 / 370 / 1.841 / 20.145 | 22.737 | 0 / 0 |
| `Hyundai-Tucson` | `6ab81d40e4ff681ffdf3225514430b54895a61cc` | 120.905 / 4.127 / 1.838 / 20.145 | 147.015 | 100 / 466 |
| `Hyundai-Tucson-Hybrid` | `366ee936deb33321e644386c2ace95f7f96c2b0b` | 210.248 / 1.941 / 4.168 / 20.145 | 236.502 | 132 / 908 |
| `Hyundai-Veloster` | `3f3815db69a2c5a53935745a437aa9fff2ec2c11` | 118.257 / 2.995 / 1.844 / 20.145 | 143.241 | 97 / 470 |
| `Hyundai-Venue` | `c6aafed0f396c2fe2023cf2fbde1ee9762234984` | 95.311 / 1.864 / 993 / 20.145 | 118.313 | 87 / 386 |
| `Hyundai-Veracruz` | `77873bfe1d5e8a0868c6f1a0b51ab09ba3f0cf67` | 106.804 / 237 / 1.844 / 20.145 | 129.030 | 79 / 418 |
| `Hyundai-Verna` | `64a918ad0478890ccba0cf86339179d2e849a228` | 66.826 / 5.624 / 1.835 / 20.145 | 94.430 | 53 / 270 |
| `Hyundai-i10` | `cb7ebfa2e88551e5f3132cec029974026e9283b1` | 113.745 / 2.791 / 1.829 / 20.145 | 138.510 | 98 / 460 |
| `Hyundai-i20` | `16644978a7fbf3af42b552ed6d8bf9dbc9719ba9` | 109.301 / 3.533 / 993 / 20.145 | 133.972 | 95 / 438 |
| `Hyundai-i30` | `55d09210c3687aafb87233ce63c25f692931ffde` | 115.683 / 3.620 / 1.829 / 20.145 | 141.277 | 98 / 456 |
| `Hyundai-i40` | `acb6f443c130d0cd8e6a1142df0564adf399b4b7` | 97.533 / 371 / 1.829 / 20.145 | 119.878 | 77 / 384 |
| `Kia` | `d589879a083073777966d4a5be51df49676a25d5` | 354.488 / — / 3.743 / 20.145 | 378.376 | 150 / 1.517 |
| `Kia-Cadenza` | `3be6cc9c4b9d444d5b5e8f2798461d05cfe4bf02` | 98.271 / 2.853 / 993 / 20.145 | 122.262 | 86 / 400 |
| `Kia-Carens` | `4bb90c1e911dfa48b04b331b65c38ac82bd5c267` | 94.939 / 4.560 / 993 / 20.145 | 120.637 | 82 / 379 |
| `Kia-Carnival` | `04f5c46f2b73b530adc9c13c1f2d236044e6e3d6` | 166.371 / 4.224 / 1.832 / 20.145 | 192.572 | 102 / 692 |
| `Kia-Ceed` | `14c5072c494a778e1ec01e787a27b638edaa278a` | 117.387 / 3.342 / 1.820 / 20.145 | 142.694 | 97 / 455 |
| `Kia-Cerato` | `96cc5159f84c7e6b5c5d332abaa82b3842be37f5` | 104.990 / 4.501 / 1.826 / 20.145 | 131.462 | 92 / 420 |
| `Kia-EV3` | `41dfeee57c2739b70039b9a6ef00bd2181cc0ece` | 100.857 / 1.117 / 1.817 / 20.145 | 123.936 | 50 / 459 |
| `Kia-EV6` | `647b4d129cee269b668d791e0c089fd12b371bcb` | 92.068 / 2.149 / 990 / 20.145 | 115.352 | 43 / 412 |
| `Kia-EV9` | `6d2099f546fbcddc4c4fdc9736cde9604ba5c47d` | 72.804 / 2.225 / 2.767 / 20.145 | 97.941 | 39 / 326 |
| `Kia-Forte` | `5f012cc13f125181483cef98881fd4ba37f94c15` | 98.224 / 3.871 / 1.823 / 20.145 | 124.063 | 86 / 401 |
| `Kia-K4` | `7668b2a7ac3877378d6ce9f6070a734970f71754` | 95.176 / 1.484 / 1.814 / 20.145 | 118.619 | 75 / 381 |
| `Kia-K5` | `1ad03535090636c3ec1cb9d7863a5662fb5bc69e` | 95.269 / 5.540 / 1.814 / 20.145 | 122.768 | 83 / 382 |
| `Kia-K8` | `1cc17612b3a42333d65dff406fd5d152a0caaf16` | 381 / — / 993 / 20.145 | 21.519 | 0 / 0 |
| `Kia-Niro` | `e06bb7f68b279b16bd197bbcbb384e45e9d7ad7a` | 218.121 / 3.219 / 1.820 / 20.145 | 243.305 | 122 / 957 |
| `Kia-Niro-EV` | `9b020c8be37dc12bde6fb3710c4fd52430a0fa2b` | 149.056 / 3.159 / 1.829 / 20.145 | 174.189 | 75 / 664 |
| `Kia-Optima` | `69a8400d91cad4e28962d09ae2cabd056be1b8fa` | 99.373 / 4.808 / 1.826 / 20.145 | 126.152 | 84 / 397 |
| `Kia-Picanto` | `62510d43566dfbc0bcb2860fbb3bbc636913e268` | 110.465 / 3.313 / 1.829 / 20.145 | 135.752 | 88 / 434 |
| `Kia-Rio` | `49f348a3257e925c6631890186f7742d89002424` | 96.945 / 4.409 / 1.817 / 20.145 | 123.316 | 80 / 391 |
| `Kia-Rondo` | `ff2c7c43e8b6b5fac0b0de96cfb533f7c4fafb17` | 381 / 5.580 / 2.367 / 20.145 | 28.473 | 0 / 0 |
| `Kia-Seltos` | `5f3c404a0b1cc635ff3e9ffdf1fcf83bb5356554` | 109.463 / 2.151 / 1.826 / 20.145 | 133.585 | 93 / 432 |
| `Kia-Sonet` | `3c7fe48bec85979a0ed6096bd07f17bac809c4af` | 112.030 / 2.187 / 1.823 / 20.145 | 136.185 | 99 / 448 |
| `Kia-Sorento` | `e8861b49f6f74ec048d20e2f2acc767674e5fa95` | 171.204 / 3.904 / 1.829 / 20.145 | 197.082 | 108 / 710 |
| `Kia-Soul` | `4ebc75ed9289739fcbb357102d97da317f8da263` | 88.538 / 4.400 / 1.820 / 20.145 | 114.903 | 76 / 349 |
| `Kia-Soul-EV` | `11fa59d661ed2d9b33257722ef16c7f4b4d7a7ac` | 57.527 / 411 / 1.829 / 20.145 | 79.912 | 34 / 258 |
| `Kia-Sportage` | `7894e583fcb45822e96785d0496af61066b729cf` | 201.880 / 5.195 / 6.105 / 20.145 | 233.325 | 123 / 886 |
| `Kia-Sportage-HEV` | `e3dd1dfdb50e635a9d0ff9a99e6e69c058d2315e` | 129.801 / 2.670 / 1.844 / 20.145 | 154.460 | 77 / 564 |
| `Kia-Sportage-PHEV` | `e48abf71c7ba342650c2d44cf807c4f0c40a9726` | 93.899 / 395 / 1.847 / 20.145 | 116.286 | 55 / 417 |
| `Kia-Stinger` | `f45cd9edfcd808cb2b4e5e8a8b4702c2001fbdbd` | 87.737 / 2.285 / 1.829 / 20.145 | 111.996 | 88 / 362 |
| `Kia-Stonic` | `1e561cfb9fe161ce907fa3d8a0eb7870fc6cf892` | 96.662 / 3.248 / 1.826 / 20.145 | 121.881 | 79 / 382 |
| `Kia-Tasman` | `9cded97ce86d1165a6dee00bce6fe71e50d56295` | 65.951 / 245 / 1.826 / 20.145 | 88.167 | 50 / 253 |
| `Kia-Telluride` | `fe9e913351254c46d1b0e1b176b4dc038941edbe` | 69.888 / 2.749 / 3.879 / 20.145 | 96.661 | 69 / 282 |
| `Kia-XCeed` | `770f4fa98a65f6289102df496c2af61bfb381ed6` | 80.530 / 282 / 1.823 / 20.145 | 102.780 | 69 / 324 |

Notlar:
- OBDb'de **Genesis GV70, G90, GV90, Electrified G80/Electrified GV70**,
  **Kia EV5, Ray**, **Hyundai Casper, ix35, ix20** gibi bazı katalog aileleri
  için ayrı repo yoktur; `Genesis-G70/G80/GV60/GV80`,
  `Hyundai-IONIQ-5/6/9`, `Kia-EV3/EV6/EV9`, `Hyundai-Staria` vardır.
  `Kia-EV5`, `Kia-Ray`, `Genesis-GV70/GV90`, `Hyundai-Casper/ix35/ix20` için
  OBDb kapsamı boştur.
- `Kia-Soul-EV`, `Kia-Niro-EV`, `Kia-Niro`, `Hyundai-Kona-Electric`,
  `Hyundai-IONIQ-Electric` gibi EV repoları batarya/SOH sinyalleri içerir;
  bunlar `obdb.rs` `battery_signals()` ile okunabilir (bu modülde parse edilip
  sayılır, ayrı batarya raporu üretilmez).
- Repo başına tüm diğer dosyalar (`tests/`, `.github/`, `meta/`,
  `generations.yaml` dışındaki YAML'lar) indirilmedi; yalnız 4 standart dosya
  seçildi.

### 2.5 DTC JSON sözlükleri (5 sağlayıcı, 6 JSON + 4 lisans = 10 dosya / 103.489 B)

Lokal kök: `data/hyundai/dtc/`; tarayıcıda `dtc_files=6` (JSON'lar sayılır,
parse edilmez), lisanslar `other_files`. Şemalar farklıdır; `Auto9Db` şemasına
bağlanmadı (aşağıda kayıt sayıları bilgi amaçlıdır, mükerrer olabilir).

| Kaynak / commit | Lisans | Upstream path → lokal yol | Boyut (B) | Kayıt / şema |
| :--- | :--- | :--- | ---: | :--- |
| `kierandrewett/obd` · `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | `dtc_codes/hyundai.json` → `dtc/kierandrewett/hyundai.json` | 2.141 | **36** (düz `kod → açıklama`) |
| aynı | MIT | `dtc_codes/kia.json` → `dtc/kierandrewett/kia.json` | 6.044 | **122** (düz `kod → açıklama`) |
| aynı | MIT | `LICENSE` → `dtc/kierandrewett/LICENSE` | 1.071 | — |
| `parhipov/OBDScanner` · `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/dtc/hyundai.json` → `dtc/hyundai.json` | 12.033 | **76** (`{set, source, codes:{kod:{en,ru}}}`; kaynak Wal33D dtc-database MIT) |
| aynı | MIT | `LICENSE` → `dtc/LICENSE-parhipov-obdscanner` | 1.071 | — |
| `Libre-Diagnosctic/libre-automotive-diagnostic` · `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | `assets/manufacturer_specific_dtc/hyundai.json` → `dtc/libre-hyundai.json` | 7.921 | **105** (`{"dtcs":{…}}`) |
| aynı | AGPL-3.0 | `assets/manufacturer_specific_dtc/kia.json` → `dtc/libre-kia.json` | 2.646 | **45** (`{"dtcs":{…}}`) |
| aynı | AGPL-3.0 | `LICENSE` → `dtc/LICENSE-libre-diagnostic` | 34.523 | — |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | `web_data/dtc/kia_egmp_dtc.json` → `dtc/battery-emulator-kia-egmp.json` | 890 | **11** (JSON dizi `[{dtc, l_dsc}]`; Kia E-GMP) |
| aynı | GPL-3.0 | `LICENSE` → `dtc/LICENSE-battery-emulator` | 35.149 | — |

Toplam **6 JSON / 395 kayıt** (dedup edilmemiş; şemalar farklı). `parhipov` ve
`Libre` hem Hyundai hem Kia kapsar; `kierandrewett` ikisini ayrı verir;
`Battery-Emulator` yalnız Kia E-GMP DTC'lerini içerir. Hiçbiri `Auto9Db`
sözlüğüne dönüştürülmedi.

### 2.6 PID / referans koleksiyonları (83 + 2 dosya / 327.778 B)

| Kaynak / commit | Lisans | Lokal kök | Dosya / boyut | İçerik |
| :--- | :--- | :--- | ---: | :--- |
| `JejuSoul/OBD-PIDs-for-HKMC-EVs` · `493b335a52a2b9d7a2aa3fa747c1d56e94f575ee` | lisans dosyası yok (topluluk) | `data/hyundai/pids/jejusoul/` | 61 dosya / 137.235 B | **60 Torque Pro CSV** (Kona/Niro EV, IONIQ 28kWh/HEV/PHEV, Niro HEV/PHEV, Optima PHEV, Ray EV, Soul EV 27/30/64kWh; 5 CSV `files_no_longer_used/` altında) + `README.md` |
| `ZuinigeRijder/OBDII` · `5d9ff37f9bc437c7ca271cef5ebfeb2304da7d3a` | MIT | `data/hyundai/pids/zuinigerijder/` | 4 dosya / 34.554 B | `TorqueIONIQ5AWD74kWh.csv` (18.695 B), `TorqueKiaEV2_61kWh.csv` (11.741 B), README, LICENSE |
| `gdincu/HyundaiElantraCN7_OBD2_PIDs` · `44af1a510b864cc8b4aef4c4d97a579cfc6a4198` | CC BY 4.0 | `data/hyundai/pids/gdincu-elantra-cn7/` | 3 dosya / 47.855 B | `CN7.csv` (17.043 B; Elantra CN7 MY2023 1.6 MPI PID'leri), README, LICENSE |
| `Esprit1st/Hyundai-Ioniq-5-Torque-Pro-PIDs` · `2a1fc61864bb9cd081885ced83accfcae509aaf7` | CC BY-NC 4.0 | `data/hyundai/pids/esprit1st/` | 4 dosya / 44.182 B | `TorqueIONIQ5AWD74kWh.csv` (19.196 B), `TorqueIONIQ5AWD77kWh.csv` (19.983 B), README, LICENSE |
| `tauofthesun-arch/Hyundai-Kia-TorquePro-Enhanced-Transmission-Diagnostics` · `02279b02ea7635ea12124bd1bb2eaebe673a52b7` | CC BY-SA 4.0 | `data/hyundai/pids/tauofthesun/` | 8 dosya / 14.534 B | 3 CSV (Transmission 781 B, Additional_7 681 B, Experimental_3 354 B; toplam 18 PID satırı) + README/LICENSE.md/PROVENANCE/SOURCES/COMPATIBILITY |
| `EsaHub/EscoEvObdScanner` · `722f12c203a1ff1ced0fbcff01316c5a67d22ad2` | CC BY 4.0 (car files; kod MIT) | `data/hyundai/pids/esco-ev-obd/` | 3 dosya / 42.494 B | `kia-eniro.json` (16.362 B; Kia e-Niro / Kona Electric 2018–2022), `kia-niro-ev-2022.json` (25.390 B), `LICENSE.md` (742 B) |
| `variousdemeanors/kefico-med17-diag-actuators` · `3837d44358ac2bbca87cbaff11ea66467d42055b` | MIT | `data/hyundai/refs/kefico-med17-actuators/` | 2 dosya / 6.924 B | `README.md` (5.852 B; Kefico MED17.9.8/MEDG17.9.8 Hyundai/Kia KWP2000 aktüatör test komut referansı, yalnız doküman) + `LICENSE` (1.072 B) |

Notlar:
- `JejuSoul` ve `tauofthesun` repolarında lisans dosyası yoktur; `JejuSoul`
  yaygın topluluk PID koleksiyonudur (lisanssız, lokal/gitignored, kişisel/
  ticari olmayan kullanım kararı), `tauofthesun` `LICENSE.md` içinde CC BY-SA
  4.0 belirtir (GitHub API `NOASSERTION`). `dragz/egmpdbc` ve
  `Sterlingarcher2525/ioniq5-can` için de lisans dosyası yoktur.
- `imuhavi/HKMC-EV-Torque-Plugin` (`ef4e3759e822ee5898ecea48a0344a2af2fbd3a2`)
  yalnız JejuSoul Soul EV CSV'lerinin Android varlık kopyalarını içerdiği için
  indirilmedi (mükerrer). `lemoyneiv/obd-gen5w` (AGPL-3.0 Android mod) veri
  dosyası içermediği için atlandı.
- `HaulLogic/obd2-core` (API `NOASSERTION`; repoda `LICENSE-APACHE` +
  `LICENSE-MIT`) tree'si 168 blob tarandı: **Hyundai/Kia/Genesis dosyası yok**
  (yalnız Chevy Duramax, Ford Power Stroke, Ram Cummins embedded YAML'ları);
  `data/hyundai/obd2core/` için 0 dosya indirildi.

### 2.7 `scan_hyundai_dir("data/hyundai")` çıktısı (gerçek)

| Kaynak dizini | `dbc_files` | `dbc_messages` | `dbc_signals` | `caruspex_files` | `obdb_repos` | `obdb_commands` | `obdb_signals` | `dtc_files` | `other_files` |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `caruspex` | 0 | 0 | 0 | 15 | 0 | 0 | 0 | 0 | 0 |
| `dtc` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 6 | 4 |
| `obdb` | 0 | 0 | 0 | 0 | 72 | 5.392 | 33.420 | 0 | 212 |
| `opendbc` | 15 | 856 | 6.427 | 0 | 0 | 0 | 0 | 0 | 6 |
| `pids` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 83 |
| `refs` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 2 |
| **TOPLAM** | **15** | **856** | **6.427** | **15** | **72** | **5.392** | **33.420** | **6** | **307** |

Dosya bütünlüğü: 15 DBC + 15 caruspex + 72 `default.json` + 212 diğer obdb +
6 DTC JSON + 4 DTC lisans + 83 pids + 6 opendbc diagram/lisans + 2 refs = **415
dosya**; toplam **10.875.992 B**. Tüm 15 DBC ve 72 `default.json` başarıyla
parse edildi (0 parse hatası).

| DBC dosyası (`data/hyundai/opendbc/…`) | Mesaj / sinyal |
| :--- | ---: |
| `hyundai_2015_ccan.dbc` | 113 / 1.154 |
| `hyundai_2015_mcan.dbc` | 171 / 1.184 |
| `hyundai_i30_2014.dbc` | 32 / 415 |
| `hyundai_santafe_2007.dbc` | 13 / 49 |
| `hyundai_can.dbc` | 146 / 1.325 |
| `hyundai_canfd.dbc` | 51 / 648 |
| `hyundai_palisade_2023.dbc` | 64 / 723 |
| `_hyundai_canfd_common.dbc` | 37 / 113 |
| `kona-ev-dbc/pcan.dbc` | 107 / 445 |
| `kona-ev-dbc/bcan.dbc` | 7 / 4 |
| `kona-ev-dbc/ccan.dbc` | 2 / 1 |
| `kona-ev-dbc/comp_can.dbc` | 5 / 12 |
| `egmpdbc/ioniq5-2022.dbc` | 29 / 93 |
| `ioniq5-can/dbc/I5_with_torque_pids.dbc` | 77 / 259 |
| `ioniq5-can/dbc/DAS_motor_speeds.dbc` | 2 / 2 |
| **TOPLAM (15)** | **856 / 6.427** |

### 2.8 İkinci tur arama notları (GitHub repo + code search)

`gh api search/repositories` ve `gh api search/code` sorguları (rate-limit
nedeniyle sınırlı sayıda; sonuçlar 2026-12-24):

| Sorgu / kaynak | Sonuç | Karar |
| :--- | :--- | :--- |
| `orgs/OBDb/repos` 1–10. sayfa (954 repo) | 76 isim eşleşmesi → 72 gerçek repo | **indirildi** (bkz. §2.4) |
| `hyundai dtc json in:path` | `kierandrewett/obd`, `parhipov/OBDScanner`, `Libre-Diagnosctic`, `petrpatek/obd2-mcp-server`, `abrahdev/karter`, `NOMI-214/DriveIntel_Model` | İlk 3'ü **indirildi**; `petrpatek` lisanssız (DTC codes/procedures/submodels JSON), `NOMI-214` lisanssız 4+ MB model DTC dosyaları, `abrahdev/karter` AGPL şablonları (144 B/13 KB, gerçek veri değil) → indirilmedi |
| `kia dtc json in:path` | `Battery-Emulator` (`kia_egmp_dtc.json`), `Libre`, `kierandrewett`, `petrpatek`, `karter`, `NOMI-214` | `Battery-Emulator` **indirildi** (GPL-3.0, 11 kayıt); diğerleri yukarıdaki gerekçelerle atlandı |
| `genesis dtc in:path` | `suburbazine/hyundai-meego` (2015 Genesis MeeGo infotainment C++ kaynağı) + alakasız blockchain dosyaları | Teşhis ECU verisi değil → indirilmedi |
| `hyundai ecu in:path extension:json` | `panda-zhao/panda-zhao.github.io` `ymiot/UDS/11-现代-Hyundai/11/ECUs.json` (7,4 KB), `en.json` (498 KB), `cn.json` (498 KB), `resource/*_text.js` (6,3 MB) | Lisans yok, kaynak/atıf belirsiz (GDS/KDS türevi olabilecek yeniden yayın) → **indirilmedi**, deep-search adayı (§4/§5) |
| `hyundai odx`, `kia odx` | Yalnız gürültü/kelime listeleri; gerçek ODX/PDX yok | Bulunamadı |
| `hyundai seed key` | Gürültü (kelime listeleri); UnlockECU portu zaten `seedkey.rs` içinde (`hyundai-simk`) | Yeni algo yok |
| `hyundai dbc` / `egmp dbc` / `kia ev6 dbc` repo araması | `projectgus/kona-ev-dbc` (MIT), `dragz/egmpdbc` (lisanssız), `Sterlingarcher2525/ioniq5-can` (lisanssız) | **indirildi** (DBC'ler; 18 MB canlog atlandı) |
| `hyundai kia ev pids`, `hyundai obd pid` | `JejuSoul/OBD-PIDs-for-HKMC-EVs`, `ZuinigeRijder/OBDII`, `gdincu/HyundaiElantraCN7_OBD2_PIDs`, `Esprit1st/...`, `imuhavi/HKMC-EV-Torque-Plugin` | İlk 4'ü **indirildi**; `imuhavi` mükerrer → atlandı |
| `hyundai diagnostic`, `kia diagnostic` | `tauofthesun-arch/...Transmission-Diagnostics`, `EsaHub/EscoEvObdScanner`, `Damdoum75/diag_master` (kod), `distantsoil/hmg_diag` (USB stick), `variousdemeanors/kefico-med17-diag-actuators` | `tau`, `Esco`, `kefico` **indirildi**; `diag_master`/`hmg_diag` veri dosyası yok → atlandı |
| `aarontrank/carlink` (MIT) | Kona EV wiki + OBDb/JejuSoul türevi bilgi tabanı (markdown) | Ham veri değil, türev doküman → indirilmedi |
| `angroyer/dtc-utils` (MIT) | Python script/log; sözlük verisi yok | İndirilmedi |
| `treinadorandreluis/genesis-obd2` | Boş repo (0 KB) | İndirilmedi |

Sonuç: açık kaynakta Hyundai/Kia/Genesis için **gerçek ECU tanım JSON'u
(ddt4all/GDS formatı), ODX/PDX DiagLayer paketi, DID/rutin/seed-key tablosu
veya ddt4all projesi bulunamadı**; bulunanlar DBC (15), OBDb signalset (72
repo), Caruspex CSV (15), DTC JSON (6), Torque/EV PID CSV/JSON koleksiyonları
(83 dosya) ve Kefico aktüatör referans README'sidir. GDS/KDS kapalı kaynak
ekosistemdir; ikililer kullanılmadı.

---

## 3. Entegrasyon: `oem_hyundai.rs` API

Dosya: `crates/openlaunch-core/src/oem_hyundai.rs` (yalnız std + crate içi
`automotive9`, `dbc`, `json`, `obdb`, `transport`; harici crate yok). `lib.rs`
zaten `pub mod oem_hyundai;` kaydını içeriyordu; paylaşılan dosya
değiştirilmedi.

| Öğe | İmza / açıklama |
| :--- | :--- |
| `HyundaiTier` | `pub enum HyundaiTier { A, B }`, `as_str() -> &'static str` (`"A"`/`"B"`) |
| `HyundaiModel` | `pub struct HyundaiModel { id, brand, model, years, platform, tier }` (`&'static str` alanları + `HyundaiTier`) |
| `HYUNDAI_MODELS` | `pub static HYUNDAI_MODELS: &[HyundaiModel]` — 37 aile, marka sırası `hyundai` (16), `kia` (13), `genesis` (8) |
| `tier_a_models()` | `Vec<&'static HyundaiModel>` — 22 Tier A |
| `tier_b_models()` | `Vec<&'static HyundaiModel>` — 15 Tier B |
| `models_by_brand(brand)` | Marka id'sine göre (trim, case-insensitive) katalog sırası; bilinmeyen marka boş |
| `model_by_id(id)` | Id'ye göre (trim, case-insensitive) `Option<&'static HyundaiModel>` |
| `HyundaiSources` | `root, dbc_files, dbc_messages, dbc_signals, caruspex_files, obdb_repos, obdb_commands, obdb_signals, dtc_files, other_files` + `to_json()` (10 alanlı JSON objesi) |
| `scan_hyundai_dir(dir)` | `Result<HyundaiSources>`; özyinelemeli sıralı tarama; `*.dbc` → `DbcDatabase::parse` (malformed dosya sayılır, mesaj/sinyal eklemez); `caruspex` bileşeni altındaki diğer dosyalar → `caruspex_files`; `obdb` + `default.json` → `obdb_repos` (her zaman sayılır) + `ObdbFile::parse` ile komut/sinyal; `dtc` altındaki `.json` → `dtc_files`; kalanlar → `other_files`. Eksik/okunamayan/dosya yolu → `Err(Error::Io)` |
| `hyundai_report_json(sources)` | Deterministik JSON: `models_total`, `tier_a_total`, `tier_b_total`, `brands` (`[{brand, models, tier_a, tier_b}]`, sıra hyundai/kia/genesis), `models` (`[{id, brand, model, years, platform, tier}]`), opsiyonel `sources` (`Some` ise) |
| `hyundai_dtc_lookup(auto9, code)` | `hyundai`, `kia`, `genesis` marka id'leri için `automotive9::brand_manufacturers` → `Auto9Db::lookup_named`; `(manufacturer, description)` çiftleri, dedupe, sıra korumalı; bugün eşleme/sözlük olmadığı için boş döner |

Ana ajan CLI entegrasyonu için öneri: `oem-hyundai` alt komutu
`hyundai_report_json(Some(&scan_hyundai_dir("data/hyundai")?))` çıktısını
`json::stringify` ile basabilir; `--dtc` için `hyundai_dtc_lookup(&auto9, code)`
kullanılabilir; katalog sorguları `tier_a_models()` / `models_by_brand()` /
`model_by_id()` üzerinden yapılabilir. Marka kimlikleri `hyundai`, `kia`,
`genesis` olarak `vin.rs`/`brands.rs` mevcut `hyundai`/`kia` paketleriyle
uyumludur (`genesis` yeni bir kimliktir; paylaşılan dosyalara eklenmedi).

---

## 4. Eksikler (gap list) ve entegrasyon uyarıları

### 4.1 Kritik içerik eksikleri (`BLOCKED-USER-SEARCH` / `BLOCKED-HARDWARE`)

1. **ECU JSON / ddt4all projesi yok:** `data/ddt4all/` 179 proje yalnız
   Renault/Dacia/Nissan/Mercedes/Lada; Hyundai/Kia/Genesis için 0 proje, 0
   ddt4all ECU JSON, 0 request/DID/rutin.
2. **ODX/PDX yok:** `odx.rs` parser mevcut, ancak üç marka için hiçbir
   `.odx`/`.pdx` dosyası yok.
3. **DID / rutin / aktüatör / seed-key verisi yok:** CAN ID/DID tabloları
   (DBC'ler ve Caruspex/OBDb PID'leri dışında) yok; Kefico README'si yalnız
   referans doküman. `seedkey.rs` yalnız `hyundai-simk` algoritmasını içerir;
   ECU başına SIMK başlangıç değerleri ve Kia/Genesis özel algoritma tabloları
   yok. GDS/KDS kapalı kaynak; veri yok.
4. **Automotive-9 Hyundai/Kia/Genesis sözlüğü yok:** `brand_manufacturers`
   üç marka için de boş; `--auto9` bu markalarda sonuç döndürmez. Lokal DTC
   JSON'ları (6 dosya / 395 kayıt) farklı şemalarda ve `Auto9Db`'ye bağlı
   değil; `hyundai_dtc_lookup` bugün daima boş döner (fonksiyon hazır).
5. **Genesis entegrasyon boşlukları:** `brands.rs`'te Genesis simülasyon
   paketi yok; `vin.rs` WMI tablosunda Genesis yok; `dtc_resolver.rs`
   `corporate_family`/`family_chain` Genesis'i `generic`'e düşürür.
6. **OBDb model kapsamı boşlukları:** Genesis GV70/G90/GV90/Electrified
   G80/GV70, Kia EV5/Ray, Hyundai Casper/ix35/ix20 için OBDb repo'su yok;
   Kia EV3/EV9 ve Hyundai IONIQ 9 gibi yeni EV'lerde sinyal setleri sınırlı
   olabilir. Kia-Rondo, Kia-K8, Hyundai-Tiburon, Hyundai-Genesis-Coupe
   repoları boştur (0 komut).
7. **GDS/KDS ve lisanssız kaynaklar:** Hyundai GDS / Kia KDS ikilileri ve
   `panda-zhao` `ymiot/UDS` gibi lisanssız/kaynağı belirsiz UDS dökümleri
   kullanılmadı; bunlar kullanıcı deep-search promptu ile araştırılmalıdır.
8. **Gerçek donanım doğrulaması yok — `BLOCKED-HARDWARE`:** tüm testler
   fixture/simülatör + lokal veri taraması; gerçek araç/ECU üzerinde CAN,
   UDS, DTC, aktüatör veya seed-key doğrulaması yapılmadı.

### 4.2 Önerilen sıradaki adımlar (küçük, izole)

- `docs/gaps_hyundai.md` ledger'ındaki DTC JSON'larını (kaynak/lisans uygun
  olanları) `Auto9Db` şemasına normalize edip `automotive9::brand_manufacturers`
  için `hyundai`/`kia`/`genesis` eşlemesi eklemek (paylaşılan dosya
  değişikliği ana ajan/başka WP işi; bu modülde kod değişikliği gerekmez).
- Genesis için `brands.rs` simülasyon paketi + `vin.rs` WMI + `dtc_resolver.rs`
  `corporate_family` kaydı (paylaşılan dosya değişikliği).
- Topluluk PID/DBC koleksiyonlarını (JejuSoul, Caruspex, Esco, OBDb) içe
  aktaran ayrı bir importer ile Tier A modellerde canlı okuma testleri.
- Kullanıcı deep-search promptu ile ECU JSON/ODX/PDX/DID/rutin/seed-key
  verisi sağlandığında `oem_hyundai.rs` tarayıcısına yeni kaynak türleri
  eklemek (şu an yalnız `dbc`, `caruspex`, `obdb`, `dtc`, `other` sayılır).

---

## 5. Kullanıcı deep-search prompt'u — `BLOCKED-USER-SEARCH`

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için
Hyundai / Kia / Genesis OEM veri derinliğini artırmak. Aşağıdaki
marka/model/ECU/veri eksiklerini deep search ile internette ara ve bulduğun
kaynakların URL'lerini, dosya türlerini ve içerik özetlerini (mümkünse
indirilebilir ham dosya/bağlantı) döndür.

Marka grubu: Hyundai / Kia / Genesis (WP4 öncelik #6)
Öncelikli modeller (Tier A): Hyundai i10/i20/i30 (2007–2025), Accent/Verna
(2006–2025), Elantra/Avante (2006–2025), Bayon (2021–2025), Kona/Kona Electric
(2017–2025), Tucson (2015–2025), Santa Fe (2015–2025), IONIQ 5 (2021–2025),
IONIQ 6 (2022–2025); Kia Rio (2011–2023), Ceed (2011–2025), Stonic
(2017–2025), Sportage (2011–2025), Niro/e-Niro/Niro EV (2016–2025), EV6
(2021–2025); Genesis G70/G80 (2017–2025), GV70/GV80 (2020–2025), GV90
(2025+).
Tier B adayları: Hyundai ix35, ix20, Casper, IONIQ Electric/Hybrid, IONIQ 9;
Kia Picanto, Sorento, Soul/Soul EV, EV3, EV5, EV9, Ray/Ray EV; Genesis GV60,
Electrified G80, Electrified GV70.

Elimizde olanlar (lokal, gitignored):
- data/hyundai/opendbc/: 15 DBC (commaai/opendbc 8 + Kona EV 4 + E-GMP
  IONIQ 5 1 + ioniq5-can 2), 856 mesaj / 6.427 sinyal; lisans MIT / topluluk.
- data/hyundai/caruspex/: 15 dosya (ecus/hyundai.csv, opendbc-hyundai-kia.csv,
  10 PID CSV, shapes/world_hyundai.csv, vehicles/world_hyundai.csv).
- data/hyundai/obdb/: 72 OBDb repo (default.json + generations.yaml + README +
  LICENSE), 5.392 komut / 33.420 sinyal; 4 repo boş.
- data/hyundai/dtc/: 6 DTC JSON (kierandrewett MIT, parhipov MIT, Libre
  AGPL-3.0, Battery-Emulator GPL-3.0; 395 kayıt) + 4 lisans.
- data/hyundai/pids/: JejuSoul 60 Torque CSV, ZuinigeRijder 2 CSV,
  gdincu Elantra CN7 CSV, Esprit1st IONIQ 5 2 CSV, tauofthesun 3 CSV,
  Esco e-Niro/Niro EV JSON'ları.
- data/hyundai/refs/kefico-med17-actuators/: Kefico MED17.9.8/MEDG17.9.8
  KWP2000 aktüatör referans README'si (MIT).
- seedkey.rs: hyundai-simk (HyundaiSIMKAlgo, 2 B seed/key, 36 tur,
  key=((key<<1)^seed)&0xFFFF, 2 B BE başlangıç değeri) mevcut; başka
  Hyundai/Kia/Genesis algo veya ECU parametre tablosu yok.
- Automotive-9: Hyundai/Kia/Genesis sözlüğü yok (10 marka: AlfaRomeo, BMW,
  Chrysler, Fiat, Ford, GM, Honda, Mitsubishi, Nissan, Volkswagen).
- ddt4all: Hyundai/Kia/Genesis projesi/ECU JSON'u yok (179 proje yalnız
  Renault/Dacia/Nissan/Mercedes/Lada).

Aranan eksikler:
1. Hyundai/Kia/Genesis ECU tanım dosyaları: ddt4all uyumlu ECU JSON/XML,
   Hyundai GDS / Kia KDS ECU tanım paketleri, DID/request listeleri,
   rutin/aktüatör test tanımları (özellikle i20/i30/Elantra CN7/Tucson/
   Sportage/Niro/EV6/IONIQ 5/IONIQ 6/G70/G80/GV70/GV80).
2. ODX/PDX (UDS diyagnostik katman) dosyaları; Genesis GV70/GV80/G90/GV90 ve
   Kia EV9/EV6/EV3 için.
3. Seed-key / SecurityAccess (0x27) verileri: HyundaiSIMKAlgo ECU başına
   başlangıç değerleri, Kia/Genesis özel algoritmalar, seviye tabloları.
4. Hyundai/Kia/Genesis marka-özel DTC sözlükleri (Automotive-9 veya
   OBDex formatına yakın, lisansı uygun; GDS/KDS kapalı ikilileri değil).
5. Eksik OBDb kapsamı: Genesis GV70/G90/GV90/Electrified G80/GV70, Kia EV5/
   Ray, Hyundai Casper/ix35/ix20 ve dolu olmayan boş repolar için signalset.
6. Lisansı net topluluk kaynakları: E-GMP (IONIQ 5/6, EV6, GV60, EV9),
   Kona Electric, Niro EV için DBC/PID/ECU JSON/ODX.

Aranacak kaynak türleri: GitHub/GitLab repoları (lisansı belirtilmiş),
ddt4all/GDS/KDS uyumlu ECU XML/JSON, ODX/PDX, DBC, Torque Pro PID CSV/JSON,
OBDb/OBDex/Automotive-9 türevleri, servis dokümanları/parça numaraları,
forum/arşiv linkleri, seed-key/routine/actuator tanımları. Kapalı kaynak
GDS/KDS kurulum ikililerini değil, açık lisanslı ham veri dosyalarını tercih
et.

Arama ipuçları: "Hyundai GDS ECU JSON", "Kia KDS DID list", "Genesis G80 ODX",
"Hyundai i30 DID", "Elantra CN7 ECU JSON", "IONIQ 5 ODX", "E-GMP DID",
"Hyundai SIMK seed key", "Hyundai Kia SecurityAccess 0x27", "Kia EV6 DBC",
"Hyundai Kona Electric CAN", "Genesis GV70 signalset", "ddt4all Hyundai",
"Hyundai DTC dictionary JSON", "Kia DTC list JSON" (lisans ve commit bilgisi
ile).

Beklenen çıktı formatı: kaynak URL + lisans + commit/branch + dosya türü +
boyut + ilgili model/ECU + bulunan dosyaların listesi; bulunamayanlar için
"bulunamadı" notu. Kapalı kaynak/ikili dosyalar ve lisanssız yeniden
yayınlanmış dökümler için kaynak ve lisans durumu açıkça belirtilsin.
```

---

## 6. Test kanıtı

Komutlar (`/home/kemal/Desktop/wt-hyundai`, `PATH` içinde `$HOME/.cargo/bin`):

```text
cargo test --offline --locked -p openlaunch-core oem_hyundai -- --nocapture
cargo test --workspace --offline --locked
```

- `oem_hyundai` hedefli test: **5 passed; 0 failed** (296 filtrelenmiş; core
  toplamı 301). Testler:
  1. `catalog_has_unique_ids_valid_brands_and_tiers` — ≥12 Tier A (22),
     ≥20 toplam (37), 3 marka, benzersiz lowercase-kebab id, marka önekleri,
     yıl aralığı biçimi ve PLAN yıl çıpaları, `model_by_id`/`models_by_brand`
     trim/case-insensitive davranışı.
  2. `scan_hyundai_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files` —
     sentetik fixture: 3 DBC (2 geçerli + 1 bozuk) → 4 mesaj / 8 sinyal,
     2 caruspex, 3 OBDb repo (2 geçerli + 1 bozuk `default.json`; repo sayılır)
     → 3 komut / 4 sinyal, 2 DTC JSON, 9 diğer dosya; `to_json` 10 alan;
     boş dizin sıfırları; eksik yol ve dosya yolu → `Error::Io`.
  3. `hyundai_report_json_is_deterministic_and_carries_sources` — toplamlar,
     marka sırası `hyundai`/`kia`/`genesis`, model alanları (6 alan), JSON
     determinizmi, `sources` yok/var davranışı.
  4. `hyundai_dtc_lookup_respects_brand_mapping_and_ignores_other_manufacturers`
     — Hyundai/Kia/Genesis + Ford fixture'ı; mevcut eşleme durumu boşsa boş
     sonuç, eşleme eklenirse beklenen eşlenmiş sonuç; Ford-only ve boş DB
     boş; üç marka için `brand_manufacturers` boş doğrulanır.
  5. `real_data_hyundai_smoke` — `data/hyundai` varsa gerçek tarama + parse
     kontrolleri; CI'da veri yoksa erken döner. Bu çalıştırmada:
     `dbc_files=15 dbc_messages=856 dbc_signals=6427 caruspex_files=15
     obdb_repos=72 obdb_commands=5392 obdb_signals=33420 dtc_files=6
     other_files=307`; `dbc_parsed=15 dbc_failed=0 obdb_parsed=72
     obdb_empty=4 obdb_failed=0`; `automotive9 total=31268 manufacturers=10
     Hyundai=None Kia=None Genesis=None`.

- Tam workspace testi: **openlaunch-core 301 passed (0 failed)** + **CLI 34
  passed (0 failed)** + boş hedef testleri (can-sim/doip-sim/sim) = toplam
  **335 passed; 0 failed; 0 ignored**; derleme uyarısı yok. Önceki WP0–WP4
  testleri (Renault, VAG, Stellantis, Ford, Automation-9, ddt4all, OBDb,
  seedkey vb.) yeşil kaldı.

- Veri bütünlüğü: `find data/hyundai -type f | wc -l` = **415**; toplam bayt
  **10.875.992 B** (Python `os.path.getsize` toplamı). Hiçbir dosya 2 MB
  üzeri değil; en büyük 397.249 B. Gitignored `data/` symlink'i altında
  yalnız `data/hyundai/` oluşturuldu; paylaşılan dosyalar değiştirilmedi.

---

## 7. Ana ajan entegrasyon notları

- `oem_hyundai.rs` yalnız kendi dosyasında; `lib.rs` değişikliği gerekmedi
  (`pub mod oem_hyundai;` zaten mevcut). `cargo test --workspace --offline
  --locked` yeşil.
- CLI için önerilen alt komut adı: `oem-hyundai` (mevcut `oem-stellantis`/
  `oem-ford`/`oem-vag` düzeni). `--json` doğrudan `hyundai_report_json(Some(
  &scan_hyundai_dir("data/hyundai")?))` çıktısını verebilir; kaynak sayıları
  `sources` objesinde 10 alanla gelir.
- DTC: `hyundai_dtc_lookup(&auto9, code)` bugün boş döner; CLI tarafında
  mevcut `dtc_resolver` `--auto9` akışı `brand_manufacturers` eşlemesi
  olmadığı için Hyundai/Kia/Genesis'te OEM DTC bulamaz; `hyundai-kia` aile
  tablosu (`--dtc-table`/`--oem-dir`) eşlemesi varsa tier-2 çalışır. Eşleme
  eklenmesi paylaşılan `automotive9.rs` değişikliği gerektirir (bu WP'de
  yapılmadı).
- Katalog kimlikleri: `hyundai`, `kia`, `genesis`; `brands.rs` mevcut
  `hyundai`/`kia` paketleriyle uyumlu, `genesis` için paket yok.
- Sonraki marka: **#7 Toyota / Lexus** (PLAN §10.3); bu worktree'de yalnız
  Hyundai/Kia/Genesis dosyaları oluşturuldu/değiştirildi.

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/hyundai` -> `main` merge (`lib.rs` çakışması `oem_gm` + `oem_hyundai` birlikte çözüldü); ana ajan CLI/MCP entegrasyonu: `oem-hyundai <hyundai_dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-hyundai` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-hyundai data/hyundai` -> `models_total=37` (22 Tier A + 15 Tier B; Hyundai 16, Kia 13, Genesis 8); `sources`: 15 DBC -> 856 mesaj / 6.427 sinyal, 15 Caruspex, 72 OBDb repo -> 5.392 komut / 33.420 sinyal, 6 DTC JSON, 307 diğer (415 dosya / 10,37 MiB).
  - `oem-hyundai data/hyundai dtc P0301 data/automotive9` -> `count=0` (Automotive-9'da Hyundai/Kia/Genesis sözlüğü yok; `brand_manufacturers` eşlemesi eklendiğinde otomatik çalışır).
- Toplam ana dal testleri: **306 core + 36 CLI** yeşil.


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak — `WP7`):**
  - `data/hyundai/dtc/` (10 dosya / 101 KB — `kierandrewett/{hyundai,kia}.json`, `libre-{hyundai,kia}.json`, `battery-emulator-kia-egmp.json`) ortak DTC okuyucuya bağlanacak (Automotive-9'da 0 olan Hyundai/Kia DTC kapsamını açar).
  - `data/hyundai/pids/` (83 dosya / 313 KB — IONIQ 5, Kia EV, Elantra CN7, `esco-ev-obd`) Torque CSV/JSON okuyucusuna bağlanacak.
- **Doğrulanmış yeni GitHub kaynakları (`WP8`):**
  - `https://github.com/JejuSoul/OBD-PIDs-for-HKMC-EVs` (7.79 MB): **60 `.csv`** Torque PID dosyası (Hyundai Kona EV, Ioniq Electric, Kia Niro EV, Soul EV — BMS hücre/SOH, HVAC, OBC, TPMS).
- **Kesin sınır (`BLOCKED-HARDWARE`):** Hyundai/Kia GDS/KDS kapalı servis rutinleri (ABS hava alma, direksiyon açısı, DPF) fiziksel araçta Y-splitter ile yakalanacaktır.
