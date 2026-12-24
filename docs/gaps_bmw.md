# WP4 — BMW / MINI / Rolls-Royce Derin Arama + Entegrasyon + Gap Raporu

Tarih: 2026-12-24 · Branch/worktree: `feat/bmw` (`/home/kemal/Desktop/wt-bmw`) ·
Kod: `crates/openlaunch-core/src/oem_bmw.rs` (yeni) · Lokal veri: `data/bmw/`
(gitignored, toplam **274 dosya / 11.421.326 B ≈ 10,89 MiB**; 30 MB bütçesinin
ve 12 MiB tercih hedefinin altında). Hiçbir paylaşılan dosya değiştirilmedi;
`git add/commit/push/merge/branch` yapılmadı, hiçbir repo klonlanmadı,
100 MB üzeri indirme yapılmadı. En büyük **ham indirme** OBDb
`BMW/signalsets/v3/default.json` **359.174 B**; en büyük lokal dosya
`data/bmw/refs/ediabaslib/VehicleSeries.xml` **1.636.216 B** (upstream
`VehicleSeries.zip` 89.688 B'den açıldı). 2 MB üzeri dosya yok (skip listesi
boş). Hiçbir CAN ID / DID / DTC / rutin uydurulmadı; katalog yalnız açıklayıcı
metadata'dır.

---

## 1. Hedef vs mevcut

### 1.1 Başlangıç durumu (ölçülü)

| Alan | Durum |
| :--- | :--- |
| BMW/MINI/Rolls-Royce ddt4all projesi | **0** — lokal `data/ddt4all/projects.json` 185 proje ve `ecu-json/` 5.674 JSON içinde `bmw`/`mini`/`rolls` adlı **0** proje/ECU JSON |
| BMW/MINI/Rolls-Royce ECU JSON / ddt4all `ecu-json` | **0** (5.674 ECU JSON ağırlıklı Renault/Dacia/Nissan/Mercedes/Lada gruplarına ait) |
| BMW/MINI/Rolls-Royce ECU tanım dosyası (ODX/PDX/SGBD `.prg`) | **0** — ISTA/INPA/E-Sys/PSdZ kapalı kaynak ticari yazılım; ikililer/kod kopyalanmadı, veri kaynağı olarak kullanılmadı |
| Opendbc / topluluk BMW/MINI DBC | Başlangıçta lokal veri yoktu |
| Caruspex BMW/MINI/Rolls CSV | Başlangıçta lokal veri yoktu |
| OBDb BMW/MINI/Rolls signalset | Başlangıçta yoktu (`data/obdb/` yalnız `nissan-leaf.json`) |
| Automotive-9 `BMW` / `MINI` / `Rolls-Royce` | **VAR (yalnız BMW)** — `data/automotive9/BMW.json` 4.781 normalize kod (310.185 B); `brand_manufacturers("bmw"\|"mini"\|"rolls-royce") == ["BMW"]`; `MINI` ve `Rolls-Royce` adlı ayrı sözlük **yok** |
| OBDex genel DTC | 9.533 marka bağımsız kayıt (BMW/MINI/Rolls özel sözlüğü değil) |
| Rehberli fonksiyon / actuation | 21 guided (`SERVICE_FUNCTIONS`) + 10 actuation (`ACTUATORS`) simülatör rayı; `bmw` statik paket listelerinde var, ancak BMW'ye özel DID/rutin/aktüatör verisi yok |
| Seed-key | `seedkey.rs` 16 algo (`sim`, `esp9212`, `esp-level1`, `array-reverse`, `rbtm`, `hu45`, `xor`, `vgs`, `daimler-standard`, `honda`, `hyundai-simk`, `marquardt`, `powertrain-bosch-conti-1`, `powertrain`, `psa`, `vw-sa2`); **BMW/MINI/Rolls-Royce'a özel algo yok**, yalnız generic `xor` yardımcı algo var; ECU başına anahtar/parametre tablosu yok |
| Statik marka paketleri | `brands.rs` içinde `bmw` = "BMW / MINI" 9 ECU simülasyon profili (`0x300/0x308` … `0x390/0x398`) + 2 örnek DTC (`P0301`, `P0011`); `mini`/`rolls-royce` paketi yok; gerçek DID/rutin verisi değil |
| VIN/WMI | `vin.rs`: yalnız `WBA`, `WBS`, `WBU`, `WBX` → `bmw`; `mini`/`rolls-royce` için ayrı WMI eşlemesi yok |
| DTC resolver aile zinciri | `dtc_resolver.rs`: `corporate_family("bmw") = "bmw"`; `family_chain("bmw")` boş; `--auto9` `automotive9::brand_manufacturers` üzerinden `BMW` sözlüğüne ulaşır |
| OBDex/TR | 9.533 genel kayıt; BMW/MINI/Rolls özel TR açıklama yok |

### 1.2 Bu iş paketiyle gelenler

- `oem_bmw.rs` içinde **28 model ailesi (15 Tier A + 13 Tier B; 3 marka)**:
  **BMW 19** (13 A + 6 B), **MINI 5** (2 A + 3 B), **Rolls-Royce 4**
  (0 A + 4 B). Girdiler yalnız açıklayıcı metadata (id, marka, model, yıllar,
  platform, tier); hiçbir CAN ID/DID/DTC/rutin uydurulmadı.
- `scan_bmw_dir("data/bmw")` gerçek tarama: **1 `.dbc` (1/1 parse →
  326 mesaj / 165 sinyal)**, **8 Caruspex dosyası**, **58 OBDb repo
  (58/58 `default.json` parse; 43 dolu + 15 boş → 18.144 komut / 24.626
  sinyal)**, **8 DTC JSON**, **199 diğer dosya** (lisans/README/CSV/TSV/
  TXT/JS/XML/ccpage/`.prg` notları).
- `bmw_report_json`: katalog + marka/tier sayıları + opsiyonel kaynak
  sayıları (deterministik JSON; marka sırası `bmw`, `mini`, `rolls-royce`).
- `bmw_dtc_lookup`: `bmw`, `mini`, `rolls-royce` marka kimlikleri için
  `automotive9::brand_manufacturers` → `lookup_named` (çift bazında dedupe,
  sıra korumalı). Üç marka da `BMW` üreticisine eşlendiği için bilinen bir kod
  tek `("BMW", açıklama)` çifti döndürür.
- Seçmeli indirilen kaynaklar (ledger §3): commaai/opendbc 1 DBC + LICENSE;
  Caruspex 8 dosya (ecus/pids/shapes/vehicles + ATTRIBUTION + 2 lisans +
  LICENSE); OBDb 58 repo (229 dosya); 7 DTC kaynağı (8 JSON + 2 TXT/TSV +
  7 lisans); `parhipov` araç/PID JSON'u; `ediabaslib` 11 veri/referans
  dosyası (GPL-3.0); `opendiag` 3 referans dosyası; `idrive7_dpf_app`
  1 veri dosyası + lisans; `radelbro/BimmerDis` lisanssız olduğu için
  indirilmedi (0 dosya).

### 1.3 `BMW_MODELS` kataloğu (28 model ailesi)

| id | Marka | Model | Yıllar | Platform | Tier |
| :--- | :--- | :--- | :--- | :--- | :---: |
| `bmw-1-series` | bmw | 1 Series | 2004–2025 | E87 / F20 / F40 (UKL / FAAR) | A |
| `bmw-3-series` | bmw | 3 Series | 2005–2025 | E90 / F30 / G20 (CLAR) | A |
| `bmw-5-series` | bmw | 5 Series | 2003–2025 | E60 / F10 / G30 (CLAR) | A |
| `bmw-7-series` | bmw | 7 Series | 2002–2025 | E65 / F01 / G11 (CLAR) | A |
| `bmw-x1` | bmw | X1 | 2009–2025 | E84 / F48 / U11 (UKL / FAAR) | A |
| `bmw-x3` | bmw | X3 | 2004–2025 | E83 / F25 / G01 (CLAR) | A |
| `bmw-x5` | bmw | X5 | 2000–2025 | E53 / E70 / F15 / G05 (CLAR) | A |
| `bmw-x6` | bmw | X6 | 2008–2025 | E71 / F16 / G06 (CLAR) | A |
| `bmw-i3` | bmw | i3 | 2013–2025 | I01 (LifeDrive) | A |
| `bmw-i4` | bmw | i4 | 2021–2025 | G26 (CLAR-We) | A |
| `bmw-ix` | bmw | iX | 2021–2025 | I20 (CLAR-We) | A |
| `bmw-ix3` | bmw | iX3 | 2020–2025 | G08 (CLAR-We) | A |
| `bmw-ix1` | bmw | iX1 | 2022–2025 | U11 (FAAR-We) | A |
| `bmw-i5` | bmw | i5 | 2023–2025 | G60 (CLAR-We) | B |
| `bmw-i7` | bmw | i7 | 2022–2025 | G70 (CLAR-We) | B |
| `bmw-i8` | bmw | i8 | 2014–2020 | I12 (LifeDrive) | B |
| `bmw-xm` | bmw | XM | 2022–2025 | G09 (CLAR-We) | B |
| `bmw-z4` | bmw | Z4 | 2002–2025 | E85 / E89 / G29 (CLAR) | B |
| `bmw-2-series` | bmw | 2 Series | 2014–2025 | F22 / F44 / G42 (UKL / CLAR) | B |
| `mini-hatch` | mini | Hatch | 2007–2025 | R56 / F56 / J01 (UKL / FAAR) | A |
| `mini-countryman` | mini | Countryman | 2010–2025 | R60 / F60 / U25 (UKL / FAAR) | A |
| `mini-clubman` | mini | Clubman | 2007–2024 | R55 / F54 (UKL) | B |
| `mini-aceman` | mini | Aceman | 2024–2025 | FAAR (electric crossover) | B |
| `mini-cooper-se` | mini | Cooper SE / E | 2020–2025 | F56 / J01 (UKL / FAAR) | B |
| `rolls-royce-ghost` | rolls-royce | Ghost | 2010–2025 | RR4 / RR21 (Architecture of Luxury) | B |
| `rolls-royce-phantom` | rolls-royce | Phantom | 2003–2025 | Phantom VII / VIII (Architecture of Luxury) | B |
| `rolls-royce-cullinan` | rolls-royce | Cullinan | 2018–2025 | Cullinan (Architecture of Luxury) | B |
| `rolls-royce-spectre` | rolls-royce | Spectre | 2023–2025 | Spectre (Architecture of Luxury EV) | B |

