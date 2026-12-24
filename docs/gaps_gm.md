# WP4 — GM / Opel Grubu (Opel, Vauxhall, Chevrolet, Cadillac, GMC, Buick) Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/gm` (`/home/kemal/Desktop/wt-gm`) ·
Kod: `crates/openlaunch-core/src/oem_gm.rs` (yeni, placeholder'dan dolduruldu) ·
Lokal veri: `data/gm/` (gitignored; `data` → `/home/kemal/Desktop/openlaunch-tr/data`;
toplam **289 dosya / 6.386.347 B ≈ 6,09 MiB**; 10 MB tercih hedefinin ve 40 MB
bütçesinin altında; en büyük dosya `data/gm/obdb/VauxhallOpel/signalsets/v3/default.json`
= 433.828 B). Hiçbir paylaşılan dosya değiştirilmedi; `git add/commit/push/merge`
yapılmadı, hiçbir repo klonlanmadı, 100 MB üzeri indirme yok.

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| GM grubu ddt4all projesi | **0** (lokal `data/ddt4all/` yalnız Renault 132, Dacia 17, Nissan 20, Mercedes/Daimler 6, Lada 4 projeleri; Opel/Vauxhall/Chevrolet/Cadillac/GMC/Buick/Holden yok) |
| GM ECU JSON / ddt4all `ecu-json` | **0** |
| GM ECU tanım dosyası (ODX/PDX/`.clb`/As-Built) | **0** |
| Opendbc GM/Cadillac/Opel DBC | Lokal veri yoktu → 12 DBC indirildi (8 GM Global A [6 kök + 2 generator/gm] + 3 Cadillac CT6 + 1 Opel Omega 2001) |
| Caruspex GM/Opel CSV + çeviri | Lokal veri yoktu → 8 dosya indirildi |
| OBDb GM signalset | Lokal veri yoktu (`data/obdb/` yalnız `nissan-leaf.json`; Stellantis ağacında 11 Vauxhall/Opel repo ayrı) → **65 repo** indirildi |
| Automotive-9 `GM` | **5.325 ham anahtar → 5.323 yüklenen kod** (`data/automotive9/GM.json`, 404.451 B; 2 quoted-duplicate artifact WP1'de filtrelenmiş) |
| Automotive-9 marka eşlemesi | `opel`/`vauxhall`/`chevrolet`/`cadillac`/`gmc`/`buick` → `["GM"]` (`automotive9::brand_manufacturers`) |
| OBDex genel DTC | 9.533 kayıt (marka bağımsız; GM'ye özel sözlük değil) |
| Rehberli fonksiyon / actuation | 21 guided + 10 actuation mevcut simülatör/ddt4all/ODX rutinleri; GM rutin/actuator verisi yok |
| Statik marka paketi | `brands.rs` içinde `opel` 9 ECU'lu simülasyon profili (Engine 0x7E0/0x7E8, ABS 0x760/0x768, Body 0x720/0x728, Gearbox 0x7E1/0x7E9, Airbag 0x7B0/0x7B8, Cluster 0x7D0/0x7D8, EPS 0x7A0/0x7A8, HVAC 0x7C0/0x7C8, Park 0x790/0x798) + 2 örnek DTC (P0300, P0401); ayrı `gm`/`chevrolet`/`cadillac`/`gmc`/`buick`/`vauxhall` paketi yok, gerçek DID/rutin verisi değil |
| Seed-key | `seedkey.rs`: UnlockECU (MIT) portu 16 algoritma + `psa` algoritması (GPL-3.0 portu) + `psa_app_keys`/`psa_keys.inc`; **GM/GMLAN seed-key tablosu yok ve `oem_gm`'e bağlanmadı** |
| GDS2 / Tech2 / DiagBox / Op-Com | Kapalı kaynak ticari araçlar; ikilileri/kodları kopyalanmadı, veri kaynağı olarak kullanılmadı |
| Gerçek donanım | `BLOCKED-HARDWARE` (araç/adaptör yok; tüm doğrulama fixture + lokal veri taraması) |

Not (PSA seedkey ve yeni Opel): Caruspex `ecus/opel.csv` başlığı "Opel and Vauxhall on
PSA electrics, from about 2019 on (Corsa F, Mokka B)" der; `seedkey.rs` içindeki PSA
algoritması/`psa_keys.inc` tablosu yalnız PSA ECU adları için kanıtlanmıştır. Bu
modellerin GM seed-key'i PSA transformuyla açıldığına dair elimizde **kanıt yok**;
`oem_gm` seed-key entegrasyonu içermez, yalnız not düşülür.

### 1.2 Bu iş paketiyle gelenler

- `oem_gm.rs` içinde **30 model ailesi** (hedef ≥10 Tier A, toplam ≥18):
  **11 Tier A + 19 Tier B**, 6 marka (`opel`, `vauxhall`, `chevrolet`, `cadillac`,
  `gmc`, `buick`). Girdiler yalnız açıklayıcı metadata (id, marka, model, yıllar,
  platform, tier); hiçbir CAN ID/DID/DTC/rutin uydurulmadı.
- `scan_gm_dir("data/gm")` gerçek tarama: **12 `.dbc` (12/12 parse → 855 mesaj /
  6.894 sinyal)**, **8 Caruspex dosyası**, **65 OBDb repo (11.209 komut / 12.919
  sinyal; 65/65 `default.json` parse)**, **6 DTC JSON**, **198 diğer dosya**.
- `gm_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak sayıları
  (deterministik JSON; marka sırası `opel`, `vauxhall`, `chevrolet`, `cadillac`,
  `gmc`, `buick`).
- `gm_dtc_lookup`: 6 GM marka kimliği için `automotive9::brand_manufacturers`
  üzerinden `lookup_named` (bugün hepsi `GM`; dedupe, sıra korumalı); tek
  `("GM", açıklama)` döner.
- Opendbc GM/Cadillac/Opel DBC (12), Caruspex GM/Opel CSV + çeviriler (8), OBDb
  GM signalsetleri (65 repo × 3–4 dosya), DTC JSON'ları (3 sağlayıcı, 6 JSON + 3
  lisans) ve `HaulLogic/obd2-core` Chevy Duramax spec'leri (2 YAML + lisanslar +
  README) lokal `data/gm/` altına seçmeli indirildi (ledger §2).

### 1.3 Mevcut repo yetenekleri (GM/Opel ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| Salt-okunur DBC reader + sinyal decode | `dbc.rs` | `DbcDatabase::parse`, `BO_`/`SG_`; `NS_` içindeki `BO_TX_BU_`/`SG_MUL_VAL_` atlanır; 12/12 GM DBC parse (855 mesaj / 6.894 sinyal) |
| OBDb Mode-$22/$21 importer | `obdb.rs` | `ObdbFile::parse`; 65/65 GM `default.json` parse (11.209 komut / 12.919 sinyal); canlı okuma yolu simülatör/fixture testli |
| Automotive-9 DTC sözlüğü | `automotive9.rs` + `data/automotive9/` | `GM` 5.323 kod; 6 GM marka kimliği → `GM`; `gm_dtc_lookup` tekilleştirir |
| DTC resolver | `dtc_resolver.rs` | `corporate_family("opel") = "gm"`, `family_chain("opel") = ["gm","chevrolet","oldsmobile","saturn"]`; diğer GM kimliklerinin (chevrolet/cadillac/gmc/buick/vauxhall) tier-1/family tablosu yoktur; `resolve_with_auto9` → `lookup_for_brand` 6 GM kimliğini de `GM` sözlüğüne eşler |
| OBDex genel DTC | `obdex.rs` | 9.533 kayıt; GM'ye özel DTC açıklaması/çevirisi değil |
| Statik marka paketi | `brands.rs` | `opel` 9 ECU simülasyon profili; gerçek tanım değil |
| ODX/PDX parser | `odx.rs` | Mevcut; GM ODX/PDX dosyası yok |
| Seed-key | `seedkey.rs` | PSA algoritması/`psa_keys.inc` mevcut; GMLAN/GM tablosu yok (aday kaynak §2.7'de, indirilmedi) |
| Modül tarayıcı / health | `health.rs` | `--bus auto` HS/MS-CAN sweep + STP53; GM Global A/B adlandırılmış modül profili yok |

### 1.4 `GM_MODELS` katalogu (30 model ailesi = 11 Tier A + 19 Tier B)

| id | Marka | Model | Yıllar | Platform | Tier |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `opel-corsa` | opel | Corsa (D / E / F) | 2006–2025 | Gamma II / CMP | A |
| `opel-astra` | opel | Astra (H / J / K / L) | 2004–2025 | Delta / Delta II / D2XX / EMP2 | A |
| `opel-insignia` | opel | Insignia (A / B) | 2008–2022 | Epsilon II / E2XX | A |
| `opel-mokka` | opel | Mokka (A / B) | 2012–2025 | Gamma II / CMP | A |
| `opel-crossland-grandland` | opel | Crossland / Grandland (X) | 2017–2025 | PF1 / EMP2 / STLA Medium | A |
| `opel-zafira` | opel | Zafira (B / Tourer) | 2005–2019 | Delta / Delta II | A |
| `opel-vivaro` | opel | Vivaro (A / B / C) | 2001–2025 | Renault Trafic / EMP2 | A |
| `opel-combo` | opel | Combo (C / D / E) | 2001–2025 | Gamma / Fiat Small / EMP2 | A |
| `opel-corsa-e` | opel | Corsa-e | 2019–2025+ | CMP | B |
| `opel-mokka-e` | opel | Mokka-e | 2020–2025+ | CMP | B |
| `opel-astra-e` | opel | Astra-e | 2023–2025+ | EMP2 | B |
| `opel-frontera-e` | opel | Frontera-e | 2024–2025+ | CMP | B |
| `vauxhall-corsa` | vauxhall | Corsa | 2006–2025 | Gamma II / CMP | B |
| `vauxhall-astra` | vauxhall | Astra | 2004–2025 | Delta / Delta II / D2XX / EMP2 | B |
| `chevrolet-aveo` | chevrolet | Aveo | 2006–2015 | Gamma / Gamma II | A |
| `chevrolet-cruze` | chevrolet | Cruze | 2008–2015 | Delta II | A |
| `chevrolet-captiva` | chevrolet | Captiva | 2006–2015 | Theta | A |
| `chevrolet-camaro` | chevrolet | Camaro | 2009–2024 | Zeta / Alpha | B |
| `chevrolet-corvette` | chevrolet | Corvette | 2005–2025 | Y-body / C8 | B |
| `chevrolet-bolt-ev` | chevrolet | Bolt EV | 2016–2023 | BEV2 (Gamma II) | B |
| `chevrolet-bolt-euv` | chevrolet | Bolt EUV | 2021–2023 | BEV2 (Gamma II) | B |
| `chevrolet-equinox-ev` | chevrolet | Equinox EV | 2023–2025+ | Ultium (BEV3) | B |
| `chevrolet-blazer-ev` | chevrolet | Blazer EV | 2023–2025+ | Ultium (BEV3) | B |
| `chevrolet-silverado-ev` | chevrolet | Silverado EV | 2023–2025+ | BT1 | B |
| `cadillac-ct5` | cadillac | CT5 | 2019–2025 | Alpha II | B |
| `cadillac-lyriq` | cadillac | Lyriq | 2022–2025+ | Ultium (BEV3) | B |
| `gmc-hummer-ev` | gmc | Hummer EV | 2022–2025+ | BT1 | B |
| `gmc-sierra-ev` | gmc | Sierra EV | 2023–2025+ | BT1 | B |
| `buick-enclave` | buick | Enclave | 2007–2025 | Lambda / C1XX | B |
| `buick-encore` | buick | Encore | 2012–2025 | Gamma II / GEM | B |

Marka dağılımı: `opel` 12 (8 A + 4 B), `vauxhall` 2 (0 A + 2 B), `chevrolet` 10
(3 A + 7 B), `cadillac` 2 (0 A + 2 B), `gmc` 2 (0 A + 2 B), `buick` 2 (0 A + 2 B).
Toplam **30 = 11 Tier A + 19 Tier B**.

PLAN §10.3 GM satırındaki hedef ailelerin tamamı Tier A kapsamındadır:
Opel Corsa D/E/F (2006–2025), Astra H/J/K/L (2004–2025), Insignia A/B
(2008–2022), Mokka (2012–2025) + Crossland/Grandland (2017–2025), Zafira
(2005–2019), Vivaro/Combo (2001–2025); Chevrolet Aveo/Cruze/Captiva (PLAN
penceresi 2006–2015; Cruze J300 için 2008–2015). Camaro/Corvette, Vauxhall
rebadge'leri, EV'ler (Corsa-e/Mokka-e/Astra-e/Frontera-e, Bolt EV/EUV, Equinox
EV, Blazer EV, Silverado EV, Lyriq) ve yeni/niş modeller (CT5, Hummer EV,
Sierra EV, Enclave, Encore) Tier B'dedir. Holden/daewoo/Saturn model katalogda
yok; Holden yalnız OBDb verisinde (4 repo) legacy olarak mevcuttur. Platform
dizgileri açıklayıcıdır; hiçbir tanımlayıcı (CAN ID/DID/DTC/rutin) içermez.

---

## 2. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / gerçek sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com`
URL'leriyle yapıldı; hiçbir repo klonlanmadı, 100 MB üzeri indirme yok, en
büyük indirilen dosya 433.828 B (`VauxhallOpel/signalsets/v3/default.json`).
`data/gm/` toplamı **289 dosya / 6.386.347 B (≈6,09 MiB)**. Lisans dosyaları
her kaynağın altına kopyalandı. OBDb verisi CC BY-SA 4.0'dır (atıf zorunlu;
repo README'lerinde ürün sevkiyatı öncesi iletişim notu vardır); lisansı
belirsiz/NOASSERTION kaynaklarda proje kararı (2026-12-24: kişisel/ticari
olmayan kullanım, veri lokal ve gitignored) geçerlidir; GDS2/Tech2 gibi kapalı
kaynak ikililer kopyalanmadı.

URL biçimi: `https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<path>`.

### 2.0 Özet ledger

| Kaynak | URL | Commit | Lisans | Dosya / Bayt | Lokal yol | Gerçek tarama katkısı |
| :--- | :--- | :--- | :--- | ---: | :--- | :--- |
| `commaai/opendbc` | https://github.com/commaai/opendbc | `dfc2b59919384371df3ae7fcd931f86515ea9c77` | MIT | 13 / 510.634 | `data/gm/opendbc/` | 12 DBC → 12 parse / 855 mesaj / 6.894 sinyal; 1 lisans `other_files` |
| `SenseiIssei/Caruspex` | https://github.com/SenseiIssei/Caruspex | `f1643d7dd8c2cf26452d377c872a14adf5bdba1d` | MIT | 8 / 44.745 | `data/gm/caruspex/` | 8 `caruspex_files` (2 ECU CSV + 1 opendbc CSV + 4 çeviri JSON + LICENSE) |
| `OBDb/*` (65 repo) | https://github.com/OBDb | repo başına `main` commit'i (§2.3) | CC-BY-SA-4.0 | 254 / 5.303.469 | `data/gm/obdb/<Repo>/` | 65 `obdb_repos` → 11.209 komut / 12.919 sinyal; 189 diğer dosya |
| `kierandrewett/obd` | https://github.com/kierandrewett/obd | `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | 4 / 343.130 | `data/gm/dtc/kierandrewett/` | 3 DTC JSON (chevy 5.387 + opel 75 + saturn 48 = 5.510 kayıt) |
| `parhipov/OBDScanner` | https://github.com/parhipov/OBDScanner | `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | 3 / 77.349 | `data/gm/dtc/parhipov/` | 2 DTC JSON (gm 460 + gm_hand 11 = 471 kayıt) |
| `dalathegreat/Battery-Emulator` | https://github.com/dalathegreat/Battery-Emulator | `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | 2 / 80.480 | `data/gm/dtc/battery-emulator/` | 1 DTC JSON (bolt_ampera 507 kayıt) |
| `HaulLogic/obd2-core` | https://github.com/HaulLogic/obd2-core | `8470fdc625f94b503b8db6d989bd89df8ca91c49` | API `NOASSERTION`; repoda Apache-2.0 OR MIT (`LICENSE-APACHE` + `LICENSE-MIT`) | 5 / 26.540 | `data/gm/obd2core/` | 5 `other_files` (2 YAML spec + 2 lisans + README) |
| **TOPLAM** | | | | **289 / 6.386.347** | `data/gm/` | **12 DBC (855/6.894), 8 Caruspex, 65 OBDb (11.209/12.919), 6 DTC JSON, 198 diğer** |

DTC JSON toplamı: 6 JSON / 6.488 ham kayıt (farklı şemalar, mükerrer olabilir) +
3 lisans dosyası = 9 dosya / 500.959 B; tarayıcıda `dtc_files=6`, lisanslar
`other_files` içinde (3) sayılır.

### 2.1 `commaai/opendbc` — MIT · commit `dfc2b59919384371df3ae7fcd931f86515ea9c77` (master)

Lokal kök: `data/gm/opendbc/` (`opendbc/dbc/...` + `LICENSE`). Toplam **13 dosya /
510.634 B**; 12/12 DBC parse → **855 mesaj / 6.894 sinyal**. Ağaç taramasında
GM/Cadillac/Opel eşleşen tüm `.dbc` dosyaları alındı (en büyüğü 232.156 B,
2 MB sınırının çok altında); `gm_global_b*` adlı bir DBC bu commit'te **yoktur**
(yalnız `gm_global_a_*`, Cadillac CT6 ve 2001 Opel Omega). `opendbc/car/gm/*`
Python kaynak kodu ve `generator` altındaki `.sh` üreteçleri veri olmadığı için
indirilmedi; repo 44 MB olduğundan klonlanmadı.

| Upstream path (`opendbc/dbc/…`) | Lokal yol | Boyut (B) | Parse (mesaj / sinyal) |
| :--- | :--- | ---: | ---: |
| `cadillac_ct6_chassis.dbc` | `data/gm/opendbc/opendbc/dbc/cadillac_ct6_chassis.dbc` | 2.495 | 6 / 23 |
| `cadillac_ct6_object.dbc` | `data/gm/opendbc/opendbc/dbc/cadillac_ct6_object.dbc` | 232.156 | 294 / 2.720 |
| `cadillac_ct6_powertrain.dbc` | `data/gm/opendbc/opendbc/dbc/cadillac_ct6_powertrain.dbc` | 8.984 | 35 / 81 |
| `generator/gm/_community.dbc` | `data/gm/opendbc/opendbc/dbc/generator/gm/_community.dbc` | 751 | 2 / 10 |
| `generator/gm/gm_global_a_powertrain.dbc` | `data/gm/opendbc/opendbc/dbc/generator/gm/gm_global_a_powertrain.dbc` | 13.944 | 49 / 122 |
| `gm_global_a_chassis.dbc` | `data/gm/opendbc/opendbc/dbc/gm_global_a_chassis.dbc` | 1.581 | 4 / 9 |
| `gm_global_a_high_voltage_management.dbc` | `data/gm/opendbc/opendbc/dbc/gm_global_a_high_voltage_management.dbc` | 9.498 | 12 / 125 |
| `gm_global_a_lowspeed.dbc` | `data/gm/opendbc/opendbc/dbc/gm_global_a_lowspeed.dbc` | 3.420 | 13 / 27 |
| `gm_global_a_lowspeed_1818125.dbc` | `data/gm/opendbc/opendbc/dbc/gm_global_a_lowspeed_1818125.dbc` | 187.112 | 367 / 3.210 |
| `gm_global_a_object.dbc` | `data/gm/opendbc/opendbc/dbc/gm_global_a_object.dbc` | 45.166 | 60 / 520 |
| `gm_global_a_powertrain_expansion.dbc` | `data/gm/opendbc/opendbc/dbc/gm_global_a_powertrain_expansion.dbc` | 1.415 | 2 / 9 |
| `opel_omega_2001.dbc` | `data/gm/opendbc/opendbc/dbc/opel_omega_2001.dbc` | 3.053 | 11 / 38 |
| `LICENSE` | `data/gm/opendbc/LICENSE` | 1.059 | — (MIT) |

Not: `generator/gm/gm_global_a_powertrain.dbc` bir üreteç şablonu olsa da geçerli
DBC olarak parse edildi (49 mesaj / 122 sinyal); `_community.dbc` 2 mesaj / 10
sinyal. `cadillac_ct6_object.dbc` ana objeleri taşır (294/2.720).

### 2.2 `SenseiIssei/Caruspex` — MIT · commit `f1643d7dd8c2cf26452d377c872a14adf5bdba1d` (main)

Lokal kök: `data/gm/caruspex/`. Toplam **8 dosya / 44.745 B**.

| Upstream path | Lokal yol | Boyut (B) | İçerik |
| :--- | :--- | ---: | :--- |
| `LICENSE` | `data/gm/caruspex/LICENSE` | 1.068 | MIT |
| `data/ecus/gm.csv` | `data/gm/caruspex/ecus/gm.csv` | 3.965 | 18 veri satırı: GM/Chevrolet/Buick/Cadillac/GMC GMLAN modül adres listesi (ECM 7E0/7E8, TCM 7E2/7EA, BCM 241/641, BECM 7E4/7EC, sürüş motoru 7E1/7E9, elektronik vites 7E3/7EB, fren 7E6/7EE, hücre 7E7/7EF, 14DAxxF1/142AF1xx yeni nesil; kaynak notları sütununda ISO/opendbc/OVMS/OBDb) |
| `data/ecus/opel.csv` | `data/gm/caruspex/ecus/opel.csv` | 2.018 | 10 veri satırı: 2019+ PSA elektrikli Opel/Vauxhall (Corsa F, Mokka B) adresleri (7E0/7E8, 6A8/688, 6A9/689, 6B4/694, 6A2/682, 6A6/686, 590/58F, 6AD/68D, 6B5/695, 74A/64A; kaynak ISO/OBDb/Esco/opendbc/evDash) |
| `data/opendbc/opendbc-gm.csv` | `data/gm/caruspex/opendbc/opendbc-gm.csv` | 2.531 | 14 sinyal satırı + 16 `#@ match:` satırı: opendbc `3846073c45e5`'ten üretilmiş GM Global A dinleme (broadcast) sinyal profili; match'ler Buick (LaCrosse, Regal), Cadillac (ATS, Escalade, XT4), Chevrolet (Bolt EV, Equinox, Malibu, Silverado, TrailBlazer, Traverse, Volt), GMC (Acadia, Sierra, Yukon), Holden (Astra); kaynak `gm_global_a_powertrain.dbc` |
| `translations/source/core_dtcgm50.json` | `data/gm/caruspex/translations/source/core_dtcgm50.json` | 23.089 | 169 DTC etiket dizgisi (JSON dizi: id/de/en; `c-dtcgm50-*`) |
| `translations/tr/core_dtcgm50.json` | `data/gm/caruspex/translations/tr/core_dtcgm50.json` | 11.506 | 169 TR çeviri (JSON nesne id→metin) |
| `translations/source/core_gmlan1.json` | `data/gm/caruspex/translations/source/core_gmlan1.json` | 394 | 2 GMLAN arayüz etiketi (id/de/en) |
| `translations/tr/core_gmlan1.json` | `data/gm/caruspex/translations/tr/core_gmlan1.json` | 174 | 2 TR çeviri |

Not: `data/translations/.../core_dtcgm50.json` bir **DTC kodu sözlüğü değildir**
(Caruspex arayüz etiket çevirileri); `data/dtcs/` altında GM CSV'si yoktur,
`data/pids/` altında GM/Opel PID CSV'si yoktur. `data/shapes/` (us_ford_gm 249 KB,
world_gm 187 KB, world_opel 38 KB), `data/vehicles/` (world_gm 96 KB vb.) ve
`crates/` kaynakları diyagnostik veri olmadığı için indirilmedi; 262 MB repo
klonlanmadı. Repo `data/dtc/` altında yalnız `uncertain.md` vardır.

### 2.3 OBDb organizasyonu — CC-BY-SA-4.0 · 65 repo (her biri kendi `main` commit'i)

Lokal kök: `data/gm/obdb/<Repo>/`. `orgs/OBDb/repos` 954 repo döndürdü; GM
markaları için 91 eşleşme içinden hedef modeller + Tier B EV/niş + legacy
Holden için **65 repo** seçildi. Her repo için mevcut olan 4 dosya indirildi:
`signalsets/v3/default.json`, `generations.yaml`, `README.md`, `LICENSE`
(her LICENSE 20.145 B CC-BY-SA-4.0; 6 marka şemsiye reposunda `generations.yaml`
yoktur → 59 generations + 65 default + 65 README + 65 LICENSE = **254 dosya /
5.303.469 B**). 65/65 `default.json` başarıyla parse edildi (0 parse hatası);
**54 repo ≥1 komut içerir, 11 repo boş `commands: []` (381 B stub)**. Toplam
**11.209 komut / 12.919 sinyal**. Hiçbir dosya 2 MB üzeri değildir (en büyük
`VauxhallOpel/signalsets/v3/default.json` = 433.828 B). Tüm dosyalar için URL
tabanı `https://raw.githubusercontent.com/OBDb/<Repo>/<commit>/<path>`.

Marka özeti (komut/sinyal): Opel/Vauxhall 11 repo → 1.538 / 2.860 (8 boş);
Chevrolet 26 → 4.094 / 4.183 (2 boş: Blazer-EV, Silverado-EV); Cadillac 10 →
1.632 / 1.716; GMC 8 → 1.849 / 1.931; Buick 6 → 1.127 / 1.192 (1 boş:
Encore-GX); Holden 4 → 969 / 1.037. Toplam 65 → 11.209 / 12.919.

#### 2.3.1 OBDb repo tablosu (65 repo / 254 dosya / 5.303.469 B)

| Repo | Commit | default.json / generations.yaml / README.md / LICENSE (B) | Toplam (B) | Komut / sinyal |
| :--- | :--- | :--- | ---: | ---: |
| **Opel / Vauxhall (11 repo)** | | | | |
| `VauxhallOpel` | `4cec7bd171543a4c914f454f6668e9cf8ae1675b` | 433828 / — / 3342 / 20145 | 457.315 | 888 / 1746 |
| `VauxhallOpel-Astra` | `8e1eb37a613ee0baef087b463dfd4e3e6777a202` | 381 / 8327 / 1839 / 20145 | 30.692 | 0 / 0 |
| `Vauxhall-Astra` | `66ca1336ac9bb2665139a88fae19b9573b398d32` | 381 / 8422 / 2113 / 20145 | 31.061 | 0 / 0 |
| `VauxhallOpel-Corsa-e` | `75a3a9b3e473b0af56bafd732ac4b3f607deb267` | 134002 / 3212 / 1859 / 20145 | 159.218 | 325 / 557 |
| `Vauxhall-Mokka-e` | `46a9060ee5ee67d735d823eb477821eb7061fd85` | 381 / 2693 / 1844 / 20145 | 25.063 | 0 / 0 |
| `VauxhallOpel-Mokka` | `8a3ba48059939fe7e4baaa1959ade05e9da05a58` | 135408 / 4275 / 1853 / 20145 | 161.681 | 325 / 557 |
| `VauxhallOpel-Crossland` | `bef4ec52936111e8691c8e3fe4bff8d9ca0a8f78` | 381 / 4017 / 1865 / 20145 | 26.408 | 0 / 0 |
| `VauxhallOpel-Grandland-X` | `4d9408963adef1660b41f4904519fc5da870842e` | 381 / 5299 / 1857 / 20145 | 27.682 | 0 / 0 |
| `VauxhallOpel-Insignia` | `386d0414dcfb90191cee59522042bc9bb5d846b8` | 381 / 4644 / 1862 / 20145 | 27.032 | 0 / 0 |
| `VauxhallOpel-Zafira-B` | `36d9e3f570628cc18aa26f76e0f2bbf80b45518c` | 381 / 2178 / 1848 / 20145 | 24.552 | 0 / 0 |
| `VauxhallOpel-Ampera` | `d02d8873c98a95902f6542ccccf87d62aa0de590` | 381 / 4363 / 1856 / 20145 | 26.745 | 0 / 0 |
| **Chevrolet (26 repo)** | | | | |
| `Chevrolet` | `c12338b566f192f2cb5d42667185c098eacb4f89` | 191801 / — / 4320 / 20145 | 216.266 | 616 / 680 |
| `Chevrolet-Aveo` | `6b78d8c0ac0296294ee7b39fb8961de528f19e2a` | 31692 / 4478 / 1838 / 20145 | 58.153 | 116 / 116 |
| `Chevrolet-Blazer` | `310cd173cf2dc860f121cc57debe57a05ce2246e` | 58605 / 6189 / 1844 / 20145 | 86.783 | 194 / 197 |
| `Chevrolet-Blazer-EV` | `438e7e470574600f5cf7bba1883d41de295371f3` | 381 / 1182 / 1853 / 20145 | 23.561 | 0 / 0 |
| `Chevrolet-Bolt-EUV` | `f409505bf6f741ee4746e515d881b2e1f25823eb` | 79371 / 1456 / 1200 / 20145 | 102.172 | 307 / 308 |
| `Chevrolet-Bolt-EV` | `e03d6215f0b82761caaedddd10c7e93818b05c32` | 97107 / 4054 / 2662 / 20145 | 123.968 | 317 / 318 |
| `Chevrolet-Camaro` | `117a30b0012deb5e60ce26839876f5f766c1cf63` | 44857 / 3577 / 5924 / 20145 | 74.503 | 148 / 151 |
| `Chevrolet-Colorado` | `204333cf9931a46b1f387bb274852286f5dbc578` | 52873 / 3104 / 993 / 20145 | 77.115 | 160 / 160 |
| `Chevrolet-Corvette` | `1ffa003bf9d5d9c7323b3888958b168f25720de7` | 68905 / 14319 / 1850 / 20145 | 105.219 | 213 / 216 |
| `Chevrolet-Cruze` | `c254f81739b4de4a9bde5089f9de9200e9cb9c24` | 35276 / 2306 / 3806 / 20145 | 61.533 | 122 / 122 |
| `Chevrolet-Cruze-Limited` | `f3ba160e74f45c0be2c43ad169273a188976dc81` | 28451 / 258 / 1865 / 20145 | 50.719 | 104 / 104 |
| `Chevrolet-Equinox` | `eeb7540358072ceab1f3b660dffb630dc4794d26` | 41732 / 3772 / 3376 / 20145 | 69.025 | 127 / 127 |
| `Chevrolet-Equinox-EV` | `73544348d028ff7f40406218c06eeb4be9813968` | 10991 / 1651 / 2711 / 20145 | 35.498 | 25 / 30 |
| `Chevrolet-Malibu` | `a3f41e4162becc51f86198931fa94209f65762c5` | 36451 / 4556 / 1844 / 20145 | 62.996 | 121 / 121 |
| `Chevrolet-Onix` | `3bdf9ae7c1e7cb6294c5368d5f17e0832155e9f5` | 27560 / 501 / 1838 / 20145 | 50.044 | 98 / 98 |
| `Chevrolet-Orlando` | `bc99763e2eacc812ce5e2043a3c6aecb14eff7bd` | 28641 / 437 / 1847 / 20145 | 51.070 | 104 / 104 |
| `Chevrolet-Sail` | `4fa3174854635758e9bdd7723924cb8b51505aac` | 21044 / 335 / 1838 / 20145 | 43.362 | 78 / 78 |
| `Chevrolet-Silverado-1500` | `bae8b7b5fea4e256752b767ee108644187fa39aa` | 67182 / 4150 / 3856 / 20145 | 95.333 | 203 / 206 |
| `Chevrolet-Silverado-EV` | `d2f2817e99bf79fe0d8f251d8bcea54ba6161438` | 381 / 1943 / 993 / 20145 | 23.462 | 0 / 0 |
| `Chevrolet-Sonic` | `695b0823d897b3f8f29a970b50dbaf1acf2c3f48` | 42360 / 1803 / 993 / 20145 | 65.301 | 144 / 144 |
| `Chevrolet-Spark` | `941739ca7761d18255376fb568cc84b0bd04dcf5` | 27865 / 2343 / 993 / 20145 | 51.346 | 99 / 99 |
| `Chevrolet-Tahoe` | `de73dc0fa6a18371d0ffac2943c64e6fc1884f36` | 52050 / 4557 / 1841 / 20145 | 78.593 | 153 / 156 |
| `Chevrolet-Trailblazer` | `580271ad16b81a89096abcbeafd9d822e8634a62` | 30444 / 3730 / 1859 / 20145 | 56.178 | 95 / 95 |
| `Chevrolet-Traverse` | `0e16776d9136c7d41164696e22bb63b9ed923dca` | 44384 / 5914 / 1850 / 20145 | 72.293 | 145 / 148 |
| `Chevrolet-Trax` | `7510d6400b484f361822dd2d9714780916bfaaf2` | 39360 / 3690 / 1838 / 20145 | 65.033 | 130 / 130 |
| `Chevrolet-Volt` | `fe09e3672318517ef05301fb9f173be9becada37` | 81033 / 2898 / 1838 / 20145 | 105.914 | 275 / 275 |
| **Cadillac (10 repo)** | | | | |
| `Cadillac` | `c676907d730f3563c191b8ec0517fc84eb6a3503` | 192376 / — / 4616 / 20145 | 217.137 | 616 / 686 |
| `Cadillac-ATS` | `95737f9b8a6fca1bfb6317025b0e1894fb22d57e` | 30596 / 346 / 1832 / 20145 | 52.919 | 115 / 115 |
| `Cadillac-CT4` | `790bae5c7c1aa1aa8fbc47814a6434d4f8e4e3f0` | 39953 / 899 / 1832 / 20145 | 62.829 | 124 / 127 |
| `Cadillac-CT5` | `6d9e401f124d60351e4107afdb33139e3ea43686` | 40932 / 1995 / 1832 / 20145 | 64.904 | 131 / 134 |
| `Cadillac-CT6` | `e38095fa906f1530eef7a7254b1c89664730265e` | 33681 / 271 / 1832 / 20145 | 55.929 | 108 / 108 |
| `Cadillac-CTS` | `ff5394001d14cb4ca58d12800583a803aa8fc2bd` | 36433 / 3087 / 1832 / 20145 | 61.497 | 137 / 137 |
| `Cadillac-Escalade` | `bf219530542edaa529a3ffa9b5d305e8b72c32fc` | 48381 / 5327 / 1847 / 20145 | 75.700 | 146 / 149 |
| `Cadillac-LYRIQ` | `c09799038e9b0291a33966c5c9c7bd64e0598220` | 12499 / 2051 / 1838 / 20145 | 36.533 | 25 / 30 |
| `Cadillac-SRX` | `4479be81350ec405534678dc47023e18fe46b729` | 28172 / 385 / 1832 / 20145 | 50.534 | 106 / 106 |
| `Cadillac-XT5` | `5ef733c0eb8ee87789886674eecdd54ed3f47142` | 37711 / 2901 / 1832 / 20145 | 62.589 | 124 / 124 |
| **GMC (8 repo)** | | | | |
| `GMC` | `d739507b0e2db8853abdaea953144bcb7825d2b3` | 188280 / — / 4039 / 20145 | 212.464 | 616 / 680 |
| `GMC-Acadia` | `f53194115c1429eb56d327481a33cb90f6e7de4d` | 44911 / 3783 / 1826 / 20145 | 70.665 | 137 / 140 |
| `GMC-Canyon` | `1fdbee18f120a83ae04423293a32a4ca725f9fc4` | 53553 / 3299 / 1826 / 20145 | 78.823 | 162 / 165 |
| `GMC-Sierra-1500` | `116c92398691b7706f3d1aaabd67330d053140f5` | 67848 / 4830 / 998 / 20145 | 93.821 | 214 / 217 |
| `GMC-Sierra-2500HD` | `a8a8578e8a73d0e8e6979fe79e299a7d62f37397` | 60700 / 1063 / 1847 / 20145 | 83.755 | 179 / 182 |
| `GMC-Sierra-3500HD` | `e8f2b9d4ef249d7bad99b75d28df2556ba65a7ea` | 52323 / 444 / 1847 / 20145 | 74.759 | 166 / 166 |
| `GMC-Terrain` | `c29beca5db83e0dc30fa209a7f4bf371c22300de` | 61559 / 4522 / 1829 / 20145 | 88.055 | 188 / 191 |
| `GMC-Yukon` | `5f5501fa76d14073e5b2cf85014a17b6e0001f93` | 60764 / 4999 / 1823 / 20145 | 87.731 | 187 / 190 |
| **Buick (6 repo)** | | | | |
| `Buick` | `fa6b4c01912c8890c41bed2d83cc02cdea98dc9f` | 189425 / — / 3556 / 20145 | 213.126 | 616 / 678 |
| `Buick-Enclave` | `4c1e7dfbfbe4aea4c13a7a7f11f73ed4ee51cbc5` | 32985 / 485 / 1835 / 20145 | 55.450 | 120 / 120 |
| `Buick-Encore` | `35a074eb87bc2d8571d1c88fa29fc2a2f82e1bbd` | 35997 / 2472 / 1832 / 20145 | 60.446 | 121 / 121 |
| `Buick-Encore-GX` | `15b4634d249f90fff3754cc96c5b80368cdc7215` | 381 / 2081 / 1841 / 20145 | 24.448 | 0 / 0 |
| `Buick-Envision` | `a1d9463958beee185341ba10481f0170a8e591ec` | 44050 / 3595 / 1838 / 20145 | 69.628 | 155 / 158 |
| `Buick-LaCrosse` | `cfd08e8b865e4eeb8b05f5fca4bccd7510b5cabc` | 32309 / 2476 / 993 / 20145 | 55.923 | 115 / 115 |
| **Holden — legacy Tier B (4 repo)** | | | | |
| `Holden` | `bf4c8d8e926c19698dd2f2d33293bfe2170047f1` | 190833 / — / 3186 / 20145 | 214.164 | 616 / 684 |
| `Holden-Colorado` | `d1276b425d882ca0dd40b71deda9b0c85844562b` | 34703 / 375 / 1841 / 20145 | 57.064 | 115 / 115 |
| `Holden-Commodore` | `47fe0db7fe529ab2587b412295c1d0375666ddb7` | 37499 / 5096 / 2273 / 20145 | 65.013 | 130 / 130 |
| `Holden-Cruze` | `041b87f883fc464a8efa0d98e798a65380edd000` | 30854 / 1843 / 1832 / 20145 | 54.674 | 108 / 108 |

Notlar:
- 6 marka şemsiye repo (`VauxhallOpel`, `Chevrolet`, `Cadillac`, `GMC`, `Buick`,
  `Holden`) marka geneli birleşik signalset taşır (616–888 komut); `generations.yaml`
  içermezler (—). Tekil model repolarının çoğu 100–320 komut arasındadır.
- **11 boş repo** (default.json 381 B, `commands: []`): `VauxhallOpel-Astra`,
  `Vauxhall-Astra`, `Vauxhall-Mokka-e`, `VauxhallOpel-Crossland`,
  `VauxhallOpel-Grandland-X`, `VauxhallOpel-Insignia`, `VauxhallOpel-Zafira-B`,
  `VauxhallOpel-Ampera`, `Chevrolet-Blazer-EV`, `Chevrolet-Silverado-EV`,
  `Buick-Encore-GX`. Bunlar repo/veri iskeleti olarak indirildi, komut katkısı 0.
- OBDb'de **olmayan** hedef repolar: `Chevrolet-Captiva` (yok), tekil `Opel-Corsa`
  (yalnız Corsa-e ve VauxhallOpel şemsiyesi), `GMC-Hummer-EV`, `GMC-Sierra-EV`
  (yok; şemsiye GMC 616 komut), `Chevrolet-Volt` dışında Ampera adı yalnız
  VauxhallOpel-Ampera (boş). `Holden-Colorado/Commodore/Cruze` legacy Tier B
  için alındı. `Ford-Sierra` (Ford kamyonu) ve `Lincoln-*` GM dışı olduğu için
  alınmadı; `Pontiac-Vibe` da alınmadı.
- OBDb README'lerinde CC BY-SA 4.0 atıf ve ürün sevkiyatı öncesi iletişim notu
  vardır; veri yalnız lokal/gitignored tutuldu.

### 2.4 DTC JSON sözlükleri (3 sağlayıcı, 6 JSON + 3 lisans)

Lokal kök: `data/gm/dtc/`. Toplam **9 dosya / 500.959 B**; tarayıcıda
`dtc_files=6` (JSON'lar sayılır, parse edilmez), 3 lisans `other_files`.

| Kaynak / commit | Lisans | Upstream path | Lokal yol | Boyut (B) | Kayıt |
| :--- | :--- | :--- | :--- | ---: | ---: |
| `kierandrewett/obd` · `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | `dtc_codes/chevrolet.json` | `data/gm/dtc/kierandrewett/chevrolet.json` | 334.614 | **5.387** (düz kod→açıklama) |
| aynı | MIT | `dtc_codes/opel.json` | `data/gm/dtc/kierandrewett/opel.json` | 5.089 | **75** |
| aynı | MIT | `dtc_codes/saturn.json` | `data/gm/dtc/kierandrewett/saturn.json` | 2.356 | **48** (legacy Tier B) |
| aynı | MIT | `LICENSE` | `data/gm/dtc/kierandrewett/LICENSE` | 1.071 | — |
| `parhipov/OBDScanner` · `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/dtc/gm.json` | `data/gm/dtc/parhipov/gm.json` | 67.764 | **460** (`{set:"gm", source:"Wal33D dtc-database (MIT, © Wal33D) …", codes:{code:{en,ru}}}`) |
| aynı | MIT | `core/data/dtc/gm_hand.json` | `data/gm/dtc/parhipov/gm_hand.json` | 8.514 | **11** (`codes:{…}` + `d`/`c`/`s` açıklama; elle yazılmış GM servis bilgisi; örn. C0575 Magnetic Ride) |
| aynı | MIT | `LICENSE` | `data/gm/dtc/parhipov/LICENSE` | 1.071 | — |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | `web_data/dtc/bolt_ampera_dtc.json` | `data/gm/dtc/battery-emulator/bolt_ampera_dtc.json` | 45.331 | **507** (JSON dizi `[{dtc,l_dsc,…}]`; Chevrolet Bolt / Opel Ampera) |
| aynı | GPL-3.0 | `LICENSE` | `data/gm/dtc/battery-emulator/LICENSE` | 35.149 | — |

Bu JSON'lar farklı şemalardadır (`kierandrewett` düz kod→metin, `parhipov`
`{set,source,codes:{code:{en,ru}}}` / `gm_hand` ek `d`/`c`/`s` alanlı, `Battery-Emulator`
dizi `[{dtc,l_dsc,…}]`); `Auto9Db` şemasına bağlanmadı, `oem_gm` yalnız sayar.
Toplam 6.488 ham kayıt (mükerrer olabilir). `Libre-Diagnosctic/libre-automotive-diagnostic`
ağacında GM DTC dosyası **yoktur** (yalnız audi/bmw/ford/honda/hyundai/kia/mazda/
nissan/toyota/volkswagen). Bu sözlükler `gm_dtc_lookup` tarafından kullanılmaz;
`gm_dtc_lookup` yalnızca Automotive-9 `GM` sözlüğüne bakar (5.323 kod).

### 2.5 `HaulLogic/obd2-core` — API `NOASSERTION`; repoda çift lisans Apache-2.0 OR MIT · commit `8470fdc625f94b503b8db6d989bd89df8ca91c49`

Lokal kök: `data/gm/obd2core/`. Toplam **5 dosya / 26.540 B**.

| Upstream path | Lokal yol | Boyut (B) | İçerik |
| :--- | :--- | ---: | :--- |
| `crates/obd2-core/src/specs/embedded/chevy_duramax_2004_turbo.yaml` | `data/gm/obd2core/chevy_duramax_2004_turbo.yaml` | 9.770 | Chevrolet Duramax 2004 turbo dizel spec iskeleti (kimlik/yıl/eşik; yorumda "inferred placeholders" işaretli) |
| `crates/obd2-core/src/specs/embedded/chevy_duramax_lbz.yaml` | `data/gm/obd2core/chevy_duramax_lbz.yaml` | 2.239 | Chevrolet Duramax LBZ spec iskeleti |
| `LICENSE-MIT` | `data/gm/obd2core/LICENSE-MIT` | 1.066 | MIT |
| `LICENSE-APACHE` | `data/gm/obd2core/LICENSE-APACHE` | 673 | Apache-2.0 |
| `README.md` | `data/gm/obd2core/README.md` | 12.792 | Proje README; lisans "Apache-2.0 OR MIT" satırı |

Not: Repo araç spesifikasyonları ve Rust kaynağı ağırlıklıdır; `vehicle-specs/chevy_duramax_2004_turbo.yaml`
(103.658 B) ve `examples/gm_dtc_probe.rs` / `gm_node_probe.rs` kaynak kodu
olduğu için indirilmedi. Bu YAML'lar ECU tanım/teşhis veri tabanı değil, araç
sağlık eşiği spec'idir; `oem_gm` tarafından parse edilmez (`other_files`).

### 2.6 `scan_gm_dir("data/gm")` çıktısı (gerçek)

| Kaynak dizini | `dbc_files` | `dbc_messages` | `dbc_signals` | `caruspex_files` | `obdb_repos` | `obdb_commands` | `obdb_signals` | `dtc_files` | `other_files` |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `caruspex` | 0 | 0 | 0 | 8 | 0 | 0 | 0 | 0 | 0 |
| `dtc` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 6 | 3 |
| `obd2core` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 5 |
| `obdb` | 0 | 0 | 0 | 0 | 65 | 11.209 | 12.919 | 0 | 189 |
| `opendbc` | 12 | 855 | 6.894 | 0 | 0 | 0 | 0 | 0 | 1 |
| **TOPLAM** | **12** | **855** | **6.894** | **8** | **65** | **11.209** | **12.919** | **6** | **198** |

Dosya bütünlüğü: 13 opendbc + 8 caruspex + 254 obdb + 9 dtc + 5 obd2core =
**289 dosya / 6.386.347 B**. Tüm 12 DBC ve 65 OBDb `default.json` başarıyla
parse edildi (0 parse hatası; 65/65 `default.json` geçerli JSON nesnesi; 11'i
boş komut listesi).

### 2.7 İkinci tur arama notları (GitHub code search + API)

`gh api search/code` sorguları (rate-limit nedeniyle seçmeli; sonuçlar
2026-12-24):

| Sorgu | Toplam | Bulunanlar / karar |
| :--- | ---: | :--- |
| `opel dtc json in:path` | 11 | `kierandrewett/obd` `opel.json` (zaten indirildi); `RishithSahu/vantage` `opel_omega_2001/dtc.json` (MIT, commit `9d11fb721a8646e49b7f957191e4f72167210096`, 906 B, 8 kod — **"illustrative" örnek**; indirilmedi); `laravelcompany/ecudocs.com` forum yedeği JSON'ları (veri değil); başka sözlük yok |
| `chevrolet dtc json in:path` | 9 | `kierandrewett/obd` `chevrolet.json` (indirildi); `petrpatek/obd2-mcp-server` `dtc_db/chevrolet/{codes,index,submodels,procedures}.json` (**lisans yok**, indirilmedi); `abrahdev/karter` (AGPL-3.0, indirilmedi); `car-hacking-village/Main-Badge-Firmware` firmware verisi (indirilmedi); `RishithSahu/vantage` `chevrolet_bolt_ev/dtc.json` (MIT, aynı commit, 2.021 B, 10 kod — illustrative; indirilmedi) |
| `gm dtc json in:path` | 292 | `Battery-Emulator` `bolt_ampera_dtc.json` + Caruspex `core_dtcgm50.json` (zaten indirildi); kalanı DTCG/figma/token gürültüsü; `parhipov/OBDScanner` `gm.json`/`gm_hand.json` ayrı taramada bulundu ve indirildi |
| `opel ecu json in:path` | 655 | `USAREUR-AF/goat-transformers` `packs/dbc-opel-omega-2001/vectors/*` (opendbc DBC vektör fixture'ları; ECU tanımı değil); `majiayu000/claude-skill-registry-data` gürültüsü; gerçek ECU JSON yok |
| `chevrolet ecu json in:path` | 111 | `Nitro4CSR/CSR2-CarPerformanceChangeTracker` oyun tork eğrileri; ECU tanımı yok |
| `gmlan seed in:path` | 1 | **`kaivyy/kiviTuner`** `crates/kivi-flashing/src/gm_seed_key_tables/{gmlan_table.rs,vpw_table.rs,gm_other_table.rs}` (GPL-3.0; proje 12.873 KB; commit `f25511810163dbcf82f96327cab5e9a30da5e8c6`; her tablo ~23,5 KB, `mod.rs` 7.259 B). **İndirilmedi/entegre edilmedi** — seed-key modülü bu iş paketinin dışında; gelecek tur için somut aday |
| `extension:odx opel` | 0 | Açık GitHub'da Opel ODX yok |
| `gm odx in:path` | 1.512 (gürültü) | `odxtools` ve ilgisiz `gm`/`odx` eşleşmeleri; GM ODX/PDX yok |
| `chevrolet odx in:path` | 0 | Chevrolet ODX yok |
| `opel seed in:path` | 418 (gürültü) | İlgisiz "seed" eşleşmeleri; GMLAN seed-key yalnız yukarıdaki `kiviTuner` |

Ek kontroller:
- `OBDb` org 954 repo taraması: GM markaları için 91 eşleşme; `Hummer`/`Sierra-EV`/
  `Captiva` adlı repo yok; `Chevrolet-Captiva` yok.
- `Libre-Diagnosctic/libre-automotive-diagnostic` ağacı: GM dosyası yok.
- `SenseiIssei/Caruspex`: GM için `data/ecus/` altında `gm.csv` +
  `opel.csv`; `data/dtcs/` GM yok; `data/pids/` GM yok.
- `commaai/opendbc` ağacı: 120 `.dbc` içinde GM/Cadillac/Opel eşleşmesi 12;
  `gm_global_b*` yok.
- `dalathegreat/Battery-Emulator`: GM için yalnız `bolt_ampera_dtc.json` (507
  kayıt) ve `BOLT-AMPERA-BATTERY.cpp` kaynak kodu (indirilmedi).
- `HaulLogic/obd2-core`: GM için 2 embedded Chevy Duramax YAML + probe örnekleri
  (kaynak kodu, indirilmedi).

Sonuç: açık kaynakta GM/Opel için **gerçek ECU tanım JSON'u, ODX/PDX DiagLayer
paketi, DID/rutin/seed-key/actuator/kalibrasyon tablosu, ddt4all projesi
bulunamadı**. Bulunanlar: opendbc DBC'leri (12), OBDb signalset'leri (65 repo),
Caruspex modül adres/çeviri CSV'leri (8 dosya), DTC JSON'ları (6 dosya) ve
Chevy Duramax sağlık eşiği YAML'ları (2). GDS2/Tech2/DiagBox/Op-Com gibi kapalı
araçların ikilileri kullanılmadı; açık lisanslı veri bulunamadı.

---

## 3. Entegrasyon: `oem_gm.rs` API

Dosya: `crates/openlaunch-core/src/oem_gm.rs` (yalnız std + crate içi modüller;
harici crate yok; `lib.rs`'te `pub mod oem_gm;` zaten kayıtlıydı, değiştirilmedi).

```rust
pub enum GmTier { A, B }                          // as_str() -> "A" | "B"
pub struct GmModel { pub id, brand, model, years, platform: &'static str, pub tier: GmTier }
pub static GM_MODELS: &[GmModel];                 // 30 kayıt (11 Tier A + 19 Tier B),
                                                  // ilk-görülme sırası: opel (12), vauxhall (2),
                                                  // chevrolet (10), cadillac (2), gmc (2), buick (2)

pub fn tier_a_models() -> Vec<&'static GmModel>;   // 11
pub fn tier_b_models() -> Vec<&'static GmModel>;   // 19
pub fn models_by_brand(brand: &str) -> Vec<&'static GmModel>; // case-insensitive, trim; bilinmeyen -> []
pub fn model_by_id(id: &str) -> Option<&'static GmModel>;     // case-insensitive, trim

#[derive(Clone, Debug, PartialEq)]
pub struct GmSources {
    pub root: String,
    pub dbc_files: usize,
    pub dbc_messages: usize,
    pub dbc_signals: usize,
    pub caruspex_files: usize,
    pub obdb_repos: usize,
    pub obdb_commands: usize,
    pub obdb_signals: usize,
    pub dtc_files: usize,
    pub other_files: usize,
}
impl GmSources { pub fn to_json(&self) -> Json; } // alan adları birebir aynı, deterministik

pub fn scan_gm_dir(dir: &str) -> Result<GmSources>;
pub fn gm_report_json(sources: Option<&GmSources>) -> Json;
pub fn gm_dtc_lookup(auto9: &Auto9Db, code: &str) -> Vec<(String, String)>;
```

### 3.1 `scan_gm_dir` kuralları

- Özyinelemeli, sıralı (deterministik) yürüyüş; yalnız dosya symlink'leri izlenir
  (dizin symlink'leri döngü önlemek için izlenmez).
- `*.dbc` (büyük/küçük harf duyarsız uzantı) → `dbc_files += 1`; içerik UTF-8
  (gerekirse lossy) okunur, `DbcDatabase::parse` başarılıysa mesaj/sinyal
  toplamları eklenir; bozuk/okunamayan dosya yalnız dosya sayılır, hata vermez.
- `caruspex` adlı dizin bileşeni altındaki DBC olmayan her dosya →
  `caruspex_files += 1` (DBC önceliği; `caruspex` içindeki `.json` çeviriler
  `dtc`/`other` sayılmaz).
- `obdb` adlı bileşen altındaki `default.json` (büyük/küçük harf duyarsız ad) →
  `obdb_repos += 1`; `ObdbFile::parse` başarılıysa komut ve sinyaller eklenir.
  **Bozuk/okunamayan `default.json` da repo sayılır** (komut/sinyal eklemez;
  `other_files`'a taşınmaz).
- `dtc` adlı bileşen altındaki `.json` dosyaları → `dtc_files += 1` (parse
  edilmez).
- Kalan her dosya → `other_files += 1`.
- Var olmayan, okunamayan veya dizin olmayan `dir` → `Err(Error::Io(..))`.

`data/gm` üzerinde `other_files=198`: 189 OBDb metadata/lisans + 1 opendbc
LICENSE + 3 dtc lisansı + 5 obd2core dosyası.

### 3.2 `gm_report_json` çıktısı

Anahtarlar: `models_total` (30), `tier_a_total` (11), `tier_b_total` (19),
`brands` (`[{brand, models, tier_a, tier_b}]`, ilk-görülme sırası:
`opel`, `vauxhall`, `chevrolet`, `cadillac`, `gmc`, `buick`), `models`
(`[{id, brand, model, years, platform, tier}]`, katalog sırası) ve `sources`
(`Some` ise `GmSources::to_json()`). `json::stringify` çıktısı iki çağrıda
birebir aynıdır; hiçbir tanımlayıcı içermez.

Marka sayıları: `opel` 12 (8/4), `vauxhall` 2 (0/2), `chevrolet` 10 (3/7),
`cadillac` 2 (0/2), `gmc` 2 (0/2), `buick` 2 (0/2) — parantez içi (Tier A / Tier B).

### 3.3 `gm_dtc_lookup`

`["opel", "vauxhall", "chevrolet", "cadillac", "gmc", "buick"]` marka kimlikleri
için `automotive9::brand_manufacturers` çağrılır (bugün her biri `["GM"]`),
`Auto9Db::lookup_named(manufacturer, code)` sonucu `(name, description)` çifti
olarak toplanır ve `out.contains(&pair)` ile tekilleştirilir. Kod normalizasyonu
(trim/büyük harf/tırnak) `Auto9Db::lookup_named` tarafından yapılır. Bugün
sonuç ya boş ya da tek `("GM", açıklama)` çiftidir; başka üreticide bulunan kod
dönmez. Gelecekte `automotive9` eşlemesi marka başına farklı üreticilere
ayrılırsa fonksiyon değişmeden hepsini tarar.

---

## 4. Eksikler (gap list) ve entegrasyon uyarıları

### 4.1 Kritik içerik eksikleri

| Eksik | Durum / kanıt |
| :--- | :--- |
| GM ECU tanım JSON'u (ddt4all uyumlu `ecu-json`) | **0**; `data/ddt4all/` yalnız Renault/Dacia/Nissan/Mercedes/Lada projeleri içerir; GitHub aramalarında Opel/Chevrolet/GM ECU JSON yok |
| GM ODX/PDX | **0**; `extension:odx opel` = 0, `chevrolet odx` = 0, `gm odx` gürültü; `odx.rs` parser hazır ama veri yok |
| DID / rutin / actuator / seed-key / kalibrasyon / As-Built tanımları | **0**; GDS2/Tech2/Op-Com kapalı kaynak; açık GMLAN seed-key adayı `kaivyy/kiviTuner` (GPL-3.0) yalnız not edildi, indirilmedi |
| GM'ye özel DTC açıklama motoru | `gm_dtc_lookup` yalnız Automotive-9 `GM` (5.323 kod) kullanır; lokal DTC JSON'ları (6 dosya / 6.488 ham kayıt) farklı şemalarda ve `Auto9Db`'ye bağlanmadı; EN/TR çeviri yok |
| OBDb boş repolar | 11 repo `commands: []` (Astra, Mokka-e, Crossland, Grandland X, Insignia, Zafira B, Ampera, Blazer EV, Silverado EV, Encore GX, Vauxhall-Astra) |
| OBDb kapsamı dışı hedefler | `Chevrolet-Captiva` repo yok; Hummer EV / Sierra EV repo yok; Corsa (benzinli) tekil repo yok; `gm_global_b*` DBC opendbc'te yok |
| Caruspex eksikleri | GM için `data/pids/*.csv` yok, `data/dtcs/*.csv` yok; `ecus/gm.csv` 18, `ecus/opel.csv` 10 satır (sadece adres özeti); `opendbc-gm.csv` 14 satır |
| Seed-key | `seedkey.rs` PSA tablosu yalnız PSA ECU'ları için kanıtlı; yeni Opel (Corsa F/Mokka B, PSA elektrik) için GM seed-key'i kanıtlanmadı; GMLAN tablosu yok |
| Gerçek donanım | **`BLOCKED-HARDWARE`** — araç/adaptör olmadan canlı UDS/DID/rutin doğrulaması ve gerçek DTC okuma yapılamaz |

### 4.2 Entegrasyon uyarıları

- `GmSources` taraması `data/gm` altındaki **`dtc` lisanslarını** `other_files`
  sayar (`.json` değil); `dtc_files` yalnız JSON sayısıdır (6).
- `data/gm/caruspex/translations/*.json` dosyaları `caruspex_files=8` içindedir,
  `dtc_files`'a girmez (bileşen önceliği: DBC → caruspex → obdb default.json →
  dtc `.json` → other).
- OBDb şemsiye repolarında `generations.yaml` yoktur; `other_files=189` OBDb
  içi (59 generations + 65 README + 65 LICENSE) + 1 opendbc + 3 dtc + 5
  obd2core = 198'dir.
- `gm_dtc_lookup` yalnız `Auto9Db` üretici adı `GM` ile eşleşen kaydı döndürür;
  `data/gm/dtc/` altındaki JSON'ları okumaz.
- `data/gm` gitignored'dır (`/data/`); worktree'de `data` symlink'i
  `/home/kemal/Desktop/openlaunch-tr/data` hedeflidir. CI'da `data/gm` yoktur;
  `real_data_gm_smoke` erken döner.

### 4.3 Önerilen sıradaki adımlar (küçük, izole)

1. Ana ajanın CLI/MCP'de `oem-gm` komutunu `scan_gm_dir` + `gm_report_json` +
   `gm_dtc_lookup` ile bağlaması (bu worktree'de `main.rs` dokunulmadı).
2. `dtc_resolver` tarafında `gm`/`chevrolet`/`cadillac`/`gmc`/`buick`/`vauxhall`
   marka kimliklerinin `GM` sözlüğüne çözüldüğünün doğrulanması: `resolve_with_auto9`
   `brand_manufacturers` üzerinden 6 kimlik için de `GM`'ye gider, ancak
   `corporate_family` yalnız `opel → gm` eşlemesine sahiptir ve `family_chain`
   yalnız `opel` için doludur (`["gm","chevrolet","oldsmobile","saturn"]`); diğer
   GM marka kimlikleri için tier-1/family tablosu yoktur (gerekirse ayrı iş).
3. Opsiyonel: `RishithSahu/vantage` (MIT) illustrative DTC dosyaları yerine
   gerçek GDS2/Tech2 verisi bulunursa `data/gm/dtc/` altına eklenmesi; ancak
   lisans/kanıt olmadan eklenmemesi.
4. Gerçek araç/adaptör sağlandığında `BLOCKED-HARDWARE` doğrulaması.

---

## 5. Kullanıcı deep-search prompt'u — `BLOCKED-USER-SEARCH` (PLAN §10.7)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki GM/Opel grubu marka/model/ECU/veri eksiklerini
deep search ile internette ara ve bulduğun kaynakların URL'lerini, dosya
türlerini ve içerik özetlerini (mümkünse indirilebilir ham dosya/bağlantı)
döndür.

Marka grubu: GM / Opel (Opel, Vauxhall, Chevrolet, Cadillac, GMC, Buick;
legacy Tier B: Holden/Daewoo/Saturn)
Öncelikli modeller: Opel Corsa D/E/F (2006–2025), Astra H/J/K/L (2004–2025),
Insignia A/B (2008–2022), Mokka (A/B) ve Crossland/Grandland (2012–2025),
Zafira B/Tourer (2005–2019), Vivaro A/B/C ve Combo C/D/E (2001–2025);
Chevrolet Aveo (2006–2015), Cruze (2008–2015), Captiva (2006–2015);
Tier B: Opel Corsa-e/Mokka-e/Astra-e/Frontera-e, Vauxhall Corsa/Astra,
Chevrolet Camaro/Corvette/Bolt EV/Bolt EUV/Equinox EV/Blazer EV/Silverado EV,
Cadillac CT5/Lyriq, GMC Hummer EV/Sierra EV, Buick Enclave/Encore.
Elimizde olanlar (lokal, gitignored): data/gm/opendbc/ (12 DBC, GM Global A +
Cadillac CT6 + Opel Omega 2001, 855 mesaj / 6.894 sinyal), data/gm/obdb/
(65 OBDb repo, 11.209 komut / 12.919 sinyal; 11 repo boş), data/gm/caruspex/
(8 dosya: gm.csv/opel.csv modül adresleri, opendbc-gm.csv, core_dtcgm50 ve
core_gmlan1 EN/TR çevirileri), data/gm/dtc/ (6 JSON: kierandrewett chevrolet/
opel/saturn, parhipov gm/gm_hand, battery-emulator bolt_ampera), data/gm/obd2core/
(2 Chevy Duramax YAML + lisans); Automotive-9 GM sözlüğü 5.323 DTC; OBDex 9.533
genel DTC; ddt4all'da GM projesi 0; ODX/PDX 0; ECU JSON 0.
Aranan eksikler: (1) ddt4all uyumlu Opel/Chevrolet/Cadillac/GMC/Buick ECU
tanım JSON/XML'leri (ECU adı, istek/yanıt ID'leri, DID/servis/rutin tanımları);
(2) GM GDS2/Tech2 ODX/PDX veya açık ODX dönüşümleri (Opel Corsa D/E, Astra J/K,
Insignia A/B, Mokka A/B, Chevrolet Cruze/Aveo/Captiva, Bolt EV vb.);
(3) ECU DID tabloları, rutinler, actuation testleri, seed-key/GMLAN tabloları,
kalibrasyon/As-Built/EEPROM tanımları; (4) GM/Opel/Chevrolet/Cadillac/GMC/Buick
DTC sözlükleri (özellikle Captiva, Corsa, Astra, Insignia, Cruze, Bolt EV için
EN/TR açıklamalı, lisansı belirtilmiş); (5) eksik OBDb/OBD verileri:
Chevrolet Captiva, GMC Hummer EV, GMC Sierra EV, Opel Corsa (benzinli),
Insignia B / Zafira B / Crossland / Grandland X için komut dolu signalset'ler;
(6) GM Global B / Ultium / BT1 DBC dosyaları.
Aranacak kaynak türleri: GitHub/GitLab repoları (açık lisanslı: MIT, Apache-2.0,
CC-BY-SA, GPL vb.), GDS2/Tech2 XML/ODX/PDX arşivleri, ddt4all/BitsBox/Opel ECU
JSON'ları, opendbc/Caruspex/OBDb/OBDex/Automotive-9 kapsamı dışındaki veriler,
forum/arşiv linkleri (paylaşılan dosya bağlantıları), servis dokümanları/parça
numaraları, seed-key/routine/actuator tanımları.
Arama ipuçları: "Opel Corsa D ECU json", "Opel Astra J odx", "Insignia A GDS2
xml", "GM Global A odx pdx", "Chevrolet Cruze Captiva DTC list", "GMLAN seed key
table", "gm_global_b.dbc", "Opel Corsa-e signalset", "parhipov OBDScanner gm",
"kierandrewett obd opel", "psa seedkey Corsa F" (PSA elektrikli yeni Opel için;
kanıt gerekli), "ddt4all Opel XML".
Beklenen çıktı formatı: kaynak URL + lisans + commit (varsa) + dosya türü/boyut
+ ilgili model/ECU + bulunan dosyaların listesi ve kısa içerik özeti;
bulunamayanlar için "bulunamadı" notu. Kapalı kaynak ikililer (GDS2/Tech2/Op-Com)
lütfen dosya olarak değil, yalnız kaynak/lisans notu olarak raporlansın.
```

---

## 6. Test kanıtı

Çalışma dizini: `/home/kemal/Desktop/wt-gm` (branch `feat/gm`), tarih 2026-12-24.
Hiçbir git yazma işlemi yapılmadı; paylaşılan dosyalara dokunulmadı.

### 6.1 Odaklı test (5 test, `--nocapture`)

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --offline --locked -p openlaunch-core oem_gm -- --nocapture
```

Sonuç: **5 passed; 0 failed; 0 ignored; 296 filtered out** (toplam core testi 301).

| Test | Kapsam |
| :--- | :--- |
| `oem_gm::tests::catalog_has_unique_ids_valid_brands_and_tiers` | 30 kayıt ≥18; Tier A 11 ≥10; unique lowercase-kebab id; brand prefix; 6 marka; yıl aralığı 2001–2025 + en dash; `model_by_id`/`models_by_brand` case/trim; Tier A/B id listeleri; PLAN §10.3 yıl çıpaları; `GmTier::as_str` |
| `oem_gm::tests::scan_gm_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files` | Sentetik temp fixture: 2 geçerli + 1 bozuk DBC → 3 dosya / 4 mesaj / 8 sinyal; 3 caruspex dosyası (JSON çeviri dahil, dtc'ye sızmaz); 2 geçerli + 1 bozuk OBDb default.json → 3 repo / 3 komut / 4 sinyal; 2 DTC JSON; 9 other; `to_json` 10 alan; boş dizin 0; eksik yol ve dosya yolu `Error::Io` |
| `oem_gm::tests::gm_report_json_is_deterministic_and_carries_sources` | `models_total=30`, `tier_a_total=11`, `tier_b_total=19`; 6 marka sırası; marka satırı 4 alan, model satırı 6 alan; stringify determinizmi; `sources` alanı ve tam JSON alt dizgisi |
| `oem_gm::tests::gm_dtc_lookup_uses_gm_dictionary_once_and_ignores_other_brands` | `Auto9Db::parse_json("GM", {"P0300":"GM misfire"})`: `P0300`/` p0300 ` → tek `("GM","GM misfire")`; bilinmeyen boş; BMW sözlüğü yok sayılır; boş sözlük boş; 6 marka kimliği `["GM"]`; merge sonrası ikinci kod |
| `oem_gm::tests::real_data_gm_smoke` | `data/gm` veya `../../data/gm` varsa tarar; yoksa erken döner (CI). `data/automotive9` yüklenir; `manufacturer_codes("GM") == Some(5323)`; `gm_dtc_lookup("P1172") == ("GM","Fuel Transfer Pump Flow Insufficient")`; `P99999` boş; per-DBC/OBDb parse logları |

### 6.2 Gerçek veri smoke çıktısı (özet)

```text
oem_gm smoke: root=../../data/gm dbc_files=12 dbc_messages=855 dbc_signals=6894 caruspex_files=8 obdb_repos=65 obdb_commands=11209 obdb_signals=12919 dtc_files=6 other_files=198
oem_gm source: caruspex ... caruspex_files=8
oem_gm source: dtc ... dtc_files=6 other_files=3
oem_gm source: obd2core ... other_files=5
oem_gm source: obdb ... obdb_repos=65 obdb_commands=11209 obdb_signals=12919 other_files=189
oem_gm source: opendbc ... dbc_files=12 dbc_messages=855 dbc_signals=6894 other_files=1
oem_gm dbc: opendbc/opendbc/dbc/cadillac_ct6_object.dbc messages=294 signals=2720
oem_gm dbc: opendbc/opendbc/dbc/gm_global_a_lowspeed_1818125.dbc messages=367 signals=3210
... (12/12 DBC parse, 0 PARSE_FAILED; 65/65 OBDb default.json parse, 0 PARSE_FAILED)
oem_gm auto9: dir=../../data/automotive9 total=31268 manufacturers=10 GM=Some(5323)
oem_gm sample: code=P1172 results=[("GM", "Fuel Transfer Pump Flow Insufficient")]
test oem_gm::tests::real_data_gm_smoke ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 296 filtered out; finished in 0.92s
```

Not: Cargo paket dizini `crates/openlaunch-core` içinden çalıştırdığı için smoke
`../../data/gm` yolunu bulur; workspace kökünden `scan_gm_dir("data/gm")`
çağrıldığında sayılar aynıdır, `root` alanı `"data/gm"` olur.

### 6.3 Tam workspace testi

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo test --workspace --offline --locked
```

Sonuç: **openlaunch-core 301 passed; 0 failed** (296 mevcut + 5 yeni `oem_gm`),
**openlaunch-cli 34 passed; 0 failed**, diğer binary hedefleri 0 test; toplam
**335 test yeşil**. `oem_gm` dışında değişiklik yoktur.

### 6.4 Değiştirilen / eklenen dosyalar

| Yol | Tür | Boyut / not |
| :--- | :--- | :--- |
| `crates/openlaunch-core/src/oem_gm.rs` | değişti (placeholder → tam modül + 5 test) | yalnız std + crate içi bağımlılıklar |
| `docs/gaps_gm.md` | yeni | bu rapor |
| `data/gm/**` | yeni (gitignored) | 289 dosya / 6.386.347 B |

Paylaşılan dosyalar (`lib.rs`, `oem*.rs`, `dbc.rs`, `obdb.rs`, `automotive9.rs`,
`main.rs`, `PLAN.md`, `README*`, `VEHICLE_COVERAGE.md`, `.github/*`) **değiştirilmedi**.

---

## 7. Sonraki marka

**#6 Hyundai / Kia / Genesis** (PLAN §10.3 öncelik #6; `wt-hyundai` iş paketi):
Hyundai i10/i20/i30 (2007–2025), Accent/Elantra (2006–2025), Bayon/Kona/
Tucson/IONIQ 5-6 (2015–2025), Kia Rio/Ceed/Stonic/Sportage/Niro/EV6 (2011–2025);
kaynak adayları opendbc (`hyundai`), Caruspex, GDS/KDS arşivleri, OBDex/TR.
`data/hyundai` ayrı worktree tarafından yazılıyor; bu worktree yalnız
`data/gm`, `oem_gm.rs` ve `docs/gaps_gm.md` ile sınırlı kaldı.

---

## 8. Ana ajan entegrasyon notları

- **Kod hazır**: `crates/openlaunch-core/src/oem_gm.rs`; `lib.rs` içinde
  `pub mod oem_gm;` zaten var (satır 30). Ek crate/bağımlılık yok.
- **API adları (birebir)**:
  `GmTier::{A,B}` + `as_str()`, `GmModel { id, brand, model, years, platform, tier }`,
  `GM_MODELS`, `tier_a_models()`, `tier_b_models()`, `models_by_brand(&str)`,
  `model_by_id(&str)`, `GmSources::to_json()`,
  `scan_gm_dir(&str) -> Result<GmSources>`,
  `gm_report_json(Option<&GmSources>) -> Json`,
  `gm_dtc_lookup(&Auto9Db, &str) -> Vec<(String, String)>`.
- **CLI/MCP önerisi (bu branch'te yapılmadı — `main.rs` sahipli dışı)**:
  - `oem-gm` komutu: `scan_gm_dir("data/gm")` (hata olursa `None`) →
    `gm_report_json(sources.as_ref())` → `json::stringify`;
  - `--json`/rapor çıktısı yukarıdaki `models_total=30`, `tier_a_total=11`,
    `tier_b_total=19` ve 6 marka sırasını taşır;
  - DTC lookup mevcut `--auto9` yükleyicisiyle `gm_dtc_lookup(&auto9, code)`
    üzerinden bağlanabilir; `opel`/`vauxhall`/`chevrolet`/`cadillac`/`gmc`/`buick`
    brand id'leri aynı `GM` sözlüğüne gider (tekilleştirilmiş tek satır).
    Mevcut `dtc_resolver` tarafında `corporate_family` yalnız `opel → gm`,
    `family_chain("opel") = ["gm","chevrolet","oldsmobile","saturn"]` tanımlar;
    diğer GM kimlikleri `resolve_with_auto9`'ta `lookup_for_brand` sayesinde
    `GM`'ye gider, ancak `corporate_family`/`family_chain` genişletmesi ayrı
    bir iştir (bu worktree'de `dtc_resolver.rs` değiştirilmedi).
- **Doğrulama**: `cargo test --offline --locked -p openlaunch-core oem_gm -- --nocapture`
  (5/5) ve `cargo test --workspace --offline --locked` (301 core + 34 CLI) yeşil.

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/gm` (`c6c0f42` benzeri commit) -> `main` merge; ana ajan CLI/MCP entegrasyonu: `oem-gm <gm_dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-gm` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-gm data/gm` -> `models_total=30` (11 Tier A + 19 Tier B; Opel/Vauxhall/Chevrolet/Cadillac/GMC/Buick); `sources`: 12 DBC → 855 mesaj / 6.894 sinyal, 8 Caruspex, 65 OBDb repo → 11.209 komut / 12.919 sinyal, 6 DTC JSON, 198 diğer (289 dosya / 6,09 MiB).
  - `oem-gm data/gm dtc P1172 data/automotive9` -> `GM: Fuel Transfer Pump Flow Insufficient`.
- Toplam ana dal testleri: **301 core + 35 CLI** yeşil.


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak — `WP7`):** `data/gm/dtc/` (9 dosya / 489 KB — `parhipov/gm.json` + `gm_hand.json`, `kierandrewett/{chevrolet,opel,saturn}.json`, `bolt_ampera_dtc.json` ~6.488 ham kayıt) ve `data/gm/obd2core/` (5 dosya) ortak parser'a bağlanacak.
- **Doğrulanmış yeni GitHub kaynakları (`WP8`):**
  - `https://github.com/entroview-team/gocan` (2.80 MB, MIT): GMLAN (`$10`/`$28`/rutin) ve J2534 referansı.
  - `https://github.com/plagu-fin/stellantis-config-messer` (0.55 MB, GPL-3.0): PSA sonrası Opel (Corsa F, Mokka, Astra L) zone/telecoding tanımları.
- **Kesin sınır (`BLOCKED-HARDWARE`):** Eski GM/Opel GMLAN DID/SPS ve Op-Com kapalı rutinleri fiziksel araçta Y-splitter ile yakalanacaktır.