Marka dağılımı: `bmw` 19 (13 A + 6 B), `mini` 5 (2 A + 3 B),
`rolls-royce` 4 (0 A + 4 B). Toplam **28 = 15 Tier A + 13 Tier B**.
PLAN §10.3 BMW/MINI/Rolls-Royce satırındaki tüm hedef aileler Tier A
kapsamındadır: BMW 1 Serisi E87/F20/F40 (2004–2025), 3 Serisi E90/F30/G20
(2005–2025), 5 Serisi E60/F10/G30 (2003–2025), 7 Serisi E65/F01/G11
(2002–2025), X1 E84/F48/U11 (2009–2025), X3 E83/F25/G01 (2004–2025),
X5 E53/E70/F15/G05 (2000–2025), X6 (2008–2025), i3/i4/iX/iX3/iX1
(2013–2025); MINI Hatch R56/F56/J01 (2007–2025), Countryman R60/F60/U25
(2010–2025). Prompt'taki Tier B "EV/niche/new" aileleri BMW i5/i7/i8/XM,
Z4, 2 Series; MINI Clubman/Aceman/Cooper SE; Rolls-Royce Ghost/Phantom/
Cullinan/Spectre olarak eklenmiştir. Marka kimliği `rolls-royce` (lowercase
kebab; `rolls_royce` kullanılmadı) olarak sabitlendi.

Platform adları yalnız açıklayıcıdır (ör. `E87/F20/F40`, `E90/F30/G20`,
`CLAR`, `CLAR-We`, `UKL`, `FAAR`, `FAAR-We`, `LifeDrive`,
`Architecture of Luxury`); hiçbir CAN ID/DID/DTC/rutin/platform içeriği
iddiası olarak kullanılmaz. Yıllar PLAN §10.3 hedef penceresine göre geniş
tutulmuştur (i3 2013–2025, i4/iX 2021–2025, iX3 2020–2025, iX1 2022–2025,
MINI Aceman 2024–2025, Rolls-Royce Phantom 2003–2025).

### 1.4 Mevcut repo yetenekleri (BMW/MINI/Rolls-Royce ile ilişkili)

| Yetenek | Dosya | Durum / sınır |
| :--- | :--- | :--- |
| Salt-okunur DBC reader + sinyal decode | `dbc.rs` | `DbcDatabase::parse`, `BO_`/`SG_`; `NS_` içindeki `BO_TX_BU_`/`SG_MUL_VAL_` atlanır; **1/1** BMW DBC parse (326 mesaj / 165 sinyal) |
| OBDb Mode-$22/$21 importer | `obdb.rs` | `ObdbFile::parse`; **58/58** `default.json` parse (18.144 komut / 24.626 sinyal; 15 repo boş) |
| Automotive-9 DTC sözlüğü | `automotive9.rs` + `data/automotive9/` | 10 marka / 31.268 normalize kod; **BMW 4.781 kod**; `bmw`/`mini`/`rolls-royce` → `["BMW"]`; MINI/Rolls ayrı sözlük yok |
| DTC resolver | `dtc_resolver.rs` | `corporate_family("bmw")="bmw"`, `family_chain("bmw")` boş; `--auto9` `BMW` sözlüğü ile çalışır; tier-2 BMW tabloları yok |
| OBDex genel DTC | `obdex.rs` | 9.533 kayıt; marka bağımsız, BMW/MINI/Rolls özel açıklama/çeviri değil |
| Statik marka paketleri | `brands.rs` | `bmw` ("BMW / MINI") 9 ECU simülasyon profili + 2 örnek DTC (`P0301`, `P0011`); `mini`/`rolls-royce` yok; gerçek tanım değil |
| VIN/WMI | `vin.rs` | `WBA`/`WBS`/`WBU`/`WBX` → `bmw`; `mini`/`rolls-royce` WMI yok |
| Seed-key | `seedkey.rs` | BMW/MINI/Rolls algo yok; generic `xor` var; `hyundai-simk` alakasız; bkz. §5/§7 |
| ODX/PDX parser | `odx.rs` | Mevcut; BMW/MINI/Rolls ODX/PDX dosyası yok |
| Rehberli fonksiyon / actuation | `functions.rs`, `actuation.rs` | 21 guided + 10 actuation simülatör rayı; BMW'ye özel DID/rutin/aktüatör verisi yok |
| Modül tarayıcı / health | `health.rs` | Adlandırılmış BMW/MINI/Rolls OEM modül profili yok |

---

## 2. Gerçek tarama sayıları (özet)

`oem_bmw::scan_bmw_dir("data/bmw")` (test `real_data_bmw_smoke`,
`--nocapture`):

```text
root=../../data/bmw dbc_files=1 dbc_messages=326 dbc_signals=165
caruspex_files=8 obdb_repos=58 obdb_commands=18144 obdb_signals=24626
dtc_files=8 other_files=199
```

Alt dizin dağılımı:

| Alt dizin | Dosya | Boyut (B) | Tarayıcı sınıfı / sayı |
| :--- | ---: | ---: | :--- |
| `data/bmw/opendbc` | 2 | 26.226 | 1 `.dbc` → 326 mesaj / 165 sinyal; 1 LICENSE → `other_files` |
| `data/bmw/caruspex` | 8 | 117.532 | `caruspex_files=8` (4 CSV + ATTRIBUTION + 3 lisans) |
| `data/bmw/obdb` | 229 | 9.059.391 | 58 `default.json` → `obdb_repos=58` (18.144 komut / 24.626 sinyal); 171 diğer dosya → `other_files` |
| `data/bmw/dtc` | 17 | 286.859 | 8 `.json` → `dtc_files=8`; 7 lisans + 1 TXT + 1 TSV → `other_files` (9) |
| `data/bmw/pids` | 2 | 38.634 | `other_files` (parhipov araç JSON + lisans) |
| `data/bmw/refs` | 16 | 1.892.684 | `other_files` (ediabaslib 11 + opendiag 3 + idrive7 2) |
| **Toplam** | **274** | **11.421.326 (≈10,89 MiB)** | **1 DBC / 8 Caruspex / 58 OBDb / 8 DTC JSON / 199 diğer** |

Parse doğrulaması: `dbc_parsed=1 dbc_failed=0 obdb_parsed=58
obdb_empty=15 obdb_failed=0`. 15 boş OBDb signalset (0 komut / 0 sinyal;
lisans/README'leri yine indi): `BMW-116i`, `BMW-2-Grand-Coupe`, `BMW-230e`,
`BMW-330e`, `BMW-5-Series-xDrive`, `BMW-640i-f13`, `BMW-840i`, `BMW-E91`,
`BMW-E92`, `BMW-F34`, `BMW-M440i`, `BMW-Z3`, `BMW-iX2`, `MINI-Cooper-S`,
`MINI-JCW`.

---

## 3. Kaynak tablosu (URL / commit / lisans / boyut / lokal yol / sayılar)

Tüm indirmeler seçmeli ve **commit-pinli** `raw.githubusercontent.com`
URL'leriyle yapıldı (`https://raw.githubusercontent.com/<owner>/<repo>/<commit>/<path>`);
hiçbir repo klonlanmadı, API rate limit'i (`gh api`) aşılmadı. Lisans
dosyaları her kaynağın altına kopyalandı. Kapalı ISTA/INPA/E-Sys/PSdZ
ikilileri veya kodları kullanılmadı.

### 3.1 `commaai/opendbc` — MIT · commit `dfc2b59919384371df3ae7fcd931f86515ea9c77` (master)

Lokal kök: `data/bmw/opendbc/`. Toplam **2 dosya / 26.226 B**; 1/1 DBC parse
→ **326 mesaj / 165 sinyal** (`grep -c '^BO_'` = 326, `grep -c '^ SG_'` =
165).

| Upstream path | Lokal yol | Boyut (B) | Parse (mesaj / sinyal) |
| :--- | :--- | ---: | ---: |
| `opendbc/dbc/bmw_e9x_e8x.dbc` | `data/bmw/opendbc/bmw_e9x_e8x.dbc` | 25.167 | 326 / 165 |
| `LICENSE` | `data/bmw/opendbc/LICENSE` | 1.059 | — (MIT) |

Not: opendbc ağacında BMW/MINI/Rolls için başka DBC yok (`bmw_e9x_e8x.dbc`
tek dosya); `opendbc/car/bmw/*.py` kod olduğu için indirilmedi.

### 3.2 `SenseiIssei/Caruspex` — MIT · commit `2f28b1a41973f5711304e7f7663133d4e21007d7` (main)

Lokal kök: `data/bmw/caruspex/`. Toplam **8 dosya / 117.532 B**;
`caruspex_files=8`.

| Upstream path | Lokal yol | Boyut (B) | İçerik / satır |
| :--- | :--- | ---: | :--- |
| `data/ecus/bmw.csv` | `data/bmw/caruspex/ecus/bmw.csv` | 6.024 | BMW/MINI F+G serisi ECU adresleri (D-CAN 6F1 extended addressing); 71 satır (37 veri + yorum) |
| `data/pids/bmw-gen5-i4.csv` | `data/bmw/caruspex/pids/bmw-gen5-i4.csv` | 5.148 | BMW i4 G26 (Gen5 HV batarya SME + KOMBI) ENET PID paketi; 60 satır (21 veri + yorum); kaynak: Caruspex issue 119 ölçümü |
| `data/pids/ATTRIBUTION.md` | `data/bmw/caruspex/pids/ATTRIBUTION.md` | 6.983 | PID paketleri lisans/kaynak tablosu |
| `data/pids/LICENSE-Apache-2.0` | `data/bmw/caruspex/pids/LICENSE-Apache-2.0` | 10.174 | Apache-2.0 metni |
| `data/pids/LICENSE-CC-BY-SA-4.0` | `data/bmw/caruspex/pids/LICENSE-CC-BY-SA-4.0` | 20.145 | CC BY-SA 4.0 metni |
| `data/shapes/world_bmw.csv` | `data/bmw/caruspex/shapes/world_bmw.csv` | 49.712 | BMW gövde/nesil şekilleri; 107 satır (başlık dahil) |
| `data/vehicles/world_bmw.csv` | `data/bmw/caruspex/vehicles/world_bmw.csv` | 18.278 | BMW araç/nesil eşleşmeleri; 110 satır (başlık + 107 veri) |
| `LICENSE` | `data/bmw/caruspex/LICENSE` | 1.068 | MIT |

Not: `bmw-gen5-i4.csv` başlığında ayrı `#@ licence` satırı yoktur; Caruspex
depo lisansı MIT, `data/pids/ATTRIBUTION.md` yalnız üçüncü taraf kaynak
gerektiren paketleri listeler (bu paket Caruspex issue 119 kullanıcı ölçümü +
proje ekibi). `data/pids/` içinde MINI/Rolls PID CSV yoktur; `data/dtc/`
yalnız `uncertain.md` içerir (indirilmedi).

### 3.3 OBDb (`github.com/OBDb/*`, CC-BY-SA-4.0) — 58 repo · 229 dosya · 9.059.391 B

Lokal kök: `data/bmw/obdb/<Repo>/` (`signalsets/v3/default.json`,
`generations.yaml`, `README.md`, `LICENSE`). 58 repo commit-pinli indirildi
(her repo için commit SHA ve `default.json` boyutu Ek A'da). 4 dosya türü +
eksik `generations.yaml`:
`default.json` 58 dosya / 7.645.505 B; `README.md` 58 dosya / 105.144 B;
`LICENSE` 58 dosya / 1.168.410 B (20.145 B CC-BY-SA-4.0 metni ×58);
`generations.yaml` 55 dosya / 140.332 B (`BMW`, `MINI`, `Rolls-Royce`
repolarında yok → HTTP 404, atlandı).

| Grup | Repo sayısı | Dosya / B | `default.json` parse | Boş | Komut / sinyal |
| :--- | ---: | ---: | :--- | ---: | ---: |
| BMW (`BMW` + `BMW-*`) | 49 | 195 / 7.668.176 | 49/49 | 13 | 15.515 / 20.760 |
| MINI (`MINI` + `MINI-*`) | 8 | 31 / 1.346.309 | 8/8 | 2 | 2.599 / 3.784 |
| Rolls-Royce (`Rolls-Royce`) | 1 | 3 / 44.906 | 1/1 | 0 | 30 / 82 |
| **Toplam** | **58** | **229 / 9.059.391** | **58/58** | **15** | **18.144 / 24.626** |

En büyük 5 signalset: `BMW` 359.174 B, `MINI` 356.632 B,
`BMW-3-Series` 340.517 B, `BMW-5-Series` 327.523 B, `BMW-4-Series`
325.051 B. Hiçbir dosya 2 MB sınırını aşmadı; 58 repo'nun tamamı indirildi
(prompt "skip >2MB" kuralı tetiklenmedi). MINI repoları: `MINI`,
`MINI-Clubman`, `MINI-Cooper`, `MINI-Cooper-S`, `MINI-Cooper-SE`,
`MINI-Countryman`, `MINI-Hardtop`, `MINI-JCW`; Rolls-Royce: `Rolls-Royce`.
OBDb'de `BMW-XM`, `BMW-iX1`, `BMW-iX2`, `BMW-M3-CS`, `BMW-ALPINA-XB7`,
`BMW-6-Series*`, `BMW-X5-M`, `BMW-2-Series-Plug-in-Hybrid` gibi yeni
repolar da vardır; `Rolls-Royce` dışında Rolls modeli repo'su yoktur.

### 3.4 DTC kaynakları — 17 dosya / 286.859 B (`dtc_files=8`, diğer 9)

| Kaynak / commit | Lisans | Upstream path → lokal yol | Boyut (B) | Kayıt |
| :--- | :--- | :--- | ---: | ---: |
| `kierandrewett/obd` · `687ad3ce83259e92373c12cc2b4c72ac44ea2fa1` | MIT | `dtc_codes/bmw.json` → `data/bmw/dtc/kierandrewett_bmw.json` | 12.923 | 200 |
| aynı | MIT | `dtc_codes/mini.json` → `data/bmw/dtc/kierandrewett_mini.json` | 2.982 | 38 |
| aynı | MIT | `LICENSE` → `data/bmw/dtc/kierandrewett_LICENSE.txt` | 1.071 | — |
| `parhipov/OBDScanner` · `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/dtc/bmw.json` → `data/bmw/dtc/parhipov_bmw.json` | 44.821 | 250 (üst düzey `{set,source,codes}`; kaynak: Wal33D dtc-database MIT) |
| aynı | MIT | `LICENSE` → `data/bmw/dtc/parhipov_LICENSE.txt` | 1.071 | — |
| `Libre-Diagnosctic/libre-automotive-diagnostic` · `9c391ea5abf308b0691b60d647d1f30c02835235` | AGPL-3.0 | `assets/manufacturer_specific_dtc/bmw.json` → `data/bmw/dtc/libre_bmw.json` | 16.710 | 250 (`dtcs` sözlüğü) |
| aynı | AGPL-3.0 | `LICENSE` → `data/bmw/dtc/libre_LICENSE.txt` | 34.523 | — |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | GPL-3.0 | `web_data/dtc/bmw_i3_dtc.json` → `data/bmw/dtc/batteryemulator_bmw_i3_dtc.json` | 329 | 3 |
| aynı | GPL-3.0 | `web_data/dtc/bmw_ix_dtc.json` → `data/bmw/dtc/batteryemulator_bmw_ix_dtc.json` | 3.407 | 24 (sayısal `code` + `l_dsc`; `dtc` alanı boş) |
| aynı | GPL-3.0 | `web_data/dtc/bmw_phev_dtc.json` → `data/bmw/dtc/batteryemulator_bmw_phev_dtc.json` | 7.874 | 53 (sayısal `code` + `l_dsc`; `dtc` alanı boş) |
| aynı | GPL-3.0 | `LICENSE` → `data/bmw/dtc/batteryemulator_LICENSE.txt` | 35.149 | — |
| `abasheer-rion/opendiag` · `479c92d5ddaf66e2f9647ca628bef0e772474566` | Apache-2.0 | `packages/core/data/dtc-maker/bmw.json` → `data/bmw/dtc/opendiag_bmw.json` | 57.507 | 171 (tümü `confidence:"low"`, `reviewed:false`) |
| aynı | Apache-2.0 | `LICENSE` → `data/bmw/dtc/opendiag_LICENSE.txt` | 11.358 | — |
| `dsoprea/DtcLookup` · `450f48cf61729ef143ce5483f6f6ff0fe891a74e` | GPL-2.0 | `dtc/resource/lists/codes-Bmw.txt` → `data/bmw/dtc/dsoprea_bmw.txt` | 13.877 | 250 satır (`kod\taçıklama`; non-JSON → `other_files`) |
| aynı | GPL-2.0 | `LICENSE` → `data/bmw/dtc/dsoprea_LICENSE.txt` | 18.093 | — |
| `driveforgelabs/vehicle-db` · `f8900a7ec7f29a33d25a4d0fadb6d3a37e4760f7` | MIT | `data/dtc/bmw.tsv` → `data/bmw/dtc/driveforgelabs_bmw.tsv` | 24.079 | 250 veri satırı + 1 yorum başlığı (non-JSON → `other_files`) |
| aynı | MIT | `LICENSE` → `data/bmw/dtc/driveforgelabs_LICENSE.txt` | 1.085 | — |

Toplam ham DTC kaydı: **989 JSON kaydı** (200 + 38 + 250 + 250 + 3 + 24 +
53 + 171) + **500 TSV/TXT kaydı** (250 + 250) = **1.489 ham kayıt**
(dedupe edilmedi; kaynaklar arasında tekrar olabilir; hiçbiri
Automotive-9/`obd.rs` sözlüğüne işlenmedi). Lisanslar: MIT, AGPL-3.0,
GPL-3.0, Apache-2.0, GPL-2.0 (karışık; veri lokal/gitignored, lisans
dosyaları yanında).

### 3.5 PID / referans kaynakları — 18 dosya / 1.931.318 B

| Kaynak / commit | Lisans | Upstream path → lokal yol | Boyut (B) | İçerik |
| :--- | :--- | :--- | ---: | :--- |
| `parhipov/OBDScanner` · `af1ca44704281e1ff3e2ed84cb55bd92dd9bb996` | MIT | `core/data/cars/bmw.json` → `data/bmw/pids/parhipov_cars_bmw.json` | 37.563 | BMW araç profili: `family,title,brands,models,commands,features` (komut/dialect spec) |
| aynı | MIT | `LICENSE` → `data/bmw/pids/parhipov_LICENSE.txt` | 1.071 | MIT |
| `uholeschak/ediabaslib` · `bb11b1181f0b5e6375f8d66516f192d3d8d53bf9` | GPL-3.0 | `license.md` → `data/bmw/refs/ediabaslib/LICENSE.md` | 34.627 | GPLv3 metni |
| aynı | GPL-3.0 | `BmwDeepObd/Xml/E90/Motor.ccpage` → `data/bmw/refs/ediabaslib/E90_Motor.ccpage` | 10.187 | E90 Deep OBD motor sayfası (job/SGBD referansları; XML) |
| aynı | GPL-3.0 | `BmwDeepObd/Xml/E90/Errors.ccpage` → `data/bmw/refs/ediabaslib/E90_Errors.ccpage` | 3.136 | E90 hata sayfası |
| aynı | GPL-3.0 | `BmwDeepObd/Xml/E61/Motor.ccpage` → `data/bmw/refs/ediabaslib/E61_Motor.ccpage` | 12.872 | E61 motor sayfası |
| aynı | GPL-3.0 | `BmwDeepObd/Xml/E61/Errors.ccpage` → `data/bmw/refs/ediabaslib/E61_Errors.ccpage` | 6.037 | E61 hata sayfası |
| aynı | GPL-3.0 | `BmwDeepObd/Xml/G31/Errors.ccpage` → `data/bmw/refs/ediabaslib/G31_Errors.ccpage` | 2.770 | G31 hata sayfası |
| aynı | GPL-3.0 | `EdiabasLib/Test/Ecu/base1.prg` → `data/bmw/refs/ediabaslib/Ecu_base1.prg` | 1.532 | Proje test fixture `.prg` (gerçek ECU SGBD'si değil) |
| aynı | GPL-3.0 | `EdiabasLib/Test/Ecu/base2.prg` → `data/bmw/refs/ediabaslib/Ecu_base2.prg` | 1.532 | Proje test fixture `.prg` |
| aynı | GPL-3.0 | `EdiabasLib/Test/Ecu/cmd_test1.prg` → `data/bmw/refs/ediabaslib/Ecu_cmd_test1.prg` | 9.052 | Proje test fixture `.prg` |
| aynı | GPL-3.0 | `EdiabasLib/Test/Ecu/cmd_ident.grp` → `data/bmw/refs/ediabaslib/Ecu_cmd_ident.grp` | 652 | Proje test fixture `.grp` |
| aynı | GPL-3.0 | `EdiabasLib/BmwFileReader/VehicleSeries.zip` (89.688 B) → açıldı: `data/bmw/refs/ediabaslib/VehicleSeries.xml` | 1.636.216 | 322 araç serisi (`<VSI>`), 17.030 ECU kaydı (`<EL>`: DA/Nm/GS); BMW seri→ECU adres/SGBD referans tablosu (XML) |
| `abasheer-rion/opendiag` · `479c92d5ddaf66e2f9647ca628bef0e772474566` | Apache-2.0 | `packages/core/data/vehicles/bmw-chassis.json` → `data/bmw/refs/opendiag/bmw-chassis.json` | 99.336 | 124 şasi kaydı (list) |
| aynı | Apache-2.0 | `packages/core/data/vehicles/bmw-modules.json` → `data/bmw/refs/opendiag/bmw-modules.json` | 17.813 | 50 modül kaydı (list) |
| aynı | Apache-2.0 | `docs/research/deep2/dtc-sources-bmw.md` → `data/bmw/refs/opendiag/dtc-sources-bmw.md` | 54.521 | BMW DTC kaynak araştırma notu (doküman) |
| `sas46/idrive7_dpf_app` · `2299aedc557f63da488d760aa310c9479ca2c717` | MIT | `LICENSE` → `data/bmw/refs/idrive7_dpf_app/LICENSE` | 1.144 | MIT |
| aynı | MIT | `kit/runtime/ecus.js` → `data/bmw/refs/idrive7_dpf_app/kit_runtime_ecus.js` | 1.257 | G20/F-serisi tanı adresi → ECU kısa adı tablosu (Caruspex `ecus/bmw.csv` kaynaklarından biri) |

`ediabaslib` ağacı **4.375 blob / 121.258.734 B** (API repo boyutu 144 MB);
seçmeli **11 dosya / 1.718.613 B** indirildi. Atlananlar: 20 ikili
(`.dll/.exe/.so/.dylib/.pdb/.bin`, 21.656.351 B), 3.291 C# kaynak dosyası,
`EdiabasLib/CanAdapterElm/` 220 dosya / 64.188.318 B (adaptör firmware),
`Tools/Psdz/` 3.294 dosya / 30.854.467 B (PSdZ/ISTA istemci kodu),
`RulesInfo.cs` 3.180.258 B, `BmwDeepObd/Xml/G31/enet.sim` 313.944 B gibi
büyük örnekler ve docs/PDF/görseller. Upstream'de gerçek BMW SGBD `.prg`
dosyaları yoktur (yalnız proje test fixture'ları); fetch edilen `.prg`/`.grp`
fixture'ları `other_files` sayılır, parser'a bağlanmadı.

`radelbro/BimmerDis` (commit `f4f036b7db6c8c79ffd0e4d5f184434cd96a038f`,
main): **lisans YOK** (GitHub `license: null`); 23 blob, 1.711 KB repo;
`assets/example/*.prg` + `*.b1v` (ör. `ms430ds0.prg` 935.963 B,
`ms430ds0.b1v` 4.084.462 B, `mev9n46.b1v` 7.965.631 B) BMW'nin BEST/SGBD
parametre dosyalarının disassembly örnekleri; README (3.361 B) yalnız
incelendi, **0 dosya indirildi** (lisans yok + kapalı/proprietary veri
riski). `radelbro/BimmerJson` ve `radelbro/ediabaslib` fork'u da lisanssız /
kullanılmayan adaylar olarak not edildi.

### 3.6 Referans doküman / araştırma notları

- `data/bmw/refs/opendiag/dtc-sources-bmw.md` (Apache-2.0): BMW DTC kaynak
  envanteri; `other_files` sayılır, parse edilmez.
- `data/bmw/refs/ediabaslib/VehicleSeries.xml` (GPL-3.0): 322 `<VSI>` seri
  kaydı, 17.030 `<EL>` ECU kaydı (`DA` adres, `Nm` kısa ad, `GS` SGBD job
  adı); yalnız referans veri, hiçbir parser'a bağlanmadı.
- `data/bmw/refs/idrive7_dpf_app/kit_runtime_ecus.js` (MIT): 1.257 B G20/F
  serisi adres→ECU adı tablosu; Caruspex ecus CSV'sinin kaynaklarından.
  `dids.js` (6.840 B, DidReader kodu) ve `petrol-dids.js` (8.106 B, kaynağı
  ISTA tablosu notu) inceleme sonrası **indirilmedi/kaldırıldı**.

---

## 4. Entegrasyon ve API özeti

Dosya: `crates/openlaunch-core/src/oem_bmw.rs` (yalnız bu dosya + bu rapor
+ gitignored `data/bmw/` eklendi/değiştirildi; `lib.rs` zaten
`pub mod oem_bmw;` içeriyordu, dokunulmadı). Yeni harici crate bağımlılığı
yok (std-only, offline testler).

| Öğe | İmza / davranış |
| :--- | :--- |
| `BmwTier` | `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum BmwTier { A, B }`; `as_str() -> &'static str` (`"A"`/`"B"`) |
| `BmwModel` | `#[derive(Clone, Copy, Debug, PartialEq, Eq)]`; alanlar `id`, `brand`, `model`, `years`, `platform`, `tier` (`&'static str` / `BmwTier`) |
| `BMW_MODELS` | `pub static &[BmwModel]`: 28 kayıt; marka sırası `bmw`, `mini`, `rolls-royce`; id'ler tekil lowercase-kebab ve marka önekli (`bmw-`, `mini-`, `rolls-royce-`) |
| `tier_a_models()` / `tier_b_models()` | `Vec<&'static BmwModel>`; sırasıyla 15 / 13 |
| `models_by_brand(brand)` | Case-insensitive, trim; bilinmeyen/boş marka → boş `Vec` |
| `model_by_id(id)` | Case-insensitive, trim; bulunamazsa `None` |
| `BmwSources` | `#[derive(Clone, Debug, PartialEq)]`; alanlar `root`, `dbc_files`, `dbc_messages`, `dbc_signals`, `caruspex_files`, `obdb_repos`, `obdb_commands`, `obdb_signals`, `dtc_files`, `other_files` (hepsi `usize`/`String`); `to_json() -> Json` aynı 10 alan |
| `scan_bmw_dir(dir: &str) -> Result<BmwSources>` | Özyinelemeli, sıralı tarama. `*.dbc` (case-insensitive) → `DbcDatabase::parse` (dosya her durumda sayılır; parse başarısızsa mesaj/sinyal eklemez). `caruspex` yol bileşeni altındaki DBC olmayan dosyalar → `caruspex_files`. `obdb` bileşeni altındaki `default.json` → `obdb_repos` + `ObdbFile::parse` komut/sinyal (bozuk/okunamazsa repo sayılır, 0 ekler). `dtc` bileşeni altındaki `*.json` → `dtc_files` (parse edilmez). Kalan her şey → `other_files`. Eksik/okunamayan/dizin olmayan yol → `Err(Error::Io)` |
| `bmw_report_json(Option<&BmwSources>) -> Json` | Deterministik nesne: `models_total`, `tier_a_total`, `tier_b_total`, `brands` (`[{brand, models, tier_a, tier_b}]`, ilk görülme sırası `bmw`, `mini`, `rolls-royce`), `models` (`[{id, brand, model, years, platform, tier}]`), opsiyonel `sources` (`BmwSources::to_json()`) |
| `bmw_dtc_lookup(&Auto9Db, code: &str) -> Vec<(String, String)>` | `["bmw","mini","rolls-royce"]` → `automotive9::brand_manufacturers` → `lookup_named`; çift bazında dedupe, sıra korumalı. Üç marka da `["BMW"]`'ye eşlenir; bilinen kod tek `("BMW", açıklama)` döndürür, bilinmeyen/başka üreticiye ait kod boş `Vec` |

CLI entegrasyon notu (ana agent için): paylaşılan
`crates/openlaunch-cli/src/main.rs` bu worktree'de değiştirilmedi. Ana agent
`oem-bmw` alt komutunu
`openlaunch_core::oem_bmw::{bmw_report_json, scan_bmw_dir, bmw_dtc_lookup, BMW_MODELS, BmwSources, BmwModel, BmwTier, tier_a_models, tier_b_models, models_by_brand, model_by_id}`
çağrılarıyla bağlayabilir; JSON raporu `bmw_report_json(sources.as_ref())`
doğrudan `json::stringify` ile serileştirilebilir. Marka kimliği
`rolls-royce` (tire ile) olarak kullanılmalıdır. `data/bmw` gitignored ve
symlink `data -> ...` üzerinden çalışır; smoke testi `data/bmw` ve
`../../data/bmw` yollarını dener, veri yoksa erken döner (CI'da veri
bağımlılığı yoktur).

---

## 5. DTC lookup kanıtı

- `data/automotive9/` yüklemesi: `total=31268`, `manufacturers=10`,
  `BMW=Some(4781)` (4.781 normalize kod; ham dosya 4.781 giriş, 0 skip).
  `manufacturer_codes("MINI") == None`, `manufacturer_codes("Rolls-Royce") ==
  None`.
- `automotive9::brand_manufacturers` eşlemesi:
  `"bmw" → ["BMW"]`, `"mini" → ["BMW"]`, `"rolls-royce" → ["BMW"]`.
- Gerçek veriyle `bmw_dtc_lookup(&auto9, code)` sonuçları (smoke testi
  `--nocapture` çıktısı):

```text
P0301 -> [("BMW", "Cylinder 1 Misfire Detected")]
P0171 -> [("BMW", "System Too Lean")]
P0420 -> [("BMW", "Catalyst System Efficiency Below Threshold")]
P99999 -> []
```

- Dedupe davranışı: aynı kod `P0301`, `" p0301 "` ve `"\"P0301\""`
  girdileriyle tek `("BMW", …)` çifti döndürür (üç marka da aynı üreticiye
  eşlendiği için üç kopya oluşmaz). Yalnız `MINI` veya yalnız `Ford` sözlüğü
  içeren fixture'larda sonuç boştur (eşlenmemiş üretici adı sızmaz).
- Not: BMW sözlüğü 4.781 kodludur; `MINI` ve `Rolls-Royce` için ayrı
  Automotive-9 sözlüğü yoktur (gelecekte eklenirse `bmw_dtc_lookup` marka
  zinciri üzerinden otomatik bulur; `brand_manufacturers` eşlemesi
  güncellenmelidir).

---

## 6. Test kanıtları

Çalıştırılan komutlar (worktree `/home/kemal/Desktop/wt-bmw`,
`export PATH="$HOME/.cargo/bin:$PATH"`):

```text
cargo test --offline --locked -p openlaunch-core oem_bmw -- --nocapture
  → running 5 tests
    oem_bmw::tests::bmw_dtc_lookup_respects_brand_mapping_and_dedupes ... ok
    oem_bmw::tests::catalog_has_unique_ids_valid_brands_and_tiers ... ok
    oem_bmw::tests::scan_bmw_dir_aggregates_dbc_caruspex_obdb_dtc_and_other_files ... ok
    oem_bmw::tests::bmw_report_json_is_deterministic_and_carries_sources ... ok
    oem_bmw::tests::real_data_bmw_smoke ... ok
  → test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 319 filtered out; finished in 1.66s

cargo test --workspace --offline --locked
  → openlaunch-cli: test result: ok. 38 passed; 0 failed; 0 ignored
  → openlaunch-core: test result: ok. 324 passed; 0 failed; 0 ignored; 0 measured; finished in 8.30s
  → bin/doc-test hedefleri: 0 passed; 0 failed
```

Smoke çıktısı (özet):

```text
oem_bmw smoke: root=../../data/bmw dbc_files=1 dbc_messages=326 dbc_signals=165 caruspex_files=8 obdb_repos=58 obdb_commands=18144 obdb_signals=24626 dtc_files=8 other_files=199
oem_bmw source: caruspex ... caruspex_files=8
oem_bmw source: dtc ... dtc_files=8 other_files=9
oem_bmw source: obdb ... obdb_repos=58 obdb_commands=18144 obdb_signals=24626 other_files=171
oem_bmw source: opendbc ... dbc_files=1 dbc_messages=326 dbc_signals=165 other_files=1
oem_bmw source: pids ... other_files=2
oem_bmw source: refs ... other_files=16
oem_bmw obdb: 15 repo EMPTY commands=0 signals=0 (yukarıda listelendi)
oem_bmw dbc: opendbc/bmw_e9x_e8x.dbc messages=326 signals=165
oem_bmw parse: dbc_parsed=1 dbc_failed=0 obdb_parsed=58 obdb_empty=15 obdb_failed=0
oem_bmw auto9: dir=../../data/automotive9 total=31268 manufacturers=10 BMW=Some(4781)
oem_bmw dtc: P0301 -> [("BMW", "Cylinder 1 Misfire Detected")]
oem_bmw dtc: P0171 -> [("BMW", "System Too Lean")]
oem_bmw dtc: P0420 -> [("BMW", "Catalyst System Efficiency Below Threshold")]
```

Testlerde sentetik `TempTree` fixture'ları kullanılır (DBC 2 mesaj/4 sinyal
×2 + 1 bozuk; 3 OBDb repo: 2 geçerli + 1 bozuk; 2 Caruspex, 2 DTC JSON,
9 diğer dosya). Gerçek veri testi `data/bmw` yoksa erken döner; normal
birim testleri `data/` ağacından bağımsızdır. DTC lookup testi `BMW`,
`MINI` (eşlenmemiş üretici), `Ford` fixture sözlükleriyle dedupe ve
sızıntı korumasını doğrular; gerçek veri smoke'u yukarıdaki P0301/P0171/
P0420 sonuçlarını ve `P99999` boş sonucunu doğrular.

---

## 7. Gap listesi ve engeller

| # | Eksik | Durum | Etki / not |
| :---: | :--- | :--- | :--- |
| 1 | BMW/MINI/Rolls-Royce ECU JSON / ddt4all projesi | **0** — `BLOCKED-USER-SEARCH` | `data/ddt4all/` 185 proje / 5.674 ECU JSON içinde BMW/MINI/Rolls yok; ddt4all topluluğunda BMW projesi yok. ECU DID/rutin/aktüatör tanımı yok; `ecu-json` / `oem-search` bu markalar için boş. |
| 2 | ODX/PDX / SGBD `.prg` (gerçek ECU) / ISTA- INPA tabloları | **0** — `BLOCKED-USER-SEARCH` | Kamuya açık lisanslı ODX/PDX bulunamadı; gerçek BMW SGBD `.prg` dosyaları kapalı/proprietary (BimmerDis örnekleri lisanssız). `ediabaslib` yalnız proje test fixture'ları + referans XML sunar. Kapalı ISTA/INPA/E-Sys ikilileri/kodları kopyalanmadı. |
| 3 | DTC sözlüğü (MINI / Rolls-Royce / TR) | **KISMİ** | Automotive-9 `BMW` 4.781 kod (P0301/P0171/P0420 dahil) çalışır; ayrı MINI/Rolls sözlüğü yok. Yerelde 1.489 ham DTC kaydı (8 JSON + 2 TXT/TSV) var; hiçbiri `dtc_resolver`/Automotive-9 sözlüğüne işlenmedi (paylaşılan dosyalar yasak), dedupe/TR çevirisi yok; opendiag 171 kayıt `confidence:low`. OBDex 9.533 genel kayıt marka bağımsız. |
| 4 | DID / rutin / aktüatör / seed-key | **0** (yapılandırılmış) | `seedkey.rs`'de BMW/MINI/Rolls algo yok (generic `xor`); `functions.rs`/`actuation.rs` 21+10 simülatör rayı genel marka paketleriyle sınırlı; BMW'ye özel DID/rutin/aktüatör verisi yok. `refs/ediabaslib` ccpage/VehicleSeries.xml yalnız referans; `refs/idrive7` ecus.js 1.257 B adres→ad tablosu; hiçbiri parser'a bağlanmadı. |
| 5 | CAN/DBC kapsamı | Kısmi | 1 opendbc DBC (326 mesaj / 165 sinyal; E9x/E8x); F/G serisi, MINI, Rolls için opendbc DBC yok; OBDb 58 repo (18.144 komut / 24.626 sinyal) F/G/EV kapsar; UDS/DID/rutin tanımı değildir. |
| 6 | Gerçek araç doğrulaması | **BLOCKED-HARDWARE** | Gerçek adaptör/araç koşusu yok; simülatör ve parse testleriyle sınırlı. |
| 7 | Lisans / köken riski | Dikkat | OBDb CC-BY-SA-4.0 (atıf/zorunlu paylaşım); GPL-3.0 (`ediabaslib`, `Battery-Emulator`), AGPL-3.0 (`Libre`), GPL-2.0 (`dsoprea`), Apache-2.0 (`opendiag`), MIT (`opendbc`, `Caruspex`, `kierandrewett`, `parhipov`, `driveforgelabs`, `idrive7_dpf_app`); `BimmerDis`/`BimmerJson` lisanssız → indirilmedi. `VehicleSeries.xml` GPL-3.0 türevi referans veri, lokal/gitignored. Kamu dağıtımından önce lisans netleştirilmeli. |
| 8 | MINI / Rolls-Royce marka kimlikleri | Kısmi | Katalogda `mini` (5 model) ve `rolls-royce` (4 model) var; OBDb'de 8 MINI + 1 Rolls repo, Caruspex'te MINI verisi `bmw.csv` içinde; ayrı Automotive-9 MINI/Rolls sözlüğü, ddt4all/ECU JSON, WMI eşlemesi yok. `rolls-royce` id'si lowercase tireli sabitlendi. |
| 9 | EV/şarj verisi (i3/i4/iX/iX3/iX1/i5/i7/iX2/MINI SE) | Kısmi | OBDb'de `BMW-i3`, `BMW-i3s`, `BMW-i4`, `BMW-i5`, `BMW-iX`, `BMW-iX1`, `BMW-iX2`, `BMW-iX3`, `MINI-Cooper-SE` repoları var; Caruspex `bmw-gen5-i4.csv` (21 veri satırı, issue 119 ölçümü, tek araç); Battery-Emulator i3/iX/PHEV DTC JSON'ları (80 kayıt); şarj/BMS DID/aktüatör tanımı yok. |
| 10 | Büyük/atlanan kaynaklar | Not | `uholeschak/ediabaslib` 144 MB repo'dan yalnız 11 veri/referans dosyası (1,7 MB) alındı; DLL/exe/firmware/PSdZ kodu alınmadı. `radelbro/BimmerDis` lisanssız → 0 dosya. 2 MB üzeri OBDb dosyası yok. |

---

## 8. 2. tur arama notları (eksik ECU JSON / ODX / PDX / DTC / seed-key)

İkinci turda GitHub repo aramaları (`gh search repos`), org repo listeleri
ve doğrudan tree incelemeleri yapıldı; bulunan adaylar ve neden
kullanılmadığı:

| Repo / commit | Bulgu | Neden kopyalanmadı |
| :--- | :--- | :--- |
| `radelbro/BimmerDis` · `f4f036b7db6c8c79ffd0e4d5f184434cd96a038f` | BEST `.prg`/`.b1v` disassembler + 8 örnek `.prg`/`.b1v` (1,7 MB repo; ör. `mev9n46.b1v` 7.965.631 B) | Lisans **yok**; örnekler BMW proprietary BEST/SGBD dosyaları; yalnız README incelendi, 0 dosya indirildi |
| `radelbro/BimmerJson` | B1V→JSON dönüştürücü (23 KB) | Lisans **yok**; veri değil araç; indirilmedi |
| `radelbro/ediabaslib` | `uholeschak/ediabaslib` fork'u (GPL-3.0) | Upstream `uholeschak/ediabaslib` kullanıldı; fork'a gerek yok |
| `gotwr6/bmw-dtc` · `e4cae8dd13d79dbdd5b95416e6b5431e3ff69208` | BMW DTC soru-cevap uygulaması; `checkas/code/sources/n55_*.py` gibi kodlar; README 3.091 B | Lisans **yok**; ayrı yapılandırılmış DTC tablosu belirsiz; indirilmedi |
| `dmacpro91/BMW-XDFs` · `54af7a610fc9df0270f4796feb16eceae36a9003` | TunerPro `.xdf` (1,5 MB) + ham `.bin` (7,8 MB) tuning dosyaları | Lisans **yok**; diagnostik değil, motor kalibrasyon/tuning; 100 MB kuralı ve boyut nedeniyle indirilmedi |
| `zer02dev/BimmerDaten` | EDIABAS/NCS Expert PRG tarayıcı, SA/FA decode (51 yıldız) | Lisans **yok**; EDIABAS PRG verisi dağıtmıyor; indirilmedi |
| `nickn17/evDash` · `0f4ca249ff10b539558fa158b4b52b1f8e5f3e1f` | `src/CarBmwI3.cpp` 14.467 B (MIT) i3 CAN/PID kodu; Caruspex ecus CSV'sinin kaynağı | C++ kaynak kodu (veri dosyası değil); Caruspex `ecus/bmw.csv` zaten adresleri içeriyor; veri olarak alınmadı, 2. tur adayı |
| `sas46/idrive7_dpf_app` · `2299aedc557f63da488d760aa310c9479ca2c717` | MIT; `kit/runtime/ecus.js` 1.257 B (alındı); `kit/runtime/dids.js` 6.840 B (DidReader kodu); `apps/idrive7_dpf_app/petrol-dids.js` 8.106 B (yorumda ISTA `T_GRTB.ZUORDNUNGSTABELLEUDS` tablosu kaynağı) | `ecus.js` alındı; `dids.js` kod olduğu, `petrol-dids.js` ISTA tablosu türevi notu taşıdığı için indirilmedi/kaldırıldı |
| `dalathegreat/Battery-Emulator` · `fa587267c16976ebf477fdbf35f504a378abf7c2` | BMW i3/iX/PHEV battery C++ kaynakları (~300 KB) + `web_data/dtc/*.json` 3 dosya | Yalnız DTC JSON'ları alındı (GPL-3.0); C++ batarya kodu veri değil, alınmadı |
| `abasheer-rion/opendiag` · `479c92d5ddaf66e2f9647ca628bef0e772474566` | Apache-2.0; `dtc-maker/bmw.json` (171, low), `vehicles/bmw-chassis.json` (124), `bmw-modules.json` (50), `docs/research/*bmw*.md` | DTC + araç/modül JSON'ları ve `dtc-sources-bmw.md` alındı; diğer 7+ araştırma dokümanı (ISTA/ENET/kodlama notları) kopyalanmadı |
| `uholeschak/ediabaslib` · `bb11b1181f0b5e6375f8d66516f192d3d8d53bf9` | GPL-3.0; 144 MB repo; Best/Deep OBD veri dosyaları, test `.prg` fixture'ları, `VehicleSeries.zip` | 11 veri/referans dosyası alındı; 20 ikili, firmware (64 MB), PSdZ kodu (31 MB), büyük `.sim`/`.cs` dosyaları alınmadı |
| `parhipov/OBDScanner` | `core/data/cars/obdb/bmw.json` 139 B (OBDb işaretçisi) | Çok küçük özet; `core/data/cars/bmw.json` (37.563 B) ve `dtc/bmw.json` (44.821 B) zaten alındı |
| `HaulLogic/obd2-core` · `8470fdc625f94b503b8db6d989bd89df8ca91c49` | Tree tarandı; BMW/MINI/Rolls dosyası **yok** | 0 indirildi |
| `dsoprea/DtcLookup`, `driveforgelabs/vehicle-db`, `kierandrewett/obd`, `Libre-Diagnosctic/...` | BMW/MINI DTC listeleri bulundu | `dsoprea_bmw.txt`, `driveforgelabs_bmw.tsv`, `kierandrewett_{bmw,mini}.json`, `libre_bmw.json` alındı (§3.4) |

Sonuç: BMW/MINI/Rolls-Royce için **kamuya açık, lisanslı, genel geçer bir
UDS seed-key algoritması, ECU DID/rutin/aktüatör tanımı veya ODX/PDX veri
tabanı bulunamadı**; mevcut araştırmalar kapalı ISTA/INPA/E-Sys ekosistemine
veya lisanssız PRG dosyalarına dayanıyor. `seedkey.rs` bu iş paketinde
değiştirilmedi (paylaşılan dosya); BMW/MINI/Rolls'a özel algo yoktur.

---

## 9. Kullanıcı deep-search prompt'u (PLAN §10.7)

```text
Amaç: OpenLaunch-TR (kişisel, ticari olmayan diyagnostik platform) için OEM veri
derinliğini artırmak. Aşağıdaki marka/model/ECU/veri eksiklerini deep search ile
internette ara ve bulduğun kaynakların URL'lerini, dosya türlerini ve içerik
özetlerini (mümkünse indirilebilir ham dosya/bağlantı; lisans bilgisiyle) döndür.

Marka grubu: BMW / MINI / Rolls-Royce (WP4 marka #9)
Öncelikli modeller:
- BMW Tier A: 1 Series E87/F20/F40 (2004–2025), 3 Series E90/F30/G20 (2005–2025),
  5 Series E60/F10/G30 (2003–2025), 7 Series E65/F01/G11 (2002–2025),
  X1 E84/F48/U11 (2009–2025), X3 E83/F25/G01 (2004–2025),
  X5 E53/E70/F15/G05 (2000–2025), X6 E71/F16/G06 (2008–2025),
  i3 (2013–2025), i4 (2021–2025), iX (2021–2025), iX3 (2020–2025),
  iX1 (2022–2025)
- MINI Tier A: Hatch R56/F56/J01 (2007–2025), Countryman R60/F60/U25 (2010–2025)
- Tier B / EV / niche: BMW i5, i7, i8, XM, Z4, 2 Series; MINI Clubman, Aceman,
  Cooper SE/E; Rolls-Royce Ghost, Phantom, Cullinan, Spectre
Elimizde olanlar:
- data/bmw/opendbc: 1 DBC (commaai/opendbc MIT, bmw_e9x_e8x.dbc; 326 mesaj / 165 sinyal)
- data/bmw/obdb: 58 OBDb repo (CC-BY-SA-4.0; 58/58 default.json parse, 43 dolu +
  15 boş; 18.144 komut / 24.626 sinyal; 49 BMW + 8 MINI + 1 Rolls-Royce)
- data/bmw/caruspex: 8 Caruspex dosya (MIT; ecus/bmw.csv, pids/bmw-gen5-i4.csv,
  shapes/vehicles world_bmw.csv, ATTRIBUTION + lisanslar)
- data/bmw/dtc: 8 DTC JSON + 2 TXT/TSV + 7 lisans (1.489 ham kayıt; MIT, AGPL-3.0,
  GPL-3.0, Apache-2.0, GPL-2.0 karışık; dedupe/entegrasyon yok)
- data/bmw/pids: parhipov cars/bmw.json (MIT komut/dialect spec)
- data/bmw/refs/ediabaslib: 11 GPL-3.0 veri/referans dosyası (E90/E61/G31
  ccpage, test .prg fixture'ları, VehicleSeries.xml 322 seri / 17.030 ECU kaydı)
- data/bmw/refs/opendiag: bmw-chassis.json (124), bmw-modules.json (50),
  dtc-sources-bmw.md (Apache-2.0 araştırma notu)
- data/bmw/refs/idrive7_dpf_app: ecus.js (MIT adres→ECU adı)
- data/automotive9: 10 marka / 31.268 kod; BMW 4.781 kod VAR; MINI/Rolls ayrı
  sözlük YOK; brand_manufacturers("bmw"|"mini"|"rolls-royce") → ["BMW"]
- data/ddt4all: 185 proje / 5.674 ECU JSON; BMW/MINI/Rolls YOK
Aranan eksikler (BLOCKED-USER-SEARCH):
1. BMW/MINI/Rolls-Royce ECU tanım dosyaları: ddt4all uyumlu ECU JSON/XML,
   DID listeleri (0x22 okuma), rutin kontrolleri (0x31), aktüatör testleri
   (0x2F/0x31), güvenlik erişimi (0x27) tanımları — özellikle Tier A modeller
   (1/3/5/7 Serisi, X1/X3/X5/X6, i3/i4/iX/iX3/iX1; MINI Hatch/Countryman);
   F/G serisi ve UKL/FAAR platformları için açık lisanslı ECU/DID tabloları.
2. ODX/PDX veya SGBD (.prg/.grp) tabanlı açık lisanslı veri setleri; kapalı
   ISTA/INPA/E-Sys/PSdZ ikilileri, lisans anahtarları veya izinsiz OEM veri
   tabanı kopyaları ÖNERİLMEMELİ; yalnız yasal ve lisansı uygun kamu kaynakları.
3. MINI ve Rolls-Royce DTC sözlükleri (marka/model bazlı JSON/CSV/TSV, description
   + sistem + model/yıl; mümkünse Türkçe); BMW 4.781 kodun doğrulanması ve
   mevcut 1.489 ham kaydın dedupe edilmiş açık lisanslı alternatifleri.
4. Seed-key / SecurityAccess: BMW/MINI/Rolls ECU'ları için açık lisanslı, ECU
   bağımsız veya parametrik seed-key algoritması; ISA/ISTA araştırmalarında
   kullanılan parametre tabloları (yalnız yasal doküman/kod; exploit/payload yok).
5. Topluluk PID/Torque/telemetry setleri: özellikle E87/E90/E60/E65 (D-CAN/DS2),
   F20/F30/F10/F15 (ENET/D-CAN), G20/G30/G05/G11, i3/i4/iX/iX3 (SME batarya,
   şarj), MINI R56/F56/J01, Countryman, Rolls-Royce (lisanslı, commit-pinli
   CSV/JSON; lisanssız olanlar açıkça işaretlenmeli).
   Halihazırda bulunanlar dışında: E-serisi K-Line/DS2 PID listeleri, BimmerLink/
   BimmerCode kullanıcı paylaşımları (lisans/kullanım şartı kontrol edilmeli),
   Torque Pro BMW/MINI CSV'leri.
Aranacak kaynak türleri: GitHub/GitLab repoları (code search: bmw ecu json,
bmw did list, bmw routine control, bmw seed key, bmw odx, bmw pdx, mini obd pid,
mini dtc json, rolls royce dtc, bmw sgbd prg, bmw ediabas), ddt4all/
OpenVehicleDiag/Caruspex tarzı topluluk veri tabanları, OBDb yeni repoları,
forum ekleri (BimmerFest, BimmerForums, MINI forums vb. — kalıcı URL + lisans
notu ile), servis dokümanları/parça numaraları, OBDex/TR kaynakları, açık
lisanslı tez/araştırma raporları.
Arama ipuçları: "bmw" "0x22" did json; "bmw" "0x27" seed key; "mini" "ecu"
"ddt4all"; "bmw" "odx"/"pdx"; "bmw" "sgbd" ".prg" lisans; "BimmerDis"
"license"; "bmw" "f30" "did" list; "bmw" "i3" "SME" pid; "bmw" "G20" "ECU"
table; "mini" "R56" "PID" CSV; "rolls royce" "DTC" list. Kapalı kaynak
ISTA/INPA/E-Sys/PSdZ kurulum dosyaları, lisans anahtarları veya izinsiz OEM
veri tabanı kopyalarını önerme.
Beklenen çıktı formatı: her kaynak için URL + commit/tarih + lisans + dosya
türü + ilgili model/ECU + bayt boyutu + içerik özeti + indirilebilir ham
dosya/bağlantı; bulunamayanlar için "bulunamadı" notu; lisansı belirsiz
kaynaklar açıkça "lisanssız/izin gerekli" olarak işaretlenmeli.
```

---

## 10. Sıradaki marka

Sıradaki WP4 markası **#10 Nissan / Infiniti / Datsun** (`wt-nissan`).
Bu iş paketinde `data/nissan` ve Nissan ile ilgili hiçbir dosyaya
dokunulmadı; paralel worktree yalnız `data/nissan` altında çalışır.

---

## Ek A — OBDb repo commit pinleri (58 repo)

Biçim: `Repo  commit  default.json bayt  durum` (`EMPTY` = parse edildi, 0
komut/0 sinyal; `ok` = dolu). Tüm repo'lar
`https://raw.githubusercontent.com/OBDb/<Repo>/<commit>/...` URL'siyle
indirildi; lisans CC-BY-SA-4.0 (`LICENSE` her repo altında; `BMW`, `MINI`,
`Rolls-Royce` için `generations.yaml` upstream'de yok).

```text
Repo	commit	default.json	parse
BMW	e25ca577e0585c00e88eeb6a3a79a876931a2815	359174	ok
BMW-1-Series	661ef73f6d55350f1b194d3b8d17dabd16d61070	291186	ok
BMW-116i	62911c410e8ddcd8df4374166a0ee64f4d0a5e6b	381	EMPTY
BMW-2-Grand-Coupe	c80e3b265e54ce7cf51feb202cedc0380f2030b5	381	EMPTY
BMW-2-Series	054bac8e0df7f5bcef93d4ab12f8132ef4941a37	321428	ok
BMW-2-Series-Plug-in-Hybrid	f8cbb1dc25475d9118172199060f3eb2835e916d	68727	ok
BMW-230e	b7d4877305767764829df870ea2190783a49019a	381	EMPTY
BMW-3-Series	f353cfd4fbd999ce0d3f685698a27abc748d664b	340517	ok
BMW-3-Series-eDrive	b1ff2e2cc05e6a3b4512f05d197d245083be1859	195768	ok
BMW-330e	63ee51bd487420b7fad47a1cb1dddab92cb8e103	21	EMPTY
BMW-4-Series	5a881b8f366dce3118df034a397dd4be159ae40b	325051	ok
BMW-5-Series	95da534f9cbdac69a2959ed29085bb0cc1387f85	327523	ok
BMW-5-Series-xDrive	363efaf7e8bbedf2a618a15e67b7a6483885b95d	381	EMPTY
BMW-6-Series	7e453e9f1a3a0a294c053a8997bf6237d2983955	157039	ok
BMW-6-Series-Gran-Coupe	f24117d337c2502413c91ca46346241add98e227	156717	ok
BMW-6-Series-Gran-Turismo	001438af8aff30c686e827d000aefc0835e4c11e	233449	ok
BMW-640i-f13	5836809c88808867ef9b7db6d5328f62cf82f010	381	EMPTY
BMW-7-Series	5be5064766b6695825eb9a0810445e1ca45ba692	303775	ok
BMW-840i	6f48febb72bdd6429a64bb9adacef72bf37945b4	381	EMPTY
BMW-ALPINA-XB7	06c6e7baa7bacfd9c43db628cfe29514ab9e2dd5	133510	ok
BMW-E91	0f5356029a44905bd5a8b22ee247786a4c912400	381	EMPTY
BMW-E92	d544b1f1bd964432d7ec1a9d09ccad2b4978762e	381	EMPTY
BMW-F34	e9b82f0d522928d396b3803b2a23083dd2c872db	381	EMPTY
BMW-M2	e6bd977b40b13fd5e385f4f1481286eafa7acd8b	192188	ok
BMW-M3	098184dd1ecb0f8a7768cd3bff3beab355a44f0d	167422	ok
BMW-M3-CS	dec2ef1cd0da5c50a77e162333035ed2763392d1	60495	ok
BMW-M4	321bac014a4b31132056e43590ee785b56315520	165171	ok
BMW-M440i	7555c0e751816e1310e0e883928e2520d8b168c1	381	EMPTY
BMW-M5	5314fb6adf9bd261b3bd3ef41b85d5ea5f347e77	164568	ok
BMW-X1	1ddd627aac5fb7bed25ec785185e22074d3b7a33	204569	ok
BMW-X2	457ab98d02c603ed91b2132177e55274314c2355	180485	ok
BMW-X3	9366ac4556fd4c77b2d7134743c5e4ff0e3fbb72	310900	ok
BMW-X4	87e3499fc418ac06d6315558d2596a2db6b69b1d	269848	ok
BMW-X5	99237fe31328a7b94e8d9b308e7db03997295083	257164	ok
BMW-X5-M	838b5cb38243f57ccda3d8556c36bd4425bbfb39	97212	ok
BMW-X6	40ff06f91f8efbe84a76226bbd2fa75facf6c46d	233417	ok
BMW-X7	18c9798265e3fbd300565a4a89aaadf2e52c1434	246817	ok
BMW-XM	3e06ca548675660a12f7f9589fe12405181b6372	66757	ok
BMW-Z3	026a01ba3f0a554613be75ca102404072b174dd5	381	EMPTY
BMW-Z4	485efe700b6f532deee42cc3a49dd3872ae2c6ba	279055	ok
BMW-i3	065eb293e0116d71a7fec895b660d7b03e7c0d57	47918	ok
BMW-i3s	050b0384ca3d71bfe752133d6de649124dc56523	33003	ok
BMW-i4	d0a0ecc490fea2cb03e3a93aa1b7e1a73036c5b6	28687	ok
BMW-i5	0ce0ade28dfcc82e5acb5c154f66ed354b8faba7	66847	ok
BMW-i8	19a4dca7d0e48f201d1de3953bd26a5f81ecb2ae	73253	ok
BMW-iX	913fa40880327b3890e0ac7151a60c32dbceb33b	53156	ok
BMW-iX1	f5bf72622859cb8092eb75672df0a542f5461aef	28286	ok
BMW-iX2	5486dabdef54d67246482ac5dd3012d749ded2dd	381	EMPTY
BMW-iX3	4255f6f85de639049576ad06afe731f8963c2e4c	47657	ok
MINI	6628c94dbd1914f217521cabbd20557e464af663	356632	ok
MINI-Clubman	2ed7fc757f6a95959188892fe649712f6b5b3b67	156746	ok
MINI-Cooper	8d9998bfcaca96f57e6853a70a2043e0944ad552	194371	ok
MINI-Cooper-S	f71028876ecf11cef766e57eac1b54eb5dca0b8f	21	EMPTY
MINI-Cooper-SE	261aecabe1c31438d54e10a3704d2d069ccc0be7	35697	ok
MINI-Countryman	bbdd4c9cd184d2bfe9a8b688727949da1e564dcf	195008	ok
MINI-Hardtop	d0eac8d0555e9c6a9a30a7e37b4164f762ebb37b	193560	ok
MINI-JCW	39a89ddc4f06f5a9a2d4988e68f99ffb736811ea	21	EMPTY
Rolls-Royce	e687eac3e2d83e9c842009f7b82129cc9a689f8b	20117	ok
```

## Ana ajan entegrasyonu (2026-12-24, main)

- Worktree branch `feat/bmw` -> `main` merge (temiz; `lib.rs` `pub mod oem_bmw;`); ana ajan CLI/MCP entegrasyonu: `oem-bmw <dir> [dtc <code> [auto9_dir]]` (`main.rs`), MCP whitelist'e `oem-bmw` eklendi; CI fixture smoke satırları (`.github/workflows/ci.yml`).
- Ana dal gerçek smoke:
  - `oem-bmw data/bmw` -> `models_total=28` (15 Tier A + 13 Tier B; bmw 19 [13 A + 6 B], mini 5 [2 A + 3 B], rolls-royce 4 [0 A + 4 B]); `sources`: 1 DBC -> 326 mesaj / 165 sinyal, 8 Caruspex, 58 OBDb repo -> 18.144 komut / 24.626 sinyal, 8 DTC JSON, 199 diğer (274 dosya / 10,89 MiB).
  - `oem-bmw data/bmw dtc P0301 data/automotive9` -> `count=1`, `manufacturer=BMW`, `description="Cylinder 1 Misfire Detected"` (Automotive-9 `BMW` 4.781 kod; `bmw_dtc_lookup` P0171/P0420 için de BMW açıklaması döner, P99999 -> 0).
- Toplam ana dal testleri: **324 core + 39 CLI** yeşil.


---

## 7. Son Deep-Search Bulguları ve Kalıcı Kaynaklar (2026-12-24)

- **Lokal (0 MB indirme, bağlanacak — `WP7`):** `data/bmw/dtc/` (17 dosya / 280 KB) ve `data/bmw/pids/` + `refs/` ortak parser'a bağlanacak.
- **Doğrulanmış yeni GitHub kaynakları (`WP8`, hepsi ≤300 MB):**
  - `https://github.com/radelbro/BimmerJson` (0.02 MB): Çözümlenmiş `.prg`/`.b1v` JSON örnekleri (`me9_4n_output_full.json`, `mev9n46_output_full.json` — ham hex istekler + `FACT_A`/`FACT_B`).
  - `https://github.com/Expos-AI/Klemme15` (156.44 MB, GPL-3.0): E46/E90/E60/E70/X1/Z4 açık kaynak diyagnostik/kodlama/arıza JSON'ları (`sparse-checkout` ile seçmeli çekilebilir).
  - `https://github.com/emdzej/ediabasx` (26.68 MB): TypeScript/C BEST/BEST2 `.prg`/`.grp` ayrıştırıcı ve ENET DoIP referansı.
- **Kalıcı referans siteleri (`WP9`):** `https://www.bimmerfest.com`, `https://www.e90post.com`.
- **Kesin sınır (`BLOCKED-HARDWARE`):** BMW ISTA/INPA tam `.prg` SGBD arşivi açık kaynakta yoktur; fiziksel araçta ENET/K+DCAN Y-splitter ile yakalanacaktır.
